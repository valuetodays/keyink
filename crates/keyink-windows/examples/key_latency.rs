//! P06.02. Synthetic warm input only. No file or display access.
use keyink_core::rime::Row;
use keyink_core::session::{Commit, Fifth, Outcome, Policy, Snapshot, Unique};
use keyink_dict::compiler::{Base, Compiled};
use keyink_windows::{Access, Bridge, Focus, Key};
use std::hint::black_box;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Instant;

#[path = "key_latency/mixed.rs"]
mod mixed;

const WARM: usize = 1000;
const RUNS: usize = 10_000;
const SIZES: [usize; 3] = [1000, 10_000, 100_000];

fn code(mut index: usize) -> String {
    let mut bytes = [0; 4];
    for byte in &mut bytes {
        *byte = b'a' + (index % 25) as u8;
        index /= 25;
    }
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn rank(sorted: &[u128], percent: usize) -> u128 {
    sorted[(sorted.len() * percent).div_ceil(100) - 1]
}

fn slow(value: u128) -> bool {
    value > 1_000_000
}

fn report(size: usize, name: &str, mut values: Vec<u128>, expected: usize) {
    assert_eq!(values.len(), expected);
    let peak = values.iter().enumerate().max_by_key(|pair| pair.1).unwrap();
    let position = peak.0 + 1;
    let max = *peak.1;
    let over = values.iter().filter(|&&v| slow(v)).count();
    values.sort_unstable();
    let [p50, p95, p99] = [50, 95, 99].map(|p| rank(&values, p));
    assert!(p50 <= p95 && p95 <= p99 && p99 <= max);
    println!(
        "key_ns rows={size} metric={name} n={expected} p50={p50} p95={p95} p99={p99} max={max} peak_index={position} over_ms={over}"
    );
}

struct Trial {
    base: Arc<Base>,
    codes: Vec<String>,
    words: Vec<String>,
    data: Arc<Compiled>,
    bridge: Bridge<Compiled>,
    focus: Focus,
}

impl Trial {
    fn new(size: usize) -> Self {
        let codes: Vec<_> = (0..size / 10).map(code).collect();
        let words: Vec<_> = (0..size).map(|i| format!("词{i:06}")).collect();
        let rows: Vec<_> = words
            .iter()
            .enumerate()
            .map(|(i, text)| Row {
                line: i + 1,
                raw: "",
                text,
                code: &codes[i / 10],
                weight: None,
                stem: None,
            })
            .collect();
        let base = Base::new(&rows);
        let data = Arc::new(base.compile(&[]).unwrap());
        let policy = Policy {
            unique: Unique::Auto,
            fifth: Fifth::Visible,
        };
        let mut bridge = Bridge::new(data.clone(), NonZeroUsize::new(5).unwrap(), policy);
        let focus = bridge.focus(Access::Editable);
        Self {
            base,
            codes,
            words,
            data,
            bridge,
            focus,
        }
    }

    fn replay<const SPLIT: bool>(&mut self) {
        let limits = [RUNS, RUNS, RUNS * 6, RUNS * 6, RUNS, RUNS, RUNS * 6];
        let mut samples = limits.map(Vec::with_capacity);
        let mut writes = 0;
        for round in 0..WARM + RUNS {
            let index = round * 7919 % self.codes.len();
            let target = &self.codes[index];
            let expected = &self.words[index * 10..index * 10 + 10];
            let record = round >= WARM;
            if SPLIT {
                let clock = Instant::now();
                let overhead = clock.elapsed().as_nanos();
                let start = Instant::now();
                let found = black_box(self.data.lookup(black_box(target)));
                let query = start.elapsed().as_nanos();
                assert!(found == expected, "lookup mismatch");
                if record {
                    samples[0].push(overhead);
                    samples[1].push(query);
                }
            }
            let letters = target.bytes().map(|b| b.to_ascii_uppercase());
            for (step, byte) in letters.chain([0x22, 0x20]).enumerate() {
                let key = Key::Virtual(byte.into());
                let begin = Instant::now();
                let owned = black_box(self.bridge.test(&self.focus, key));
                let tested = SPLIT.then(Instant::now);
                let outcome = black_box(self.bridge.press(&self.focus, key));
                let pressed = SPLIT.then(Instant::now);
                let applied = match &outcome {
                    Outcome::Submit(ticket) => {
                        let status = self.bridge.finish(&self.focus, ticket, |text| {
                            assert!(text == expected[5], "submission mismatch");
                            writes += 1;
                            true
                        });
                        status == Commit::Applied
                    }
                    _ => false,
                };
                let viewing = SPLIT.then(Instant::now);
                let view = black_box(self.bridge.view(&self.focus));
                let end = Instant::now();
                assert!(owned);
                if step == 5 {
                    assert!(applied && view.is_none());
                    assert_eq!(writes, round + 1);
                } else {
                    assert!(outcome == Outcome::Updated);
                    let page = view.unwrap();
                    assert!(page.code == &target[..(step + 1).min(4)]);
                    match step {
                        3 => assert!(page.items == &expected[..5]),
                        4 => assert!(page.items == &expected[5..]),
                        _ => assert!(page.items.is_empty()),
                    }
                }
                if !record {
                    continue;
                }
                if SPLIT {
                    let probe = tested.unwrap();
                    let press = pressed.unwrap().duration_since(probe);
                    let read = end.duration_since(viewing.unwrap());
                    samples[2].push(probe.duration_since(begin).as_nanos());
                    samples[3].push(press.as_nanos());
                    if step == 3 {
                        samples[4].push(read.as_nanos());
                    }
                    if step == 4 {
                        samples[5].push((press + read).as_nanos());
                    }
                } else {
                    samples[6].push(end.duration_since(begin).as_nanos());
                }
            }
        }
        let size = self.words.len();
        let [clock, query, probe, press, view, next, total] = samples;
        if SPLIT {
            report(size, "clock", clock, RUNS);
            report(size, "query", query, RUNS);
            report(size, "probe", probe, RUNS * 6);
            report(size, "press", press, RUNS * 6);
            report(size, "view", view, RUNS);
            report(size, "next", next, RUNS);
        } else {
            report(size, "total", total, RUNS * 6);
        }
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--mixed") {
        mixed::experiment();
        return;
    }
    for size in SIZES {
        let mut trial = Trial::new(size);
        trial.replay::<true>();
        trial.replay::<false>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn nearest_rank_and_strict_outliers() {
        let values: Vec<_> = (1..=101).collect();
        assert_eq!(rank(&values, 50), 51);
        assert_eq!(rank(&values, 95), 96);
        assert_eq!(rank(&values, 99), 100);
        assert!(!slow(1_000_000));
        assert!(slow(1_000_001));
    }

    #[test]
    fn every_cycle_visits_each_code_once() {
        for size in SIZES {
            let count = size / 10;
            let codes: BTreeSet<_> = (0..count).map(|i| code(i * 7919 % count)).collect();
            assert_eq!(codes.len(), count);
        }
    }
}
