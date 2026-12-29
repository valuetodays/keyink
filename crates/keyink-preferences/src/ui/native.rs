//! A modeless dialog on the creating UI thread. No pointers to Rust state cross callbacks.
use std::ffi::c_void;
use std::ptr::null_mut;

type Handle = *mut c_void;
type Proc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;
const ACTION: u32 = 0x8001;
const WM_COMMAND: u32 = 0x111;

#[repr(C)]
struct Message {
    hwnd: Handle,
    message: u32,
    wp: usize,
    lp: isize,
    time: u32,
    point: [i32; 2],
    private: u32,
}

impl Default for Message {
    fn default() -> Self {
        Self {
            hwnd: null_mut(),
            message: 0,
            wp: 0,
            lp: 0,
            time: 0,
            point: [0; 2],
            private: 0,
        }
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateDialogIndirectParamW(
        module: Handle,
        template: *const u32,
        parent: Handle,
        callback: Proc,
        data: isize,
    ) -> Handle;
    fn DestroyWindow(window: Handle) -> i32;
    fn GetDlgItem(window: Handle, id: i32) -> Handle;
    fn ShowWindow(window: Handle, how: i32) -> i32;
    fn GetDlgItemTextW(window: Handle, id: i32, value: *mut u16, count: i32) -> u32;
    fn SetDlgItemTextW(window: Handle, id: i32, value: *const u16) -> i32;
    fn SendDlgItemMessageW(window: Handle, id: i32, msg: u32, wp: usize, lp: isize) -> isize;
    #[cfg(test)]
    fn PeekMessageW(msg: &mut Message, hwnd: Handle, min: u32, max: u32, mode: u32) -> i32;
    fn GetMessageW(msg: &mut Message, hwnd: Handle, min: u32, max: u32) -> i32;
    fn IsDialogMessageW(hwnd: Handle, msg: &mut Message) -> i32;
    fn TranslateMessage(msg: &Message) -> i32;
    fn DispatchMessageW(msg: &Message) -> isize;
    fn PostMessageW(window: Handle, msg: u32, wp: usize, lp: isize) -> i32;
    fn MessageBoxW(window: Handle, text: *const u16, title: *const u16, flags: u32) -> i32;
    fn SetProcessDPIAware() -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub(super) fn start() {
    // SAFETY: standalone executable, before creation of any windows.
    unsafe { SetProcessDPIAware() };
}

pub(super) fn alert(message: &str) {
    // SAFETY: both strings live until the synchronous call returns.
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            wide("键墨设置").as_ptr(),
            16,
        )
    };
}

unsafe extern "system" fn callback(hwnd: Handle, msg: u32, wp: usize, _: isize) -> isize {
    let id = match msg {
        0x110 => return 1, // WM_INITDIALOG
        0x10 => super::CANCEL,
        WM_COMMAND
            if matches!(wp as u16, super::SEARCH | super::BG..=super::ACCENT)
                && wp >> 16 != 0x300 =>
        {
            return 0;
        }
        WM_COMMAND if wp as u16 == super::MENU && wp >> 16 != 1 => return 0,
        WM_COMMAND
            if matches!(wp as u16, super::FIFTH | super::SIZE | super::DIRECTION | super::FONT..=super::THEME | super::RADIUS..=super::PAD)
                && wp >> 16 != 1 =>
        {
            return 0;
        }
        WM_COMMAND => wp as u16,
        _ => return 0,
    };
    // SAFETY: post a numeric ID only. The main loop owns all mutable state.
    unsafe { PostMessageW(hwnd, ACTION, usize::from(id), 0) as isize }
}

pub(super) struct Dialog(Handle);

impl Dialog {
    pub(super) fn new() -> Option<Self> {
        Self::create(false)
    }

    pub(super) fn create(personal: bool) -> Option<Self> {
        let data = super::template::build(personal);
        // SAFETY: DWORD-aligned template stays live through synchronous creation.
        // Only standard controls are used. The callback never unwinds into USER32.
        let hwnd = unsafe {
            let module = GetModuleHandleW(null_mut());
            CreateDialogIndirectParamW(module, data.as_ptr(), null_mut(), callback, 0)
        };
        if hwnd.is_null() {
            return None;
        }
        Some(Self(hwnd))
    }

    pub(super) fn handle(&self) -> Handle {
        self.0
    }

    pub(super) fn preview(&self, s: &super::Settings) -> Option<keyink_render::Popup> {
        // SAFETY: Editor drops the sample before its dialog and its STATIC host.
        unsafe {
            let host = GetDlgItem(self.0, super::PREVIEW.into());
            if host.is_null() {
                return None;
            }
            keyink_render::Popup::preview(host, s)
        }
    }

