//! One directory notification per active DLL and user path. No host objects here.
use super::{Handle, fixed};
use keyink_windows::settings::{Settings, user_path};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Arc, Mutex, Weak};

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
mod diagnostics {
    use std::sync::atomic::{AtomicU32, Ordering};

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

static SHARED: Mutex<Weak<Feed>> = Mutex::new(Weak::new());

pub(in crate::keys) struct Feed {
    path: PathBuf,
    value: Arc<Mutex<Settings>>,
    stop: Arc<OwnedHandle>,
}

impl Feed {
    pub(in crate::keys) fn current(&self) -> Option<Settings> {
        self.value.try_lock().ok().map(|s| *s)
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
    value: Arc<Mutex<Settings>>,
    stop: Arc<OwnedHandle>,
    notification: Option<Notification>,
}

pub(super) fn connect() -> (Settings, Option<Arc<Feed>>, Option<Watch>) {
    let Some(path) = user_path().ok().filter(|p| fixed(p).is_some()) else {
        return (Settings::default(), None, None);
    };
    // Only loader callbacks take this lock. Never hold the publication lock during I/O.
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(feed) = shared.upgrade().filter(|feed| feed.path == path) {
        let initial = *feed.value.lock().unwrap_or_else(|e| e.into_inner());
        return (initial, Some(feed), None);
    }
    // Arm before the first read so an atomic replacement cannot fall in between.
    let notification = Notification::open(&path);
    let initial = Settings::load(&path).unwrap_or_default();
    // SAFETY: unnamed, manual-reset event, no inherited handle or security pointer.
    let raw = unsafe { CreateEventW(ptr::null_mut(), 1, 0, ptr::null()) };
    if raw.is_null() {
        return (initial, None, None);
    }
    // SAFETY: exactly one owner for this freshly created event.
    let stop = Arc::new(unsafe { OwnedHandle::from_raw_handle(raw) });
    let value = Arc::new(Mutex::new(initial));
    let feed = Arc::new(Feed {
        path: path.clone(),
        value: value.clone(),
        stop: stop.clone(),
    });
    *shared = Arc::downgrade(&feed);
    let watch = Watch {
        path,
        value,
        stop,
        notification,
    };
    (initial, Some(feed), Some(watch))
}

impl Watch {
    fn reload(&self) {
        // Absence during replace, invalid data and access errors keep the last good value.
        let Some(next) = std::fs::symlink_metadata(&self.path)
            .ok()
            .filter(|meta| meta.is_file())
            .and_then(|_| Settings::read(&self.path).ok())
        else {
            #[cfg(keyink_test_gate)]
            diagnostics::REJECTS.fetch_add(1, std::sync::atomic::Ordering::Release);
            return;
        };
        let mut current = self.value.lock().unwrap_or_else(|e| e.into_inner());
        if next != *current {
            *current = next;
            drop(current);
            #[cfg(keyink_test_gate)]
            diagnostics::CHANGES.fetch_add(1, std::sync::atomic::Ordering::Release);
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
                    let handles = [stop, change.0];
                    match WaitForMultipleObjects(2, handles.as_ptr(), 0, 30000) {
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
