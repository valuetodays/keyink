use keyink_core::composition::Input::{Escape, Letter};
use keyink_core::routing::{Language, MarkPolicy, Marks, ShiftTap, Switch};
use keyink_core::session::{
    Commit, Event, Fifth, Outcome, Policy, Session, Snapshot, Ticket, Unique,
};
use std::num::NonZeroUsize;
use std::sync::Arc;

struct Fixture(Vec<String>);

impl Snapshot for Fixture {
    fn lookup(&self, code: &str) -> &[String] {
        match code {
            "a" => &self.0,
            _ => &[],
        }
    }
}

fn session() -> Session<Fixture> {
    let source = Arc::new(Fixture(vec!["甲".into()]));
    let policy = Policy {
        unique: Unique::Manual,
        fifth: Fifth::Wait,
    };
    Session::new(source, NonZeroUsize::MIN, policy)
}

fn submit(s: &mut Session<Fixture>, event: Event) -> Ticket {
    let Outcome::Submit(ticket) = s.handle(event) else {
        panic!("missing request");
    };
    ticket
}

#[test]
fn lone_shift_only_triggers_on_release() {
    let mut shift = ShiftTap::default();
    assert!(!shift.release());
    shift.press(false);
    assert!(shift.release());
    assert!(!shift.release());
    shift.press(true);
    assert!(!shift.release());
    shift.press(false);
    shift.interrupt();
    shift.press(false);
    assert!(!shift.release());
    shift.press(false);
    shift.reset();
    assert!(!shift.release());
}

#[test]
fn english_mode_passes_input_unchanged() {
    let mut s = session();
    let toggle = Event::Toggle(Switch::Cancel);
    assert_eq!(s.handle(toggle), Outcome::Switched(Language::English));
    for event in [
        Event::Edit(Letter('a')),
        Event::Select(1),
        Event::Original,
        Event::Mark('.', Marks::Chinese),
        Event::Shortcut,
    ] {
        assert_eq!(s.handle(event), Outcome::Pass);
    }
    assert!(s.code().is_empty());
    assert_eq!(s.handle(toggle), Outcome::Switched(Language::Chinese));
    assert_eq!(s.handle(Event::Edit(Letter('a'))), Outcome::Updated);
}

#[test]
fn raw_enter_is_explicit_and_one_shot_even_without_matches() {
    let mut s = session();
    assert_eq!(s.handle(Event::Original), Outcome::Pass);
    s.handle(Event::Edit(Letter('x')));
    s.handle(Event::Edit(Letter('y')));
    let id = submit(&mut s, Event::Original);
    assert_eq!(s.complete(&id, |text| text == "xy"), Commit::Applied);
    assert_eq!(s.complete(&id, |_| panic!()), Commit::Stale);
    assert_eq!(s.language(), Language::Chinese);
}

#[test]
fn switch_waits_for_raw_commit_and_survives_rejection() {
    let mut s = session();
    s.handle(Event::Edit(Letter('a')));
    let toggle = Event::Toggle(Switch::Original);
    let id = submit(&mut s, toggle);
    assert_eq!(s.language(), Language::Chinese);
    assert_eq!(s.handle(toggle), Outcome::Busy(toggle));
    assert_eq!(s.complete(&id, |_| false), Commit::Rejected);
    assert_eq!(s.language(), Language::Chinese);
    assert_eq!(s.page(), ["甲"]);
    let next = submit(&mut s, toggle);
    assert_eq!(s.complete(&next, |text| text == "a"), Commit::Applied);
    assert_eq!(s.language(), Language::English);
    assert!(s.code().is_empty());
}

#[test]
fn shortcut_and_cancel_never_leak_an_old_request() {
    let mut s = session();
    s.handle(Event::Edit(Letter('a')));
    let id = submit(&mut s, Event::Toggle(Switch::Original));
    assert_eq!(s.handle(Event::Shortcut), Outcome::Pass);
    assert_eq!(s.complete(&id, |_| panic!()), Commit::Stale);
    assert_eq!(s.language(), Language::Chinese);
    s.handle(Event::Edit(Letter('b')));
    s.handle(Event::Toggle(Switch::Cancel));
    assert_eq!(s.language(), Language::English);
    assert!(s.code().is_empty());
}

