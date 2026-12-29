//! Synthetic personal dictionary replay. Never accepts a real user directory.
use keyink_dict::compiler::Base;
use keyink_dict::compiler::personal::Edit;
use keyink_dict::compiler::personal::storage::{Error, Revision, Store};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

struct Trial(Instant);

fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

impl Drop for Trial {
    fn drop(&mut self) {
        let elapsed = self.0.elapsed().as_millis();
        let ok = !std::thread::panicking();
        let end = now();
        println!("P05.10A end_unix_ms={end} elapsed_ms={elapsed} success={ok}");
    }
}

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn code(mut index: usize) -> String {
    let mut bytes = [b'a'; 4];
    for byte in bytes.iter_mut().rev() {
        *byte += (index % 25) as u8;
        index /= 25;
    }
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn seed(groups: usize) -> Vec<u8> {
    let mut body = String::from("keyink-personal-v1\t1\n");
    for i in 0..groups {
        let key = code(i);
        for j in 0..8 {
            writeln!(body, "A\t{key}\t样例{j}").unwrap();
        }
        writeln!(body, "P\t{key}\t样例7").unwrap();
        writeln!(body, "H\t{key}\t样例0").unwrap();
    }
    let hash = Sha256::digest(body.as_bytes());
    format!("{hash:x}\n{body}").into_bytes()
}

fn report(label: &str, rows: usize, mut values: Vec<u128>) {
    assert_eq!(values.len(), 20);
    values.sort_unstable();
    let (p50, p95, max) = (values[9], values[18], values[19]);
    println!("P05.10A rows={rows} stage={label} n=20 us_p50={p50} p95={p95} max={max}");
}

fn replay(rows: usize) {
    let groups = rows / 10;
    let name = format!("keyink-scale-{}-{rows}-{}", std::process::id(), now());
    let path = std::env::temp_dir().join(name);
    fs::create_dir(&path).unwrap();
    let folder = Folder(path);
    let live = folder.0.join("personal.v1");
    let bytes = seed(groups);
    Revision::parse(&bytes).unwrap().save_new(&live).unwrap();
    let store = Store::new(&folder.0);
    let base = Base::new(&[]).compile(&[]).unwrap();
    let mut edits = Vec::new();
    let mut reads = Vec::new();
    let mut builds = Vec::new();
    let mut number = 1;
    for step in 0..22 {
        let show = step % 2 == 0;
        let op = match show {
            true => Edit::Show,
            false => Edit::Hide,
        };
        let start = Instant::now();
        let next = store.edit_checked(Some(number), "aaaa", "样例0", op);
        let edit = start.elapsed().as_micros();
        number += 1;
        assert_eq!(next, Ok(number));
        let start = Instant::now();
        let revision = store.read().unwrap();
        let read = start.elapsed().as_micros();
        assert_eq!(revision.number(), number);
        let start = Instant::now();
        let pages = revision.data().overlay(&base);
        let build = start.elapsed().as_micros();
        assert_eq!(pages.len(), groups);
        let first = &pages["aaaa"];
        assert_eq!(first.len(), 7 + usize::from(show));
        assert!(first[0] == "样例7");
        assert_eq!(first.iter().any(|s| s == "样例0"), show);
        if step >= 2 {
            edits.push(edit);
            reads.push(read);
            builds.push(build);
        }
    }
    let reopened = Store::new(&folder.0).read().unwrap();
    assert_eq!(reopened.number(), 23);
    assert_eq!(reopened.data().rules().count(), rows);
    let pages = reopened.data().overlay(&base);
    let expected = [
        "样例7", "样例1", "样例2", "样例3", "样例4", "样例5", "样例6",
    ];
    for i in 0..groups {
        assert!(pages[&code(i)] == expected);
    }
    if rows == 100_000 {
        let before = fs::read(&live).unwrap();
        let extra = store.edit("y", "额外", Edit::Add);
        assert_eq!(extra, Err(Error::Invalid));
        assert!(fs::read(&live).unwrap() == before);
    }
    drop(folder);
    assert!(!live.exists());
    let size = bytes.len();
    println!("P05.10A rows={rows} bytes={size} revision=23 verified");
    report("edit", rows, edits);
    report("read", rows, reads);
    report("overlay", rows, builds);
}

fn main() {
    let _trial = Trial(Instant::now());
    let os = std::env::consts::OS;
    println!("P05.10A start_unix_ms={} os={os}", now());
    for rows in [1000, 10_000, 100_000] {
        replay(rows);
    }
}
