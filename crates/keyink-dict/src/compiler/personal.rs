//! Management-side Wubi86 edits. No file access or input-thread mutation.
pub mod storage;

use super::{Base, Compiled, Failure, Group, Layer, ordinary};
use keyink_core::session::Snapshot;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub enum Edit {
    Add,
    Remove,
    Pin,
    Unpin,
    Hide,
    Show,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Invalid {
    Code,
    Text,
}

#[derive(Default)]
struct Page {
    added: Vec<String>,
    pins: BTreeSet<String>,
    hidden: BTreeSet<String>,
}

#[derive(Default)]
pub struct Personal {
    pages: BTreeMap<String, Page>,
}

impl Page {
    fn apply(&self, group: &mut Group) {
        for text in &self.added {
            group.add(text, "@user");
        }
        group.items.retain(|text| !self.hidden.contains(text));
        group.sources.retain(|text, _| !self.hidden.contains(text));
        group.items.sort_by_key(|text| !self.pins.contains(text));
    }
}

impl Personal {
    /// Management view. Each active rule appears once, in storage order.
    pub fn rules(&self) -> impl Iterator<Item = (&str, &str, Edit)> {
        self.pages.iter().flat_map(|(code, page)| {
            let code = code.as_str();
            let added = page
                .added
                .iter()
                .map(move |s| (code, s.as_str(), Edit::Add));
            let pins = page.pins.iter().map(move |s| (code, s.as_str(), Edit::Pin));
            let hidden = page
                .hidden
                .iter()
                .map(move |s| (code, s.as_str(), Edit::Hide));
            added.chain(pins).chain(hidden)
        })
    }

    /// Materialize only modified codes on a background loader.
    pub fn overlay(&self, snapshot: &impl Snapshot) -> BTreeMap<String, Vec<String>> {
        let mut pages = BTreeMap::new();
        for (code, page) in &self.pages {
            let mut group = Group::default();
            for text in snapshot.lookup(code) {
                group.add(text, "@snapshot");
            }
            page.apply(&mut group);
            pages.insert(code.clone(), group.items);
        }
        pages
    }

    /// Returns false for a valid edit that changes nothing.
    pub fn edit(&mut self, code: &str, text: &str, edit: Edit) -> Result<bool, Invalid> {
        if !ordinary(code) {
            return Err(Invalid::Code);
        }
        if !crate::clean(text) {
            return Err(Invalid::Text);
        }
        let page = self.pages.entry(code.to_owned()).or_default();
        let changed = match edit {
            Edit::Add => {
                if page.added.iter().any(|item| item == text) {
                    return Ok(false);
                }
                page.added.push(text.to_owned());
                true
            }
            Edit::Remove => {
                let before = page.added.len();
                page.added.retain(|item| item != text);
                page.added.len() != before
            }
            Edit::Pin => page.pins.insert(text.to_owned()),
            Edit::Unpin => page.pins.remove(text),
            Edit::Hide => page.hidden.insert(text.to_owned()),
            Edit::Show => page.hidden.remove(text),
        };
        if page.added.is_empty() && page.pins.is_empty() && page.hidden.is_empty() {
            self.pages.remove(code);
        }
        Ok(changed)
    }

    pub fn compile(&self, base: &Arc<Base>, layers: &[Layer<'_>]) -> Result<Compiled, Failure> {
        let mut result = base.compile(layers)?;
        for (code, page) in &self.pages {
            let mut group = result.groups.remove(code).unwrap_or_else(|| {
                let mut group = Group::default();
                for text in base.dictionary.lookup(code) {
                    group.add(text, "@base");
                }
                group
            });
            page.apply(&mut group);
            // An empty group masks a base page whose last candidate was hidden.
            result.groups.insert(code.clone(), group);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::Edit::*;
    use super::*;
    use crate::{Entry, Package};
    use keyink_core::rime::Row;

    fn base() -> Arc<Base> {
        let rows = ["q", "qq"].map(|code| Row {
            line: 1,
            raw: "",
            text: "甲",
            code,
            weight: None,
            stem: None,
        });
        Base::new(&rows)
    }

    fn extension() -> Package {
        Package {
            id: "extra".into(),
            version: "1".into(),
            source: String::new(),
            license: String::new(),
            digest: String::new(),
            entries: vec![Entry {
                line: 2,
                code: Some("q".into()),
                text: "乙".into(),
                weight: 1,
            }],
        }
    }

    #[test]
    fn validation_and_idempotence() {
        let mut p = Personal::default();
        for code in ["", "aaaaa", "z", "A", "甲"] {
            assert_eq!(p.edit(code, "甲", Add), Err(Invalid::Code));
        }
        for text in [" ", "甲\t乙", "甲\0", &"甲".repeat(257)] {
            assert_eq!(p.edit("q", text, Hide), Err(Invalid::Text));
        }
        assert!(p.pages.is_empty());
        let text = "𡎚".repeat(256);
        for op in [Add, Pin, Hide, Remove, Unpin, Show] {
            assert_eq!(p.edit("yyyy", &text, op), Ok(true));
            assert_eq!(p.edit("yyyy", &text, op), Ok(false));
        }
        assert!(p.pages.is_empty());
    }

    #[test]
    fn stable_pins_and_reversible_conflicts() {
        let mut p = Personal::default();
        let base = base();
        let extra = extension();
        let layers = [Layer::new(&extra, 1)];
        let view = |p: &Personal| p.compile(&base, &layers).unwrap();
        p.edit("q", "丙", Add).unwrap();
        p.edit("q", "甲", Add).unwrap();
        let original = view(&p);
        assert_eq!(original.lookup("q"), ["乙", "甲", "丙"]);
        assert_eq!(original.origins("q", "甲"), ["@base", "@user"]);
        p.edit("q", "丙", Pin).unwrap();
        p.edit("q", "甲", Pin).unwrap();
        assert_eq!(view(&p).lookup("q"), ["甲", "丙", "乙"]);
        p.edit("q", "甲", Hide).unwrap();
        let masked = view(&p);
        assert_eq!(masked.lookup("q"), ["丙", "乙"]);
        assert!(masked.origins("q", "甲").is_empty());
        assert_eq!(masked.lookup("qq"), ["甲"]);
        p.edit("q", "甲", Show).unwrap();
        p.edit("q", "甲", Remove).unwrap();
        p.edit("q", "甲", Unpin).unwrap();
        p.edit("q", "丙", Unpin).unwrap();
        assert_eq!(view(&p).origins("q", "甲"), ["@base"]);
        assert_eq!(view(&p).lookup("q"), ["乙", "甲", "丙"]);
        assert_eq!(original.origins("q", "甲"), ["@base", "@user"]);
    }

    #[test]
    fn dormant_rules_survive_package_changes() {
        let mut p = Personal::default();
        let base = base();
        let extra = extension();
        let layer = Layer::new(&extra, 1);
        p.edit("q", "乙", Hide).unwrap();
        assert_eq!(p.compile(&base, &[]).unwrap().lookup("q"), ["甲"]);
        assert_eq!(p.compile(&base, &[layer]).unwrap().lookup("q"), ["甲"]);
        p.edit("q", "乙", Show).unwrap();
        let live = p.compile(&base, &[layer]).unwrap();
        assert!(matches!(
            p.compile(&base, &[layer, layer]),
            Err(Failure::DuplicateId)
        ));
        assert_eq!(live.lookup("q"), ["乙", "甲"]);
        assert_eq!(live.origins("q", "乙"), ["extra"]);
    }

    #[test]
    fn hidden_page_does_not_fall_back_or_emit_empty_rows() {
        let mut p = Personal::default();
        p.edit("q", "甲", Hide).unwrap();
        p.edit("x", "乙", Pin).unwrap();
        let view = p.compile(&base(), &[]).unwrap();
        assert!(view.lookup("q").is_empty());
        assert!(view.lookup("x").is_empty());
        assert!(view.origins("q", "甲").is_empty());
        assert_eq!(view.snapshot_v1().unwrap(), "keyink-v1\nqq\t甲\n");
    }
}
