//! Isolated, synthetic P00.03 sequence. Never use this as a production key filter.

use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_EDIT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    A,
    Space,
    Escape,
    Backspace,
    Shortcut,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pass,
    Consumed,
    RequestEdit(u64),
}

#[derive(Default)]
pub struct Session {
    prefix: u8,
    pending: Option<u64>,
}

fn next_token() -> Result<u64, u64> {
    NEXT_EDIT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
}

impl Session {
    /// A host may probe the same event several times before delivering it.
    pub fn would_handle(&self, key: Key) -> bool {
        if self.pending.is_some() {
            return key == Key::Escape;
        }
        match key {
            Key::A => self.prefix < 4,
            Key::Space => self.prefix == 4,
            Key::Escape | Key::Backspace => self.prefix > 0,
            Key::Shortcut | Key::Other => false,
        }
    }

    /// Deliver every actual event, including pass-through events. The probe
    /// cancels unfinished work on unrelated input to avoid delayed insertion.
    pub fn press(&mut self, key: Key) -> Action {
        if !self.would_handle(key) {
            self.reset_context();
            return Action::Pass;
        }
        match key {
            Key::A => self.prefix += 1,
            Key::Backspace => self.prefix -= 1,
            Key::Escape => self.reset_context(),
            Key::Space => {
                self.prefix = 0;
                // Distinct across sessions. Exhaustion fails closed without reuse.
                let id = next_token();
                let Ok(token) = id else {
                    return Action::Pass;
                };
                self.pending = Some(token);
                return Action::RequestEdit(token);
            }
            Key::Shortcut | Key::Other => return Action::Pass,
        }
        Action::Consumed
    }

    pub fn reset_context(&mut self) {
        self.prefix = 0;
        self.pending = None;
    }

    /// The callback simulates the host edit. Consume authorization before
    /// invoking it, including when the host refuses the write.
    pub fn complete(&mut self, token: u64, write: impl FnOnce(&str) -> bool) -> bool {
        if self.pending != Some(token) {
            return false;
        }
        self.pending = None;
        write("工")
    }
}
