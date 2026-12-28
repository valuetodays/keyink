use keyink_dict::{Issue, Package};
use sha2::{Digest, Sha256};

const DATA: &[u8] = "code\ttext\tweight\nabc\t键墨\t42\n".as_bytes();

fn manifest(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    format!(
        r#"format_version = 1
id = "test-tech"
version = "1.2.3"
schema = "wubi86"
source = "synthetic"
license = "Apache-2.0"
entries_sha256 = "{digest:x}"
"#
    )
}

fn failure(data: &[u8]) -> (Issue, usize) {
    let err = Package::parse(manifest(data).as_bytes(), data)
        .err()
        .unwrap();
    (err.issue, err.line)
}

#[test]
fn read_versioned_folder_and_reject_swapped_content() {
    let dir = std::env::temp_dir().join(format!("keyink-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("entries.tsv");
    std::fs::write(dir.join("manifest.toml"), manifest(DATA)).unwrap();
    std::fs::write(&path, DATA).unwrap();
    let pack = Package::read(&dir).unwrap();
    assert_eq!(pack.relative_dir(), std::path::Path::new("test-tech/1.2.3"));
    assert_eq!(pack.entries()[0].weight, 42);
    std::fs::write(&path, "code\ttext\tweight\nabc\t键墨\t43\n").unwrap();
    let err = Package::read(&dir).err().unwrap();
    assert_eq!(err.issue, Issue::Digest);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn reject_unsafe_names_and_incompatible_formats() {
    for (from, to) in [
        ("test-tech", "../escape"),
        ("test-tech", "con"),
        ("test-tech", "AUX"),
        ("1.2.3", "1.2/3"),
        ("1.2.3", "01.2.3"),
        ("wubi86", "other"),
        ("format_version = 1", "format_version = 2"),
        ("source", "unknown"),
    ] {
        let input = manifest(DATA).replace(from, to);
        assert!(Package::parse(input.as_bytes(), DATA).is_err());
    }
}

#[test]
fn preserve_whitespace_report_duplicates_and_deferred_codes() {
    let data =
        "\u{feff}code\ttext\tweight\r\nab\t C++ \t9\r\nab\t C++ \t7\r\nab\t乙\t0\r\n\t键墨\t1";
    let pkg = Package::parse(manifest(data.as_bytes()).as_bytes(), data.as_bytes()).unwrap();
    assert_eq!(pkg.entries()[0].text, " C++ ");
    assert_eq!(pkg.entries()[3].code, None);
    assert_eq!(pkg.entries()[3].line, 5);
    let summary = pkg.summary();
    assert_eq!(summary.duplicates, 1);
    assert_eq!(summary.collisions, 1);
    assert_eq!(summary.pending, 1);
}

#[test]
fn fail_whole_import_with_line_and_no_input_in_error() {
    for row in [
        "z\t甲\t3",
        "a\t甲\t-1",
        "a\t甲\t2\tx",
        "a\t甲\0\t2",
        "a\t \t1",
    ] {
        let text = format!("code\ttext\tweight\na\t乙\t0\n{row}");
        assert_eq!(failure(text.as_bytes()), (Issue::Row, 3));
    }
    assert_eq!(failure(b"code\ttext\tweight\n\xff"), (Issue::Utf8, 2));
    assert_eq!(failure(b"code\ttext\tweight\n"), (Issue::Empty, 2));
    assert_eq!(failure(b"text\tcode\tweight"), (Issue::Header, 1));
}

#[test]
fn enforce_size_and_field_limits() {
    let data = format!("code\ttext\tweight\na\t{}\t1", "甲".repeat(257));
    assert_eq!(failure(data.as_bytes()), (Issue::Row, 2));
    let bytes = vec![0; 8 * 1024 * 1024 + 1];
    let err = Package::parse(manifest(DATA).as_bytes(), &bytes)
        .err()
        .unwrap();
    assert_eq!(err.issue, Issue::Limit);
}
