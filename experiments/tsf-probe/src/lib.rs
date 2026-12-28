//! Windows-only ABI probe. No registered class, text service, or mutable state.
#![cfg(windows)]

use std::ffi::c_void;

const S_OK: i32 = 0;
const E_POINTER: i32 = 0x8000_4003_u32 as i32;
const CLASS_E_CLASSNOTAVAILABLE: i32 = 0x8004_0111_u32 as i32;

// SAFETY: This isolated DLL owns the export and holds no objects or server locks.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> i32 {
    S_OK
}

/// Reject all class requests until the class factory exists.
///
/// # Safety
/// A non-null output must be aligned and writable for one pointer during this call.
/// No input GUID is dereferenced. Nothing survives the calling thread's return.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    _class: *const c_void,
    _interface: *const c_void,
    output: *mut *mut c_void,
) -> i32 {
    if output.is_null() {
        return E_POINTER;
    }
    // SAFETY: The caller supplies a writable out parameter, checked above for null.
    unsafe {
        output.write(std::ptr::null_mut());
    }
    CLASS_E_CLASSNOTAVAILABLE
}
