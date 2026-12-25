//! PDFs through PDFium (10.2c-1): a file's pages, their sizes and printed
//! labels, its title, a page drawn to pixels, a page's text and each
//! character's box, and `find` over every page. PDFium itself isn't built
//! or bundled here: `pdfium-render` loads it at run time, found by
//! `locate` (`DELVE_PDFIUM`, then the per-user folder `scripts/get-pdfium`
//! fills, then the system's), once per process. No window code and no
//! `pdfium-render` type in what this hands out: `delve pdf` and the reader
//! use it.
//!
//! Pages are numbered from 1 everywhere, as people count them; boxes are
//! in points (1/72 inch) from the page's top-left corner.

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pdfium_render::prelude::{PdfColor, PdfDocument, PdfDocumentMetadataTagType, PdfPage, PdfPageIndex, PdfRenderConfig, Pdfium, PdfiumError, PdfiumInternalError};

mod find;
pub use find::first_match;

/// The PDFium build this pins (`chromium/8179`, `scripts/get-pdfium`).
pub const VERSION: &str = "8179";

/// What to do when no PDFium is found anywhere.
pub const MISSING: &str = "PDFium isn't installed: run scripts/get-pdfium (about 4 MB, once).";

/// The widths `render` draws, in pixels.
pub const WIDTHS: std::ops::RangeInclusive<u32> = 16..=8192;

/// The tallest picture `render` draws, in pixels: 512 MB of RGBA at the
/// widest, about twice that at the peak while PDFium's own bitmap is
/// copied out.
pub const MAX_HEIGHT: u32 = 16384;

/// A box on a page, in points from the page's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    /// The smallest box holding both.
    fn join(self, other: Rect) -> Rect {
        Rect { left: self.left.min(other.left), top: self.top.min(other.top), right: self.right.max(other.right), bottom: self.bottom.max(other.bottom) }
    }
}

/// One character of a page's text and its box. PDFium adds the spaces and
/// line ends it reads between words and lines; those have no box. A
/// hyphen it takes for a word broken across lines reads U+0002, and a
/// glyph the PDF gives no text for U+FFFD.
#[derive(Debug, Clone, PartialEq)]
pub struct Char {
    pub c: char,
    pub rect: Option<Rect>,
}

/// One place `find` matched: its page, the page's printed label, a box for
/// each line it spans, and the words around it on one line.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub page: usize,
    pub label: Option<String>,
    pub boxes: Vec<Rect>,
    pub context: String,
}

/// A parsed, folded search query for `Pdf::find_page`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FindQuery(Vec<char>);

impl FindQuery {
    /// Parses `words` into a folded query; refuses empty/whitespace-only input.
    pub fn parse(words: &str) -> Result<Self, String> {
        find::query(words).map(Self)
    }
}

/// Maximum outline nesting depth walked by `Pdf::outline`.
const MAX_OUTLINE_DEPTH: usize = 16;
/// Maximum outline items returned by `Pdf::outline` (guards against malformed/cyclic trees).
const MAX_OUTLINE_ITEMS: usize = 2000;
/// Maximum raw bookmark nodes visited (guards against blank-title cycles).
const MAX_OUTLINE_NODES: usize = 8000;

/// One bookmark in a PDF's outline tree (10.2d-2): its trimmed title,
/// 1-based destination page (if resolved), and nesting depth (0 = top level).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineItem {
    pub title: String,
    pub page: Option<usize>,
    pub depth: usize,
}

/// A drawn page: RGBA8, row by row, `width * height * 4` bytes.
#[derive(Debug, Clone)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

/// Where PDFium comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// This library file.
    File(PathBuf),
    /// The system's (its library path).
    System,
}

/// Where `scripts/get-pdfium` puts PDFium under Delve's data folder
/// (`$XDG_DATA_HOME/delve`): `pdfium/8179/`.
pub fn user_folder(data_dir: &Path) -> PathBuf {
    data_dir.join("pdfium").join(VERSION)
}

/// Where PDFium is found, in order: `var` (`DELVE_PDFIUM`, a path to the
/// file; empty counts as unset) when set, refused when no file is there;
/// else the per-user folder under `data_dir`; else the system's, when
/// `system` (which tries to load it) says it loaded; else `MISSING`.
/// `exists` says which files are there.
pub fn locate(var: Option<&OsStr>, data_dir: &Path, exists: &dyn Fn(&Path) -> bool, system: &mut dyn FnMut() -> bool) -> Result<Source, String> {
    let name = Pdfium::pdfium_platform_library_name();
    if let Some(var) = var.filter(|v| !v.is_empty()) {
        let path = PathBuf::from(var);
        if exists(&path) {
            return Ok(Source::File(path));
        }
        return Err(format!("DELVE_PDFIUM names {}, but there's no file there: point it at a {} or unset it", path.display(), name.to_string_lossy()));
    }
    let user = user_folder(data_dir).join(&name);
    if exists(&user) {
        Ok(Source::File(user))
    } else if system() {
        Ok(Source::System)
    } else {
        Err(MISSING.into())
    }
}

