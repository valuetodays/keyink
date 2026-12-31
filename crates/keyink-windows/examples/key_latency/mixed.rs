//! P06.03. Fixed synthetic streams and prebuilt snapshots only.
use super::*;
use keyink_core::routing::Language;
use keyink_dict::Package;
use keyink_dict::compiler::personal::{Edit, Personal};
use keyink_dict::compiler::{Failure, Layer};
use sha2::{Digest, Sha256};
use std::fmt::Write;

const FIRST: [&str; 2] = ["甲", "乙"];
const LAST: [&str; 2] = ["旧词", "新词"];
const FRONT: [&str; 5] = ["一", "二", "三", "四", "五"];

fn vk(byte: u8) -> Key {
    Key::Virtual(byte.into())
}

enum Expect {
    Edit,
    Write(&'static str),
    Route(Outcome),
}

struct Stream {
    bridge: Bridge<Compiled>,
    focus: Focus,
    writes: usize,
    keys: Vec<u128>,
}

impl Stream {
    fn new(data: Arc<Compiled>) -> Self {
        let policy = Policy {
            unique: Unique::Auto,
            fifth: Fifth::Visible,
        };
        let mut bridge = Bridge::new(data, NonZeroUsize::new(5).unwrap(), policy);
        let focus = bridge.focus(Access::Editable);
        Self {
            bridge,
            focus,
            writes: 0,
            keys: Vec::with_capacity(RUNS * 29),
        }
    }

    fn step(&mut self, key: Key, expected: Expect, code: &str, items: &[&str]) {
        let begin = Instant::now();
        let owned = black_box(self.bridge.test(&self.focus, key));
        let result = black_box(self.bridge.press(&self.focus, key));
        if let Outcome::Submit(ticket) = &result {
            let Expect::Write(word) = expected else {
                panic!("unexpected write");
            };
            let status = self.bridge.finish(&self.focus, ticket, |text| {
                assert!(text == word);
                self.writes += 1;
                true
            });
            assert!(status == Commit::Applied);
        }
        let view = black_box(self.bridge.view(&self.focus));
        let elapsed = begin.elapsed().as_nanos();
        assert_eq!(owned, !matches!(expected, Expect::Route(Outcome::Pass)));
        match expected {
            Expect::Edit => assert!(result == Outcome::Updated),
            Expect::Write(_) => assert!(matches!(result, Outcome::Submit(_))),
            Expect::Route(route) => assert!(result == route),
        }
        if code.is_empty() {
            assert!(view.is_none());
        } else {
            let page = view.unwrap();
            assert!(page.code == code && page.items == items);
            assert_eq!(page.empty_code, code.len() == 4 && items.is_empty());
        }
        self.keys.push(elapsed);
    }

    fn round(&mut self, old: usize, next: usize, data: &[Arc<Compiled>; 2], swap: &mut Vec<u128>) {
        use Expect::{Edit, Route, Write};
        let before = self.writes;
        self.step(vk(b'A'), Edit, "a", &[FIRST[old], "字"]);
        self.step(vk(b'2'), Write("字"), "", &[]);
        self.step(vk(b'B'), Edit, "b", &[]);
        self.step(vk(b'B'), Edit, "bb", &["短词"]);
        self.step(vk(b' '), Write("短词"), "", &[]);
        self.step(vk(b'C'), Edit, "c", &[]);
        self.step(vk(b'C'), Edit, "cc", &[]);
        self.step(vk(b'C'), Edit, "ccc", &["组合"]);
        self.step(Key::Mark(','), Write("组合，"), "", &[]);
        for code in ["d", "dd", "ddd"] {
            self.step(vk(b'D'), Edit, code, &[]);
        }
        self.step(vk(b'D'), Write("独"), "", &[]);
        for code in ["y", "yy", "yyy"] {
            self.step(vk(b'Y'), Edit, code, &[]);
        }
        self.step(vk(b'Y'), Edit, "yyyy", &FRONT);
        if next != old {
            let start = Instant::now();
            self.bridge.replace_snapshot(data[next].clone());
            swap.push(start.elapsed().as_nanos());
        }
        self.step(vk(0x22), Edit, "yyyy", &[LAST[old]]);
        self.step(vk(b'A'), Write(LAST[old]), "a", &[FIRST[next], "字"]);
        self.step(vk(b' '), Write(FIRST[next]), "", &[]);
        for code in ["x", "xx", "xxx", "xxxx"] {
            self.step(vk(b'X'), Edit, code, &[]);
        }
        self.step(vk(8), Edit, "xxx", &[]);
        self.step(vk(27), Route(Outcome::Cleared), "", &[]);
        self.toggle(Language::English);
        self.step(vk(b'A'), Route(Outcome::Pass), "", &[]);
        self.toggle(Language::Chinese);
        assert_eq!(self.writes, before + 6);
    }

