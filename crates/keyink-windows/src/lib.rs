//! Per-thread Windows input adapter. The COM owner supplies focus transitions,
//! translated marks and edit sessions. This module never reads a dictionary file.
pub mod edits;
pub mod panel;
pub mod settings;

use keyink_core::composition::Input;
use keyink_core::routing::{Language, Marks, Switch};
use keyink_core::session::{Commit, Event, Outcome, Policy, Session, Snapshot, Ticket};
use std::num::NonZeroUsize;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Editable,
    Sensitive,
    ReadOnly,
    Unknown,
}

/// Opaque identity, valid only on the owning thread and for one focus interval.
#[derive(Clone)]
pub struct Focus(Rc<()>);

#[derive(Clone, Copy)]
pub enum Key {
    /// Unmodified Windows virtual key. The caller separates chords and marks.
    Virtual(u16),
    Shortcut,
    ShiftTap,
    Mark(char),
}

pub struct View<'a> {
    pub code: &'a str,
    pub items: &'a [String],
    pub empty_code: bool,
}

pub struct Bridge<D> {
    active: Option<Focus>,
    marks: Marks,
    session: Session<D>,
}

impl<D: Snapshot> Bridge<D> {
    pub fn new(data: Arc<D>, size: NonZeroUsize, policy: Policy) -> Self {
        Self {
            active: None,
            marks: Marks::Chinese,
            session: Session::new(data, size, policy),
        }
    }

    /// Call on every focus or access change, even when an OS handle is reused.
    pub fn focus(&mut self, access: Access) -> Focus {
        self.deactivate();
        let focus = Focus(Rc::new(()));
        if access == Access::Editable {
            self.active = Some(focus.clone());
        }
        focus
    }

    fn current(&self, focus: &Focus) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| Rc::ptr_eq(&active.0, &focus.0))
    }

    pub fn blur(&mut self, focus: &Focus) {
        if self.current(focus) {
            self.deactivate();
        }
    }

    pub fn deactivate(&mut self) {
        self.active = None;
        self.session.reset_context();
    }

    pub fn replace_snapshot(&mut self, data: Arc<D>) {
        self.session.replace_snapshot(data);
    }

    pub fn view(&self, focus: &Focus) -> Option<View<'_>> {
        if !self.current(focus) || self.session.code().is_empty() {
            return None;
        }
        Some(View {
            code: self.session.code(),
            items: self.session.page(),
            empty_code: self.session.is_empty_code(),
        })
    }

    fn route(&self, key: Key) -> Option<Event> {
        if matches!(key, Key::ShiftTap) {
            return Some(Event::Toggle(Switch::Cancel));
        }
        if self.session.language() == Language::English {
            return None;
        }
        let composing = !self.session.code().is_empty();
        Some(match key {
            Key::Virtual(v @ 0x41..=0x59) => {
                Event::Edit(Input::Letter(char::from(v as u8).to_ascii_lowercase()))
            }
            Key::Virtual(0x1b) if composing || self.session.has_pending() => {
                Event::Edit(Input::Escape)
            }
            Key::Virtual(0x08) if composing => Event::Edit(Input::Backspace),
            Key::Virtual(0x0d) if composing => Event::Original,
            Key::Virtual(0x20) if composing => Event::Select(1),
            Key::Virtual(v @ 0x31..=0x39) if composing => Event::Select(usize::from(v - 0x30)),
            Key::Virtual(0x21) if composing => Event::Previous,
            Key::Virtual(0x22) if composing => Event::Next,
            Key::Mark(c @ (',' | '.' | '!' | '?' | ';' | ':' | '(' | ')')) => {
                if !composing && self.marks == Marks::Ascii {
                    return None;
                }
                Event::Mark(c, self.marks)
            }
            _ => return None,
        })
    }

    /// Pure ownership probe. Never edit text, advance a page or issue a ticket.
    pub fn test(&self, focus: &Focus, key: Key) -> bool {
        self.current(focus) && self.route(key).is_some()
    }

    /// Deliver actual keys including pass-throughs so stale compositions expire.
    /// Busy, Full and Unresolved retain their input for host-side resolution.
    pub fn press(&mut self, focus: &Focus, key: Key) -> Outcome {
        if !self.current(focus) {
            return Outcome::Pass;
        }
        let event = self.route(key).unwrap_or(Event::Shortcut);
        self.session.handle(event)
    }

    /// Call from the serialized edit session, after refreshing host access.
    /// Pass a refusing writer for a denied request. Never auto-retry a write.
    pub fn finish(
        &mut self,
        focus: &Focus,
        ticket: &Ticket,
        write: impl FnOnce(&str) -> bool,
    ) -> Commit {
        if !self.current(focus) {
            return Commit::Stale;
        }
        self.session.complete(ticket, write)
    }
}