/// The library file this process's lookup finds (None: none, or only the
/// system's), for a test or a script to pass on in `DELVE_PDFIUM`.
pub fn installed() -> Option<PathBuf> {
    match locate(std::env::var_os("DELVE_PDFIUM").as_deref(), &data_dir(), &|p| p.is_file(), &mut || false) {
        Ok(Source::File(path)) => Some(path),
        _ => None,
    }
}

/// Delve's data folder, from this process's environment.
fn data_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    crate::config::data_dir_from(std::env::var_os("XDG_DATA_HOME").as_deref(), &home)
}

/// PDFium, loaded on first use and kept for the process (a failure too).
fn pdfium() -> Result<&'static Pdfium, String> {
    static LOADED: OnceLock<Result<Pdfium, String>> = OnceLock::new();
    LOADED.get_or_init(load).as_ref().map_err(String::clone)
}

fn load() -> Result<Pdfium, String> {
    let mut system = None;
    let source = locate(std::env::var_os("DELVE_PDFIUM").as_deref(), &data_dir(), &|p| p.is_file(), &mut || {
        system = Pdfium::bind_to_system_library().ok();
        system.is_some()
    })?;
    let bindings = match source {
        Source::File(path) => Pdfium::bind_to_library(&path).map_err(|e| format!("PDFium at {} didn't load ({}): run scripts/get-pdfium again, or point DELVE_PDFIUM at a working copy", path.display(), error_words(&e)))?,
        Source::System => system.ok_or(MISSING)?,
    };
    Ok(Pdfium::new(bindings))
}

/// An open PDF.
pub struct Pdf {
    doc: PdfDocument<'static>,
    name: String,
}

