use keyink_core::composition::Input;
use keyink_core::rime::parse;
use keyink_core::session::{Commit, Event, Fifth, Outcome, Policy, Session, Snapshot, Unique};
use keyink_dict::compiler::{Base, Compiled};
use keyink_dict::store::{Source, Store};
use sha2::{Digest, Sha256};
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;

fn write_source(path: &Path, version: u32, rows: &str) {
    let data = format!("code\ttext\tweight\n{rows}");
    let hash = Sha256::digest(data.as_bytes());
    let manifest = format!(
        "id='tech'\nversion='1.0.{version}'\nformat_version=1\nschema='wubi86'\nsource='test'\n\
         license='test'\nentries_sha256='{hash:x}'"
    );
    fs::write(path.join("manifest.toml"), manifest).unwrap();
    fs::write(path.join("entries.tsv"), data).unwrap();
}

fn session(snapshot: Arc<Compiled>) -> Session<Compiled> {
    let policy = Policy {
        unique: Unique::Manual,
        fifth: Fifth::Wait,
    };
    Session::new(snapshot, NonZeroUsize::MIN, policy)
}

#[test]
fn interrupted_upgrade_corrupt_generation_and_explicit_disable() {
    let temp = std::env::temp_dir().join(format!("keyink-store-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let input = temp.join("input");
    fs::create_dir(&input).unwrap();
    let root = temp.join("versions");
    let raw = "---\ncolumns:\n - text\n - code\n - weight\n - stem\n...\n甲\ta";
    let base = Base::new(&parse(raw.as_bytes()).unwrap());
    let store = Store::new(&root, base.clone());
    let source = [Source {
        dir: &input,
        priority: 1,
    }];
    write_source(&input, 1, "a\t乙\t1");
    let first = store.publish(&source).unwrap();
    let mut s = session(first.snapshot.clone());
    s.handle(Event::Edit(Input::Letter('a')));
    assert_eq!(s.page(), ["乙"]);

    fs::create_dir(root.join("stage-2")).unwrap();
    write_source(&input, 2, "\t未知\t1");
    assert!(store.publish(&source).is_err());
    assert_eq!(store.latest().unwrap().generation, 1);
    write_source(&input, 2, "a\t丙\t1");
    let next = store.publish(&source).unwrap();
    s.replace_snapshot(next.snapshot.clone());
    let Outcome::Submit(ticket) = s.handle(Event::Select(1)) else {
        panic!("expected ticket");
    };
    assert_eq!(s.complete(&ticket, |t| t == "乙"), Commit::Applied);
    s.handle(Event::Edit(Input::Letter('a')));
    assert_eq!(s.page(), ["丙"]);
    let reader = std::thread::spawn(move || first.snapshot.lookup("a").to_vec());
    let dir = root.join(format!("gen-{}", next.generation));
    fs::write(dir.join("packages/tech/1.0.2/entries.tsv"), "damaged").unwrap();
    let reopened = Store::new(&root, base);
    let recovered = reopened.latest().unwrap();
    assert_eq!(recovered.generation, 1);
    assert_eq!(recovered.skipped, 1);
    assert_eq!(reader.join().unwrap(), ["乙", "甲"]);
    assert_eq!(recovered.snapshot.lookup("a"), ["乙", "甲"]);
    assert_eq!(reopened.publish(&[]).unwrap().snapshot.lookup("a"), ["甲"]);
    assert_eq!(reopened.latest().unwrap().snapshot.lookup("a"), ["甲"]);
    assert_eq!(reopened.open(1).unwrap().snapshot.lookup("a"), ["乙", "甲"]);
    fs::remove_dir_all(temp).unwrap();
}
