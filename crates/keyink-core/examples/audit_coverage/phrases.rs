use super::{BTreeMap, BTreeSet, Index};
use keyink_core::rime::Row;

#[derive(Debug, PartialEq, Eq)]
enum Reason {
    Length,
    Missing,
}

fn derive(index: &Index<'_>, word: &str) -> Result<BTreeSet<String>, Reason> {
    let chars: Vec<_> = word.chars().take(11).collect();
    let parts: &[(usize, usize)] = match chars.len() {
        2 => &[(0, 2), (1, 2)],
        3 => &[(0, 1), (1, 1), (2, 2)],
        n @ 4..=10 => &[(0, 1), (1, 1), (2, 1), (n - 1, 1)],
        _ => return Err(Reason::Length),
    };
    let mut options = BTreeSet::from([String::new()]);
    for &(pos, size) in parts {
        let ch = chars[pos];
        let mut prefixes = BTreeSet::new();
        for &(letter, stem) in &index.stems {
            if letter == ch {
                prefixes.insert(stem.get(..size).ok_or(Reason::Missing)?);
            }
        }
        if prefixes.is_empty() {
            let codes = index.codes.get(&ch).ok_or(Reason::Missing)?;
            for &code in codes {
                if code.len() >= 3 {
                    prefixes.insert(&code[..size]);
                }
            }
        }
        if prefixes.is_empty() {
            return Err(Reason::Missing);
        }
        let mut next = BTreeSet::new();
        for option in options {
            for prefix in &prefixes {
                next.insert(format!("{option}{prefix}"));
            }
        }
        options = next;
    }
    Ok(options)
}

pub(super) fn audit(index: &Index<'_>, rows: &[Row<'_>]) -> Result<(), &'static str> {
    let mut words = BTreeMap::new();
    for row in rows {
        if index.phrases.contains(row.text) && row.code.bytes().all(|b| (b'a'..=b'y').contains(&b))
        {
            words.entry(row.text).or_insert_with(Vec::new).push(row);
        }
    }
    let mut totals = [0; 9];
    let mut hits = [0; 9];
    let mut missing = 0;
    let mut ambiguous = 0;
    let mut extra = 0;
    let mut exceptions = Vec::new();
    for (word, entries) in words {
        let len = word.chars().count();
        if !(2..=10).contains(&len) {
            return Err("unexpected phrase length");
        }
        totals[len - 2] += 1;
        extra += usize::from(entries.len() > 1);
        let Ok(options) = derive(index, word) else {
            missing += 1;
            continue;
        };
        ambiguous += usize::from(options.len() > 1);
        let mut hit = false;
        for row in entries {
            if options.contains(row.code) {
                hit = true;
            } else {
                exceptions.push(row.line);
            }
        }
        hits[len - 2] += usize::from(hit);
    }
    exceptions.sort_unstable();
    println!("DICT-06 totals={totals:?} hits={hits:?}");
    println!("DICT-06 missing={missing} ambiguous={ambiguous} multi_row={extra}");
    println!("DICT-06 exceptions={exceptions:?}");
    let expected = [
        16475, 56337, 56555, 56565, 56689, 56833, 57231, 58757, 60713, 60715, 60833, 61279, 61962,
        81766, 82356, 82366, 82710, 83339, 83341, 83342, 85269, 85558, 85830, 87279, 87282, 87837,
        88073, 88077,
    ];
    if totals != [48435, 4518, 7933, 173, 73, 58, 3, 1, 0]
        || hits != [48414, 4518, 7932, 173, 73, 58, 3, 1, 0]
        || (missing, ambiguous, extra) != (0, 0, 6)
        || exceptions != expected
    {
        return Err("phrase baseline changed");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Index<'static> {
        let mut index = Index::default();
        index.add("甲", "a", Some("xy"));
        index.add("甲", "abcd", None);
        index.add("乙", "def", None);
        index.add("乙", "deff", None);
        index.add("丙", "ghi", None);
        index.add("𡎚", "jkl", None);
        index
    }

    #[test]
    fn stem_and_character_positions_override_shortcuts() {
        let index = fixture();
        for (word, code) in [
            ("甲乙", "xyde"),
            ("甲乙丙", "xdgh"),
            ("甲乙丙𡎚", "xdgj"),
            ("甲乙丙丙丙丙丙丙丙𡎚", "xdgj"),
        ] {
            let options = derive(&index, word).unwrap();
            assert_eq!(options.len(), 1);
            assert!(options.contains(code));
        }
    }

    #[test]
    fn only_distinct_required_prefixes_create_ambiguity() {
        let mut index = fixture();
        index.add("乙", "dgh", None);
        let options = derive(&index, "乙丙").unwrap();
        assert_eq!(options.len(), 2);
        assert!(options.contains("degh"));
        assert!(options.contains("dggh"));
        assert_eq!(derive(&index, "乙丙甲").unwrap().len(), 1);
    }

    #[test]
    fn unsupported_length_missing_and_short_only_are_distinct_from_mismatch() {
        let mut index = fixture();
        index.add("丁", "ab", None);
        assert_eq!(derive(&index, "甲"), Err(Reason::Length));
        assert_eq!(
            derive(&index, "甲乙丙丙丙丙丙丙丙丙丙"),
            Err(Reason::Length)
        );
        assert_eq!(derive(&index, "甲戊"), Err(Reason::Missing));
        assert_eq!(derive(&index, "甲丁"), Err(Reason::Missing));
        assert!(!derive(&index, "甲乙").unwrap().contains("abde"));
    }
}
