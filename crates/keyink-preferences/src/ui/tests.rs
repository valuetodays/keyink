use super::*;
use std::fs;

#[test]
fn dialog_round_trip_cancel_reset_and_conflict() {
    let dir = std::env::temp_dir().join(format!("keyink-ui-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("settings.json");
    let mut ui = Editor::open(&path).unwrap();
    assert_eq!(ui.read().unwrap(), Settings::default());
    assert!(ui.dialog.click(UNIQUE));
    assert_eq!(ui.get(UNIQUE), 0);
    ui.set(FIFTH, 2);
    ui.set(REMEMBER, 0);
    for page in 1..=3 {
        ui.set(MENU, page);
        ui.command(MENU).unwrap();
        assert_eq!(ui.get(MENU), page);
    }
    ui.set(CHINESE, 0);
    ui.set(DOT, 0);
    ui.set(SHIFT, 0);
    ui.set(PERIOD, 0);
    ui.set(SIZE, 8);
    ui.set(DIRECTION, 1);
    let expected = Settings {
        auto_commit_unique: false,
        fifth_key: FifthKey::Wait,
        remember_language_per_app: false,
        chinese_punctuation: false,
        ascii_dot_after_digit: false,
        shift_toggle: false,
        ctrl_period: false,
        page_size: 9,
        orientation: Orientation::Vertical,
        ..Settings::default()
    };
    assert_eq!(ui.read().unwrap(), expected);
    assert!(!path.exists());
    assert!(ui.dialog.click(SAVE));
    ui.command(SAVE).unwrap();
    drop(ui);
    assert_eq!(Settings::read(&path).unwrap(), expected);
    let mut ui = Editor::open(&path).unwrap();
    assert_eq!(ui.read().unwrap(), expected);
    assert!(ui.dialog.click(RESET));
    ui.command(RESET).unwrap();
    assert_eq!(ui.read().unwrap(), Settings::default());
    assert!(ui.dialog.click(CANCEL));
    assert!(ui.command(CANCEL).unwrap());
    drop(ui);
    assert_eq!(Settings::read(&path).unwrap(), expected);
    let mut ui = Editor::open(&path).unwrap();
    ui.command(RESET).unwrap();
    ui.command(SAVE).unwrap();
    assert_eq!(Settings::read(&path).unwrap(), Settings::default());
    expected.save(&path).unwrap();
    assert!(ui.command(SAVE).is_err());
    assert_eq!(Settings::read(&path).unwrap(), expected);
    fs::write(&path, b"broken").unwrap();
    assert!(ui.command(SAVE).is_err());
    assert!(Editor::open(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"broken");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn search_reset_and_transfer_preserve_unsaved_changes() {
    let dir = std::env::temp_dir().join(format!("keyink-transfer-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("settings.json");
    let old = dir.join("旧版.json");
    let backup = dir.join("备份.json");
    let mut ui = Editor::open(&path).unwrap();
    fs::write(&old, br#"{"version":1,"page_size":7,"shift_toggle":false}"#).unwrap();
    ui.import(&old).unwrap();
    assert_eq!(ui.read().unwrap().page_size, 7);
    assert!(!ui.read().unwrap().shift_toggle);
    assert!(!path.exists());
    for (query, expected) in [
        ("每页", vec![SIZE]),
        ("CANDIDATE.pageSize", vec![SIZE]),
        ("@modified", vec![SHIFT, SIZE]),
        ("@modified 候选窗", vec![SIZE]),
        ("missing", vec![]),
    ] {
        ui.dialog.text(SEARCH, query);
        ui.command(SEARCH).unwrap();
        assert_eq!(ui.hits, expected);
    }
    ui.dialog.text(SEARCH, "pageSize");
    ui.command(SEARCH).unwrap();
    assert!(ui.dialog.click(ONE + SIZE));
    ui.command(ONE + SIZE).unwrap();
    let draft = ui.read().unwrap();
    assert_eq!(draft.page_size, 5);
    assert!(!draft.shift_toggle);
    ui.command(CLEAR).unwrap();
    assert!(ui.hits.is_empty());
    ui.export(&backup).unwrap();
    assert_eq!(Settings::read(&backup).unwrap(), draft);
    assert!(ui.export(&path).is_err());
    assert!(!path.exists());
    fs::write(&old, b"broken").unwrap();
    assert!(ui.import(&old).is_err());
    assert_eq!(ui.read().unwrap(), draft);
    ui.command(RESET).unwrap();
    assert!(ui.export(&backup).is_err());
    assert_eq!(Settings::read(&backup).unwrap(), draft);
    ui.import(&backup).unwrap();
    ui.command(SAVE).unwrap();
    assert_eq!(Settings::read(&path).unwrap(), draft);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn appearance_preview_updates_without_saving() {
    let dir = std::env::temp_dir().join(format!("keyink-preview-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("settings.json");
    let mut ui = Editor::open(&path).unwrap();
    ui.set(MENU, 4);
    ui.command(MENU).unwrap();
    ui.set(FONT, 2);
    ui.set(POINTS, 16);
    ui.set(THEME, 2);
    ui.set(RADIUS, 12);
    ui.set(PAD, 14);
    ui.set(DIRECTION, 1);
    ui.dialog.text(BG, "#123456");
    ui.dialog.text(FG, "#FFFFFF");
    ui.dialog.text(ACCENT, "#ffeebb");
    ui.command(ACCENT).unwrap();
    assert!(ui.preview.borrow().is_some());
    assert!(!path.exists());
    let draft = ui.read().unwrap();
    assert_eq!(draft.font_size, 28);
    assert_eq!(draft.font_family, FontFamily::KaiTi);
    assert_eq!(draft.theme, Theme::Dark);
    assert_eq!(draft.highlight, Color::Rgb(0xffeebb));
    assert_eq!((draft.radius, draft.padding), (12, 14));
    ui.dialog.text(BG, "#xx");
    assert!(ui.command(SAVE).is_err());
    assert!(!path.exists());
    ui.command(ONE + BG).unwrap();
    assert_eq!(ui.read().unwrap().background, Color::Auto);
    ui.command(SAVE).unwrap();
    drop(ui);
    let ui = Editor::open(&path).unwrap();
    assert_eq!(ui.read().unwrap().text, Color::Rgb(0xffffff));
    fs::remove_dir_all(dir).unwrap();
}
