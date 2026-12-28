//! Read-only adapter for the pinned Wubi86 column layout, not general YAML.
//! Call off the input thread. Rows borrow the original UTF-8 buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Header,
    Fields,
    Weight,
    Utf8,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    pub line: usize,
    pub kind: Kind,
}

pub struct Row<'a> {
    pub line: usize,
    /// Original body line without its line terminator.
    pub raw: &'a str,
    pub text: &'a str,
    pub code: &'a str,
    pub weight: Option<&'a str>,
    pub stem: Option<&'a str>,
}

fn valid_code(value: &str) -> bool {
    (1..=4).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_lowercase())
}

fn digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

fn valid_weight(value: &str) -> bool {
    let (whole, fraction) = match value.split_once('.') {
        Some((left, right)) => (left, Some(right)),
        None => (value, None),
    };
    digits(whole) && whole.parse::<u64>().is_ok() && fraction.is_none_or(digits)
}

fn entry(line: usize, raw: &str) -> Result<Row<'_>, Error> {
    let mut fields = raw.split('\t');
    let text = fields.next().unwrap_or_default();
    let code = fields.next().unwrap_or_default();
    let weight = fields.next().filter(|s| !s.is_empty());
    let stem = fields.next().filter(|s| !s.is_empty());
    if text.trim().is_empty()
        || text.chars().any(char::is_control)
        || !valid_code(code)
        || stem.is_some_and(|s| !valid_code(s))
        || fields.next().is_some()
    {
        return Err(Error {
            line,
            kind: Kind::Fields,
        });
    }
    if weight.is_some_and(|w| !valid_weight(w)) {
        return Err(Error {
            line,
            kind: Kind::Weight,
        });
    }
    Ok(Row {
        line,
        raw,
        text,
        code,
        weight,
        stem,
    })
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Row<'_>>, Error> {
    let source = std::str::from_utf8(bytes).map_err(|e| Error {
        line: 1 + bytes[..e.valid_up_to()]
            .iter()
            .filter(|&&b| b == b'\n')
            .count(),
        kind: Kind::Utf8,
    })?;
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut lines = source.lines().enumerate().filter(|(_, raw)| {
        let trimmed = raw.trim_start();
        !trimmed.is_empty() && !trimmed.starts_with('#')
    });
    let header = |line| Error {
        line,
        kind: Kind::Header,
    };
    let eof = || source.lines().count() + 1;
    let (start, first) = lines.next().ok_or_else(|| header(eof()))?;
    if first != "---" {
        return Err(header(start + 1));
    }
    let mut columns = false;
    let mut after_columns = false;
    let last = loop {
        let (index, raw) = lines.next().ok_or_else(|| header(eof()))?;
        let last = index + 1;
        match raw {
            "..." if columns => break last,
            "---" | "..." => return Err(header(last)),
            "columns:" if !columns => {
                for expected in ["- text", "- code", "- weight", "- stem"] {
                    let (i, name) = lines.next().ok_or_else(|| header(eof()))?;
                    if name.trim() != expected {
                        return Err(header(i + 1));
                    }
                }
                columns = true;
                after_columns = true;
            }
            _ if raw.trim_start().starts_with("columns:") => return Err(header(last)),
            _ if after_columns && raw.starts_with(' ') => return Err(header(last)),
            _ => after_columns = false,
        }
    };
    let mut rows = Vec::new();
    for (index, raw) in lines {
        rows.push(entry(index + 1, raw)?);
    }
    if rows.is_empty() {
        return Err(Error {
            line: last + 1,
            kind: Kind::Empty,
        });
    }
    Ok(rows)
}
