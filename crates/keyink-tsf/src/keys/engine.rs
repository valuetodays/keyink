//! Snapshot binding occurs on the processor STA before activation.
use super::*;
use keyink_core::session::{Commit, Fifth, Outcome, Policy, Snapshot, Unique};
use keyink_windows::edits::{Driver, Reply, Step};
use keyink_windows::{Access, Bridge, Focus, Key};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;
use std::rc::{Rc, Weak};
use std::sync::Arc;

pub(super) type Batch = std::cell::Cell<Vec<keyink_windows::edits::Edit<Data>>>;

pub(super) struct Data(BTreeMap<String, Vec<String>>);

impl Snapshot for Data {
    fn lookup(&self, code: &str) -> &[String] {
        self.0.get(code).map_or(&[], Vec::as_slice)
    }
}

pub(super) struct Engine {
    driver: Driver<Data>,
    popup: Option<crate::popup::Popup>,
    retry: Option<usize>,
    data: Arc<Data>,
    pending: Weak<Batch>,
    held: Vec<Driver<Data>>,
    selected: bool,
    document: Option<(Owned, Focus)>,
}

impl Engine {
    pub(super) fn decode(bytes: &[u8]) -> Option<Arc<Data>> {
        let mut lines = std::str::from_utf8(bytes).ok()?.lines();
        if lines.next()? != "keyink-v1" {
            return None;
        }
        let mut data = BTreeMap::new();
        for line in lines {
            let mut fields = line.split('\t');
            let code = fields.next()?;
            let ordinary = code.bytes().all(|b| (b'a'..=b'y').contains(&b));
            if !(1..=4).contains(&code.len()) || !ordinary {
                return None;
            }
            let mut seen = BTreeSet::new();
            let mut items = Vec::new();
            for item in fields {
                if item.trim().is_empty()
                    || item.chars().any(char::is_control)
                    || item.chars().count() > 256
                    || !seen.insert(item)
                {
                    return None;
                }
                items.push(item.to_owned());
            }
            if items.is_empty() || data.insert(code.to_owned(), items).is_some() {
                return None;
            }
        }
        if data.is_empty() {
            return None;
        }
        Some(Arc::new(Data(data)))
    }

    pub(super) fn from_data(data: Arc<Data>) -> Option<Self> {
        Some(Self {
            driver: Self::driver(&data)?,
            data,
            popup: None,
            retry: None,
            document: None,
            pending: Weak::new(),
            held: Vec::new(),
            selected: false,
        })
    }

    fn driver(data: &Arc<Data>) -> Option<Driver<Data>> {
        let policy = Policy {
            unique: Unique::Manual,
            fifth: Fifth::Visible,
        };
        let bridge = Bridge::new(data.clone(), NonZeroUsize::new(5)?, policy);
        Some(Driver::new(bridge))
    }

    fn advance(&mut self) -> bool {
        let Some((_, focus)) = &mut self.document else {
            return false;
        };
        let Some(next) = Self::driver(&self.data) else {
            return false;
        };
        *focus = next.focus(Access::Editable);
        self.held.push(std::mem::replace(&mut self.driver, next));
        self.selected = false;
        true
    }

    pub(super) fn reset(&mut self) {
        self.popup = None;
        self.retry = None;
        self.pending = Weak::new();
        self.held.clear();
        self.selected = false;
        self.driver.deactivate();
        self.document = None;
    }

    // SAFETY: called only inside the guarded STA route. Recheck permissions
    // and identity after dispatch. Never reuse a previous edit cookie or HWND.
    pub(super) unsafe fn present(
        &mut self,
        keys: &Keys,
        ctx: This,
        client: u32,
        vk: usize,
        release: bool,
    ) {
        if release && self.retry != Some(vk) {
            return;
        }
        let epoch = keys.epoch.load(Ordering::Acquire);
        self.retry = None;
        let previous = self.popup.take();
        let Some((id, focus)) = &self.document else {
            return;
        };
        let Some(panel) = self.driver.panel(focus) else {
            return;
        };
        let Ok(identity) = (unsafe { Owned::get(ctx, &UNKNOWN) }) else {
            self.reset();
            return;
        };
        let manager = keys.manager.load(Ordering::Acquire);
        if identity.0 != id.0 || manager.is_null() || keys.epoch.load(Ordering::Acquire) != epoch {
            self.reset();
            return;
        }
        let mut layout = None;
        let access =
            unsafe { context::inspect(keys, manager, ctx, client, None, Some(&mut layout)) };
        if access != Some(Access::Editable) || keys.epoch.load(Ordering::Acquire) != epoch {
            self.reset();
            return;
        }
        if let Some(pos) = layout {
            self.popup = crate::popup::Popup::refresh(previous, &panel, pos.rect, pos.dpi);
        } else if !release {
            self.retry = Some(vk);
        }
    }

