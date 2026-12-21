//! `delve pdf` (10.2c-1): one PDF's pages, text, words and pictures, for
//! people and scripts. The work is the library's (`delve::pdf`, PDFium
//! loaded at run time); this reads the command line and says what it
//! found. Info, text and find only read, so the Navigator may run them;
//! render writes a picture and is refused there, and so are highlights
//! and highlight (10.2e-2a, `highlights.rs`). Built without the `pdf`
//! feature, it says so.

use std::path::{Component, Path, PathBuf};

use delve::files;

use super::Options;

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! pdf_usage {
    () => {
        "  delve pdf FILE [--dir FOLDER]
      One PDF: FILE is a name in the library's files/ folder, or a path
      (with a /) ending in .pdf. Its pages, title, first page's size,
      printed page labels (\"v\", \"101\") and file size. Pages count
      from 1. Reads only.
  delve pdf FILE text --page N [--to M]
      The text of pages N to M, each under a --- page N (p. LABEL) ---
      line. Reads only.
  delve pdf FILE find WORDS... [--limit N] [--json]
      Every place the words are written, page by page: case and accents
      ignored, a hyphen at a line's end joining the word. One line per
      hit (its page, printed label and the words around it), the first N
      (20; 1 to 500), and a total. --json: each hit's page, label and
      boxes (points from the page's top left). Reads only.
  delve pdf FILE render --page N [--width W] OUT.png
      Page N drawn W pixels wide (1200; 16 to 8192) on white, to a PNG.
  delve pdf FILE highlights [--json]
      FILE's highlights (FILE a name in files/), from
      highlights/FILE.md: each one's page, printed label, whether its
      words are found again on that page, and its words (cut at 80),
      then a count of each. --json: one object. Reads only.
  delve pdf FILE highlight --page N WORDS...
      Highlights WORDS on page N: saved as that page's own text, in
      highlights/FILE.md in page order (- p. LABEL (N): words). Refused
      when the words aren't on page N or are already highlighted there.
      Yours only: an agent session may list highlights, never add one.
      PDFium is loaded when a PDF opens: DELVE_PDFIUM (the library file),
      else the one scripts/get-pdfium puts in
      $XDG_DATA_HOME/delve/pdfium/8179/, else the system's.
"
    };
}

/// What `delve pdf FILE` does.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum What {
    /// No word, or `info`.
    #[default]
    Info,
    Text,
    Find,
    Render,
    /// The PDF's highlights, each found again or not.
    Highlights,
    /// Adds a highlight.
    Highlight,
}

/// `delve pdf`'s own flags. The command line keeps them as words
/// (`Options::words`, everything after `pdf` but `--dir`), and `read`
/// makes these from them wherever they're needed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PdfOptions {
    /// As typed: a name in `files/` or a path (`resolve`).
    pub file: String,
    pub what: What,
    /// `--page N` and `--to M`, from 1.
    pub page: Option<usize>,
    pub to: Option<usize>,
    /// `render --width` in pixels.
    pub width: u32,
    /// `find --limit`: how many hits are shown.
    pub limit: usize,
    /// `find`'s words, joined by spaces.
    pub words: String,
    /// `render`'s picture.
    pub out: Option<PathBuf>,
    /// `find --json`.
    pub json: bool,
}

/// True when the command line is `delve pdf …`.
pub fn claims(arguments: &[String]) -> bool {
    arguments.first().is_some_and(|a| a == "pdf")
}

/// Reads the command line: `--dir` into `options`, the rest kept in
/// `options.words` once `read` takes them.
pub fn parse(arguments: &[String], mut options: Options) -> Result<Options, String> {
    options.command = "pdf".into();
    let mut index = 1;
    while index < arguments.len() {
        if arguments[index] == "--dir" {
            index += 1;
            options.dir = PathBuf::from(arguments.get(index).ok_or("pdf: --dir needs a value")?);
            options.dir_explicit = true;
        } else {
            options.words.push(arguments[index].clone());
        }
        index += 1;
    }
    options.json = read(&options.words)?.json;
    Ok(options)
}

