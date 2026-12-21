//! BibTeX (`.bib`) entries into `SourceRecord`s. Reads `@type{key, name =
//! value, ...}` (or round brackets), any case; skips `@comment` and
//! `@preamble`; expands `@string` macros. A value is `{...}` (braces
//! nested), `"..."` or a bare word (a number, or a macro's name), joined
//! by `#`. LaTeX in a value is cleaned to plain text (`latex_text`).

use std::collections::HashMap;

use super::{first_last, normalize_doi, year_in, SourceRecord};

/// Every entry in `text` that has a title or an author, in order.
pub fn parse(text: &str) -> Vec<SourceRecord> {
    let chars: Vec<char> = text.chars().collect();
    let mut macros: HashMap<String, String> = HashMap::new();
    let mut records = Vec::new();
    let mut at = 0;
    while let Some(start) = chars[at..].iter().position(|&c| c == '@').map(|i| at + i) {
        let mut i = start + 1;
        let kind: String = take_while(&chars, &mut i, |c| c.is_alphanumeric() || c == '_').to_ascii_lowercase();
        skip_space(&chars, &mut i);
        let close = match chars.get(i) {
            Some('{') => '}',
            Some('(') => ')',
            _ => {
                at = start + 1;
                continue;
            }
        };
        let open = i;
        let end = matching(&chars, open, close).unwrap_or(chars.len());
        let inner: &[char] = &chars[open + 1..end.min(chars.len())];
        match kind.as_str() {
            "comment" | "preamble" | "" => {}
            "string" => {
                for (name, value) in fields(inner, &macros) {
                    macros.insert(name, value);
                }
            }
            _ => {
                let comma = inner.iter().position(|&c| c == ',').unwrap_or(inner.len());
                let body = inner.get(comma + 1..).unwrap_or(&[]);
                let fields: HashMap<String, String> = fields(body, &macros).into_iter().collect();
                if let Some(record) = record(&kind, &fields) {
                    records.push(record);
                }
            }
        }
        at = (end + 1).min(chars.len());
    }
    records
}

/// The `name = value` pairs in an entry's body, names lowercased, values
/// raw (braces and LaTeX kept, macros expanded, `#` parts joined).
fn fields(body: &[char], macros: &HashMap<String, String>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        while i < body.len() && (body[i].is_whitespace() || body[i] == ',') {
            i += 1;
        }
        if i >= body.len() {
            break;
        }
        let name: String = take_while(body, &mut i, |c| c != '=' && c != ',').trim().to_ascii_lowercase();
        if body.get(i) != Some(&'=') {
            continue;
        }
        i += 1;
        let mut value = String::new();
        loop {
            skip_space(body, &mut i);
            match body.get(i) {
                Some('{') => {
                    let end = matching(body, i, '}').unwrap_or(body.len());
                    value.extend(&body[i + 1..end.min(body.len())]);
                    i = end + 1;
                }
                Some('"') => {
                    let end = quote_end(body, i + 1);
                    value.extend(&body[i + 1..end.min(body.len())]);
                    i = end + 1;
                }
                Some(_) => {
                    let word = take_while(body, &mut i, |c| !c.is_whitespace() && c != ',' && c != '#' && c != '}');
                    value.push_str(macros.get(&word.to_ascii_lowercase()).map_or(word.as_str(), String::as_str));
                }
                None => break,
            }
            skip_space(body, &mut i);
            if body.get(i) == Some(&'#') {
                i += 1;
            } else {
                break;
            }
        }
        if !name.is_empty() {
            out.push((name, value));
        }
    }
    out
}

/// One entry as a record; None with neither a title nor an author.
fn record(kind: &str, f: &HashMap<String, String>) -> Option<SourceRecord> {
    let get = |names: &[&str]| names.iter().find_map(|n| f.get(*n).map(|v| latex_text(v)).filter(|v| !v.is_empty())).unwrap_or_default();
    let people = f.get("author").or_else(|| f.get("editor")).map(String::as_str).unwrap_or("");
    let authors: Vec<String> = split_names(people).iter().map(|n| first_last(&latex_text(n))).filter(|n| !n.is_empty()).map(|n| if n == "others" { "et al.".into() } else { n }).collect();
    let title = get(&["title"]);
    if title.is_empty() && authors.is_empty() {
        return None;
    }
    let format = match kind {
        "book" | "inbook" | "incollection" | "booklet" => "book",
        "article" | "inproceedings" | "conference" | "phdthesis" | "mastersthesis" | "thesis" | "techreport" | "report" | "proceedings" => "paper",
        _ => "article",
    };
    let pdf_paths = f.get("file").map(|v| file_paths(v)).unwrap_or_default();
    Some(SourceRecord {
        title,
        format: format.into(),
        authors,
        year: year_in(&get(&["year", "date"])),
        // Raw, like the URL: a DOI's `--` and `~` are its own.
        doi: normalize_doi(&raw(f.get("doi"))).unwrap_or_default(),
        // Raw: a URL's `~` is a tilde, not LaTeX's space.
        url: raw(f.get("url")),
        isbn: get(&["isbn"]),
        venue: get(&["journal", "journaltitle", "booktitle", "publisher", "school", "institution", "howpublished"]),
        abstract_text: get(&["abstract"]),
        pdf_paths,
        base: None,
    })
}

