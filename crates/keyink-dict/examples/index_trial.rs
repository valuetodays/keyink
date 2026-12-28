//! Offline experiment only. Do not emit paths, codes or candidates.
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::sync::OnceLock;
use std::time::Instant;

type Map = BTreeMap<String, Vec<String>>;

// Mirror the P03.07E TSF decoder to keep a fixed comparison baseline.
fn baseline(bytes: &[u8]) -> Option<Map> {
    let mut lines = std::str::from_utf8(bytes).ok()?.lines();
    if lines.next()? != "keyink-v1" {
        return None;
    }
    let mut data = BTreeMap::new();
    for line in lines {
        let mut fields = line.split('\t');
        let code = fields.next()?;
        let ordinary = code.bytes().all(|b| (b'a'..=b'y').contains(&b));
        if !(1..=4).contains(&code.len()) || !ordinary {
            return None;
        }
        let mut seen = BTreeSet::new();
        let mut items = Vec::new();
        for item in fields {
            if item.trim().is_empty()
                || item.chars().any(char::is_control)
                || item.chars().count() > 256
                || !seen.insert(item)
            {
                return None;
            }
            items.push(item.to_owned());
        }
        if items.is_empty() || data.insert(code.to_owned(), items).is_some() {
            return None;
        }
    }
    if data.is_empty() {
        return None;
    }
    Some(data)
}

fn seal(body: &[u8]) -> Vec<u8> {
    let mut out = Sha256::digest(body).to_vec();
    out.extend_from_slice(body);
    out
}

fn checked(bytes: &[u8]) -> Option<&[u8]> {
    let body = bytes.get(32..)?;
    (&Sha256::digest(body)[..] == bytes.get(..32)?).then_some(body)
}

fn key(code: &str) -> Option<[u8; 4]> {
    if !(1..=4).contains(&code.len()) || !code.bytes().all(|b| (b'a'..=b'y').contains(&b)) {
        return None;
    }
    let mut out = [0; 4];
    out[..code.len()].copy_from_slice(code.as_bytes());
    Some(out)
}

// Only called on validated v1 data under the 8 MiB body cap.
fn encode(data: &Map) -> Vec<u8> {
    let mut body = b"KI01".to_vec();
    body.extend_from_slice(&(data.len() as u32).to_le_bytes());
    let mut pool = Vec::new();
    for (code, items) in data {
        body.extend_from_slice(&key(code).unwrap());
        pool.extend_from_slice(items.join("\t").as_bytes());
        body.extend_from_slice(&(pool.len() as u32).to_le_bytes());
    }
    body.extend(pool);
    seal(&body)
}

fn number(bytes: &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.try_into().ok()?) as usize)
}

fn validate<'a>(row: &'a str, seen: &mut Vec<&'a str>) -> Option<()> {
    seen.clear();
    for item in row.split('\t') {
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
    Some(())
}

// Control: identical v1 file with offsets built at load instead of pack time.
struct LazyText {
    bytes: Vec<u8>,
    rows: Vec<([u8; 4], u32, u32)>,
    cache: Vec<OnceLock<Vec<String>>>,
}

impl LazyText {
    fn open(bytes: Vec<u8>) -> Option<Self> {
        let body = checked(&bytes)?;
        if !body.ends_with(b"\n") || body.len() > 8 * 1024 * 1024 {
            return None;
        }
        let mut lines = std::str::from_utf8(body).ok()?.lines();
        if lines.next()? != "keyink-v1" {
            return None;
        }
        let mut seen = Vec::new();
        let mut rows = Vec::with_capacity(body.iter().filter(|&&b| b == b'\n').count() - 1);
        for line in lines {
            let (code, items) = line.split_once('\t')?;
            validate(items, &mut seen)?;
            let start = items.as_ptr() as usize - bytes.as_ptr() as usize;
            rows.push((key(code)?, start as u32, (start + items.len()) as u32));
        }
        rows.sort_unstable_by_key(|row| row.0);
        if rows.is_empty() || rows.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return None;
        }
        Some(Self {
            bytes,
            cache: (0..rows.len()).map(|_| OnceLock::new()).collect(),
            rows,
        })
    }

    fn lookup(&self, code: &str) -> &[String] {
        let Some(raw) = key(code) else {
            return &[];
        };
        let Ok(i) = self.rows.binary_search_by_key(&raw, |row| row.0) else {
            return &[];
        };
        self.cache[i].get_or_init(|| {
            let (_, start, end) = self.rows[i];
            std::str::from_utf8(&self.bytes[start as usize..end as usize])
                .unwrap()
                .split('\t')
                .map(str::to_owned)
                .collect()
        })
    }
}

