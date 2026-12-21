//! A web page read as clean Markdown (step 10.10b-1a, `delve web`): the
//! page's own address fetched through `ingest::Fetcher` (the system `curl`,
//! `ingest::lookup::CurlFetcher`), what came back sorted into a `Kind`, and
//! an article pulled out with `dom_smoothie` (a Readability port). Only
//! `http://` and `https://` links are read, and none while LOCAL is on.
//! An archive.org item reads as its full-text file (`archive.rs`).
//! A read keeps nothing: every one fetches again. `keep.rs` leaves a copy of
//! a read page in `files/` when asked, a web page printed by `print.rs`.

use std::path::Path;

use crate::ingest::{Fetched, Fetcher};

mod archive;
mod extract;
pub mod keep;
mod links;
mod print;

pub use extract::{classify, extract, markdown_words, CHALLENGE_MARKERS};
pub use links::links_in;
pub use print::{ChromiumPrinter, Printer};

/// An HTML page whose article has fewer words than this is `Kind::Thin`:
/// most likely a page built by scripts, which the reader doesn't run.
pub const THIN_WORDS: usize = 100;

/// The most a page may be: 5 MiB.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;

/// What the site sent back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// An HTML page with an article in it.
    Article,
    /// An HTML page with almost no text (under `THIN_WORDS`).
    Thin,
    /// A robot check, a refusal or "too many requests" instead of the page.
    Blocked,
    /// No page here (404, 410), or another HTTP error.
    Dead,
    /// A PDF, not a web page.
    Pdf,
    /// Plain text, shown as it came.
    Text,
    /// Something else (a picture, a download): nothing read.
    Other,
}

/// A page as the reader got it. `markdown` is empty for Blocked, Dead, Pdf
/// and Other.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct WebPage {
    /// The address asked for.
    pub url: String,
    /// The address after redirects.
    pub final_url: String,
    pub status: u16,
    pub kind: Kind,
    pub title: String,
    pub byline: String,
    /// The site's name, as the page gives it (else empty).
    pub site: String,
    /// Words in `markdown` (link addresses and Markdown marks not counted).
    pub words: usize,
    /// The body's size as fetched: 0 for a PDF over `MAX_BYTES`, whose body
    /// isn't (`big_pdf`).
    pub bytes: usize,
    pub content_type: String,
    pub markdown: String,
    /// `markdown` is an archive.org item's full-text file, read in place
    /// of the item's own page (`archive.rs`).
    pub full_text: bool,
}

/// Reads `url`: a web link only, nothing while LOCAL is on (`local`, or
/// `DELVE_LOCAL`), then the fetch, sorted (`classify`) and, for HTML,
/// the article pulled out (`extract`). An archive.org item reads as its
/// full-text file when it has one. A body over `MAX_BYTES` is refused,
/// unless the site says it's a PDF (`big_pdf`).
pub fn read(url: &str, local: bool, fetcher: &dyn Fetcher) -> Result<WebPage, String> {
    let url = url.trim();
    only_web(url)?;
    if local || crate::plugin::is_local_mode() {
        return Err(format!("LOCAL is on (no network): can't read {url} (turn LOCAL off, or open it in your browser)"));
    }
    if let Some(page) = archive::full_text(url, fetcher) {
        return Ok(page);
    }
    let too_big = crate::ingest::lookup::too_big(url, MAX_BYTES as u64);
    match fetcher.fetch_page(url) {
        Ok(fetched) if fetched.body.len() <= MAX_BYTES => Ok(page_of(url, &fetched)),
        Ok(_) => big_pdf(url, fetcher).ok_or(printable(&too_big)),
        Err(e) if e == too_big => big_pdf(url, fetcher).ok_or(printable(&too_big)),
        // curl's error can carry a site's words (a certificate's name).
        Err(e) => Err(printable(&if e.contains(url) { e } else { format!("couldn't read {url}: {e}") })),
    }
}

/// The PDF behind a link whose body is over `MAX_BYTES`, as its headers
/// give it (`bytes` 0: it wasn't read), so it can be kept though not read
/// (`keep::make`). None when they don't say it's a PDF, or don't come.
fn big_pdf(url: &str, fetcher: &dyn Fetcher) -> Option<WebPage> {
    let head = fetcher.fetch_head(url).ok()?;
    let page = page_of(url, &Fetched { body: Vec::new(), ..head });
    (page.kind == Kind::Pdf).then_some(page)
}

/// What `url`'s site answered, as a page: sorted, its words pulled out, and
/// nothing in it a terminal or a pane would act on.
fn page_of(url: &str, fetched: &Fetched) -> WebPage {
    let final_url = if fetched.final_url.is_empty() { url.to_string() } else { fetched.final_url.clone() };
    let mut page = WebPage {
        url: url.to_string(),
        final_url,
        status: fetched.status,
        kind: classify(fetched),
        title: String::new(),
        byline: String::new(),
        site: String::new(),
        words: 0,
        bytes: fetched.body.len(),
        content_type: fetched.content_type.clone(),
        markdown: String::new(),
        full_text: false,
    };
    match page.kind {
        Kind::Article => extract(&mut page, &String::from_utf8_lossy(&fetched.body)),
        Kind::Text => {
            page.markdown = printable(&String::from_utf8_lossy(&fetched.body));
            page.words = page.markdown.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
        }
        _ => {}
    }
    for field in [&mut page.final_url, &mut page.content_type, &mut page.title, &mut page.byline, &mut page.site, &mut page.markdown] {
        *field = printable(field);
    }
    page
}

