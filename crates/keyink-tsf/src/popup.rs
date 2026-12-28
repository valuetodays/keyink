//! Non-activating, keyboard-only popup. All handles stay on their creating STA.
//! Use a system STATIC bitmap so no DLL window procedure or title holds input.
use keyink_windows::panel::{Panel, Rect, layout};
use std::ffi::c_void;
use std::ptr::null_mut;

type Handle = *mut c_void;

#[repr(C)]
struct Monitor {
    size: u32,
    bounds: Rect,
    work: Rect,
    flags: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn MonitorFromRect(rect: &Rect, flags: u32) -> Handle;
    fn GetMonitorInfoW(monitor: Handle, info: &mut Monitor) -> i32;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        param: Handle,
    ) -> Handle;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn SendMessageW(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize;
    fn SetWindowPos(hwnd: Handle, after: Handle, x: i32, y: i32, w: i32, h: i32, flags: u32)
    -> i32;
    fn GetDC(hwnd: Handle) -> Handle;
    fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    fn FillRect(dc: Handle, rect: &Rect, brush: Handle) -> i32;
    fn GetSysColorBrush(index: i32) -> Handle;
    fn GetSysColor(index: i32) -> u32;
    fn DrawTextW(dc: Handle, text: *const u16, n: i32, rect: &mut Rect, flags: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn CreateCompatibleBitmap(dc: Handle, w: i32, h: i32) -> Handle;
    fn DeleteDC(dc: Handle) -> i32;
    fn DeleteObject(obj: Handle) -> i32;
    fn SelectObject(dc: Handle, obj: Handle) -> Handle;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        angle: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        output: u32,
        clip: u32,
        quality: u32,
        family: u32,
        face: *const u16,
    ) -> Handle;
}

struct Graphic(Handle);

impl Drop for Graphic {
    fn drop(&mut self) {
        // SAFETY: only owned bitmaps and fonts after deselection.
        unsafe {
            DeleteObject(self.0);
        }
    }
}

struct MemoryDc(Handle);

impl Drop for MemoryDc {
    fn drop(&mut self) {
        // SAFETY: deleting a memory DC deselects its bitmap and font.
        unsafe {
            DeleteDC(self.0);
        }
    }
}

