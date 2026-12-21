//! Citations into `kind: work` pages (`delve ingest`): a BibTeX `.bib` or
//! RIS `.ris` export read offline, or one DOI or ISBN looked up live
//! (doi.org's CSL-JSON, Open Library) through the system `curl`. Every
//! field written is one `FORMAT.md` already has (`title`, `kind: work`,
//! `when`, `format`, `by`, `link`, `file`, `parents`); the venue, ISBN and
//! abstract go in the page's text.
//!
//! The parts: `bibtex.rs` and `ris.rs` (the two export formats, into
//! `SourceRecord`s), `lookup.rs` (the live lookups and the one `curl`
//! call), `write_work.rs` (duplicates, ids, the PDF copy and the page).

use std::path::{Path, PathBuf};

pub mod bibtex;
pub mod lookup;
pub mod ris;
mod write_work;

/// One work as an export or a lookup gives it, before it's a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceRecord {
    pub title: String,
    /// `FORMAT.md`'s word: book, paper, article, video or podcast.
    pub format: String,
    /// "First Last" each.
    pub authors: Vec<String>,
    /// Four digits, or empty.
    pub year: String,
    /// Bare (`10.1038/...`), or empty.
    pub doi: String,
    pub url: String,
    pub isbn: String,
    /// The journal, the proceedings or the publisher.
    pub venue: String,
    pub abstract_text: String,
    /// Local PDF paths as the export wrote them (relative to it, or absolute).
    pub pdf_paths: Vec<String>,
    /// The export's folder, which a relative PDF path is read from (`gather`
    /// sets it, so records from several files can be written together).
    pub base: Option<PathBuf>,
}

/// What `gather` read or looked up, ready for `write_records`.
#[derive(Debug, Clone, Default)]
pub struct Gathered {
    pub records: Vec<SourceRecord>,
    /// The lookup's own warnings (an ISBN's), said before the writes'.
    pub warnings: Vec<String>,
}

/// What `delve ingest` was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    BibFile(PathBuf),
    RisFile(PathBuf),
    /// Normalized: bare, no `doi:` or resolver prefix.
    Doi(String),
    /// Digits only (and a final `X` on an ISBN-10), checksum checked
    /// (`lookup_target`'s isn't yet: the window checks it on Enter).
    Isbn(String),
}

#[derive(Debug, Clone, Default)]
pub struct IngestOptions {
    /// The parent of every page made (None: the library's Home).
    pub under: Option<String>,
    /// Say what would happen; write nothing.
    pub dry_run: bool,
    /// LOCAL is on (Delve's setting): no network lookups.
    pub local_only: bool,
}

/// One page in the report.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    /// The name in `files/` of its PDF (None: no PDF).
    pub file: Option<String>,
}

/// What an ingest made, what it skipped as already there, and what it
/// couldn't do but went on without (a PDF not found, an untitled entry).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct IngestReport {
    pub created: Vec<Entry>,
    pub skipped: Vec<Entry>,
    pub warnings: Vec<String>,
    /// PDFs taken off `files-gone.txt` (a name copied back in). The
    /// command line words them as warnings (`ingest_with`); the window's
    /// sync commits the list with the pages, so it says nothing.
    #[serde(skip)]
    pub unlisted: Vec<String>,
}

/// Gets a URL's body. `lookup::CurlFetcher` is the real one; tests give a
/// fake.
pub trait Fetcher {
    fn fetch_json(&self, url: &str, accept: &str) -> Result<String, String>;
    /// A web page as the site answered it, an HTTP error included
    /// (`delve web`, `crate::web`). Err only when nothing came back.
    fn fetch_page(&self, _url: &str) -> Result<Fetched, String> {
        Err("this fetcher doesn't read web pages".into())
    }
    /// The same, its body written to `out` instead (the answer's `body` is
    /// empty), `max_bytes` at most (`web::keep`). A failed one can leave
    /// part of a file at `out`: the caller takes it away.
    fn fetch_file(&self, _url: &str, _out: &Path, _max_bytes: u64) -> Result<Fetched, String> {
        Err("this fetcher doesn't download files".into())
    }
    /// What `fetch_page` would answer, without the body (its `body` is
    /// empty): the headers alone are asked for (`web::read`).
    fn fetch_head(&self, _url: &str) -> Result<Fetched, String> {
        Err("this fetcher doesn't ask for headers".into())
    }
}

/// What a site answered for a page: the status, its content type, the
/// address after redirects, and the body's bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fetched {
    pub status: u16,
    pub content_type: String,
    pub final_url: String,
    pub body: Vec<u8>,
}

