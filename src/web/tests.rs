//! `web::read` on a fake fetcher answering canned `Fetched` values: no
//! test here reaches `CurlFetcher` or the network.

use std::cell::RefCell;

use super::*;
use crate::ingest::{Fetched, Fetcher};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/web");

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{FIXTURES}/{name}")).unwrap()
}

/// Answers every URL with one canned value (or error), keeping each URL asked.
struct Fake {
    answer: Result<Fetched, String>,
    asked: RefCell<Vec<String>>,
}

impl Fake {
    fn new(status: u16, content_type: &str, final_url: &str, body: Vec<u8>) -> Fake {
        Fake { answer: Ok(Fetched { status, content_type: content_type.into(), final_url: final_url.into(), body }), asked: RefCell::new(Vec::new()) }
    }

    fn html(status: u16, body: Vec<u8>) -> Fake {
        Fake::new(status, "text/html; charset=utf-8", "https://harbour.example/history/keepers", body)
    }

    fn failing(error: &str) -> Fake {
        Fake { answer: Err(error.into()), asked: RefCell::new(Vec::new()) }
    }
}

impl Fetcher for Fake {
    fn fetch_json(&self, _url: &str, _accept: &str) -> Result<String, String> {
        panic!("web never asks for JSON")
    }

    fn fetch_page(&self, url: &str) -> Result<Fetched, String> {
        self.asked.borrow_mut().push(url.to_string());
        self.answer.clone()
    }
}

const URL: &str = "https://harbour.example/keepers";

/// An HTML page whose article holds `n` words.
fn words_page(n: usize) -> Vec<u8> {
    let words: Vec<String> = (0..n).map(|i| format!("word{i}")).collect();
    format!("<!DOCTYPE html><html><head><title>Count</title></head><body><article><p>{}</p></article></body></html>", words.join(" ")).into_bytes()
}

/// Case 1: an article, its parts, and none of the nav or footer.
#[test]
fn an_article_is_read_as_markdown() {
    let fake = Fake::html(200, fixture("article.html"));
    let page = read(URL, false, &fake).unwrap();
    assert_eq!(*fake.asked.borrow(), [URL]);
    assert_eq!(page.kind, Kind::Article);
    assert_eq!((page.url.as_str(), page.final_url.as_str(), page.status), (URL, "https://harbour.example/history/keepers", 200));
    assert_eq!(page.title, "How the lighthouse keepers kept time");
    assert_eq!(page.byline, "M. Arden");
    assert_eq!(page.site, "Harbour History Society");
    // The fixture's article has 383 words (its paragraphs, headings and quote).
    assert!(page.words.abs_diff(383) <= 19, "{} words:\n{}", page.words, page.markdown);
    let md = &page.markdown;
    assert!(md.lines().any(|l| l.trim() == "## The noon gun"), "{md}");
    assert!(md.lines().any(|l| l.starts_with("> ") && l.contains("Clock fast eleven seconds")), "{md}");
    assert!(md.contains("[about four seconds](https://harbour.example/notes/sound-delay)"), "{md}");
    for gone in ["Homepage", "Membership", "Giftshop", "Copyright", "Newsletter"] {
        assert!(!md.contains(gone), "{gone} in:\n{md}");
    }
    assert_eq!(page.bytes, fixture("article.html").len());
}

/// Case 2: a page built by scripts, and the line at `THIN_WORDS`.
#[test]
fn a_page_with_few_words_is_thin() {
    let page = read(URL, false, &Fake::html(200, fixture("thin.html"))).unwrap();
    assert_eq!((page.kind, page.words), (Kind::Thin, 8), "{}", page.markdown);
    assert!(page.markdown.contains("Please wait while the schedule loads"), "{}", page.markdown);

    assert_eq!(THIN_WORDS, 100);
    let page = read(URL, false, &Fake::html(200, words_page(99))).unwrap();
    assert_eq!((page.kind, page.words), (Kind::Thin, 99));
    let page = read(URL, false, &Fake::html(200, words_page(100))).unwrap();
    assert_eq!((page.kind, page.words), (Kind::Article, 100));
}

