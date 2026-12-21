//! RIS (`.ris`) records into `SourceRecord`s: `XX  - value` lines, a
//! record from `TY` to `ER`. Takes `\r\n` line ends, a byte-order mark,
//! one or two spaces before the dash, and a line with no tag as more of
//! the line above (a long abstract wrapped).

use super::{first_last, normalize_doi, year_in, SourceRecord};

/// True when `text` reads as RIS: some line is a `TY  - ` tag.
pub fn looks_like(text: &str) -> bool {
    text.lines().any(|l| tag(l.trim_start_matches('\u{feff}')).is_some_and(|(t, _)| t == "TY"))
}

/// Every record in `text` that has a title or an author, in order.
pub fn parse(text: &str) -> Vec<SourceRecord> {
    let text = text.trim_start_matches('\u{feff}');
    let mut records = Vec::new();
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut open = false;
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r').trim_start_matches('\u{feff}');
        match tag(line) {
            Some((name, _)) if name == "ER" => {
                if open {
                    records.extend(record(&fields));
                }
                fields.clear();
                open = false;
            }
            Some((name, value)) => {
                if name == "TY" {
                    if open {
                        records.extend(record(&fields));
                    }
                    fields.clear();
                    open = true;
                }
                if open {
                    fields.push((name, value));
                }
            }
            None if open && !line.trim().is_empty() => {
                if let Some((_, value)) = fields.last_mut() {
                    if !value.is_empty() {
                        value.push(' ');
                    }
                    value.push_str(line.trim());
                }
            }
            None => {}
        }
    }
    if open {
        records.extend(record(&fields));
    }
    records
}

/// A line's tag and value: two capitals or a capital and a digit (or
/// `FILE`, some managers' PDF tag), one or two spaces, a dash, then the
/// value. None for any other line.
fn tag(line: &str) -> Option<(String, String)> {
    if let Some(rest) = line.strip_prefix("FILE") {
        return value_after("FILE", rest);
    }
    let mut chars = line.chars();
    let (a, b) = (chars.next()?, chars.next()?);
    if !a.is_ascii_uppercase() || !(b.is_ascii_uppercase() || b.is_ascii_digit()) {
        return None;
    }
    value_after(&format!("{a}{b}"), &line[2..])
}

/// The value after a tag: `rest` is one or two spaces, a dash, then it.
fn value_after(name: &str, rest: &str) -> Option<(String, String)> {
    let spaces = rest.len() - rest.trim_start_matches(' ').len();
    let after = rest.trim_start_matches(' ').strip_prefix('-')?;
    if !(1..=2).contains(&spaces) || !(after.is_empty() || after.starts_with(' ')) {
        return None;
    }
    Some((name.to_string(), after.trim().to_string()))
}

/// One record's tags as a record; None with neither a title nor an author.
fn record(fields: &[(String, String)]) -> Option<SourceRecord> {
    let first = |names: &[&str]| names.iter().find_map(|n| fields.iter().find(|(t, v)| t == n && !v.is_empty()).map(|(_, v)| v.clone())).unwrap_or_default();
    let all = |names: &[&str]| fields.iter().filter(|(t, v)| names.contains(&t.as_str()) && !v.is_empty()).map(|(_, v)| v.clone()).collect::<Vec<_>>();
    let title = first(&["TI", "T1", "CT", "BT"]);
    let mut authors: Vec<String> = all(&["AU", "A1"]).iter().map(|n| first_last(n)).collect();
    if authors.is_empty() {
        authors = all(&["ED", "A2"]).iter().map(|n| first_last(n)).collect();
    }
    if title.is_empty() && authors.is_empty() {
        return None;
    }
    let format = match first(&["TY"]).to_ascii_uppercase().as_str() {
        "BOOK" | "CHAP" | "EDBOOK" | "EBOOK" | "ECHAP" => "book",
        "JOUR" | "CONF" | "CPAPER" | "THES" | "RPRT" | "EJOUR" => "paper",
        "VIDEO" | "MPCT" => "video",
        "SOUND" | "POD" => "podcast",
        _ => "article",
    };
    let pdf_paths = all(&["L1", "FILE"])
        .into_iter()
        .map(|p| p.strip_prefix("file://").map(str::to_string).unwrap_or(p))
        .filter(|p| p.to_ascii_lowercase().ends_with(".pdf"))
        .collect();
    let isbn = first(&["SN"]);
    Some(SourceRecord {
        title,
        format: format.into(),
        authors,
        year: year_in(&first(&["PY", "Y1", "DA"])),
        doi: normalize_doi(&first(&["DO"])).unwrap_or_default(),
        url: first(&["UR", "L2"]),
        isbn,
        venue: first(&["JO", "JF", "T2", "JA", "J2", "PB"]),
        abstract_text: first(&["AB", "N2"]),
        pdf_paths,
        base: None,
    })
}
