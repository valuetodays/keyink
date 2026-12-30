//! Blocking management operations in a trusted private local directory.
use super::{Base, Compiled, Edit, Layer, Personal, ordinary};
use crate::{DATA_LIMIT, ROW_LIMIT, clean, read_file};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Io,
    Busy,
    Conflict,
    Compile,
}

impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Io
    }
}

#[derive(Default)]
pub struct Revision {
    number: u64,
    data: Personal,
}

fn append_rule(body: &mut String, tag: char, code: &str, text: &str) {
    #[cfg(test)]
    if profile::LEGACY.get() {
        body.push_str(&format!("{tag}\t{code}\t{text}\n"));
        return;
    }
    body.push(tag);
    body.push('\t');
    body.push_str(code);
    body.push('\t');
    body.push_str(text);
    body.push('\n');
}

#[cfg(any(test, feature = "overlay-trial"))]
fn insert_rule(data: &mut Personal, line: &str) -> Result<(), Error> {
    insert::<false>(data, line)
}

fn insert<const REUSE: bool>(data: &mut Personal, line: &str) -> Result<(), Error> {
    let (code, tag, text) = fields(line)?;
    let page = if REUSE {
        match data.pages.get_mut(code) {
            Some(page) => page,
            None => data.pages.entry(code.to_owned()).or_default(),
        }
    } else {
        data.pages.entry(code.to_owned()).or_default()
    };
    apply_rule(page, tag, text)
}

fn fields(line: &str) -> Result<(&str, &str, &str), Error> {
    let (tag, rest) = line.split_once('\t').ok_or(Error::Invalid)?;
    let (code, text) = rest.split_once('\t').ok_or(Error::Invalid)?;
    if !ordinary(code) || !clean(text) {
        return Err(Error::Invalid);
    }
    Ok((code, tag, text))
}

fn apply_rule(page: &mut super::Page, tag: &str, text: &str) -> Result<(), Error> {
    match tag {
        "A" => page.added.push(text.to_owned()),
        "P" => {
            page.pins.insert(text.to_owned());
        }
        "H" => {
            page.hidden.insert(text.to_owned());
        }
        _ => return Err(Error::Invalid),
    }
    Ok(())
}

fn grouped<'a>(
    data: &mut Personal,
    lines: impl Iterator<Item = &'a str>,
    mut accept: impl FnMut(&'a str) -> bool,
) -> Result<usize, Error> {
    let mut rows = lines
        .map(|line| {
            if !accept(line) {
                return Err(Error::Invalid);
            }
            fields(line)
        })
        .peekable();
    let mut visits = 0;
    while let Some(row) = rows.next() {
        let (code, tag, text) = row?;
        let page = data.pages.entry(code.to_owned()).or_default();
        visits += 1;
        apply_rule(page, tag, text)?;
        // An invalid lookahead stays pending and fails the next outer iteration.
        while let Some(next) = rows.next_if(|r| matches!(r, Ok((key, _, _)) if *key == code)) {
            let (_, tag, text) = next?;
            apply_rule(page, tag, text)?;
        }
    }
    Ok(visits)
}

fn buffered<'a>(
    data: &mut Personal,
    lines: impl Iterator<Item = &'a str>,
    mut accept: impl FnMut(&'a str) -> bool,
) -> Result<usize, Error> {
    let mut current = "";
    let mut page = super::Page::default();
    let mut flushes = 0;
    for line in lines {
        if !accept(line) {
            return Err(Error::Invalid);
        }
        let (code, tag, text) = fields(line)?;
        if code != current {
            if !current.is_empty() {
                if code < current {
                    return Err(Error::Invalid);
                }
                let finished = std::mem::take(&mut page);
                data.pages.insert(current.to_owned(), finished);
                flushes += 1;
            }
            current = code;
        }
        apply_rule(&mut page, tag, text)?;
    }
    if !current.is_empty() {
        data.pages.insert(current.to_owned(), page);
        flushes += 1;
    }
    Ok(flushes)
}

impl Revision {
    pub fn from_file(path: &Path) -> Result<Self, Error> {
        let bytes = read_file(path, DATA_LIMIT).map_err(|_| Error::Io)?;
        Self::parse(&bytes)
    }

    pub fn save_new(&self, path: &Path) -> Result<(), Error> {
        Store::write_new(path, &self.export()?)
    }

    pub fn number(&self) -> u64 {
        self.number
    }

    pub fn data(&self) -> &Personal {
        &self.data
    }

    pub fn export(&self) -> Result<Vec<u8>, Error> {
        self.encode(0)
    }

