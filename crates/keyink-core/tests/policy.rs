use keyink_core::composition::Input::{Backspace, Letter};
use keyink_core::session::{
    Commit, Event, Fifth, Outcome, Policy, Session, Snapshot, Ticket, Unique,
};
use std::num::NonZeroUsize;
use std::sync::Arc;

struct Words(Vec<String>);

impl Snapshot for Words {
    fn lookup(&self, code: &str) -> &[String] {
        match code {
            "a" | "ab" | "abc" | "abcd" | "x" => &self.0,
            _ => &[],
        }
    }
}

fn source(words: &[&str]) -> Arc<Words> {
    Arc::new(Words(words.iter().map(|word| word.to_string()).collect()))
}

fn setup(words: &[&str], unique: Unique, fifth: Fifth) -> Session<Words> {
    let policy = Policy { unique, fifth };
    Session::new(source(words), NonZeroUsize::MIN, policy)
}

fn enter(s: &mut Session<Words>, code: &str) {
    for c in code.chars() {
        assert_eq!(s.handle(Event::Edit(Letter(c))), Outcome::Updated);
    }
}

fn ticket(outcome: Outcome) -> Ticket {
    match outcome {
        Outcome::Submit(id) => id,
        _ => panic!("missing request"),
    }
}

#[test]
fn automatic_only_at_four_and_never_on_short_codes() {
    let mut s = setup(&["甲"], Unique::Auto, Fifth::Wait);
    enter(&mut s, "abc");
    let id = ticket(s.handle(Event::Edit(Letter('d'))));
    assert_eq!(s.code(), "abcd");
    assert_eq!(s.complete(&id, |text| text == "甲"), Commit::Applied);
    assert!(s.code().is_empty());
    assert_eq!(s.complete(&id, |_| panic!()), Commit::Stale);
}

#[test]
fn manual_unique_waits_for_explicit_selection() {
    let mut s = setup(&["甲"], Unique::Manual, Fifth::Wait);
    enter(&mut s, "abcd");
    assert_eq!(s.handle(Event::Edit(Letter('x'))), Outcome::Full('x'));
    let id = ticket(s.handle(Event::Select(1)));
    assert_eq!(s.complete(&id, |_| true), Commit::Applied);
}

#[test]
fn rejection_keeps_full_code_editable_without_retrigger() {
    let mut s = setup(&["甲"], Unique::Auto, Fifth::Wait);
    enter(&mut s, "abc");
    let id = ticket(s.handle(Event::Edit(Letter('d'))));
    assert_eq!(s.complete(&id, |_| false), Commit::Rejected);
    assert_eq!(s.code(), "abcd");
    assert_eq!(s.handle(Event::Edit(Backspace)), Outcome::Updated);
    assert_eq!(s.code(), "abc");
}

#[test]
fn visible_first_is_distinct_from_dictionary_first() {
    for (mode, expected) in [(Fifth::Visible, "乙"), (Fifth::First, "甲")] {
        let mut s = setup(&["甲", "乙"], Unique::Auto, mode);
        enter(&mut s, "abcd");
        assert_eq!(s.handle(Event::Next), Outcome::Updated);
        let id = ticket(s.handle(Event::Edit(Letter('x'))));
        assert_eq!(s.code(), "abcd");
        s.replace_snapshot(source(&["新"]));
        assert_eq!(s.complete(&id, |word| word == expected), Commit::Applied);
        assert_eq!(s.code(), "x");
        assert_eq!(s.page(), ["新"]);
    }
}

#[test]
fn rejected_rollover_returns_letter_once_and_keeps_page() {
    let mut s = setup(&["甲", "乙"], Unique::Manual, Fifth::Visible);
    enter(&mut s, "abcd");
    s.handle(Event::Next);
    let id = ticket(s.handle(Event::Edit(Letter('x'))));
    assert_eq!(s.complete(&id, |_| false), Commit::Unconsumed('x'));
    assert_eq!(s.page(), ["乙"]);
    assert_eq!(s.code(), "abcd");
    assert_eq!(s.complete(&id, |_| panic!()), Commit::Stale);
}

#[test]
fn empty_code_and_reserved_letter_never_force_commit() {
    let mut s = setup(&["甲"], Unique::Auto, Fifth::First);
    enter(&mut s, "yyyy");
    assert!(s.page().is_empty());
    assert_eq!(s.handle(Event::Edit(Letter('z'))), Outcome::Pass);
    assert_eq!(s.code(), "yyyy");
    assert_eq!(s.handle(Event::Edit(Letter('x'))), Outcome::Updated);
    assert_eq!(s.code(), "x");
    assert_eq!(s.page(), ["甲"]);
}

#[test]
fn stale_rollover_cannot_seed_a_new_context() {
    let mut s = setup(&["甲", "乙"], Unique::Manual, Fifth::First);
    enter(&mut s, "abcd");
    let id = ticket(s.handle(Event::Edit(Letter('x'))));
    s.reset_context();
    enter(&mut s, "b");
    assert_eq!(s.complete(&id, |_| panic!()), Commit::Stale);
    assert_eq!(s.code(), "b");
}
