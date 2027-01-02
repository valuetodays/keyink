//! One directory notification per active DLL and user path. No host objects here.
use super::{Data, Handle, Loaded, fixed, personal};
use keyink_windows::settings::{Settings, user_path};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex, Weak};

#[cfg(all(keyink_test_gate, feature = "reclaim"))]
mod reclaim;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(attr: Handle, manual: i32, set: i32, name: *const u16) -> Handle;
    fn SetEvent(event: Handle) -> i32;
    fn FindFirstChangeNotificationW(path: *const u16, subtree: i32, filter: u32) -> Handle;
    fn FindNextChangeNotification(change: Handle) -> i32;
    fn FindCloseChangeNotification(change: Handle) -> i32;
    fn WaitForMultipleObjects(count: u32, handles: *const Handle, all: i32, ms: u32) -> u32;
    fn WaitForSingleObject(event: Handle, ms: u32) -> u32;
    fn CallbackMayRunLong(instance: Handle) -> i32;
}

#[cfg(keyink_test_gate)]
pub(in crate::keys) mod diagnostics {
    use super::Data;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::{Arc, OnceLock, Weak};

    #[cfg(feature = "paired")]
    pub(super) static BUSY: AtomicBool = AtomicBool::new(false);

    #[cfg(feature = "paired")]
    #[unsafe(no_mangle)]
    pub extern "system" fn KeyInkTestBusy() -> u32 {
        BUSY.store(true, Ordering::Release);
        u32::from(cfg!(feature = "handoff"))
    }

    static TRACK: AtomicBool = AtomicBool::new(false);
    static RETIRED: [OnceLock<Weak<Data>>; 36] = [const { OnceLock::new() }; 36];

    pub(super) fn remember(number: u64, data: &Arc<Data>) {
        if TRACK.load(Ordering::Acquire) && (1..=36).contains(&number) {
            let _ = RETIRED[number as usize - 1].set(Arc::downgrade(data));
        }
    }

    #[cfg(feature = "drop-trace")]
    static TIMES: [OnceLock<[u64; 3]>; 7] = [const { OnceLock::new() }; 7];

    #[cfg(feature = "drop-trace")]
    pub(in crate::keys) fn record(data: &Data, start: u64, end: u64, thread: u32) {
        // The weak references keep their allocations distinct without keeping Data alive.
        for (slot, time) in RETIRED.iter().zip(&TIMES) {
            if let Some(old) = slot.get() {
                if std::ptr::eq(old.as_ptr(), data) {
                    let _ = time.set([start, end, u64::from(thread)]);
                    break;
                }
            }
        }
    }

    #[cfg(feature = "drop-trace")]
    #[unsafe(no_mangle)]
    pub extern "system" fn KeyInkTestRetirement(field: u32) -> u64 {
        TIMES
            .get((field / 3) as usize)
            .and_then(OnceLock::get)
            .map_or(0, |row| row[(field % 3) as usize])
    }

    // One isolated DLL per trial. Zero arms the probe before activation.
    #[unsafe(no_mangle)]
    pub extern "system" fn KeyInkTestRetired(number: u32) -> u32 {
        if number == 0 {
            TRACK.store(true, Ordering::Release);
            return 0;
        }
        match RETIRED.get(number as usize - 1).and_then(OnceLock::get) {
            None => 0,
            Some(data) if data.strong_count() == 0 => 1,
            Some(_) => 2,
        }
    }

    pub(super) static REVISION: AtomicU64 = AtomicU64::new(0);

    #[unsafe(no_mangle)]
    pub extern "system" fn KeyInkTestRevision() -> u64 {
        REVISION.load(Ordering::Acquire)
    }

    pub(super) static CHANGES: AtomicU32 = AtomicU32::new(0);
    pub(super) static REJECTS: AtomicU32 = AtomicU32::new(0);

