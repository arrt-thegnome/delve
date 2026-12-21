//! A PDF's highlights (10.2e-2a): `highlights/<file name>.md` beside
//! `pages/` and `files/`, tracked by git, one plain line per highlight in
//! page order:
//!
//! ```text
//! # Highlights: one-nation-under-blackmail-webb-2022.pdf
//!
//! - p. 101 (113): A sentence from a page printed 101 that is the PDF's 113th.
//! - p. 114: A page with no printed label, or one whose label is its number.
//! ```
//!
//! `p. LABEL` is the page's printed label, `(N)` the PDF's page from 1,
//! left out when there's no label or the label is N. A highlight is found
//! again on page N by its text (`find_on`), so no boxes are saved, and
//! nothing ever goes in the PDF. Indented lines under a highlight (a note,
//! a claim id, later) are kept as written: an add inserts its line and
//! changes no other byte. Scan's warnings for the folder are here too;
//! `files` keeps the file with its PDF through a rename and a trash.

use std::fs;
use std::path::{Path, PathBuf};

use crate::graph::Warning;

/// The folder's name, beside `pages/` and `files/`.
pub const FOLDER: &str = "highlights";

/// What PDFium reads a line-end hyphen as when it joins a broken word.
const WORD_BREAK: char = '\u{2}';

/// The highlights file for the file `pdf` in `files/`: its whole name,
/// extension kept, then `.md`.
pub fn path(dir: &Path, pdf: &str) -> PathBuf {
    dir.join(FOLDER).join(format!("{pdf}.md"))
}

/// The file's first line.
pub fn heading(pdf: &str) -> String {
    format!("# Highlights: {pdf}")
}

/// One highlight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlight {
    /// The PDF's page, from 1.
    pub page: usize,
    /// The printed label, when the line gives one (`p. LABEL (N)`).
    pub label: Option<String>,
    pub quote: String,
    /// The indented lines right under it (a note, a claim id), as written.
    pub kept: Vec<String>,
    /// Its line in the file, from 1.
    pub line: usize,
}

impl Highlight {
    /// "p. 1 (2)", or "p. 3".
    pub fn place(&self) -> String {
        place(self.page, self.label.as_deref())
    }

    /// The margin note under this highlight (`  note: <text>`), if any.
    pub fn note(&self) -> Option<&str> {
        self.kept.iter().find_map(|raw| {
            let text = raw.trim_start().strip_prefix("note: ")?.trim();
            (!text.is_empty()).then_some(text)
        })
    }

    /// The extracted claim id under this highlight (`  claim: <id>`), if any.
    pub fn claim(&self) -> Option<&str> {
        self.kept.iter().find_map(|raw| {
            let text = raw.trim_start().strip_prefix("claim: ")?.trim();
            (!text.is_empty()).then_some(text)
        })
    }

    /// Citation page label: `p. LABEL` when printed label exists, else `p. N`.
    pub fn cite_page(&self) -> String {
        match self.label.as_deref().map(one_line).filter(|l| !l.is_empty()) {
            Some(label) => format!("p. {label}"),
            None => format!("p. {}", self.page),
        }
    }
}

/// A highlights file read: its highlights in file order, and each `- `
/// line it can't read (its number from 1, the line).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Highlights {
    pub list: Vec<Highlight>,
    pub unreadable: Vec<(usize, String)>,
}

/// "p. LABEL (N)", or "p. N" when there's no label or the label is N.
pub fn place(page: usize, label: Option<&str>) -> String {
    match label.map(one_line).filter(|l| !l.is_empty() && *l != page.to_string()) {
        Some(label) => format!("p. {label} ({page})"),
        None => format!("p. {page}"),
    }
}

/// A highlight's line: `- p. LABEL (N): quote`, all on one line.
pub fn line(page: usize, label: Option<&str>, quote: &str) -> String {
    format!("- {}: {}", place(page, label), one_line(quote))
}

