//! STA-only TSF callbacks. Only the SDK harness opts in to synthetic input.
pub(super) mod edit;

use super::*;
use keyink_input_probe::{Action, Key, Session};
use std::sync::atomic::{AtomicBool, AtomicPtr};

pub(super) const SINK: Guid = Guid(0xaa80_e7f5, 0x2021, 0x11d2, TSF_SUFFIX);
const MANAGER: Guid = Guid(0xaa80_e7f0, 0x2021, 0x11d2, TSF_SUFFIX);
const MARKER_TAIL: [u8; 8] = [0x98, 0x22, 0x11, 0x35, 0xaa, 0x4c, 0x14, 0x5f];
const MARKER: Guid = Guid(0x4412_34c1, 0xa597, 0x45d0, MARKER_TAIL);

#[repr(C)]
struct ManagerTable {
    base: UnknownTable,
    advise: unsafe extern "system" fn(This, u32, This, i32) -> i32,
    unadvise: unsafe extern "system" fn(This, u32) -> i32,
}

type KeyFn = unsafe extern "system" fn(This, This, usize, isize, *mut i32) -> i32;

#[repr(C)]
pub(super) struct SinkTable {
    base: UnknownTable,
    focus: unsafe extern "system" fn(This, i32) -> i32,
    test_down: KeyFn,
    test_up: KeyFn,
    down: KeyFn,
    up: KeyFn,
    preserved: unsafe extern "system" fn(This, This, *const Guid, *mut i32) -> i32,
}

pub(super) static TABLE: SinkTable = SinkTable {
    base: UnknownTable {
        query: sink_query,
        add_ref: sink_add,
        release: sink_release,
    },
    focus,
    test_down,
    test_up: up,
    down,
    up,
    preserved,
};

// SAFETY: COM provides a live pointer to Object.sink, never the primary pointer.
unsafe fn owner(sink: This) -> This {
    unsafe { sink.byte_sub(std::mem::offset_of!(Object, sink)) }
}

unsafe extern "system" fn sink_query(sink: This, iid: *const Guid, out: Output) -> i32 {
    unsafe { query(owner(sink), iid, out) }
}

unsafe extern "system" fn sink_add(sink: This) -> u32 {
    unsafe { add_ref(owner(sink)) }
}

unsafe extern "system" fn sink_release(sink: This) -> u32 {
    unsafe { release(owner(sink)) }
}

// Only read the foreign interface's vtable, never interpret it as a Rust Object.
unsafe fn table<T>(interface: This) -> *const T {
    unsafe { *interface.cast::<*const T>() }
}

struct Owned(This);

impl Owned {
    unsafe fn get(source: This, id: &Guid) -> Result<Self, i32> {
        let mut result = ptr::null_mut();
        let hr = unsafe { ((*table::<UnknownTable>(source)).query)(source, id, &mut result) };
        if hr != S_OK || result.is_null() {
            return Err(if hr == S_OK { E_NOINTERFACE } else { hr });
        }
        Ok(Self(result.cast()))
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: each successful QueryInterface transfers one reference.
        unsafe { ((*table::<UnknownTable>(self.0)).release)(self.0) };
    }
}

#[derive(Default)]
pub(super) struct Keys {
    manager: AtomicPtr<Object>,
    focused: AtomicBool,
    changing: AtomicBool,
    input: Mutex<Input>,
}

#[derive(Default)]
struct Input {
    session: Session,
    context: Option<Owned>,
}

impl Keys {
    fn clear(&self) {
        let mut input = self.input.lock().unwrap_or_else(|e| e.into_inner());
        input.session.reset_context();
        let old = input.context.take();
        drop(input);
        drop(old);
    }
}

// Called with the processor and manager borrowed for this STA invocation.
// The manager holds the sink until Unadvise. No mutex spans foreign code.
pub(super) unsafe fn start(this: This, thread: This, client: u32) -> i32 {
    let obj = unsafe { &*this };
    let keys = &obj.keys;
    if obj.client.load(Ordering::Acquire) != 0 || keys.changing.swap(true, Ordering::AcqRel) {
        return E_UNEXPECTED;
    }
    let result = match unsafe { Owned::get(thread, &MANAGER) } {
        Err(hr) => hr,
        Ok(manager) => {
            let api = unsafe { &*table::<ManagerTable>(manager.0) };
            let sink = unsafe { ptr::addr_of_mut!((*this).sink).cast() };
            keys.focused.store(true, Ordering::Release);
            let hr = unsafe { (api.advise)(manager.0, client, sink, 1) };
            if hr == S_OK {
                keys.manager.store(manager.0, Ordering::Release);
                std::mem::forget(manager);
                obj.client.store(client, Ordering::Release);
                #[cfg(debug_assertions)]
                ACTIVE.with(|cell| cell.set(this));
            } else {
                keys.focused.store(false, Ordering::Release);
            }
            hr
        }
    };
    keys.changing.store(false, Ordering::Release);
    result
}