fn render(panel: &Panel, w: i32, h: i32, dpi: u32, horizontal: bool) -> Option<Graphic> {
    let scale = |n: i32| (n * dpi as i32 + 48) / 96;
    // SAFETY: bounded geometry from place. Release the screen DC immediately.
    // Declare the memory DC last so it is destroyed before either GDI object.
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let bitmap = Graphic(CreateCompatibleBitmap(screen, w, h));
        let memory = CreateCompatibleDC(screen);
        ReleaseDC(null_mut(), screen);
        let face = wide("Microsoft YaHei UI");
        let font = Graphic(CreateFontW(
            -scale(16),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            face.as_ptr(),
        ));
        let dc = MemoryDc(memory);
        if dc.0.is_null()
            || bitmap.0.is_null()
            || font.0.is_null()
            || SelectObject(dc.0, bitmap.0).is_null()
            || SelectObject(dc.0, font.0).is_null()
            || FillRect(dc.0, &Rect::new(0, 0, w, h), GetSysColorBrush(5)) == 0
        {
            return None;
        }
        SetBkMode(dc.0, 1);
        for (i, line) in panel.lines().iter().enumerate() {
            let pad = scale(10);
            let (index, left, right) = if horizontal && i > 0 {
                let cell = (w - 2 * pad) / (panel.lines().len() as i32 - 1);
                (1, pad + (i as i32 - 1) * cell, pad + i as i32 * cell)
            } else {
                (i as i32, pad, w - pad)
            };
            let y = scale(6) + index * scale(28);
            let mut row = Rect::new(left, y, right, y + scale(28));
            if i == 1 {
                FillRect(dc.0, &row, GetSysColorBrush(13));
                SetTextColor(dc.0, GetSysColor(14));
            } else {
                SetTextColor(dc.0, GetSysColor(8));
            }
            let text = wide(line);
            // END_ELLIPSIS | NOPREFIX | SINGLELINE | VCENTER, no buffer mutation.
            if DrawTextW(dc.0, text.as_ptr(), -1, &mut row, 0x8824) == 0 {
                return None;
            }
        }
        Some(bitmap)
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct Popup {
    hwnd: Handle,
    bitmap: Graphic,
}

impl Popup {
    /// Consume the old popup so any failed refresh also removes stale content.
    pub fn refresh(
        previous: Option<Self>,
        panel: &Panel,
        caret: Rect,
        dpi: u32,
        horizontal: bool,
    ) -> Option<Self> {
        // SAFETY: system class only, no callback into Rust. All strings remain
        // valid through their calls. No activation, taskbar entry or caption.
        unsafe {
            let mut anchor = caret;
            anchor.right = anchor.left.checked_add(1)?;
            let monitor = MonitorFromRect(&anchor, 0);
            let mut info = Monitor {
                size: size_of::<Monitor>() as u32,
                bounds: Rect::default(),
                work: Rect::default(),
                flags: 0,
            };
            if monitor.is_null() || GetMonitorInfoW(monitor, &mut info) == 0 {
                return None;
            }
            let rect = layout(caret, info.work, dpi, panel.lines().len(), horizontal)?;
            let (x, y) = (rect.left, rect.top);
            let (w, h) = (rect.right - x, rect.bottom - y);
            let bitmap = render(panel, w, h, dpi, horizontal)?;
            let popup = if let Some(mut existing) = previous {
                // Replace only after rendering. STATIC may return its own copy.
                let old = SendMessageW(existing.hwnd, 0x0172, 0, bitmap.0 as isize) as Handle;
                if !old.is_null() && old != existing.bitmap.0 {
                    DeleteObject(old);
                }
                existing.bitmap = bitmap;
                existing
            } else {
                let hwnd = CreateWindowExW(
                    0x0800_0080,
                    wide("STATIC").as_ptr(),
                    std::ptr::null(),
                    0x8000_000e,
                    x,
                    y,
                    w,
                    h,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                );
                if hwnd.is_null() {
                    return None;
                }
                SendMessageW(hwnd, 0x0172, 0, bitmap.0 as isize);
                Self { hwnd, bitmap }
            };
            let hwnd = popup.hwnd;
            // HWND_TOPMOST, SWP_NOACTIVATE | SWP_SHOWWINDOW.
            if SendMessageW(hwnd, 0x0173, 0, 0) == 0
                || SetWindowPos(hwnd, -1isize as Handle, x, y, w, h, 0x50) == 0
            {
                return None;
            }
            Some(popup)
        }
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: STM_SETIMAGE can return a separate copy made by STATIC.
        unsafe {
            let old = SendMessageW(self.hwnd, 0x0172, 0, 0) as Handle;
            if !old.is_null() && old != self.bitmap.0 {
                DeleteObject(old);
            }
            DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyink_core::session::{Fifth, Policy, Snapshot, Unique};
    use keyink_windows::edits::Driver;
    use keyink_windows::{Access, Bridge, Key};
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetFocus(hwnd: Handle) -> Handle;
        fn GetFocus() -> Handle;
        fn IsWindowVisible(hwnd: Handle) -> i32;
        fn IsWindow(hwnd: Handle) -> i32;
        fn GetWindowTextLengthW(hwnd: Handle) -> i32;
        fn GetWindowRect(hwnd: Handle, rect: *mut Rect) -> i32;
        fn SystemParametersInfoW(action: u32, param: u32, out: &mut Rect, flags: u32) -> i32;
    }

    struct Data(Vec<String>);

    impl Snapshot for Data {
        fn lookup(&self, _: &str) -> &[String] {
            &self.0
        }
    }

    #[test]
    fn popup_keeps_edit_focus_and_has_no_caption() {
        let data = Arc::new(Data(vec!["键墨".into(), "𡎚 & A".into()]));
        let policy = Policy {
            unique: Unique::Manual,
            fifth: Fifth::Visible,
        };
        let driver = Driver::new(Bridge::new(data, NonZeroUsize::MIN, policy));
        let focus = driver.focus(Access::Editable);
        driver.press(&focus, Key::Virtual(65));
        // SAFETY: private Edit on this test thread, synthetic text only.
        unsafe {
            let mut work = Rect::default();
            assert_ne!(SystemParametersInfoW(48, 0, &mut work, 0), 0);
            let edit = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                std::ptr::null(),
                0x8000_0000,
                0,
                0,
                80,
                30,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert!(!edit.is_null());
            let previous = SetFocus(edit);
            assert_eq!(GetFocus(), edit);
            let x = work.right - 8;
            let y = work.bottom - 32;
            for dpi in [96, 120, 144, 168, 192] {
                let panel = driver.panel(&focus).unwrap();
                let caret = Rect::new(x, y, x, y + 20);
                let expected =
                    keyink_windows::panel::place(caret, work, dpi, panel.lines().len()).unwrap();
                let popup = Popup::refresh(None, &panel, caret, dpi, false).unwrap();
                let hwnd = popup.hwnd;
                let mut actual = Rect::default();
                assert_ne!(GetWindowRect(hwnd, &mut actual), 0);
                assert_eq!((actual.left, actual.top), (expected.left, expected.top));
                assert_eq!(actual.right, expected.right);
                assert_eq!(actual.bottom, expected.bottom);
                assert_ne!(IsWindowVisible(hwnd), 0);
                assert_eq!(GetWindowTextLengthW(hwnd), 0);
                assert_eq!(GetFocus(), edit);
                drop(popup);
                assert_eq!(IsWindow(hwnd), 0);
                assert_eq!(GetFocus(), edit);
                driver.press(&focus, Key::Virtual(34));
            }
            SetFocus(previous);
            DestroyWindow(edit);
        }
    }
}
