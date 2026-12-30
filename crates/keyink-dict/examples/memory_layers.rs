//! P05.12H. Run only via scripts/test-memory-layers.ps1 in a fresh directory.
use keyink_core::composition::Input;
use keyink_core::rime;
use keyink_core::session::{Event, Fifth, Policy, Session, Snapshot, Unique};
use keyink_dict::Package;
use keyink_dict::compiler::personal::storage::Revision;
use keyink_dict::compiler::{Base, Compiled, Layer};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::io::{self, Write as _};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn code(mut index: usize) -> String {
    let mut bytes = [b'a'; 4];
    for byte in bytes.iter_mut().rev() {
        *byte += (index % 25) as u8;
        index /= 25;
    }
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn write_new(name: &str, data: &str) {
    let mut file = fs::File::create_new(name).unwrap();
    file.write_all(data.as_bytes()).unwrap();
}

fn seed(groups: usize) {
    let mut base = String::from("---\ncolumns:\n  - text\n  - code\n  - weight\n  - stem\n...\n");
    let mut extra = String::from("code\ttext\tweight\n");
    for i in 0..groups {
        let key = code(i);
        writeln!(base, "基础\t{key}").unwrap();
        writeln!(extra, "{key}\t扩展\t1").unwrap();
    }
    write_new("base", &base);
    write_new("extra", &extra);
    for (generation, pin) in [(1, 7), (2, 6)] {
        let mut body = format!("keyink-personal-v1\t{generation}\n");
        for i in 0..groups {
            let key = code(i);
            for j in 0..8 {
                writeln!(body, "A\t{key}\t样例{j}").unwrap();
            }
            writeln!(body, "P\t{key}\t样例{pin}").unwrap();
            writeln!(body, "H\t{key}\t样例0").unwrap();
        }
        let hash = Sha256::digest(body.as_bytes());
        write_new(&generation.to_string(), &format!("{hash:x}\n{body}"));
    }
}

struct View {
    lower: Arc<Compiled>,
    pages: BTreeMap<String, Vec<String>>,
}

impl Snapshot for View {
    fn lookup(&self, code: &str) -> &[String] {
        match self.pages.get(code) {
            Some(page) => page,
            None => self.lower.lookup(code),
        }
    }
}

struct Probe(Instant, String);

impl Probe {
    fn point(&mut self, stage: &str, bytes: usize, capacity: usize) {
        let us = self.0.elapsed().as_micros();
        println!("{stage} {us} {bytes} {capacity}");
        io::stdout().flush().unwrap();
        let mut ack = String::new();
        io::stdin().read_line(&mut ack).unwrap();
        assert!(ack.trim() == "ok");
        self.0 = Instant::now();
    }
}

fn lower(probe: &mut Probe, groups: usize) -> Arc<Compiled> {
    let bytes = fs::read("base").unwrap();
    probe.point("base_read", bytes.len(), bytes.capacity());
    let rows = rime::parse(&bytes).unwrap();
    assert_eq!(rows.len(), groups);
    probe.point("base_rows", rows.len(), rows.capacity());
    let base = Base::new(&rows);
    probe.point("base_index", groups, 0);
    drop(rows);
    drop(bytes);
    probe.point("base_only", groups, 0);

    let extra = fs::read("extra").unwrap();
    probe.point("extra_read", extra.len(), extra.capacity());
    let hash = Sha256::digest(&extra);
    let manifest = format!(
        "format_version=1\nschema='wubi86'\nid='lab'\nversion='1.0.0'\n\
         source='fixture'\nlicense='synthetic'\nentries_sha256='{hash:x}'"
    );
    let package = Package::parse(manifest.as_bytes(), &extra).unwrap();
    assert_eq!(package.entries().len(), groups);
    probe.point("package", groups, 0);
    let compiled = Arc::new(base.compile(&[Layer::new(&package, 1)]).unwrap());
    probe.point("extra_index", groups, 0);
    drop(package);
    drop(extra);
    assert!(compiled.origins("aaaa", "扩展") == ["lab"]);
    assert!(compiled.origins("aaaa", "基础") == ["@base"]);
    probe.point("lower", groups, 0);
    compiled
}

fn load(probe: &mut Probe, lower: &Arc<Compiled>, groups: usize, number: u64) -> Arc<View> {
    let bytes = fs::read(number.to_string()).unwrap();
    probe.point("read", bytes.len(), bytes.capacity());
    let revision = Revision::parse(&bytes).unwrap();
    assert_eq!(revision.number(), number);
    assert_eq!(revision.data().rules().count(), groups * 10);
    let pages = match probe.1.as_str() {
        "measure" => {
            probe.point("parsed", groups * 10, 0);
            let pages = revision.data().overlay(lower.as_ref());
            assert_eq!(pages.len(), groups);
            probe.point("overlay", groups, 0);
            drop(revision);
            drop(bytes);
            pages
        }
        #[cfg(feature = "overlay-trial")]
        _ => {
            drop(bytes);
            probe.point("parsed", groups * 10, 0);
            let pages = match probe.1.as_str() {
                "borrow" => {
                    let pages = revision.data().overlay(lower.as_ref());
                    drop(revision);
                    pages
                }
                "copy" => {
                    let pages = revision.trial_copy(lower.as_ref());
                    drop(revision);
                    pages
                }
                "consume" => revision.into_overlay(lower.as_ref()),
                _ => unreachable!(),
            };
            assert_eq!(pages.len(), groups);
            probe.point("overlay", groups, 0);
            pages
        }
        #[cfg(not(feature = "overlay-trial"))]
        _ => unreachable!(),
    };
    let view = Arc::new(View {
        lower: Arc::clone(lower),
        pages,
    });
    probe.point("retained", groups, 0);
    view
}

fn verify(view: &View, groups: usize, pin: usize) {
    let mut expected = vec![format!("样例{pin}"), "扩展".into(), "基础".into()];
    for j in 1..8 {
        if j != pin {
            expected.push(format!("样例{j}"));
        }
    }
    for i in 0..groups {
        assert!(view.lookup(&code(i)) == expected);
    }
}

fn session(view: &Arc<View>) -> Session<View> {
    let policy = Policy {
        unique: Unique::Manual,
        fifth: Fifth::Wait,
    };
    Session::new(Arc::clone(view), 9.try_into().unwrap(), policy)
}

fn replay(groups: usize, mode: String) {
    let mut probe = Probe(Instant::now(), mode);
    probe.point("warm", 0, 0);
    probe.point("baseline", 0, 0);
    let compiled = lower(&mut probe, groups);
    let weak = Arc::downgrade(&compiled);
    let old = load(&mut probe, &compiled, groups, 1);
    verify(&old, groups, 7);
    let mut first = session(&old);
    let size = size_of::<Session<View>>();
    probe.point("one", 1, size);
    let others: Vec<_> = (0..32767).map(|_| session(&old)).collect();
    assert_eq!(Arc::strong_count(&old), 32769);
    probe.point("batch", others.len() + 1, size);
    for _ in 0..4 {
        first.handle(Event::Edit(Input::Letter('a')));
    }
    assert!(first.page() == old.lookup("aaaa"));
    assert!(others.iter().all(|s| s.code().is_empty()));
    drop(others);
    probe.point("single", 1, size);
    let next = load(&mut probe, &compiled, groups, 2);
    verify(&next, groups, 6);
    verify(&old, groups, 7);
    first.replace_snapshot(Arc::clone(&next));
    assert!(first.page() == old.lookup("aaaa"));
    let previous = Arc::downgrade(&old);
    drop(old);
    assert!(previous.upgrade().is_some());
    drop(first);
    assert!(previous.upgrade().is_none());
    probe.point("new_only", groups, 0);
    drop(next);
    assert_eq!(Arc::strong_count(&compiled), 1);
    drop(compiled);
    assert!(weak.upgrade().is_none());
    drop((weak, previous));
    probe.point("released", 0, 0);
    std::thread::sleep(Duration::from_secs(5));
    probe.point("settled", 0, 0);
    let mut corrupt = fs::read("2").unwrap();
    corrupt[0] ^= 1;
    assert!(Revision::parse(&corrupt).is_err());
}

#[cfg(feature = "overlay-trial")]
fn lifetime(rows: usize, early: bool) {
    let mut probe = Probe(Instant::now(), String::new());
    probe.point("warm", 0, 0);
    probe.point("baseline", 0, 0);
    let mut bytes = fs::read("1").unwrap();
    probe.point("read", bytes.len(), bytes.capacity());
    let revision = Revision::trial_parse(&bytes, early, |stage, len, cap| {
        match stage {
            "rows" => assert!(len == rows && cap >= rows),
            "checked" => assert!(len == rows && cap == rows / 10),
            "strings" => assert!(len == rows + rows / 10 && cap == rows * 2),
            "payload" => assert!(len == rows * 7 + rows / 10 * 4 && cap >= len),
            "encoded" => assert!(len == bytes.len() && cap >= len),
            "body" => assert!(len + 65 == bytes.len() && cap >= len),
            "decision" => {}
            _ => unreachable!(),
        }
        probe.point(stage, len, cap);
    })
    .unwrap();
    assert_eq!(revision.number(), 1);
    assert_eq!(revision.data().rules().count(), rows);
    drop(revision);
    probe.point("released", 0, 0);
    std::thread::sleep(Duration::from_secs(5));
    probe.point("settled", 0, 0);

    let original = Revision::parse(&bytes).unwrap();
    let trial = Revision::trial_parse(&bytes, early, |_, _, _| {}).unwrap();
    assert!(original.export().unwrap() == bytes);
    assert!(trial.export().unwrap() == bytes);
    bytes[0] ^= 1;
    assert!(Revision::parse(&bytes).is_err());
    assert!(Revision::trial_parse(&bytes, early, |_, _, _| {}).is_err());
}

#[cfg(feature = "overlay-trial")]
fn parser(rows: usize, mode: &str) {
    let mut probe = Probe(Instant::now(), String::new());
    probe.point("warm", 0, 0);
    let bytes = fs::read("1").unwrap();
    probe.point("input", bytes.len(), bytes.capacity());
    let first = Revision::parser_trial(&bytes, mode).unwrap();
    probe.point("first", rows, 0);
    assert_eq!(first.number(), 1);
    assert_eq!(first.data().rules().count(), rows);
    drop(first);
    probe.point("released", 0, 0);
    let mut times = Vec::with_capacity(20);
    for step in 0..22 {
        let start = Instant::now();
        let parsed = Revision::parser_trial(&bytes, mode).unwrap();
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(parsed.number(), 1);
        assert_eq!(parsed.data().rules().count(), rows);
        assert!(parsed.export().unwrap() == bytes);
        if step >= 2 {
            times.push(usize::try_from(elapsed).unwrap());
        }
    }
    assert_eq!(times.len(), 20);
    times.sort_unstable();
    probe.point("timing", times[9], times[18]);
    std::thread::sleep(Duration::from_secs(2));
    probe.point("settled", 0, 0);
}

#[cfg(feature = "overlay-trial")]
fn ratio_widths(rows: usize, shape: &str) -> Vec<usize> {
    assert_eq!(rows, 100_000);
    let (layout, value) = shape.split_once('-').unwrap();
    let percent = value.parse::<usize>().unwrap();
    assert!(matches!(percent, 0 | 1 | 5 | 10 | 20 | 30 | 50 | 70 | 90));
    let extra = rows / 100 * percent;
    let distinct = rows - extra;
    let stride = match layout {
        "spread" => 1,
        "cluster" => 10,
        _ => unreachable!(),
    };
    let targets = distinct / stride;
    let mut widths = vec![1; distinct];
    let mut carry = 0;
    for width in widths.iter_mut().step_by(stride) {
        carry += extra;
        *width += carry / targets;
        carry %= targets;
    }
    assert_eq!(carry, 0);
    assert_eq!(widths.len() * 100, rows * (100 - percent));
    assert_eq!(widths.iter().sum::<usize>(), rows);
    for (index, width) in widths.iter().enumerate() {
        if index % stride == 0 {
            assert!((extra / targets..=extra.div_ceil(targets)).contains(&(width - 1)));
        } else {
            assert_eq!(*width, 1);
        }
    }
    widths
}

#[cfg(all(test, feature = "overlay-trial"))]
#[test]
fn reuse_counts_match_opportunities() {
    for percent in [0, 1, 5, 10, 20, 30, 50, 70, 90] {
        let spread = ratio_widths(100_000, &format!("spread-{percent}"));
        let cluster = ratio_widths(100_000, &format!("cluster-{percent}"));
        for widths in [&spread, &cluster] {
            let repeats: usize = widths.iter().map(|count| count - 1).sum();
            assert_eq!(repeats, percent * 1000);
        }
        if percent == 0 {
            assert_eq!(spread, cluster);
        }
        if percent == 90 {
            assert!(spread.iter().all(|&count| count == 10));
            assert_eq!(cluster.iter().filter(|&&count| count == 91).count(), 1000);
        }
    }
}

#[cfg(feature = "overlay-trial")]
fn distribution(rows: usize, shape: &str) {
    use keyink_dict::compiler::personal::Edit;

    let mixed = shape.starts_with("mixed-");
    let shape = shape.strip_prefix("mixed-").unwrap_or(shape);
    let widths = match shape {
        name if name.starts_with("spread-") || name.starts_with("cluster-") => {
            ratio_widths(rows, name)
        }
        "hot" => vec![rows / 10; 10],
        "tail" => {
            let unit = rows / 1000;
            let mut counts = vec![200; unit];
            counts.extend(std::iter::repeat_n(20, 10 * unit));
            counts.extend(std::iter::repeat_n(5, 40 * unit));
            counts.extend(std::iter::repeat_n(1, 400 * unit));
            counts
        }
        _ => {
            let width = shape.parse::<usize>().unwrap();
            assert!(matches!(width, 1 | 2 | 5 | 10 | 20));
            vec![width; rows / width]
        }
    };
    assert_eq!(widths.iter().sum::<usize>(), rows);
    let header = "keyink-personal-v1\t1\n";
    let mut body = String::from(header);
    let mut serial = 0_usize;
    for (index, count) in widths.iter().enumerate() {
        let key = code(index);
        let mut counts = [0; 3];
        for i in serial..serial + count {
            let slot = match (mixed, i % 5) {
                (true, 3) => 1,
                (true, 4) => 2,
                _ => 0,
            };
            counts[slot] += 1;
        }
        for (tag, amount) in ['A', 'P', 'H'].into_iter().zip(counts) {
            for _ in 0..amount {
                writeln!(body, "{tag}\t{key}\t词{serial:05}").unwrap();
                serial += 1;
            }
        }
    }
    assert_eq!(serial, rows);
    assert_eq!(body.len(), header.len() + 16 * rows);
    let hash = Sha256::digest(body.as_bytes());
    let document = format!("{hash:x}\n{body}");
    let parsed = Revision::parse(document.as_bytes()).unwrap();
    let mut totals = [0; 3];
    let mut rules = parsed.data().rules();
    for (index, count) in widths.into_iter().enumerate() {
        let key = code(index);
        for _ in 0..count {
            let (actual, _, edit) = rules.next().unwrap();
            assert!(actual == key);
            match edit {
                Edit::Add => totals[0] += 1,
                Edit::Pin => totals[1] += 1,
                Edit::Hide => totals[2] += 1,
                _ => unreachable!(),
            }
        }
    }
    assert!(rules.next().is_none());
    let expected = match mixed {
        true => [rows * 3 / 5, rows / 5, rows / 5],
        false => [rows, 0, 0],
    };
    assert_eq!(totals, expected);
    assert!(parsed.export().unwrap() == document.as_bytes());
    write_new("1", &document);
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        if let Some(loc) = info.location() {
            eprintln!("layer check failed line={}", loc.line());
        }
    }));
    let rows: usize = std::env::args().nth(2).unwrap().parse().unwrap();
    assert!(matches!(rows, 1000 | 10000 | 100000));
    match std::env::args().nth(1).as_deref() {
        #[cfg(feature = "overlay-trial")]
        Some(mode @ ("K0" | "K1" | "K2" | "K3" | "M1" | "N1")) => parser(rows, mode),
        #[cfg(feature = "overlay-trial")]
        Some("distribution") => distribution(rows, &std::env::args().nth(3).unwrap()),
        Some("seed") => seed(rows / 10),
        Some("measure") => replay(rows / 10, "measure".into()),
        #[cfg(feature = "overlay-trial")]
        Some(mode @ ("borrow" | "consume" | "copy")) => replay(rows / 10, mode.into()),
        #[cfg(feature = "overlay-trial")]
        Some(mode @ ("hold" | "early")) => lifetime(rows, mode == "early"),
        _ => panic!(),
    }
}
