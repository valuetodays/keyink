use super::*;
use crate::compiler::personal::Edit::*;
use keyink_core::composition::Input;
use keyink_core::session::{Event, Fifth, Policy, Session, Snapshot, Unique};
use std::num::NonZeroUsize;
use std::process::Command;

struct Temp(PathBuf);

impl Temp {
    fn new(label: &str) -> Self {
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("keyink-personal-{pid}-{label}"));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn restart_and_guarded_restore() {
    let temp = Temp::new("restart");
    let store = Store::new(&temp.0);
    assert_eq!(store.read().unwrap().number(), 0);
    assert_eq!(store.edit("q", "甲", Add), Ok(1));
    assert_eq!(store.edit("q", "甲", Add), Ok(1));
    assert_eq!(store.edit("q", " 𡎚 ", Add), Ok(2));
    assert_eq!(store.edit("q", " 𡎚 ", Pin), Ok(3));
    assert_eq!(store.edit("q", "甲", Hide), Ok(4));
    let reopened = Store::new(&temp.0);
    let backup = reopened.read().unwrap().export().unwrap();
    assert_eq!(reopened.edit("q", "乙", Add), Ok(5));
    assert_eq!(store.restore(4, &backup), Err(Error::Conflict));
    let base = Base::new(&[]);
    let (_, view) = store.refresh(4, &base, &[]).unwrap().unwrap();
    assert_eq!(view.lookup("q"), [" 𡎚 ", "乙"]);
    assert_eq!(store.restore(5, &backup), Ok(6));
    let (_, view) = reopened.refresh(5, &base, &[]).unwrap().unwrap();
    assert_eq!(view.lookup("q"), [" 𡎚 "]);
    assert_eq!(store.edit("q", "甲", Show), Ok(7));
    let (_, view) = reopened.refresh(6, &base, &[]).unwrap().unwrap();
    assert_eq!(view.lookup("q"), [" 𡎚 ", "甲"]);
    assert_eq!(store.edit("q", " 𡎚 ", Unpin), Ok(8));
    let (_, view) = reopened.refresh(7, &base, &[]).unwrap().unwrap();
    assert_eq!(view.lookup("q"), ["甲", " 𡎚 "]);
    assert!(reopened.refresh(8, &base, &[]).unwrap().is_none());
}

#[test]
fn reject_corrupt_or_ambiguous_state() {
    let temp = Temp::new("invalid");
    let store = Store::new(&temp.0);
    let path = temp.0.join("personal.v1");
    for body in [
        "keyink-personal-v2\t1\n",
        "keyink-personal-v1\t1\nA\tz\t甲\n",
        "keyink-personal-v1\t1\nA\tq\t甲\nA\tq\t甲\n",
        "keyink-personal-v1\t1\nA\tq\t甲",
        "keyink-personal-v1\t0\nA\tq\t甲\n",
    ] {
        let bytes = format!("{:x}\n{body}", Sha256::digest(body.as_bytes()));
        assert_eq!(store.restore(0, bytes.as_bytes()), Err(Error::Invalid));
        assert!(!path.exists());
    }
    store.edit("q", "甲", Add).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    bytes[0] ^= 1;
    fs::write(&path, &bytes).unwrap();
    assert!(matches!(store.read(), Err(Error::Invalid)));
    assert_eq!(store.edit("q", "乙", Add), Err(Error::Invalid));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    fs::remove_file(path).unwrap();
    assert!(matches!(
        store.refresh(1, &Base::new(&[]), &[]),
        Err(Error::Conflict)
    ));
}

#[test]
fn busy_and_stage_collision_preserve_data() {
    let temp = Temp::new("busy");
    let store = Store::new(&temp.0);
    store.edit("q", "甲", Add).unwrap();
    let guard = acquire(temp.0.join("writer.lock")).unwrap();
    assert_eq!(store.edit("q", "乙", Add), Err(Error::Busy));
    drop(guard);
    let stage = temp.0.join(format!("stage-{}", std::process::id()));
    fs::write(&stage, b"held").unwrap();
    assert_eq!(store.edit("q", "乙", Add), Err(Error::Io));
    assert_eq!(fs::read(stage).unwrap(), b"held");
    assert_eq!(store.read().unwrap().number(), 1);
}

#[test]
fn two_writers_and_live_session() {
    const CHILD: &str = "KEYINK_PERSONAL_TEST_CHILD";
    if let Some(root) = std::env::var_os(CHILD) {
        let store = Store::new(Path::new(&root));
        let id = std::env::var("KEYINK_PERSONAL_TEST_ID").unwrap();
        fs::write(store.root.join(&id), b"ready").unwrap();
        for i in 0..10 {
            let result = store.edit("q", &format!("{id}{i}"), Add);
            if let Err(error) = &result {
                // Bypass libtest stdout capture without forwarding text or paths.
                let _ = std::io::Write::write_fmt(
                    &mut std::io::stderr().lock(),
                    format_args!("writer step={i} error={error:?}\n"),
                );
            }
            result.unwrap();
        }
        return;
    }
    let temp = Temp::new("session");
    let store = Store::new(&temp.0);
    assert_eq!(store.edit("q", "甲", Add), Ok(1));
    let base = Base::new(&[]);
    let (_, view) = store.refresh(0, &base, &[]).unwrap().unwrap();
    let policy = Policy {
        unique: Unique::Manual,
        fifth: Fifth::Wait,
    };
    let mut session = Session::new(view, NonZeroUsize::new(5).unwrap(), policy);
    let q = Event::Edit(Input::Letter('q'));
    session.handle(q);
    assert_eq!(session.page(), ["甲"]);
    let guard = acquire(temp.0.join("writer.lock")).unwrap();
    let children = ["a", "b"].map(|id| {
        Command::new(std::env::current_exe().unwrap())
            .arg("two_writers_and_live_session")
            .env(CHILD, &temp.0)
            .env("KEYINK_PERSONAL_TEST_ID", id)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    });
    let start = std::time::Instant::now();
    while !temp.0.join("a").exists() || !temp.0.join("b").exists() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(guard);
    let statuses = children.map(|mut child| child.wait());
    for (index, status) in statuses.into_iter().enumerate() {
        let status = status.unwrap();
        assert!(status.success(), "writer index={index} status={status}");
    }
    let (number, next) = store.refresh(1, &base, &[]).unwrap().unwrap();
    assert_eq!(number, 21);
    assert_eq!(next.lookup("q").len(), 21);
    for id in ["a", "b"] {
        for i in 0..10 {
            assert!(next.lookup("q").contains(&format!("{id}{i}")));
        }
    }
    session.replace_snapshot(next);
    assert_eq!(session.page(), ["甲"]);
    session.handle(Event::Edit(Input::Escape));
    session.handle(q);
    assert_eq!(session.page().len(), 5);
}

#[test]
fn file_restore_preserves_live_state_on_failure() {
    let temp = Temp::new("backup");
    let store = Store::new(&temp.0);
    let good = temp.0.join("good");
    let bad = temp.0.join("bad");
    let live = temp.0.join("personal.v1");
    store.edit("q", "甲", Add).unwrap();
    assert_eq!(store.backup(&good), Ok(1));
    store.edit("q", "乙", Add).unwrap();
    let before = fs::read(&live).unwrap();
    assert_eq!(store.backup(&good), Err(Error::Io));
    fs::create_dir(&bad).unwrap();
    let future = "keyink-personal-v2\t1\n";
    let hash = Sha256::digest(future.as_bytes());
    for input in [String::from("short"), format!("{hash:x}\n{future}")] {
        fs::write(bad.join("personal.backup"), input).unwrap();
        assert_eq!(store.restore_backup(2, &bad), Err(Error::Invalid));
        assert_eq!(fs::read(&live).unwrap(), before);
    }
    assert_eq!(store.restore_backup(1, &good), Err(Error::Conflict));
    assert_eq!(store.restore_backup(2, &good), Ok(3));
    let (_, view) = store.refresh(2, &Base::new(&[]), &[]).unwrap().unwrap();
    assert_eq!(view.lookup("q"), ["甲"]);
}

#[test]
fn interrupted_writer_before_rename() {
    const CHILD: &str = "KEYINK_TEST_STAGED_EXIT";
    if let Some(root) = std::env::var_os(CHILD) {
        let store = Store::new(Path::new(&root));
        let _guard = acquire(store.root.join("writer.lock")).unwrap();
        let mut next = store.read().unwrap();
        next.data.edit("q", "乙", Add).unwrap();
        next.number += 1;
        let name = format!("stage-{}", std::process::id());
        let mut file = File::create_new(store.root.join(name)).unwrap();
        file.write_all(&next.export().unwrap()).unwrap();
        file.sync_all().unwrap();
        std::process::exit(42);
    }
    let temp = Temp::new("exit");
    let store = Store::new(&temp.0);
    store.edit("q", "甲", Add).unwrap();
    let live = temp.0.join("personal.v1");
    let before = fs::read(&live).unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("interrupted_writer_before_rename")
        .env(CHILD, &temp.0)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let stage = temp.0.join(format!("stage-{}", child.id()));
    assert_eq!(child.wait().unwrap().code(), Some(42));
    assert_eq!(fs::read(&live).unwrap(), before);
    assert_eq!(store.read().unwrap().number(), 1);
    let staged = fs::read(&stage).unwrap();
    assert_eq!(Revision::parse(&staged).unwrap().number(), 2);
    #[cfg(not(windows))]
    {
        assert_eq!(store.edit("q", "丙", Add), Err(Error::Busy));
        fs::remove_file(temp.0.join("writer.lock")).unwrap();
    }
    assert_eq!(store.edit("q", "丙", Add), Ok(2));
    assert_eq!(fs::read(stage).unwrap(), staged);
    let (_, view) = store.refresh(1, &Base::new(&[]), &[]).unwrap().unwrap();
    assert_eq!(view.lookup("q"), ["甲", "丙"]);
}

mod upgrade {
    use super::*;
    use keyink_core::rime::Row;

