use keyink_core::composition::Input::{Backspace, Escape, Letter};
use keyink_core::session::{
    Commit, EmptyCode, Event, Fifth, Outcome, Policy, Session, Snapshot, Unique,
};
use std::num::NonZeroUsize;
use std::sync::Arc;

struct Words(Vec<String>);

impl Snapshot for Words {
    fn lookup(&self, code: &str) -> &[String] {
        match code {
            "x" | "aaax" | "abcd" => &self.0,
            _ => &[],
        }
    }
}

fn data(text: &str) -> Arc<Words> {
    Arc::new(Words(vec![text.to_owned()]))
}

fn setup(empty: EmptyCode, unique: Unique, fifth: Fifth) -> Session<Words> {
    let policy = Policy { unique, fifth };
    Session::with_empty_code(data("旧"), NonZeroUsize::MIN, policy, empty)
}

fn enter(s: &mut Session<Words>, letters: &str) {
    for c in letters.chars() {
        assert_eq!(s.handle(Event::Edit(Letter(c))), Outcome::Updated);
    }
}

#[test]
fn default_restarts_with_latest_snapshot() {
    let policy = Policy {
        unique: Unique::Auto,
        fifth: Fifth::Wait,
    };
    let mut s = Session::new(data("旧"), NonZeroUsize::MIN, policy);
    enter(&mut s, "aaaa");
    s.replace_snapshot(data("新"));
    enter(&mut s, "x");
    assert_eq!(s.code(), "x");
    assert_eq!(s.page(), ["新"]);
    assert!(!s.is_empty_code());
}

#[test]
fn only_four_unmatched_letters_are_an_empty_code() {
    let mut s = setup(EmptyCode::Keep, Unique::Manual, Fifth::First);
    assert!(!s.is_empty_code());
    enter(&mut s, "aaa");
    assert!(!s.is_empty_code());
    enter(&mut s, "a");
    assert!(s.is_empty_code());
    assert_eq!(s.handle(Event::Select(1)), Outcome::Invalid);
    assert_eq!(s.handle(Event::Edit(Backspace)), Outcome::Updated);
    assert!(!s.is_empty_code());
    enter(&mut s, "x");
    assert_eq!(s.page(), ["旧"]);
    assert!(!s.is_empty_code());
}

#[test]
fn keep_consumes_without_passing_or_appending() {
    let mut s = setup(EmptyCode::Keep, Unique::Auto, Fifth::Visible);
    enter(&mut s, "aaaa");
    for c in 'a'..='y' {
        assert_eq!(s.handle(Event::Edit(Letter(c))), Outcome::Ignored);
        assert_eq!(s.code(), "aaaa");
    }
    assert_eq!(s.handle(Event::Edit(Escape)), Outcome::Cleared);
    assert!(!s.is_empty_code());
}

#[test]
fn replace_keeps_snapshot_and_allows_repeated_correction() {
    let mut s = setup(EmptyCode::ReplaceLast, Unique::Manual, Fifth::First);
    enter(&mut s, "aaaa");
    s.replace_snapshot(data("新"));
    enter(&mut s, "b");
    assert_eq!(s.code(), "aaab");
    assert!(s.is_empty_code());
    enter(&mut s, "x");
    assert_eq!(s.code(), "aaax");
    assert_eq!(s.page(), ["旧"]);
}

#[test]
fn replacing_with_a_unique_match_reuses_the_commit_protocol() {
    let mut s = setup(EmptyCode::ReplaceLast, Unique::Auto, Fifth::Wait);
    enter(&mut s, "aaaa");
    let Outcome::Submit(id) = s.handle(Event::Edit(Letter('x'))) else {
        panic!("expected unique correction");
    };
    assert_eq!(s.complete(&id, |_| false), Commit::Rejected);
    assert_eq!(s.code(), "aaax");
    assert_eq!(s.complete(&id, |_| panic!()), Commit::Stale);
}

#[test]
fn policies_do_not_intercept_reserved_keys_or_matching_codes() {
    for mode in [EmptyCode::Keep, EmptyCode::Restart, EmptyCode::ReplaceLast] {
        for fifth in [Fifth::Wait, Fifth::First, Fifth::Visible] {
            let mut s = setup(mode, Unique::Manual, fifth);
            enter(&mut s, "aaaa");
            for c in ['z', 'A', ' ', '中'] {
                assert_eq!(s.handle(Event::Edit(Letter(c))), Outcome::Pass);
                assert!(s.is_empty_code());
            }
            s.reset_context();
            enter(&mut s, "abcd");
            let outcome = s.handle(Event::Edit(Letter('x')));
            if fifth == Fifth::Wait {
                assert_eq!(outcome, Outcome::Full('x'));
            } else {
                let Outcome::Submit(ticket) = outcome else {
                    panic!("missing rollover");
                };
                assert_eq!(s.complete(&ticket, |_| true), Commit::Applied);
                assert_eq!(s.code(), "x");
            }
        }
    }
}