    fn encode(&self, expected: usize) -> Result<Vec<u8>, Error> {
        let mut body = format!("keyink-personal-v1\t{}\n", self.number);
        if expected > body.capacity() {
            body.reserve_exact(expected - body.len());
        }
        let mut count = 0;
        for (code, page) in &self.data.pages {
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
        Ok(format!("{hash:x}\n{body}").into_bytes())
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, Error> {
        let mut seen = HashSet::new();
        Self::parse_with(bytes, move |line| {
            let within_limit = seen.len() < ROW_LIMIT;
            within_limit && seen.insert(line)
        })
    }

    fn parse_with<'a>(
        bytes: &'a [u8],
        accept_row: impl FnMut(&'a str) -> bool,
    ) -> Result<Self, Error> {
        Self::decode::<false, false, false, false>(bytes, accept_row)
    }

    fn decode<'a, const REUSE: bool, const RESERVE: bool, const RUN: bool, const STAGE: bool>(
        bytes: &'a [u8],
        mut accept: impl FnMut(&'a str) -> bool,
    ) -> Result<Self, Error> {
        if bytes.len() > DATA_LIMIT {
            return Err(Error::Invalid);
        }
        let document = std::str::from_utf8(bytes).map_err(|_| Error::Invalid)?;
        let (hash, body) = document.split_once('\n').ok_or(Error::Invalid)?;
        #[cfg(test)]
        parse_trial::mark("header");
        if hash != format!("{:x}", Sha256::digest(body.as_bytes())) {
            return Err(Error::Invalid);
        }
        #[cfg(test)]
        parse_trial::mark("digest");
        let mut lines = body.lines();
        let number = lines
            .next()
            .and_then(|s| s.strip_prefix("keyink-personal-v1\t"))
            .and_then(|s| s.parse::<u64>().ok())
            .ok_or(Error::Invalid)?;
        let mut data = Personal::default();
        if STAGE {
            buffered(&mut data, lines, |line| number != 0 && accept(line))?;
        } else if RUN {
            grouped(&mut data, lines, |line| number != 0 && accept(line))?;
        } else {
            for line in lines {
                if number == 0 || !accept(line) {
                    return Err(Error::Invalid);
                }
                insert::<REUSE>(&mut data, line)?;
            }
        }
        #[cfg(test)]
        parse_trial::mark("rows");
        // Release the captured duplicate set before allocating the canonical document.
        drop(accept);
        let revision = Self { number, data };
        let expected = match RESERVE {
            true => body.len(),
            false => 0,
        };
        if revision.encode(expected)? != bytes {
            return Err(Error::Invalid);
        }
        #[cfg(test)]
        parse_trial::mark("canonical");
        Ok(revision)
    }
}

struct Guard {
    _file: File,
    #[cfg(not(windows))]
    path: PathBuf,
}

#[cfg(not(windows))]
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn acquire(path: PathBuf) -> Result<Guard, Error> {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.create(true).truncate(false).share_mode(0);
    }
    #[cfg(not(windows))]
    options.create_new(true);
    for _ in 0..100 {
        match options.open(&path) {
            Ok(file) => {
                return Ok(Guard {
                    _file: file,
                    #[cfg(not(windows))]
                    path,
                });
            }
            #[cfg(windows)]
            Err(e) if e.raw_os_error() == Some(32) => {}
            #[cfg(not(windows))]
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(Error::Busy)
}

/// In-memory proof of the before/after pair. No personal text is logged.
pub struct Rollback {
    number: u64,
    before: [u8; 32],
    after: [u8; 32],
}

impl Rollback {
    pub fn number(&self) -> u64 {
        self.number
    }
}

fn fingerprint(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[cfg(not(windows))]
fn replace_file(staged: &Path, target: &Path) -> std::io::Result<()> {
    fs::rename(staged, target)
}

#[cfg(windows)]
fn replace_file(staged: &Path, target: &Path) -> std::io::Result<()> {
    replace_with_retry(
        || fs::rename(staged, target),
        |ms| std::thread::sleep(std::time::Duration::from_millis(ms)),
    )
}

// Only personal dictionary writers wait. Never delay keyboard callbacks or retry file creation.
#[cfg(windows)]
fn replace_with_retry(
    mut replace: impl FnMut() -> std::io::Result<()>,
    mut wait: impl FnMut(u64),
) -> std::io::Result<()> {
    for delay in [2, 4, 8, 16, 32] {
        match replace() {
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => wait(delay),
            result => return result,
        }
    }
    replace()
}

pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
        }
    }

    pub fn read(&self) -> Result<Revision, Error> {
        let path = self.root.join("personal.v1");
        match path.symlink_metadata() {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Revision::default()),
            Err(e) => Err(e.into()),
            Ok(_) => {
                let bytes = read_file(&path, DATA_LIMIT).map_err(|_| Error::Io)?;
                #[cfg(test)]
                profile::mark("read");
                Revision::parse(&bytes)
            }
        }
    }

