//! Synchronous edit only. An edit retained by the host becomes inert on return.
use super::*;

const EDIT: Guid = Guid(0xaa80_e803, 0x2021, 0x11d2, TSF_SUFFIX);
const INSERT_TAIL: [u8; 8] = [0x9c, 0xeb, 0xfa, 0xde, 0x14, 0x46, 0xac, 0x6c];
const INSERT: Guid = Guid(0x55ce_16ba, 0x3014, 0x41c1, INSERT_TAIL);
const SYNC_READ_WRITE: u32 = 0x01 | 0x06;
const NO_QUERY: u32 = 1;

#[repr(C)]
struct ContextTable {
    base: UnknownTable,
    request: unsafe extern "system" fn(This, u32, This, u32, *mut i32) -> i32,
}

#[repr(C)]
struct InsertTable {
    base: UnknownTable,
    insert: unsafe extern "system" fn(This, u32, u32, *const u16, i32, Output) -> i32,
}

#[repr(C)]
struct EditTable {
    base: UnknownTable,
    apply: unsafe extern "system" fn(This, u32) -> i32,
}

static TABLE: EditTable = EditTable {
    base: UnknownTable {
        query: edit_query,
        add_ref,
        release,
    },
    apply,
};

#[derive(Default)]
pub(crate) struct Pending {
    call: Mutex<Option<Call>>,
    written: AtomicBool,
}

struct Call {
    processor: Owned,
    insert: Owned,
    token: u64,
}

impl Pending {
    fn take(&self) -> Option<Call> {
        self.call.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

unsafe extern "system" fn edit_query(this: This, iid: *const Guid, out: Output) -> i32 {
    // SAFETY: the host supplies valid COM slots for this invocation.
    let id = match unsafe { prepare(iid, out) } {
        Ok(id) => id,
        Err(hr) => return hr,
    };
    if id != UNKNOWN && id != EDIT {
        return E_NOINTERFACE;
    }
    unsafe {
        add_ref(this);
        out.write(this.cast());
    }
    S_OK
}

unsafe extern "system" fn apply(this: This, cookie: u32) -> i32 {
    // SAFETY: host owns a reference to the edit object. Taking the call
    // prevents a second callback from reaching the host even under reentry.
    let pending = unsafe { &(*this).edit };
    let Some(call) = pending.take() else {
        return E_UNEXPECTED;
    };
    let keys = unsafe { &(*call.processor.0).keys };
    let mut buf = [0_u16; 1];
    let authorized = {
        let mut input = keys.input.lock().unwrap_or_else(|e| e.into_inner());
        input.session.complete(call.token, |text| {
            let mut units = text.encode_utf16();
            let Some(unit) = units.next() else {
                return false;
            };
            buf[0] = unit;
            units.next().is_none()
        })
    };
    if !authorized {
        return E_UNEXPECTED;
    }
    // SAFETY: the COM reference is held by call, the cookie is scoped to
    // DoEditSession, and NO_QUERY permits a null returned range.
    let target = call.insert.0;
    let insert = unsafe { (*table::<InsertTable>(target)).insert };
    let result = unsafe { insert(target, cookie, NO_QUERY, buf.as_ptr(), 1, ptr::null_mut()) };
    pending.written.store(result == S_OK, Ordering::Release);
    result
}

// Caller holds both STA interfaces until the request returns. No session
// mutex is held over QueryInterface, RequestEditSession, insertion or Release.
pub(super) unsafe fn submit(processor: This, ctx: This, token: u64) -> bool {
    let client = unsafe { (*processor).client.load(Ordering::Acquire) };
    if client == 0 {
        return false;
    }
    let Ok(insert) = (unsafe { Owned::get(ctx, &INSERT) }) else {
        return false;
    };
    // SAFETY: allocate one initial reference, and keep the processor alive
    // while the callback moves its one-use task out of the edit object.
    let edit = Owned(allocate(ptr::addr_of!(TABLE).cast()).cast());
    let pending = unsafe { &(*edit.0).edit };
    unsafe { add_ref(processor) };
    let call = Call {
        processor: Owned(processor),
        insert,
        token,
    };
    *pending.call.lock().unwrap_or_else(|e| e.into_inner()) = Some(call);
    let mut outcome = E_UNEXPECTED;
    let request = unsafe { (*table::<ContextTable>(ctx)).request };
    let hr = unsafe { request(ctx, client, edit.0, SYNC_READ_WRITE, &mut outcome) };
    drop(pending.take());
    hr == S_OK && outcome == S_OK && pending.written.load(Ordering::Acquire)
}