impl Pdf {
    /// Opens `path`, refusing in words a missing file, one that isn't a
    /// PDF, a damaged one and one locked with a password.
    pub fn open(path: &Path) -> Result<Pdf, String> {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
        let mut head = Vec::new();
        match std::fs::File::open(path) {
            Ok(file) => file.take(1024).read_to_end(&mut head).map_err(|e| format!("can't read {}: {e}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(format!("there's no file at {}", path.display())),
            Err(e) => return Err(format!("can't read {}: {e}", path.display())),
        };
        if !head.windows(5).any(|w| w == b"%PDF-") {
            return Err(format!("{name} isn't a PDF (it doesn't start with %PDF-)"));
        }
        let doc = pdfium()?.load_pdf_from_file(path, None).map_err(|e| refusal(&name, e))?;
        Ok(Pdf { doc, name })
    }

    /// How many pages.
    pub fn pages(&self) -> usize {
        self.doc.pages().len().max(0) as usize
    }

    /// Page `page`'s size in points (width, height), as it's shown.
    pub fn size(&self, page: usize) -> Result<(f32, f32), String> {
        let rect = self.doc.pages().page_size(self.index(page)?).map_err(|e| self.page_error(page, e))?;
        Ok((rect.width().value, rect.height().value))
    }

    /// Page `page`'s printed label ("v", "101"), when the PDF gives one
    /// (an empty one, a cover's, is none).
    pub fn label(&self, page: usize) -> Result<Option<String>, String> {
        Ok(label_of(&self.page(page)?))
    }

    /// The title in its metadata, when it has one.
    pub fn title(&self) -> Option<String> {
        self.doc.metadata().get(PdfDocumentMetadataTagType::Title).map(|t| t.value().trim().to_string()).filter(|t| !t.is_empty())
    }

    /// The PDF's bookmarks outline in pre-order (depth 0 = top level,
    /// 1-based page numbers). Skips blank titles and guards against
    /// malformed or cyclic trees (`MAX_OUTLINE_DEPTH`, `MAX_OUTLINE_ITEMS`).
    pub fn outline(&self) -> Vec<OutlineItem> {
        let mut out = Vec::new();
        let mut visited = 0;
        walk_outline(self.doc.bookmarks().root(), 0, self.pages(), &mut visited, &mut out);
        out
    }

    /// Page `page` drawn `width` pixels wide (16 to 8192) on white paper,
    /// as tall as its shape asks.
    pub fn render(&self, page: usize, width: u32) -> Result<Rgba, String> {
        if !WIDTHS.contains(&width) {
            return Err(format!("a page draws {} to {} pixels wide, not {width}", WIDTHS.start(), WIDTHS.end()));
        }
        let shown = self.page(page)?;
        let (w, h) = (shown.width().value as f64, shown.height().value as f64);
        let tall = (width as f64 * h / w.max(1.0)).round().max(1.0);
        if tall > MAX_HEIGHT as f64 {
            return Err(format!("page {page} drawn {width} px wide would be {tall:.0} px tall, and Delve draws pages at most {MAX_HEIGHT} px tall: use a smaller --width"));
        }
        let height = tall as i32;
        let config = PdfRenderConfig::new().set_fixed_size(width as i32, height).set_clear_color(PdfColor::WHITE).render_form_data(true);
        let bitmap = shown.render_with_config(&config).map_err(|e| self.page_error(page, e))?;
        Ok(Rgba { width, height: height as u32, bytes: bitmap.as_rgba_bytes() })
    }

    /// Page `page`'s text, lines ending in `\n`; a word broken across
    /// lines keeps its hyphen and its line end, as printed, and a glyph
    /// with no text shows as U+FFFD.
    pub fn text(&self, page: usize) -> Result<String, String> {
        let shown = self.page(page)?;
        let text = shown.text().map_err(|e| self.page_error(page, e))?;
        let text: String = text.chars().iter().map(|c| letter(&c)).collect();
        Ok(text.replace("\r\n", "\n").replace('\r', "\n").replace(find::WORD_BREAK, "-\n"))
    }

    /// Page `page`'s characters, each with its box.
    pub fn chars(&self, page: usize) -> Result<Vec<Char>, String> {
        let shown = self.page(page)?;
        let map = Shown::new(&shown);
        let text = shown.text().map_err(|e| self.page_error(page, e))?;
        let chars = text.chars();
        Ok(chars.iter().map(|ch| Char { c: letter(&ch), rect: ch.loose_bounds().ok().and_then(|r| map.rect(r)) }).collect())
    }

    /// Searches one 1-based page for `query` (10.2c-4).
    pub fn find_page(&self, page: usize, query: &FindQuery) -> Result<Vec<Hit>, String> {
        let shown = self.page(page)?;
        let text = shown.text().map_err(|e| self.page_error(page, e))?;
        let chars = text.chars();
        let letters: Vec<char> = chars.iter().map(|c| letter(&c)).collect();
        let found = find::matches(&letters, &query.0);
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let map = Shown::new(&shown);
        let label = label_of(&shown);
        let mut hits = Vec::with_capacity(found.len());
        for one in found {
            let rect = |i: &usize| chars.get(*i).ok().and_then(|c| c.loose_bounds().ok()).and_then(|r| map.rect(r));
            let boxes = one.lines.iter().filter_map(|line| line.iter().filter_map(rect).reduce(Rect::join)).collect();
            hits.push(Hit { page, label: label.clone(), boxes, context: find::context(&letters, one.chars) });
        }
        Ok(hits)
    }

    /// Every place `words` is written, page by page: case and accents
    /// ignored, any run of whitespace one space, and a hyphen at a line's
    /// end joining the word ("black-" then "mail" is "blackmail", "black
    /// mail" or "black-mail").
    pub fn find(&self, words: &str) -> Result<Vec<Hit>, String> {
        let query = FindQuery::parse(words)?;
        let mut hits = Vec::new();
        for page in 1..=self.pages() {
            hits.extend(self.find_page(page, &query)?);
        }
        Ok(hits)
    }

    /// PDFium's index for page `page` (from 1), refused in words when
    /// there's no such page.
    fn index(&self, page: usize) -> Result<PdfPageIndex, String> {
        let pages = self.pages();
        match page {
            0 => Err(format!("there's no page 0 in {}: pages run 1 to {pages}", self.name)),
            _ if page > pages => Err(format!("there's no page {page} in {}: pages run 1 to {pages}", self.name)),
            _ => Ok((page - 1) as PdfPageIndex),
        }
    }

    fn page(&self, page: usize) -> Result<PdfPage<'static>, String> {
        self.doc.pages().get(self.index(page)?).map_err(|e| self.page_error(page, e))
    }

    fn page_error(&self, page: usize, e: PdfiumError) -> String {
        format!("page {page} of {} can't be read ({}): the file may be damaged", self.name, error_words(&e))
    }
}

/// Device pixels per point `Shown` maps through: a sixteenth of a point
/// is as fine as a box needs.
const FINE: f32 = 16.0;

/// A page's boxes as it's shown: PDFium counts from the bottom left of the
/// page's media box, before its crop box and its turn (`/Rotate`); a box
/// here counts in points from the top-left corner of the page as drawn.
/// PDFium's own mapping (`FPDF_PageToDevice`) does it, with the settings
/// `render` draws with, so a box sits on its ink.
struct Shown<'a> {
    page: &'a PdfPage<'static>,
    config: PdfRenderConfig,
    scale: (f32, f32),
}

