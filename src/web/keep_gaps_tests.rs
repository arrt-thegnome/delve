//! What 10.10b-2b adds to keeping a copy: recording one for its link
//! (`keep::record`), a PDF link over the reader's cap, two keeps at once,
//! and a failed print's words. A part of `keep_tests.rs`, for its fakes: no
//! test here reaches the network or a real browser.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::keep::record;
use super::*;
use crate::files::{copies, copy_of, gone_names, gone_path, kept_path, Copy};

fn today() -> String {
    crate::clock::local_date(crate::clock::wall())
}

/// Case 3: the line is written with today's date; undone, it goes and the
/// copy stays.
#[test]
fn a_copy_is_recorded_for_its_link() {
    let dir = library("record");
    let made = keep(&dir, TITLE, &page(Kind::Article), &Web::pdf()).unwrap();
    let change = record(&dir, &format!(" {URL} "), &made.name).unwrap();
    assert_eq!(change.what, format!("Kept a copy of harbour.example as {}", made.name));
    assert_eq!(fs::read_to_string(dir.join("files-web.txt")).unwrap(), format!("{URL}\t{}\t{}\n", made.name, today()));
    assert_eq!(copy_of(&dir, URL), Some(Copy { link: URL.into(), name: made.name.clone(), day: today() }));
    assert_eq!(change.paths(), [kept_path(&dir)], "handed to sync");
    change.undo().unwrap();
    assert!(!kept_path(&dir).exists());
    assert_eq!(held(&dir), [made.name], "the copy stays");
}

/// Case 3: a name on the trash list comes off it in the same change, and
/// one undo puts both back.
#[test]
fn a_recorded_name_comes_off_the_trash_list() {
    let dir = library("record-gone");
    let gone = "keepers.pdf\t2020-01-02\nother.pdf\t2020-01-02\n";
    fs::write(gone_path(&dir), gone).unwrap();
    let change = record(&dir, URL, "keepers.pdf").unwrap();
    assert_eq!(gone_names(&dir), ["other.pdf"]);
    assert_eq!(change.paths().len(), 2);
    assert_eq!(change.what, "Kept a copy of harbour.example as keepers.pdf");
    change.undo().unwrap();
    assert_eq!(fs::read_to_string(gone_path(&dir)).unwrap(), gone);
    assert!(copies(&dir).is_empty());
}

/// Case 4: each refusal leaves the record as it was, or absent.
#[test]
fn a_record_is_refused_and_changes_nothing() {
    let dir = library("record-refused");
    let bad = |name: &str| format!("'{name}' isn't a file name in files/ ({})", crate::files::NAME_RULE);
    let wrong = [
        ("ftp://a.example/x", "x.pdf", only_web("ftp://a.example/x").unwrap_err()),
        ("", "x.pdf", only_web("").unwrap_err()),
        (URL, "../x.pdf", bad("../x.pdf")),
        (URL, "", bad("")),
        ("https://a.example/a\tb", "x.pdf", "a link with a tab or a line break in it can't be recorded".into()),
        // A name a line can't hold would read back as another file's.
        ("https://a.example/tab", "a\tb.pdf", "a file name with a tab or a line break in it can't be recorded".into()),
        ("https://a.example/break", "a\nb.pdf", "a file name with a tab or a line break in it can't be recorded".into()),
        ("https://a.example/return", "a\rb.pdf", "a file name with a tab or a line break in it can't be recorded".into()),
    ];
    for (link, name, said) in &wrong {
        assert_eq!(record(&dir, link, name).unwrap_err(), *said);
        assert!(!kept_path(&dir).exists(), "{link} {name}");
    }
    let untidy = format!("{FINAL}\tb.pdf\t2026-12-01\n\n{URL}\ta.pdf\t2026-12-01");
    fs::write(kept_path(&dir), &untidy).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    for here in [false, true] {
        if here {
            fs::write(dir.join("files/a.pdf"), PDF).unwrap();
        }
        assert_eq!(record(&dir, URL, "new.pdf").unwrap_err(), format!("{URL} already has the copy a.pdf"));
        for (link, name, said) in wrong.iter().filter(|(link, _, _)| *link != URL) {
            assert_eq!(record(&dir, link, name).unwrap_err(), *said);
        }
        assert_eq!(fs::read_to_string(kept_path(&dir)).unwrap(), untidy);
    }
}