/// Review r1: scripts many ordinary pages load (Cloudflare's bot-detection
/// script, reCAPTCHA's and hCaptcha's loaders) don't make a short page a
/// robot check: it stays Thin, its words kept.
#[test]
fn a_short_page_with_a_sites_everyday_scripts_is_thin_not_blocked() {
    let thin = String::from_utf8(fixture("thin.html")).unwrap();
    for script in [
        r#"<script src="/cdn-cgi/challenge-platform/scripts/jsd/main.js"></script>"#,
        r#"<script src="https://www.google.com/recaptcha/api.js" async defer></script>"#,
        r#"<script src="https://js.hcaptcha.com/1/api.js" async defer></script>"#,
        r#"<script src="/_Incapsula_Resource?SWJIYLWA=719d34d31c8e3a6e6fffd425f7e032f3"></script>"#,
    ] {
        let body = thin.replace("</head>", &format!("{script}\n</head>"));
        let page = read(URL, false, &Fake::html(200, body.into_bytes())).unwrap();
        assert_eq!((page.kind, page.words), (Kind::Thin, 8), "{script}");
    }
}

/// Case 3: a Cloudflare check, a captcha page, and too many requests.
#[test]
fn a_robot_check_or_too_many_requests_is_blocked() {
    // The Cloudflare check is also told by its markers when it comes as a 200.
    for (status, body) in [(403, fixture("cloudflare.html")), (200, fixture("cloudflare.html")), (200, fixture("captcha.html")), (429, b"Too Many Requests".to_vec())] {
        let page = read(URL, false, &Fake::html(status, body)).unwrap();
        assert_eq!(page.kind, Kind::Blocked, "{status}");
        assert!(page.markdown.is_empty(), "{status}");
    }
    let page = read(URL, false, &Fake::html(429, Vec::new())).unwrap();
    assert!(page.says().unwrap().contains("the site says too many requests: try again later"));
    let cloudflare = String::from_utf8(fixture("cloudflare.html")).unwrap();
    assert!(cloudflare.contains("Just a moment...") && cloudflare.contains("cf-chl"));
}

/// Review r2: Imperva's block page (its incident ID, its CWUDNSAI frame)
/// is Blocked, though its everyday SWJIYLWA script isn't (test above).
#[test]
fn an_imperva_block_page_is_blocked() {
    let body = r#"<html><head><meta name="robots" content="noindex,nofollow"></head><body><iframe id="main-iframe" src="/_Incapsula_Resource?CWUDNSAI=24&xinfo=0-0-0&incident_id=0-0&edet=15">Request unsuccessful. Incapsula incident ID: 0-0</iframe></body></html>"#;
    let page = read(URL, false, &Fake::html(200, body.as_bytes().to_vec())).unwrap();
    assert_eq!(page.kind, Kind::Blocked);
}

/// Review r2: nothing a site sends reaches the terminal as a control
/// character (an ESC sequence could write the clipboard or the window
/// title): C0 controls but tab and newline, DEL, and C1 controls go, in
/// every field `lines` prints and in the Markdown.
#[test]
fn control_characters_from_the_site_are_dropped() {
    let bad = |s: &str| s.chars().any(|c| (c.is_control() && c != '\n' && c != '\t') || ('\u{80}'..='\u{9f}').contains(&c));
    let text = "one\x1b]52;c;aGk=\x07two\u{9b}2J\tthree\x7f\nfour\r\n".as_bytes().to_vec();
    let page = read(URL, false, &Fake::new(200, "text/plain; charset=\x1b[2J", "https://harbour.example/\x1b]0;x\x07t.txt", text)).unwrap();
    assert_eq!(page.kind, Kind::Text);
    for field in [&page.markdown, &page.final_url, &page.content_type] {
        assert!(!bad(field), "{field:?}");
    }
    assert!(page.markdown.contains("two") && page.markdown.contains("\tthree") && page.markdown.contains("\nfour"), "{:?}", page.markdown);
    let mut body = String::from_utf8(fixture("article.html")).unwrap();
    body = body.replacen("<title>", "<title>&#x1b;]0;pwned&#x07;", 1).replacen("<h2>", "<h2>&#x1b;[31m", 1);
    let page = read(URL, false, &Fake::html(200, body.into_bytes())).unwrap();
    assert_eq!(page.kind, Kind::Article);
    for field in [&page.title, &page.byline, &page.site, &page.markdown] {
        assert!(!bad(field), "{field:?}");
    }
    assert!(page.lines().iter().all(|l| !bad(l)));
    // Review r3: curl's error can carry a site's words (a certificate's
    // name), and a whitespace control becomes a space or a line break, so
    // what's shown has the words counted.
    let error = read(URL, false, &Fake::failing("SSL: certificate subject name 'x\x1b]52;c;aGk=\x07' does not match")).unwrap_err();
    assert!(!bad(&error), "{error:?}");
    let page = read(URL, false, &Fake::new(200, "text/plain", "", b"a\x0cb\rc\r\nd\x0be".to_vec())).unwrap();
    assert_eq!((page.markdown.as_str(), page.words), ("a b\nc\nd e", 5));
}

