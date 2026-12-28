//! Offline research tool for the pinned public Wubi86 and 8105 tables.
use keyink_core::rime::parse;
use std::collections::{BTreeMap, BTreeSet};

// Unicode 16.0.0 PropList, Unified_Ideograph. See docs/04 for provenance.
fn unified(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xfa0e..=0xfa0f
            | 0xfa11
            | 0xfa13..=0xfa14
            | 0xfa1f
            | 0xfa21
            | 0xfa23..=0xfa24
            | 0xfa27..=0xfa29
            | 0x20000..=0x2a6df
            | 0x2a700..=0x2b739
            | 0x2b740..=0x2b81d
            | 0x2b820..=0x2cea1
            | 0x2ceb0..=0x2ebe0
            | 0x2ebf0..=0x2ee5d
            | 0x30000..=0x3134a
            | 0x31350..=0x323af
    )
}

fn standard(source: &str) -> Result<Vec<char>, &'static str> {
    let mut seen = BTreeSet::new();
    let mut chars = Vec::new();
    for line in source.lines() {
        let (text, _) = line.split_once('\t').ok_or("invalid reference row")?;
        let mut it = text.chars();
        let ch = it.next().filter(|&c| unified(c)).ok_or("invalid scalar")?;
        if it.next().is_some() {
            return Err("expected one character");
        }
        if seen.insert(ch) {
            chars.push(ch);
        }
    }
    Ok(chars)
}

#[derive(Default)]
struct Index<'a> {
    codes: BTreeMap<char, BTreeSet<&'a str>>,
    phrases: BTreeSet<&'a str>,
    stems: Vec<(char, &'a str)>,
}

impl<'a> Index<'a> {
    fn add(&mut self, text: &'a str, code: &'a str, stem: Option<&'a str>) {
        if !(1..=4).contains(&code.len()) || !code.bytes().all(|b| (b'a'..=b'y').contains(&b)) {
            return;
        }
        if !text.chars().all(unified) {
            return;
        }
        let mut chars = text.chars();
        let Some(ch) = chars.next() else {
            return;
        };
        if chars.next().is_some() {
            self.phrases.insert(text);
            return;
        }
        self.codes.entry(ch).or_default().insert(code);
        if let Some(prefix) = stem {
            self.stems.push((ch, prefix));
        }
    }

    fn missing(&self, grade: &[char], min: usize) -> Vec<char> {
        grade
            .iter()
            .copied()
            .filter(|ch| {
                !self
                    .codes
                    .get(ch)
                    .is_some_and(|codes| codes.iter().any(|c| c.len() >= min))
            })
            .collect()
    }

    fn valid_stems(&self) -> bool {
        self.stems.iter().all(|(ch, prefix)| {
            self.codes
                .get(ch)
                .is_some_and(|codes| codes.iter().any(|c| c.len() >= 3 && c.starts_with(prefix)))
        })
    }

    fn counts(&self) -> ([usize; 4], usize, usize) {
        let mut lengths = [0; 4];
        let mut multiple = 0;
        let mut no_four = 0;
        for codes in self.codes.values() {
            multiple += usize::from(codes.len() > 1);
            no_four += usize::from(codes.iter().all(|c| c.len() < 4));
            for code in codes {
                lengths[code.len() - 1] += 1;
            }
        }
        (lengths, multiple, no_four)
    }
}

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args_os().skip(1);
    let bytes = std::fs::read(args.next().ok_or("missing table")?).map_err(|_| "table read")?;
    let path = args.next().ok_or("missing reference")?;
    let chars = standard(&std::fs::read_to_string(path).map_err(|_| "reference read")?)?;
    if chars.len() != 8105 {
        return Err("unexpected reference size");
    }
    let mut index = Index::default();
    for row in parse(&bytes).map_err(|_| "invalid table")? {
        index.add(row.text, row.code, row.stem);
    }
    let mut ok = true;
    for (i, grade) in [&chars[..3500], &chars[3500..6500], &chars[6500..]]
        .iter()
        .enumerate()
    {
        let missing = index.missing(grade, 1);
        let short = index.missing(grade, 3);
        let hits = grade.len() - missing.len();
        println!("DICT-03 grade={} hits={hits} total={}", i + 1, grade.len());
        for ch in missing {
            println!("DICT-03 missing U+{:04X}", ch as u32);
        }
        ok &= short.is_empty();
    }
    let singles = index.codes.len();
    let phrases = index.phrases.len();
    let (lengths, multi, no_four) = index.counts();
    let three = index.missing(&chars, 4).len();
    println!("DICT-03 singles={singles} phrases={phrases} standard_no_four={three}");
    println!("DICT-04 lengths={lengths:?} multi={multi} no_four={no_four}");
    let keys = "工了以在有地一上不是中国同民为这我的要和产发人经主";
    for (key, ch) in ('a'..='y').zip(keys.chars()) {
        let code = key.to_string();
        ok &= index
            .codes
            .get(&ch)
            .is_some_and(|v| v.contains(code.as_str()));
        ok &= index.stems.iter().any(|&(c, s)| c == ch && s.len() == 2);
    }
    ok &= index.stems.len() == 25 && index.valid_stems();
    ok &= (singles, phrases, three) == (70377, 61194, 869);
    ok &= (lengths, multi, no_four) == ([25, 616, 7012, 67366], 4346, 3424);
    if !ok {
        return Err("coverage or reverse index differs from baseline");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_boundaries_and_supplementary_chars() {
        for ch in ['一', '𡎚', '\u{fa11}', '\u{323af}'] {
            assert!(unified(ch));
        }
        for ch in ['〇', '\u{fa10}', '\u{2b73a}', '\u{323b0}'] {
            assert!(!unified(ch));
        }
    }

    #[test]
    fn readings_preserve_first_occurrence_and_grade_order() {
        let chars = standard("乙\tyi\r\n甲\tjia\n乙\tyi2\n𡎚\tp").unwrap();
        assert_eq!(chars, ['乙', '甲', '𡎚']);
        assert!(standard("甲乙\ta").is_err());
        assert!(standard("甲").is_err());
    }

    #[test]
    fn duplicate_codes_and_phrases_count_once() {
        let mut index = Index::default();
        for code in ["a", "abc", "abc", "abcd"] {
            index.add("甲", code, None);
        }
        index.add("乙", "zz", None);
        index.add("甲乙", "ab", None);
        index.add("甲乙", "cd", None);
        index.add("甲!", "cd", None);
        assert_eq!(index.codes.len(), 1);
        assert_eq!(index.phrases.len(), 1);
        assert_eq!(index.counts(), ([1, 0, 1, 1], 1, 0));
    }

    #[test]
    fn short_only_is_reachable_but_has_no_long_code() {
        let mut index = Index::default();
        index.add("甲", "a", Some("xy"));
        let grade = ['甲', '乙'];
        assert_eq!(index.missing(&grade, 1), ['乙']);
        assert_eq!(index.missing(&grade, 3), grade);
        assert!(!index.valid_stems());
        index.add("甲", "xyz", None);
        assert!(!index.valid_stems());
        index.add("甲", "xya", None);
        assert!(index.valid_stems());
        assert_eq!(index.missing(&grade, 3), ['乙']);
    }
}