    // SAFETY: caller holds the processor and context on their STA. The
    // canonical identity reference is released on reset or replacement.
    pub(super) unsafe fn dispatch(
        &mut self,
        processor: This,
        ctx: This,
        client: u32,
        vk: usize,
        test: bool,
    ) -> bool {
        let keys = unsafe { &(*processor).keys };
        let epoch = keys.epoch.load(Ordering::Acquire);
        let Ok(identity) = (unsafe { Owned::get(ctx, &UNKNOWN) }) else {
            self.reset();
            return false;
        };
        let current = self.document.as_ref();
        if current.is_none_or(|(id, _)| id.0 != identity.0) {
            self.reset();
            self.document = Some((identity, self.driver.focus(Access::Editable)));
        }
        if keys.epoch.load(Ordering::Acquire) != epoch || modified() {
            self.reset();
            return false;
        }
        let pending = self.pending.upgrade();
        if pending.is_none() {
            self.held.clear();
            self.selected = false;
        }
        let letter = matches!(vk, 0x41..=0x59);
        if self.selected {
            // A prediction cannot discard or advance the previous ticket.
            if test && vk == 0x1b {
                return true;
            }
            // At capacity leave all admitted words intact and pass excess input.
            if letter && self.held.len() >= 31 {
                return false;
            }
            if !letter {
                self.reset();
                return vk == 0x1b;
            }
            if test {
                return true;
            }
            if !self.advance() {
                self.reset();
                return false;
            }
        }
        let Some((_, focus)) = &self.document else {
            return false;
        };
        let key = Key::Virtual(u16::try_from(vk).unwrap_or(0));
        if !self.driver.test(focus, key) {
            self.reset();
            return false;
        }
        if test {
            return true;
        }
        match self.driver.press(focus, key) {
            Step::Other(Outcome::Pass) => false,
            Step::Other(_) => true,
            Step::Edit(edit) if pending.is_some() => {
                if let Some(batch) = pending {
                    let mut tail = batch.take();
                    tail.push(edit);
                    batch.set(tail);
                    self.selected = true;
                    // A fifth letter commits the old word and starts the next.
                    if letter && self.held.len() < 31 && self.advance() {
                        if let Some((_, next)) = &self.document {
                            self.driver.press(next, key);
                        }
                    }
                }
                true
            }
            Step::Edit(edit) if matches!(vk, 0x20 | 0x31..=0x39) => {
                let marker = Rc::new(Batch::default());
                self.pending = Rc::downgrade(&marker);
                self.selected = true;
                let ok = unsafe { context::select(processor, ctx, client, edit, marker) };
                if !ok {
                    self.reset();
                }
                true
            }
            Step::Edit(edit) => {
                let mut accepted = None;
                let reply = edit.run(Access::Editable, |units, len| {
                    accepted = unsafe { context::insert(keys, ctx, client, units, len) };
                    accepted == Some(true)
                });
                if accepted.is_none() {
                    self.reset();
                }
                !matches!(reply, Reply::Done(Commit::Unconsumed(_)))
            }
        }
    }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetKeyState(key: i32) -> i16;
}

fn modified() -> bool {
    // SAFETY: read only modifier state from this thread's queue.
    [16, 17, 18, 91, 92]
        .iter()
        .any(|&vk| unsafe { GetKeyState(vk) } < 0)
        || unsafe { GetKeyState(20) } & 1 != 0
}
