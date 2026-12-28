use keyink_core::routing::Language;
use keyink_core::session::{Commit, Fifth, Outcome, Policy, Snapshot, Ticket, Unique};
use keyink_windows::{Access, Bridge, Focus, Key};
use std::num::NonZeroUsize;
use std::sync::Arc;

struct Data(Vec<String>);

impl Snapshot for Data {
    fn lookup(&self, code: &str) -> &[String] {
        match code {
            "a" => &self.0,
            _ => &[],
        }
    }
}

fn ready() -> (Bridge<Data>, Focus) {
    let data = Arc::new(Data(vec!["甲".into(), "乙".into()]));
    let policy = Policy {
        unique: Unique::Manual,
        fifth: Fifth::Visible,
    };
    let mut b = Bridge::new(data, NonZeroUsize::MIN, policy);
    let f = b.focus(Access::Editable);
    (b, f)
}

fn select(b: &mut Bridge<Data>, f: &Focus) -> Ticket {
    let Outcome::Submit(t) = b.press(f, Key::Virtual(0x20)) else {
        panic!("expected edit request");
    };
    t
}

#[test]
fn tests_are_read_only_and_page_selection_commits_once() {
    let (mut b, f) = ready();
    let a = Key::Virtual(0x41);
    for _ in 0..3 {
        assert!(b.test(&f, a));
        assert!(b.view(&f).is_none());
    }
    b.press(&f, a);
    assert_eq!(b.view(&f).unwrap().code, "a");
    b.press(&f, Key::Virtual(0x22));
    assert_eq!(b.view(&f).unwrap().items, ["乙"]);
    let t = select(&mut b, &f);
    assert!(matches!(b.press(&f, a), Outcome::Busy(_)));
    assert_eq!(b.finish(&f, &t, |_| false), Commit::Rejected);
    assert_eq!(b.view(&f).unwrap().items, ["乙"]);
    let t = select(&mut b, &f);
    assert_eq!(b.finish(&f, &t, |s| s == "乙"), Commit::Applied);
    assert_eq!(b.finish(&f, &t, |_| panic!()), Commit::Stale);
    assert!(b.view(&f).is_none());
}

#[test]
fn stale_focus_and_wrong_ticket_cannot_cancel_new_edit() {
    let (mut b, old) = ready();
    b.press(&old, Key::Virtual(65));
    let first = select(&mut b, &old);
    let new = b.focus(Access::Editable);
    b.press(&new, Key::Virtual(65));
    let second = select(&mut b, &new);
    b.blur(&old);
    assert_eq!(b.finish(&old, &first, |_| panic!()), Commit::Stale);
    assert_eq!(b.finish(&new, &first, |_| panic!()), Commit::Stale);
    assert_eq!(b.finish(&new, &second, |s| s == "甲"), Commit::Applied);
}

#[test]
fn restricted_or_unknown_access_revokes_pending_work() {
    let (mut b, f) = ready();
    b.press(&f, Key::Virtual(65));
    let t = select(&mut b, &f);
    for access in [Access::Sensitive, Access::ReadOnly, Access::Unknown] {
        let blocked = b.focus(access);
        assert!(!b.test(&blocked, Key::Virtual(65)));
        assert_eq!(b.press(&blocked, Key::Virtual(65)), Outcome::Pass);
        assert!(b.view(&blocked).is_none());
        assert_eq!(b.finish(&f, &t, |_| panic!()), Commit::Stale);
    }
}

#[test]
fn shortcut_and_deactivation_invalidate_async_writes() {
    let (mut b, f) = ready();
    for key in [Key::Shortcut, Key::Virtual(0x25), Key::Virtual(0x5a)] {
        b.press(&f, Key::Virtual(65));
        let t = select(&mut b, &f);
        assert!(!b.test(&f, key));
        assert_eq!(b.press(&f, key), Outcome::Pass);
        assert_eq!(b.finish(&f, &t, |_| panic!()), Commit::Stale);
    }
    b.press(&f, Key::Virtual(65));
    let t = select(&mut b, &f);
    b.deactivate();
    assert_eq!(b.finish(&f, &t, |_| panic!()), Commit::Stale);
}

#[test]
fn english_passes_keys_and_enter_preserves_raw_code() {
    let (mut b, f) = ready();
    let switched = b.press(&f, Key::ShiftTap);
    assert_eq!(switched, Outcome::Switched(Language::English));
    assert!(!b.test(&f, Key::Virtual(65)));
    assert_eq!(b.press(&f, Key::Virtual(65)), Outcome::Pass);
    b.press(&f, Key::ShiftTap);
    b.press(&f, Key::Virtual(65));
    let Outcome::Submit(t) = b.press(&f, Key::Virtual(13)) else {
        panic!("expected original");
    };
    assert_eq!(b.finish(&f, &t, |s| s == "a"), Commit::Applied);
}

#[test]
fn punctuation_and_empty_code_correction() {
    let (mut b, f) = ready();
    b.press(&f, Key::Virtual(66));
    assert!(matches!(
        b.press(&f, Key::Mark(',')),
        Outcome::Unresolved(_)
    ));
    assert_eq!(b.view(&f).unwrap().code, "b");
    b.press(&f, Key::Virtual(8));
    b.press(&f, Key::Virtual(65));
    let Outcome::Submit(t) = b.press(&f, Key::Mark(',')) else {
        panic!("expected marked candidate");
    };
    assert_eq!(b.finish(&f, &t, |s| s == "甲，"), Commit::Applied);
}
