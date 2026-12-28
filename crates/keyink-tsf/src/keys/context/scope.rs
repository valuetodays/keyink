//! Synchronous metadata reads and STA edit sessions. No selection range is cached.
use super::*;

const EDIT: Guid = Guid(0xaa80_e803, 0x2021, 0x11d2, TSF_SUFFIX);
const PROPERTY: Guid = Guid(
    0x1713_dd5a,
    0x68e7,
    0x4a5b,
    [0x9a, 0xf6, 0x59, 0x2a, 0x59, 0x5c, 0x77, 0x8d],
);
const SCOPE: Guid = Guid(
    0xfde1_eaee,
    0x6924,
    0x4cdf,
    [0x91, 0xe7, 0xda, 0x38, 0xcf, 0xf5, 0x55, 0x9d],
);

#[repr(C)]
struct Selection {
    range: This,
    end: i32,
    interim: i32,
}

#[repr(C)]
struct Context {
    base: UnknownTable,
    request: unsafe extern "system" fn(This, u32, This, u32, *mut i32) -> i32,
    in_write: *const c_void,
    selection: unsafe extern "system" fn(This, u32, u32, u32, *mut Selection, *mut u32) -> i32,
    unused: [*const c_void; 7],
    property: Query,
}

#[repr(C)]
struct Property {
    unused: [*const c_void; 5],
    value: unsafe extern "system" fn(This, u32, This, *mut Variant) -> i32,
}

#[repr(C)]
struct Scope {
    base: UnknownTable,
    scopes: unsafe extern "system" fn(This, *mut *mut i32, *mut u32) -> i32,
}

// VARIANT has an eight-byte tag header followed by a two-pointer union.
#[repr(C, align(8))]
struct Variant {
    header: [u16; 4],
    data: [*mut c_void; 2],
}

#[link(name = "oleaut32")]
unsafe extern "system" {
    fn VariantClear(value: *mut Variant) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(value: *mut c_void);
}

impl Drop for Variant {
    fn drop(&mut self) {
        // SAFETY: initialized to VT_EMPTY, then populated by GetValue.
        unsafe { VariantClear(self) };
    }
}

fn classify(values: &[i32]) -> Access {
    if values.iter().any(|v| matches!(v, 31 | 61 | 63..=66)) {
        return Access::Sensitive;
    }
    if !values.is_empty() && values.iter().all(|v| matches!(v, 0 | 57 | 58 | 68)) {
        return Access::Editable;
    }
    Access::Unknown
}

// SAFETY: TSF supplies a live context and a read cookie valid only here.
// Successful COM outputs transfer one reference. Read the property only.
pub(super) unsafe fn read(
    ctx: This,
    cookie: u32,
    layout: Option<&std::cell::Cell<Option<Layout>>>,
) -> Option<Access> {
    let api = unsafe { &*table::<Context>(ctx) };
    let mut selection = Selection {
        range: ptr::null_mut(),
        end: 0,
        interim: 0,
    };
    let mut fetched = 0;
    let hr = unsafe { (api.selection)(ctx, cookie, u32::MAX, 1, &mut selection, &mut fetched) };
    if hr < 0 || selection.range.is_null() {
        return None;
    }
    let range = Owned(selection.range);
    if hr != S_OK || fetched != 1 || selection.interim != 0 {
        return None;
    }
    let mut raw = ptr::null_mut();
    if unsafe { (api.property)(ctx, &PROPERTY, &mut raw) } != S_OK || raw.is_null() {
        return None;
    }
    let property = Owned(raw.cast());
    let get = unsafe { (*table::<Property>(property.0)).value };
    let mut value = Variant {
        header: [0; 4],
        data: [ptr::null_mut(); 2],
    };
    if unsafe { get(property.0, cookie, range.0, &mut value) } != S_OK
        || value.header[0] != 13
        || value.data[0].is_null()
    {
        return None;
    }
    let scope = unsafe { Owned::get(value.data[0].cast(), &SCOPE) }.ok()?;
    let get = unsafe { (*table::<Scope>(scope.0)).scopes };
    let mut data = ptr::null_mut();
    let mut count = 0;
    let hr = unsafe { get(scope.0, &mut data, &mut count) };
    if hr < 0 || data.is_null() {
        return None;
    }
    let mut result = Access::Unknown;
    if hr == S_OK && (1..=64).contains(&count) {
        // SAFETY: GetInputScopes owns a CoTaskMem array of count InputScopes.
        result = classify(unsafe { std::slice::from_raw_parts(data, count as usize) });
    }
    unsafe { CoTaskMemFree(data.cast()) };
    if result == Access::Editable {
        if let Some(output) = layout {
            output.set(unsafe { locate(ctx, cookie, range.0) });
        }
    }
    Some(result)
}

