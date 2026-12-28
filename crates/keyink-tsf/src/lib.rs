//! KeyInk TSF COM server. Apartment-threaded, with no registration side effects.
#![cfg(windows)]

mod keys;
pub mod popup;

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

const S_OK: i32 = 0;
const S_FALSE: i32 = 1;
const E_INVALIDARG: i32 = 0x8007_0057_u32 as i32;
const E_POINTER: i32 = 0x8000_4003_u32 as i32;
const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;
const E_UNEXPECTED: i32 = 0x8000_ffff_u32 as i32;
const CLASS_E_NOAGGREGATION: i32 = 0x8004_0110_u32 as i32;
const CLASS_E_CLASSNOTAVAILABLE: i32 = 0x8004_0111_u32 as i32;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Guid(u32, u16, u16, [u8; 8]);

const COM_SUFFIX: [u8; 8] = [0xc0, 0, 0, 0, 0, 0, 0, 0x46];
const UNKNOWN: Guid = Guid(0, 0, 0, COM_SUFFIX);
const FACTORY: Guid = Guid(1, 0, 0, COM_SUFFIX);
const SERVICE_SUFFIX: [u8; 8] = [0x81, 0xaa, 0x2d, 0x5e, 0xe7, 0x07, 0xf5, 0x20];
const SERVICE: Guid = Guid(0x3b9a_748e, 0x539a, 0x48be, SERVICE_SUFFIX);

const TSF_SUFFIX: [u8; 8] = [0x93, 0xe0, 0, 0x60, 0xb0, 0x67, 0xb8, 0x6e];
const PROCESSOR: Guid = Guid(0xaa80_e7f7, 0x2021, 0x11d2, TSF_SUFFIX);

type Output = *mut *mut c_void;
type This = *mut Object;
type Query = unsafe extern "system" fn(This, *const Guid, Output) -> i32;
type Count = unsafe extern "system" fn(This) -> u32;
type Create = unsafe extern "system" fn(This, *mut c_void, *const Guid, Output) -> i32;

#[repr(C)]
struct UnknownTable {
    query: Query,
    add_ref: Count,
    release: Count,
}

#[repr(C)]
struct FactoryTable {
    base: UnknownTable,
    create: Create,
    lock: extern "system" fn(This, i32) -> i32,
}

const BASE: UnknownTable = UnknownTable {
    query,
    add_ref,
    release,
};
#[repr(C)]
struct ProcessorTable {
    base: UnknownTable,
    activate: unsafe extern "system" fn(This, *mut c_void, u32) -> i32,
    deactivate: unsafe extern "system" fn(This) -> i32,
}

static INSTANCE_TABLE: ProcessorTable = ProcessorTable {
    base: BASE,
    activate,
    deactivate,
};
static FACTORY_TABLE: FactoryTable = FactoryTable {
    base: BASE,
    create,
    lock,
};

// The factory table starts with the same three slots as IUnknown. Only this
// first pointer is visible to COM. The owning Box lives until the final Release.
#[repr(C)]
struct Object {
    table: *const UnknownTable,
    refs: AtomicU32,
    client: AtomicU32,
    sink: &'static keys::SinkTable,
    keys: keys::Keys,
}

#[derive(Default)]
struct State {
    objects: usize,
    locks: usize,
}

// Observe locks and live objects in a single snapshot. Never call foreign code
// or allocate an object while holding the module mutex.
static STATE: Mutex<State> = Mutex::new(State {
    objects: 0,
    locks: 0,
});

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|err| err.into_inner())
}

// SAFETY: caller provides writable output and readable GUIDs for this call only.
unsafe fn prepare(iid: *const Guid, out: Output) -> Result<Guid, i32> {
    if out.is_null() {
        return Err(E_POINTER);
    }
    // SAFETY: a valid output slot is required by the ABI.
    unsafe { out.write(ptr::null_mut()) };
    // SAFETY: no GUID reference escapes this call.
    unsafe { iid.as_ref() }.copied().ok_or(E_POINTER)
}

fn allocate(table: *const UnknownTable) -> *mut c_void {
    let object = Box::new(Object {
        table,
        refs: AtomicU32::new(1),
        client: AtomicU32::new(0),
        sink: &keys::TABLE,
        keys: keys::Keys::default(),
    });
    let mut module = state();
    module.objects = module.objects.saturating_add(1);
    Box::into_raw(object).cast()
}

// All vtable calls require the caller to own a live interface reference.
// The immutable table and atomic fields do not require a borrowed COM pointer.
unsafe extern "system" fn query(this: This, iid: *const Guid, out: Output) -> i32 {
    // SAFETY: caller supplies COM parameters valid for this invocation.
    let iid = match unsafe { prepare(iid, out) } {
        Ok(id) => id,
        Err(hr) => return hr,
    };
    // SAFETY: the caller holds a live reference.
    let factory = ptr::eq(unsafe { (*this).table }, &FACTORY_TABLE.base);
    if !factory && iid == keys::SINK {
        // SAFETY: the secondary interface shares the processor's lifetime.
        unsafe {
            add_ref(this);
            out.write(ptr::addr_of_mut!((*this).sink).cast());
        }
        return S_OK;
    }
    let supported = if factory { FACTORY } else { PROCESSOR };
    if iid != UNKNOWN && iid != supported {
        return E_NOINTERFACE;
    }
    // SAFETY: both interfaces share the same identity. Transfer one reference.
    unsafe {
        add_ref(this);
        out.write(this.cast());
    }
    S_OK
}

