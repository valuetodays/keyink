//! Per-processor Shift gesture and layout-aware punctuation, on the TSF STA.
use super::{Phase, Stroke};
use keyink_windows::Key;
use std::ffi::c_void;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetKeyState(key: i32) -> i16;
    fn GetKeyboardState(keys: *mut u8) -> i32;
    fn GetKeyboardLayout(thread: u32) -> *mut c_void;
    fn ToUnicodeEx(
        vk: u32,
        scan: u32,
        keys: *const u8,
        result: *mut u16,
        size: i32,
        flags: u32,
        layout: *mut c_void,
    ) -> i32;
}

fn held(vk: i32) -> bool {
    // SAFETY: query the calling thread's keyboard state only.
    unsafe { GetKeyState(vk) < 0 }
}

fn blocked() -> bool {
    [17, 18, 91, 92].into_iter().any(held) || unsafe { GetKeyState(20) } & 1 != 0
}

impl Stroke {
    pub(super) fn shift(self) -> bool {
        matches!(self.vk, 16 | 160 | 161)
    }

    pub(super) fn ctrl_period(self) -> bool {
        self.vk == 0xbe && held(17) && ![16, 18, 91, 92].into_iter().any(held)
    }

    fn right(self) -> bool {
        self.vk == 161 || (self.vk == 16 && self.scan() == 0x36)
    }

    fn scan(self) -> u32 {
        ((self.flags >> 16) & 0xff) as u32
    }

    pub(super) fn key(self) -> Key {
        if blocked() {
            return Key::Shortcut;
        }
        if matches!(self.vk, 0x30..=0x39 | 0xba..=0xc0 | 0xdb..=0xdf | 0xe2) {
            if let Some(mark) = self.mark() {
                return Key::Mark(mark);
            }
        }
        if held(16) {
            return Key::Shortcut;
        }
        Key::Virtual(u16::try_from(self.vk).unwrap_or(0))
    }

    fn mark(self) -> Option<char> {
        let mut keys = [0; 256];
        let mut out = [0; 8];
        // SAFETY: complete 256-byte state and writable UTF-16 buffer. Flag 4
        // preserves the layout's dead-key state on Windows 10 1607 and later.
        unsafe {
            if GetKeyboardState(keys.as_mut_ptr()) == 0 {
                return None;
            }
            let n = ToUnicodeEx(
                self.vk as u32,
                self.scan(),
                keys.as_ptr(),
                out.as_mut_ptr(),
                out.len() as i32,
                4,
                GetKeyboardLayout(0),
            );
            if n != 1 {
                return None;
            }
        }
        match char::from_u32(u32::from(out[0]))? {
            c @ (',' | '.' | '!' | '?' | ';' | ':' | '(' | ')') => Some(c),
            _ => None,
        }
    }
}

#[derive(Default)]
pub(super) struct Tap {
    right: Option<bool>,
}

impl Tap {
    pub(super) fn active(&self) -> bool {
        self.right.is_some()
    }

    pub(super) fn interrupt(&mut self) {
        self.right = None;
    }

    pub(super) fn observe(&mut self, stroke: Stroke) -> bool {
        let right = stroke.right();
        if blocked() || held(if right { 160 } else { 161 }) {
            self.interrupt();
            return false;
        }
        match stroke.phase {
            Phase::Test if stroke.flags & (1 << 30) == 0 => {
                self.right = match self.right {
                    Some(previous) if previous != right => None,
                    _ => Some(right),
                };
                false
            }
            Phase::Test | Phase::Down => false,
            Phase::TestUp => self.right == Some(right),
            Phase::Up => self.right.take() == Some(right),
        }
    }
}