    fn add(data: &mut Personal) -> Result<(), Error> {
        data.edit("q", "丁", Add).map_err(|_| Error::Invalid)?;
        Ok(())
    }

    #[test]
    fn round_trip_preserves_rules_and_old_view() {
        let temp = Temp::new("upgrade");
        let store = Store::new(&temp.0);
        let dir = temp.0.join("before");
        let base = Base::new(&[Row {
            line: 1,
            raw: "",
            code: "q",
            text: "甲",
            weight: None,
            stem: None,
        }]);
        store.edit("q", "乙", Add).unwrap();
        store.edit("q", "丙", Add).unwrap();
        store.edit("q", "丙", Pin).unwrap();
        store.edit("q", "乙", Hide).unwrap();
        let (_, old) = store.refresh(0, &base, &[]).unwrap().unwrap();
        let check = |data: &Personal| {
            let view = data.compile(&base, &[]).map_err(|_| Error::Compile)?;
            assert_eq!(view.lookup("q"), ["丙", "甲", "丁"]);
            Ok(())
        };
        let receipt = store.upgrade(4, &dir, add, check).unwrap();
        assert_eq!(receipt.number(), 5);
        assert_eq!(old.lookup("q"), ["丙", "甲"]);
        let (_, active) = store.refresh(4, &base, &[]).unwrap().unwrap();
        assert_eq!(active.lookup("q"), ["丙", "甲", "丁"]);
        assert_eq!(store.rollback(&receipt, &dir), Ok(6));
        assert_eq!(store.rollback(&receipt, &dir), Err(Error::Conflict));
        let reopened = Store::new(&temp.0);
        let (_, restored) = reopened.refresh(5, &base, &[]).unwrap().unwrap();
        assert_eq!(restored.lookup("q"), old.lookup("q"));
        assert_eq!(reopened.edit("q", "乙", Show), Ok(7));
        let (_, shown) = reopened.refresh(6, &base, &[]).unwrap().unwrap();
        assert_eq!(shown.lookup("q"), ["丙", "甲", "乙"]);
    }

