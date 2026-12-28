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
pub enum FontFamily {
    #[serde(rename = "Microsoft YaHei UI")]
    YaHei,
    SimSun,
    KaiTi,
    SimHei,
}

impl FontFamily {
    pub const ALL: [Self; 4] = [Self::YaHei, Self::SimSun, Self::KaiTi, Self::SimHei];

    pub fn name(self) -> &'static str {
        match self {
            Self::YaHei => "Microsoft YaHei UI",
            Self::SimSun => "SimSun",
            Self::KaiTi => "KaiTi",
            Self::SimHei => "SimHei",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub enum Color {
    Auto,
    Rgb(u32),
}

impl TryFrom<String> for Color {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self> {
        if value == "auto" {
            return Ok(Self::Auto);
        }
        if let Some(hex) = value.strip_prefix('#') {
            if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                return u32::from_str_radix(hex, 16)
                    .map(Self::Rgb)
                    .map_err(|_| "Invalid RGB");
            }
        }
        Err("Expected auto or #RRGGBB")
    }
}

impl From<Color> for String {
    fn from(value: Color) -> Self {
        match value {
            Color::Auto => "auto".into(),
            Color::Rgb(rgb) => format!("#{rgb:06X}"),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    #[serde(rename = "settings.version", default = "missing_version")]
    pub version: u8,
    #[serde(rename = "input.autoCommitUnique")]
    pub auto_commit_unique: bool,
    #[serde(rename = "input.fifthKey")]
    pub fifth_key: FifthKey,
    #[serde(rename = "input.rememberLanguagePerApp")]
    pub remember_language_per_app: bool,
    #[serde(rename = "punctuation.chinese")]
    pub chinese_punctuation: bool,
    #[serde(rename = "punctuation.asciiDotAfterDigit")]
    pub ascii_dot_after_digit: bool,
    #[serde(rename = "shortcuts.shiftToggle")]
    pub shift_toggle: bool,
    #[serde(rename = "shortcuts.ctrlPeriod")]
    pub ctrl_period: bool,
    #[serde(rename = "candidate.pageSize")]
    pub page_size: u8,
    #[serde(rename = "candidate.orientation")]
    pub orientation: Orientation,
    #[serde(rename = "appearance.fontFamily")]
    pub font_family: FontFamily,
    #[serde(rename = "appearance.fontSize")]
    pub font_size: u8,
    #[serde(rename = "appearance.theme")]
    pub theme: Theme,
    #[serde(rename = "appearance.backgroundColor")]
    pub background: Color,
    #[serde(rename = "appearance.textColor")]
    pub text: Color,
    #[serde(rename = "appearance.highlightColor")]
    pub highlight: Color,
    #[serde(rename = "appearance.borderRadius")]
    pub radius: u8,
    #[serde(rename = "appearance.padding")]
    pub padding: u8,
}

fn missing_version() -> u8 {
    0
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: 2,
            ascii_dot_after_digit: true,
            auto_commit_unique: true,
            fifth_key: FifthKey::Visible,
            shift_toggle: true,
            ctrl_period: true,
            chinese_punctuation: true,
            page_size: 5,
            orientation: Orientation::Horizontal,
            font_family: FontFamily::YaHei,
            font_size: 16,
            theme: Theme::System,
            background: Color::Auto,
            text: Color::Auto,
            highlight: Color::Auto,
            radius: 0,
            padding: 6,
            remember_language_per_app: true,
        }
    }
}

// Keep the v1 wire format separate so mixed files cannot silently lose options.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Legacy {
    version: u8,
    auto_commit_unique: bool,
    fifth_key: FifthKey,
    remember_language_per_app: bool,
    chinese_punctuation: bool,
    ascii_dot_after_digit: bool,
    shift_toggle: bool,
    ctrl_period: bool,
    page_size: u8,
    orientation: Orientation,
}

impl Default for Legacy {
    fn default() -> Self {
        let current = Settings::default();
        Self {
            version: 0,
            auto_commit_unique: current.auto_commit_unique,
            fifth_key: current.fifth_key,
            remember_language_per_app: current.remember_language_per_app,
            chinese_punctuation: current.chinese_punctuation,
            ascii_dot_after_digit: current.ascii_dot_after_digit,
            shift_toggle: current.shift_toggle,
            ctrl_period: current.ctrl_period,
            page_size: current.page_size,
            orientation: current.orientation,
        }
    }
}