struct Index {
    bytes: Vec<u8>,
    cache: Vec<OnceLock<Vec<String>>>,
}

impl Index {
    fn open(bytes: Vec<u8>) -> Option<Self> {
        let body = checked(&bytes)?;
        if body.get(..4)? != b"KI01" {
            return None;
        }
        let count = number(body.get(4..8)?)?;
        if !(1..=406900).contains(&count) {
            return None;
        }
        let split = 8 + count * 8;
        let pool = std::str::from_utf8(body.get(split..)?).ok()?;
        let mut previous = [0; 4];
        let mut start = 0;
        let mut seen = Vec::new();
        for row in body[8..split].chunks_exact(8) {
            let raw: [u8; 4] = row[..4].try_into().ok()?;
            let code = std::str::from_utf8(&raw).ok()?.trim_end_matches('\0');
            if raw <= previous || key(code)? != raw {
                return None;
            }
            previous = raw;
            let end = number(&row[4..])?;
            validate(pool.get(start..end)?, &mut seen)?;
            start = end;
        }
        if start != pool.len() {
            return None;
        }
        Some(Self {
            bytes,
            cache: (0..count).map(|_| OnceLock::new()).collect(),
        })
    }

    fn lookup(&self, code: &str) -> &[String] {
        let Some(raw) = key(code) else {
            return &[];
        };
        let at = |i: usize| 40 + i * 8;
        let mut lo = 0;
        let mut hi = self.cache.len();
        while lo < hi {
            let mid = (lo + hi) / 2;
            let pos = at(mid);
            match self.bytes[pos..pos + 4].cmp(&raw) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    return self.cache[mid].get_or_init(|| self.materialize(mid));
                }
            }
        }
        &[]
    }

    // Immutable rows and UTF-8 boundaries were checked at open.
    fn materialize(&self, i: usize) -> Vec<String> {
        let pool = 40 + 8 * self.cache.len();
        let end = |n: usize| {
            let p = 44 + 8 * n;
            pool + number(&self.bytes[p..p + 4]).unwrap()
        };
        let start = match i {
            0 => pool,
            _ => end(i - 1),
        };
        std::str::from_utf8(&self.bytes[start..end(i)])
            .unwrap()
            .split('\t')
            .map(str::to_owned)
            .collect()
    }
}

fn equivalent(data: &Map, trial: &Index) -> bool {
    data.len() == trial.cache.len() && data.iter().all(|(k, v)| trial.lookup(k) == v.as_slice())
}

fn read(path: &str, limit: u64) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if size > limit {
        return None;
    }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 == size).then_some(bytes)
}

fn text(path: &str) -> Option<Map> {
    let bytes = read(path, 8 * 1024 * 1024 + 32)?;
    let body = checked(&bytes)?;
    if !body.ends_with(b"\n") {
        return None;
    }
    baseline(body)
}

fn checkpoint() -> Option<()> {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).ok()?;
    (line.trim() == "go").then_some(())
}

enum Table {
    Text(Map),
    Binary(Index),
    Lazy(LazyText),
}