/// An article that mentions a captcha is still read.
#[test]
fn a_long_article_that_mentions_a_captcha_is_read() {
    let mut body = String::from_utf8(fixture("article.html")).unwrap();
    body = body.replace("<h2>The noon gun</h2>", "<h2>The noon gun</h2><p>Unlike a captcha, the gun asked nothing.</p>");
    let page = read(URL, false, &Fake::html(200, body.into_bytes())).unwrap();
    assert_eq!(page.kind, Kind::Article);
}

/// Case 4: no page here, and a fetch that failed.
#[test]
fn a_missing_page_is_dead_and_a_failed_fetch_names_the_url() {
    for status in [404, 410] {
        let page = read(URL, false, &Fake::html(status, b"<html><body>Not found</body></html>".to_vec())).unwrap();
        assert_eq!((page.kind, page.status), (Kind::Dead, status));
        assert!(page.markdown.is_empty());
        assert_eq!(page.says().unwrap(), format!("the site has no page here (HTTP {status})"));
    }
    let error = read(URL, false, &Fake::failing("curl: (6) Could not resolve host: harbour.example")).unwrap_err();
    assert!(error.contains(URL) && error.contains("Could not resolve host"), "{error}");
}

/// Case 5: a PDF by its content type, or by its first bytes.
#[test]
fn a_pdf_is_a_pdf() {
    let body = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n".to_vec();
    for content_type in ["application/pdf", "application/octet-stream"] {
        let page = read(URL, false, &Fake::new(200, content_type, URL, body.clone())).unwrap();
        assert_eq!((page.kind, page.bytes), (Kind::Pdf, body.len()), "{content_type}");
        assert!(page.markdown.is_empty());
    }
}

/// Case 6: plain text as it came.
#[test]
fn plain_text_is_kept_as_it_came() {
    let text = "Chapter 1\n\nIt is a *truth* universally [acknowledged] # here.\n";
    let page = read(URL, false, &Fake::new(200, "text/plain; charset=utf-8", URL, text.as_bytes().to_vec())).unwrap();
    assert_eq!((page.kind, page.markdown.as_str(), page.words), (Kind::Text, text, 9));
}

/// Case 7: neither HTML, text nor PDF.
#[test]
fn a_picture_is_other() {
    let page = read(URL, false, &Fake::new(200, "image/png", URL, b"\x89PNG\r\n\x1a\n".to_vec())).unwrap();
    assert_eq!((page.kind, page.content_type.as_str()), (Kind::Other, "image/png"));
    assert!(page.markdown.is_empty() && page.title.is_empty());
}

/// Case 8: more than 5 MiB is refused; exactly 5 MiB is read.
#[test]
fn a_page_over_five_mib_is_refused() {
    let error = read(URL, false, &Fake::new(200, "text/plain", URL, vec![b'a'; MAX_BYTES + 1])).unwrap_err();
    assert_eq!(error, format!("{URL} is more than 5 MiB"));
    let page = read(URL, false, &Fake::new(200, "text/plain", URL, vec![b'a'; MAX_BYTES])).unwrap();
    assert_eq!(page.bytes, 5 * 1024 * 1024);
}

/// Case 9: only web links, before any fetch.
#[test]
fn only_web_links_are_fetched() {
    let fake = Fake::html(200, fixture("article.html"));
    for link in ["ftp://x", "file:///etc/passwd", "javascript:alert(1)", "example.org"] {
        let error = read(link, false, &fake).unwrap_err();
        assert_eq!(error, format!("Only web links open from here (http or https), not \"{link}\""));
    }
    assert!(fake.asked.borrow().is_empty());
}