/// Reads what `delve ingest` was given: a `.bib` or `.ris` file (or any
/// existing file, by what's in it), a DOI or an ISBN.
pub fn classify_target(raw: &str) -> Result<Target, String> {
    let raw = raw.trim();
    let path = Path::new(raw);
    let lower = raw.to_ascii_lowercase();
    let named = lower.ends_with(".bib") || lower.ends_with(".ris");
    if path.is_file() {
        let ris = lower.ends_with(".ris") || (!lower.ends_with(".bib") && std::fs::read_to_string(path).is_ok_and(|t| ris::looks_like(&t)));
        return Ok(if ris { Target::RisFile(path.to_path_buf()) } else { Target::BibFile(path.to_path_buf()) });
    }
    if named {
        return Err(format!("there's no file at {raw} (file not found)"));
    }
    if let Some(doi) = normalize_doi(raw) {
        return Ok(Target::Doi(doi));
    }
    let (said_isbn, rest) = match lower.strip_prefix("isbn:").or_else(|| lower.strip_prefix("isbn ")) {
        Some(_) => (true, raw[5..].trim()),
        None => (false, raw),
    };
    let isbn_shaped = !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || matches!(c, '-' | ' ' | 'x' | 'X')) && rest.chars().any(|c| c.is_ascii_digit());
    if said_isbn || isbn_shaped {
        return isbn_digits(rest).map(Target::Isbn);
    }
    Err(format!(
        "'{raw}' isn't something delve ingest takes: give a .bib file, a .ris file, a DOI (10.1234/..., doi:..., or https://doi.org/...) or an ISBN (10 or 13 digits)"
    ))
}

/// What the window's add box offers to look up (offline, no file checks):
/// a DOI (`normalize_doi`), or a query shaped like an ISBN, 10 or 13
/// digits (a final `X` on 10) once `isbn:`/`isbn ` and hyphens and spaces
/// are taken off, whatever its check digit (`isbn_digits` checks it on
/// Enter, so a typo is said rather than the row hidden).
pub fn lookup_target(query: &str) -> Option<Target> {
    let raw = query.trim();
    if let Some(doi) = normalize_doi(raw) {
        return Some(Target::Doi(doi));
    }
    let lower = raw.to_ascii_lowercase();
    let rest = if lower.starts_with("isbn:") || lower.starts_with("isbn ") { raw[5..].trim() } else { raw };
    let digits: String = rest.chars().filter(|c| !matches!(c, '-' | ' ')).map(|c| c.to_ascii_uppercase()).collect();
    let n = digits.len();
    let shaped = matches!(n, 10 | 13) && digits.char_indices().all(|(i, c)| c.is_ascii_digit() || (c == 'X' && n == 10 && i == 9));
    shaped.then_some(Target::Isbn(digits))
}

/// A DOI, bare: `doi:`, `https://doi.org/` and `http://dx.doi.org/` taken
/// off. None when what's left isn't `10.NNNN/suffix`.
pub fn normalize_doi(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let lower = raw.to_ascii_lowercase();
    let prefixes = ["doi:", "https://doi.org/", "http://doi.org/", "https://dx.doi.org/", "http://dx.doi.org/", "doi.org/", "dx.doi.org/"];
    let cut = prefixes.iter().find(|p| lower.starts_with(*p)).map_or(0, |p| p.len());
    let doi = raw[cut..].trim();
    let (prefix, suffix) = doi.split_once('/')?;
    let registrant = prefix.strip_prefix("10.")?;
    let ok = registrant.len() >= 4 && registrant.chars().all(|c| c.is_ascii_digit() || c == '.') && !suffix.trim().is_empty() && !doi.contains(char::is_whitespace);
    ok.then(|| doi.to_string())
}

/// An ISBN's digits (a final `X` kept on an ISBN-10), or why it isn't one:
/// 10 or 13 digits, the check digit right.
pub fn isbn_digits(raw: &str) -> Result<String, String> {
    let digits: String = raw.chars().filter(|c| !matches!(c, '-' | ' ')).map(|c| c.to_ascii_uppercase()).collect();
    let bad_x = digits.char_indices().any(|(i, c)| c == 'X' && !(digits.len() == 10 && i == 9));
    if !digits.chars().all(|c| c.is_ascii_digit() || c == 'X') || bad_x {
        return Err(format!("'{raw}' isn't an ISBN: only digits, hyphens and (last, on an ISBN-10) an X"));
    }
    let value = |c: char| if c == 'X' { 10 } else { c.to_digit(10).unwrap_or(0) };
    let ok = match digits.len() {
        10 => digits.chars().enumerate().map(|(i, c)| (10 - i as u32) * value(c)).sum::<u32>() % 11 == 0,
        13 => digits.chars().enumerate().map(|(i, c)| if i % 2 == 0 { value(c) } else { 3 * value(c) }).sum::<u32>() % 10 == 0,
        n => return Err(format!("'{raw}' isn't an ISBN: an ISBN has 10 or 13 digits, this has {n}")),
    };
    if ok {
        Ok(digits)
    } else {
        Err(format!("'{raw}' isn't an ISBN: its check digit is wrong (a typo?)"))
    }
}

