//! Keeping a copy of a page (10.10b-2a): `keep::make` and `keep::attach` on
//! a fake fetcher and a fake printer, and the real printer on scripts named
//! as a browser. No test here reaches the network or a real browser.

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use super::keep::{attach, make, Made, MAX_FILE_BYTES};
use super::print::{print_args, run_limited};
use super::*;
use crate::testdir::{script, TestDir};

const PDF: &[u8] = b"%PDF-1.4\n% a made-up PDF\n";
const URL: &str = "https://harbour.example/keepers";
const FINAL: &str = "https://www.harbour.example/history/keepers";
const TITLE: &str = "How the Keepers Kept Time";

/// What lands at `out`.
#[derive(Clone)]
enum Body {
    Nothing,
    Bytes(Vec<u8>),
    /// `%PDF-` and then nothing up to this size (a sparse file).
    Sized(u64),
}

impl Body {
    fn write(&self, out: &Path) {
        match self {
            Body::Nothing => {}
            Body::Bytes(bytes) => fs::write(out, bytes).unwrap(),
            Body::Sized(size) => {
                fs::write(out, PDF).unwrap();
                fs::OpenOptions::new().write(true).open(out).unwrap().set_len(*size).unwrap();
            }
        }
    }
}

/// A fetcher and a printer in one, keeping each address asked.
struct Web {
    body: Body,
    status: u16,
    fails: Option<&'static str>,
    asked: RefCell<Vec<String>>,
}

impl Web {
    fn giving(body: Body) -> Web {
        Web { body, status: 200, fails: None, asked: RefCell::new(Vec::new()) }
    }

    fn pdf() -> Web {
        Web::giving(Body::Bytes(PDF.to_vec()))
    }

    fn answered(&self, how: &str, url: &str, out: &Path) -> Result<(), String> {
        self.asked.borrow_mut().push(format!("{how} {url}"));
        self.body.write(out);
        self.fails.map_or(Ok(()), |e| Err(e.into()))
    }

    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }
}

impl Fetcher for Web {
    fn fetch_json(&self, _url: &str, _accept: &str) -> Result<String, String> {
        panic!("keeping asks for no JSON")
    }

    fn fetch_page(&self, _url: &str) -> Result<Fetched, String> {
        panic!("keeping reads no page again")
    }

    fn fetch_file(&self, url: &str, out: &Path, max_bytes: u64) -> Result<Fetched, String> {
        assert_eq!(max_bytes, MAX_FILE_BYTES);
        self.answered("file", url, out)?;
        Ok(Fetched { status: self.status, content_type: "application/pdf".into(), final_url: url.into(), body: Vec::new() })
    }
}

impl Printer for Web {
    fn print_pdf(&self, url: &str, out: &Path) -> Result<(), String> {
        self.answered("print", url, out)
    }
}

fn page(kind: Kind) -> WebPage {
    let markdown = if kind == Kind::Text { "Plain words, as they came.\n" } else { "" };
    WebPage {
        url: URL.into(),
        final_url: FINAL.into(),
        status: if kind == Kind::Dead { 404 } else { 200 },
        kind,
        title: "The site's own title".into(),
        byline: String::new(),
        site: String::new(),
        words: if kind == Kind::Text { 5 } else { 0 },
        bytes: 10,
        content_type: "image/png".into(),
        markdown: markdown.into(),
        full_text: false,
    }
}

fn keep(dir: &Path, title: &str, page: &WebPage, web: &Web) -> Result<Made, String> {
    make(dir, title, page, None, &Default::default(), false, web, web)
}

/// Every name in `files/`, hidden ones too.
fn held(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir.join("files")) else { return Vec::new() };
    let mut names: Vec<String> = entries.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// Case 5: LOCAL asks nothing and writes nothing, whatever the page.