/// A link whose body is over the reader's cap: what its headers give, and
/// the file behind it.
struct Big {
    /// `fetch_page`'s answer (None: curl's own refusal of the size).
    body: Option<usize>,
    head: Result<(u16, &'static str), String>,
    asked: RefCell<Vec<String>>,
}

impl Big {
    fn new(body: Option<usize>, head: Result<(u16, &'static str), String>) -> Big {
        Big { body, head, asked: RefCell::new(Vec::new()) }
    }
}

impl Fetcher for Big {
    fn fetch_json(&self, _url: &str, _accept: &str) -> Result<String, String> {
        panic!("no JSON here")
    }

    fn fetch_page(&self, url: &str) -> Result<Fetched, String> {
        self.asked.borrow_mut().push(format!("page {url}"));
        let size = self.body.ok_or(format!("{url} is more than 5 MiB"))?;
        Ok(Fetched { status: 200, content_type: "application/pdf".into(), final_url: FINAL.into(), body: vec![b'a'; size] })
    }

    fn fetch_head(&self, url: &str) -> Result<Fetched, String> {
        self.asked.borrow_mut().push(format!("head {url}"));
        self.head.clone().map(|(status, mime)| Fetched { status, content_type: mime.into(), final_url: FINAL.into(), body: Vec::new() })
    }

