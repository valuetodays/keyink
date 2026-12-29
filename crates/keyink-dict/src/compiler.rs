//! Compile selected packages away from the input thread.
pub mod personal;

use crate::{Entry, Package};
use keyink_core::dictionary::Dictionary;
use keyink_core::rime::Row;
use keyink_core::session::Snapshot;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub struct Base {
    dictionary: Dictionary,
    prefixes: BTreeMap<char, BTreeSet<String>>,
}

#[derive(Clone, Copy)]
pub struct Layer<'a> {
    package: &'a Package,
    priority: i32,
}

impl<'a> Layer<'a> {
    pub fn new(package: &'a Package, priority: i32) -> Self {
        Self { package, priority }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    Explicit(String),
    Derived(String),
    Multiple(Vec<String>),
    Missing,
    TooMany,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    DuplicateId,
    Unresolved(usize),
}

#[derive(Default)]
struct Group {
    items: Vec<String>,
    sources: BTreeMap<String, BTreeSet<String>>,
}

impl Group {
    fn add(&mut self, text: &str, source: &str) {
        let ids = self.sources.entry(text.to_owned()).or_default();
        if ids.is_empty() {
            self.items.push(text.to_owned());
        }
        ids.insert(source.to_owned());
    }
}

pub struct Compiled {
    base: Arc<Base>,
    groups: BTreeMap<String, Group>,
}

impl Snapshot for Compiled {
    fn lookup(&self, code: &str) -> &[String] {
        match self.groups.get(code) {
            Some(group) => &group.items,
            None => self.base.dictionary.lookup(code),
        }
    }
}

impl Compiled {
    /// Ordered transfer buffer for a trusted loader. Never log its contents.
    /// None means the complete dictionary cannot fit the v1 limits.
    pub fn snapshot_v1(&self) -> Option<String> {
        let base = self.base.dictionary.entries().map(|(code, _)| code);
        let extra = self.groups.keys().map(String::as_str);
        let codes: BTreeSet<_> = base.chain(extra).collect();
        let mut data = String::from("keyink-v1\n");
        for code in codes {
            if self.lookup(code).is_empty() {
                continue;
            }
            data.push_str(code);
            for item in self.lookup(code) {
                if item.chars().count() > 256
                    || item.trim().is_empty()
                    || item.chars().any(char::is_control)
                {
                    return None;
                }
                data.push('\t');
                data.push_str(item);
                if data.len() >= 8 * 1024 * 1024 {
                    return None;
                }
            }
            data.push('\n');
        }
        Some(data)
    }

    pub fn origins(&self, code: &str, text: &str) -> Vec<&str> {
        if let Some(group) = self.groups.get(code) {
            return group
                .sources
                .get(text)
                .into_iter()
                .flatten()
                .map(String::as_str)
                .collect();
        }
        if self.lookup(code).iter().any(|item| item == text) {
            return vec!["@base"];
        }
        Vec::new()
    }
}

impl Base {
    /// Read a user-selected local Rime table on the management side only.
    pub fn from_rime(path: &std::path::Path) -> Option<Arc<Self>> {
        let bytes = crate::read_file(path, crate::DATA_LIMIT).ok()?;
        let rows = keyink_core::rime::parse(&bytes).ok()?;
        let base = Self::new(&rows);
        if base.prefixes.is_empty() {
            return None;
        }
        Some(base)
    }

    /// Use only verified base rows. A stem takes precedence over longer codes.
    pub fn new(rows: &[Row<'_>]) -> Arc<Self> {
        let mut prefixes = BTreeMap::<char, BTreeSet<String>>::new();
        let mut stems = BTreeMap::<char, BTreeSet<String>>::new();
        for row in rows {
            let mut chars = row.text.chars();
            let Some(ch) = chars.next() else {
                continue;
            };
            if chars.next().is_some() || !ordinary(row.code) {
                continue;
            }
            if let Some(stem) = row.stem.filter(|s| s.len() >= 2 && ordinary(s)) {
                stems.entry(ch).or_default().insert(stem[..2].to_owned());
            }
            if row.code.len() >= 3 {
                let prefix = row.code[..2].to_owned();
                prefixes.entry(ch).or_default().insert(prefix);
            }
        }
        prefixes.extend(stems);
        Arc::new(Self {
            dictionary: Dictionary::compile(rows),
            prefixes,
        })
    }

    fn choose(&self, entry: &Entry) -> Choice {
        if let Some(code) = &entry.code {
            return Choice::Explicit(code.clone());
        }
        self.suggest(&entry.text)
    }

    pub fn suggest(&self, text: &str) -> Choice {
        if !crate::clean(text) {
            return Choice::Missing;
        }
        let chars: Vec<_> = text.chars().collect();
        let parts: &[(usize, usize)] = match chars.len() {
            0 | 1 => return Choice::Missing,
            2 => &[(0, 2), (1, 2)],
            3 => &[(0, 1), (1, 1), (2, 2)],
            n => &[(0, 1), (1, 1), (2, 1), (n - 1, 1)],
        };
        if chars.iter().any(|ch| !self.prefixes.contains_key(ch)) {
            return Choice::Missing;
        }
        let mut options = BTreeSet::from([String::new()]);
        for &(pos, size) in parts {
            let mut next = BTreeSet::new();
            for option in &options {
                for prefix in &self.prefixes[&chars[pos]] {
                    next.insert(format!("{option}{}", &prefix[..size]));
                    if next.len() > 64 {
                        return Choice::TooMany;
                    }
                }
            }
            options = next;
        }
        if options.len() == 1 {
            return Choice::Derived(options.pop_first().unwrap_or_default());
        }
        Choice::Multiple(options.into_iter().collect())
    }

    pub fn preview(&self, package: &Package) -> Vec<Choice> {
        package.entries().iter().map(|e| self.choose(e)).collect()
    }

    pub fn compile(self: &Arc<Self>, layers: &[Layer<'_>]) -> Result<Compiled, Failure> {
        let mut ids = BTreeSet::new();
        let mut ranks = Vec::new();
        for layer in layers {
            let id = layer.package.id();
            if !ids.insert(id) {
                return Err(Failure::DuplicateId);
            }
            for entry in layer.package.entries() {
                let code = match self.choose(entry) {
                    Choice::Derived(c) | Choice::Explicit(c) => c,
                    _ => return Err(Failure::Unresolved(entry.line)),
                };
                let rank = (Reverse(layer.priority), Reverse(entry.weight), id);
                ranks.push((code, rank, entry.text.as_str()));
            }
        }
        ranks.sort_unstable();
        let mut groups = BTreeMap::<String, Group>::new();
        for (code, (_, _, id), text) in ranks {
            groups.entry(code).or_default().add(text, id);
        }
        for (code, group) in &mut groups {
            for text in self.dictionary.lookup(code) {
                group.add(text, "@base");
            }
        }
        Ok(Compiled {
            base: Arc::clone(self),
            groups,
        })
    }
}

fn ordinary(code: &str) -> bool {
    (1..=4).contains(&code.len()) && code.bytes().all(|b| (b'a'..=b'y').contains(&b))
}