#[test]
fn local_keeps_nothing() {
    for kind in [Kind::Article, Kind::Thin, Kind::Pdf, Kind::Text] {
        let (dir, web) = (TestDir::new("keep-local"), Web::pdf());
        let error = make(&dir, TITLE, &page(kind), None, &Default::default(), true, &web, &web).unwrap_err();
        assert_eq!(error, "LOCAL is on: Delve fetches nothing from the web");
        assert!(web.asked().is_empty() && !dir.join("files").exists(), "{kind:?}");
    }
}

/// Case 5: so does `DELVE_LOCAL`, with the setting off. It's read from the
/// environment, which this process's other tests share, so this test runs
/// itself again as a child that has it.
#[test]
fn delve_local_keeps_nothing() {
    if crate::plugin::is_local_mode() {
        let (dir, web) = (TestDir::new("keep-env-local"), Web::pdf());
        assert_eq!(keep(&dir, TITLE, &page(Kind::Article), &web).unwrap_err(), "LOCAL is on: Delve fetches nothing from the web");
        assert!(web.asked().is_empty() && !dir.join("files").exists());
        return;
    }
    let child = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "web::keep_tests::delve_local_keeps_nothing"]).env("DELVE_LOCAL", "1").output().unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success() && said.contains("1 passed"), "{said}");
}

/// Case 6: what is asked and what is left, for each kind of page.
#[test]
fn each_kind_is_kept_its_own_way() {
    for (kind, asked, name, bytes) in [
        (Kind::Article, vec![format!("print {FINAL}")], "how-the-keepers-kept-time.pdf", PDF),
        (Kind::Thin, vec![format!("print {FINAL}")], "how-the-keepers-kept-time.pdf", PDF),
        (Kind::Pdf, vec![format!("file {FINAL}")], "how-the-keepers-kept-time.pdf", PDF),
        (Kind::Text, vec![], "how-the-keepers-kept-time.txt", &b"Plain words, as they came.\n"[..]),
    ] {
        let (dir, web) = (TestDir::new("keep-kinds"), Web::pdf());
        let made = keep(&dir, TITLE, &page(kind), &web).unwrap();
        assert_eq!(made, Made { name: name.into(), bytes: bytes.len() as u64, already: false }, "{kind:?}");
        assert_eq!(web.asked(), asked, "{kind:?}");
        assert_eq!(held(&dir), [name], "{kind:?}");
        assert_eq!(fs::read(dir.join("files").join(name)).unwrap(), bytes, "{kind:?}");
    }
}

/// Case 6: a page that isn't there to keep.
#[test]
fn a_page_with_nothing_in_it_is_not_kept() {
    let empty = WebPage { markdown: "\n".into(), words: 0, ..page(Kind::Text) };
    for page in [page(Kind::Blocked), page(Kind::Dead), page(Kind::Other), empty] {
        let (dir, web) = (TestDir::new("keep-nothing"), Web::pdf());
        let error = keep(&dir, TITLE, &page, &web).unwrap_err();
        let said = page.says().unwrap_or("the page has no words".into());
        assert_eq!(error, format!("There is nothing to keep here: {said}"));
        assert!(web.asked().is_empty() && !dir.join("files").exists());
    }
}

/// Case 7: the name is the title's slug, or the link's host without one.
#[test]
fn a_copy_is_named_after_the_work() {
    let long = "The keepers of the harbour light and their very long nights of counting minutes by hand";
    let cases = [
        ("Café \"Müller\": 2nd/3rd ed.", URL, "café-müller-2nd-3rd-ed.txt".to_string()),
        (long, URL, "the-keepers-of-the-harbour-light-and-their-very-long-nights.txt".into()),
        ("?!", URL, "harbour.example.txt".into()),
        ("", "https://me:pw@harbour.example:8080/a?b#c", "harbour.example.txt".into()),
        ("…", "http://[::1]:80/", "1.txt".into()),
        ("", "https://...", "web-page.txt".into()),
        ("", &format!("https://{}.example/", "a".repeat(240)), format!("{}.txt", "a".repeat(60))),
    ];
    for (title, url, name) in cases {
        let dir = TestDir::new("keep-name");
        let made = keep(&dir, title, &WebPage { url: url.into(), ..page(Kind::Text) }, &Web::pdf()).unwrap();
        assert_eq!(made.name, name, "{title} {url}");
        assert!(crate::files::valid_name(&made.name));
    }
}

