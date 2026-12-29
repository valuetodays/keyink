use super::*;
use std::cell::{Cell, RefCell};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

struct Timer(Instant);

impl Drop for Timer {
    fn drop(&mut self) {
        let ms = self.0.elapsed().as_millis();
        let ok = !std::thread::panicking();
        println!("P05.12 end_unix_ms={} elapsed_ms={ms} success={ok}", now());
    }
}

pub(super) fn code(mut i: usize) -> String {
    let mut key = [b'a'; 4];
    for byte in key.iter_mut().rev() {
        *byte += (i % 25) as u8;
        i /= 25;
    }
    String::from_utf8(key.to_vec()).unwrap()
}

thread_local! {
    pub(super) static LEGACY: Cell<bool> = const { Cell::new(false) };
    static TRACE: RefCell<Option<Vec<(&'static str, Instant)>>> = const { RefCell::new(None) };
}

pub(super) fn mark(name: &'static str) {
    TRACE.with_borrow_mut(|trace| {
        if let Some(points) = trace {
            points.push((name, Instant::now()));
        }
    });
}

const STAGES: &str = "lock read parse edit encode create write sync close replace finish";

fn sample(store: &Store, version: u64, op: Edit) -> (Revision, Vec<u128>) {
    TRACE.set(Some(Vec::with_capacity(11)));
    let start = Instant::now();
    let result = store.edit_revision(Some(version), "aaaa", "样例0", op);
    mark("finish");
    let points = TRACE.take().unwrap();
    assert_eq!(points.len(), 11);
    let mut previous = start;
    let mut times = Vec::new();
    for ((name, end), expected) in points.into_iter().zip(STAGES.split_whitespace()) {
        assert_eq!(name, expected);
        times.push(end.duration_since(previous).as_nanos());
        previous = end;
    }
    let total = previous.duration_since(start).as_nanos();
    assert_eq!(total, times.iter().sum::<u128>());
    times.push(total);
    (result.unwrap(), times)
}

pub(super) fn report(label: &str, rows: usize, stages: &str, mut samples: Vec<Vec<u128>>) {
    assert_eq!(samples.len(), 20);
    let count = stages.split_whitespace().count();
    assert!(samples.iter().all(|sample| sample.len() == count + 1));
    samples.sort_by_key(|sample| sample[count]);
    let stages = format!("{stages} total");
    for (i, stage) in stages.split_whitespace().enumerate() {
        let mut values: Vec<_> = samples.iter().map(|sample| sample[i]).collect();
        values.sort_unstable();
        let (p50, p95, max) = (values[9], values[18], values[19]);
        let (slow, worst) = (samples[18][i], samples[19][i]);
        let prefix = format!("{label} rows={rows} stage={stage} n=20 ns_p50={p50}");
        println!("{prefix} p95={p95} max={max} at19={slow} at20={worst}");
    }
}

fn replay(rows: usize) {
    let name = format!("keyink-save-{}-{rows}-{}", std::process::id(), now());
    let root = std::env::temp_dir().join(name);
    fs::create_dir(&root).unwrap();
    let store = Store::new(&root);
    let seed = |data: &mut Personal| {
        for i in 0..rows / 10 {
            let key = code(i);
            for j in 0..8 {
                data.edit(&key, &format!("样例{j}"), Edit::Add).unwrap();
            }
            data.edit(&key, "样例7", Edit::Pin).unwrap();
            data.edit(&key, "样例0", Edit::Hide).unwrap();
        }
        Ok(())
    };
    let initial = store.upgrade(0, &root.join("seed"), seed, |_| Ok(()));
    assert_eq!(initial.unwrap().number(), 1);
    let mut samples = Vec::new();
    let mut control = Vec::new();
    for step in 0..44 {
        let legacy = matches!(step % 4, 0 | 3);
        LEGACY.set(legacy);
        let op = match step % 2 {
            0 => Edit::Show,
            _ => Edit::Hide,
        };
        let (revision, times) = sample(&store, step + 1, op);
        assert_eq!(revision.number(), step + 2);
        let expected = rows - usize::from(step % 2 == 0);
        assert_eq!(revision.data().rules().count(), expected);
        let disk = fs::read(root.join("personal.v1")).unwrap();
        assert!(revision.export().unwrap() == disk);
        LEGACY.set(!legacy);
        assert!(revision.export().unwrap() == disk);
        LEGACY.set(false);
        if step >= 4 {
            match legacy {
                true => control.push(times),
                false => samples.push(times),
            }
        }
    }
    let reopened = Store::new(&root).read().unwrap();
    assert_eq!(reopened.number(), 45);
    assert_eq!(reopened.data().rules().count(), rows);
    fs::remove_dir_all(root).unwrap();
    report("P05.12", rows, STAGES, samples);
    report("P05.12B", rows, STAGES, control);
    parse_trial::replay(rows, &reopened);
}

#[test]
fn profile_checked_saves() {
    let _timer = Timer(Instant::now());
    println!("P05.12 start_unix_ms={}", now());
    if cfg!(debug_assertions) {
        replay(100);
    } else {
        for rows in [1000, 10_000, 100_000] {
            replay(rows);
        }
    }
}
