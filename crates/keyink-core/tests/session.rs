use keyink_core::composition::Input::{Backspace, Escape, Letter};
use keyink_core::session::{
    Commit, Event, Fifth, Outcome, Policy, Session, Snapshot, Ticket, Unique,
};
use std::num::NonZeroUsize;
use std::sync::Arc;

const MANUAL: Policy = Policy {
    unique: Unique::Manual,
    fifth: Fifth::Wait,
};

struct Fixture(Vec<String>, Vec<String>);

impl Snapshot for Fixture {
    fn lookup(&self, code: &str) -> &[String] {
        match code {
            "a" | "abcd" => &self.0,
            "ab" | "abc" => &self.1,
            _ => &[],
        }
    }
}

fn data(names: &[&str]) -> Arc<Fixture> {
    let candidates = names.iter().map(|name| name.to_string()).collect();
    Arc::new(Fixture(candidates, vec!["合成词".into()]))
}

fn session() -> Session<Fixture> {
    let source = data(&["甲", "乙", "丙", "丁", "戊"]);
    Session::new(source, NonZeroUsize::new(2).unwrap(), MANUAL)
}

fn type_code(s: &mut Session<Fixture>, code: &str) {
    for letter in code.chars() {
        assert_eq!(s.handle(Event::Edit(Letter(letter))), Outcome::Updated);
    }
}

fn request(s: &mut Session<Fixture>, position: usize) -> Ticket {
    match s.handle(Event::Select(position)) {
        Outcome::Submit(ticket) => ticket,
        _ => panic!("expected candidate"),
    }
}

#[test]
fn current_page_and_partial_last_page() {
    let mut s = session();
    assert!(s.page().is_empty());
    assert_eq!(s.handle(Event::Next), Outcome::Pass);
    type_code(&mut s, "a");
    assert_eq!(s.page(), ["甲", "乙"]);
    assert_eq!(s.handle(Event::Previous), Outcome::Boundary);
    assert_eq!(s.handle(Event::Next), Outcome::Updated);
    assert_eq!(s.page(), ["丙", "丁"]);
    assert_eq!(s.handle(Event::Next), Outcome::Updated);
    assert_eq!(s.page(), ["戊"]);
    assert_eq!(s.handle(Event::Next), Outcome::Boundary);
    for invalid in [0, 2, usize::MAX] {
        assert_eq!(s.handle(Event::Select(invalid)), Outcome::Invalid);
    }
    assert_eq!(s.handle(Event::Previous), Outcome::Updated);
    let ticket = request(&mut s, 2);
    assert_eq!(s.complete(&ticket, |word| word == "丁"), Commit::Applied);
    assert_eq!(s.code(), "");
}

#[test]
fn selection_is_one_shot_and_freezes_state() {
    let mut s = session();
    type_code(&mut s, "a");
    let ticket = request(&mut s, 1);
    for event in [Event::Next, Event::Edit(Letter('b')), Event::Select(2)] {
        assert_eq!(s.handle(event), Outcome::Busy(event));
    }
    let mut text = String::new();
    let status = s.complete(&ticket, |word| {
        text.push_str(word);
        true
    });
    assert_eq!(status, Commit::Applied);
    assert_eq!(text, "甲");
    assert_eq!(s.complete(&ticket, |_| panic!()), Commit::Stale);
}

#[test]
fn rejected_selection_restores_page() {
    let mut s = session();
    type_code(&mut s, "a");
    s.handle(Event::Next);
    let ticket = request(&mut s, 1);
    assert_eq!(s.complete(&ticket, |_| false), Commit::Rejected);
    assert_eq!(s.code(), "a");
    assert_eq!(s.page(), ["丙", "丁"]);
    let retry = request(&mut s, 2);
    assert_eq!(s.complete(&ticket, |_| panic!()), Commit::Stale);
    assert_eq!(s.complete(&retry, |word| word == "丁"), Commit::Applied);
}

#[test]
fn escape_focus_change_and_foreign_tickets() {
    let mut a = session();
    let mut b = session();
    type_code(&mut a, "a");
    type_code(&mut b, "a");
    let first = request(&mut a, 1);
    let other = request(&mut b, 1);
    assert_eq!(a.complete(&other, |_| panic!()), Commit::Stale);
    assert_eq!(a.handle(Event::Edit(Escape)), Outcome::Cleared);
    assert_eq!(a.complete(&first, |_| panic!()), Commit::Stale);
    b.reset_context();
    assert_eq!(b.complete(&other, |_| panic!()), Commit::Stale);
    assert!(b.page().is_empty());
}

#[test]
fn snapshot_is_fixed_until_the_next_composition() {
    let mut s = session();
    type_code(&mut s, "a");
    s.handle(Event::Next);
    s.replace_snapshot(data(&["新"]));
    assert_eq!(s.page(), ["丙", "丁"]);
    type_code(&mut s, "b");
    assert_eq!(s.page(), ["合成词"]);
    s.handle(Event::Edit(Backspace));
    assert_eq!(s.page(), ["甲", "乙"]);
    let ticket = request(&mut s, 1);
    assert_eq!(s.complete(&ticket, |word| word == "甲"), Commit::Applied);
    type_code(&mut s, "a");
    assert_eq!(s.page(), ["新"]);
}

#[test]
fn no_match_and_full_code_are_distinct() {
    let mut s = session();
    assert_eq!(s.handle(Event::Edit(Letter('z'))), Outcome::Pass);
    type_code(&mut s, "x");
    assert!(s.page().is_empty());
    assert_eq!(s.handle(Event::Select(1)), Outcome::Invalid);
    s.reset_context();
    type_code(&mut s, "abcd");
    assert_eq!(s.handle(Event::Edit(Letter('q'))), Outcome::Full('q'));
    assert_eq!(s.code(), "abcd");
}

#[test]
fn extreme_page_size_does_not_overflow() {
    let mut s = Session::new(data(&["甲"]), NonZeroUsize::MAX, MANUAL);
    type_code(&mut s, "a");
    assert_eq!(s.handle(Event::Next), Outcome::Boundary);
    assert_eq!(s.page(), ["甲"]);
    assert_eq!(s.handle(Event::Select(usize::MAX)), Outcome::Invalid);
}
