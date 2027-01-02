//! Snapshot binding occurs on the processor STA before activation.
mod data;

use super::*;
pub(super) use data::Data;
use keyink_core::routing::Marks;
use keyink_core::session::{Commit, Fifth, Outcome, Policy, Unique};
use keyink_windows::edits::{Driver, Reply, Step};
use keyink_windows::settings::{FifthKey, Orientation, Settings};
use keyink_windows::{Access, Bridge, Focus, Key};
use std::num::NonZeroUsize;
use std::rc::{Rc, Weak};
use std::sync::Arc;

pub(super) type Batch = std::cell::Cell<Vec<keyink_windows::edits::Edit<Data>>>;

// The DLL's writable storage is private to each host process.
static ENGLISH: AtomicBool = AtomicBool::new(false);

pub(super) struct Engine {
    settings: Settings,
    marks: Marks,
    digit: bool,
    tap: keyboard::Tap,
    predicted_mark: Option<(usize, char)>,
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
        Data::decode(bytes).map(Arc::new)
    }

    pub(super) fn from_data(data: Arc<Data>) -> Option<Self> {
        // The explicit diagnostic binding replays the original P03 fixtures.
        let settings = Settings {
            auto_commit_unique: false,
            orientation: Orientation::Vertical,
            ..Settings::default()
        };
        Self::configured(data, settings)
    }

    pub(super) fn configured(data: Arc<Data>, settings: Settings) -> Option<Self> {
        let marks = if settings.chinese_punctuation {
            Marks::Chinese
        } else {
            Marks::Ascii
        };
        Some(Self {
            settings,
            marks,
            digit: false,
            tap: keyboard::Tap::default(),
            predicted_mark: None,
            driver: Self::driver(&data, settings, marks)?,
            data,
            popup: None,
            retry: None,
            document: None,
            pending: Weak::new(),
            held: Vec::new(),
            selected: false,
        })
    }

    fn driver(data: &Arc<Data>, settings: Settings, marks: Marks) -> Option<Driver<Data>> {
        let policy = Policy {
            unique: if settings.auto_commit_unique {
                Unique::Auto
            } else {
                Unique::Manual
            },
            fifth: match settings.fifth_key {
                FifthKey::Visible => Fifth::Visible,
                FifthKey::First => Fifth::First,
                FifthKey::Wait => Fifth::Wait,
            },
        };
        let size = NonZeroUsize::new(usize::from(settings.page_size))?;
        let driver = Driver::new(Bridge::new(data.clone(), size, policy));
        driver.set_marks(marks);
        Some(driver)
    }

    // Called only on prediction, never between a successful Test and its Down.
    fn refresh_settings(&mut self, keys: &Keys) {
        if self.driver.code_len() != 0
            || self.pending.upgrade().is_some()
            || self.predicted_mark.is_some()
            || self.tap.active()
        {
            return;
        }
        let Some((next, data)) = keys.preferences() else {
            return;
        };
        if next == self.settings && Arc::ptr_eq(&data, &self.data) {
            return;
        }
        let marks = match (self.settings.chinese_punctuation, next.chinese_punctuation) {
            (false, true) => Marks::Chinese,
            (true, false) => Marks::Ascii,
            _ => self.marks,
        };
        let Some(driver) = Self::driver(&data, next, marks) else {
            return;
        };
        let Some((_, focus)) = &mut self.document else {
            return;
        };
        let english = self.driver.english();
        *focus = driver.focus(Access::Editable);
        if english {
            driver.press(focus, Key::ShiftTap);
        }
        if next.remember_language_per_app && !self.settings.remember_language_per_app {
            ENGLISH.store(english, Ordering::Relaxed);
        }
        self.driver = driver;
        #[cfg(not(all(keyink_test_gate, feature = "reclaim")))]
        {
            self.data = data;
        }
        #[cfg(all(keyink_test_gate, feature = "reclaim"))]
        {
            let old = std::mem::replace(&mut self.data, data);
            if Arc::strong_count(&old) == 1 {
                if let Some(Some((_, _, Some(feed)))) =
                    keys.automatic.get().and_then(|slot| slot.get())
                {
                    feed.retire(old);
                }
            }
        }
        self.settings = next;
        self.marks = marks;
    }

    fn advance(&mut self) -> bool {
        let Some((_, focus)) = &mut self.document else {
            return false;
        };
        let Some(next) = Self::driver(&self.data, self.settings, self.marks) else {
            return false;
        };
        *focus = next.focus(Access::Editable);
        self.held.push(std::mem::replace(&mut self.driver, next));
        self.selected = false;
        true
    }

    pub(super) fn blur(&mut self) {
        self.reset();
        if !self.settings.remember_language_per_app && self.driver.english() {
            let focus = self.driver.focus(Access::Editable);
            self.driver.press(&focus, Key::ShiftTap);
            self.driver.deactivate();
        }
    }

    pub(super) fn reset(&mut self) {
        self.digit = false;
        self.tap.interrupt();
        self.predicted_mark = None;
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
            self.popup =
                crate::popup::Popup::refresh(previous, &panel, pos.rect, pos.dpi, &self.settings);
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
        stroke: Stroke,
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
            let focus = self.driver.focus(Access::Editable);
            if self.settings.remember_language_per_app
                && self.driver.english() != ENGLISH.load(Ordering::Relaxed)
            {
                self.driver.press(&focus, Key::ShiftTap);
            }
            self.document = Some((identity, focus));
        }
        if keys.epoch.load(Ordering::Acquire) != epoch {
            self.reset();
            return false;
        }
        if matches!(stroke.phase, Phase::Test) {
            self.refresh_settings(keys);
        }
        let prediction = self.predicted_mark.take();
        let pending = self.pending.upgrade();
        let after_digit = std::mem::take(&mut self.digit);
        if stroke.shift() {
            if !self.settings.shift_toggle || pending.is_some() {
                self.tap.interrupt();
                return false;
            }
            if !self.tap.observe(stroke) {
                return false;
            }
            if matches!(stroke.phase, Phase::TestUp) {
                return true;
            }
            if let Some((_, focus)) = &self.document {
                self.driver.press(focus, Key::ShiftTap);
                if self.settings.remember_language_per_app {
                    ENGLISH.store(self.driver.english(), Ordering::Relaxed);
                }
            }
            self.reset();
            return false;
        }
        self.tap.interrupt();
        let test = matches!(stroke.phase, Phase::Test);
        let vk = stroke.vk;
        if self.settings.ctrl_period && stroke.ctrl_period() {
            if !test && stroke.flags & (1 << 30) == 0 {
                self.marks = match self.marks {
                    Marks::Chinese => Marks::Ascii,
                    Marks::Ascii => Marks::Chinese,
                };
                self.driver.set_marks(self.marks);
            }
            return true;
        }
        let key = stroke.key();
        // Passed digits may get only a Test callback. Keep one bit, never read host text.
        if self.settings.ascii_dot_after_digit && pending.is_none() && self.driver.code_len() == 0 {
            if matches!(key, Key::Virtual(0x30..=0x39 | 0x60..=0x69)) {
                self.digit = true;
                return false;
            }
            if after_digit && matches!(key, Key::Mark('.')) {
                return false;
            }
        }
        // A declined test can cancel an unmatched prefix. Never reinterpret
        // its down callback as a new idle punctuation event.
        let mark = match key {
            Key::Mark(c) => Some((vk, c)),
            _ => None,
        };
        if !test && mark != prediction {
            return false;
        }
        if matches!(key, Key::Shortcut) {
            self.reset();
            return false;
        }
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
            let continuation = letter || mark.is_some();
            if continuation && self.held.len() >= 31 {
                return false;
            }
            if !continuation {
                self.reset();
                return vk == 0x1b;
            }
            if test {
                self.predicted_mark = mark;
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
        if !self.driver.test(focus, key) || !self.driver.can_submit_mark(focus, key) {
            self.reset();
            return false;
        }
        if test {
            self.predicted_mark = mark;
            return true;
        }
        let rollover = letter && self.driver.code_len() == 4;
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
                    if rollover && self.held.len() < 31 && self.advance() {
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