    pub fn edit(&self, code: &str, text: &str, op: Edit) -> Result<u64, Error> {
        self.edit_checked(None, code, text, op)
    }

    pub fn edit_checked(
        &self,
        expected: Option<u64>,
        code: &str,
        text: &str,
        op: Edit,
    ) -> Result<u64, Error> {
        self.edit_revision(expected, code, text, op)
            .map(|revision| revision.number)
    }

    /// Return exactly the revision observed or published under the writer lock.
    /// A later writer may already have advanced the file when this returns.
    pub fn edit_revision(
        &self,
        expected: Option<u64>,
        code: &str,
        text: &str,
        op: Edit,
    ) -> Result<Revision, Error> {
        self.update_revision(|revision| {
            if expected.is_some_and(|n| n != revision.number) {
                return Err(Error::Conflict);
            }
            let result = revision.data.edit(code, text, op);
            result.map_err(|_| Error::Invalid)
        })
    }

    /// Use a separate private directory per backup. Never overwrite a file.
    pub fn backup(&self, directory: &Path) -> Result<u64, Error> {
        let revision = self.read()?;
        Self::save_backup(directory, &revision.export()?)?;
        Ok(revision.number)
    }

    fn save_backup(directory: &Path, bytes: &[u8]) -> Result<(), Error> {
        fs::create_dir_all(directory)?;
        Self::write_new(&directory.join("personal.backup"), bytes)
    }

    fn write_new(path: &Path, bytes: &[u8]) -> Result<(), Error> {
        let mut file = File::create_new(path)?;
        let result = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        if let Err(error) = result {
            let _ = fs::remove_file(path);
            return Err(error.into());
        }
        Ok(())
    }

    /// Both callbacks run under the writer lock. Do not reenter the store.
    pub fn upgrade(
        &self,
        expected: u64,
        directory: &Path,
        transform: impl FnOnce(&mut Personal) -> Result<(), Error>,
        validate: impl FnOnce(&Personal) -> Result<(), Error>,
    ) -> Result<Rollback, Error> {
        fs::create_dir_all(&self.root)?;
        let _guard = acquire(self.root.join("writer.lock"))?;
        let mut revision = self.read()?;
        if revision.number != expected {
            return Err(Error::Conflict);
        }
        let before = revision.export()?;
        Self::save_backup(directory, &before)?;
        let path = directory.join("personal.backup");
        if read_file(&path, DATA_LIMIT).map_err(|_| Error::Io)? != before {
            return Err(Error::Invalid);
        }
        transform(&mut revision.data)?;
        validate(&revision.data)?;
        let (number, after) = self.publish(&mut revision)?;
        Ok(Rollback {
            number,
            before: fingerprint(&before),
            after,
        })
    }

    pub fn rollback(&self, receipt: &Rollback, directory: &Path) -> Result<u64, Error> {
        let path = directory.join("personal.backup");
        let bytes = read_file(&path, DATA_LIMIT).map_err(|_| Error::Io)?;
        if fingerprint(&bytes) != receipt.before {
            return Err(Error::Conflict);
        }
        let backup = Revision::parse(&bytes)?;
        self.update(|revision| {
            let same = fingerprint(&revision.export()?) == receipt.after;
            if revision.number != receipt.number || !same {
                return Err(Error::Conflict);
            }
            revision.data = backup.data;
            Ok(true)
        })
    }

    pub fn restore_backup(&self, expected: u64, directory: &Path) -> Result<u64, Error> {
        let path = directory.join("personal.backup");
        let bytes = read_file(&path, DATA_LIMIT).map_err(|_| Error::Io)?;
        self.restore(expected, &bytes)
    }

    pub fn restore(&self, expected: u64, bytes: &[u8]) -> Result<u64, Error> {
        let backup = Revision::parse(bytes)?;
        self.update(|revision| {
            if revision.number != expected {
                return Err(Error::Conflict);
            }
            revision.data = backup.data;
            Ok(true)
        })
    }

    fn update(
        &self,
        change: impl FnOnce(&mut Revision) -> Result<bool, Error>,
    ) -> Result<u64, Error> {
        self.update_revision(change).map(|revision| revision.number)
    }

