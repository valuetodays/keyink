//! Management-side compiler. Publish a new immutable snapshot between sessions.
use crate::rime::Row;
use crate::session::Snapshot;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct Dictionary {
    pages: BTreeMap<String, Arc<[String]>>,
}

pub enum Override<'a> {
    Add(&'a str, &'a str),
    Pin(&'a str, &'a str),
    Hide(&'a str, &'a str),
}

#[derive(Default)]
struct Changes<'a> {
    added: Vec<&'a str>,
    pinned: BTreeSet<&'a str>,
    hidden: BTreeSet<&'a str>,
}

fn ordinary(code: &str) -> bool {
    (1..=4).contains(&code.len()) && code.bytes().all(|b| (b'a'..=b'y').contains(&b))
}

// Parsed nonnegative decimal. Compare whole digit count, digits, then fraction.
// Canonical zeros ensure that 01.00 and 1 sort together, without f64 rounding.
fn weight(raw: &str) -> (usize, &str, &str) {
    let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    let digits = whole.trim_start_matches('0');
    (digits.len(), digits, fraction.trim_end_matches('0'))
}

impl Dictionary {
    /// Compile parsed base rows outside host callbacks. Missing weights rank last.
    pub fn compile(rows: &[Row<'_>]) -> Self {
        let mut groups = BTreeMap::new();
        for row in rows {
            if ordinary(row.code) {
                let key = (Reverse(row.weight.map(weight)), row.text);
                groups.entry(row.code).or_insert_with(Vec::new).push(key);
            }
        }
        let mut pages = BTreeMap::new();
        for (code, mut group) in groups {
            group.sort_unstable();
            let mut seen = BTreeSet::new();
            let items: Vec<_> = group
                .into_iter()
                .map(|(_, text)| text)
                .filter(|text| seen.insert(*text))
                .map(str::to_owned)
                .collect();
            pages.insert(code.to_owned(), Arc::from(items));
        }
        Self { pages }
    }

    /// Apply one layer to the base. Retain the base to disable the layer.
    /// Pins retain relative order. Hiding wins even if an item is also added.
    pub fn with_overrides(&self, rules: &[Override<'_>]) -> Self {
        let mut changes = BTreeMap::<&str, Changes<'_>>::new();
        for rule in rules {
            match *rule {
                Override::Add(code, text) => changes.entry(code).or_default().added.push(text),
                Override::Pin(code, text) => {
                    changes.entry(code).or_default().pinned.insert(text);
                }
                Override::Hide(code, text) => {
                    changes.entry(code).or_default().hidden.insert(text);
                }
            }
        }
        let mut result = self.clone();
        for (code, change) in changes {
            if !ordinary(code) {
                continue;
            }
            let mut items = Vec::new();
            let mut seen = change.hidden;
            let original = self.lookup(code).iter().map(String::as_str);
            for text in original.chain(change.added) {
                if !text.trim().is_empty()
                    && !text.chars().any(char::is_control)
                    && seen.insert(text)
                {
                    items.push(text.to_owned());
                }
            }
            items.sort_by_key(|text| !change.pinned.contains(text.as_str()));
            if items.is_empty() {
                result.pages.remove(code);
            } else {
                result.pages.insert(code.to_owned(), Arc::from(items));
            }
        }
        result
    }

    pub fn entries(&self) -> impl Iterator<Item = (&str, &[String])> {
        self.pages.iter().map(|(k, v)| (k.as_str(), v.as_ref()))
    }
}

impl Snapshot for Dictionary {
    fn lookup(&self, code: &str) -> &[String] {
        self.pages.get(code).map_or(&[], |items| items.as_ref())
    }
}