/// Each whitespace run one space, trimmed.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads a highlights file's text. The heading, blank lines and prose are
/// skipped; an indented line belongs to the highlight right above it; a
/// `- ` line that is neither `- p. LABEL (N): QUOTE` nor `- p. N: QUOTE`
/// (N from 1, a quote) is unreadable.
pub fn parse(text: &str) -> Highlights {
    let mut out = Highlights::default();
    let mut under = false;
    for (i, raw) in text.lines().enumerate() {
        if raw.starts_with([' ', '\t']) && !raw.trim().is_empty() {
            if let (true, Some(last)) = (under, out.list.last_mut()) {
                last.kept.push(raw.to_string());
            }
            continue;
        }
        under = false;
        let Some(rest) = raw.strip_prefix("- ") else { continue };
        match read_line(rest) {
            Some((page, label, quote)) => {
                out.list.push(Highlight { page, label, quote, kept: Vec::new(), line: i + 1 });
                under = true;
            }
            None => out.unreadable.push((i + 1, raw.to_string())),
        }
    }
    out
}

/// A highlight's line after its `- `: (page, label, quote), or None.
fn read_line(rest: &str) -> Option<(usize, Option<String>, String)> {
    let number = |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<usize>().ok()).flatten();
    let rest = rest.strip_prefix("p. ")?;
    let (page, label, quote) = match rest.split_once(": ").and_then(|(n, q)| Some((number(n)?, q))) {
        Some((page, quote)) => (page, None, quote),
        // The first "(N): " after a label: a label may hold ": " or brackets.
        None => rest.match_indices("): ").find_map(|(i, _)| {
            let (label, n) = rest[..i].rsplit_once(" (")?;
            let label = label.trim();
            (!label.is_empty()).then_some(())?;
            Some((number(n)?, Some(label.to_string()), &rest[i + 3..]))
        })?,
    };
    let quote = quote.trim();
    (page > 0 && !quote.is_empty()).then(|| (page, label, quote.to_string()))
}

/// The highlights of the file `pdf`; none when it has no highlights file.
pub fn read(dir: &Path, pdf: &str) -> Result<Highlights, String> {
    Ok(text_of(&path(dir, pdf))?.map(|text| parse(&text)).unwrap_or_default())
}

/// A file's text; None when there's no file.
fn text_of(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("can't read {}: {e}", path.display())),
    }
}

