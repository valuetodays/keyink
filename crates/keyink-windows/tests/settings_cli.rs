use std::fs;
use std::process::Command;

#[test]
fn round_trip_across_processes() {
    let dir = std::env::temp_dir().join(format!("keyink-cli-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let run = |args: &[&str], success: bool| {
        let output = Command::new(env!("CARGO_BIN_EXE_keyink-settings"))
            .env("LOCALAPPDATA", &dir)
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.success(), success, "{output:?}");
        output.stdout
    };
    let defaults = run(&["show"], true);
    run(&["export", "backup.json"], true);
    run(&["export", "backup.json"], false);
    let source = dir.join("custom.json");
    fs::write(&source, r#"{"version":1,"page_size":8}"#).unwrap();
    run(&["check", "custom.json"], true);
    assert_eq!(run(&["show"], true), defaults);
    run(&["import", "custom.json"], true);
    let custom = run(&["show"], true);
    assert_ne!(custom, defaults);
    run(&["export", "converted.json"], true);
    let exported = fs::read(dir.join("converted.json")).unwrap();
    let data: serde_json::Value = serde_json::from_slice(&exported).unwrap();
    assert_eq!(data["settings.version"], 2);
    assert_eq!(data["candidate.pageSize"], 8);
    assert!(data.get("page_size").is_none());
    run(&["import", "converted.json"], true);
    assert_eq!(run(&["show"], true), custom);
    fs::write(&source, "{}").unwrap();
    run(&["import", "custom.json"], false);
    assert_eq!(run(&["show"], true), custom);
    run(&["reset"], true);
    assert_eq!(run(&["show"], true), defaults);
    fs::remove_dir_all(dir).unwrap();
}
