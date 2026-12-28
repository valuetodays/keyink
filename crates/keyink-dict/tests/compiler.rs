use keyink_core::rime::parse;
use keyink_core::session::Snapshot;
use keyink_dict::Package;
use keyink_dict::compiler::{Base, Choice, Failure, Layer};
use sha2::{Digest, Sha256};
use std::sync::Arc;

fn package(id: &str, rows: &str) -> Package {
    let data = format!("code\ttext\tweight\n{rows}");
    let hash = Sha256::digest(data.as_bytes());
    let manifest = format!(
        "id='{id}'\nversion='1.0.0'\nformat_version=1\nschema='wubi86'\nsource='test'\n\
         license='test'\nentries_sha256='{hash:x}'"
    );
    Package::parse(manifest.as_bytes(), data.as_bytes()).unwrap()
}

fn base() -> Arc<Base> {
    let data = "---\ncolumns:\n - text\n - code\n - weight\n - stem\n...\n\
        甲\ta\t1\txy\n甲\tabcd\n乙\tdef\n丙\tghi\n丁\tjkl\n丁\tmno\n甲乙\txyde";
    Base::new(&parse(data.as_bytes()).unwrap())
}

#[test]
fn preview_tracks_origin_without_guessing() {
    let pkg = package(
        "tech",
        "\t甲乙\t1\n\t甲乙丙\t2\n\t丁乙\t3\n\t甲戊\t4\nab\t甲戊\t5",
    );
    let base = base();
    let preview = base.preview(&pkg);
    assert_eq!(preview[0], Choice::Derived("xyde".into()));
    assert_eq!(preview[1], Choice::Derived("xdgh".into()));
    let alternatives = vec!["jkde".into(), "mnde".into()];
    assert_eq!(preview[2], Choice::Multiple(alternatives));
    assert_eq!(preview[3], Choice::Missing);
    assert_eq!(preview[4], Choice::Explicit("ab".into()));
    let err = base.compile(&[Layer::new(&pkg, 1)]).err().unwrap();
    assert_eq!(err, Failure::Unresolved(4));
}

#[test]
fn stable_priorities_and_source_union() {
    let base = base();
    let a = package("api", "\t甲乙\t1\nxyde\t开发\t2\nxyde\t开发\t9");
    let b = package("build", "xyde\t开发\t2\nxyde\t编译\t3");
    let x = Layer::new(&a, 10);
    let y = Layer::new(&b, 20);
    let active = base.compile(&[x, y]).unwrap();
    let reversed = base.compile(&[y, x]).unwrap();
    assert_eq!(active.lookup("xyde"), ["编译", "开发", "甲乙"]);
    assert_eq!(active.lookup("xyde"), reversed.lookup("xyde"));
    assert_eq!(active.origins("xyde", "开发"), ["api", "build"]);
    assert_eq!(active.origins("xyde", "甲乙"), ["@base", "api"]);
    assert_eq!(active.lookup("a"), ["甲"]);
    assert_eq!(base.compile(&[]).unwrap().lookup("xyde"), ["甲乙"]);
    assert_eq!(base.compile(&[x, x]).err(), Some(Failure::DuplicateId));
}

#[test]
fn equal_priority_breaks_ties_by_id_then_text() {
    let base = base();
    let a = package("api", "a\t甲一\t1\na\t乙\t1");
    let b = package("build", "a\t一\t1");
    let result = base
        .compile(&[Layer::new(&b, 1), Layer::new(&a, 1)])
        .unwrap();
    assert_eq!(result.lookup("a"), ["乙", "甲一", "一", "甲"]);
}

#[test]
fn long_phrases_check_missing_middle_and_use_last_character() {
    let data = "\t甲乙丙甲甲甲甲甲甲甲乙\t1\n\t甲乙丙戊乙\t2\n\t甲\t0";
    let pkg = package("long", data);
    let preview = base().preview(&pkg);
    assert_eq!(preview[0], Choice::Derived("xdgd".into()));
    assert_eq!(preview[1], Choice::Missing);
    assert_eq!(preview[2], Choice::Missing);
}

#[test]
fn snapshot_includes_base_and_new_keys_without_repeating_overrides() {
    let ext = package("tech", "a\t键墨\t2\nb\t新增\t3");
    let active = base().compile(&[Layer::new(&ext, 1)]).unwrap();
    let snapshot = active.snapshot_v1().unwrap();
    let rows: Vec<_> = snapshot.lines().collect();
    assert_eq!(rows[0], "keyink-v1");
    assert_eq!(rows[1], "a\t键墨\t甲");
    assert!(rows.contains(&"b\t新增"));
    assert!(rows.contains(&"xyde\t甲乙"));
    assert_eq!(rows.len(), 9);
}
