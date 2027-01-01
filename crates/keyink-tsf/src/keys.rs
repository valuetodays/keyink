//! STA only. The owner is pinned by the advised sink until unsubscription.
mod context;
mod engine;
mod keyboard;
mod loader;

use super::*;
use keyink_windows::settings::Settings;
use std::sync::atomic::{AtomicBool, AtomicPtr};

pub(super) const SINK: Guid = Guid(0xaa80_e7f5, 0x2021, 0x11d2, TSF_SUFFIX);
const THREAD: Guid = Guid(0xaa80_e801, 0x2021, 0x11d2, TSF_SUFFIX);
const MANAGER: Guid = Guid(0xaa80_e7f0, 0x2021, 0x11d2, TSF_SUFFIX);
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
    test_down: predict,
    test_up: predict_up,
    down: inspect,
    up: release_key,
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
            if hr == S_OK {
                return Err(E_NOINTERFACE);
            }
            return Err(hr);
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
    inspecting: AtomicBool,
    epoch: AtomicU32,
    // Equality token only. Never dereference or send messages to a saved HWND.
    window: std::cell::Cell<usize>,
    engine: std::cell::Cell<Option<engine::Engine>>,
    bound: std::cell::Cell<bool>,
    automatic: std::cell::OnceCell<loader::Slot>,
}

impl Keys {
    fn invalidate(&self) {
        self.window.set(0);
        self.epoch.fetch_add(1, Ordering::AcqRel);
        if let Some(mut engine) = self.engine.take() {
            engine.blur();
            self.engine.set(Some(engine));
        }
    }

    fn preferences(&self) -> Option<(Settings, std::sync::Arc<engine::Data>)> {
        if self.bound.get() {
            return None;
        }
        let (_, _, feed) = self.automatic.get()?.get()?.as_ref()?;
        feed.as_ref()?.current()
    }

    pub(super) fn status(&self) -> i32 {
        if self.bound.get() {
            return 1;
        }
        match self.automatic.get().and_then(|slot| slot.get()) {
            Some(Some(_)) => 1,
            Some(None) => -1,
            None => 0,
        }
    }