#[test]
fn punctuation_only_maps_explicit_idle_marks() {
    let mut s = session();
    for (key, expected) in ",.!?;:()".chars().zip("，。！？；：（）".chars()) {
        assert_eq!(s.handle(Event::Mark(key, Marks::Ascii)), Outcome::Pass);
        let id = submit(&mut s, Event::Mark(key, Marks::Chinese));
        let result = s.complete(&id, |text| text.chars().eq([expected]));
        assert_eq!(result, Commit::Applied);
    }
    assert_eq!(s.handle(Event::Mark('/', Marks::Chinese)), Outcome::Pass);
}

#[test]
fn punctuation_in_composition_is_returned_for_explicit_resolution() {
    let mut s = session();
    s.set_mark_policy(MarkPolicy::Wait);
    s.handle(Event::Edit(Letter('a')));
    let mark = Event::Mark('.', Marks::Chinese);
    assert_eq!(s.handle(mark), Outcome::Unresolved(mark));
    assert_eq!(s.code(), "a");
    assert_eq!(s.page(), ["甲"]);
    s.handle(Event::Edit(Escape));
    let id = submit(&mut s, mark);
    s.reset_context();
    assert_eq!(s.complete(&id, |_| panic!()), Commit::Stale);
}

#[test]
fn focus_change_revokes_a_deferred_language_switch() {
    let mut s = session();
    s.handle(Event::Edit(Letter('a')));
    let id = submit(&mut s, Event::Toggle(Switch::Original));
    s.reset_context();
    assert_eq!(s.complete(&id, |_| panic!()), Commit::Stale);
    assert_eq!(s.language(), Language::Chinese);
}

#[test]
fn default_uses_visible_page_and_commits_once() {
    let mut s = session();
    s.replace_snapshot(Arc::new(Fixture(vec!["甲".into(), "乙".into()])));
    s.handle(Event::Edit(Letter('a')));
    s.handle(Event::Next);
    let mark = Event::Mark(',', Marks::Chinese);
    let id = submit(&mut s, mark);
    assert_eq!(s.handle(mark), Outcome::Busy(mark));
    assert_eq!(s.complete(&id, |_| false), Commit::Rejected);
    assert_eq!(s.page(), ["乙"]);
    let retry = submit(&mut s, mark);
    assert_eq!(s.complete(&retry, |v| v == "乙，"), Commit::Applied);
    assert_eq!(s.complete(&retry, |_| panic!()), Commit::Stale);
    assert_eq!(s.code(), "");
}

#[test]
fn mark_only_discards_code_only_on_success() {
    let mut s = session();
    s.set_mark_policy(MarkPolicy::MarkOnly);
    s.handle(Event::Edit(Letter('a')));
    let mark = Event::Mark('!', Marks::Chinese);
    let id = submit(&mut s, mark);
    assert_eq!(s.complete(&id, |_| false), Commit::Rejected);
    assert_eq!(s.code(), "a");
    let id = submit(&mut s, mark);
    assert_eq!(s.complete(&id, |v| v == "！"), Commit::Applied);
    assert_eq!(s.code(), "");
}

#[test]
fn no_match_preserves_prefix_and_full_code() {
    let mut s = session();
    let mark = Event::Mark(',', Marks::Chinese);
    for code in ["b", "bb", "bbb", "bbbb"] {
        s.handle(Event::Edit(Letter('b')));
        assert_eq!(s.handle(mark), Outcome::Unresolved(mark));
        assert_eq!(s.code(), code);
    }
}

#[test]
fn ascii_is_literal_and_unknown_marks_stay_unresolved() {
    let mut s = session();
    s.handle(Event::Edit(Letter('a')));
    let slash = Event::Mark('/', Marks::Ascii);
    assert_eq!(s.handle(slash), Outcome::Unresolved(slash));
    let id = submit(&mut s, Event::Mark('.', Marks::Ascii));
    assert_eq!(s.complete(&id, |v| v == "甲."), Commit::Applied);
}