    #[test]
    fn failed_steps_leave_live_bytes_untouched() {
        let temp = Temp::new("upgrade-errors");
        let store = Store::new(&temp.0);
        store.edit("q", "甲", Add).unwrap();
        let path = temp.0.join("personal.v1");
        let before = fs::read(&path).unwrap();
        let dir = temp.0.join("point");
        let accept = |_: &Personal| Ok(());
        let stale = store.upgrade(0, &dir, add, accept);
        assert!(matches!(stale, Err(Error::Conflict)));
        assert!(!dir.exists());
        let partial = |data: &mut Personal| {
            add(data)?;
            Err(Error::Invalid)
        };
        let failed = store.upgrade(1, &dir, partial, accept);
        assert!(matches!(failed, Err(Error::Invalid)));
        assert_eq!(fs::read(&path).unwrap(), before);
        let duplicate = store.upgrade(1, &dir, add, accept);
        assert!(matches!(duplicate, Err(Error::Io)));
        let reject = |_: &Personal| Err(Error::Compile);
        let invalid = store.upgrade(1, &dir.join("reject"), add, reject);
        assert!(matches!(invalid, Err(Error::Compile)));
        assert_eq!(fs::read(&path).unwrap(), before);
        let stage = temp.0.join(format!("stage-{}", std::process::id()));
        fs::write(stage, b"held").unwrap();
        let blocked = store.upgrade(1, &dir.join("busy"), add, accept);
        assert!(matches!(blocked, Err(Error::Io)));
        assert_eq!(fs::read(path).unwrap(), before);
        assert_eq!(fs::read(dir.join("personal.backup")).unwrap(), before);
    }