/// A value with only its braces and `\_`, `\%`, `\&` escapes undone, for
/// a URL or DOI, where LaTeX's `--` and `~` mean themselves.
fn raw(value: Option<&String>) -> String {
    value.map(|v| v.replace(['{', '}'], "").replace("\\_", "_").replace("\\%", "%").replace("\\&", "&").trim().to_string()).unwrap_or_default()
}

/// A names field split at each `and` outside braces.
fn split_names(raw: &str) -> Vec<String> {
    let mut names = vec![String::new()];
    let mut depth = 0i32;
    let words: Vec<&str> = raw.split_whitespace().collect();
    for word in words {
        if depth == 0 && word.eq_ignore_ascii_case("and") {
            names.push(String::new());
            continue;
        }
        depth += word.matches('{').count() as i32 - word.matches('}').count() as i32;
        let last = names.last_mut().expect("one name at least");
        if !last.is_empty() {
            last.push(' ');
        }
        last.push_str(word);
    }
    names.into_iter().filter(|n| !n.trim().is_empty()).collect()
}

/// The PDF paths in a `file` field: Zotero's and JabRef's
/// `desc:path:mime` items, split by `;` (with `\:` for a colon in a
/// path), or plain paths.
pub fn file_paths(raw: &str) -> Vec<String> {
    let raw = raw.replace(['{', '}'], "");
    let mut paths = Vec::new();
    for item in raw.split(';').map(str::trim).filter(|i| !i.is_empty()) {
        let parts: Vec<String> = split_unescaped(item, ':');
        let path = if parts.len() >= 3 { parts[1..parts.len() - 1].join(":") } else { item.to_string() };
        let path = path.replace("\\:", ":").replace("\\\\", "\\");
        let path = path.strip_prefix("file://").unwrap_or(&path).trim().to_string();
        if path.to_ascii_lowercase().ends_with(".pdf") {
            paths.push(path);
        }
    }
    paths
}

/// `text` split at each `sep` not escaped by a backslash; escapes kept.
fn split_unescaped(text: &str, sep: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut escaped = false;
    for c in text.chars() {
        if c == sep && !escaped {
            parts.push(String::new());
        } else {
            parts.last_mut().expect("one part at least").push(c);
        }
        escaped = c == '\\' && !escaped;
    }
    parts
}