#[repr(C)]
struct EditApi {
    base: UnknownTable,
    run: unsafe extern "system" fn(This, u32) -> i32,
}

#[repr(C)]
struct Request {
    api: &'static EditApi,
    refs: AtomicU32,
    context: AtomicPtr<Object>,
    result: AtomicU32,
    write: AtomicPtr<Write>,
    selection: std::cell::Cell<Option<SelectionEdit>>,
    queued: AtomicBool,
    measure: bool,
    layout: std::cell::Cell<Option<Layout>>,
}

static API: EditApi = EditApi {
    base: UnknownTable {
        query: identify,
        add_ref: retain,
        release: free,
    },
    run,
};

// SAFETY: self is the live COM request, never a processor. Its primary
// interface and IUnknown share one identity. No locks span COM calls.
unsafe extern "system" fn identify(this: This, iid: *const Guid, out: Output) -> i32 {
    let id = match unsafe { prepare(iid, out) } {
        Ok(id) => id,
        Err(hr) => return hr,
    };
    if id != UNKNOWN && id != EDIT {
        return E_NOINTERFACE;
    }
    unsafe {
        retain(this);
        out.write(this.cast());
    }
    S_OK
}

unsafe extern "system" fn retain(this: This) -> u32 {
    let refs = unsafe { &(*this.cast::<Request>()).refs };
    let old = refs.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1));
    old.unwrap_or(u32::MAX).saturating_add(1)
}

unsafe extern "system" fn free(this: This) -> u32 {
    let refs = unsafe { &(*this.cast::<Request>()).refs };
    let old = refs.fetch_update(Ordering::AcqRel, Ordering::Relaxed, |n| match n {
        u32::MAX | 0 => None,
        _ => Some(n - 1),
    });
    match old {
        Ok(1) => {
            // SAFETY: reclaim only on the final Release.
            unsafe { drop(Box::from_raw(this.cast::<Request>())) };
            let mut module = state();
            module.objects = module.objects.saturating_sub(1);
            0
        }
        Ok(n) => n - 1,
        Err(n) => n,
    }
}

unsafe extern "system" fn run(this: This, cookie: u32) -> i32 {
    let request = unsafe { &*this.cast::<Request>() };
    if let Some(selection) = request.selection.take() {
        let queued = request.queued.load(Ordering::Acquire);
        let action = std::panic::AssertUnwindSafe(|| unsafe { selection.finish(cookie, queued) });
        let result = std::panic::catch_unwind(action).unwrap_or(0);
        request.result.store(result, Ordering::Release);
        return S_OK;
    }
    let ctx = request.context.swap(ptr::null_mut(), Ordering::AcqRel);
    if ctx.is_null() {
        return E_UNEXPECTED;
    }
    let write = request.write.swap(ptr::null_mut(), Ordering::AcqRel);
    if !write.is_null() {
        // SAFETY: synchronous callback on the calling STA, payload detached once.
        let result = unsafe { apply(ctx, cookie, &*write) };
        request.result.store(result, Ordering::Release);
        return S_OK;
    }
    let output = request.measure.then_some(&request.layout);
    let access = unsafe { read(ctx, cookie, output) };
    let code = match access {
        Some(Access::Editable) => 1,
        Some(Access::Sensitive) => 2,
        _ => 0,
    };
    request.result.store(code, Ordering::Release);
    S_OK
}

