//! Validate all v1 rows before publication. Only bounded rows are lazy.
use keyink_core::session::Snapshot;
use keyink_dict::compiler::personal::Personal;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

struct Row {
    key: [u8; 4],
    start: u32,
    end: u32,
    items: OnceLock<Vec<String>>,
}

impl Row {
    fn candidates(&self, body: &str) -> &[String] {
        self.items.get_or_init(|| {
            // Offsets come from fields in this exact, immutable UTF-8 body.
            body[self.start as usize..self.end as usize]
                .split('\t')
                .map(str::to_owned)
                .collect()
        })
    }
}

struct Overlay {
    base: Arc<Data>,
    pages: BTreeMap<String, Vec<String>>,
}

pub struct Data {
    overlay: Option<Box<Overlay>>,
    body: String,
    rows: Vec<Row>,
}

fn key(code: &str) -> Option<[u8; 4]> {
    if !(1..=4).contains(&code.len()) || !code.bytes().all(|b| (b'a'..=b'y').contains(&b)) {
        return None;
    }
    let mut key = [0; 4];
    key[..code.len()].copy_from_slice(code.as_bytes());
    Some(key)
}

impl Drop for Data {
    fn drop(&mut self) {
        crate::keys::loader::forget(self);
        #[cfg(all(keyink_test_gate, feature = "drop-trace"))]
        if let Some(overlay) = self.overlay.take() {
            trace::release(self, overlay);
        }
    }
}

#[cfg(all(keyink_test_gate, feature = "drop-trace"))]
mod trace;

impl Data {
    pub(in crate::keys) fn personalize(base: Arc<Self>, rules: &Personal) -> Arc<Self> {
        let pages = rules.overlay(base.as_ref());
        if pages.is_empty() {
            return base;
        }
        Arc::new(Self {
            overlay: Some(Box::new(Overlay { base, pages })),
            body: String::new(),
            rows: Vec::new(),
        })
    }

    pub(in crate::keys) fn matches_body(&self, bytes: &[u8]) -> bool {
        self.body.as_bytes() == bytes
    }

    pub(super) fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > 8 * 1024 * 1024 {
            return None;
        }
        let body = std::str::from_utf8(bytes).ok()?;
        let mut lines = body.lines();
        if lines.next()? != "keyink-v1" {
            return None;
        }
        // All possible one-to-four-key codes on the 25 ordinary keys.
        let count = lines.clone().count();
        if !(1..=406900).contains(&count) {
            return None;
        }
        let mut rows = Vec::with_capacity(count);
        let mut seen = Vec::new();
        for line in lines {
            let (code, items) = line.split_once('\t')?;
            let packed = key(code)?;
            seen.clear();
            for item in items.split('\t') {
                let invalid = item.trim().is_empty() || item.chars().any(char::is_control);
                if invalid || item.chars().count() > 256 {
                    return None;
                }
                seen.push(item);
            }
            seen.sort_unstable();
            if seen.windows(2).any(|pair| pair[0] == pair[1]) {
                return None;
            }
            // Both slices refer to the same allocation, capped at 8 MiB.
            let start = items.as_ptr() as usize - body.as_ptr() as usize;
            let row = Row {
                key: packed,
                start: start as u32,
                end: (start + items.len()) as u32,
                items: OnceLock::new(),
            };
            if seen.len() > 32 || items.len() > 1024 {
                row.candidates(body);
            }
            rows.push(row);
        }
        rows.sort_unstable_by_key(|row| row.key);
        if rows.windows(2).any(|pair| pair[0].key == pair[1].key) {
            return None;
        }
        Some(Self {
            overlay: None,
            body: body.to_owned(),
            rows,
        })
    }
}

impl Snapshot for Data {
    fn lookup(&self, code: &str) -> &[String] {
        if let Some(view) = &self.overlay {
            return match view.pages.get(code) {
                Some(items) => items,
                None => view.base.lookup(code),
            };
        }
        let Some(packed) = key(code) else {
            return &[];
        };
        match self.rows.binary_search_by_key(&packed, |row| row.key) {
            Ok(i) => self.rows[i].candidates(&self.body),
            Err(_) => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_pages_are_private_and_can_be_empty() {
        use keyink_dict::compiler::personal::Edit::*;
        let base = Arc::new(Data::decode(b"keyink-v1\na\tone\nt\ttwo\nb\told\n").unwrap());
        let mut rules = Personal::default();
        rules.edit("a", "one", Hide).unwrap();
        rules.edit("t", "two", Add).unwrap();
        rules.edit("x", "new", Add).unwrap();
        let view = Data::personalize(Arc::clone(&base), &rules);
        assert!(view.lookup("a").is_empty());
        assert_eq!(view.lookup("t"), ["two"]);
        assert_eq!(view.lookup("x"), ["new"]);
        assert_eq!(view.lookup("b"), ["old"]);
        assert_eq!(base.lookup("a"), ["one"]);
        assert!(base.lookup("x").is_empty());
    }

    #[test]
    fn owns_unsorted_input_and_caches_only_hits() {
        let mut source = b"keyink-v1\r\nxyaa".to_vec();
        source.extend_from_slice("\t𡎚\r\na\t乙\t甲".as_bytes());
        let data = Data::decode(&source).unwrap();
        source.fill(0);
        for invalid in ["", "z", "a\0", "abcde", "汉", "xy"] {
            assert!(data.lookup(invalid).is_empty());
        }
        assert!(data.rows.iter().all(|row| row.items.get().is_none()));
        let first = data.lookup("a");
        assert_eq!(first, ["乙", "甲"]);
        assert!(std::ptr::eq(first, data.lookup("a")));
        assert!(data.rows[1].items.get().is_none());
        assert_eq!(data.lookup("xyaa"), ["𡎚"]);
    }

    #[test]
    fn rejects_entire_snapshot_before_first_lookup() {
        for bad in [
            "a\t乙",
            "b",
            "c\t乙\t乙",
            "aabcz\t甲",
            "z\t甲",
            "d\t  ",
            "e\t甲\0",
            "f\t甲\t",
        ] {
            let text = format!("keyink-v1\na\t甲\n{bad}\n");
            assert!(Data::decode(text.as_bytes()).is_none());
        }
        assert!(Data::decode(b"keyink-v1\na\t\xff").is_none());
        assert!(Data::decode(b"keyink-v1\n").is_none());
        let text = format!("keyink-v1\na\t{}", "乙".repeat(257));
        assert!(Data::decode(text.as_bytes()).is_none());
    }

    #[test]
    fn prepares_large_rows_before_publication() {
        let words: Vec<_> = (0..33).map(|i| i.to_string()).collect();
        let long = "𡎚".repeat(256);
        let source = format!("keyink-v1\na\t{}\nb\t{long}\t甲\n", words.join("\t"));
        let data = Data::decode(source.as_bytes()).unwrap();
        assert!(data.rows.iter().all(|row| row.items.get().is_some()));
        assert_eq!(data.lookup("a"), words);
        assert_eq!(data.lookup("b")[0], long);
    }
}

#[cfg(test)]
mod retention;