unsafe extern "system" fn add_ref(this: This) -> u32 {
    // SAFETY: the caller keeps its own reference throughout the increment.
    let refs = unsafe { &(*this).refs };
    // Saturate permanently on overflow rather than wrapping to zero.
    let old = refs.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1));
    old.unwrap_or(u32::MAX).saturating_add(1)
}

unsafe extern "system" fn release(this: This) -> u32 {
    // SAFETY: caller transfers one owned reference. Do not read this after decrement.
    let refs = unsafe { &(*this).refs };
    let old = refs.fetch_update(Ordering::AcqRel, Ordering::Relaxed, |n| match n {
        u32::MAX | 0 => None,
        _ => Some(n - 1),
    });
    match old {
        Ok(1) => {
            // SAFETY: exactly one transition to zero reclaims the original Box.
            unsafe { drop(Box::from_raw(this)) };
            let mut module = state();
            module.objects = module.objects.saturating_sub(1);
            0
        }
        Ok(n) => n - 1,
        Err(n) => n,
    }
}

unsafe extern "system" fn create(
    _this: This,
    outer: *mut c_void,
    iid: *const Guid,
    out: Output,
) -> i32 {
    // SAFETY: factory caller supplies valid ABI slots.
    let iid = match unsafe { prepare(iid, out) } {
        Ok(id) => id,
        Err(hr) => return hr,
    };
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    if iid != UNKNOWN && iid != PROCESSOR {
        return E_NOINTERFACE;
    }
    // SAFETY: prepare checked the caller's output slot.
    unsafe { out.write(allocate(ptr::addr_of!(INSTANCE_TABLE).cast())) };
    S_OK
}

// TSF owns the STA and balances activation with deactivation.
unsafe extern "system" fn activate(this: This, manager: *mut c_void, client: u32) -> i32 {
    if manager.is_null() {
        return E_POINTER;
    }
    if client == 0 {
        return E_INVALIDARG;
    }
    // SAFETY: TSF borrows both interfaces to this call on its STA.
    unsafe { keys::start(this, manager.cast(), client) }
}

unsafe extern "system" fn deactivate(this: This) -> i32 {
    // SAFETY: the host retains the processor until unsubscription returns.
    unsafe { keys::stop(this) }
}

extern "system" fn lock(_this: This, acquire: i32) -> i32 {
    let mut module = state();
    let next = if acquire != 0 {
        module.locks.checked_add(1)
    } else {
        module.locks.checked_sub(1)
    };
    let Some(count) = next else {
        return E_UNEXPECTED;
    };
    module.locks = count;
    S_OK
}

// SAFETY: this DLL owns the standard COM export.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> i32 {
    let module = state();
    if module.objects == 0 && module.locks == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

/// Return the KeyInk service's class factory with one owned reference.
///
/// # Safety
/// Non-null GUIDs must be readable and aligned. Non-null output must be an
/// aligned, writable, non-overlapping pointer slot for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    class: *const Guid,
    iid: *const Guid,
    out: Output,
) -> i32 {
    // SAFETY: GUID and output validity are required by the caller contract.
    let iid = match unsafe { prepare(iid, out) } {
        Ok(id) => id,
        Err(hr) => return hr,
    };
    // SAFETY: read the caller's class identifier only during this call.
    let Some(class) = (unsafe { class.as_ref() }) else {
        return E_POINTER;
    };
    if *class != SERVICE {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    if iid != UNKNOWN && iid != FACTORY {
        return E_NOINTERFACE;
    }
    // SAFETY: prepare validated the output slot. The factory owns a static vtable.
    unsafe { out.write(allocate(ptr::addr_of!(FACTORY_TABLE).cast())) };
    S_OK
}

/// Bind an ordered, prevalidated snapshot before activation on the owning STA.
///
/// # Safety
/// processor must be this module's live primary processor interface. The caller
/// holds its reference and a readable, immutable buffer for this entire call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn KeyInkBindSnapshot(
    processor: *mut c_void,
    bytes: *const u8,
    len: usize,
) -> i32 {
    if processor.is_null() || bytes.is_null() {
        return E_POINTER;
    }
    if len == 0 || len > 8 * 1024 * 1024 {
        return E_INVALIDARG;
    }
    // SAFETY: primary interface and buffer validity are caller obligations.
    let obj = unsafe { &*processor.cast::<Object>() };
    if !ptr::eq(obj.table, &INSTANCE_TABLE.base) || obj.client.load(Ordering::Acquire) != 0 {
        return E_UNEXPECTED;
    }
    let data = unsafe { std::slice::from_raw_parts(bytes, len) };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| obj.keys.bind(data)))
        .unwrap_or(E_UNEXPECTED)
}

/// Read readiness without waiting: 1 ready, 0 pending, -1 unavailable.
///
/// # Safety
/// The caller must hold a live primary processor interface from this DLL on
/// the owning STA for the whole call. No address or dictionary bytes escape.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn KeyInkSnapshotStatus(processor: *mut c_void) -> i32 {
    if processor.is_null() {
        return E_POINTER;
    }
    let obj = unsafe { &*processor.cast::<Object>() };
    if !ptr::eq(obj.table, &INSTANCE_TABLE.base) {
        return E_UNEXPECTED;
    }
    obj.keys.status()
}
