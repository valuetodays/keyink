//! Isolated mirror of v1 parsing for blocked checkpoints. No default loader calls.
use super::{DATA_LIMIT, Error, Personal, ROW_LIMIT, Revision, append_rule, insert_rule};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashSet};

impl Revision {
    pub fn trial_parse(
        bytes: &[u8],
        early: bool,
        mut point: impl FnMut(&str, usize, usize),
    ) -> Result<Self, Error> {
        if bytes.len() > DATA_LIMIT {
            return Err(Error::Invalid);
        }
        let document = std::str::from_utf8(bytes).map_err(|_| Error::Invalid)?;
        let (hash, body) = document.split_once('\n').ok_or(Error::Invalid)?;
        if hash != format!("{:x}", Sha256::digest(body.as_bytes())) {
            return Err(Error::Invalid);
        }
        let mut lines = body.lines();
        let number = lines
            .next()
            .and_then(|s| s.strip_prefix("keyink-personal-v1\t"))
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or(Error::Invalid)?;
        let mut data = Personal::default();
        let mut seen = HashSet::new();
        for line in lines {
            if number == 0 || seen.len() >= ROW_LIMIT || !seen.insert(line) {
                return Err(Error::Invalid);
            }
            insert_rule(&mut data, line)?;
        }
        point("rows", seen.len(), seen.capacity());
        let held = match early {
            true => {
                drop(seen);
                None
            }
            false => Some(seen),
        };
        point("decision", 0, 0);
        let mut body = format!("keyink-personal-v1\t{}\n", number);
        let mut count = 0;
        for (code, page) in &data.pages {
            let added = page.added.iter().map(|s| ('A', s));
            let pinned = page.pins.iter().map(|s| ('P', s));
            let hidden = page.hidden.iter().map(|s| ('H', s));
            for (tag, text) in added.chain(pinned).chain(hidden) {
                append_rule(&mut body, tag, code, text);
                count += 1;
                if count > ROW_LIMIT || body.len() + 65 > DATA_LIMIT {
                    return Err(Error::Invalid);
                }
            }
        }
        let hash = Sha256::digest(body.as_bytes());
        point("body", body.len(), body.capacity());
        let encoded = format!("{hash:x}\n{body}").into_bytes();
        point("encoded", encoded.len(), encoded.capacity());
        drop(body);
        if encoded != bytes {
            return Err(Error::Invalid);
        }
        drop(encoded);
        drop(held);
        point("checked", count, data.pages.len());
        let mut len = 0;
        let mut capacity = 0;
        let mut strings = 0;
        for (key, page) in &data.pages {
            let rules = page.added.iter().chain(&page.pins).chain(&page.hidden);
            for value in std::iter::once(key).chain(rules) {
                len += value.len();
                capacity += value.capacity();
                strings += 1;
            }
        }
        point("strings", strings, count * 2);
        point("payload", len, capacity);
        Ok(Self { number, data })
    }

    pub fn trial_copy(
        &self,
        snapshot: &impl keyink_core::session::Snapshot,
    ) -> BTreeMap<String, Vec<String>> {
        let mut pages = BTreeMap::new();
        for (code, page) in &self.data.pages {
            let mut seen = BTreeSet::new();
            let mut items = Vec::new();
            for text in snapshot.lookup(code) {
                if seen.insert(text.as_str()) && !page.hidden.contains(text) {
                    items.push(text.clone());
                }
            }
            for text in &page.added {
                if !seen.contains(text.as_str()) && !page.hidden.contains(text) {
                    items.push(text.clone());
                }
            }
            items.sort_by_key(|text| !page.pins.contains(text));
            pages.insert(code.clone(), items);
        }
        pages
    }
}

#[test]
fn lifetime_rejects_invalid_v1() {
    for rows in [
        "A\ta\tx\nA\tb\ty\nA\ta\tx\n",
        "A\tb\ty\nA\ta\tx\n",
        "Q\ta\tx\n",
    ] {
        let body = format!("keyink-personal-v1\t1\n{rows}");
        let hash = Sha256::digest(body.as_bytes());
        let bytes = format!("{hash:x}\n{body}");
        assert!(Revision::parse(bytes.as_bytes()).is_err());
        for early in [true, false] {
            let result = Revision::trial_parse(bytes.as_bytes(), early, |_, _, _| {});
            assert!(matches!(result, Err(Error::Invalid)));
        }
    }
}