/// A page's text as copied (the reader's Ctrl+C and a highlight's quote):
/// a line-end hyphen PDFium marks (U+0002) dropped and its word joined,
/// each line end a space, runs of whitespace one space, trimmed.
pub fn copy_text(raw: &str) -> String {
    let mut out = String::new();
    let mut joining = false;
    for c in raw.chars() {
        match c {
            WORD_BREAK => joining = true,
            '\r' | '\n' if joining => {}
            '\r' | '\n' => out.push(' '),
            c => {
                joining = false;
                out.push(c);
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text of `pdf`'s highlights file with its heading naming `new`, for
/// a rename (`write::rename_file_lines`): every other byte stays.
pub fn renamed(text: &str, old: &str, new: &str) -> String {
    let (head, new_head) = (heading(old), heading(new));
    let mut done = false;
    text.split_inclusive('\n')
        .map(|part| {
            let body = part.trim_end_matches(['\n', '\r']);
            if !done && body == head {
                done = true;
                format!("{new_head}{}", &part[body.len()..])
            } else {
                part.to_string()
            }
        })
        .collect()
}

/// Why `files trash` refuses `pdf`, when it has a highlights file.
pub fn keeps_file(dir: &Path, pdf: &str) -> Option<String> {
    if !path(dir, pdf).is_file() {
        return None;
    }
    let n = read(dir, pdf).map(|h| h.list.len()).unwrap_or(0);
    Some(format!("{pdf} has {n} highlight{} in {FOLDER}/{pdf}.md (a file with highlights stays: remove that file first to trash it)", if n == 1 { "" } else { "s" }))
}

/// Scan's warnings for `highlights/` (`files::check`): a `- ` line it can't
/// read (`highlight-unreadable`, by line number), a highlights file whose
/// PDF isn't in `files/` here (`highlight-file-missing`; `held` is what
/// `files/` holds) and anything else in the folder (`highlight-not-a-file`).
pub fn warnings(dir: &Path, held: &[String]) -> Vec<Warning> {
    let Ok(entries) = fs::read_dir(dir.join(FOLDER)) else { return Vec::new() };
    let mut names: Vec<(String, bool)> = entries.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path().is_file())).collect();
    names.sort();
    let mut out = Vec::new();
    for (name, is_file) in names {
        let shown = format!("{FOLDER}/{name}");
        let Some(pdf) = name.strip_suffix(".md").filter(|pdf| is_file && crate::files::valid_name(pdf)) else {
            out.push(Warning { kind: "highlight-not-a-file", page: shown, other: String::new(), text: format!("not a highlights file: {FOLDER}/ holds NAME.md for a file NAME in files/") });
            continue;
        };
        if !held.iter().any(|h| h == pdf) {
            out.push(Warning { kind: "highlight-file-missing", page: shown.clone(), other: pdf.to_string(), text: "its PDF isn't in files/ on this machine (files don't travel with git: a fresh clone is fine until they sync)".into() });
        }
        let Ok(text) = fs::read_to_string(dir.join(FOLDER).join(&name)) else { continue };
        for (n, line) in parse(&text).unreadable {
            out.push(Warning { kind: "highlight-unreadable", page: shown.clone(), other: format!("line {n}"), text: format!("{line} (a highlight is - p. LABEL (N): QUOTE, or - p. N: QUOTE)") });
        }
    }
    out
}

/// Where `quote` is on a page whose characters are `chars`: its first
/// match there, with `Pdf::find`'s matching (case and accents ignored, any
/// hyphen finds any, straight quotes find curly ones, a line-end hyphen
/// joins its word), as the characters it covers.
#[cfg(feature = "pdf")]
pub fn find_on(chars: &[char], quote: &str) -> Option<std::ops::Range<usize>> {
    crate::pdf::first_match(chars, quote)
}

/// A page as `add` checks a quote against it: what the reader's worker or
/// `Pdf` gives for it.
#[derive(Debug, Clone, Copy)]
pub struct Page<'a> {
    /// From 1.
    pub number: usize,
    /// How many pages the PDF has.
    pub pages: usize,
    /// Its printed label.
    pub label: Option<&'a str>,
    pub chars: &'a [char],
}

/// Adds a highlight of `quote` on `page` to the file `pdf`'s highlights:
/// the page's own words where `quote` is found (`find_on`), as copied
/// (`copy_text`). Its line goes after the last highlight on that page or
/// one before it (and that one's indented lines), else before the first;
/// a new file starts with its heading. Refused, writing nothing: a page
/// out of range, no words, words not on that page, words already
/// highlighted there. The change (undo takes the line away, and the file
/// when the add made it) and the line.
#[cfg(feature = "pdf")]
pub fn add(dir: &Path, pdf: &str, page: &Page, quote: &str) -> Result<(crate::write::Change, String), String> {
    let n = page.number;
    if n == 0 || n > page.pages {
        return Err(format!("there's no page {n} in {pdf}: pages run 1 to {}", page.pages));
    }
    if quote.trim().is_empty() {
        return Err("a highlight needs words from its page".into());
    }
    let not_on = || format!("\"{}\" isn't on page {n} of {pdf}: a highlight is found again on its own page, so give words from that page", one_line(quote));
    let at = find_on(page.chars, quote).ok_or_else(not_on)?;
    let saved = copy_text(&page.chars[at.clone()].iter().collect::<String>());
    // What's saved must find itself again.
    find_on(page.chars, &saved).filter(|again| *again == at).ok_or_else(not_on)?;
    let file = path(dir, pdf);
    let before = text_of(&file)?;
    let had = parse(before.as_deref().unwrap_or(""));
    if let Some(same) = had.list.iter().find(|h| h.page == n && find_on(page.chars, &h.quote).as_ref() == Some(&at)) {
        return Err(format!("\"{saved}\" is already highlighted on page {n} (line {} of {FOLDER}/{pdf}.md)", same.line));
    }
    let line = line(n, page.label, &saved);
    let after = with_line(before.as_deref(), pdf, &had, n, &line);
    let change = crate::write::write_file(&file, before, after, format!("Highlighted {} of {pdf}", place(n, page.label)))?;
    Ok((change, line))
}

/// `before` (None: no file) with `line`, a highlight on `page`, put in
/// page order (`add`); every other byte as it was.
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
fn with_line(before: Option<&str>, pdf: &str, had: &Highlights, page: usize, line: &str) -> String {
    let Some(text) = before.filter(|t| !t.trim().is_empty()) else { return format!("{}\n\n{line}\n", heading(pdf)) };
    let parts: Vec<&str> = text.split_inclusive('\n').collect();
    // Index of the part it goes before (line numbers count from 1).
    let at = match had.list.iter().rev().find(|h| h.page <= page) {
        Some(h) => h.line + h.kept.len(),
        None => had.list.first().map_or(parts.len(), |h| h.line - 1),
    };
    let mut out = String::with_capacity(text.len() + line.len() + 2);
    for (i, part) in parts.iter().enumerate() {
        if i == at {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str(part);
    }
    if at >= parts.len() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        // A file with only its heading gets the blank line a new one has.
        if had.list.is_empty() && parts.last().is_some_and(|l| l.starts_with("# ")) {
            out.push('\n');
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Whether an indented `kept` line is a margin note line (`  note: ...`).
fn is_note_line(raw: &str) -> bool {
    let t = raw.trim();
    t == "note:" || t.starts_with("note: ")
}

/// Sets or clears the margin note (`  note: <text>`) under the highlight on
/// 1-based file `line` of `pdf`'s highlights file. Collapses whitespace to one
/// line, preserves all other bytes and indented `kept` lines, and returns a
/// `Change` so `Ctrl+Z` restores the exact prior file.
pub fn set_note(dir: &Path, pdf: &str, line: usize, note: &str) -> Result<crate::write::Change, String> {
    let file = path(dir, pdf);
    let before = text_of(&file)?.ok_or_else(|| format!("no highlights file for {pdf}"))?;
    let had = parse(&before);
    let h = had.list.iter().find(|h| h.line == line).ok_or_else(|| format!("no highlight on line {line} of {FOLDER}/{pdf}.md"))?;
    let cleaned = one_line(note);
    let parts: Vec<&str> = before.split_inclusive('\n').collect();
    let idx = h.line - 1;
    let kept_end = (idx + 1 + h.kept.len()).min(parts.len());
    let existing = (idx + 1..kept_end).find(|&i| is_note_line(parts[i]));
    if cleaned.is_empty() {
        let Some(note_i) = existing else {
            return Err(format!("no note to clear on {} of {pdf}", h.place()));
        };
        let mut after = String::with_capacity(before.len());
        for (i, part) in parts.iter().enumerate() {
            if i != note_i {
                after.push_str(part);
            }
        }
        return crate::write::write_file(&file, Some(before), after, format!("Cleared note on {} of {pdf}", h.place()));
    }
    let mut after = String::with_capacity(before.len() + cleaned.len() + 12);
    if let Some(note_i) = existing {
        let eol = if parts[note_i].ends_with("\r\n") { "\r\n" } else { "\n" };
        for (i, part) in parts.iter().enumerate() {
            if i == note_i {
                after.push_str(&format!("  note: {cleaned}{eol}"));
            } else {
                after.push_str(part);
            }
        }
    } else {
        for (i, part) in parts.iter().enumerate() {
            after.push_str(part);
            if i == idx {
                if !part.ends_with('\n') {
                    after.push('\n');
                }
                after.push_str(&format!("  note: {cleaned}\n"));
            }
        }
    }
    crate::write::write_file(&file, Some(before), after, format!("Noted {} of {pdf}", h.place()))
}

/// Removes the highlight on 1-based file `line` of `pdf`'s highlights file
/// and all of its indented `kept` lines. Deletes the file when only the
/// `# Highlights:` heading and blank lines remain (undo recreates it).
pub fn remove(dir: &Path, pdf: &str, line: usize) -> Result<crate::write::Change, String> {
    let file = path(dir, pdf);
    let before = text_of(&file)?.ok_or_else(|| format!("no highlights file for {pdf}"))?;
    let had = parse(&before);
    let h = had.list.iter().find(|h| h.line == line).ok_or_else(|| format!("no highlight on line {line} of {FOLDER}/{pdf}.md"))?;
    let parts: Vec<&str> = before.split_inclusive('\n').collect();
    let idx = h.line - 1;
    let kept_end = (idx + 1 + h.kept.len()).min(parts.len());
    let mut remaining = String::with_capacity(before.len());
    for (i, part) in parts.iter().enumerate() {
        if i < idx || i >= kept_end {
            remaining.push_str(part);
        }
    }
    let rem = parse(&remaining);
    let only_heading = rem.list.is_empty() && rem.unreadable.is_empty() && remaining.lines().all(|l| {
        let t = l.trim();
        t.is_empty() || t.starts_with("# Highlights:")
    });
    let after = (!only_heading).then_some(remaining);
    crate::write::change_file(&file, Some(before), after, format!("Removed highlight on {} of {pdf}", h.place()))
}

/// Whether an indented `kept` line is a claim id line (`  claim: ...`).
fn is_claim_line(raw: &str) -> bool {
    let t = raw.trim();
    t == "claim:" || t.starts_with("claim: ")
}

/// Sets or replaces the extracted claim id (`  claim: <id>`) under the
/// highlight on 1-based file `line` of `pdf`'s highlights file. Inserts after
/// the highlight's `kept` lines (after `  note: ...` if present), preserving
/// every other byte and indented line.
pub fn set_claim(dir: &Path, pdf: &str, line: usize, claim_id: &str) -> Result<crate::write::Change, String> {
    let cleaned = one_line(claim_id);
    if cleaned.is_empty() {
        return Err("a claim id can't be empty".into());
    }
    let file = path(dir, pdf);
    let before = text_of(&file)?.ok_or_else(|| format!("no highlights file for {pdf}"))?;
    let had = parse(&before);
    let h = had.list.iter().find(|h| h.line == line).ok_or_else(|| format!("no highlight on line {line} of {FOLDER}/{pdf}.md"))?;
    let parts: Vec<&str> = before.split_inclusive('\n').collect();
    let idx = h.line - 1;
    let kept_end = (idx + 1 + h.kept.len()).min(parts.len());
    let existing = (idx + 1..kept_end).find(|&i| is_claim_line(parts[i]));
    let mut after = String::with_capacity(before.len() + cleaned.len() + 14);
    if let Some(claim_i) = existing {
        let eol = if parts[claim_i].ends_with("\r\n") { "\r\n" } else { "\n" };
        for (i, part) in parts.iter().enumerate() {
            if i == claim_i {
                after.push_str(&format!("  claim: {cleaned}{eol}"));
            } else {
                after.push_str(part);
            }
        }
    } else {
        let insert_after = kept_end - 1;
        for (i, part) in parts.iter().enumerate() {
            after.push_str(part);
            if i == insert_after {
                if !part.ends_with('\n') {
                    after.push('\n');
                }
                after.push_str(&format!("  claim: {cleaned}\n"));
            }
        }
    }
    crate::write::write_file(&file, Some(before), after, format!("Linked claim {cleaned} on {} of {pdf}", h.place()))
}

/// Scans `highlights/*.md` in sorted filename order and returns the first
/// `(pdf_name, Highlight)` whose `claim()` matches `claim_id`.
pub fn find_claim(dir: &Path, claim_id: &str) -> Result<Option<(String, Highlight)>, String> {
    let folder = dir.join(FOLDER);
    let entries = match fs::read_dir(&folder) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("can't read {}: {e}", folder.display())),
    };
    let mut names: Vec<(String, String)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(pdf) = name.strip_suffix(".md").filter(|pdf| entry.path().is_file() && crate::files::valid_name(pdf)) {
            names.push((name.clone(), pdf.to_string()));
        }
    }
    names.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, pdf) in names {
        let text = match text_of(&folder.join(&name))? {
            Some(t) => t,
            None => continue,
        };
        if let Some(h) = parse(&text).list.into_iter().find(|h| h.claim() == Some(claim_id)) {
            return Ok(Some((pdf, h)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
