//! One-time aggregate check after DICT-01 verification of the pinned file.
use keyink_core::rime::parse;

fn main() -> Result<(), &'static str> {
    let path = std::env::args_os().nth(1).ok_or("missing file")?;
    let bytes = std::fs::read(path).map_err(|_| "read failed")?;
    let rows = parse(&bytes).map_err(|err| {
        eprintln!("line={} kind={:?}", err.line, err.kind);
        "invalid data"
    })?;
    let total = rows.len();
    let missing = rows.iter().filter(|r| r.weight.is_none()).count();
    let stems = rows.iter().filter(|r| r.stem.is_some()).count();
    let decimals = rows
        .iter()
        .filter(|r| r.weight.is_some_and(|w| w.contains('.')))
        .count();
    println!("DICT-02 rows={total} missing={missing} stems={stems} decimals={decimals}");
    if (total, missing, stems, decimals) != (136916, 163, 25, 1) {
        return Err("unexpected counts for pinned Wubi86");
    }
    Ok(())
}
