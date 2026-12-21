//! Records into `kind: work` pages: the parent checked, duplicates
//! skipped (never overwritten), a fresh id, the first local PDF copied
//! into `files/`, and the page written with `FORMAT.md`'s fields only.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::{normalize_doi, year_in, Entry, IngestReport, SourceRecord};
use crate::files::{self, Added};
use crate::graph::{self, Graph};
use crate::write::{self, Change, Doc};

/// The parent every new page goes under: `under`, which must be a page,
/// or the library's Home (None when the library has no Home page at all).
pub(super) fn parent(graph: &Graph, under: Option<&str>) -> Result<Option<String>, String> {
    match under {
        Some(id) if graph.thoughts.contains_key(id) => Ok(Some(id.to_string())),
        Some(id) => Err(format!("there's no page '{id}' to put the works under (--under takes a page id; nothing was written)")),
        None => {
            let home = graph.home_id();
            Ok(graph.thoughts.contains_key(home).then(|| home.to_string()))
        }
    }
}

/// The library's work pages, found by DOI and by title and year.
struct Known {
    by_doi: HashMap<String, String>,
    by_title: HashMap<(String, String), String>,
}

impl Known {
    fn of(graph: &Graph) -> Known {
        let mut known = Known { by_doi: HashMap::new(), by_title: HashMap::new() };
        for t in graph.thoughts.values() {
            let Some(work) = &t.work else { continue };
            known.add(&t.id, &t.title, &year_in(&t.dates), normalize_doi(&work.link).as_deref().unwrap_or(""));
        }
        known
    }

    fn add(&mut self, id: &str, title: &str, year: &str, doi: &str) {
        if !doi.is_empty() {
            self.by_doi.entry(doi.to_lowercase()).or_insert_with(|| id.to_string());
        }
        self.by_title.entry((title_key(title), year.to_string())).or_insert_with(|| id.to_string());
    }

    /// The page this record already is: same DOI (any case), or same
    /// title (case and punctuation aside) and year.
    fn find(&self, title: &str, record: &SourceRecord) -> Option<&String> {
        let by_doi = (!record.doi.is_empty()).then(|| self.by_doi.get(&record.doi.to_lowercase())).flatten();
        by_doi.or_else(|| self.by_title.get(&(title_key(title), record.year.clone())))
    }
}