    #[unsafe(no_mangle)]
    pub extern "system" fn KeyInkTestChanges() -> u32 {
        CHANGES.load(Ordering::Acquire)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn KeyInkTestRejects() -> u32 {
        REJECTS.load(Ordering::Acquire)
    }
}

struct Notification(Handle);

impl Notification {
    fn open(path: &Path) -> Option<Self> {
        let dir = path.parent()?;
        let name: Vec<_> = dir.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: terminated directory name. File names, size and last write only.
        let handle = unsafe { FindFirstChangeNotificationW(name.as_ptr(), 0, 0x19) };
        if handle == -1isize as Handle || handle.is_null() {
            return None;
        }
        Some(Self(handle))
    }
}

impl Drop for Notification {
    fn drop(&mut self) {
        // SAFETY: exclusively owned by this callback, never closed during a wait.
        unsafe { FindCloseChangeNotification(self.0) };
    }
}

struct Live {
    settings: Settings,
    data: Arc<Data>,
    number: u64,
}

static SHARED: Mutex<Weak<Feed>> = Mutex::new(Weak::new());

pub(in crate::keys) struct Feed {
    path: PathBuf,
    base: Arc<Data>,
    value: Arc<Mutex<Live>>,
    stop: Arc<OwnedHandle>,
    #[cfg(all(keyink_test_gate, feature = "reclaim"))]
    queue: Option<Arc<reclaim::Queue>>,
}

impl Feed {
    #[cfg(all(keyink_test_gate, feature = "reclaim"))]
    pub(in crate::keys) fn retire(&self, data: Arc<Data>) {
        if let Some(queue) = &self.queue {
            queue.submit(data);
        }
    }

    pub(in crate::keys) fn current(&self) -> Option<(Settings, Arc<Data>)> {
        // Simulate a publisher holding the value for one nonblocking read.
        #[cfg(all(keyink_test_gate, feature = "paired"))]
        let _publisher = diagnostics::BUSY
            .swap(false, std::sync::atomic::Ordering::AcqRel)
            .then(|| self.value.try_lock().ok());
        let live = self.value.try_lock().ok()?;
        Some((live.settings, live.data.clone()))
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        // SAFETY: the worker holds a distinct Arc until its wait returns.
        unsafe { SetEvent(self.stop.as_raw_handle()) };
    }
}

pub(super) struct Watch {
    path: PathBuf,
    base: Arc<Data>,
    value: Arc<Mutex<Live>>,
    stop: Arc<OwnedHandle>,
    #[cfg(all(keyink_test_gate, feature = "reclaim"))]
    queue: Option<Arc<reclaim::Queue>>,
    notification: Option<Notification>,
}

pub(super) fn connect(base: Arc<Data>) -> (Loaded, Option<Watch>) {
    let Some(path) = user_path().ok().filter(|p| fixed(p).is_some()) else {
        return ((base, Settings::default(), None), None);
    };
    // Only loader callbacks take this lock. Never hold the publication lock during I/O.
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    let matching = |feed: &Arc<Feed>| feed.path == path && Arc::ptr_eq(&feed.base, &base);
    if let Some(feed) = shared.upgrade().filter(matching) {
        let live = feed.value.lock().unwrap_or_else(|e| e.into_inner());
        let initial = (live.data.clone(), live.settings, Some(feed.clone()));
        return (initial, None);
    }
    // Arm before the first read so an atomic replacement cannot fall in between.
    let notification = Notification::open(&path);
    let initial = Settings::load(&path).unwrap_or_default();
    let mut number = 0;
    let mut data = base.clone();
    if let Some(revision) = personal(&path) {
        number = revision.number();
        data = Data::personalize(base.clone(), revision.data());
    }
    // SAFETY: unnamed, manual-reset event, no inherited handle or security pointer.
    let raw = unsafe { CreateEventW(ptr::null_mut(), 1, 0, ptr::null()) };
    if raw.is_null() {
        return ((data, initial, None), None);
    }
    // SAFETY: exactly one owner for this freshly created event.
    let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(raw) });
    let value = Arc::new(Mutex::new(Live {
        settings: initial,
        data: data.clone(),
        number,
    }));
    #[cfg(all(keyink_test_gate, feature = "reclaim"))]
    let queue = reclaim::Queue::open();
    let feed = Arc::new(Feed {
        #[cfg(all(keyink_test_gate, feature = "reclaim"))]
        queue: queue.clone(),
        path: path.clone(),
        base: base.clone(),
        value: value.clone(),
        stop: stop.clone(),
    });
    *shared = Arc::downgrade(&feed);
    let watch = Watch {
        #[cfg(all(keyink_test_gate, feature = "reclaim"))]
        queue,
        path,
        base,
        value,
        stop,
        notification,
    };
    ((data, initial, Some(feed)), Some(watch))
}