pub(super) unsafe fn stop(this: This) -> i32 {
    let obj = unsafe { &*this };
    let keys = &obj.keys;
    if keys.changing.swap(true, Ordering::AcqRel) {
        return E_UNEXPECTED;
    }
    let manager = keys.manager.load(Ordering::Acquire);
    let client = obj.client.load(Ordering::Acquire);
    keys.focused.store(false, Ordering::Release);
    keys.clear();
    let mut hr = S_FALSE;
    if !manager.is_null() {
        let api = unsafe { &*table::<ManagerTable>(manager) };
        hr = unsafe { (api.unadvise)(manager, client) };
        if hr == S_OK || hr == 0x8004_0200_u32 as i32 {
            keys.manager.store(ptr::null_mut(), Ordering::Release);
            obj.client.store(0, Ordering::Release);
            #[cfg(debug_assertions)]
            forget_active(this);
            drop(Owned(manager));
        }
    }
    keys.changing.store(false, Ordering::Release);
    hr
}

unsafe extern "system" fn focus(sink: This, foreground: i32) -> i32 {
    let keys = unsafe { &(*owner(sink)).keys };
    keys.focused.store(foreground != 0, Ordering::Release);
    keys.clear();
    S_OK
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetKeyState(key: i32) -> i16;
}

fn map(key: usize, flags: isize) -> Key {
    // Query only modifier state on this thread's input queue.
    let modified = [0x10, 0x11, 0x12, 0x5b, 0x5c]
        .iter()
        .any(|&vk| unsafe { GetKeyState(vk) < 0 });
    if modified || flags & (1 << 29) != 0 {
        return Key::Shortcut;
    }
    match key {
        0x41 => Key::A,
        0x20 => Key::Space,
        0x1b => Key::Escape,
        0x08 => Key::Backspace,
        _ => Key::Other,
    }
}

// SAFETY: the host supplies a writable BOOL and a borrowed context, or null.
// Probe calls never advance a prefix. Reject ordinary desktop contexts.
unsafe fn handle(sink: This, ctx: This, key: Key, eaten: *mut i32, test: bool) -> i32 {
    if eaten.is_null() {
        return E_POINTER;
    }
    unsafe { eaten.write(0) };
    let obj = unsafe { &*owner(sink) };
    let keys = &obj.keys;
    if obj.client.load(Ordering::Acquire) == 0 {
        return S_OK;
    }
    if ctx.is_null() {
        keys.clear();
        return S_OK;
    }
    let Ok(marker) = (unsafe { Owned::get(ctx, &MARKER) }) else {
        keys.clear();
        return S_OK;
    };
    if !keys.focused.load(Ordering::Acquire) || keys.changing.load(Ordering::Acquire) {
        return S_OK;
    }
    let mut input = keys.input.lock().unwrap_or_else(|e| e.into_inner());
    let same = input.context.as_ref().is_some_and(|x| x.0 == marker.0);
    if test {
        let accept = if same {
            input.session.would_handle(key)
        } else {
            key == Key::A
        };
        // A negative TSF probe has no corresponding OnKeyDown. Cancel an
        // unfinished sequence without advancing it or consuming this key.
        if !accept {
            input.session.reset_context();
        }
        unsafe { eaten.write(i32::from(accept)) };
        return S_OK;
    }
    let mut previous = None;
    if !same {
        input.session.reset_context();
        previous = input.context.replace(marker);
    }
    let action = input.session.press(key);
    drop(input);
    drop(previous);
    let accept = match action {
        Action::Pass => false,
        Action::Consumed => true,
        Action::RequestEdit(token) => {
            // SAFETY: both host references remain valid during OnKeyDown.
            let written = unsafe { edit::submit(owner(sink), ctx, token) };
            if !written {
                // Retire just this request, never a reentrant new session.
                let mut input = keys.input.lock().unwrap_or_else(|e| e.into_inner());
                input.session.complete(token, |_| false);
            }
            written
        }
    };
    unsafe { eaten.write(i32::from(accept)) };
    S_OK
}

unsafe extern "system" fn test_down(s: This, c: This, k: usize, l: isize, e: *mut i32) -> i32 {
    unsafe { handle(s, c, map(k, l), e, true) }
}

unsafe extern "system" fn down(s: This, c: This, k: usize, l: isize, e: *mut i32) -> i32 {
    unsafe { handle(s, c, map(k, l), e, false) }
}

unsafe extern "system" fn up(_: This, _: This, _: usize, _: isize, e: *mut i32) -> i32 {
    if e.is_null() {
        return E_POINTER;
    }
    unsafe { e.write(0) };
    S_OK
}

unsafe extern "system" fn preserved(s: This, c: This, _: *const Guid, e: *mut i32) -> i32 {
    let result = unsafe { up(s, c, 0, 0, e) };
    if result == S_OK {
        unsafe { (*owner(s)).keys.clear() };
    }
    result
}

// Debug harness only: resolve the sink TSF activated on this STA. The advised
// manager owns the interface until unadvise. Never expose a cross-thread pointer.
#[cfg(debug_assertions)]
thread_local! {
    static ACTIVE: std::cell::Cell<This> = const { std::cell::Cell::new(ptr::null_mut()) };
}

/// # Safety
/// Caller provides a writable pointer slot on the activating STA.
#[cfg(debug_assertions)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn KeyInkProbeSink(out: Output) -> i32 {
    if out.is_null() {
        return E_POINTER;
    }
    let this = ACTIVE.with(|cell| cell.get());
    if this.is_null() {
        unsafe { out.write(ptr::null_mut()) };
        return E_UNEXPECTED;
    }
    unsafe { query(this, &SINK, out) }
}

#[cfg(debug_assertions)]
pub(super) fn forget_active(this: This) {
    let _ = ACTIVE.try_with(|cell| {
        if cell.get() == this {
            cell.set(ptr::null_mut());
        }
    });
}
