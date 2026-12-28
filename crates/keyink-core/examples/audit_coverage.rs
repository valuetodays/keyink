//! Offline research tool for the pinned public Wubi86 and 8105 tables.
#[path = "audit_coverage/phrases.rs"]
mod phrases;
#[path = "audit_coverage/ranking.rs"]
mod ranking;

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

// Research projection of the Super file. Only its first two fields are used.
fn comparison(source: &str) -> Result<Index<'_>, &'static str> {
    let mut lines = source.lines();
    if !lines.any(|line| line == "...") {
        return Err("comparison header missing");
    }
    let mut index = Index::default();
    for line in lines {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let text = fields.next().unwrap_or_default();
        let code = fields.next().ok_or("comparison code missing")?;
        index.add(text, code, None);
    }
    Ok(index)
}

// Append to a copy of an already ordered list. No candidate is re-ranked.
fn overlay<'a>(base: &[&'a str], alias: &'a str) -> Vec<&'a str> {
    let mut result = base.to_vec();
    if !base.contains(&alias) {
        result.push(alias);
    }
    result
}

fn compare(
    chars: &[char],
    index: &Index<'_>,
    rows: &[keyink_core::rime::Row<'_>],
    source: &str,
) -> Result<(), &'static str> {
    let other = comparison(source)?;
    let mut same = 0;
    let mut partial = 0;
    let mut disjoint = 0;
    let mut sizes = Vec::new();
    for ch in chars {
        let left = index.codes.get(ch).ok_or("missing baseline character")?;
        let right = other.codes.get(ch).ok_or("missing comparison character")?;
        if left == right {
            same += 1;
            continue;
        }
        if left.is_disjoint(right) {
            disjoint += 1;
        } else {
            partial += 1;
        }
        for code in right.difference(left) {
            let base: Vec<_> = rows
                .iter()
                .filter(|row| row.code == *code)
                .map(|row| row.text)
                .collect();
            let alias = ch.to_string();
            let result = overlay(&base, &alias);
            if !result.starts_with(&base) || result.len() != base.len() + 1 {
                return Err("original order changed or alias not added");
            }
            sizes.push(base.len());
        }
    }
    println!("DICT-05 same={same} partial={partial} disjoint={disjoint} existing={sizes:?}");
    if (same, partial, disjoint) != (8092, 6, 7) || sizes != [2, 5, 1, 5, 0, 2, 0, 1, 1] {
        return Err("unexpected compatibility differences");
    }
    Ok(())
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
    let rows = parse(&bytes).map_err(|_| "invalid table")?;
    for row in &rows {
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
    phrases::audit(&index, &rows)?;
    ranking::audit(&rows)?;
    if let Some(path) = args.next() {
        let source = std::fs::read_to_string(path).map_err(|_| "comparison read")?;
        compare(&chars, &index, &rows, &source)?;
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

    #[test]
    fn aliases_only_append_and_are_reversible() {
        let base = ["甲乙", "甲"];
        let enabled = overlay(&base, "乙");
        assert_eq!(enabled, ["甲乙", "甲", "乙"]);
        assert_eq!(overlay(&enabled, "乙"), enabled);
        assert_eq!(overlay(&base, "甲"), base);
        assert_eq!(overlay(&[], "乙"), ["乙"]);
        assert_eq!(base, ["甲乙", "甲"]);
    }

    #[test]
    fn differences_are_sets_not_row_counts() {
        let mut index = Index::default();
        index.add("甲", "a", None);
        index.add("甲", "b", None);
        let reference = "---\n...\n甲\ta\n甲\ta\n甲\tz\n乙\tabc";
        let other = comparison(reference).unwrap();
        let a = &index.codes[&'甲'];
        let b = &other.codes[&'甲'];
        assert_eq!(a.intersection(b).count(), 1);
        assert_eq!(b.difference(a).count(), 0);
        assert!(comparison("甲\ta").is_err());
    }
}
