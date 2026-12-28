//! Thread-local adapter for synchronous and deferred TSF edit callbacks.
use super::{Access, Bridge, Focus, Key};
use keyink_core::session::{Commit, Outcome, Snapshot, Ticket};
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::{Rc, Weak};
use std::sync::Arc;

pub struct Driver<D: Snapshot>(Rc<RefCell<Bridge<D>>>);

pub enum Step<D: Snapshot> {
    Edit(Edit<D>),
    Other(Outcome),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Waiting,
    Done(Commit),
    Stale,
    /// The host confirmed insertion, but reentry invalidated the old ticket.
    WrittenAfterReset,
    /// A panicking writer may have changed the document. Never auto-retry.
    WriterFault,
}

pub struct Edit<D: Snapshot> {
    owner: Weak<RefCell<Bridge<D>>>,
    focus: Focus,
    ticket: Ticket,
    consumed: Cell<bool>,
}

impl<D: Snapshot> Driver<D> {
    pub fn new(bridge: Bridge<D>) -> Self {
        Self(Rc::new(RefCell::new(bridge)))
    }

    pub fn focus(&self, access: Access) -> Focus {
        self.0.borrow_mut().focus(access)
    }

    pub fn blur(&self, focus: &Focus) {
        self.0.borrow_mut().blur(focus);
    }

    pub fn deactivate(&self) {
        self.0.borrow_mut().deactivate();
    }

    pub fn replace_snapshot(&self, data: Arc<D>) {
        self.0.borrow_mut().replace_snapshot(data);
    }

    /// Copy only the visible rows. Never hold a borrow across native UI calls.
    pub fn panel(&self, focus: &Focus) -> Option<super::panel::Panel> {
        let bridge = self.0.borrow();
        let view = bridge.view(focus)?;
        if bridge.session.has_pending() || view.items.len() > 9 {
            return None;
        }
        let mut header = view.code.to_owned();
        if let Some((page, count)) = bridge.session.page_numbers() {
            header.push_str(&format!("    {page}/{count}"));
        } else if view.empty_code {
            header.push_str("    空码");
        }
        let mut lines = vec![header];
        for (index, item) in view.items.iter().enumerate() {
            lines.push(format!("{}. {item}", index + 1));
        }
        Some(super::panel::Panel { lines })
    }

    pub fn set_marks(&self, marks: keyink_core::routing::Marks) {
        self.0.borrow_mut().marks = marks;
    }

    pub fn english(&self) -> bool {
        self.0.borrow().session.language() == keyink_core::routing::Language::English
    }

    pub fn code_len(&self) -> usize {
        self.0.borrow().session.code().len()
    }

    pub fn test(&self, focus: &Focus, key: Key) -> bool {
        self.0.borrow().test(focus, key)
    }

    /// A visible-first mark cannot be submitted for an unmatched prefix.
    pub fn can_submit_mark(&self, focus: &Focus, key: Key) -> bool {
        if !matches!(key, Key::Mark(_)) {
            return true;
        }
        self.0
            .borrow()
            .view(focus)
            .is_none_or(|v| !v.items.is_empty())
    }

    pub fn press(&self, focus: &Focus, key: Key) -> Step<D> {
        match self.0.borrow_mut().press(focus, key) {
            Outcome::Submit(ticket) => Step::Edit(Edit {
                owner: Rc::downgrade(&self.0),
                focus: focus.clone(),
                ticket,
                consumed: Cell::new(false),
            }),
            other => Step::Other(other),
        }
    }
}

impl<D: Snapshot> Edit<D> {
    fn current(&self) -> Option<Rc<RefCell<Bridge<D>>>> {
        let owner = self.owner.upgrade()?;
        let live = {
            let bridge = owner.borrow();
            bridge.current(&self.focus) && bridge.session.pending_text(&self.ticket).is_some()
        };
        live.then_some(owner)
    }

    /// A queued request is not a successful insert.
    pub fn queued(&self) -> Reply {
        if self.consumed.get() || self.current().is_none() {
            return Reply::Stale;
        }
        Reply::Waiting
    }

    pub fn deny(&self) -> Reply {
        if self.consumed.replace(true) {
            return Reply::Stale;
        }
        let Some(owner) = self.current() else {
            return Reply::Stale;
        };
        let result = owner
            .borrow_mut()
            .finish(&self.focus, &self.ticket, |_| false);
        Reply::Done(result)
    }

    /// Called only with an edit cookie for the original context. The writer
    /// borrows UTF-16 for this call only. No mutable borrow crosses host code.
    pub fn run(&self, access: Access, write: impl FnOnce(&[u16], i32) -> bool) -> Reply {
        if self.consumed.replace(true) {
            return Reply::Stale;
        }
        let Some(owner) = self.current() else {
            return Reply::Stale;
        };
        if access != Access::Editable {
            owner.borrow_mut().blur(&self.focus);
            return Reply::Stale;
        }
        let units: Vec<u16> = {
            let bridge = owner.borrow();
            let Some(text) = bridge.session.pending_text(&self.ticket) else {
                return Reply::Stale;
            };
            text.encode_utf16().collect()
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            i32::try_from(units.len()).is_ok_and(|n| write(&units, n))
        }));
        let Ok(written) = result else {
            if self.current().is_some() {
                owner.borrow_mut().blur(&self.focus);
            }
            return Reply::WriterFault;
        };
        let commit = owner
            .borrow_mut()
            .finish(&self.focus, &self.ticket, |_| written);
        match commit {
            Commit::Stale if written => Reply::WrittenAfterReset,
            Commit::Stale => Reply::Stale,
            other => Reply::Done(other),
        }
    }
}

impl<D: Snapshot> Drop for Edit<D> {
    fn drop(&mut self) {
        // Last-resort cancellation only. Explicit refusal must use deny()
        // so the host can recover an unconsumed fifth key.
        self.deny();
    }
}
