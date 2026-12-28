//! One background read per unbound processor. No COM or HWND crosses threads.
use super::engine::{Data, Engine};
use sha2::{Digest, Sha256};
use std::ffi::{OsString, c_void};
use std::fs::File;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

pub(super) type Slot = Arc<OnceLock<Option<Arc<Data>>>>;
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
    let result = std::panic::catch_unwind(|| discover(job.module)).unwrap_or(None);
    let ready = result.is_some();
    if job.output.set(result).is_ok() && ready {
        READY.fetch_add(1, Ordering::Release);
    }
}

// Only compiled by the isolated first-key replay. Never wait on the STA.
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
    read(&dir.join("keyink.snapshot")).or_else(|| read(&dir.join("keyink-base.snapshot")))
}

fn read(path: &Path) -> Option<Arc<Data>> {
    const LIMIT: u64 = 8 * 1024 * 1024 + 32;
    let file = File::options()
        .read(true)
        .custom_flags(0x0020_0000) // FILE_FLAG_OPEN_REPARSE_POINT
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > LIMIT {
        return None;
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 != meta.len() || bytes.len() <= 32 {
        return None;
    }
    let (digest, body) = bytes.split_at(32);
    if &Sha256::digest(body)[..] != digest || !body.ends_with(b"\n") {
        return None;
    }
    Engine::decode(body)
}
