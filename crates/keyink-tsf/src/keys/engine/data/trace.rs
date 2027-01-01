//! One isolated diagnostic DLL. Record STA input and teardown separately.
use std::sync::atomic::{AtomicU64, Ordering};

static COUNT: AtomicU64 = AtomicU64::new(0);
static START: AtomicU64 = AtomicU64::new(0);
static END: AtomicU64 = AtomicU64::new(0);
static THREAD: AtomicU64 = AtomicU64::new(0);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn QueryPerformanceCounter(value: *mut i64) -> i32;
    fn GetCurrentThreadId() -> u32;
}

fn clock() -> u64 {
    let mut value = 0;
    // SAFETY: writable stack storage valid for the synchronous call.
    unsafe { QueryPerformanceCounter(&mut value) };
    value as u64
}

pub(super) fn release<T>(data: &super::Data, value: T) {
    // SAFETY: no arguments or handles, reports only the caller.
    let thread = unsafe { GetCurrentThreadId() };
    let start = clock();
    drop(value);
    let end = clock();
    START.store(start, Ordering::Relaxed);
    END.store(end, Ordering::Relaxed);
    THREAD.store(u64::from(thread), Ordering::Relaxed);
    COUNT.fetch_add(1, Ordering::Release);
    crate::keys::loader::watch::diagnostics::record(data, start, end, thread);
}

#[unsafe(no_mangle)]
pub extern "system" fn KeyInkTestDrop(field: u32) -> u64 {
    match field {
        0 => COUNT.load(Ordering::Acquire),
        1 => START.load(Ordering::Relaxed),
        2 => END.load(Ordering::Relaxed),
        3 => THREAD.load(Ordering::Relaxed),
        _ => 0,
    }
}
