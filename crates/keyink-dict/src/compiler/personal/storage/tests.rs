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
            store.edit("q", &format!("{id}{i}"), Add).unwrap();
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
    for mut child in children {
        assert!(child.wait().unwrap().success());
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
