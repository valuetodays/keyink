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
