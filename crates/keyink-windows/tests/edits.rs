use keyink_core::session::{Commit, Fifth, Outcome, Policy, Snapshot, Unique};
use keyink_windows::edits::{Driver, Edit, Reply, Step};
use keyink_windows::{Access, Bridge, Focus, Key};
use std::num::NonZeroUsize;
use std::sync::Arc;

struct Data(Vec<String>);

impl Snapshot for Data {
    fn lookup(&self, code: &str) -> &[String] {
        if code == "a" || code == "aaaa" {
            return &self.0;
        }
        &[]
    }
}

fn ready() -> (Driver<Data>, Focus) {
    let policy = Policy {
        unique: Unique::Manual,
        fifth: Fifth::Visible,
    };
    let data = Arc::new(Data(vec!["𡎚墨".into()]));
    let driver = Driver::new(Bridge::new(data, NonZeroUsize::MIN, policy));
    let focus = driver.focus(Access::Editable);
    (driver, focus)
}

fn submit(driver: &Driver<Data>, focus: &Focus) -> Edit<Data> {
    driver.press(focus, Key::Virtual(65));
    let Step::Edit(edit) = driver.press(focus, Key::Virtual(32)) else {
        panic!("missing edit");
    };
    edit
}

#[test]
fn queued_is_not_written_and_utf16_uses_code_units() {
    let (driver, f) = ready();
    let edit = submit(&driver, &f);
    assert_eq!(edit.queued(), Reply::Waiting);
    let busy = driver.press(&f, Key::Virtual(65));
    assert!(matches!(busy, Step::Other(Outcome::Busy(_))));
    let result = edit.run(Access::Editable, |units, length| {
        assert_eq!(length, 3);
        assert_eq!(String::from_utf16(units).unwrap(), "𡎚墨");
        true
    });
    assert_eq!(result, Reply::Done(Commit::Applied));
    assert_eq!(edit.run(Access::Editable, |_, _| panic!()), Reply::Stale);
}

#[test]
fn synchronous_completion_wins_over_late_request_status() {
    let (driver, f) = ready();
    let edit = submit(&driver, &f);
    let reply = edit.run(Access::Editable, |_, _| false);
    assert_eq!(reply, Reply::Done(Commit::Rejected));
    assert_eq!(edit.queued(), Reply::Stale);
    assert_eq!(edit.deny(), Reply::Stale);
    assert!(matches!(driver.press(&f, Key::Virtual(32)), Step::Edit(_)));
}

#[test]
fn denied_rollover_returns_fifth_letter_once() {
    let (driver, f) = ready();
    for _ in 0..4 {
        driver.press(&f, Key::Virtual(65));
    }
    let Step::Edit(edit) = driver.press(&f, Key::Virtual(66)) else {
        panic!("missing rollover");
    };
    assert_eq!(edit.deny(), Reply::Done(Commit::Unconsumed('b')));
    assert_eq!(edit.deny(), Reply::Stale);
}

#[test]
fn reentrant_focus_change_does_not_clear_the_new_session() {
    let (driver, f) = ready();
    let edit = submit(&driver, &f);
    let mut next = None;
    let status = edit.run(Access::Editable, |_, _| {
        assert_eq!(edit.run(Access::Editable, |_, _| panic!()), Reply::Stale);
        let other = driver.focus(Access::Editable);
        next = Some(submit(&driver, &other));
        true
    });
    assert_eq!(status, Reply::WrittenAfterReset);
    assert_eq!(next.unwrap().deny(), Reply::Done(Commit::Rejected));
}

#[test]
fn access_change_and_owner_drop_prevent_delayed_writes() {
    let (driver, f) = ready();
    let edit = submit(&driver, &f);
    assert_eq!(edit.run(Access::Sensitive, |_, _| panic!()), Reply::Stale);
    assert!(!driver.test(&f, Key::Virtual(65)));
    let f = driver.focus(Access::Editable);
    let edit = submit(&driver, &f);
    drop(driver);
    assert_eq!(edit.run(Access::Editable, |_, _| panic!()), Reply::Stale);
}

#[test]
fn abandoned_callback_releases_pending_state() {
    let (driver, f) = ready();
    drop(submit(&driver, &f));
    assert!(matches!(driver.press(&f, Key::Virtual(32)), Step::Edit(_)));
}

#[test]
fn writer_fault_revokes_the_old_focus_without_replay() {
    let (driver, f) = ready();
    let edit = submit(&driver, &f);
    let status = edit.run(Access::Editable, |_, _| panic!("synthetic writer fault"));
    assert_eq!(status, Reply::WriterFault);
    assert!(!driver.test(&f, Key::Virtual(65)));
    assert_eq!(edit.deny(), Reply::Stale);
}