/// Case 7: a name other bytes have is numbered; the same bytes are there
/// already.
#[test]
fn a_taken_name_is_numbered_and_the_same_bytes_are_kept_once() {
    let dir = TestDir::new("keep-taken");
    let text = |words: &str| WebPage { markdown: words.into(), ..page(Kind::Text) };
    let names: Vec<(String, bool)> = ["one", "two", "three", "two", "one"]
        .iter()
        .map(|words| keep(&dir, "Keepers", &text(words), &Web::pdf()).unwrap())
        .map(|made| (made.name, made.already))
        .collect();
    let want = [("keepers.txt", false), ("keepers-2.txt", false), ("keepers-3.txt", false), ("keepers-2.txt", true), ("keepers.txt", true)];
    assert_eq!(names, want.map(|(n, a)| (n.to_string(), a)));
    assert_eq!(held(&dir), ["keepers-2.txt", "keepers-3.txt", "keepers.txt"]);
}

/// 10.10b-2d-3, case 4: a name the library speaks for whose file isn't
/// here is stepped over, two in a row too; with its file here it's as
/// before (the same bytes are that copy, others are numbered). A page's
/// `file:`, a page's text and the record speak; the trash list doesn't.
#[test]
fn a_name_spoken_for_is_left_for_its_file() {
    let dir = library("keep-spoken");
    let put = |path: &str, text: &str| fs::write(dir.join(path), text).unwrap();
    let text = |words: &str| WebPage { markdown: words.into(), ..page(Kind::Text) };
    let try_it = |title: &str, words: &str| {
        let spoken = crate::files::spoken_for(&crate::graph::load(&dir), &dir);
        let web = Web::pdf();
        let made = make(&dir, title, &text(words), None, &spoken, false, &web, &web).unwrap();
        (made.name, made.already)
    };
    let said = |name: &str, already: bool| (name.to_string(), already);
    // Nothing spoken for: names come out as before.
    assert_eq!(try_it("Tides", "one"), said("tides.txt", false));
    put("pages/log.md", "---\ntitle: The Log\nkind: work\nfile: rates.txt\n---\nA page.\n\n![[rates-2.txt]]\n");
    put("files-web.txt", &format!("{URL}\tkeepers.txt\t2026-12-03\n{FINAL}\ttides.txt\t2026-12-03\n"));
    put("files-gone.txt", "clocks.txt\t2026-12-03\n");
    let spoken: Vec<String> = crate::files::spoken_for(&crate::graph::load(&dir), &dir).into_iter().collect();
    assert_eq!(spoken, ["keepers.txt", "rates-2.txt", "rates.txt", "tides.txt"]);
    assert_eq!(try_it("Keepers", "one"), said("keepers-2.txt", false));
    assert_eq!(try_it("Keepers", "one"), said("keepers-2.txt", true), "the same bytes past a name left alone");
    assert_eq!(try_it("Rates", "one"), said("rates-3.txt", false));
    assert_eq!(try_it("Clocks", "one"), said("clocks.txt", false), "the trash list speaks for nothing");
    // Spoken for, and its file here.
    assert_eq!(try_it("Tides", "one"), said("tides.txt", true));
    assert_eq!(try_it("Tides", "two"), said("tides-2.txt", false));
}

