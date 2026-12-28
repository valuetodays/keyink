//! Single-writer generation store under a private, trusted local root.
use crate::compiler::{Base, Compiled, Failure, Layer};
use crate::{DATA_LIMIT, Error, MANIFEST_LIMIT, Package, read_file, valid_id, valid_version};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Store {
    root: PathBuf,
    base: Arc<Base>,
}

pub struct Source<'a> {
    pub dir: &'a Path,
    pub priority: i32,
}

pub struct Generation {
    pub generation: u64,
    pub skipped: usize,
    pub snapshot: Arc<Compiled>,
}

#[derive(Debug)]
pub enum Problem {
    Io,
    Invalid,
    NoUsableGeneration,
    Package(Error),
    Compile(Failure),
}

impl From<std::io::Error> for Problem {
    fn from(_: std::io::Error) -> Self {
        Self::Io
    }
}

impl From<Error> for Problem {
    fn from(err: Error) -> Self {
        Self::Package(err)
    }
}

fn directory(path: &Path) -> Result<(), Problem> {
    let meta = path.symlink_metadata()?;
    if !meta.is_dir() || meta.is_symlink() {
        return Err(Problem::Invalid);
    }
    Ok(())
}

fn write_new(path: &Path, data: &[u8]) -> Result<(), Problem> {
    let mut file = File::create_new(path)?;
    file.write_all(data)?;
    file.sync_all()?;
    Ok(())
}

fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

const MAX_PACKAGES: usize = 32;

impl Store {
    pub fn new(root: &Path, base: Arc<Base>) -> Self {
        Self {
            root: root.to_path_buf(),
            base,
        }
    }

    fn generations(&self) -> Result<Vec<u64>, Problem> {
        directory(&self.root)?;
        let mut ids = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let name = entry?.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if let Some(n) = name
                .strip_prefix("gen-")
                .and_then(|s| s.parse::<u64>().ok())
            {
                if name == format!("gen-{n}") {
                    ids.push(n);
                }
            }
        }
        ids.sort_unstable_by(|a, b| b.cmp(a));
        Ok(ids)
    }

    pub fn latest(&self) -> Result<Generation, Problem> {
        for (skipped, id) in self.generations()?.into_iter().enumerate() {
            if let Ok(mut generation) = self.open(id) {
                generation.skipped = skipped;
                return Ok(generation);
            }
        }
        Err(Problem::NoUsableGeneration)
    }

    pub fn open(&self, id: u64) -> Result<Generation, Problem> {
        directory(&self.root)?;
        self.load(&self.root.join(format!("gen-{id}")), id)
    }

    fn load(&self, dir: &Path, id: u64) -> Result<Generation, Problem> {
        directory(dir)?;
        let bytes = read_file(&dir.join("catalog"), 16384)?;
        let text = std::str::from_utf8(&bytes).map_err(|_| Problem::Invalid)?;
        let (sum, body) = text.split_once('\n').ok_or(Problem::Invalid)?;
        if sum != digest(body.as_bytes()) || !body.starts_with(&format!("v1\t{id}\n")) {
            return Err(Problem::Invalid);
        }
        let packages = dir.join("packages");
        directory(&packages)?;
        let mut selected = Vec::new();
        for line in body.lines().skip(1) {
            let fields: Vec<_> = line.split('\t').collect();
            let [name, version, priority, hash] = fields.as_slice() else {
                return Err(Problem::Invalid);
            };
            if !valid_id(name) || !valid_version(version) || selected.len() >= MAX_PACKAGES {
                return Err(Problem::Invalid);
            }
            let priority: i32 = priority.parse().map_err(|_| Problem::Invalid)?;
            let parent = packages.join(name);
            directory(&parent)?;
            let source = parent.join(version);
            directory(&source)?;
            let manifest = read_file(&source.join("manifest.toml"), MANIFEST_LIMIT)?;
            if digest(&manifest) != *hash {
                return Err(Problem::Invalid);
            }
            let data = read_file(&source.join("entries.tsv"), DATA_LIMIT)?;
            let pkg = Package::parse(&manifest, &data)?;
            if pkg.id() != *name || pkg.version() != *version {
                return Err(Problem::Invalid);
            }
            selected.push((pkg, priority));
        }
        let layers: Vec<_> = selected.iter().map(|(p, n)| Layer::new(p, *n)).collect();
        let compiled = self.base.compile(&layers).map_err(Problem::Compile)?;
        Ok(Generation {
            generation: id,
            skipped: 0,
            snapshot: Arc::new(compiled),
        })
    }

    pub fn publish(&self, sources: &[Source<'_>]) -> Result<Generation, Problem> {
        if sources.len() > MAX_PACKAGES {
            return Err(Problem::Invalid);
        }
        fs::create_dir_all(&self.root)?;
        let mut id = self.generations()?.first().copied().unwrap_or(0);
        let stage = loop {
            id = id.checked_add(1).ok_or(Problem::Invalid)?;
            let stage = self.root.join(format!("stage-{id}"));
            match fs::create_dir(&stage) {
                Ok(()) => break stage,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        };
        let result = self.stage(&stage, id, sources);
        if result.is_err() {
            let _ = fs::remove_dir_all(&stage);
        }
        result
    }

    fn stage(&self, dir: &Path, id: u64, sources: &[Source<'_>]) -> Result<Generation, Problem> {
        let packages = dir.join("packages");
        fs::create_dir(&packages)?;
        let mut body = format!("v1\t{id}\n");
        for source in sources {
            directory(source.dir)?;
            let manifest = read_file(&source.dir.join("manifest.toml"), MANIFEST_LIMIT)?;
            let data = read_file(&source.dir.join("entries.tsv"), DATA_LIMIT)?;
            let pkg = Package::parse(&manifest, &data)?;
            let target = packages.join(pkg.relative_dir());
            fs::create_dir_all(&target)?;
            write_new(&target.join("manifest.toml"), &manifest)?;
            write_new(&target.join("entries.tsv"), &data)?;
            let (name, version) = (pkg.id(), pkg.version());
            let (priority, hash) = (source.priority, digest(&manifest));
            body.push_str(&format!("{name}\t{version}\t{priority}\t{hash}\n"));
        }
        let catalog = format!("{}\n{body}", digest(body.as_bytes()));
        write_new(&dir.join("catalog"), catalog.as_bytes())?;
        let generation = self.load(dir, id)?;
        fs::rename(dir, self.root.join(format!("gen-{id}")))?;
        Ok(generation)
    }
}