/// `delve pdf`'s words (after `pdf`, without `--dir`) as its options,
/// refused in words when they don't make a command.
pub fn read(arguments: &[String]) -> Result<PdfOptions, String> {
    let mut p = PdfOptions { width: 1200, limit: 20, ..PdfOptions::default() };
    let (mut words, mut flags) = (Vec::new(), Vec::new());
    let mut index = 0;
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        let mut value = || {
            index += 1;
            arguments.get(index).cloned().ok_or(format!("pdf: {argument} needs a value"))
        };
        match argument {
            "--json" => flags.push(argument),
            "--page" | "--to" => {
                let n = number(argument, &value()?, 1, usize::MAX, "a page number, 1 or more")?;
                *(if argument == "--page" { &mut p.page } else { &mut p.to }) = Some(n);
                flags.push(argument);
            }
            "--width" => {
                p.width = number(argument, &value()?, 16, 8192, "16 to 8192 pixels")? as u32;
                flags.push(argument);
            }
            "--limit" => {
                p.limit = number(argument, &value()?, 1, 500, "1 to 500 hits")?;
                flags.push(argument);
            }
            _ if argument.starts_with("--") => return Err(format!("pdf: unknown argument '{argument}'")),
            _ => words.push(argument.to_string()),
        }
        index += 1;
    }
    let mut words = words.into_iter();
    p.file = words.next().ok_or("pdf needs a file: delve pdf FILE [text | find | render] (FILE: a name in files/ or a path ending in .pdf)")?;
    let (what, takes): (What, &[&str]) = match words.next().as_deref() {
        None | Some("info") => (What::Info, &[]),
        Some("text") => (What::Text, &["--page", "--to"]),
        Some("find") => (What::Find, &["--limit", "--json"]),
        Some("render") => (What::Render, &["--page", "--width"]),
        Some("highlights") => (What::Highlights, &["--json"]),
        Some("highlight") => (What::Highlight, &["--page"]),
        Some(other) => return Err(format!("pdf: unknown command '{other}' ({COMMANDS})")),
    };
    p.what = what;
    let name = ["info", "text", "find", "render", "highlights", "highlight"][what as usize];
    if let Some(flag) = flags.iter().find(|f| !takes.contains(f)) {
        return Err(format!("pdf {name}: {flag} doesn't go with it"));
    }
    let rest: Vec<String> = words.collect();
    match what {
        What::Info if !rest.is_empty() => return Err(format!("pdf: unknown command '{}' ({COMMANDS})", rest[0])),
        What::Highlights if !rest.is_empty() => return Err(format!("pdf FILE highlights takes no '{}'", rest[0])),
        What::Highlight => {
            p.page.ok_or("pdf FILE highlight needs --page N (pages count from 1)")?;
            p.words = rest.join(" ");
            if p.words.trim().is_empty() {
                return Err("pdf FILE highlight needs the words to highlight, from that page".into());
            }
        }
        What::Find => {
            p.words = rest.join(" ");
            if p.words.trim().is_empty() {
                return Err("pdf FILE find needs words to look for".into());
            }
        }
        What::Text | What::Render => {
            let page = p.page.ok_or(format!("pdf FILE {name} needs --page N (pages count from 1)"))?;
            if p.to.is_some_and(|to| to < page) {
                return Err(format!("pdf: --to comes at or after --page ({page})"));
            }
            if what == What::Text && !rest.is_empty() {
                return Err(format!("pdf FILE text takes no '{}'", rest[0]));
            }
            if what == What::Render {
                match rest.as_slice() {
                    [out] if out.to_lowercase().ends_with(".png") => p.out = Some(PathBuf::from(out)),
                    [] => return Err("pdf FILE render needs OUT.png, where the picture goes".into()),
                    _ => return Err(format!("pdf FILE render takes one OUT.png, not {}", rest.join(" "))),
                }
            }
        }
        What::Info | What::Highlights => {}
    }
    p.json = flags.contains(&"--json");
    Ok(p)
}

/// The words after FILE, for a refusal.
const COMMANDS: &str = "info, text, find, render, highlights or highlight";

/// `flag`'s value as a whole number from `low` to `high`.
fn number(flag: &str, value: &str, low: usize, high: usize, range: &str) -> Result<usize, String> {
    value.parse::<usize>().ok().filter(|n| (low..=high).contains(n)).ok_or(format!("pdf: {flag} takes {range} (not '{value}')"))
}