/// Case 10: LOCAL (the setting) refuses before any fetch.
#[test]
fn local_refuses_before_any_fetch() {
    let fake = Fake::html(200, fixture("article.html"));
    let error = read("https://example.org/a", true, &fake).unwrap_err();
    assert_eq!(error, "LOCAL is on (no network): can't read https://example.org/a (turn LOCAL off, or open it in your browser)");
    assert!(fake.asked.borrow().is_empty());
}

/// Case 11: a work's link, a work with none, an id the library hasn't.
#[test]
fn a_page_id_reads_its_link() {
    let dir = crate::testdir::TestDir::new("web-target");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/keepers.md"), "---\ntitle: Keepers\nkind: work\nlink: https://harbour.example/keepers\n---\nA page.\n").unwrap();
    std::fs::write(dir.join("pages/log.md"), "---\ntitle: The Log\nkind: work\n---\nA book.\n").unwrap();
    assert_eq!(target_link(&dir, "keepers").unwrap(), "https://harbour.example/keepers");
    assert_eq!(target_link(&dir, "log").unwrap_err(), "\"The Log\" has no link to read (a work's link: line)");
    assert_eq!(target_link(&dir, "nope").unwrap_err(), crate::graph::no_thought("nope"));
    assert_eq!(target_link(&dir, "https://a.example/x").unwrap(), "https://a.example/x");
    assert_eq!(target_link(&dir, "example.org").unwrap(), "example.org", "left for read's link check");
}

/// Case 12: the plain text and the JSON.
#[test]
fn the_output_is_a_heading_a_line_and_the_markdown() {
    let page = read(URL, false, &Fake::html(200, fixture("article.html"))).unwrap();
    let lines = page.lines();
    assert_eq!(lines[0], "# How the lighthouse keepers kept time");
    assert_eq!(lines[1], format!("M. Arden · Harbour History Society · {} words", page.words));
    assert_eq!(lines[2], "");
    assert_eq!(lines[3..].join("\n"), page.markdown.trim_end());

    let mut bare = page.clone();
    bare.byline.clear();
    bare.site.clear();
    assert_eq!(bare.lines()[1], format!("{} words", page.words));

    let json = serde_json::to_value(&page).unwrap();
    let keys: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();
    let mut want = ["url", "final_url", "status", "kind", "title", "byline", "site", "words", "bytes", "content_type", "markdown", "full_text"];
    want.sort();
    let mut got = keys.clone();
    got.sort();
    assert_eq!(got, want);
    assert_eq!(json["kind"], "article");

    // Every kind but Article and Text is one line of words.
    for (status, content_type, body, kind) in [
        (200, "text/html", fixture("thin.html"), "thin"),
        (429, "text/html", Vec::new(), "blocked"),
        (404, "text/html", Vec::new(), "dead"),
        (200, "application/pdf", b"%PDF-1.4".to_vec(), "pdf"),
        (200, "image/png", Vec::new(), "other"),
    ] {
        let page = read(URL, false, &Fake::new(status, content_type, URL, body)).unwrap();
        assert_eq!(serde_json::to_value(page.kind).unwrap(), kind);
        let lines = page.lines();
        assert_eq!(lines.len(), 1, "{kind}: {lines:?}");
        assert!(lines[0].contains(&page.says().unwrap()), "{kind}: {lines:?}");
    }
}

/// Non-UTF-8 bytes never fail a page.
#[test]
fn a_page_in_another_encoding_is_still_read() {
    let mut body = words_page(120);
    body.extend_from_slice(b"<p>caf\xe9 cr\xe8me</p>");
    let page = read(URL, false, &Fake::new(200, "text/html; charset=iso-8859-1", URL, body)).unwrap();
    assert_eq!(page.kind, Kind::Article);
}

/// A word count leaves out link addresses and Markdown marks.
#[test]
fn markdown_words_count_only_words() {
    assert_eq!(markdown_words("## A heading\n\n> a [quoted link](https://x.example/a b) here\n\n- one"), 7);
}