fn run() -> Option<()> {
    let mut args = std::env::args().skip(1);
    let mode = args.next()?;
    let source = args.next()?;
    if mode == "build" {
        let data = text(&source)?;
        let bytes = encode(&data);
        let index = Index::open(bytes)?;
        let lazy = LazyText::open(read(&source, 8 * 1024 * 1024 + 32)?)?;
        if !equivalent(&data, &index)
            || lazy.rows.len() != data.len()
            || data.iter().any(|(k, v)| lazy.lookup(k) != v.as_slice())
        {
            return None;
        }
        let mut file = File::create_new(args.next()?).ok()?;
        file.write_all(&index.bytes).ok()?;
        let words: usize = data.values().map(Vec::len).sum();
        println!("MATCH codes={} words={words}", data.len());
        return Some(());
    }
    println!("START");
    checkpoint()?;
    let begin = Instant::now();
    let table = match mode.as_str() {
        "lazy" => Table::Lazy(LazyText::open(read(&source, 8 * 1024 * 1024 + 32)?)?),
        "text" => Table::Text(text(&source)?),
        "index" => Table::Binary(Index::open(read(&source, 16 * 1024 * 1024)?)?),
        _ => return None,
    };
    println!("LOAD {}", begin.elapsed().as_micros());
    checkpoint()?;
    let begin = Instant::now();
    for code in ["q", "qv", "qvl", "qvlf"] {
        let items = match &table {
            Table::Text(data) => data.get(code).map_or(&[][..], Vec::as_slice),
            Table::Lazy(lazy) => lazy.lookup(code),
            Table::Binary(index) => index.lookup(code),
        };
        std::hint::black_box(items);
    }
    println!("QUERY {}", begin.elapsed().as_nanos());
    std::hint::black_box(&table);
    Some(())
}

fn main() {
    if run().is_none() {
        eprintln!("index trial failed");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let source = b"keyink-v1\na\tone\ttwo\nabcd\tfirst\n";
        encode(&baseline(source).unwrap())
    }

    #[test]
    fn lazy_text_preserves_unsorted_crlf_rows() {
        let bytes = seal("keyink-v1\r\nxy\t𡎚\r\na\t乙\t甲\r\n".as_bytes());
        let lazy = LazyText::open(bytes).unwrap();
        assert_eq!(lazy.lookup("a"), ["乙", "甲"]);
        assert_eq!(lazy.lookup("xy"), ["𡎚"]);
        assert!(lazy.lookup("x").is_empty());
        assert!(LazyText::open(seal(b"keyink-v1\na\tone\na\ttwo\n")).is_none());
        assert!(LazyText::open(seal(b"keyink-v1\na\tone\tone\n")).is_none());
    }

    #[test]
    fn ordered_and_lazy() {
        let data = baseline("keyink-v1\na\t乙\t甲\nabcd\t𡎚\n".as_bytes()).unwrap();
        let trial = Index::open(encode(&data)).unwrap();
        assert!(trial.cache[0].get().is_none());
        assert!(equivalent(&data, &trial));
        assert_eq!(trial.lookup("a"), ["乙", "甲"]);
        assert_eq!(trial.lookup("abcd"), ["𡎚"]);
        for code in ["", "ab", "abcde", "a\0", "z", "汉"] {
            assert!(trial.lookup(code).is_empty());
        }
    }

    #[test]
    fn corrupt_layout_even_with_new_digest() {
        let good = fixture();
        for n in 0..good.len() {
            assert!(Index::open(good[..n].to_vec()).is_none());
        }
        let mut bad = good.clone();
        bad[0] ^= 1;
        assert!(Index::open(bad).is_none());
        for (at, byte) in [
            (32, 0),
            (36, 255),
            (40, b'z'),
            (44, 255),
            (52, 7),
            (56, 255),
        ] {
            let mut bytes = good.clone();
            bytes[at] = byte;
            assert!(Index::open(seal(&bytes[32..])).is_none());
        }
        let mut duplicate = good.clone();
        duplicate.copy_within(40..44, 48);
        assert!(Index::open(seal(&duplicate[32..])).is_none());
        for text in ["one\tone", "one\t   ", "one\tab\n"] {
            let mut bytes = good.clone();
            bytes[56..63].copy_from_slice(text.as_bytes());
            assert!(Index::open(seal(&bytes[32..])).is_none());
        }
    }
}
