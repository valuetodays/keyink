//! Offline, local-only import. Never log paths, words or codes.
use keyink_core::rime::parse;
use keyink_dict::Package;
use keyink_dict::compiler::{Base, Layer};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

const PIN: &str = "f833d86b72341fe82e069a425b6625f29ef85f1bc0f34f6fb7975fe514888b5a";
const USAGE: &str = "keyink-pack SOURCE NEW_DIRECTORY [PACKAGE_DIRECTORY ...]";
type Result<T> = std::result::Result<T, &'static str>;

fn checked_base(bytes: &[u8]) -> Result<Arc<Base>> {
    if format!("{:x}", Sha256::digest(bytes)) != PIN {
        return Err("unexpected Wubi86 digest");
    }
    let rows = parse(bytes).map_err(|_| "invalid base table")?;
    Ok(Base::new(&rows))
}

fn compile(base: &Arc<Base>, packages: &[Package]) -> Result<(String, Option<String>)> {
    let build = |layers: &[Layer<'_>]| {
        base.compile(layers)
            .map_err(|_| "duplicate package or unresolved entry")?
            .snapshot_v1()
            .ok_or("snapshot limits exceeded")
    };
    let original = build(&[])?;
    if packages.is_empty() {
        return Ok((original, None));
    }
    let mut layers = Vec::new();
    for (i, package) in packages.iter().enumerate() {
        let rank = i32::try_from(i).map_err(|_| "too many packages")?;
        layers.push(Layer::new(package, -rank));
    }
    Ok((original, Some(build(&layers)?)))
}

fn save(path: &Path, body: &str) -> Result<()> {
    let mut file = File::create_new(path).map_err(|_| "cannot create snapshot")?;
    let digest = Sha256::digest(body.as_bytes());
    let write = || -> std::io::Result<()> {
        file.write_all(&digest)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
        drop(file);
        let stored = fs::read(path)?;
        if !stored.starts_with(&digest) || stored.get(32..) != Some(body.as_bytes()) {
            return Err(std::io::Error::other("readback"));
        }
        Ok(())
    };
    if write().is_err() {
        let _ = fs::remove_file(path);
        return Err("snapshot write or readback failed");
    }
    Ok(())
}

fn publish(dir: &Path, base: &str, active: Option<&str>) -> Result<()> {
    fs::create_dir(dir).map_err(|_| "output exists or cannot be created")?;
    let original = dir.join("keyink-base.snapshot");
    if let Err(error) = save(&original, base) {
        let _ = fs::remove_dir(dir);
        return Err(error);
    }
    if let Some(body) = active {
        if let Err(error) = save(&dir.join("keyink.snapshot"), body) {
            let _ = fs::remove_file(original);
            let _ = fs::remove_dir(dir);
            return Err(error);
        }
    }
    Ok(())
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let source = args.next().ok_or(USAGE)?;
    let dir = args.next().ok_or(USAGE)?;
    let mut data = Vec::new();
    let meta = source.symlink_metadata().map_err(|_| "missing base")?;
    if !meta.is_file() || meta.len() > 4_000_000 {
        return Err("invalid base file");
    }
    File::open(source)
        .and_then(|file| file.take(4_000_001).read_to_end(&mut data))
        .map_err(|_| "cannot read base")?;
    let base = checked_base(&data)?;
    let mut packages = Vec::new();
    for path in args {
        if packages.len() >= 32 {
            return Err("at most 32 packages");
        }
        packages.push(Package::read(&path).map_err(|_| "invalid extension package")?);
    }
    let (original, active) = compile(&base, &packages)?;
    publish(&dir, &original, active.as_deref())?;
    println!("keyink-pack verified packages={}", packages.len());
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("keyink-pack failed: {reason}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyink_core::rime::Row;

    fn sample() -> Arc<Base> {
        Base::new(&[Row {
            line: 1,
            raw: "急转\tqvlf",
            text: "急转",
            code: "qvlf",
            weight: None,
            stem: None,
        }])
    }

    fn package(id: &str, word: &str) -> Package {
        let data = format!("code\ttext\tweight\nqvlf\t{word}\t1");
        let hash = Sha256::digest(data.as_bytes());
        let manifest = format!(
            "id='{id}'\nversion='1.0.0'\nformat_version=1\nschema='wubi86'\nsource='test'\n\
             license='test'\nentries_sha256='{hash:x}'"
        );
        Package::parse(manifest.as_bytes(), data.as_bytes()).unwrap()
    }

    #[test]
    fn base_only_has_no_test_extension() {
        let (base, active) = compile(&sample(), &[]).unwrap();
        assert_eq!(base, "keyink-v1\nqvlf\t急转\n");
        assert!(active.is_none());
    }

    #[test]
    fn explicit_packages_preserve_priority_and_base() {
        let first = package("alpha", "键墨");
        let second = package("beta", "键盘");
        let (base, active) = compile(&sample(), &[second, first]).unwrap();
        assert_eq!(active.unwrap(), "keyink-v1\nqvlf\t键盘\t键墨\t急转\n");
        assert_eq!(base, compile(&sample(), &[]).unwrap().0);
    }

    #[test]
    fn duplicate_packages_and_unpinned_input_fail() {
        let packages = [package("alpha", "甲"), package("alpha", "乙")];
        assert!(compile(&sample(), &packages).is_err());
        assert!(checked_base(b"not the approved table").is_err());
    }

    #[test]
    fn published_bytes_are_sealed_and_existing_output_is_preserved() {
        let dir = std::env::temp_dir().join(format!("keyink-pack-test-{}", std::process::id()));
        let (base, active) = compile(&sample(), &[]).unwrap();
        publish(&dir, &base, active.as_deref()).unwrap();
        let file = dir.join("keyink-base.snapshot");
        let saved = fs::read(&file).unwrap();
        assert_eq!(&saved[..32], &Sha256::digest(base.as_bytes())[..]);
        assert_eq!(&saved[32..], base.as_bytes());
        assert!(!dir.join("keyink.snapshot").exists());
        assert!(publish(&dir, "changed", None).is_err());
        assert_eq!(fs::read(&file).unwrap(), saved);
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