/// `ingest_with` and the real `curl`.
pub fn ingest(dir: &Path, raw: &str, options: &IngestOptions) -> Result<IngestReport, String> {
    ingest_with(dir, raw, options, &lookup::CurlFetcher)
}

/// Ingests `raw` (see `classify_target`) into the library at `dir`. The
/// parent (`options.under`) is checked first, so a wrong one writes
/// nothing; a lookup's network call comes after it and after the LOCAL
/// check; then each record is a new page or, already there, skipped.
pub fn ingest_with(dir: &Path, raw: &str, options: &IngestOptions, fetcher: &dyn Fetcher) -> Result<IngestReport, String> {
    let target = classify_target(raw)?;
    let graph = crate::graph::load(dir);
    write_work::parent(&graph, options.under.as_deref())?;
    let Gathered { records, mut warnings } = gather(&target, options, fetcher)?;
    let (mut report, _) = write_records(dir, &graph, options.under.as_deref(), records, options.dry_run)?;
    warnings.append(&mut report.warnings);
    // A PDF brought back is off the trash list, as `delve files add` does:
    // until it's committed, other machines trash it.
    if !report.unlisted.is_empty() {
        let names = report.unlisted.join(", ");
        warnings.push(format!("Took {names} off the trash list ({})", crate::files::GONE));
        warnings.push(format!("{} changed: commit it with git, or the other machines keep trashing {names}", crate::files::GONE));
    }
    report.warnings = warnings;
    Ok(report)
}

/// The first step of an ingest: a `.bib` or `.ris` file read and parsed
/// (each record knowing its file's folder, for its PDFs), or a DOI or
/// ISBN looked up (refused under LOCAL). Writes nothing.
pub fn gather(target: &Target, options: &IngestOptions, fetcher: &dyn Fetcher) -> Result<Gathered, String> {
    let from_file = |path: &Path, mut records: Vec<SourceRecord>| {
        let base = path.parent().map(Path::to_path_buf);
        for record in &mut records {
            record.base = base.clone();
        }
        Gathered { records, warnings: Vec::new() }
    };
    match target {
        Target::BibFile(path) => {
            let records = bibtex::parse(&read(path)?);
            if records.is_empty() {
                return Err(format!("no entries in {} (a .bib file holds @article{{...}}, @book{{...}} entries)", path.display()));
            }
            Ok(from_file(path, records))
        }
        Target::RisFile(path) => {
            let records = ris::parse(&read(path)?);
            if records.is_empty() {
                return Err(format!("no records in {} (a .ris file holds TY  - ... ER  - records)", path.display()));
            }
            Ok(from_file(path, records))
        }
        Target::Doi(doi) => Ok(Gathered { records: vec![lookup::doi(doi, options, fetcher)?], warnings: Vec::new() }),
        Target::Isbn(isbn) => {
            let (record, warnings) = lookup::isbn(isbn, options, fetcher)?;
            Ok(Gathered { records: vec![record], warnings })
        }
    }
}

/// The second step: a `kind: work` page for each record not already in
/// the library (records earlier in `records` count as there), under
/// `under` (None: the library's Home), with its first PDF copied into
/// `files/`. Every page written, and `files-gone.txt` when a PDF came off
/// it, is one `Change` (None when nothing was written: a dry run, or every
/// work already there); a copied PDF stays when it's undone. A wrong
/// `under` writes nothing.
pub fn write_records(dir: &Path, graph: &crate::graph::Graph, under: Option<&str>, records: Vec<SourceRecord>, dry_run: bool) -> Result<(IngestReport, Option<crate::write::Change>), String> {
    let parent = write_work::parent(graph, under)?;
    let (report, changes) = write_work::write_all(dir, graph, &parent, records, dry_run)?;
    if changes.is_empty() {
        return Ok((report, None));
    }
    let what = match report.created.as_slice() {
        [one] => format!("Added \"{}\"", one.title),
        many => format!("Added {} works", many.len()),
    };
    Ok((report, Some(crate::write::Change::joined(changes, what))))
}

fn read(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// The first four digits in a row (a year), or empty.
pub(crate) fn year_in(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    chars
        .windows(4)
        .enumerate()
        .find(|(i, w)| w.iter().all(char::is_ascii_digit) && !chars.get(i + 4).is_some_and(char::is_ascii_digit) && (*i == 0 || !chars[i - 1].is_ascii_digit()))
        .map(|(_, w)| w.iter().collect())
        .unwrap_or_default()
}

/// "Last, First" as "First Last" ("Last, Jr., First" as "First Last Jr.");
/// a name with no comma stays as it is.
pub(crate) fn first_last(name: &str) -> String {
    let parts: Vec<&str> = name.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
    let joined = match parts.as_slice() {
        [last, first] => format!("{first} {last}"),
        [last, jr, first] => format!("{first} {last} {jr}"),
        _ => parts.join(" "),
    };
    joined.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests;
