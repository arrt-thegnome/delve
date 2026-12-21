//! `delve pdf FILE highlights` and `delve pdf FILE highlight` (10.2e-2a):
//! a PDF's highlights listed, each found again on its page or not, and one
//! added. The work is `delve::highlights`; this reads the pages and says
//! what it found.

use std::collections::BTreeMap;
use std::path::Path;

use delve::highlights::{self, Page};
use delve::pdf::Pdf;

/// How many characters of a quote a listing shows.
const CUT: usize = 80;

/// `quote`, cut to `CUT` characters with "…" where it's cut.
fn cut(quote: &str) -> String {
    if quote.chars().count() <= CUT {
        return quote.to_string();
    }
    format!("{}…", quote.chars().take(CUT - 1).collect::<String>().trim_end())
}

/// `highlights/NAME.md`, as the lines name it.
fn file_words(name: &str) -> String {
    format!("{}/{name}.md", highlights::FOLDER)
}

/// A page's characters, as `find_on` takes them.
fn chars_of(pdf: &Pdf, page: usize) -> Result<Vec<char>, String> {
    Ok(pdf.chars(page)?.into_iter().map(|c| c.c).collect())
}

/// `delve pdf FILE highlights [--json]`.
pub fn list(pdf: &Pdf, dir: &Path, name: &str, json: bool) -> Result<Vec<String>, String> {
    let read = highlights::read(dir, name)?;
    let file = file_words(name);
    // Each page read once; a page past the PDF's end finds nothing.
    let mut pages: BTreeMap<usize, Vec<char>> = BTreeMap::new();
    let mut found = Vec::new();
    for h in &read.list {
        if h.page > pdf.pages() {
            found.push(false);
            continue;
        }
        let chars = match pages.entry(h.page) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => e.insert(chars_of(pdf, h.page)?),
        };
        found.push(highlights::find_on(chars, &h.quote).is_some());
    }
    let hits = found.iter().filter(|f| **f).count();
    let missed = found.len() - hits;
    if json {
        let list: Vec<serde_json::Value> = read.list.iter().zip(&found).map(|(h, f)| serde_json::json!({ "page": h.page, "label": h.label, "found": f, "quote": h.quote, "line": h.line })).collect();
        let bad: Vec<serde_json::Value> = read.unreadable.iter().map(|(n, text)| serde_json::json!({ "line": n, "text": text })).collect();
        let value = serde_json::json!({ "file": name, "highlights_file": file, "highlights": list, "found": hits, "not_found": missed, "unreadable": bad });
        return Ok(vec![serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?]);
    }
    if read.list.is_empty() && read.unreadable.is_empty() {
        return Ok(vec![format!("{name} has no highlights yet ({file}; delve pdf {name} highlight --page N WORDS adds one)")]);
    }
    let width = read.list.iter().map(|h| h.place().chars().count()).max().unwrap_or(0);
    let mut out: Vec<String> = read.list.iter().zip(&found).map(|(h, f)| format!("{:<width$}  {:<9}  {}", h.place(), if *f { "found" } else { "not found" }, cut(&h.quote))).collect();
    let n = read.list.len();
    out.push(format!("{n} highlight{}: {hits} found, {missed} not found on {} page ({file})", if n == 1 { "" } else { "s" }, if n == 1 { "its" } else { "their" }));
    let m = read.unreadable.len();
    if m > 0 {
        out.push(format!("{m} line{} in {file} can't be read (delve scan --warnings lists {})", if m == 1 { "" } else { "s" }, if m == 1 { "it" } else { "them" }));
    }
    Ok(out)
}

/// `delve pdf FILE highlight --page N WORDS`.
pub fn add(pdf: &Pdf, dir: &Path, name: &str, page: usize, words: &str) -> Result<Vec<String>, String> {
    let pages = pdf.pages();
    let (label, chars) = if (1..=pages).contains(&page) { (pdf.label(page)?, chars_of(pdf, page)?) } else { (None, Vec::new()) };
    let (_, line) = highlights::add(dir, name, &Page { number: page, pages, label: label.as_deref(), chars: &chars }, words)?;
    let file = file_words(name);
    Ok(vec![format!("Added to {file}: {line}"),format!("{file} changed: commit it with git (Delve commits only what the window and its agents write)")])
}

#[cfg(test)]
mod tests;