/// A title to compare: lowercase words, punctuation gone.
fn title_key(title: &str) -> String {
    let plain: String = title.chars().map(|c| if c.is_alphanumeric() { c.to_lowercase().next().unwrap_or(c) } else { ' ' }).collect();
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Makes (or, on a dry run, only names) a page for each record not
/// already in the library, under `parent`, and says each write as a
/// change (the pages, then `files-gone.txt` when a PDF came off it). A
/// page that can't be written undoes the ones before it. Each record's
/// PDF paths are read from its own export's folder (`SourceRecord::base`,
/// set by `gather`), so records from several files write together.
pub(super) fn write_all(dir: &Path, graph: &Graph, parent: &Option<String>, records: Vec<SourceRecord>, dry_run: bool) -> Result<(IngestReport, Vec<Change>), String> {
    let mut changes: Vec<Change> = Vec::new();
    match write_each(dir, graph, parent, records, dry_run, &mut changes) {
        Ok(report) => Ok((report, changes)),
        Err(e) => {
            for change in changes.iter().rev() {
                let _ = change.undo();
            }
            Err(e)
        }
    }
}

fn write_each(dir: &Path, graph: &Graph, parent: &Option<String>, records: Vec<SourceRecord>, dry_run: bool, changes: &mut Vec<Change>) -> Result<IngestReport, String> {
    let mut report = IngestReport::default();
    let mut known = Known::of(graph);
    let mut made: HashSet<String> = HashSet::new();
    let mut listed: Vec<String> = Vec::new();
    for (n, record) in records.into_iter().enumerate() {
        let title = one_line(&record.title);
        if title.is_empty() {
            report.warnings.push(format!("entry {} has no title, so it was left out", n + 1));
            continue;
        }
        if let Some(id) = known.find(&title, &record) {
            let shown = graph.get(id).map_or(title.clone(), |t| t.title.clone());
            report.skipped.push(Entry { id: id.clone(), title: shown, file: None });
            continue;
        }
        let id = fresh_id(dir, graph, &title, &made);
        made.insert(id.clone());
        let file = attach(dir, &title, &record, dry_run, &mut report.warnings);
        if !dry_run {
            let path = graph::pages_dir(dir).join(format!("{id}.md"));
            changes.push(write::write_file(&path, None, render(&record, &title, parent.as_deref(), file.as_deref()), format!("Added \"{title}\""))?);
            listed.extend(file.clone());
        }
        known.add(&id, &title, &record.year, &record.doi);
        report.created.push(Entry { id, title, file });
    }
    // A PDF brought back is off the trash list, as `delve files add` does,
    // and the report says so: until it's committed, other machines trash it.
    let gone = files::gone_names(dir);
    let back: Vec<&str> = listed.iter().map(String::as_str).filter(|n| gone.iter().any(|g| g == n)).collect();
    if let Some(change) = files::unlist(dir, &back)? {
        changes.push(change);
        report.unlisted = back.iter().map(|n| n.to_string()).collect();
    }
    Ok(report)
}

/// A page id from the title, not the library's and not one made earlier
/// in this run (a dry run writes none, so the disk can't say).
/// `new_id`'s numbering from the same slug, counting this run's ids as
/// taken, so a dry run names the ids a real run writes.
fn fresh_id(dir: &Path, graph: &Graph, title: &str, made: &HashSet<String>) -> String {
    let base = write::slug(graph, title);
    let free = |id: &String| !made.contains(id) && !graph.thoughts.contains_key(id) && !graph::pages_dir(dir).join(format!("{id}.md")).exists();
    if free(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(free).unwrap_or(base)
}

/// The first of the record's PDFs that's there, copied into `files/` (on
/// a dry run, the name it would most likely get): its name there. A PDF
/// named but not found, or not copied, is a warning, and no `file:`.
fn attach(dir: &Path, title: &str, record: &SourceRecord, dry_run: bool, warnings: &mut Vec<String>) -> Option<String> {
    let paths: Vec<PathBuf> = record.pdf_paths.iter().map(|p| resolve(p, record.base.as_deref())).collect();
    let Some(found) = paths.iter().find(|p| p.is_file()) else {
        if let Some(first) = record.pdf_paths.first() {
            warnings.push(format!("\"{title}\": its PDF {first} isn't there, so the page has no file: line"));
        }
        return None;
    };
    if dry_run {
        return found.file_name().and_then(|n| files::clean_name(&n.to_string_lossy()));
    }
    match files::add(dir, found) {
        Ok(Added::Copied(name) | Added::AlreadyThere(name)) => Some(name),
        Err(e) => {
            warnings.push(format!("\"{title}\": its PDF wasn't copied ({e}), so the page has no file: line"));
            None
        }
    }
}

/// A PDF path as written: `~/` from home, absolute as it is, otherwise
/// from the export's folder.
fn resolve(path: &str, base: Option<&Path>) -> PathBuf {
    if let (Some(rest), Some(home)) = (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        return PathBuf::from(home).join(rest);
    }
    let p = Path::new(path);
    match base {
        Some(base) if p.is_relative() => base.join(p),
        _ => p.to_path_buf(),
    }
}

/// The page: frontmatter in `FORMAT.md`'s order, then the venue, ISBN
/// and abstract as text.
fn render(record: &SourceRecord, title: &str, parent: Option<&str>, file: Option<&str>) -> String {
    let mut lines = Vec::new();
    let venue = one_line(&record.venue);
    if !venue.is_empty() {
        lines.push(format!("{}: {venue}", if record.format == "book" { "Published by" } else { "Published in" }));
    }
    let isbn = one_line(&record.isbn);
    if !isbn.is_empty() {
        let digits = isbn.chars().filter(|c| c.is_ascii_alphanumeric()).count();
        lines.push(format!("{}: {isbn}", if matches!(digits, 10 | 13) { "ISBN" } else { "ISSN" }));
    }
    let abstract_text = one_line(&record.abstract_text);
    if !abstract_text.is_empty() {
        lines.push(abstract_text);
    }
    // No `[[` in text from outside: it would be a link to a page.
    let body = lines.iter().map(|l| no_double_brackets(l)).collect::<Vec<_>>().join("\n\n");
    let mut doc = Doc { fields: Vec::new(), body: if body.is_empty() { body } else { body + "\n" } };
    doc.set_value("title", Some(title));
    doc.set_value("kind", Some("work"));
    let year = one_line(&record.year);
    if !year.is_empty() {
        doc.set_value("when", Some(&year));
    }
    doc.set_value("format", Some(&record.format));
    let by = record.authors.iter().map(|a| one_line(a)).filter(|a| !a.is_empty()).collect::<Vec<_>>().join(", ");
    if !by.is_empty() {
        doc.set_value("by", Some(&by));
    }
    let link = if record.doi.is_empty() { one_line(&record.url) } else { format!("https://doi.org/{}", record.doi) };
    if !link.is_empty() {
        doc.set_value("link", Some(&link));
    }
    if let Some(file) = file {
        doc.set_value("file", Some(file));
    }
    if let Some(parent) = parent {
        doc.push_item("parents", parent);
    }
    doc.render()
}

/// `text` with a space after every `[` that another `[` follows, so no run
/// of brackets (`[[[x]]]` too) reads as a page link.
fn no_double_brackets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '[' && chars.peek() == Some(&'[') {
            out.push(' ');
        }
    }
    out
}

/// One line, single-spaced.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
