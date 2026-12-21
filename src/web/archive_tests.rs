//! The archive.org rule of `web::read` (10.10b-2a), on a fake fetcher
//! answering from a table: no test here reaches `CurlFetcher` or the network.

use std::cell::RefCell;

use super::*;
use crate::ingest::{Fetched, Fetcher};

const ITEM: &str = "https://archive.org/details/bohemianjinkstre00garn";
const META: &str = "https://archive.org/metadata/bohemianjinkstre00garn";
const TEXT_URL: &str = "https://archive.org/download/bohemianjinkstre00garn/bohemianjinkstre00garn_djvu.txt";
const BOOK: &str = "THE BOHEMIAN JINKS\n\nA treatise, in four words.\n";

/// Answers metadata and pages from what it was given, keeping every
/// address asked, in order (`json …` or `page …`).
struct Fake {
    json: Result<String, String>,
    pages: Vec<(String, Result<Fetched, String>)>,
    asked: RefCell<Vec<String>>,
}

fn answer(status: u16, content_type: &str, url: &str, body: &str) -> Fetched {
    Fetched { status, content_type: content_type.into(), final_url: url.into(), body: body.as_bytes().to_vec() }
}

/// The item's own page: a short HTML page.
fn viewer(url: &str) -> Fetched {
    answer(200, "text/html", url, "<!DOCTYPE html><html><head><title>Viewer</title></head><body><p>Please donate today</p></body></html>")
}

/// Metadata listing `names` as the item's files.
fn metadata(names: &[&str]) -> String {
    let files: Vec<serde_json::Value> = names.iter().map(|n| serde_json::json!({ "name": n, "format": "DjVuTXT" })).collect();
    serde_json::json!({ "metadata": { "title": "The Bohemian Jinks" }, "files": files }).to_string()
}

impl Fake {
    fn new(json: Result<String, String>, pages: &[(&str, Result<Fetched, String>)]) -> Fake {
        Fake { json, pages: pages.iter().map(|(u, a)| (u.to_string(), a.clone())).collect(), asked: RefCell::new(Vec::new()) }
    }

    /// The book's item, whole.
    fn book() -> Fake {
        let json = metadata(&["bohemianjinkstre00garn.pdf", "bohemianjinkstre00garn_djvu.txt"]);
        Fake::new(Ok(json), &[(TEXT_URL, Ok(answer(200, "text/plain; charset=utf-8", TEXT_URL, BOOK)))])
    }

    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }
}

impl Fetcher for Fake {
    fn fetch_json(&self, url: &str, _accept: &str) -> Result<String, String> {
        self.asked.borrow_mut().push(format!("json {url}"));
        self.json.clone()
    }

    fn fetch_page(&self, url: &str) -> Result<Fetched, String> {
        self.asked.borrow_mut().push(format!("page {url}"));
        self.pages.iter().find(|(u, _)| u == url).map(|(_, a)| a.clone()).unwrap_or_else(|| Ok(viewer(url)))
    }
}

/// Case 1: an item reads as its full-text file, with two asks.
#[test]
fn an_archive_item_reads_as_its_full_text() {
    let fake = Fake::book();
    let page = read(ITEM, false, &fake).unwrap();
    assert_eq!(fake.asked(), [format!("json {META}"), format!("page {TEXT_URL}")]);
    assert_eq!((page.kind, page.markdown.as_str(), page.words), (Kind::Text, BOOK, 8));
    assert_eq!((page.title.as_str(), page.site.as_str(), page.url.as_str()), ("The Bohemian Jinks", "archive.org", ITEM));
    assert_eq!((page.status, page.bytes), (200, BOOK.len()));
    assert!(page.full_text && page.says().is_none());
    let lines = page.lines();
    assert_eq!(lines[0], "# The Bohemian Jinks");
    assert!(lines[1].contains("archive.org full text"), "{}", lines[1]);
}

/// Case 2: every form of an item's link reads that item.
#[test]
fn every_form_of_an_items_link_reads_the_item() {
    for link in [
        "http://archive.org/details/bohemianjinkstre00garn",
        "https://www.archive.org/details/bohemianjinkstre00garn",
        "https://archive.org/details/bohemianjinkstre00garn/",
        "https://archive.org/details/bohemianjinkstre00garn/page/n5/mode/2up",
        "https://archive.org/details/bohemianjinkstre00garn?view=theater",
        "https://archive.org/details/bohemianjinkstre00garn/page/n5/mode/2up?view=theater",
        "https://archive.org/details/bohemianjinkstre00garn#top",
    ] {
        let fake = Fake::book();
        let page = read(link, false, &fake).unwrap();
        assert_eq!(fake.asked(), [format!("json {META}"), format!("page {TEXT_URL}")], "{link}");
        assert_eq!((page.markdown.as_str(), page.url.as_str()), (BOOK, link));
    }
}