/// `text` without the control characters a site could send to a terminal
/// or a pane (an ESC sequence can write the clipboard or the window
/// title): C0 controls but tab and newline, DEL, and C1 controls go. A
/// carriage return becomes a line break (`\r\n` one break), and the other
/// whitespace controls (form feed, vertical tab, U+0085) a space, so the
/// text shown splits into the words counted.
fn printable(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter_map(|c| match c {
            '\n' | '\t' => Some(c),
            '\r' => Some('\n'),
            '\x0b' | '\x0c' | '\u{85}' => Some(' '),
            c if c.is_control() || ('\u{80}'..='\u{9f}').contains(&c) => None,
            c => Some(c),
        })
        .collect()
}

/// What `delve web` was given as a link: `raw` itself, or the link of the
/// page `raw` names. A word shaped like a page id (letters, digits, `-`,
/// `_`) that names no page gets the library's not-found words; anything
/// else is taken as a link (and `read` checks it).
pub fn target_link(dir: &Path, raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return Ok(raw.to_string());
    }
    let graph = crate::graph::load(dir);
    match graph.get(raw) {
        Some(page) => {
            let link = page.work.as_ref().map(|w| w.link.trim().to_string()).unwrap_or_default();
            if link.is_empty() {
                return Err(format!("\"{}\" has no link to read (a work's link: line)", page.title));
            }
            Ok(link)
        }
        None if !raw.is_empty() && raw.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') => Err(crate::graph::no_thought(raw)),
        None => Ok(raw.to_string()),
    }
}

/// Ok for an `http://` or `https://` link; else why not, in the words
/// Ctrl+Shift+W says too (`Scene::work_link`). A link an agent wrote never
/// opens a file or a program.
pub fn only_web(link: &str) -> Result<(), String> {
    if link.starts_with("https://") || link.starts_with("http://") {
        Ok(())
    } else {
        Err(format!("Only web links open from here (http or https), not \"{link}\""))
    }
}

impl WebPage {
    /// One line on what came back when it isn't something to read (Thin,
    /// Blocked, Dead, Pdf, Other); None for an Article or Text.
    pub fn says(&self) -> Option<String> {
        let status = self.status;
        Some(match self.kind {
            Kind::Article | Kind::Text => return None,
            Kind::Thin => format!("the reader found almost nothing here ({} words): the site may build its text with scripts, so open it in your browser", self.words),
            Kind::Blocked if status == 429 => "the site says too many requests: try again later".into(),
            Kind::Blocked if status == 503 => "the site sent a robot check or is busy (HTTP 503): try again later, or open it in your browser".into(),
            Kind::Blocked if status == 403 => "the site sent a robot check or refused the reader (HTTP 403): open it in your browser".into(),
            Kind::Blocked => "the site sent a robot check, not the page: open it in your browser".into(),
            Kind::Dead if status == 401 => "the site wants a sign-in (HTTP 401): open it in your browser".into(),
            Kind::Dead if status == 402 => "the site wants payment (HTTP 402): open it in your browser".into(),
            Kind::Dead if matches!(status, 404 | 410) => format!("the site has no page here (HTTP {status})"),
            Kind::Dead => format!("the site answered with an error (HTTP {status}), not the page"),
            Kind::Pdf if self.bytes == 0 => "a PDF, not a web page: open it in your browser".into(),
            Kind::Pdf => format!("a PDF ({} bytes), not a web page: open it in your browser", self.bytes),
            Kind::Other => format!("not a page the reader reads ({})", if self.content_type.is_empty() { "no content type" } else { &self.content_type }),
        })
    }

    /// `delve web`'s plain text: `# title`, a `byline · site · N words`
    /// line (empty parts left out), a blank line, the Markdown; or the one
    /// line `says` gives.
    pub fn lines(&self) -> Vec<String> {
        if let Some(said) = self.says() {
            return vec![format!("{}: {said}", self.final_url)];
        }
        let title = if self.title.is_empty() { &self.final_url } else { &self.title };
        let words = format!("{} words", self.words);
        let site = if self.full_text { format!("{} full text", self.site) } else { self.site.clone() };
        let about: Vec<&str> = [self.byline.as_str(), site.as_str(), words.as_str()].into_iter().filter(|p| !p.is_empty()).collect();
        let mut lines = vec![format!("# {title}"), about.join(" · "), String::new()];
        lines.extend(self.markdown.trim_end().lines().map(str::to_string));
        lines
    }
}

#[cfg(test)]
mod archive_tests;
#[cfg(test)]
mod keep_tests;
#[cfg(test)]
mod tests;