    #[test]
    fn never_undo_another_write_or_accept_wrong_backup() {
        let temp = Temp::new("rollback");
        let store = Store::new(&temp.0);
        let dir = temp.0.join("point");
        let other = temp.0.join("other");
        store.edit("q", "甲", Add).unwrap();
        let receipt = store.upgrade(1, &dir, add, |_| Ok(())).unwrap();
        store.backup(&other).unwrap();
        assert_eq!(store.rollback(&receipt, &other), Err(Error::Conflict));
        let writer = Store::new(&temp.0);
        assert_eq!(writer.edit("q", "乙", Add), Ok(3));
        assert_eq!(store.rollback(&receipt, &dir), Err(Error::Conflict));
        let (_, view) = store.refresh(2, &Base::new(&[]), &[]).unwrap().unwrap();
        assert_eq!(view.lookup("q"), ["甲", "丁", "乙"]);
    }
}

#[cfg(windows)]
#[test]
fn transient_windows_replace_errors_have_a_fixed_budget() {
    use std::io::Error;
    let mut errors = [5, 32, 33].into_iter();
    let mut waits = Vec::new();
    replace_with_retry(
        || match errors.next() {
            Some(code) => Err(Error::from_raw_os_error(code)),
            None => Ok(()),
        },
        |delay| waits.push(delay),
    )
    .unwrap();
    assert_eq!(waits, [2, 4, 8]);

    waits.clear();
    let denied = || Err(Error::from_raw_os_error(5));
    let err = replace_with_retry(denied, |delay| waits.push(delay)).unwrap_err();
    assert_eq!(err.raw_os_error(), Some(5));
    assert_eq!(waits, [2, 4, 8, 16, 32]);
    let err = replace_with_retry(
        || Err(Error::from_raw_os_error(3)),
        |_| panic!("unexpected retry"),
    )
    .unwrap_err();
    assert_eq!(err.raw_os_error(), Some(3));
}

#[cfg(windows)]
#[test]
fn held_target_preserves_previous_revision() {
    use std::os::windows::fs::OpenOptionsExt;
    let temp = Temp::new("held");
    let store = Store::new(&temp.0);
    let path = temp.0.join("personal.v1");
    store.edit("q", "甲", Add).unwrap();
    let before = fs::read(&path).unwrap();
    let held = File::options()
        .read(true)
        .share_mode(1)
        .open(&path)
        .unwrap();
    assert_eq!(store.edit("q", "乙", Add), Err(Error::Io));
    drop(held);
    let stage = temp.0.join(format!("stage-{}", std::process::id()));
    assert!(!stage.exists());
    assert!(fs::read(&path).unwrap() == before);
    assert_eq!(store.edit("q", "乙", Add), Ok(2));
}

#[test]
fn returned_revision_matches_disk_and_survives_later_writes() {
    let temp = Temp::new("returned");
    let store = Store::new(&temp.0);
    let first = store.edit_revision(Some(0), "q", "甲", Add).unwrap();
    assert_eq!(first.number(), 1);
    let bytes = fs::read(temp.0.join("personal.v1")).unwrap();
    assert!(first.export().unwrap() == bytes);
    let same = store.edit_revision(Some(1), "q", "甲", Add).unwrap();
    assert_eq!(same.number(), 1);
    assert!(same.export().unwrap() == bytes);
    assert_eq!(store.edit("q", "乙", Add), Ok(2));
    let stale = store.edit_revision(Some(1), "q", "甲", Hide);
    assert!(matches!(stale, Err(Error::Conflict)));
    assert!(first.export().unwrap() == bytes);
    assert_eq!(store.read().unwrap().number(), 2);
}
