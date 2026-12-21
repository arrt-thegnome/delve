//! `delve ingest FILE.bib|FILE.ris|DOI|ISBN`: citations into `kind: work`
//! pages in the library (`delve::ingest`). User-only: `cli::agent_may`
//! and `cli::read_only_may` refuse it to agents and the Navigator.

use std::path::PathBuf;

use delve::ingest::{self, IngestOptions, IngestReport};

use super::Options;

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! ingest_usage {
    () => {
        "  delve ingest FILE.bib|FILE.ris|DOI|ISBN [--under ID] [--dry-run] [--json] [--dir FOLDER]
      Make a work page (kind: work) for each entry of a BibTeX or RIS
      export, or for one DOI or ISBN looked up at doi.org or Open Library
      (refused under LOCAL; files need no network). Each goes under ID
      (the Home page by default). A PDF an entry names is copied into
      files/ and named on its file: line. A work already in the library
      (same DOI, or same title and year) is skipped, never changed.
      --dry-run says what it would make and writes nothing.
"
    };
}

/// True when the command line is `delve ingest`.
pub fn claims(arguments: &[String]) -> bool {
    arguments.first().is_some_and(|a| a == "ingest")
}

/// Reads the command line into `options` (made by `super::parse`): the
/// target in `words`, `--under` in `id`.
pub fn parse(arguments: &[String], mut options: Options) -> Result<Options, String> {
    options.command = "ingest".into();
    let mut index = 1;
    while index < arguments.len() {
        let value = |at: usize| arguments.get(at + 1).cloned().ok_or(format!("{} needs a value", arguments[at]));
        match arguments[index].as_str() {
            "--json" => options.json = true,
            "--dry-run" => options.dry_run = true,
            "--under" => {
                options.id = Some(value(index)?);
                index += 1;
            }
            "--dir" => {
                options.dir = PathBuf::from(value(index)?);
                options.dir_explicit = true;
                index += 1;
            }
            other if other.starts_with("--") => return Err(format!("ingest: unknown option '{other}'")),
            other if options.words.is_empty() => options.words.push(other.to_string()),
            other => return Err(format!("ingest takes one file, DOI or ISBN at a time ('{other}' is a second)")),
        }
        index += 1;
    }
    if options.words.is_empty() {
        return Err("ingest needs a .bib file, a .ris file, a DOI or an ISBN".into());
    }
    Ok(options)
}

/// Runs it, printing the report (or its JSON). LOCAL is the setting or
/// `DELVE_LOCAL` (the lookup reads that itself).
pub fn run(options: &Options) -> Result<bool, String> {
    let local = crate::settings::read(&crate::settings::settings_file(), &crate::motion::pulse_file()).local;
    let ingest_options = IngestOptions { under: options.id.clone(), dry_run: options.dry_run, local_only: local };
    let report = ingest::ingest(&options.dir, &options.words[0], &ingest_options)?;
    let lines = if options.json { vec![serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?] } else { lines(&report, options.dry_run) };
    super::read::say_to(&mut std::io::stdout().lock(), &lines)?;
    Ok(true)
}

/// The report in words, one line each.
fn lines(report: &IngestReport, dry_run: bool) -> Vec<String> {
    let (made, file) = if dry_run { ("Would make", "would copy") } else { ("Made", "copied") };
    let mut lines = Vec::new();
    for page in &report.created {
        let with = page.file.as_ref().map(|f| format!(" ({file} {f} into files/)")).unwrap_or_default();
        lines.push(format!("{made} {}: \"{}\"{with}", page.id, page.title));
    }
    for page in &report.skipped {
        lines.push(format!("Skipped \"{}\": already in the library as {}", page.title, page.id));
    }
    for warning in &report.warnings {
        lines.push(format!("Warning: {warning}"));
    }
    let count = |n: usize| if n == 1 { "1 page".to_string() } else { format!("{n} pages") };
    lines.push(format!("{} {}, skipped {}, {} warning(s).", if dry_run { "Would make" } else { "Made" }, count(report.created.len()), count(report.skipped.len()), report.warnings.len()));
    if dry_run {
        lines.push("Nothing was written: run it again without --dry-run.".into());
    }
    lines
}
