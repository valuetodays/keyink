//! Diagnostic single-slot handoff. Only the existing watcher may drain it.
use super::{Arc, CreateEventW, Data, Handle, Mutex, OwnedHandle, SetEvent, ptr};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

static DONE: AtomicU64 = AtomicU64::new(0);
static WAIT_NS: AtomicU64 = AtomicU64::new(0);
static THREAD: AtomicU64 = AtomicU64::new(0);
static PEAK: AtomicU64 = AtomicU64::new(0);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

#[unsafe(no_mangle)]
pub extern "system" fn KeyInkTestReclaim(field: u32) -> u64 {
    match field {
        0 => DONE.load(Ordering::Acquire),
        1 => WAIT_NS.load(Ordering::Relaxed),
        2 => THREAD.load(Ordering::Relaxed),
        3 => PEAK.load(Ordering::Relaxed),
        _ => 0,
    }
}

struct State<T> {
    closed: bool,
    item: Option<(T, Instant)>,
}

struct Slot<T>(Mutex<State<T>>);

impl<T> Slot<T> {
    fn new() -> Self {
        Self(Mutex::new(State {
            closed: false,
            item: None,
        }))
    }

    fn offer(&self, value: T, wake: impl FnOnce() -> bool) -> Result<(), T> {
        let Ok(mut state) = self.0.try_lock() else {
            return Err(value);
        };
        // The consumer must acquire this lock after waking, before taking the value.
        if state.closed || state.item.is_some() || !wake() {
            return Err(value);
        }
        state.item = Some((value, Instant::now()));
        PEAK.fetch_max(state.item.as_slice().len() as u64, Ordering::Relaxed);
        Ok(())
    }

    fn drain(&self, close: bool) -> Option<u64> {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        state.closed |= close;
        let (value, submitted) = state.item.take()?;
        let wait = submitted.elapsed().as_nanos() as u64;
        // Keep this independent slot locked through destruction to bound ownership.
        drop(value);
        drop(state);
        Some(wait)
    }
}

pub(in crate::keys) struct Queue {
    event: OwnedHandle,
    slot: Slot<Arc<Data>>,
}

impl Queue {
    pub(super) fn open() -> Option<Arc<Self>> {
        // SAFETY: unnamed auto-reset event, initially clear, no inherited handle.
        let raw = unsafe { CreateEventW(ptr::null_mut(), 0, 0, ptr::null()) };
        if raw.is_null() {
            return None;
        }
        Some(Arc::new(Self {
            // SAFETY: sole owner of the new event, shared via Arc.
            event: unsafe { OwnedHandle::from_raw_handle(raw) },
            slot: Slot::new(),
        }))
    }

    pub(super) fn handle(&self) -> Handle {
        self.event.as_raw_handle()
    }

    pub(super) fn submit(&self, data: Arc<Data>) {
        // SAFETY: both producer and waiting callback retain the queue.
        let wake = || unsafe { SetEvent(self.handle()) != 0 };
        let result = self.slot.offer(data, wake);
        // A rejected value drops here after the guard has been released.
        drop(result);
    }

    pub(super) fn drain(&self, close: bool) {
        if let Some(wait) = self.slot.drain(close) {
            // SAFETY: no arguments or borrowed handles.
            let thread = unsafe { GetCurrentThreadId() };
            THREAD.store(u64::from(thread), Ordering::Relaxed);
            WAIT_NS.store(wait, Ordering::Relaxed);
            DONE.fetch_add(1, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;

    struct Count(Arc<AtomicU64>);

    impl Drop for Count {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[test]
    fn empty_full_failed_wake_contention_and_close() {
        let slot = Slot::new();
        let drops = Arc::new(AtomicU64::new(0));
        let item = || Count(drops.clone());
        assert_eq!(slot.drain(false), None);
        let refused = slot.offer(item(), || false);
        assert!(refused.is_err());
        assert_eq!(drops.load(Ordering::Relaxed), 0);
        drop(refused);
        let held = slot.0.lock().unwrap();
        assert!(slot.offer(item(), || unreachable!()).is_err());
        drop(held);
        assert!(slot.offer(item(), || true).is_ok());
        assert!(slot.offer(item(), || unreachable!()).is_err());
        assert_eq!(drops.load(Ordering::Relaxed), 3);
        assert!(slot.drain(true).is_some());
        assert!(slot.offer(item(), || unreachable!()).is_err());
        assert_eq!(slot.drain(true), None);
        assert_eq!(drops.load(Ordering::Relaxed), 5);
    }

    #[test]
    fn close_during_submission_drains_once() {
        let slot = Slot::new();
        let barrier = Barrier::new(2);
        let drops = Arc::new(AtomicU64::new(0));
        std::thread::scope(|scope| {
            let worker = scope.spawn(|| {
                barrier.wait();
                assert!(slot.drain(true).is_some());
            });
            let result = slot.offer(Count(drops.clone()), || {
                barrier.wait();
                true
            });
            assert!(result.is_ok());
            worker.join().unwrap();
        });
        assert_eq!(slot.drain(false), None);
        assert_eq!(drops.load(Ordering::Relaxed), 1);
    }
}