    fn toggle(&mut self, language: Language) {
        let route = Expect::Route(Outcome::Switched(language));
        self.step(Key::ShiftTap, route, "", &[]);
    }
}

fn daily(size: usize, data: &[Arc<Compiled>; 2], hot: bool) {
    let mut stream = Stream::new(data[0].clone());
    let mut swap = Vec::with_capacity(RUNS);
    let mut old = 0;
    for i in 0..WARM + RUNS {
        if i == WARM {
            assert_eq!(stream.keys.len(), WARM * 29);
            stream.keys.clear();
            swap.clear();
        }
        let next = old ^ usize::from(hot);
        stream.round(old, next, data, &mut swap);
        old = next;
    }
    assert_eq!(stream.writes, (WARM + RUNS) * 6);
    if hot {
        report(size, "publish", swap, RUNS);
        report(size, "hot", stream.keys, RUNS * 29);
    } else {
        assert!(swap.is_empty());
        report(size, "daily", stream.keys, RUNS * 29);
    }
}

fn refusal(data: &[Arc<Compiled>; 2]) {
    let mut s = Stream::new(data[0].clone());
    for code in ["y", "yy", "yyy"] {
        s.step(vk(b'Y'), Expect::Edit, code, &[]);
    }
    s.step(vk(b'Y'), Expect::Edit, "yyyy", &FRONT);
    s.step(vk(0x22), Expect::Edit, "yyyy", &[LAST[0]]);
    let Outcome::Submit(ticket) = s.bridge.press(&s.focus, vk(b'A')) else {
        panic!("missing request");
    };
    s.bridge.replace_snapshot(data[1].clone());
    let mut attempts = 0;
    let status = s.bridge.finish(&s.focus, &ticket, |text| {
        assert!(text == LAST[0]);
        attempts += 1;
        false
    });
    assert_eq!(attempts, 1);
    assert!(status == Commit::Unconsumed('a'));
    let stale = s.bridge.finish(&s.focus, &ticket, |_| unreachable!());
    assert!(stale == Commit::Stale);
    assert!(s.bridge.view(&s.focus).unwrap().items == [LAST[0]]);
    s.step(vk(b'A'), Expect::Write(LAST[0]), "a", &[FIRST[1], "字"]);
    s.step(vk(b' '), Expect::Write(FIRST[1]), "", &[]);
    assert_eq!(s.writes, 2);
}

fn package(tsv: &str) -> Package {
    let digest = format!("{:x}", Sha256::digest(tsv.as_bytes()));
    let manifest = format!(
        "format_version=1\nid='extra'\nversion='1.0.0'\nschema='wubi86'\nsource='fixture'\nlicense='test'\nentries_sha256='{digest}'"
    );
    Package::parse(manifest.as_bytes(), tsv.as_bytes()).unwrap()
}

fn snapshots(base: &Arc<Base>, layer: Layer<'_>, mut rules: Personal) -> [Arc<Compiled>; 2] {
    for (code, word) in [("bb", "短词"), ("ccc", "组合"), ("dddd", "独")] {
        rules.edit(code, word, Edit::Add).unwrap();
    }
    for word in FRONT {
        rules.edit("yyyy", word, Edit::Add).unwrap();
    }
    [0, 1].map(|i| {
        if i == 1 {
            rules.edit("a", FIRST[0], Edit::Remove).unwrap();
            rules.edit("a", "字", Edit::Remove).unwrap();
            rules.edit("yyyy", LAST[0], Edit::Remove).unwrap();
        }
        rules.edit("a", FIRST[i], Edit::Add).unwrap();
        rules.edit("a", "字", Edit::Add).unwrap();
        rules.edit("yyyy", LAST[i], Edit::Add).unwrap();
        Arc::new(rules.compile(base, &[layer]).unwrap())
    })
}

fn measure(trial: &mut Trial, name: &str, compiled: Compiled, elapsed: u128) {
    println!("group={name} compile_ns={elapsed}");
    trial.data = Arc::new(compiled);
    trial.bridge.replace_snapshot(trial.data.clone());
    trial.replay::<true>();
    trial.replay::<false>();
}

fn run(size: usize) {
    println!("group=base rows={size}");
    let mut trial = Trial::new(size);
    trial.replay::<true>();
    trial.replay::<false>();
    let mut tsv = String::from("code\ttext\tweight\n");
    let mut rules = Personal::default();
    let mut expected = trial.words.clone();
    for (i, code) in trial.codes.iter().enumerate() {
        let page = &mut expected[i * 10..i * 10 + 10];
        writeln!(tsv, "{code}\t{}\t1", page[0]).unwrap();
        let word = format!("新{i:06}");
        rules.edit(code, &word, Edit::Add).unwrap();
        rules.edit(code, &word, Edit::Pin).unwrap();
        rules.edit(code, &page[9], Edit::Pin).unwrap();
        rules.edit(code, &page[9], Edit::Hide).unwrap();
        page.rotate_right(1);
        page[0] = word;
    }
    let extra = package(&tsv);
    let layer = Layer::new(&extra, 1);
    let base = trial.base.clone();
    let start = Instant::now();
    let extended = base.compile(&[layer]).unwrap();
    let elapsed = start.elapsed().as_nanos();
    assert!(matches!(
        base.compile(&[layer, layer]),
        Err(Failure::DuplicateId)
    ));
    for (i, code) in trial.codes.iter().enumerate() {
        let origins = extended.origins(code, &trial.words[i * 10]);
        assert!(origins == ["@base", "extra"]);
    }
    measure(&mut trial, "extension", extended, elapsed);
    let start = Instant::now();
    let mixed = rules.compile(&base, &[layer]).unwrap();
    let elapsed = start.elapsed().as_nanos();
    trial.words = expected;
    measure(&mut trial, "personal", mixed, elapsed);
    let data = snapshots(&base, layer, rules);
    refusal(&data);
    daily(size, &data, false);
    daily(size, &data, true);
}

pub(super) fn experiment() {
    for size in SIZES {
        run(size);
    }
}