/// LaTeX as plain text: accents composed (`{\'e}`, `\"o`, `\c{c}`),
/// `\&` and the like as the sign, `--` and `---` as dashes, `~` as a
/// space, other commands dropped (their argument kept), braces gone, runs
/// of space one.
pub fn latex_text(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        match c {
            '{' | '}' => {}
            '~' => out.push(' '),
            '-' if chars.get(i) == Some(&'-') => {
                let three = chars.get(i + 1) == Some(&'-');
                out.push(if three { '—' } else { '–' });
                i += if three { 2 } else { 1 };
            }
            '\\' => match chars.get(i).copied() {
                Some(a) if "'\"`^~=.".contains(a) => {
                    i += 1;
                    let base = accent_base(&chars, &mut i);
                    out.push_str(&compose(a, &base));
                }
                Some(a) if a.is_ascii_alphabetic() => {
                    let name = take_while(&chars, &mut i, |c| c.is_ascii_alphabetic());
                    if let Some(sign) = named(&name) {
                        out.push_str(sign);
                        skip_one_space(&chars, &mut i);
                    } else if name.len() == 1 && "cvuHrk".contains(name.as_str()) {
                        skip_one_space(&chars, &mut i);
                        let base = accent_base(&chars, &mut i);
                        out.push_str(&compose(name.chars().next().unwrap_or(' '), &base));
                    } else {
                        skip_one_space(&chars, &mut i);
                    }
                }
                Some(sign) => {
                    out.push(sign);
                    i += 1;
                }
                None => {}
            },
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The letter an accent sits on: `e`, `{e}`, `\i` or `{\i}`.
fn accent_base(chars: &[char], i: &mut usize) -> String {
    let braced = chars.get(*i) == Some(&'{');
    if braced {
        *i += 1;
    }
    let mut base = String::new();
    if chars.get(*i) == Some(&'\\') {
        *i += 1;
        let name = take_while(chars, i, |c| c.is_ascii_alphabetic());
        base.push_str(if name == "i" { "i" } else if name == "j" { "j" } else { &name });
    } else if let Some(&c) = chars.get(*i) {
        base.push(c);
        *i += 1;
    }
    if braced {
        while *i < chars.len() && chars[*i] != '}' {
            *i += 1;
        }
        *i += 1;
    }
    base
}

/// An accent on a letter, as one letter when the table has it.
fn compose(accent: char, base: &str) -> String {
    const TABLE: [(char, &str); 12] = [
        ('\'', "aáeéiíoóuúyýcćnńsśzźAÁEÉIÍOÓUÚYÝCĆNŃSŚZŹ"),
        ('"', "aäeëiïoöuüyÿAÄEËIÏOÖUÜ"),
        ('`', "aàeèiìoòuùAÀEÈIÌOÒUÙ"),
        ('^', "aâeêiîoôuûAÂEÊIÎOÔUÛ"),
        ('~', "aãnñoõAÃNÑOÕ"),
        ('=', "aāeēiīoōuūAĀEĒIĪOŌUŪ"),
        ('.', "zżZŻeėEĖ"),
        ('c', "cçCÇsşSŞ"),
        ('v', "cčsšzžrřeěnňCČSŠZŽRŘEĚNŇ"),
        ('u', "gğaăGĞAĂ"),
        ('H', "oőuűOŐUŰ"),
        ('r', "aåAÅuůUŮ"),
    ];
    let mut letters = base.chars();
    let (Some(letter), None) = (letters.next(), letters.next()) else { return base.to_string() };
    TABLE
        .iter()
        .find(|(a, _)| *a == accent)
        .and_then(|(_, pairs)| {
            let pairs: Vec<char> = pairs.chars().collect();
            pairs.chunks(2).find(|p| p[0] == letter).map(|p| p[1].to_string())
        })
        .unwrap_or_else(|| letter.to_string())
}

/// A command that stands for a letter or a sign.
fn named(name: &str) -> Option<&'static str> {
    Some(match name {
        "ss" => "ß",
        "o" => "ø",
        "O" => "Ø",
        "ae" => "æ",
        "AE" => "Æ",
        "oe" => "œ",
        "OE" => "Œ",
        "aa" => "å",
        "AA" => "Å",
        "l" => "ł",
        "L" => "Ł",
        "i" => "i",
        "j" => "j",
        "textendash" => "–",
        "textemdash" => "—",
        _ => return None,
    })
}

fn take_while(chars: &[char], i: &mut usize, keep: impl Fn(char) -> bool) -> String {
    let start = *i;
    while *i < chars.len() && keep(chars[*i]) {
        *i += 1;
    }
    chars[start..*i].iter().collect()
}

fn skip_space(chars: &[char], i: &mut usize) {
    while *i < chars.len() && chars[*i].is_whitespace() {
        *i += 1;
    }
}

fn skip_one_space(chars: &[char], i: &mut usize) {
    if chars.get(*i) == Some(&' ') {
        *i += 1;
    }
}

/// Where the bracket opened at `open` closes (`close` is `}` or `)`),
/// counting nested braces; None when it never does. In a `(` entry a `)`
/// inside a `"..."` value is the value's.
fn matching(chars: &[char], open: usize, close: char) -> Option<usize> {
    let mut depth = 0i32;
    let mut quoted = false;
    for (i, &c) in chars.iter().enumerate().skip(open) {
        match c {
            // Braces count inside quotes too: `{"}` is a quote mark in the value.
            '"' if close == ')' && depth == 1 && chars[i - 1] != '\\' => quoted = !quoted,
            '{' => depth += 1,
            '}' if close == '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            '}' => depth -= 1,
            '(' if close == ')' && i == open => depth += 1,
            ')' if close == ')' && depth == 1 && !quoted => return Some(i),
            _ => {}
        }
    }
    None
}

/// Where a `"` value that starts at `from` ends (braces inside it nest).
fn quote_end(chars: &[char], from: usize) -> usize {
    let mut depth = 0i32;
    for (i, &c) in chars.iter().enumerate().skip(from) {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            '"' if depth <= 0 && (i == 0 || chars[i - 1] != '\\') => return i,
            _ => {}
        }
    }
    chars.len()
}