    pub(super) fn bind(&self, bytes: &[u8]) -> i32 {
        if self.changing.load(Ordering::Acquire) || self.inspecting.load(Ordering::Acquire) {
            return E_UNEXPECTED;
        }
        let Some(engine) = engine::Engine::decode(bytes).and_then(engine::Engine::from_data) else {
            return E_INVALIDARG;
        };
        self.bound.set(true);
        self.engine.set(Some(engine));
        S_OK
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
                if !keys.bound.get() {
                    keys.automatic.get_or_init(loader::start);
                }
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
    keys.invalidate();
    let manager = keys.manager.load(Ordering::Acquire);
    let client = obj.client.load(Ordering::Acquire);
    keys.focused.store(false, Ordering::Release);
    let mut hr = S_FALSE;
    if !manager.is_null() {
        let api = unsafe { &*table::<ManagerTable>(manager) };
        hr = unsafe { (api.unadvise)(manager, client) };
        if hr == S_OK || hr == 0x8004_0200_u32 as i32 {
            keys.manager.store(ptr::null_mut(), Ordering::Release);
            obj.client.store(0, Ordering::Release);
            drop(Owned(manager));
        }
    }
    keys.changing.store(false, Ordering::Release);
    hr
}

unsafe extern "system" fn focus(sink: This, foreground: i32) -> i32 {
    let keys = unsafe { &(*owner(sink)).keys };
    keys.invalidate();
    keys.focused.store(foreground != 0, Ordering::Release);
    S_OK
}

// SAFETY: TSF borrows both interfaces for this callback. Guard reentry
// without holding a mutex during host calls. Keep only an opaque focus token.
unsafe extern "system" fn predict(s: This, c: This, vk: usize, lp: isize, e: *mut i32) -> i32 {
    unsafe { route(s, c, Stroke::new(vk, lp, Phase::Test), e) }
}

unsafe extern "system" fn predict_up(s: This, c: This, vk: usize, lp: isize, e: *mut i32) -> i32 {
    unsafe { route(s, c, Stroke::new(vk, lp, Phase::TestUp), e) }
}

unsafe extern "system" fn inspect(s: This, c: This, vk: usize, lp: isize, e: *mut i32) -> i32 {
    unsafe { route(s, c, Stroke::new(vk, lp, Phase::Down), e) }
}

unsafe extern "system" fn release_key(s: This, c: This, vk: usize, lp: isize, e: *mut i32) -> i32 {
    unsafe { route(s, c, Stroke::new(vk, lp, Phase::Up), e) }
}

#[derive(Clone, Copy)]
enum Phase {
    Test,
    TestUp,
    Down,
    Up,
}

#[derive(Clone, Copy)]
struct Stroke {
    vk: usize,
    flags: isize,
    phase: Phase,
}

impl Stroke {
    fn new(vk: usize, flags: isize, phase: Phase) -> Self {
        Self { vk, flags, phase }
    }
}

unsafe fn route(s: This, ctx: This, stroke: Stroke, e: *mut i32) -> i32 {
    let phase = stroke.phase;
    let vk = stroke.vk;
    let hr = unsafe { pass(s, ctx, 0, 0, e) };
    if hr != S_OK {
        return hr;
    }
    let keys = unsafe { &(*owner(s)).keys };
    if ctx.is_null() {
        keys.invalidate();
        return S_OK;
    }
    if matches!(phase, Phase::TestUp) && !stroke.shift() {
        return S_OK;
    }
    let manager = keys.manager.load(Ordering::Acquire);
    if manager.is_null()
        || !keys.focused.load(Ordering::Acquire)
        || keys.changing.load(Ordering::Acquire)
        || keys.inspecting.swap(true, Ordering::AcqRel)
    {
        return S_OK;
    }
    let client = unsafe { (*owner(s)).client.load(Ordering::Acquire) };
    let action = std::panic::AssertUnwindSafe(|| {
        let window = context::focused_window();
        if keys.window.get() != window {
            keys.invalidate();
            keys.window.set(window);
        }
        let epoch = keys.epoch.load(Ordering::Acquire);
        let mut engine = keys.engine.take();
        if engine.is_none() && matches!(phase, Phase::Test) && !keys.bound.get() {
            if let Some(Some((data, settings, _))) =
                keys.automatic.get().and_then(|slot| slot.get())
            {
                #[cfg(not(all(keyink_test_gate, feature = "handoff")))]
                {
                    engine = engine::Engine::configured(data.clone(), *settings);
                }
                #[cfg(all(keyink_test_gate, feature = "handoff"))]
                if let Ok(mut initial) = data.try_lock() {
                    if let Some(snapshot) = initial.as_ref() {
                        engine = engine::Engine::configured(snapshot.clone(), *settings);
                        if engine.is_some() {
                            *initial = None;
                        }
                    }
                }
            }
        }
        let release = matches!(phase, Phase::Up) && !stroke.shift();
        let down = matches!(phase, Phase::Down);
        let access = if release {
            None
        } else {
            unsafe { context::inspect(keys, manager, ctx, client, None, None) }
        };
        let mut consumed = false;
        if let Some(input) = &mut engine {
            if release {
                unsafe { input.present(keys, ctx, client, vk, true) };
            } else if access == Some(keyink_windows::Access::Editable)
                && epoch == keys.epoch.load(Ordering::Acquire)
            {
                consumed = unsafe { input.dispatch(owner(s), ctx, client, stroke) };
                if down && consumed && epoch == keys.epoch.load(Ordering::Acquire) {
                    unsafe { input.present(keys, ctx, client, vk, false) };
                }
            } else {
                input.reset();
            }
            if epoch != keys.epoch.load(Ordering::Acquire) {
                input.reset();
            }
        }
        keys.engine.set(engine);
        consumed
    });
    if std::panic::catch_unwind(action).unwrap_or(false) {
        unsafe { e.write(1) };
    }
    keys.inspecting.store(false, Ordering::Release);
    S_OK
}

// Default to pass-through before evaluating the current context.
// SAFETY: TSF supplies a writable BOOL for this invocation only.
unsafe extern "system" fn pass(_: This, _: This, _: usize, _: isize, e: *mut i32) -> i32 {
    if e.is_null() {
        return E_POINTER;
    }
    unsafe { e.write(0) };
    S_OK
}

unsafe extern "system" fn preserved(s: This, c: This, _: *const Guid, e: *mut i32) -> i32 {
    unsafe { pass(s, c, 0, 0, e) }
}