impl Legacy {
    fn upgrade(self) -> Result<Settings> {
        if self.version != 1 {
            return Err("Expected legacy version 1");
        }
        Ok(Settings {
            version: 2,
            auto_commit_unique: self.auto_commit_unique,
            fifth_key: self.fifth_key,
            remember_language_per_app: self.remember_language_per_app,
            chinese_punctuation: self.chinese_punctuation,
            ascii_dot_after_digit: self.ascii_dot_after_digit,
            shift_toggle: self.shift_toggle,
            ctrl_period: self.ctrl_period,
            page_size: self.page_size,
            orientation: self.orientation,
            ..Settings::default()
        })
    }
}

impl Settings {
    fn validate(&self) -> Result<()> {
        if self.version != 2 {
            return Err("Expected settings.version 2");
        }
        if !(12..=28).contains(&self.font_size) || self.radius > 16 || self.padding > 16 {
            return Err("Invalid appearance dimensions");
        }
        for color in [self.background, self.text, self.highlight] {
            if matches!(color, Color::Rgb(rgb) if rgb > 0xffffff) {
                return Err("Invalid RGB");
            }
        }
        if !(1..=9).contains(&self.page_size) {
            return Err("Expected candidate.pageSize between 1 and 9");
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
        let settings = match serde_json::from_slice::<Self>(bytes) {
            Ok(current) => current,
            Err(_) => serde_json::from_slice::<Legacy>(bytes)
                .map_err(|_| "Invalid settings JSON")?
                .upgrade()?,
        };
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
        if written.and_then(|_| replace_file(&temp, path)).is_err() {
            let _ = fs::remove_file(temp);
            return Err("Cannot replace settings");
        }
        Ok(())
    }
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

// Only settings writers wait. Never delay keyboard callbacks or retry file creation.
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
        let example = std::str::from_utf8(example).unwrap().replace("\r\n", "\n");
        assert_eq!(defaults.json().unwrap(), example);
        let partial_v2 = br#"{"settings.version":2,"candidate.pageSize":6}"#;
        assert_eq!(Settings::parse(partial_v2).unwrap().page_size, 6);
        assert_eq!(Settings::parse(br#"{"version":1}"#), Ok(defaults));
        let partial = br#"{"version":1,"shift_toggle":false,"orientation":"vertical"}"#;
        let loaded = Settings::parse(partial).unwrap();
        assert!(!loaded.shift_toggle);
        assert_eq!(loaded.orientation, Orientation::Vertical);
        assert_eq!(loaded.page_size, 5);
    }

    #[test]
    fn migrate_all_legacy_fields_and_verify_schema_defaults() {
        let legacy = br#"{
            "version":1,"auto_commit_unique":false,"fifth_key":"first",
            "remember_language_per_app":false,"chinese_punctuation":false,
            "ascii_dot_after_digit":false,"shift_toggle":false,"ctrl_period":false,
            "page_size":7,"orientation":"vertical"
        }"#;
        let current = br#"{
            "settings.version":2,"input.autoCommitUnique":false,"input.fifthKey":"first",
            "input.rememberLanguagePerApp":false,"punctuation.chinese":false,
            "punctuation.asciiDotAfterDigit":false,"shortcuts.shiftToggle":false,
            "shortcuts.ctrlPeriod":false,"candidate.pageSize":7,"candidate.orientation":"vertical"
        }"#;
        let loaded = Settings::parse(legacy).unwrap();
        assert_eq!(Settings::parse(current), Ok(loaded));
        let mut expected: serde_json::Value = serde_json::from_slice(current).unwrap();
        let defaults = serde_json::to_value(Settings::default()).unwrap();
        for (key, value) in defaults.as_object().unwrap() {
            if key.starts_with("appearance.") {
                expected[key] = value.clone();
            }
        }
        assert_eq!(serde_json::to_value(loaded).unwrap(), expected);

        let bytes = include_bytes!("../../../examples/settings.schema.json");
        let schema: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        let props = schema["properties"].as_object().unwrap();
        let defaults = serde_json::to_value(Settings::default()).unwrap();
        assert_eq!(props.len(), defaults.as_object().unwrap().len());
        for (key, spec) in props {
            assert!(key.contains('.'));
            assert_eq!(defaults[key], spec["default"]);
        }
    }

