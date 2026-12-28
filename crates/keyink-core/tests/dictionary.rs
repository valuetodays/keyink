use keyink_core::dictionary::{Dictionary, Override};
use keyink_core::rime::parse;
use keyink_core::session::Snapshot;

fn build(data: &str) -> Dictionary {
    let header = "---\ncolumns:\n  - text\n  - code\n  - weight\n  - stem\n...\n";
    let text = format!("{header}{data}");
    Dictionary::compile(&parse(text.as_bytes()).unwrap())
}

#[test]
fn exact_decimal_order_zero_and_missing_are_distinct() {
    let dict = build("甲\ta\n乙\ta\t0\n丙\ta\t450.51\n丁\ta\t450.501\n戊\ta\t2310000000");
    assert_eq!(dict.lookup("a"), ["戊", "丙", "丁", "乙", "甲"]);
}

#[test]
fn equivalent_weights_and_duplicates_have_stable_order() {
    let first = build("甲\taa\t0\n乙\taa\t01.0\n甲\taa\t1.00");
    let other = build("乙\taa\t1\n甲\taa\t1");
    assert_eq!(first.lookup("aa"), ["乙", "甲"]);
    assert_eq!(first.lookup("aa"), other.lookup("aa"));
}

#[test]
fn overrides_are_local_and_disable_without_mutation() {
    let base = build("甲\ta\t9\n乙\ta\t8\n丙\ta\t7\n甲\tb\t1");
    let active = base.with_overrides(&[
        Override::Pin("a", "丙"),
        Override::Pin("a", "乙"),
        Override::Hide("a", "乙"),
        Override::Add("a", "丁"),
        Override::Add("a", "甲"),
        Override::Add("c", "甲"),
    ]);
    assert_eq!(active.lookup("a"), ["丙", "甲", "丁"]);
    assert_eq!(active.lookup("b"), ["甲"]);
    assert_eq!(active.lookup("c"), ["甲"]);
    assert_eq!(base.lookup("a"), ["甲", "乙", "丙"]);
    assert!(base.lookup("c").is_empty());
}

#[test]
fn filters_special_codes_and_invalid_overrides() {
    let base = build("甲\tzz\n乙\ta");
    let active = base.with_overrides(&[
        Override::Pin("a", "无"),
        Override::Add("z", "甲"),
        Override::Add("a", ""),
        Override::Hide("a", "乙"),
    ]);
    assert!(base.lookup("zz").is_empty());
    assert!(active.lookup("z").is_empty());
    assert!(active.lookup("a").is_empty());
    assert_eq!(base.lookup("a"), ["乙"]);
}