    fn fetch_file(&self, url: &str, out: &Path, _max_bytes: u64) -> Result<Fetched, String> {
        self.asked.borrow_mut().push(format!("file {url}"));
        fs::write(out, PDF).unwrap();
        Ok(Fetched { status: 200, content_type: "application/pdf".into(), final_url: url.into(), body: Vec::new() })
    }
}

/// Case 7: a PDF over the cap is one by its headers, and is then kept.
#[test]
fn a_big_pdf_is_told_by_its_headers_and_kept() {
    for (body, mime) in [(None, "application/pdf"), (None, "Application/PDF; qs=0.001"), (Some(MAX_BYTES + 1), "application/pdf")] {
        let web = Big::new(body, Ok((200, mime)));
        let page = read(URL, false, &web).unwrap();
        assert_eq!((page.kind, page.bytes, page.status), (Kind::Pdf, 0, 200), "{mime}");
        assert_eq!((page.url.as_str(), page.final_url.as_str()), (URL, FINAL));
        assert_eq!(page.says().unwrap(), "a PDF, not a web page: open it in your browser", "no size it doesn't know");
        assert_eq!(*web.asked.borrow(), [format!("page {URL}"), format!("head {URL}")], "one head");
        let dir = TestDir::new("keep-big");
        let made = make(&dir, TITLE, &page, None, &Default::default(), false, &web, &Web::pdf()).unwrap();
        assert_eq!(web.asked.borrow().last().unwrap(), &format!("file {FINAL}"));
        assert_eq!(fs::read(dir.join("files").join(made.name)).unwrap(), PDF);
    }
}

/// Case 7: anything else over the cap is refused as before; a body at the
/// cap, and LOCAL, ask for no headers.
#[test]
fn only_a_big_pdf_passes_the_cap() {
    for head in [Ok((200, "text/html")), Ok((200, "application/octet-stream")), Ok((200, "")), Ok((404, "application/pdf")), Ok((403, "application/pdf")), Err("curl: (28) timed out".to_string())] {
        let web = Big::new(None, head.clone());
        assert_eq!(read(URL, false, &web).unwrap_err(), format!("{URL} is more than 5 MiB"), "{head:?}");
        assert_eq!(web.asked.borrow().len(), 2);
    }
    let web = Big::new(Some(MAX_BYTES), Ok((200, "application/pdf")));
    assert_eq!(read(URL, false, &web).unwrap().bytes, MAX_BYTES);
    assert_eq!(*web.asked.borrow(), [format!("page {URL}")]);
    let web = Big::new(None, Ok((200, "application/pdf")));
    assert!(read(URL, true, &web).unwrap_err().starts_with("LOCAL is on"));
    assert!(web.asked.borrow().is_empty());
}

/// Case 7: curl's arguments for the headers: a page's limits, and no size
/// cap, which would refuse the very body this asks about.
#[test]
fn headers_are_asked_for_within_the_pages_limits() {
    use crate::ingest::lookup::{head_args, web_args};
    let words = |args: Vec<OsString>| args.into_iter().map(|a| a.into_string().unwrap()).collect::<Vec<_>>();
    let (head, page) = (words(head_args(URL)), words(web_args(URL, None, MAX_BYTES as u64)));
    let after = |args: &[String], flag: &str| args.iter().position(|a| a == flag).map(|i| args[i + 1].clone());
    assert!(head.iter().any(|a| a == "--head") && !page.iter().any(|a| a == "--head"));
    for flag in ["--proto", "--proto-redir", "--max-redirs", "--max-time"] {
        assert_eq!(after(&head, flag), after(&page, flag), "{flag}");
    }
    assert_eq!(after(&head, "--proto").unwrap(), "=http,https");
    assert_eq!(after(&head, "--proto-redir").unwrap(), "=http,https");
    assert_eq!(after(&head, "--max-filesize"), None);
    assert_eq!(head[head.len() - 2..], ["--", URL]);
}

/// A printer that writes a PDF naming its address, once two prints have
/// started.
struct Together(AtomicUsize);

impl Printer for Together {
    fn print_pdf(&self, url: &str, out: &Path) -> Result<(), String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(10);
        while self.0.load(Ordering::SeqCst) < 2 {
            assert!(Instant::now() < until, "the other keep never started");
            std::thread::yield_now();
        }
        fs::write(out, pdf_of(url)).map_err(|e| e.to_string())
    }
}

fn pdf_of(url: &str) -> Vec<u8> {
    [PDF, url.as_bytes()].concat()
}

/// Case 8: two keeps under one title at once each keep their own page.
#[test]
fn two_keeps_at_once_each_keep_their_own_page() {
    for round in 0..20 {
        let dir = TestDir::new("keep-two");
        let printer = Together(AtomicUsize::new(0));
        let links = [format!("{FINAL}/one"), format!("{FINAL}/two")];
        let keep = |link: &String| {
            let page = WebPage { final_url: link.clone(), ..page(Kind::Article) };
            make(&dir, TITLE, &page, None, &Default::default(), false, &Web::pdf(), &printer)
        };
        let made: Vec<_> = std::thread::scope(|s| {
            let running: Vec<_> = links.iter().map(|link| s.spawn(move || keep(link))).collect();
            running.into_iter().map(|r| r.join().unwrap()).collect()
        });
        for (made, link) in made.iter().zip(&links) {
            let made = made.as_ref().unwrap_or_else(|e| panic!("round {round}: {e}"));
            assert!(!made.already);
            assert_eq!(fs::read(dir.join("files").join(&made.name)).unwrap(), pdf_of(link), "round {round}: {}", made.name);
        }
        assert_eq!(held(&dir), ["how-the-keepers-kept-time-2.pdf", "how-the-keepers-kept-time.pdf"], "round {round}");
    }
}

/// A keep that was stopped with its process (the window closed mid-print)
/// leaves its hidden part file: the next keep clears any that is more than
/// a day old, whatever its name, and leaves a newer one, which another
/// Delve may be writing now.
#[test]
fn a_keep_clears_part_files_a_day_old() {
    let dir = TestDir::new("keep-stale-part");
    let files = dir.join("files");
    fs::create_dir_all(&files).unwrap();
    let (stale, fresh, plain) = (files.join(".other.pdf.4242-0.delve-part"), files.join(".other.pdf.4243-0.delve-part"), files.join("kept.pdf"));
    for path in [&stale, &fresh, &plain] {
        fs::write(path, PDF).unwrap();
    }
    let long_ago = crate::clock::wall_time() - Duration::from_secs(25 * 60 * 60);
    for path in [&stale, &plain] {
        fs::File::options().write(true).open(path).unwrap().set_modified(long_ago).unwrap();
    }
    keep(&dir, TITLE, &page(Kind::Article), &Web::pdf()).unwrap();
    assert!(!stale.exists(), "a part file a day old is cleared");
    assert!(fresh.exists(), "a newer one may be another keep's");
    assert!(plain.exists(), "a real file is never touched, however old");
}

/// Case 9: a print that makes no PDF says so and quotes nothing of the
/// browser's log, which is often about something else.
#[test]
fn a_failed_print_never_quotes_the_browser() {
    let warning = "echo '[1:1:WARNING:vaapi.cc:12] libva is missing a driver' >&2";
    for (exit, want) in [("exit 0", format!("chromium made no PDF of {URL}")), ("exit 3", format!("chromium made no PDF of {URL} (exit status: 3)"))] {
        let dir = TestDir::new("print-words");
        browser(&dir, "chromium", &format!("{warning}; {exit}"));
        let error = ChromiumPrinter::looking_in(&dir, Duration::from_secs(20)).print_pdf(URL, &dir.join("out.pdf")).unwrap_err();
        assert_eq!(error, want);
    }
}