    fn update_revision(
        &self,
        change: impl FnOnce(&mut Revision) -> Result<bool, Error>,
    ) -> Result<Revision, Error> {
        fs::create_dir_all(&self.root)?;
        let _guard = acquire(self.root.join("writer.lock"))?;
        #[cfg(test)]
        profile::mark("lock");
        let mut revision = self.read()?;
        #[cfg(test)]
        profile::mark("parse");
        if change(&mut revision)? {
            #[cfg(test)]
            profile::mark("edit");
            self.publish(&mut revision)?;
        }
        Ok(revision)
    }

    fn publish(&self, revision: &mut Revision) -> Result<(u64, [u8; 32]), Error> {
        revision.number = revision.number.checked_add(1).ok_or(Error::Invalid)?;
        let bytes = revision.export()?;
        #[cfg(test)]
        profile::mark("encode");
        let stage = self.root.join(format!("stage-{}", std::process::id()));
        let mut file = File::create_new(&stage)?;
        #[cfg(test)]
        profile::mark("create");
        let result = (|| {
            file.write_all(&bytes)?;
            #[cfg(test)]
            profile::mark("write");
            file.sync_all()?;
            #[cfg(test)]
            profile::mark("sync");
            drop(file);
            #[cfg(test)]
            profile::mark("close");
            replace_file(&stage, &self.root.join("personal.v1"))?;
            #[cfg(test)]
            profile::mark("replace");
            Ok((revision.number, fingerprint(&bytes)))
        })();
        if result.is_err() {
            let _ = fs::remove_file(stage);
        }
        result
    }

    /// Return the version together with the snapshot so the caller advances
    /// its cursor only after successful publication to its session.
    pub fn refresh(
        &self,
        current: u64,
        base: &Arc<Base>,
        layers: &[Layer<'_>],
    ) -> Result<Option<(u64, Arc<Compiled>)>, Error> {
        let next = self.read()?;
        if next.number < current {
            return Err(Error::Conflict);
        }
        if next.number == current {
            return Ok(None);
        }
        let compiled = next
            .data
            .compile(base, layers)
            .map_err(|_| Error::Compile)?;
        Ok(Some((next.number, Arc::new(compiled))))
    }
}

#[cfg(test)]
mod parse_trial;
#[cfg(test)]
mod profile;
#[cfg(test)]
mod tests;

#[cfg(feature = "overlay-trial")]
mod lifetime;
#[cfg(feature = "overlay-trial")]
mod parser_trial;

#[cfg(feature = "overlay-trial")]
mod ownership {
    use super::Revision;
    use keyink_core::session::Snapshot;
    use std::collections::{BTreeMap, BTreeSet};

    impl Revision {
        /// Trial only. Consume a validated revision for query-only pages.
        pub fn into_overlay(self, snapshot: &impl Snapshot) -> BTreeMap<String, Vec<String>> {
            let mut pages = BTreeMap::new();
            for (code, page) in self.data.pages {
                let mut seen = BTreeSet::new();
                let mut items = Vec::new();
                for text in snapshot.lookup(&code) {
                    if seen.insert(text.as_str()) && !page.hidden.contains(text) {
                        items.push(text.clone());
                    }
                }
                // Additions are unique by edit and canonical parser contracts.
                for text in page.added {
                    if !seen.contains(text.as_str()) && !page.hidden.contains(&text) {
                        items.push(text);
                    }
                }
                items.sort_by_key(|text| !page.pins.contains(text));
                pages.insert(code, items);
            }
            pages
        }
    }

    #[test]
    fn consumed_pages_match_borrowed_pages() {
        use super::Edit::{Add, Hide, Pin};

        struct Lower(Vec<String>);
        impl Snapshot for Lower {
            fn lookup(&self, code: &str) -> &[String] {
                match code {
                    "a" => &self.0,
                    _ => &[],
                }
            }
        }

        let lower = Lower(vec!["甲".into(), "乙".into(), "甲".into(), "丙".into()]);
        let mut revision = Revision::default();
        assert!(Revision::default().into_overlay(&lower).is_empty());
        for (code, text, op) in [
            ("a", "甲", Add),
            ("a", "丁", Add),
            ("a", "丁", Pin),
            ("a", "乙", Pin),
            ("a", "丙", Pin),
            ("a", "丙", Hide),
            ("b", "甲", Add),
            ("b", "甲", Hide),
        ] {
            assert!(revision.data.edit(code, text, op).unwrap());
        }
        revision.data.edit("c", &"词".repeat(256), Add).unwrap();
        let expected = revision.data.overlay(&lower);
        assert!(expected["a"] == ["乙", "丁", "甲"]);
        assert!(expected["b"].is_empty());
        assert!(revision.trial_copy(&lower) == expected);
        assert!(revision.into_overlay(&lower) == expected);
    }
}
