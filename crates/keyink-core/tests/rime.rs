use keyink_core::rime::{Error, Kind, parse};

fn source(data: &str) -> String {
    format!("---\ncolumns:\n  - text\n  - code\n  - weight\n  - stem\n...\n{data}")
}

#[test]
fn reads_original_fields_without_normalizing() {
    let raw = format!("\u{feff}{}", source("# note\n\n 甲 \ta\t0003.50\tabcd\n"));
    let crlf = raw.replace('\n', "\r\n");
    let rows = parse(crlf.as_bytes()).unwrap();
    let row = &rows[0];
    assert_eq!(rows.len(), 1);
    assert_eq!(row.line, 10);
    assert_eq!(row.text, " 甲 ");
    assert_eq!(row.code, "a");
    assert_eq!(row.weight, Some("0003.50"));
    assert_eq!(row.stem, Some("abcd"));
    assert_eq!(row.raw, " 甲 \ta\t0003.50\tabcd");
}

#[test]
fn preserves_order_duplicates_and_optional_columns() {
    let raw = source("乙\ta\n乙\ta\t\tab\n丙\tzzxx\t2310000000");
    let rows = parse(raw.as_bytes()).unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].weight, None);
    assert_eq!(rows[1].stem, Some("ab"));
    assert_eq!(rows[2].weight, Some("2310000000"));
}

#[test]
fn checks_weight_range_and_decimal_syntax() {
    assert!(parse(source("甲\ta\t18446744073709551615").as_bytes()).is_ok());
    for weight in ["18446744073709551616", "-1", "1.", ".3", "2.1.0", "NaN"] {
        let raw = source(&format!("甲\ta\t{weight}"));
        assert_eq!(parse(raw.as_bytes()).err().unwrap().kind, Kind::Weight);
    }
}

#[test]
fn malformed_rows_do_not_return_partial_results() {
    let cases = [
        "乙",
        "\ta",
        "乙\t",
        "乙\tAAAA",
        "乙\ta\t1\tabcde",
        "乙\ta\t1\tb\tc",
    ];
    for bad in cases {
        let raw = source(&format!("甲\ta\n# note\n{bad}"));
        let err = parse(raw.as_bytes()).err().unwrap();
        assert_eq!(err.line, 10);
        assert_eq!(err.kind, Kind::Fields);
    }
}

#[test]
fn rejects_wrong_schema_or_empty_table() {
    let wrong = source("甲\ta").replace("code", "stem");
    for raw in ["", "---\n...", "...\n", &wrong] {
        assert_eq!(parse(raw.as_bytes()).err().unwrap().kind, Kind::Header);
    }
    let empty = source("# none");
    assert_eq!(parse(empty.as_bytes()).err().unwrap().kind, Kind::Empty);
}

#[test]
fn invalid_utf8_reports_only_physical_line_and_kind() {
    let mut raw = source("甲\ta\n").into_bytes();
    raw.push(255);
    let expected = Error {
        line: 9,
        kind: Kind::Utf8,
    };
    assert_eq!(parse(&raw).err(), Some(expected));
}
