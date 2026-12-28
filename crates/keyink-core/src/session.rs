//! One composition per editing context, with an immutable dictionary view.
use crate::composition::{Buffer, Change, Input};
use std::num::NonZeroUsize;
use std::sync::Arc;

/// Implementations return stable, ordered and deduplicated exact matches.
/// No I/O, frequency mutation or host callbacks during lookup.
pub trait Snapshot {
    fn lookup(&self, code: &str) -> &[String];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Edit(Input),
    Previous,
    Next,
    /// One-based position on the visible page. Space maps to Select(1).
    Select(usize),
}

/// An opaque identity, never a candidate string or a process-global number.
#[derive(Clone, Debug)]
pub struct Ticket(Arc<()>);

impl PartialEq for Ticket {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Ticket {}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Updated,
    Cleared,
    /// Consumed a valid fifth letter while deliberately retaining an empty code.
    Ignored,
    Boundary,
    Invalid,
    Full(char),
    Busy(Event),
    Submit(Ticket),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Commit {
    Applied,
    /// Host refused the old text. Return the fifth key exactly once.
    Unconsumed(char),
    Rejected,
    Stale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unique {
    Manual,
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fifth {
    Wait,
    First,
    Visible,
}

/// DEC-08 applies only to four letters without any exact match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmptyCode {
    Keep,
    #[default]
    Restart,
    ReplaceLast,
}

/// Unique and rollover behavior remain explicit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub unique: Unique,
    pub fifth: Fifth,
}

struct Pending {
    next: Option<char>,
    ticket: Ticket,
    text: String,
}

pub struct Session<D> {
    latest: Arc<D>,
    active: Option<Arc<D>>,
    buffer: Buffer,
    start: usize,
    size: NonZeroUsize,
    pending: Option<Pending>,
    policy: Policy,
    empty: EmptyCode,
}

impl<D: Snapshot> Session<D> {
    pub fn new(snapshot: Arc<D>, size: NonZeroUsize, policy: Policy) -> Self {
        Self::with_empty_code(snapshot, size, policy, EmptyCode::default())
    }

    pub fn with_empty_code(
        snapshot: Arc<D>,
        size: NonZeroUsize,
        policy: Policy,
        empty: EmptyCode,
    ) -> Self {
        Self {
            empty,
            latest: snapshot,
            active: None,
            buffer: Buffer::default(),
            start: 0,
            size,
            pending: None,
            policy,
        }
    }

    pub fn replace_snapshot(&mut self, snapshot: Arc<D>) {
        self.latest = snapshot;
    }

    pub fn code(&self) -> &str {
        self.buffer.as_str()
    }

    fn matches(&self) -> &[String] {
        match &self.active {
            Some(source) => source.lookup(self.code()),
            None => &[],
        }
    }

    /// A short prefix without a match may still grow into a valid code.
    pub fn is_empty_code(&self) -> bool {
        self.code().len() == 4 && self.matches().is_empty()
    }

    pub fn page(&self) -> &[String] {
        let rest = self.matches().get(self.start..).unwrap_or_default();
        &rest[..self.size.get().min(rest.len())]
    }

    pub fn reset_context(&mut self) {
        self.pending = None;
        self.active = None;
        self.buffer.reset();
        self.start = 0;
    }

    pub fn handle(&mut self, event: Event) -> Outcome {
        if event == Event::Edit(Input::Escape) && self.active.is_some() {
            self.reset_context();
            return Outcome::Cleared;
        }
        if self.pending.is_some() {
            return Outcome::Busy(event);
        }
        if self.active.is_none() && !matches!(event, Event::Edit(_)) {
            return Outcome::Pass;
        }
        match event {
            Event::Edit(input) => self.edit(input),
            Event::Select(position) => self.select(position),
            Event::Previous => {
                if self.start == 0 {
                    return Outcome::Boundary;
                }
                self.start = self.start.saturating_sub(self.size.get());
                Outcome::Updated
            }
            Event::Next => {
                let next = self.start.saturating_add(self.size.get());
                if next >= self.matches().len() {
                    return Outcome::Boundary;
                }
                self.start = next;
                Outcome::Updated
            }
        }
    }

    fn edit(&mut self, input: Input) -> Outcome {
        match self.buffer.apply(input) {
            Change::Pass => Outcome::Pass,
            Change::Full(c) => {
                if self.is_empty_code() {
                    match self.empty {
                        EmptyCode::Keep => return Outcome::Ignored,
                        EmptyCode::Restart => self.reset_context(),
                        EmptyCode::ReplaceLast => {
                            self.buffer.apply(Input::Backspace);
                        }
                    }
                    // Both paths shortened the buffer. Reuse normal lookup and auto-commit.
                    return self.edit(Input::Letter(c));
                }
                let index = match self.policy.fifth {
                    Fifth::Wait => return Outcome::Full(c),
                    Fifth::First => 0,
                    Fifth::Visible => self.start,
                };
                let Some(word) = self.matches().get(index) else {
                    return Outcome::Full(c);
                };
                self.submit(word.clone(), Some(c))
            }
            Change::Cleared => {
                self.reset_context();
                Outcome::Cleared
            }
            Change::Updated => {
                self.start = 0;
                self.active.get_or_insert_with(|| Arc::clone(&self.latest));
                if self.policy.unique == Unique::Auto && self.code().len() == 4 {
                    if let [word] = self.matches() {
                        return self.submit(word.clone(), None);
                    }
                }
                Outcome::Updated
            }
        }
    }

    fn select(&mut self, position: usize) -> Outcome {
        let Some(index) = position.checked_sub(1) else {
            return Outcome::Invalid;
        };
        let Some(text) = self.page().get(index) else {
            return Outcome::Invalid;
        };
        self.submit(text.clone(), None)
    }

    fn submit(&mut self, text: String, next: Option<char>) -> Outcome {
        let ticket = Ticket(Arc::new(()));
        self.pending = Some(Pending {
            ticket: ticket.clone(),
            text,
            next,
        });
        Outcome::Submit(ticket)
    }

    /// Call in a serialized edit session. Consume the ticket before invoking
    /// the writer. A refusal keeps the original code, page and snapshot.
    pub fn complete(&mut self, ticket: &Ticket, write: impl FnOnce(&str) -> bool) -> Commit {
        let Some(pending) = self.pending.take() else {
            return Commit::Stale;
        };
        if pending.ticket != *ticket {
            self.pending = Some(pending);
            return Commit::Stale;
        }
        if !write(&pending.text) {
            return pending.next.map_or(Commit::Rejected, Commit::Unconsumed);
        }
        self.reset_context();
        if let Some(c) = pending.next {
            // Full(c) guarantees one valid letter. Use the latest snapshot.
            self.edit(Input::Letter(c));
        }
        Commit::Applied
    }
}