/// Case 2: the site's other pages, and other sites, are plain pages.
#[test]
fn a_link_that_is_no_item_is_read_as_a_plain_page() {
    for link in [
        "https://archive.org/about",
        "https://archive.org/details/",
        "https://archive.org/details",
        "https://web.archive.org/web/2020/https://x.example/",
        "https://x.example/archive.org/details/bohemianjinkstre00garn",
        "https://archive.org.x.example/details/bohemianjinkstre00garn",
    ] {
        let fake = Fake::book();
        let page = read(link, false, &fake).unwrap();
        assert_eq!(fake.asked(), [format!("page {link}")]);
        assert_eq!(page.title, "Viewer", "{link}");
    }
}

/// Case 3: with no full text to be had, the item's own page, as before.
#[test]
fn an_item_without_full_text_reads_its_own_page() {
    let good = || Ok(metadata(&["bohemianjinkstre00garn_djvu.txt"]));
    let text = |answered: Result<Fetched, String>| vec![(TEXT_URL, answered)];
    let cases = [
        ("no such file", Ok(metadata(&["bohemianjinkstre00garn.pdf"])), vec![], 2),
        ("no files", Ok("{}".into()), vec![], 2),
        ("not JSON", Ok("<html>busy</html>".into()), vec![], 2),
        ("metadata failed", Err("curl: (28) timed out".into()), vec![], 2),
        ("text 404", good(), text(Ok(answer(404, "text/plain", TEXT_URL, "gone"))), 3),
        ("text failed", good(), text(Err("curl: (28) timed out".into())), 3),
        ("text is a web page", good(), text(Ok(viewer(TEXT_URL))), 3),
        ("text is empty", good(), text(Ok(answer(200, "text/plain", TEXT_URL, " \n\x0c\n"))), 3),
    ];
    let plain = read("https://archive.org/about", false, &Fake::new(Err("unasked".into()), &[("https://archive.org/about", Ok(viewer(ITEM)))])).unwrap();
    for (what, json, pages, asks) in cases {
        let fake = Fake::new(json, &pages);
        let page = read(ITEM, false, &fake).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(page, WebPage { url: ITEM.into(), ..plain.clone() }, "{what}");
        let asked = fake.asked();
        assert_eq!((asked.len(), asked[0].clone(), asked.last().unwrap().clone()), (asks, format!("json {META}"), format!("page {ITEM}")), "{what}");
    }
}

/// Case 4: an id with anything but letters, digits, `.`, `_` and `-` is
/// no item, and neither is one that's only dots (a path step).
#[test]
fn an_id_that_is_not_plain_is_read_as_a_plain_page() {
    for id in ["a%2Fb", "a b", "a&b", "caf\u{e9}", "..", ".", "a:b"] {
        let link = format!("https://archive.org/details/{id}");
        let fake = Fake::book();
        read(&link, false, &fake).unwrap();
        assert_eq!(fake.asked(), [format!("page {link}")]);
    }
}

/// Case 4: a file name the site gives is skipped when it isn't a plain
/// name, and the next one that is gets used, percent-encoded.
#[test]
fn file_names_from_the_site_are_checked_and_encoded() {
    let names = ["a/b_djvu.txt", "a\\b_djvu.txt", "..x_djvu.txt", "a\x1b_djvu.txt", "a_djvu.txt.gz", "vol 1 #2_djvu.txt"];
    let url = "https://archive.org/download/bohemianjinkstre00garn/vol%201%20%232_djvu.txt";
    let fake = Fake::new(Ok(metadata(&names)), &[(url, Ok(answer(200, "text/plain", url, BOOK)))]);
    assert_eq!(read(ITEM, false, &fake).unwrap().markdown, BOOK);
    assert_eq!(fake.asked(), [format!("json {META}"), format!("page {url}")]);

    let fake = Fake::new(Ok(metadata(&names[..5])), &[]);
    read(ITEM, false, &fake).unwrap();
    assert_eq!(fake.asked(), [format!("json {META}"), format!("page {ITEM}")], "none is fit: no download asked");
}

/// A title with control characters is cleaned, as every page's is.
#[test]
fn an_items_title_is_made_printable() {
    let json = serde_json::json!({ "metadata": { "title": "One\u{1b}]0;x\u{7} two" }, "files": [{ "name": "bohemianjinkstre00garn_djvu.txt" }] }).to_string();
    let fake = Fake::new(Ok(json), &[(TEXT_URL, Ok(answer(200, "text/plain", TEXT_URL, BOOK)))]);
    assert_eq!(read(ITEM, false, &fake).unwrap().title, "One]0;x two");
}

/// Case 5: LOCAL asks nothing, in the words it always had.
#[test]
fn local_asks_archive_org_nothing() {
    let fake = Fake::book();
    let error = read(ITEM, true, &fake).unwrap_err();
    assert_eq!(error, format!("LOCAL is on (no network): can't read {ITEM} (turn LOCAL off, or open it in your browser)"));
    assert!(fake.asked().is_empty());
}