impl<'a> Shown<'a> {
    fn new(page: &'a PdfPage<'static>) -> Shown<'a> {
        let (w, h) = (page.width().value, page.height().value);
        let (dw, dh) = ((w * FINE).round().max(1.0), (h * FINE).round().max(1.0));
        Shown { page, config: PdfRenderConfig::new().set_fixed_size(dw as i32, dh as i32), scale: (w / dw, h / dh) }
    }

    /// `r` as shown; None for an empty one (a space or line end PDFium
    /// added) or one PDFium can't map.
    fn rect(&self, r: pdfium_render::prelude::PdfRect) -> Option<Rect> {
        let a = self.page.points_to_pixels(r.left(), r.top(), &self.config).ok()?;
        let b = self.page.points_to_pixels(r.right(), r.bottom(), &self.config).ok()?;
        let (sx, sy) = self.scale;
        let rect = Rect { left: a.0.min(b.0) as f32 * sx, top: a.1.min(b.1) as f32 * sy, right: a.0.max(b.0) as f32 * sx, bottom: a.1.max(b.1) as f32 * sy };
        (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
    }
}

/// A character's letter; U+FFFD for a glyph the PDF gives no text for
/// (PDFium reads it as 0: a ligature such as "fi" in a font without a
/// text map).
fn letter(ch: &pdfium_render::prelude::PdfPageTextChar) -> char {
    ch.unicode_char().filter(|&c| c != '\0').unwrap_or('\u{fffd}')
}

/// A page's printed label; an empty or blank one is none.
fn label_of(page: &PdfPage) -> Option<String> {
    page.label().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string)
}

/// Pre-order walk of PDFium's bookmark tree with depth and cycle guards.
fn walk_outline(first: Option<pdfium_render::prelude::PdfBookmark<'_>>, depth: usize, pages: usize, visited: &mut usize, out: &mut Vec<OutlineItem>) {
    if depth > MAX_OUTLINE_DEPTH {
        return;
    }
    let mut cur = first;
    while let Some(bm) = cur {
        if out.len() >= MAX_OUTLINE_ITEMS || *visited >= MAX_OUTLINE_NODES {
            return;
        }
        *visited += 1;
        let title = bm.title().map(|t| t.trim().to_string()).unwrap_or_default();
        if !title.is_empty() {
            let page = bm
                .destination()
                .and_then(|d| d.page_index().ok())
                .or_else(|| bm.action().and_then(|a| a.as_local_destination_action()?.destination().ok()?.page_index().ok()))
                .map(|i| i as usize + 1)
                .filter(|&p| p >= 1 && p <= pages);
            out.push(OutlineItem { title, page, depth });
        }
        if depth < MAX_OUTLINE_DEPTH {
            walk_outline(bm.first_child(), depth + 1, pages, visited, out);
        }
        cur = bm.next_sibling();
    }
}

/// PDFium's error as a few plain words on one line. `pdfium-render`'s own
/// text is its debug form over several lines, so it's never shown.
fn error_words(e: &PdfiumError) -> String {
    let words = match e {
        PdfiumError::PdfiumLibraryInternalError(inner) => match inner {
            PdfiumInternalError::FileError => "the file can't be opened".to_string(),
            PdfiumInternalError::FormatError => "its structure is broken".to_string(),
            PdfiumInternalError::PasswordError => "it needs a password".to_string(),
            PdfiumInternalError::SecurityError => "its lock isn't one PDFium knows".to_string(),
            PdfiumInternalError::PageError => "a page can't be read".to_string(),
            PdfiumInternalError::Unknown => "PDFium gave no reason".to_string(),
        },
        PdfiumError::IoError(e) => e.to_string(),
        PdfiumError::LoadLibraryError(e) => e.to_string(),
        // Any other: its name in words ("PageIndexOutOfBounds" is "page
        // index out of bounds"), without what it holds.
        e => {
            let name = format!("{e:?}");
            let name = name.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or_default();
            let mut words = String::new();
            for c in name.chars() {
                if c.is_ascii_uppercase() && !words.is_empty() {
                    words.push(' ');
                }
                words.push(c.to_ascii_lowercase());
            }
            words.trim_end_matches(" error").to_string()
        }
    };
    let one_line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.is_empty() { "PDFium gave no reason".into() } else { one_line }
}

/// Why `name` didn't open, in words.
fn refusal(name: &str, e: PdfiumError) -> String {
    match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError | PdfiumInternalError::SecurityError) => {
            format!("{name} is locked with a password: Delve doesn't open locked PDFs (save an unlocked copy and open that)")
        }
        PdfiumError::IoError(_) => format!("can't read {name}: {}", error_words(&e)),
        e => format!("{name} is damaged: PDFium can't read it ({}); a fresh copy of the file may open", error_words(&e)),
    }
}

/// Serializes PDFium calls across parallel `--lib` tests: the C library
/// shares one process-wide `Pdfium` instance and races on concurrent
/// damaged-file opens.
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[doc(hidden)]
pub mod fixture;

#[cfg(test)]
mod tests;
