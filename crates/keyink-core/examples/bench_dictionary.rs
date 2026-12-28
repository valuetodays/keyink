//! Offline research only. Supply public test data through measure-dictionary.ps1.
use keyink_core::dictionary::Dictionary;
use keyink_core::rime::parse;
use keyink_core::session::Snapshot;
use std::hint::black_box;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

type Table<'a> = Vec<(&'a str, Vec<&'a str>)>;

fn unpack(data: &str) -> Result<Table<'_>, &'static str> {
    if !data.ends_with('\n') {
        return Err("incomplete cache");
    }
    let mut table = Vec::new();
    let mut previous = "";
    for line in data.lines() {
        let (code, items) = line.split_once('\t').ok_or("invalid row")?;
        let valid = code.bytes().all(|b| (b'a'..=b'y').contains(&b));
        if code <= previous || code.len() > 4 || !valid {
            return Err("invalid key");
        }
        let values: Vec<_> = items.split('\t').collect();
        if values.iter().any(|s| s.is_empty()) {
            return Err("empty item");
        }
        table.push((code, values));
        previous = code;
    }
    Ok(table)
}

fn lookup<'a>(table: &'a Table<'a>, key: &str) -> &'a [&'a str] {
    match table.binary_search_by(|row| row.0.cmp(key)) {
        Ok(i) => &table[i].1,
        Err(_) => &[],
    }
}

fn save(dict: &Dictionary, path: &Path) -> std::io::Result<()> {
    let mut out = BufWriter::new(std::fs::File::create_new(path)?);
    for (code, items) in dict.entries() {
        writeln!(out, "{code}\t{}", items.join("\t"))?;
    }
    out.flush()
}

fn percentiles(mut samples: Vec<u128>) -> [u128; 3] {
    samples.sort_unstable();
    [50, 95, 99].map(|p| samples[(samples.len() * p).div_ceil(100) - 1])
}

fn measure(start: Instant, mut keys: Vec<&str>, query: impl Fn(&str) -> usize) {
    let load_us = start.elapsed().as_micros();
    println!("DICT-09 load_us={load_us} keys={}", keys.len());
    if std::env::var_os("KEYINK_MEASURE_SYNC").is_some() {
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    let mut seed = 17_u64;
    for i in (1..keys.len()).rev() {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        keys.swap(i, (seed % (i as u64 + 1)) as usize);
    }
    let mut samples = Vec::with_capacity(keys.len());
    let mut total = 0;
    for key in keys {
        let now = Instant::now();
        let count = black_box(query(black_box(key)));
        samples.push(now.elapsed().as_nanos());
        total += count;
    }
    println!("DICT-09 candidates={total} ns={:?}", percentiles(samples));
}

fn main() -> Result<(), &'static str> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().ok_or("missing mode")?;
    let path = args.next().ok_or("missing input")?;
    let start = Instant::now();
    let bytes = std::fs::read(path).map_err(|_| "read failed")?;
    if mode == "flat" {
        let text = std::str::from_utf8(&bytes).map_err(|_| "cache encoding")?;
        let table = unpack(text)?;
        let keys = table.iter().map(|row| row.0).collect();
        measure(start, keys, |key| lookup(&table, key).len());
        return Ok(());
    }
    let rows = parse(&bytes).map_err(|_| "invalid dictionary")?;
    let dict = Dictionary::compile(&rows);
    drop(rows);
    drop(bytes);
    if mode == "tree" {
        let keys: Vec<_> = dict.entries().map(|row| row.0).collect();
        if keys.is_empty() {
            return Err("no ordinary codes");
        }
        measure(start, keys, |key| dict.lookup(key).len());
    } else if mode == "save" {
        let output = args.next().ok_or("missing output")?;
        let file = Path::new(&output);
        save(&dict, file).map_err(|_| "cache write failed")?;
        let data = std::fs::read_to_string(file).map_err(|_| "cannot verify cache")?;
        let table = unpack(&data)?;
        if table.len() != dict.entries().count() {
            return Err("key count changed");
        }
        for (code, items) in dict.entries() {
            if lookup(&table, code) != items {
                return Err("candidate order changed");
            }
        }
    } else {
        return Err("unknown mode");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_lookup_preserves_order_and_prefix_boundaries() {
        let table = unpack("a\t乙\t甲\naa\t丙\n").unwrap();
        assert_eq!(lookup(&table, "a"), ["乙", "甲"]);
        assert_eq!(lookup(&table, "aa"), ["丙"]);
        assert!(lookup(&table, "aaa").is_empty());
    }

    #[test]
    fn reject_truncated_unsorted_and_empty_records() {
        let cases = [
            "",
            "a\t甲",
            "b\t甲\na\t乙\n",
            "a\t甲\na\t甲\n",
            "z\t甲\n",
            "b\t\n",
        ];
        for data in cases {
            assert!(unpack(data).is_err());
        }
    }

    #[test]
    fn quantiles_use_nearest_rank() {
        let data: Vec<_> = (1..=100).collect();
        assert_eq!(percentiles(data), [50, 95, 99]);
    }
}