#[cfg(all(keyink_test_gate, feature = "reclaim"))]
impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(queue) = &self.queue {
            queue.drain(true);
        }
    }
}

impl Watch {
    fn reload(&self) {
        // Absence during replace, invalid data and access errors keep the last good value.
        let settings = std::fs::symlink_metadata(&self.path)
            .ok()
            .filter(|meta| meta.is_file())
            .and_then(|_| Settings::read(&self.path).ok());
        // Only this worker publishes to its Live value. Build outside the lock.
        let update = personal(&self.path).and_then(|revision| {
            let number = self.value.lock().unwrap_or_else(|e| e.into_inner()).number;
            if revision.number() <= number {
                return None;
            }
            let data = Data::personalize(self.base.clone(), revision.data());
            Some((revision.number(), data))
        });
        let mut current = self.value.lock().unwrap_or_else(|e| e.into_inner());
        let retired = update.map(|(number, data)| {
            #[cfg(keyink_test_gate)]
            diagnostics::remember(current.number, &current.data);
            current.number = number;
            std::mem::replace(&mut current.data, data)
        });
        let changed = settings.filter(|next| *next != current.settings);
        if let Some(next) = changed {
            current.settings = next;
        }
        #[cfg(keyink_test_gate)]
        let published = current.number;
        drop(current);
        drop(retired);
        #[cfg(keyink_test_gate)]
        {
            use std::sync::atomic::Ordering;
            diagnostics::REVISION.store(published, Ordering::Release);
            if changed.is_some() {
                diagnostics::CHANGES.fetch_add(1, Ordering::Release);
            } else if settings.is_none() {
                diagnostics::REJECTS.fetch_add(1, Ordering::Release);
            }
        }
    }

    pub(super) unsafe fn run(mut self, instance: Handle) {
        let stop = self.stop.as_raw_handle();
        // SAFETY: called once on this loader's live, module-pinned threadpool callback.
        unsafe { CallbackMayRunLong(instance) };
        loop {
            // SAFETY: only this worker owns the change notification. Stop has priority.
            unsafe {
                if let Some(change) = &self.notification {
                    #[cfg(not(all(keyink_test_gate, feature = "reclaim")))]
                    let result = WaitForMultipleObjects(2, [stop, change.0].as_ptr(), 0, 30000);
                    #[cfg(all(keyink_test_gate, feature = "reclaim"))]
                    let result = if let Some(queue) = &self.queue {
                        let handles = [stop, change.0, queue.handle()];
                        let result = WaitForMultipleObjects(3, handles.as_ptr(), 0, 30000);
                        if result == 2 {
                            queue.drain(false);
                            continue;
                        }
                        result
                    } else {
                        WaitForMultipleObjects(2, [stop, change.0].as_ptr(), 0, 30000)
                    };
                    match result {
                        1 => {
                            if FindNextChangeNotification(change.0) == 0 {
                                self.notification = None;
                            }
                            // Coalesce temp-file creation, flush and replacement.
                            if WaitForSingleObject(stop, 35) != 258 {
                                return;
                            }
                        }
                        258 => self.notification = Notification::open(&self.path),
                        _ => return,
                    }
                } else {
                    // An unconfigured user may not have a KeyInk directory yet.
                    #[cfg(all(keyink_test_gate, feature = "reclaim"))]
                    if let Some(queue) = &self.queue {
                        let handles = [stop, queue.handle()];
                        match WaitForMultipleObjects(2, handles.as_ptr(), 0, 1000) {
                            1 => {
                                queue.drain(false);
                                continue;
                            }
                            258 => {}
                            _ => return,
                        }
                    } else if WaitForSingleObject(stop, 1000) != 258 {
                        return;
                    }
                    #[cfg(not(all(keyink_test_gate, feature = "reclaim")))]
                    if WaitForSingleObject(stop, 1000) != 258 {
                        return;
                    }
                    self.notification = Notification::open(&self.path);
                }
            }
            self.reload();
        }
    }
}