/// Case 8: only a real PDF is kept, and what failed leaves nothing, not
/// even what a stopped run had left under the hidden name.
#[test]
fn only_a_real_pdf_is_kept() {
    let html = || Body::Bytes(b"<html>Sign in</html>".to_vec());
    let cases = [
        (Kind::Article, Web::giving(Body::Nothing), "The browser made no PDF"),
        (Kind::Article, Web::giving(Body::Bytes(Vec::new())), "The browser made no PDF"),
        (Kind::Thin, Web::giving(html()), "The browser made no PDF"),
        (Kind::Article, Web { fails: Some("chromium couldn't print it"), ..Web::pdf() }, "chromium couldn't print it"),
        (Kind::Pdf, Web::giving(Body::Nothing), "didn't send a PDF"),
        (Kind::Pdf, Web::giving(html()), "didn't send a PDF"),
        (Kind::Pdf, Web { status: 404, ..Web::pdf() }, "didn't send a PDF this time (HTTP 404)"),
        (Kind::Pdf, Web { fails: Some("curl: (28)\x1b[2J timed out"), ..Web::pdf() }, "curl: (28)[2J timed out"),
    ];
    for (kind, web, said) in cases {
        let dir = TestDir::new("keep-not-pdf");
        fs::create_dir_all(dir.join("files")).unwrap();
        fs::write(dir.join("files/old.pdf"), PDF).unwrap();
        fs::write(dir.join("files/.how-the-keepers-kept-time.pdf.delve-part"), PDF).unwrap();
        let before = crate::files::list(&dir);
        let error = keep(&dir, TITLE, &page(kind), &web).unwrap_err();
        assert!(error.contains(said), "{error}");
        assert_eq!(held(&dir), ["old.pdf"], "{error}");
        assert_eq!(crate::files::list(&dir), before);
    }
}

/// Case 9: exactly 50 MiB is kept, one byte more is refused.
#[test]
fn a_file_over_fifty_mib_is_refused() {
    assert_eq!(MAX_FILE_BYTES, 50 * 1024 * 1024);
    let dir = TestDir::new("keep-cap");
    let error = keep(&dir, TITLE, &page(Kind::Pdf), &Web::giving(Body::Sized(MAX_FILE_BYTES + 1))).unwrap_err();
    assert_eq!(error, format!("{FINAL} is more than 50 MiB"));
    assert!(held(&dir).is_empty());
    let made = keep(&dir, TITLE, &page(Kind::Pdf), &Web::giving(Body::Sized(MAX_FILE_BYTES))).unwrap();
    assert_eq!(made.bytes, MAX_FILE_BYTES);
}

/// Case 9: curl's arguments for a file: a page's limits, its own cap.
#[test]
fn a_file_is_fetched_within_the_pages_limits() {
    use crate::ingest::lookup::web_args;
    let words = |args: Vec<OsString>| args.into_iter().map(|a| a.into_string().unwrap()).collect::<Vec<_>>();
    let file = words(web_args(URL, Some(Path::new("/lib/files/.x.delve-part")), MAX_FILE_BYTES));
    let page = words(web_args(URL, None, MAX_BYTES as u64));
    let after = |args: &[String], flag: &str| args.iter().position(|a| a == flag).map(|i| args[i + 1].clone());
    assert_eq!(after(&file, "--max-filesize").unwrap(), (50 * 1024 * 1024 + 1).to_string());
    assert_eq!(after(&page, "--max-filesize").unwrap(), (5 * 1024 * 1024 + 1).to_string());
    for flag in ["--proto", "--proto-redir"] {
        assert_eq!(after(&file, flag).unwrap(), "=http,https");
        assert_eq!(after(&file, flag), after(&page, flag));
    }
    assert_eq!(after(&file, "-o").unwrap(), "/lib/files/.x.delve-part");
    assert_eq!(after(&page, "-o"), None);
    for args in [file, page] {
        assert_eq!(args[args.len() - 2..], ["--", URL]);
    }
}

/// Case 10: the browser's arguments.
#[test]
fn the_browser_is_run_headless_with_its_own_profile() {
    let args = print_args(URL, Path::new("/lib/files/.x.delve-part"), Path::new("/tmp/fresh"));
    let want = ["--headless", "--disable-gpu", "--no-first-run", "--no-pdf-header-footer", "--print-to-pdf=/lib/files/.x.delve-part", "--user-data-dir=/tmp/fresh", URL];
    assert_eq!(args, want.map(OsString::from));
}

