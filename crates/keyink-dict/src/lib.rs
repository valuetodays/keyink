//! Read-only importer for KeyInk v1 source packages. Never call from a key event.
pub mod compiler;
pub mod store;

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

const MANIFEST_LIMIT: usize = 16 * 1024;
const DATA_LIMIT: usize = 8 * 1024 * 1024;
const ROW_LIMIT: usize = 100_000;

#[derive(Debug, PartialEq, Eq)]
pub enum Issue {
    File,
    Limit,
    Manifest,
    Digest,
    Utf8,
    Header,
    Row,
    Empty,
}

#[derive(Debug)]
pub struct Error {
    pub issue: Issue,
    /// One-based physical line. Zero for package-wide failures.
    pub line: usize,
}

fn error(issue: Issue) -> Error {
    Error { issue, line: 0 }
}

pub struct Entry {
    pub line: usize,
    pub code: Option<String>,
    pub text: String,
    pub weight: u64,
}

#[derive(Default)]
pub struct Summary {
    pub duplicates: usize,
    pub collisions: usize,
    pub pending: usize,
}

pub struct Package {
    id: String,
    version: String,
    pub source: String,
    pub license: String,
    pub digest: String,
    entries: Vec<Entry>,
}

fn read_file(path: &Path, limit: usize) -> Result<Vec<u8>, Error> {
    let io = |_| error(Issue::File);
    let meta = path.symlink_metadata().map_err(io)?;
    if !meta.is_file() || meta.is_symlink() {
        return Err(error(Issue::File));
    }
    let mut data = Vec::new();
    File::open(path)
        .map_err(io)?
        .take(limit as u64 + 1)
        .read_to_end(&mut data)
        .map_err(io)?;
    if data.len() > limit {
        return Err(error(Issue::Limit));
    }
    Ok(data)
}

fn valid_id(id: &str) -> bool {
    let reserved = ["con", "prn", "aux", "nul"];
    let device = id.strip_prefix("com").or_else(|| id.strip_prefix("lpt"));
    !reserved.contains(&id)
        && !device.is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())
        && id.len() <= 64
        && id.starts_with(|c: char| c.is_ascii_lowercase())
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

fn valid_version(version: &str) -> bool {
    version.split('.').count() == 3
        && version
            .split('.')
            .all(|s| s.parse::<u32>().is_ok_and(|n| n.to_string() == s))
}

fn clean(text: &str) -> bool {
    !text.trim().is_empty() && !text.chars().any(char::is_control) && text.chars().count() <= 256
}

fn utf8(bytes: &[u8]) -> Result<&str, Error> {
    let source = std::str::from_utf8(bytes).map_err(|e| Error {
        line: 1 + bytes[..e.valid_up_to()]
            .iter()
            .filter(|&&b| b == b'\n')
            .count(),
        issue: Issue::Utf8,
    })?;
    Ok(source.strip_prefix('\u{feff}').unwrap_or(source))
}

fn entries(data: &str) -> Result<Vec<Entry>, Error> {
    let mut lines = data.lines();
    if lines.next() != Some("code\ttext\tweight") {
        return Err(Error {
            issue: Issue::Header,
            line: 1,
        });
    }
    let mut out = Vec::new();
    for (i, raw) in lines.enumerate() {
        let line = i + 2;
        if i >= ROW_LIMIT {
            return Err(Error {
                issue: Issue::Limit,
                line,
            });
        }
        let invalid = || Error {
            issue: Issue::Row,
            line,
        };
        let mut fields = raw.split('\t');
        let code = fields.next().ok_or_else(invalid)?;
        let text = fields.next().ok_or_else(invalid)?;
        let weight = fields.next().ok_or_else(invalid)?;
        if fields.next().is_some()
            || code.len() > 4
            || !code.bytes().all(|c| (b'a'..=b'y').contains(&c))
            || !clean(text)
            || weight.len() > 20
            || !weight.bytes().all(|c| c.is_ascii_digit())
        {
            return Err(invalid());
        }
        out.push(Entry {
            line,
            code: (!code.is_empty()).then(|| code.to_owned()),
            text: text.to_owned(),
            weight: weight.parse().map_err(|_| invalid())?,
        });
    }
    if out.is_empty() {
        return Err(Error {
            issue: Issue::Empty,
            line: 2,
        });
    }
    Ok(out)
}

impl Package {
    pub fn read(dir: &Path) -> Result<Self, Error> {
        let meta = dir.symlink_metadata().map_err(|_| error(Issue::File))?;
        if !meta.is_dir() || meta.is_symlink() {
            return Err(error(Issue::File));
        }
        let manifest = read_file(&dir.join("manifest.toml"), MANIFEST_LIMIT)?;
        let data = read_file(&dir.join("entries.tsv"), DATA_LIMIT)?;
        Self::parse(&manifest, &data)
    }

    pub fn parse(manifest: &[u8], data: &[u8]) -> Result<Self, Error> {
        if manifest.len() > MANIFEST_LIMIT || data.len() > DATA_LIMIT {
            return Err(error(Issue::Limit));
        }
        let raw = utf8(manifest)?;
        let table = raw.parse::<toml::Table>().map_err(|e| {
            let line = e.span().map_or(0, |s| {
                1 + raw.as_bytes()[..s.start]
                    .iter()
                    .filter(|&&b| b == b'\n')
                    .count()
            });
            Error {
                issue: Issue::Manifest,
                line,
            }
        })?;
        let bad = || error(Issue::Manifest);
        let get = |key: &str| {
            table
                .get(key)
                .and_then(toml::Value::as_str)
                .filter(|s| clean(s))
                .ok_or_else(bad)
        };
        let id = get("id")?;
        let version = get("version")?;
        if table.len() != 7
            || table
                .get("format_version")
                .and_then(toml::Value::as_integer)
                != Some(1)
            || get("schema")? != "wubi86"
            || !valid_id(id)
            || !valid_version(version)
        {
            return Err(bad());
        }
        let digest = format!("{:x}", Sha256::digest(data));
        if get("entries_sha256")? != digest {
            return Err(error(Issue::Digest));
        }
        Ok(Self {
            id: id.to_owned(),
            version: version.to_owned(),
            source: get("source")?.to_owned(),
            license: get("license")?.to_owned(),
            digest,
            entries: entries(utf8(data)?)?,
        })
    }

    pub fn relative_dir(&self) -> PathBuf {
        Path::new(&self.id).join(&self.version)
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn summary(&self) -> Summary {
        let mut summary = Summary::default();
        let mut groups = BTreeMap::new();
        for entry in &self.entries {
            let Some(code) = &entry.code else {
                summary.pending += 1;
                continue;
            };
            let texts = groups
                .entry(code)
                .or_insert_with(std::collections::BTreeSet::new);
            if !texts.insert(&entry.text) {
                summary.duplicates += 1;
            }
        }
        summary.collisions = groups.values().filter(|s| s.len() > 1).count();
        summary
    }
}
