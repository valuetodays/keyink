//! Non-activating, keyboard-only popup. All handles stay on their creating STA.
//! Use a system STATIC bitmap so no DLL window procedure or title holds input.
#![cfg(windows)]
use keyink_windows::panel::{Panel, Rect, styled};
use keyink_windows::settings::{Color, Orientation, Settings, Theme};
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
    fn SetWindowRgn(hwnd: Handle, region: Handle, redraw: i32) -> i32;
    fn GetClientRect(hwnd: Handle, rect: &mut Rect) -> i32;
    fn GetDpiForWindow(hwnd: Handle) -> u32;
    fn GetSysColor(index: i32) -> u32;
    fn DrawTextW(dc: Handle, text: *const u16, n: i32, rect: &mut Rect, flags: u32) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateSolidBrush(color: u32) -> Handle;
    fn CreateRoundRectRgn(x: i32, y: i32, w: i32, h: i32, dx: i32, dy: i32) -> Handle;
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

fn rgb(color: Color, fallback: u32) -> u32 {
    match color {
        Color::Auto => fallback,
        Color::Rgb(value) => value.swap_bytes() >> 8,
    }
}

fn ink(background: u32) -> u32 {
    let light =
        (background & 255) * 299 + ((background >> 8) & 255) * 587 + (background >> 16) * 114;
    match light {
        0..=127499 => 0xffffff,
        _ => 0,
    }
}

fn palette(s: &Settings) -> [u32; 4] {
    let (base, text, accent, selected) = match s.theme {
        // SAFETY: read system window and selection colors without owning any handles.
        Theme::System => unsafe {
            (
                GetSysColor(5),
                GetSysColor(8),
                GetSysColor(13),
                GetSysColor(14),
            )
        },
        Theme::Light => (0xffffff, 0x30251e, 0x9a6020, 0xffffff),
        Theme::Dark => (0x302620, 0xf5f3ef, 0xefd29b, 0x201a14),
    };
    let bg = rgb(s.background, base);
    let hl = rgb(s.highlight, accent);
    let fg = match s.background {
        Color::Auto => text,
        _ => ink(bg),
    };
    let active = match s.highlight {
        Color::Auto => selected,
        _ => ink(hl),
    };
    [bg, rgb(s.text, fg), hl, active]
}

fn render(panel: &Panel, w: i32, h: i32, dpi: u32, s: &Settings) -> Option<Graphic> {
    let horizontal = s.orientation == Orientation::Horizontal;
    let [bg, fg, accent, selected] = palette(s);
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
        let face = wide(s.font_family.name());
        let background = Graphic(CreateSolidBrush(bg));
        let highlight = Graphic(CreateSolidBrush(accent));
        let font = Graphic(CreateFontW(
            -scale(s.font_size.into()),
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
            || background.0.is_null()
            || highlight.0.is_null()
            || bitmap.0.is_null()
            || font.0.is_null()
            || SelectObject(dc.0, bitmap.0).is_null()
            || SelectObject(dc.0, font.0).is_null()
            || FillRect(dc.0, &Rect::new(0, 0, w, h), background.0) == 0
        {
            return None;
        }
        SetBkMode(dc.0, 1);
        for (i, line) in panel.lines().iter().enumerate() {
            let pad = scale(i32::from(s.padding) + 4);
            let (index, left, right) = if horizontal && i > 0 {
                let cell = (w - 2 * pad) / (panel.lines().len() as i32 - 1);
                (1, pad + (i as i32 - 1) * cell, pad + i as i32 * cell)
            } else {
                (i as i32, pad, w - pad)
            };
            let line_height = scale(i32::from(s.font_size) + 12);
            let y = scale(s.padding.into()) + index * line_height;
            let mut row = Rect::new(left, y, right, y + line_height);
            if i == 1 {
                FillRect(dc.0, &row, highlight.0);
                SetTextColor(dc.0, selected);
            } else {
                SetTextColor(dc.0, fg);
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
    fn round(&self, w: i32, h: i32, dpi: u32, radius: u8) -> Option<()> {
        let d = ((u32::from(radius) * 2 * dpi + 48) / 96) as i32;
        // SAFETY: ownership transfers to USER32 only on successful SetWindowRgn.
        unsafe {
            let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, d, d);
            if region.is_null() {
                return None;
            }
            if SetWindowRgn(self.hwnd, region, 1) == 0 {
                DeleteObject(region);
                return None;
            }
        }
        Some(())
    }

    /// Draw a synthetic sample without creating a topmost popup or reading the host.
    ///
    /// # Safety
    /// The caller owns the parent on this thread until the child has been dropped.
    pub unsafe fn preview(parent: *mut c_void, s: &Settings) -> Option<Self> {
        let panel = Panel::sample(s.page_size);
        let horizontal = s.orientation == Orientation::Horizontal;
        let mut work = Rect::default();
        // SAFETY: child is owned by the caller's live settings dialog on this thread.
        unsafe {
            if GetClientRect(parent, &mut work) == 0 {
                return None;
            }
            let mut dpi = GetDpiForWindow(parent).clamp(48, 768);
            let caret = Rect::new(0, 0, 1, 1);
            let rect = loop {
                if let Some(rect) = styled(caret, work, dpi, panel.lines().len(), horizontal, s) {
                    break rect;
                }
                if dpi <= 48 {
                    return None;
                }
                dpi = dpi.saturating_sub(4).max(48);
            };
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            let bitmap = render(&panel, w, h, dpi, s)?;
            let hwnd = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                std::ptr::null(),
                0x5000000e,
                (work.right - w) / 2,
                (work.bottom - h) / 2,
                w,
                h,
                parent,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if hwnd.is_null() {
                return None;
            }
            let popup = Self { hwnd, bitmap };
            SendMessageW(hwnd, 0x0172, 0, popup.bitmap.0 as isize);
            if SendMessageW(hwnd, 0x0173, 0, 0) == 0 {
                return None;
            }
            if s.radius > 0 {
                popup.round(w, h, dpi, s.radius)?;
            }
            Some(popup)
        }
    }

    /// Consume the old popup so any failed refresh also removes stale content.
    pub fn refresh(
        previous: Option<Self>,
        panel: &Panel,
        caret: Rect,
        dpi: u32,
        s: &Settings,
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
            let rect = styled(
                caret,
                info.work,
                dpi,
                panel.lines().len(),
                s.orientation == Orientation::Horizontal,
                s,
            )?;
            let (x, y) = (rect.left, rect.top);
            let (w, h) = (rect.right - x, rect.bottom - y);
            let bitmap = render(panel, w, h, dpi, s)?;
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
            if s.radius != 0 {
                popup.round(w, h, dpi, s.radius)?;
            }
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
    fn appearance_preserves_rgb_channels_and_readable_highlight() {
        let mut s = Settings {
            theme: Theme::Dark,
            background: Color::Rgb(0x123456),
            highlight: Color::Rgb(0xffffff),
            ..Settings::default()
        };
        assert_eq!(palette(&s), [0x563412, 0xffffff, 0xffffff, 0]);
        s.text = Color::Rgb(0x112233);
        s.highlight = Color::Rgb(0);
        assert_eq!(palette(&s), [0x563412, 0x332211, 0, 0xffffff]);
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
                let settings = Settings {
                    orientation: Orientation::Vertical,
                    radius: 8,
                    ..Settings::default()
                };
                let popup = Popup::refresh(None, &panel, caret, dpi, &settings).unwrap();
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