    #[test]
    fn appearance_round_trip_and_bounds() {
        let json = br##"{"settings.version":2,"appearance.fontFamily":"KaiTi",
            "appearance.fontSize":28,"appearance.theme":"dark","appearance.padding":0,
            "appearance.borderRadius":16,"appearance.highlightColor":"#ab12ef"}"##;
        let value = Settings::parse(json).unwrap();
        assert_eq!(value.font_family, FontFamily::KaiTi);
        assert_eq!(value.highlight, Color::Rgb(0xab12ef));
        assert_eq!(Settings::parse(value.json().unwrap().as_bytes()), Ok(value));
        for invalid in [
            r#""fontSize":11"#,
            r#""fontSize":29"#,
            r#""padding":17"#,
            r#""borderRadius":17"#,
            r#""theme":"blue""#,
            r#""fontFamily":"""#,
            r##""textColor":"#12""##,
            r##""backgroundColor":"#zzzzzz""##,
        ] {
            let field = invalid.trim_start_matches('"');
            let json = format!(r#"{{"settings.version":2,"appearance.{field}}}"#);
            assert!(Settings::parse(json.as_bytes()).is_err());
        }
    }

    #[test]
    fn reject_invalid_or_ambiguous_files() {
        for invalid in [
            "{}",
            "[]",
            r#"{"settings.version":1}"#,
            r#"{"settings.version":3}"#,
            r#"{"settings.version":2,"page_size":4}"#,
            r#"{"version":1,"candidate.pageSize":4}"#,
            r#"{"settings.version":2,"candidate":{"pageSize":5}}"#,
            r#"{"settings.version":2,"candidate.pageSize":1,"candidate.pageSize":2}"#,
            r#"{"settings.version":2,"candidate.pageSize":10}"#,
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

    #[cfg(windows)]
    #[test]
    fn transient_windows_replace_errors_have_a_fixed_budget() {
        use std::io::Error;
        let mut errors = [5, 32, 33].into_iter();
        let mut waits = Vec::new();
        replace_with_retry(
            || match errors.next() {
                Some(code) => Err(Error::from_raw_os_error(code)),
                None => Ok(()),
            },
            |delay| waits.push(delay),
        )
        .unwrap();
        assert_eq!(waits, [2, 4, 8]);

        waits.clear();
        let denied = || Err(Error::from_raw_os_error(5));
        let err = replace_with_retry(denied, |delay| waits.push(delay)).unwrap_err();
        assert_eq!(err.raw_os_error(), Some(5));
        assert_eq!(waits, [2, 4, 8, 16, 32]);
        let err = replace_with_retry(
            || Err(Error::from_raw_os_error(3)),
            |_| panic!("unexpected retry"),
        )
        .unwrap_err();
        assert_eq!(err.raw_os_error(), Some(3));
    }

    #[cfg(windows)]
    #[test]
    fn windows_settings_writer_burst_with_reader() {
        let dir = std::env::temp_dir().join(format!("keyink-burst-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        let mut prefs = Settings::default();
        prefs.save(&path).unwrap();
        let running = std::sync::atomic::AtomicBool::new(true);
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let reader = scope.spawn(|| {
                barrier.wait();
                let mut count = 0;
                while running.load(std::sync::atomic::Ordering::Acquire) {
                    if let Ok(bytes) = fs::read(&path) {
                        assert!(Settings::parse(&bytes).is_ok());
                        count += 1;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                count
            });
            barrier.wait();
            let written = (0..1000).try_for_each(|i| {
                prefs.page_size = 1 + (i % 9) as u8;
                prefs.save(&path)
            });
            running.store(false, std::sync::atomic::Ordering::Release);
            written.unwrap();
            assert!(reader.join().unwrap() > 0);
        });
        assert_eq!(Settings::read(&path), Ok(prefs));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn locked_destination_retains_original_and_cleans_staged_file() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("keyink-busy-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.json");
        let original = Settings::default();
        original.save(&path).unwrap();
        let next = Settings {
            page_size: 3,
            ..original
        };
        let lock = File::options()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        assert!(next.save(&path).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        assert_eq!(Settings::read(&path), Ok(original));
        drop(lock);
        next.save(&path).unwrap();
        assert_eq!(Settings::read(&path), Ok(next));
        fs::remove_dir_all(dir).unwrap();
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
