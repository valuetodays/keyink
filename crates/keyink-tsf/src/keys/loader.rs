//! Background snapshot load and shared preference updates. No COM or HWND crosses threads.
pub(super) mod watch;
use super::engine::{Data, Engine};
use keyink_windows::settings::Settings;
use sha2::{Digest, Sha256};
use std::ffi::{OsString, c_void};
use std::fs::File;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

type Loaded = (Arc<Data>, Settings, Option<Arc<watch::Feed>>);
#[cfg(all(keyink_test_gate, feature = "handoff"))]
type Trial = (Mutex<Option<Arc<Data>>>, Settings, Option<Arc<watch::Feed>>);
#[cfg(all(keyink_test_gate, feature = "handoff"))]
pub(super) type Slot = Arc<OnceLock<Option<Trial>>>;
#[cfg(not(all(keyink_test_gate, feature = "handoff")))]
pub(super) type Slot = Arc<OnceLock<Option<Loaded>>>;
type Handle = *mut c_void;
type Callback = unsafe extern "system" fn(Handle, Handle);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut Handle) -> i32;
    fn GetModuleFileNameW(module: Handle, path: *mut u16, length: u32) -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn FreeLibrary(module: Handle) -> i32;
    fn FreeLibraryWhenCallbackReturns(instance: Handle, module: Handle);
    fn TrySubmitThreadpoolCallback(callback: Callback, arg: Handle, env: Handle) -> i32;
}

static READY: AtomicU32 = AtomicU32::new(0);

/// Module-wide successful automatic publications, for fresh-process diagnostics.
/// This does not describe the current processor or expose any snapshot data.
#[unsafe(no_mangle)]
pub extern "system" fn KeyInkReadyCount() -> u32 {
    READY.load(Ordering::Acquire)
}

struct Job {
    module: Handle,
    output: Slot,
}

pub(super) fn start() -> Slot {
    let output = Slot::default();
    let mut module = ptr::null_mut();
    // SAFETY: FROM_ADDRESS takes a counted reference to this DLL before the
    // callback is visible. On submission failure the caller retains ownership.
    unsafe {
        if GetModuleHandleExW(4, load as *const () as *const u16, &mut module) != 0 {
            let job = Box::into_raw(Box::new(Job {
                module,
                output: output.clone(),
            }));
            if TrySubmitThreadpoolCallback(load, job.cast(), ptr::null_mut()) != 0 {
                return output;
            }
            drop(Box::from_raw(job));
            FreeLibrary(module);
        }
    }
    let _ = output.set(None);
    output
}

unsafe extern "system" fn load(instance: Handle, arg: Handle) {
    // SAFETY: the successful submission transfers exactly one Box. HMODULE
    // is process-wide. Windows releases it only after our last instruction.
    let job = unsafe { Box::from_raw(arg.cast::<Job>()) };
    unsafe { FreeLibraryWhenCallbackReturns(instance, job.module) };
    let _ = std::panic::catch_unwind(|| {
        let Some(data) = discover(job.module) else {
            let _ = job.output.set(None);
            return;
        };
        let (loaded, watch) = watch::connect(data);
        #[cfg(all(keyink_test_gate, feature = "handoff"))]
        let loaded = (Mutex::new(Some(loaded.0)), loaded.1, loaded.2);
        if job.output.set(Some(loaded)).is_ok() {
            READY.fetch_add(1, Ordering::Release);
        }
        // Release our Slot before waiting. Only live processors may keep the feed alive.
        drop(job);
        if let Some(watch) = watch {
            // SAFETY: callback instance and module pin cover the complete wait loop.
            unsafe { watch.run(instance) };
        }
    });
}

// Only compiled by the isolated first-key replay. Never wait on the STA.
#[cfg(keyink_test_gate)]
static STARTED: AtomicU32 = AtomicU32::new(0);

#[cfg(keyink_test_gate)]
#[unsafe(no_mangle)]
pub extern "system" fn KeyInkTestStarted() -> u32 {
    STARTED.load(Ordering::Acquire)
}

#[cfg(keyink_test_gate)]
static PUBLISH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(keyink_test_gate)]
#[unsafe(no_mangle)]
pub extern "system" fn KeyInkTestPublish() {
    PUBLISH.store(true, Ordering::Release);
}

