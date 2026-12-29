use super::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::time::Instant;

thread_local! {
    static POINTS: RefCell<Option<Vec<(&'static str, Instant)>>> = const { RefCell::new(None) };
}

pub(super) fn mark(name: &'static str) {
    POINTS.with_borrow_mut(|trace| {
        if let Some(points) = trace {
            points.push((name, Instant::now()));
        }
    });
}

const PARTS: &str = "header digest rows canonical finish";

fn tree_parse(bytes: &[u8]) -> Result<Revision, Error> {
    let mut seen = BTreeSet::new();
    Revision::parse_with(bytes, move |line| {
        let within_limit = seen.len() < ROW_LIMIT;
        within_limit && seen.insert(line)
    })
}

fn measure(bytes: &[u8], rows: usize, number: u64, tree: bool) -> Vec<u128> {
    POINTS.set(Some(Vec::with_capacity(5)));
    let start = Instant::now();
    let parsed = match tree {
        true => tree_parse(bytes),
        false => Revision::parse(bytes),
    };
    mark("finish");
    let points = POINTS.take().unwrap();
    assert_eq!(points.len(), 5);
    let mut previous = start;
    let mut times = Vec::new();
    for ((name, end), expected) in points.into_iter().zip(PARTS.split_whitespace()) {
        assert_eq!(name, expected);
        times.push(end.duration_since(previous).as_nanos());
        previous = end;
    }
    let total = previous.duration_since(start).as_nanos();
    assert_eq!(total, times.iter().sum::<u128>());
    times.push(total);
    let parsed = parsed.unwrap();
    assert_eq!(parsed.number(), number);
    assert_eq!(parsed.data().rules().count(), rows);
    assert!(parsed.export().unwrap() == bytes);
    times
}

fn distinct(document: &str, hash: bool, rows: usize) -> u128 {
    let start = Instant::now();
    let lines = document.lines().skip(2);
    if hash {
        let mut seen = HashSet::new();
        for line in lines {
            assert!(seen.insert(line));
        }
        assert_eq!(seen.len(), rows);
    } else {
        let mut seen = BTreeSet::new();
        for line in lines {
            assert!(seen.insert(line));
        }
        assert_eq!(seen.len(), rows);
    }
    start.elapsed().as_nanos()
}

fn build(document: &str, number: u64) -> u128 {
    let start = Instant::now();
    let mut data = Personal::default();
    for line in document.lines().skip(2) {
        insert_rule(&mut data, line).unwrap();
    }
    let elapsed = start.elapsed().as_nanos();
    let revision = Revision { number, data };
    assert!(revision.export().unwrap() == document.as_bytes());
    elapsed
}

pub(super) fn replay(rows: usize, revision: &Revision) {
    let bytes = revision.export().unwrap();
    let document = std::str::from_utf8(&bytes).unwrap();
    let mut samples = Vec::new();
    let mut control = Vec::new();
    let mut trials = Vec::new();
    for step in 0..22 {
        let hash_first = step % 2 == 0;
        let a = measure(&bytes, rows, revision.number(), !hash_first);
        let b = measure(&bytes, rows, revision.number(), hash_first);
        let (times, baseline) = match hash_first {
            true => (a, b),
            false => (b, a),
        };
        let first = distinct(document, hash_first, rows);
        let second = distinct(document, !hash_first, rows);
        let (tree, hash) = match hash_first {
            true => (second, first),
            false => (first, second),
        };
        let rules = build(document, revision.number());
        if step >= 2 {
            samples.push(times);
            control.push(baseline);
            trials.push([tree, hash, rules]);
        }
    }
    profile::report("P05.12C", rows, PARTS, samples);
    profile::report("P05.12D", rows, PARTS, control);
    let mut seen = HashSet::new();
    for line in document.lines().skip(2) {
        assert!(seen.insert(line));
    }
    let capacity = seen.capacity();
    println!("P05.12D rows={rows} capacity={capacity}");
    assert_eq!(trials.len(), 20);
    for (index, stage) in ["tree", "hash", "build"].into_iter().enumerate() {
        trials.sort_unstable_by_key(|trial| trial[index]);
        let [p50, p95, max] = [9, 18, 19].map(|i| trials[i][index]);
        let prefix = format!("P05.12C rows={rows} stage={stage} n=20");
        println!("{prefix} ns_p50={p50} p95={p95} max={max}");
    }
}

fn fixture(lines: &str) -> Vec<u8> {
    let body = format!("keyink-personal-v1\t1\n{lines}");
    let hash = Sha256::digest(body.as_bytes());
    format!("{hash:x}\n{body}").into_bytes()
}

#[test]
fn reject_invalid_rows_even_with_valid_checksum() {
    let mut good = fixture("A\tq\t甲\nP\tq\t甲\n");
    assert!(Revision::parse(&good).is_ok());
    assert!(tree_parse(&good).is_ok());
    good[0] ^= 1;
    assert!(matches!(tree_parse(&good), Err(Error::Invalid)));
    assert!(matches!(Revision::parse(&good), Err(Error::Invalid)));
    for lines in [
        "A\tq\t甲\nA\tq\t乙\nA\tq\t甲\n",
        "P\tq\t甲\nA\tq\t甲\n",
        "X\tq\t甲\n",
    ] {
        let bytes = fixture(lines);
        assert!(matches!(tree_parse(&bytes), Err(Error::Invalid)));
        let parsed = Revision::parse(&bytes);
        assert!(matches!(parsed, Err(Error::Invalid)));
    }
}

#[cfg(any(windows, target_os = "linux"))]
mod memory;