    pub(super) fn raw(&self, id: u16) -> Option<String> {
        // One extra unit detects overflow even for 256 supplementary characters.
        let mut buffer = [0u16; 514];
        // SAFETY: the control copies at most 513 units and a terminating NUL.
        let n = unsafe { GetDlgItemTextW(self.0, id.into(), buffer.as_mut_ptr(), 514) };
        if n > 512 {
            return None;
        }
        String::from_utf16(&buffer[..n as usize]).ok()
    }

    pub(super) fn confirm_restore(&self, message: &str) -> bool {
        // SAFETY: live owner and terminated strings for a synchronous call.
        // MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2. Only IDYES proceeds.
        unsafe {
            MessageBoxW(
                self.0,
                wide(message).as_ptr(),
                wide("确认恢复用户词库").as_ptr(),
                0x134,
            ) == 6
        }
    }

    pub(super) fn query(&self) -> String {
        self.value(super::SEARCH)
    }

    pub(super) fn value(&self, id: u16) -> String {
        let mut buffer = [0u16; 257];
        // SAFETY: the buffer has room for 256 UTF-16 units and the terminator.
        let n = unsafe { GetDlgItemTextW(self.0, id.into(), buffer.as_mut_ptr(), 257) };
        String::from_utf16_lossy(&buffer[..n as usize])
            .trim()
            .to_ascii_lowercase()
    }

    pub(super) fn clear_menu(&self) {
        // SAFETY: LB_RESETCONTENT has no pointer parameters.
        unsafe { SendDlgItemMessageW(self.0, super::MENU.into(), 0x184, 0, 0) };
    }

    pub(super) fn show(&self) {
        // SAFETY: this thread owns the initialized dialog until Drop.
        unsafe { ShowWindow(self.0, 5) };
    }

    pub(super) fn visible(&self, id: u16, visible: bool) {
        // SAFETY: controls belong to this dialog, SW_SHOWNA does not move focus.
        unsafe {
            let child = GetDlgItem(self.0, id.into());
            ShowWindow(child, 8 * i32::from(visible));
        }
    }

    pub(super) fn text(&self, id: u16, value: &str) {
        // SAFETY: the control copies the NUL-terminated string synchronously.
        unsafe { SetDlgItemTextW(self.0, id.into(), wide(value).as_ptr()) };
    }

    pub(super) fn add(&self, id: u16, label: &str) -> bool {
        let msg = match id {
            super::MENU => 0x180,
            _ => 0x143,
        };
        // SAFETY: LB_ADDSTRING and CB_ADDSTRING copy the UTF-16 buffer immediately.
        unsafe {
            SendDlgItemMessageW(self.0, id.into(), msg, 0, wide(label).as_ptr() as isize) >= 0
        }
    }

    pub(super) fn selection(&self, id: u16, value: Option<usize>) -> usize {
        let (get, set) = match id {
            super::MENU => (0x188, 0x186),
            super::FIFTH
            | super::SIZE
            | super::DIRECTION
            | super::FONT..=super::THEME
            | super::RADIUS..=super::PAD => (0x147, 0x14e),
            _ => (0xf0, 0xf1),
        };
        let msg = match value {
            Some(_) => set,
            None => get,
        };
        // SAFETY: selection and check-state messages take integers, never pointers.
        unsafe {
            SendDlgItemMessageW(self.0, id.into(), msg, value.unwrap_or_default(), 0) as usize
        }
    }

    #[cfg(test)]
    pub(super) fn click(&self, id: u16) -> bool {
        // SAFETY: BM_CLICK uses no pointer arguments. Bound the test to queued actions.
        unsafe {
            SendDlgItemMessageW(self.0, id.into(), 0xf5, 0, 0);
            let mut msg = Message::default();
            while PeekMessageW(&mut msg, self.0, ACTION, ACTION, 1) != 0 {
                if msg.wp == usize::from(id) {
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn next(&self) -> Option<u16> {
        let mut msg = Message::default();
        // SAFETY: pump on the owner thread, allowing standard keyboard navigation.
        unsafe {
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.hwnd == self.0 && msg.message == ACTION {
                    return Some(msg.wp as u16);
                }
                if IsDialogMessageW(self.0, &mut msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        None
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        // SAFETY: unique owning handle, never sent to another thread.
        unsafe { DestroyWindow(self.0) };
    }
}
