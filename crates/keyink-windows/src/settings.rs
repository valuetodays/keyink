//! Versioned user preferences. No file access from keyboard callbacks.
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

const LIMIT: usize = 64 * 1024;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FifthKey {
    Visible,
    First,
    Wait,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    #[serde(default = "missing_version")]
    pub version: u8,
    pub ascii_dot_after_digit: bool,
    pub auto_commit_unique: bool,
    pub fifth_key: FifthKey,
    pub shift_toggle: bool,
    pub ctrl_period: bool,
    pub chinese_punctuation: bool,
    pub page_size: u8,
    pub orientation: Orientation,
    pub remember_language_per_app: bool,
}

fn missing_version() -> u8 {
    0
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 1,
            ascii_dot_after_digit: true,
            auto_commit_unique: true,
            fifth_key: FifthKey::Visible,
            shift_toggle: true,
            ctrl_period: true,
            chinese_punctuation: true,
            page_size: 5,
            orientation: Orientation::Horizontal,
            remember_language_per_app: true,
        }
    }
}

impl Settings {
    fn validate(&self) -> Result<()> {
        if self.version != 1 {
            return Err("Expected settings version 1");
        }
        if !(1..=9).contains(&self.page_size) {
            return Err("Expected page_size between 1 and 9");
        }
        Ok(())
    }

    pub fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > LIMIT {
            return Err("Settings exceed 64 KiB");
        }
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        if bytes.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
            return Err("Expected a JSON object");
        }
        let settings: Self = serde_json::from_slice(bytes).map_err(|_| "Invalid settings JSON")?;
        settings.validate()?;
        Ok(settings)
    }

    pub fn json(&self) -> Result<String> {
        self.validate()?;
        let mut json = serde_json::to_string_pretty(self).map_err(|_| "Encoding failed")?;
        json.push('\n');
        Ok(json)
    }

    pub fn read(path: &Path) -> Result<Self> {
        let mut bytes = Vec::new();
        let file = File::open(path).map_err(|_| "Cannot open settings")?;
        file.take((LIMIT + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|_| "Cannot read settings")?;
        Self::parse(&bytes)
    }

    pub fn load(path: &Path) -> Result<Self> {
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Ok(meta) if meta.is_file() => Self::read(path),
            _ => Err("Invalid settings path"),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let json = self.json()?;
        let parent = path.parent().ok_or("Invalid settings directory")?;
        fs::create_dir_all(parent).map_err(|_| "Cannot create settings directory")?;
        let temp = parent.join(format!(".keyink-{}.tmp", std::process::id()));
        let mut file = File::create_new(&temp).map_err(|_| "Cannot create temporary file")?;
        let written = file
            .write_all(json.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        if written.and_then(|_| fs::rename(&temp, path)).is_err() {
            let _ = fs::remove_file(temp);
            return Err("Cannot replace settings");
        }
        Ok(())
    }
}

pub fn user_path() -> Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA missing")?;
    let dir = PathBuf::from(root);
    if !dir.is_absolute() {
        return Err("Expected absolute settings directory");
    }
    Ok(dir.join("KeyInk").join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_partial_files() {
        let example = include_bytes!("../../../examples/settings.json");
        let defaults = Settings::default();
        assert_eq!(Settings::parse(example), Ok(defaults));
        assert_eq!(Settings::parse(br#"{"version":1}"#), Ok(defaults));
        let partial = br#"{"version":1,"shift_toggle":false,"orientation":"vertical"}"#;
        let loaded = Settings::parse(partial).unwrap();
        assert!(!loaded.shift_toggle);
        assert_eq!(loaded.orientation, Orientation::Vertical);
        assert_eq!(loaded.page_size, 5);
    }

    #[test]
    fn reject_invalid_or_ambiguous_files() {
        for invalid in [
            "{}",
            "[]",
            r#"{"version":2}"#,
            r#"{"version":1,"version":1}"#,
            r#"{"version":1,"page_size":0}"#,
            r#"{"version":1,"page_size":10}"#,
            r#"{"version":1,"page_size":"5"}"#,
            r#"{"version":1,"unknown":true}"#,
            r#"{"version":1,"orientation":"grid"}"#,
            r#"{"version":1,"shift_toggle":1}"#,
        ] {
            assert!(Settings::parse(invalid.as_bytes()).is_err());
        }
        assert!(Settings::parse(&vec![b' '; LIMIT + 1]).is_err());
    }

    #[test]
    fn save_reload_refuse_invalid_and_reset() {
        let dir = std::env::temp_dir().join(format!("keyink-json-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let file = dir.join("settings.json");
        let defaults = Settings::default();
        assert_eq!(Settings::load(&file), Ok(defaults));
        let mut edited = Settings {
            page_size: 9,
            fifth_key: FifthKey::Wait,
            ..defaults
        };
        edited.save(&file).unwrap();
        assert_eq!(Settings::load(&file), Ok(edited));
        edited.page_size = 0;
        assert!(edited.save(&file).is_err());
        assert_eq!(Settings::load(&file).unwrap().page_size, 9);
        defaults.save(&file).unwrap();
        assert_eq!(Settings::load(&file), Ok(defaults));
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
