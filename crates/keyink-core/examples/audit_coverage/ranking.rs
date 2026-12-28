use keyink_core::dictionary::{Dictionary, Override};
use keyink_core::rime::Row;
use keyink_core::session::Snapshot;
use std::collections::BTreeMap;

pub(super) fn audit(rows: &[Row<'_>]) -> Result<(), &'static str> {
    let base = Dictionary::compile(rows);
    let mut first = BTreeMap::new();
    for row in rows {
        first.entry(row.code).or_insert(row.text);
    }
    let mut buckets = [0; 5];
    let mut changed = 0;
    let mut count = 0;
    let mut largest = 0;
    let mut rules = Vec::new();
    for (code, items) in base.entries() {
        let size = items.len();
        let bucket = match size {
            0 => return Err("empty group"),
            1 => 0,
            2 => 1,
            3..=5 => 2,
            6..=9 => 3,
            _ => 4,
        };
        buckets[bucket] += 1;
        changed += usize::from(first.get(code).copied() != Some(items[0].as_str()));
        count += size;
        largest = largest.max(size);
        if size > 1 {
            rules.push(Override::Pin(code, &items[size - 1]));
        }
    }
    let active = base.with_overrides(&rules);
    let restored = base.with_overrides(&[]);
    for (code, items) in base.entries() {
        if active.lookup(code).first() != items.last() || restored.lookup(code) != items {
            return Err("pin or restoration failed");
        }
    }
    println!("DICT-07 rows={count} sizes={buckets:?} max={largest} changed={changed}");
    println!("DICT-07 pin_restore={}", rules.len());
    let expected = [76179, 15310, 6855, 542, 168];
    if buckets != expected || (count, largest, changed) != (136239, 45, 6466) {
        return Err("unexpected ranking baseline");
    }
    Ok(())
}