/// Under `DELVE_READ_ONLY` (the Navigator): info, text and find, never
/// render, which writes a picture, and neither highlights command (it
/// isn't given them).
pub fn read_only_may(read_only: bool, options: &Options) -> Result<(), String> {
    if read_only && options.command == "pdf" {
        match read(&options.words).map(|p| p.what) {
            Ok(What::Render) => return Err("the Navigator only reads the library: 'pdf render' writes a picture and isn't allowed here (pdf FILE, text and find read)".into()),
            Ok(What::Highlights | What::Highlight) => return Err("the Navigator isn't given a PDF's highlights: 'pdf highlights' and 'pdf highlight' aren't allowed here (pdf FILE, text and find read)".into()),
            _ => {}
        }
    }
    Ok(())
}

/// FILE as a path: a name in the library's `files/` (one that's there),
/// or a path with a `/` ending in `.pdf` (no `..` in it).
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
pub fn resolve(dir: &Path, file: &str) -> Result<PathBuf, String> {
    if file.contains(['/', '\\']) {
        let path = Path::new(file);
        if path.components().any(|c| c == Component::ParentDir) {
            return Err(format!("{file}: a path with .. in it isn't taken; give the PDF's full path, or its name in files/"));
        }
        if !file.to_lowercase().ends_with(".pdf") {
            return Err(format!("{file} isn't a .pdf: give a path ending in .pdf, or a name in files/"));
        }
        return Ok(path.to_path_buf());
    }
    if !files::valid_name(file) {
        return Err(format!("'{file}' isn't a name in files/ ({})", files::NAME_RULE));
    }
    let path = files::files_dir(dir).join(file);
    if !path.is_file() {
        return Err(format!("there's no {file} in the library's files/ ({}): delve files lists them; a PDF elsewhere goes by its path", files::files_dir(dir).display()));
    }
    Ok(path)
}

/// Runs it, printing its lines. In an agent session (`DELVE_AGENT_LOG`),
/// `highlight` is refused: it may list a PDF's highlights, never add one.
/// A research run (`DELVE_AGENT`) never gets here: `cli::mod` refuses it
/// every `pdf` command; the check covers it too, in case that changes.
pub fn run(options: &Options) -> Result<bool, String> {
    let set = |key: &str| std::env::var_os(key).is_some_and(|v| !v.is_empty());
    if (set("DELVE_AGENT") || set("DELVE_AGENT_LOG")) && read(&options.words).is_ok_and(|p| p.what == What::Highlight) {
        return Err("'pdf highlight' is yours only: an agent session never adds a highlight (it may list them with pdf FILE highlights)".into());
    }
    let lines = run_in(options)?;
    super::read::say_to(&mut std::io::stdout().lock(), &lines)?;
    Ok(true)
}

/// Built without the `pdf` feature.
#[cfg(not(feature = "pdf"))]
pub fn run_in(_options: &Options) -> Result<Vec<String>, String> {
    Err("PDF support isn't in this build (it was built without the pdf feature)".into())
}

/// The command's lines.
#[cfg(feature = "pdf")]
pub fn run_in(options: &Options) -> Result<Vec<String>, String> {
    let p = read(&options.words)?;
    let marks = matches!(p.what, What::Highlights | What::Highlight);
    if marks && p.file.contains(['/', '\\']) {
        return Err(format!("{}: highlights go with a file in the library's files/, so give its name there (delve files lists them), not a path", p.file));
    }
    let path = resolve(&options.dir, &p.file)?;
    let pdf = delve::pdf::Pdf::open(&path)?;
    match p.what {
        What::Info => shown::info(&pdf, &path),
        What::Text => shown::text(&pdf, p.page.unwrap_or(1), p.to),
        What::Find => shown::find(&pdf, &p.words, p.limit, p.json),
        What::Render => shown::render(&pdf, &p, &path),
        What::Highlights => highlights::list(&pdf, &options.dir, &p.file, p.json),
        What::Highlight => highlights::add(&pdf, &options.dir, &p.file, p.page.unwrap_or(1), &p.words),
    }
}

#[cfg(feature = "pdf")]
mod highlights;
#[cfg(feature = "pdf")]
mod shown;

#[cfg(all(test, feature = "pdf"))]
mod tests;