fn discover(module: Handle) -> Option<Arc<Data>> {
    #[cfg(keyink_test_gate)]
    {
        let start = std::time::Instant::now();
        STARTED.fetch_add(1, Ordering::Release);
        while !PUBLISH.load(Ordering::Acquire) {
            if start.elapsed() >= std::time::Duration::from_secs(15) {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    let mut path = vec![0u16; 32768];
    // SAFETY: the module reference is live; capacity is measured in UTF-16.
    let n = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    if n == 0 || n >= path.len() {
        return None;
    }
    let path = PathBuf::from(OsString::from_wide(&path[..n]));
    let dir = path.parent()?;
    // Never search the host executable's directory, PATH or working directory.
    fixed(dir)?;
    read(&dir.join("keyink.snapshot")).or_else(|| read(&dir.join("keyink-base.snapshot")))
}

fn personal(settings: &Path) -> Option<keyink_dict::compiler::personal::storage::Revision> {
    use keyink_dict::compiler::personal::storage::Revision;
    let root = settings.parent()?;
    fixed(root)?;
    let meta = root.symlink_metadata().ok()?;
    if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
        return None;
    }
    let bytes = bounded(&root.join("personal.v1"), 8 * 1024 * 1024)?;
    Revision::parse(&bytes).ok()
}

fn fixed(dir: &Path) -> Option<()> {
    let drive = match dir.components().next()? {
        std::path::Component::Prefix(prefix) => match prefix.kind() {
            std::path::Prefix::Disk(d) | std::path::Prefix::VerbatimDisk(d) => d,
            _ => return None,
        },
        _ => return None,
    };
    let root = [u16::from(drive), 58, 92, 0];
    // SAFETY: terminated drive root. Accept fixed local volumes only.
    if unsafe { GetDriveTypeW(root.as_ptr()) } != 3 {
        return None;
    }
    Some(())
}

fn bounded(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let file = File::options()
        .read(true)
        .custom_flags(0x0020_0000) // FILE_FLAG_OPEN_REPARSE_POINT
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > limit {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 != meta.len() || bytes.len() <= 32 {
        return None;
    }
    Some(bytes)
}

fn read(path: &Path) -> Option<Arc<Data>> {
    let bytes = bounded(path, 8 * 1024 * 1024 + 32)?;
    let (digest, body) = bytes.split_at(32);
    if &Sha256::digest(body)[..] != digest || !body.ends_with(b"\n") {
        return None;
    }
    CACHE.decode(body)
}

// Only loader workers can wait for this lock. Each still reads and verifies
// its own file. The slot contains neither COM state nor an owning reference.
#[derive(Default)]
struct Cache(Mutex<Weak<Data>>);

static CACHE: Cache = Cache(Mutex::new(Weak::new()));

impl Cache {
    fn decode(&self, body: &[u8]) -> Option<Arc<Data>> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let live = slot.upgrade();
        if let Some(data) = &live {
            if data.matches_body(body) {
                return live;
            }
        } else {
            *slot = Weak::new();
        }
        // Serialize only the in-memory decode, never disk access or callbacks.
        let result = Engine::decode(body);
        if let Some(data) = &result {
            *slot = Arc::downgrade(data);
        }
        drop(slot);
        result
    }
}

// A DLL static has no automatic destructor on unload. Retire the weak
// allocation on last drop, without blocking an STA or evicting newer data.
pub(super) fn forget(data: &Data) {
    if let Ok(mut slot) = CACHE.0.try_lock() {
        if std::ptr::eq(slot.as_ptr(), data) {
            *slot = Weak::new();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyink_core::session::Snapshot;
    use std::sync::Barrier;

    #[test]
    fn simultaneous_loads_share_only_while_live() {
        let cache = Cache::default();
        let gate = Barrier::new(8);
        let snapshots = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        gate.wait();
                        let data = cache.decode(b"keyink-v1\na\tone\ttwo\n").unwrap();
                        assert_eq!(data.lookup("a"), ["one", "two"]);
                        data
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|w| w.join().unwrap())
                .collect::<Vec<_>>()
        });
        let first = Arc::downgrade(&snapshots[0]);
        assert!(snapshots.iter().all(|s| Arc::ptr_eq(&snapshots[0], s)));
        drop(snapshots);
        assert!(first.upgrade().is_none());
        let rebuilt = cache.decode(b"keyink-v1\na\tone\ttwo\n").unwrap();
        assert_eq!(rebuilt.lookup("a"), ["one", "two"]);
    }

    #[test]
    fn global_slot_retires_only_its_current_entry() {
        let old = CACHE.decode(b"keyink-v1\na\tone\n").unwrap();
        let new = CACHE.decode(b"keyink-v1\na\ttwo\n").unwrap();
        drop(old);
        let slot = CACHE.0.lock().unwrap();
        assert!(std::ptr::eq(slot.as_ptr(), Arc::as_ptr(&new)));
        drop(slot);
        drop(new);
        assert!(CACHE.0.lock().unwrap().ptr_eq(&Weak::new()));
    }

    #[test]
    fn same_length_replacement_preserves_previous_view() {
        let cache = Cache::default();
        let old = cache.decode(b"keyink-v1\na\tone\n").unwrap();
        let new = cache.decode(b"keyink-v1\na\ttwo\n").unwrap();
        assert!(!Arc::ptr_eq(&old, &new));
        assert!(cache.decode(b"keyink-v1\na\ttwo\ttwo\n").is_none());
        let hit = cache.decode(b"keyink-v1\na\ttwo\n").unwrap();
        assert!(Arc::ptr_eq(&hit, &new));
        assert_eq!(old.lookup("a"), ["one"]);
        assert_eq!(new.lookup("a"), ["two"]);
    }
}
