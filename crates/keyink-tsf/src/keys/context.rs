//! Read-only TSF access checks on the owning STA. Never inspect document text.
mod scope;
pub(super) use scope::{insert, select};

use super::*;
use keyink_windows::Access;

type Get = unsafe extern "system" fn(This, Output) -> i32;

// SDK vtable prefixes including the three IUnknown slots. Unused slots are
// opaque pointers, never called. No interface pointer escapes this invocation.
#[repr(C)]
struct ThreadApi {
    before_focus: [*const c_void; 7],
    get_focus: Get,
}

#[repr(C)]
struct DocumentApi {
    before_top: [*const c_void; 6],
    get_top: Get,
}

#[repr(C)]
struct ContextApi {
    before_view: [*const c_void; 9],
    get_view: Get,
    enum_views: *const c_void,
    status: unsafe extern "system" fn(This, *mut Status) -> i32,
}

#[repr(C)]
struct ViewApi {
    before_window: [*const c_void; 6],
    window: Get,
}

#[repr(C)]
#[derive(Default)]
struct Status {
    dynamic: u32,
    fixed: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetFocus() -> *mut c_void;
    fn GetClassNameW(window: *mut c_void, name: *mut u16, size: i32) -> i32;
    fn GetWindowLongW(window: *mut c_void, index: i32) -> i32;
}

// SAFETY: only use for SDK methods returning an AddRef'd COM interface.
unsafe fn child(source: This, get: Get) -> Option<Owned> {
    let mut value = ptr::null_mut();
    let hr = unsafe { get(source, &mut value) };
    if hr != S_OK || value.is_null() {
        return None;
    }
    Some(Owned(value.cast()))
}

fn classify(edit: bool, style: u32) -> Access {
    if !edit || style == 0 {
        return Access::Unknown;
    }
    if style & 0x20 != 0 {
        return Access::Sensitive;
    }
    if style & 0x800 != 0 {
        return Access::ReadOnly;
    }
    // A normal style alone cannot rule out a sensitive input scope.
    Access::Unknown
}

// SAFETY: manager and context are borrowed live interfaces on this STA.
// Hold independent references across reentrant calls and compare canonical
// IUnknown pointers, never raw context addresses from an earlier callback.
pub(super) unsafe fn inspect(
    keys: &Keys,
    manager: This,
    context: This,
    client: u32,
    cookie: Option<u32>,
) -> Option<Access> {
    let epoch = keys.epoch.load(Ordering::Acquire);
    let thread = unsafe { Owned::get(manager, &THREAD) }.ok()?;
    let focus = unsafe { (*table::<ThreadApi>(thread.0)).get_focus };
    let doc = unsafe { child(thread.0, focus) }?;
    let top = unsafe { (*table::<DocumentApi>(doc.0)).get_top };
    let current = unsafe { child(doc.0, top) }?;
    let a = unsafe { Owned::get(current.0, &UNKNOWN) }.ok()?;
    let b = unsafe { Owned::get(context, &UNKNOWN) }.ok()?;
    if a.0 != b.0 {
        return None;
    }
    let api = unsafe { &*table::<ContextApi>(context) };
    let mut status = Status::default();
    if unsafe { (api.status)(context, &mut status) } != S_OK {
        return None;
    }
    if status.dynamic & 1 != 0 {
        return Some(Access::ReadOnly);
    }
    if status.dynamic & 2 != 0 {
        return None;
    }
    if keys.epoch.load(Ordering::Acquire) != epoch {
        return None;
    }
    let access = match cookie {
        Some(ec) => unsafe { scope::read(context, ec) }?,
        None => unsafe { scope::check(context, client) },
    };
    if keys.epoch.load(Ordering::Acquire) != epoch {
        return None;
    }
    if access != Access::Editable {
        return Some(access);
    }
    let view = unsafe { child(context, api.get_view) }?;
    let get_window = unsafe { (*table::<ViewApi>(view.0)).window };
    let mut window = ptr::null_mut();
    if unsafe { get_window(view.0, &mut window) } != S_OK
        || window.is_null()
        || window != unsafe { GetFocus() }
    {
        return None;
    }
    let mut name = [0u16; 32];
    let len = unsafe { GetClassNameW(window, name.as_mut_ptr(), 32) };
    let edit = len == 4 && name[..4].iter().copied().eq("Edit".encode_utf16());
    let style = unsafe { GetWindowLongW(window, -16) } as u32;
    if keys.epoch.load(Ordering::Acquire) != epoch {
        return None;
    }
    match classify(edit, style) {
        Access::Unknown if edit && style != 0 => Some(access),
        other => Some(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_infer_writable_from_absence_of_password_bit() {
        assert!(classify(true, 0x20) == Access::Sensitive);
        assert!(classify(true, 0x800) == Access::ReadOnly);
        assert!(classify(false, 0x20) == Access::Unknown);
        assert!(classify(true, 0x40000000) == Access::Unknown);
        assert!(classify(true, 0) == Access::Unknown);
    }
}