// SAFETY: same STA. TF_ES_SYNC | TF_ES_READ borrows ctx through this call.
// Detach before returning even if the host retains an extra callback reference.
unsafe fn invoke(
    ctx: This,
    client: u32,
    write: *mut Write,
    layout: Option<&mut Option<Layout>>,
) -> u32 {
    let mut flags = 3;
    if !write.is_null() {
        flags = 7;
    }
    let request = Box::new(Request {
        api: &API,
        refs: AtomicU32::new(1),
        context: AtomicPtr::new(ctx),
        result: AtomicU32::new(0),
        write: AtomicPtr::new(write),
        selection: std::cell::Cell::new(None),
        measure: layout.is_some(),
        layout: std::cell::Cell::new(None),
        queued: AtomicBool::new(false),
    });
    {
        let mut module = state();
        module.objects = module.objects.saturating_add(1);
    }
    let raw = Box::into_raw(request);
    let mut session = E_UNEXPECTED;
    let get = unsafe { (*table::<Context>(ctx)).request };
    let hr = unsafe { get(ctx, client, raw.cast(), flags, &mut session) };
    let request = unsafe { &*raw };
    request.context.store(ptr::null_mut(), Ordering::Release);
    request.write.store(ptr::null_mut(), Ordering::Release);
    let result = request.result.load(Ordering::Acquire);
    if let Some(output) = layout {
        *output = request.layout.take();
    }
    unsafe { free(raw.cast()) };
    // A completed insert must not be retried even on inconsistent outer status.
    if result == 3 || result == 4 || (hr == S_OK && session == S_OK) {
        return result;
    }
    0
}

pub(super) unsafe fn check(ctx: This, client: u32, layout: Option<&mut Option<Layout>>) -> Access {
    match unsafe { invoke(ctx, client, ptr::null_mut(), layout) } {
        1 => Access::Editable,
        2 => Access::Sensitive,
        _ => Access::Unknown,
    }
}

const INSERT: Guid = Guid(
    0x55ce_16ba,
    0x3014,
    0x41c1,
    [0x9c, 0xeb, 0xfa, 0xde, 0x14, 0x46, 0xac, 0x6c],
);

#[repr(C)]
struct InsertApi {
    base: UnknownTable,
    insert: unsafe extern "system" fn(This, u32, u32, *const u16, i32, Output) -> i32,
}

struct Write {
    keys: *const Keys,
    epoch: u32,
    units: *const u16,
    len: i32,
}

// SAFETY: keys and UTF-16 buffer are borrowed until synchronous return only.
// Recheck the original context and scope under the actual write cookie.
unsafe fn apply(ctx: This, cookie: u32, write: &Write) -> u32 {
    let keys = unsafe { &*write.keys };
    let Ok(target) = (unsafe { Owned::get(ctx, &INSERT) }) else {
        return 0;
    };
    let manager = keys.manager.load(Ordering::Acquire);
    if manager.is_null() || keys.epoch.load(Ordering::Acquire) != write.epoch {
        return 0;
    }
    let access = unsafe { inspect(keys, manager, ctx, 0, Some(cookie), None) };
    if access != Some(Access::Editable) || keys.epoch.load(Ordering::Acquire) != write.epoch {
        return 0;
    }
    let call = unsafe { (*table::<InsertApi>(target.0)).insert };
    let hr = unsafe { call(target.0, cookie, 1, write.units, write.len, ptr::null_mut()) };
    if hr == S_OK {
        return 3;
    }
    4
}

// None revokes the composition. Only a definite writer rejection permits retry.
pub(in crate::keys) unsafe fn insert(
    keys: &Keys,
    ctx: This,
    client: u32,
    units: &[u16],
    len: i32,
) -> Option<bool> {
    let mut payload = Write {
        keys,
        epoch: keys.epoch.load(Ordering::Acquire),
        units: units.as_ptr(),
        len,
    };
    match unsafe { invoke(ctx, client, &mut payload, None) } {
        3 => Some(true),
        4 => Some(false),
        _ => None,
    }
}