/// A browser's stand-in: notes its profile folder in `profile.txt`, then
/// runs `then` (`$out` is the PDF's path).
fn browser(dir: &Path, name: &str, then: &str) {
    let note = dir.join("profile.txt");
    let body = format!(
        "#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in --user-data-dir=*) p=\"${{a#*=}}\";; --print-to-pdf=*) out=\"${{a#*=}}\";; esac; done\ntest -d \"$p\" && echo x > \"$p/state\" && echo \"$p\" > '{}'\n{then}\n",
        note.display()
    );
    script(dir, name, &body);
}

/// Case 10: the profile goes after a print that worked and one that failed,
/// and nothing the browser logs is said (10.10b-2b).
#[test]
fn the_browsers_profile_is_removed() {
    let limit = Duration::from_secs(20);
    for (name, then, want) in [
        ("chromium", "echo '%PDF-1.4' > \"$out\"", None),
        ("google-chrome", "printf 'first\\n[1:1:ERROR:handler.cc:403] Page load failed: net::ERR_\\033]0;x\\007GONE\\n' >&2; exit 1", Some("google-chrome made no PDF of https://harbour.example/keepers (exit status: 1)")),
        ("chromium-browser", "exit 0", Some("chromium-browser made no PDF of https://harbour.example/keepers")),
    ] {
        let dir = TestDir::new("print-profile");
        browser(&dir, name, then);
        let out = dir.join("out.pdf");
        let done = ChromiumPrinter::looking_in(&dir, limit).print_pdf(URL, &out);
        assert_eq!(done.err().as_deref(), want);
        assert_eq!(out.exists(), want.is_none());
        let profile = fs::read_to_string(dir.join("profile.txt")).expect("the browser had a profile folder");
        assert!(!Path::new(profile.trim()).exists(), "{profile}");
    }
}

/// Case 10: with no browser, and with a link that isn't a web one.
#[test]
fn no_browser_and_no_web_link_are_said() {
    let dir = TestDir::new("print-none");
    let printer = ChromiumPrinter::looking_in(&dir, Duration::from_secs(20));
    assert_eq!(printer.print_pdf(URL, &dir.join("out.pdf")).unwrap_err(), "No Chromium or Chrome is installed: install one to keep pages as PDFs");
    browser(&dir, "chromium", "");
    for link in ["file:///etc/passwd", "--headless", "chrome://version"] {
        assert_eq!(printer.print_pdf(link, &dir.join("out.pdf")).unwrap_err(), only_web(link).unwrap_err());
    }
    assert!(!dir.join("profile.txt").exists(), "nothing ran");
}

/// Case 11: a browser that hangs is stopped, with what it started.
#[cfg(unix)]
#[test]
fn a_browser_that_hangs_is_stopped() {
    use std::process::{Command, Stdio};
    let dir = TestDir::new("print-hang");
    let pids = dir.join("pids");
    let mut command = Command::new("sh");
    command.arg("-c").arg(format!("sleep 5 & echo $$ $! > '{}'; exec sleep 5", pids.display()));
    let started = Instant::now();
    let error = run_limited(command, Duration::from_millis(200)).unwrap_err();
    assert!(error.contains("the browser took too long"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    for pid in fs::read_to_string(&pids).unwrap().split_whitespace() {
        // A stopped one can stay listed until it's reaped.
        let running = || {
            let out = Command::new("ps").args(["-o", "stat=", "-p", pid]).stderr(Stdio::null()).output().unwrap();
            let state = String::from_utf8_lossy(&out.stdout).trim().to_string();
            !state.is_empty() && !state.starts_with('Z')
        };
        let until = Instant::now() + Duration::from_secs(1);
        while running() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!running(), "{pid} still runs");
    }
}

/// A library with a work, a work that has a file, and a claim.
fn library(name: &str) -> TestDir {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, lines) in [("keepers", "title: Keepers\nkind: work\nlink: https://harbour.example/keepers"), ("log", "title: The Log\nkind: work\nfile: log.pdf"), ("claim", "title: A claim\nkind: claim")] {
        fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}\n---\nA page.\n")).unwrap();
    }
    dir
}

