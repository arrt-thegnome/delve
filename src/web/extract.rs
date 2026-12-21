//! Sorting what a site sent back (`classify`) and pulling the article out
//! of an HTML page as Markdown (`extract`, through `dom_smoothie`).

use dom_smoothie::{Config, Readability, TextMode};

use super::{Kind, WebPage, THIN_WORDS};
use crate::ingest::Fetched;

/// Words a robot check or a bot wall puts in its page, matched without
/// case, and only on a short page (under `THIN_WORDS` words of text), so
/// an article that mentions one is still read:
/// - `just a moment...`: Cloudflare's challenge page title.
/// - `cf-chl`, `cf_chl`: Cloudflare's challenge widget (`cf-chl-widget`)
///   and its scripts and form fields (`_cf_chl_opt`, `__cf_chl_f_tk`).
/// - `challenge-platform/h/`: Cloudflare's challenge script path
///   (`/cdn-cgi/challenge-platform/h/…`). Not the bare folder: its
///   bot-detection script (`…/challenge-platform/scripts/jsd/main.js`)
///   rides on many ordinary pages.
/// - `incapsula incident id`, `_incapsula_resource?cwudnsai`: Imperva
///   (Incapsula)'s block page, its words and its frame. Not the bare
///   `_incapsula_resource`: its bot-detection script
///   (`/_Incapsula_Resource?SWJIYLWA=…`) rides on many ordinary pages.
/// - `captcha-delivery.com`: DataDome's captcha page.
/// - `px-captcha`: HUMAN (PerimeterX)'s block page.
/// - `g-recaptcha`, `h-captcha`: the widget a reCAPTCHA or hCaptcha form
///   draws (its element's class). Not the bare word: their loader scripts
///   (`recaptcha/api.js`, `hcaptcha.com`) ride on many ordinary pages.
/// - `are you a robot`, `verify you are human`: the words such pages ask.
pub const CHALLENGE_MARKERS: [&str; 12] = [
    "just a moment...",
    "cf-chl",
    "cf_chl",
    "challenge-platform/h/",
    "incapsula incident id",
    "_incapsula_resource?cwudnsai",
    "captcha-delivery.com",
    "px-captcha",
    "g-recaptcha",
    "h-captcha",
    "are you a robot",
    "verify you are human",
];

/// What came back, decided in this order: dead (404, 410, or another
/// HTTP error but the three below), blocked (403, 429, 503, or a short
/// page with a `CHALLENGE_MARKERS` word), a PDF (by its content type or
/// its first bytes, `%PDF-`), plain text, HTML (by its content type, or
/// with none by its first bytes), anything else. An HTML page is
/// `Article` here; `extract` makes it `Thin` when it has few words.
pub fn classify(fetched: &Fetched) -> Kind {
    let mime = fetched.content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let start: String = String::from_utf8_lossy(&fetched.body[..fetched.body.len().min(512)]).trim_start().to_ascii_lowercase();
    let html = matches!(mime.as_str(), "text/html" | "application/xhtml+xml") || (mime.is_empty() && (start.starts_with("<!doctype html") || start.starts_with("<html")));
    match fetched.status {
        404 | 410 => return Kind::Dead,
        403 | 429 | 503 => return Kind::Blocked,
        status if status >= 400 => return Kind::Dead,
        _ => {}
    }
    if html && challenge(&String::from_utf8_lossy(&fetched.body)) {
        return Kind::Blocked;
    }
    if mime == "application/pdf" || fetched.body.starts_with(b"%PDF-") {
        Kind::Pdf
    } else if mime == "text/plain" {
        Kind::Text
    } else if html {
        Kind::Article
    } else {
        Kind::Other
    }
}

/// True when `html` is short and names a robot check.
fn challenge(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    CHALLENGE_MARKERS.iter().any(|m| lower.contains(m)) && rough_words(&lower) < THIN_WORDS
}

/// Words of an HTML page's text, roughly: tags, scripts and styles out.
fn rough_words(lower: &str) -> usize {
    let mut text = String::new();
    let mut rest = lower;
    while let Some(at) = rest.find('<') {
        text.push_str(&rest[..at]);
        text.push(' ');
        rest = &rest[at..];
        // A script's or a style's text is no page text.
        let skip_to = ["script", "style"].iter().find(|t| rest[1..].starts_with(*t)).map(|t| format!("</{t}"));
        let end = match skip_to {
            Some(close) => rest.find(&close).and_then(|c| rest[c..].find('>').map(|g| c + g)),
            None => rest.find('>'),
        };
        match end {
            Some(end) => rest = &rest[end + 1..],
            None => rest = "",
        }
    }
    text.push_str(rest);
    text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

/// Fills `page` from its HTML: the article as Markdown (links made
/// absolute against `page.final_url`), its title, byline, site and word
/// count, and `Thin` under `THIN_WORDS`. A page the reader finds no
/// article in is `Thin` with no words.
pub fn extract(page: &mut WebPage, html: &str) {
    let config = Config { text_mode: TextMode::Markdown, ..Config::default() };
    let article = Readability::new(html, Some(&page.final_url), Some(config)).and_then(|mut r| r.parse());
    if let Ok(article) = article {
        page.title = one_line(&article.title);
        page.byline = one_line(article.byline.as_deref().unwrap_or(""));
        page.site = one_line(article.site_name.as_deref().unwrap_or(""));
        page.markdown = article.text_content.trim().to_string();
        page.words = markdown_words(&page.markdown);
    }
    if page.words < THIN_WORDS {
        page.kind = Kind::Thin;
    }
}

/// Words in Markdown: link and picture addresses (`](...)`) left out, and
/// only words with a letter or digit in them (no `##`, `>` or `-`).
pub fn markdown_words(markdown: &str) -> usize {
    let mut text = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(at) = rest.find("](") {
        text.push_str(&rest[..at]);
        text.push(' ');
        rest = &rest[at + 2..];
        rest = rest.find(')').map(|end| &rest[end + 1..]).unwrap_or("");
    }
    text.push_str(rest);
    text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

pub(super) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