// STA-only. Each interface owns a reference until delivery or final Release.
// The driver ticket is weak. No stack pointer, cookie or text survives a call.
struct SelectionEdit {
    processor: Owned,
    context: Owned,
    epoch: u32,
    ticket: keyink_windows::edits::Edit<engine::Data>,
    tail: std::rc::Rc<engine::Batch>,
}

impl SelectionEdit {
    unsafe fn finish(&self, cookie: u32, queued: bool) -> u32 {
        let keys = unsafe { &(*self.processor.0).keys };
        if self.epoch != keys.epoch.load(Ordering::Acquire)
            || self.ticket.queued() != keyink_windows::edits::Reply::Waiting
        {
            return 0;
        }
        // Inline delivery already runs under route's guard.
        if queued && keys.inspecting.swap(true, Ordering::AcqRel) {
            return 0;
        }
        // Drain in admission order under one write cookie. Each apply performs
        // a fresh focus and permission check. No queue borrow crosses COM.
        let tail = self.tail.take();
        let mut result = 0;
        for ticket in std::iter::once(&self.ticket).chain(&tail) {
            result = 0;
            ticket.run(Access::Editable, |units, len| {
                let payload = Write {
                    keys,
                    epoch: self.epoch,
                    units: units.as_ptr(),
                    len,
                };
                result = unsafe { apply(self.context.0, cookie, &payload) };
                result == 3
            });
            if result != 3 {
                break;
            }
        }
        if queued {
            let cancel = result == 0 || (result != 3 && !tail.is_empty());
            if cancel && self.epoch == keys.epoch.load(Ordering::Acquire) {
                keys.invalidate();
            }
            keys.inspecting.store(false, Ordering::Release);
        }
        result
    }
}

// SAFETY: route pins processor and ctx on this STA. Acquire independent refs
// before allowing TSF to defer. Only TF_S_ASYNC authorizes late delivery.
pub(in crate::keys) unsafe fn select(
    processor: This,
    ctx: This,
    client: u32,
    ticket: keyink_windows::edits::Edit<engine::Data>,
    marker: std::rc::Rc<engine::Batch>,
) -> bool {
    const TF_S_ASYNC: i32 = 0x0004_0300;
    let keys = unsafe { &(*processor).keys };
    let epoch = keys.epoch.load(Ordering::Acquire);
    unsafe {
        add_ref(processor);
        ((*table::<UnknownTable>(ctx)).add_ref)(ctx);
    }
    let payload = SelectionEdit {
        processor: Owned(processor),
        context: Owned(ctx),
        epoch,
        ticket,
        tail: marker,
    };
    let raw = Box::into_raw(Box::new(Request {
        api: &API,
        refs: AtomicU32::new(1),
        context: AtomicPtr::new(ptr::null_mut()),
        result: AtomicU32::new(0),
        write: AtomicPtr::new(ptr::null_mut()),
        selection: std::cell::Cell::new(Some(payload)),
        measure: false,
        layout: std::cell::Cell::new(None),
        queued: AtomicBool::new(false),
    }));
    {
        let mut module = state();
        module.objects = module.objects.saturating_add(1);
    }
    let mut session = E_UNEXPECTED;
    let get = unsafe { (*table::<Context>(ctx)).request };
    // TF_ES_READWRITE | TF_ES_ASYNCDONTCARE
    let hr = unsafe { get(ctx, client, raw.cast(), 6, &mut session) };
    let request = unsafe { &*raw };
    let result = request.result.load(Ordering::Acquire);
    let pending = request.selection.take();
    let queued = hr == S_OK && session == TF_S_ASYNC && pending.is_some();
    if queued {
        request.queued.store(true, Ordering::Release);
        request.selection.set(pending);
    }
    unsafe { free(raw.cast()) };
    queued || matches!(result, 3 | 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deny_unknown_empty_and_mixed_private_scopes() {
        assert!(classify(&[0, 57]) == Access::Editable);
        assert!(classify(&[]) == Access::Unknown);
        assert!(classify(&[0, 999]) == Access::Unknown);
        for value in [31, 61, 63, 64, 65, 66] {
            assert!(classify(&[57, value, 0]) == Access::Sensitive);
        }
    }
}
