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

fn main() {
    let path = std::env::args_os().nth(1).expect("missing public table");
    let bytes = fs::read(path).expect("public table read failed");
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let expected = "f833d86b72341fe82e069a425b6625f29ef85f1bc0f34f6fb7975fe514888b5a";
    assert_eq!(digest, expected);
    let base = Base::new(&parse(&bytes).unwrap());
    let temp = std::env::temp_dir().join(format!("keyink-replay-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let input = temp.join("input");
    fs::create_dir(&input).unwrap();
    write_source(&input, 1, "\t键墨\t1");
    let store = Store::new(&temp.join("versions"), base);
    let old = store.publish(&[]).unwrap();
    let original = old.snapshot.lookup("qvlf").to_vec();
    assert_eq!(original.len(), 2);
    let mut s = session(old.snapshot.clone());
    s.handle(Event::Edit(Input::Letter('q')));
    let active = store.publish(&[Source {
        dir: &input,
        priority: 1,
    }]);
    let active = active.unwrap();
    s.replace_snapshot(active.snapshot.clone());
    for key in "vlf".chars() {
        s.handle(Event::Edit(Input::Letter(key)));
    }
    assert!(s.page().len() == 1 && original.starts_with(s.page()));
    s.handle(Event::Edit(Input::Escape));
    for key in "qvlf".chars() {
        s.handle(Event::Edit(Input::Letter(key)));
    }
    let Outcome::Submit(ticket) = s.handle(Event::Select(1)) else {
        panic!("ticket expected");
    };
    assert_eq!(s.complete(&ticket, |t| t == "键墨"), Commit::Applied);
    assert_eq!(s.complete(&ticket, |_| panic!()), Commit::Stale);
    let disabled = store.publish(&[]).unwrap();
    assert!(disabled.snapshot.lookup("qvlf") == original);
    if let Some(dir) = std::env::args_os().nth(2) {
        use std::io::Write;

        let original = old.snapshot.snapshot_v1().expect("base snapshot");
        let enabled = active.snapshot.snapshot_v1().expect("extended snapshot");
        let restored = disabled.snapshot.snapshot_v1().expect("restored snapshot");
        assert!(original == restored && original != enabled);
        let outputs = [
            ("base", original),
            ("enabled", enabled),
            ("restored", restored),
        ];
        for (name, contents) in outputs {
            let file = Path::new(&dir).join(name);
            if name != "restored" {
                let filename = match name {
                    "base" => "keyink-base.snapshot",
                    _ => "keyink.snapshot",
                };
                let mut sealed = fs::File::create_new(Path::new(&dir).join(filename)).unwrap();
                sealed
                    .write_all(&Sha256::digest(contents.as_bytes()))
                    .unwrap();
                sealed.write_all(contents.as_bytes()).unwrap();
            }
            let mut writer = fs::File::create_new(file).expect("new snapshot file");
            writer
                .write_all(contents.as_bytes())
                .expect("snapshot write");
        }
        println!("P03.04B2d three snapshots, byte-exact restoration OK");
    }
    fs::remove_dir_all(temp).unwrap();
    println!("P02.06 verified base, derived code, old session, commit, stale and disable");
}