/// Case 12: the line is set and undone, and the copy stays.
#[test]
fn a_kept_copy_becomes_the_works_file() {
    let dir = library("keep-attach");
    let path = dir.join("pages/keepers.md");
    let before = fs::read_to_string(&path).unwrap();
    let made = keep(&dir, "Keepers", &page(Kind::Article), &Web::pdf()).unwrap();
    let change = attach(&crate::graph::load(&dir), "keepers", &made.name).unwrap();
    assert_eq!(change.what, "Kept a copy of \"Keepers\" as keepers.pdf");
    assert_eq!(crate::graph::load(&dir).get("keepers").unwrap().file, "keepers.pdf");
    assert_eq!(change.paths(), std::slice::from_ref(&path), "only the page");
    change.undo().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    assert_eq!(held(&dir), ["keepers.pdf"], "the copy stays");
}

/// Case 12: a name on the trash list comes off it in the same change.
#[test]
fn a_kept_name_comes_off_the_trash_list() {
    let dir = library("keep-gone");
    fs::write(crate::files::gone_path(&dir), "keepers.pdf\t2020-01-02\nother.pdf\t2020-01-02\n").unwrap();
    let change = attach(&crate::graph::load(&dir), "keepers", "keepers.pdf").unwrap();
    assert_eq!(crate::files::gone_names(&dir), ["other.pdf"]);
    assert_eq!(change.paths().len(), 2);
    change.undo().unwrap();
    assert_eq!(crate::files::gone_names(&dir), ["keepers.pdf", "other.pdf"]);
    assert_eq!(crate::graph::load(&dir).get("keepers").unwrap().file, "");
}

/// A `file:` written since the library was read (a sync that keeps times
/// moves no stamp) isn't written over: the page on disk has the last word.
#[test]
fn a_file_the_loaded_library_hasnt_seen_is_kept() {
    let dir = library("keep-stale");
    let graph = crate::graph::load(&dir);
    let path = dir.join("pages/keepers.md");
    let theirs = fs::read_to_string(&path).unwrap().replacen("kind: work\n", "kind: work\nfile: theirs.pdf\n", 1);
    assert!(theirs.contains("file: theirs.pdf"), "{theirs}");
    fs::write(&path, &theirs).unwrap();
    let why = attach(&graph, "keepers", "new.pdf").unwrap_err();
    assert!(why.ends_with("already has the file theirs.pdf"), "{why}");
    assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
}

/// Case 12: a work that has a file gets no other, its file here or not, and
/// a page that isn't a work gets none.
#[test]
fn a_work_with_a_file_and_a_page_that_is_no_work_are_refused() {
    let dir = library("keep-refused");
    let said = "\"The Log\" already has the file log.pdf";
    for here in [false, true] {
        if here {
            fs::create_dir_all(dir.join("files")).unwrap();
            fs::write(dir.join("files/log.pdf"), PDF).unwrap();
        }
        let before = held(&dir);
        assert_eq!(attach(&crate::graph::load(&dir), "log", "new.pdf").unwrap_err(), said);
        let web = Web::pdf();
        assert_eq!(make(&dir, "The Log", &page(Kind::Article), Some("log.pdf"), &Default::default(), false, &web, &web).unwrap_err(), said);
        assert!(web.asked().is_empty());
        assert_eq!(held(&dir), before);
    }
    let graph = crate::graph::load(&dir);
    assert_eq!(attach(&graph, "claim", "new.pdf").unwrap_err(), "\"A claim\" isn't a work (kind: work), so it keeps no copy");
    for name in ["", "../x.pdf", ".hidden"] {
        assert!(attach(&graph, "keepers", name).unwrap_err().contains("isn't a file name"), "{name}");
    }
    assert_eq!(attach(&graph, "nope", "new.pdf").unwrap_err(), crate::graph::no_thought("nope"));
}

/// 10.10b-2b's cases, on this file's fakes.
#[path = "keep_gaps_tests.rs"]
mod gaps;
