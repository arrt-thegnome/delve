//! 10.10b-1b: Ctrl+Shift+W on a work reads its link off the loop. The
//! App runs `web::read` on its own thread with its fetcher; here that is
//! always a fake answering canned `Fetched` values from
//! `tests/fixtures/web/` and keeping every URL asked: none reaches
//! `CurlFetcher` or the network. A fake that must answer later waits on a
//! channel the test releases; the test waits with `recv_timeout`, never
//! `sleep`.

use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use delve::ingest::{Fetched, Fetcher};
use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::page_mode_tests::{key_with, named};
use super::*;
use crate::scene::web_pane::tests::{answer, library, scene_on, LINK, LINK_B};

const WAIT: Duration = Duration::from_secs(20);

/// Answers each URL from a table (else curl's "couldn't resolve"),
/// keeping every URL asked and telling the test each as it comes; gated,
/// it holds each answer until the test releases it.
struct Fake {
    answers: Vec<(String, Fetched)>,
    asked: Mutex<Vec<String>>,
    told: Mutex<mpsc::Sender<String>>,
    gate: Mutex<Option<mpsc::Receiver<()>>>,
}

impl Fetcher for Fake {
    fn fetch_json(&self, _url: &str, _accept: &str) -> Result<String, String> {
        panic!("the reader never asks for JSON")
    }

    fn fetch_page(&self, url: &str) -> Result<Fetched, String> {
        self.asked.lock().unwrap().push(url.to_string());
        let _ = self.told.lock().unwrap().send(url.to_string());
        if let Some(gate) = self.gate.lock().unwrap().as_ref() {
            gate.recv_timeout(WAIT).expect("the test releases the answer");
        }
        self.answers.iter().find(|(u, _)| u == url).map(|(_, f)| f.clone()).ok_or("curl: (6) Could not resolve host: harbour.example".to_string())
    }
}

/// A fake set as `app`'s fetcher: it, what it's told, and (gated) the release.
fn fake(app: &mut App, answers: &[(&str, &str)], gated: bool) -> (Arc<Fake>, mpsc::Receiver<String>, Option<mpsc::Sender<()>>) {
    let (told, heard) = mpsc::channel();
    let (release, gate) = if gated {
        let (tx, rx) = mpsc::channel();
        (Some(tx), Some(rx))
    } else {
        (None, None)
    };
    let fake = Arc::new(Fake {
        answers: answers.iter().map(|(u, kind)| (u.to_string(), answer(kind))).collect(),
        asked: Mutex::new(Vec::new()),
        told: Mutex::new(told),
        gate: Mutex::new(gate),
    });
    app.fetcher = fake.clone();
    (fake, heard, release)
}

/// An App on the web library, centred on `focus`.
fn web_app(name: &str, w: f32, h: f32, focus: &str) -> (App, delve::testdir::TestDir) {
    let dir = library(name);
    let scene = scene_on(&dir, w, h, focus);
    (App::new(scene, sync::Sync::off(Instant::now()), None), dir)
}

fn ctrl_shift_w(app: &mut App) {
    key_with(app, Key::Character("W".into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
}

/// Waits for the next answer and lands it.
fn land(app: &mut App) {
    let answer = app.web_reads.1.recv_timeout(WAIT).expect("a read answered");
    app.land_web_read(answer);
}

fn drawn(app: &mut App, gpu: &Gpu) -> String {
    app.scene.frame(gpu, Instant::now());
    app.scene.drawn_text()
}

/// Case 1: Ctrl+Shift+W opens the reader, says it's reading, asks for
/// the link once; no browser. The loop runs on while it waits.
#[test]
fn ctrl_shift_w_reads_the_link_once_off_the_loop() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = web_app("web-open", 2560.0, 1400.0, "keepers");
    let (fake, heard, release) = fake(&mut app, &[(LINK, "article")], true);
    ctrl_shift_w(&mut app);
    assert!(app.scene.side_pane_is_open(scene::SidePane::Web), "the reader opened");
    assert!(app.opened_urls.is_empty(), "no browser");
    let text = drawn(&mut app, &gpu);
    assert!(app.scene.drew("Keepers and their clocks"), "the work's title: {text}");
    assert!(app.scene.drew("Reading harbour.example…"), "{text}");
    assert_eq!(heard.recv_timeout(WAIT).unwrap(), LINK);
    // The loop runs on: a key still reaches the scene while the answer waits.
    named(&mut app, NamedKey::ArrowDown);
    assert!(app.scene.side_pane_is_open(scene::SidePane::Web));
    release.unwrap().send(()).unwrap();
    land(&mut app);
    let text = drawn(&mut app, &gpu);
    assert!(app.scene.drew("The noon gun"), "the article: {text}");
    assert_eq!(*fake.asked.lock().unwrap(), [LINK], "asked once");
    assert!(app.opened_urls.is_empty(), "still no browser");
}

/// Case 1 (the wake): the answer wakes the loop with its own event.
#[test]
fn the_answer_wakes_the_loop() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = web_app("web-wake", 2560.0, 1400.0, "keepers");
    fake(&mut app, &[(LINK, "article")], false);
    assert!(!app.poll_web_reads(), "nothing yet");
    ctrl_shift_w(&mut app);
    // The thread's answer, put back for the loop's poll to take.
    let answer = app.web_reads.1.recv_timeout(WAIT).expect("a read answered");
    app.web_reads.0.send(answer).unwrap();
    assert!(format!("{:?}", AppEvent::WebRead).contains("WebRead"));
    assert!(app.poll_web_reads(), "the poll took it");
    let text = drawn(&mut app, &gpu);
    assert!(app.scene.drew("The noon gun"), "{text}");
}

/// Case 5: LOCAL on: the reader's note, and the fetcher is asked nothing.
#[test]
fn local_asks_the_fetcher_nothing() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = web_app("web-local-app", 2560.0, 1400.0, "keepers");
    app.scene.settings.local = true;
    let (fake, _heard, _) = fake(&mut app, &[(LINK, "article")], false);
    ctrl_shift_w(&mut app);
    assert!(app.scene.side_pane_is_open(scene::SidePane::Web));
    let text = drawn(&mut app, &gpu);
    assert!(text.contains("LOCAL is on: Delve fetches nothing from the web."), "{text}");
    assert!(app.web_reads.1.recv_timeout(Duration::from_millis(200)).is_err(), "no read started");
    assert!(fake.asked.lock().unwrap().is_empty(), "the fetcher was asked nothing");
}

/// Case 6: curl couldn't resolve the host: its words in a note; the
/// window keeps running.
#[test]
fn a_failed_fetch_says_why_and_the_window_runs_on() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = web_app("web-fail", 2560.0, 1400.0, "rates");
    fake(&mut app, &[], false);
    ctrl_shift_w(&mut app);
    land(&mut app);
    let text = drawn(&mut app, &gpu);
    assert!(app.scene.drew_where(|s| s.contains("Could not resolve host")), "{text}");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.side_pane_is_open(scene::SidePane::Web), "keys still work");
}

/// Case 7: inside the reader (reading, an article, a note, LOCAL),
/// Ctrl+Shift+W opens the link in the browser; the reader stays.
#[test]
fn ctrl_shift_w_again_opens_the_browser() {
    for state in ["reading", "article", "blocked", "local"] {
        let (mut app, _dir) = web_app(&format!("web-again-{state}"), 1440.0, 900.0, "keepers");
        app.scene.settings.local = state == "local";
        let kind = if state == "blocked" { "cloudflare" } else { "article" };
        let (_fake, _heard, release) = fake(&mut app, &[(LINK, kind)], state == "reading");
        ctrl_shift_w(&mut app);
        if matches!(state, "article" | "blocked") {
            land(&mut app);
        }
        assert!(app.opened_urls.is_empty(), "{state}: no browser yet");
        ctrl_shift_w(&mut app);
        assert_eq!(app.opened_urls, vec![LINK.to_string()], "{state}: the browser had the link");
        assert!(app.scene.side_pane_is_open(scene::SidePane::Web), "{state}: the reader stays");
        if let Some(release) = release {
            release.send(()).unwrap();
        }
    }
}

/// Case 8: not a work, no link, not a web link: refused as today,
/// nothing opens, the fetcher is asked nothing.
#[test]
fn refused_as_today() {
    for (focus, words) in [
        ("claim", "\"A claim\" has no link to open (a work's link: line)"),
        ("no-link", "\"A work with no link\" has no link to open (a work's link: line)"),
        ("ftp-work", "Only web links open from here (http or https), not \"ftp://x\""),
    ] {
        let (mut app, _dir) = web_app(&format!("web-refused-{focus}"), 2560.0, 1400.0, focus);
        let (fake, _heard, _) = fake(&mut app, &[], false);
        ctrl_shift_w(&mut app);
        assert_eq!(app.scene.said_text(), Some(words), "{focus}");
        assert!(!app.scene.side_pane_is_open(scene::SidePane::Web), "{focus}");
        assert!(app.opened_urls.is_empty(), "{focus}: no browser");
        assert!(app.web_reads.1.recv_timeout(Duration::from_millis(200)).is_err(), "{focus}: no read");
        assert!(fake.asked.lock().unwrap().is_empty(), "{focus}: asked nothing");
    }
}

/// Case 10: A's answer after Esc and B's opening is dropped; B's is drawn.
#[test]
fn a_late_answer_is_dropped() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = web_app("web-late-app", 2560.0, 1400.0, "keepers");
    let (_fake, heard, release) = fake(&mut app, &[(LINK, "article"), (LINK_B, "cloudflare")], true);
    let release = release.unwrap();
    ctrl_shift_w(&mut app);
    assert_eq!(heard.recv_timeout(WAIT).unwrap(), LINK);
    named(&mut app, NamedKey::Escape);
    app.scene.go("rates", Instant::now(), true);
    ctrl_shift_w(&mut app);
    assert_eq!(heard.recv_timeout(WAIT).unwrap(), LINK_B);
    release.send(()).unwrap();
    release.send(()).unwrap();
    land(&mut app);
    land(&mut app);
    let text = drawn(&mut app, &gpu);
    assert!(!app.scene.drew("The noon gun"), "A's article dropped: {text}");
    assert!(text.contains("The site sent a robot check, not the article."), "B's answer: {text}");
    // An answer with nothing open opens nothing.
    named(&mut app, NamedKey::Escape);
    app.scene.go("keepers", Instant::now(), true);
    let (_fake, _heard, release) = fake(&mut app, &[(LINK, "article")], true);
    ctrl_shift_w(&mut app);
    named(&mut app, NamedKey::Escape);
    release.unwrap().send(()).unwrap();
    land(&mut app);
    assert!(!app.scene.side_pane_is_open(scene::SidePane::Web), "nothing opened");
}

/// Case 11: the same link again shows at once, no second fetch.
#[test]
fn the_same_link_again_needs_no_second_fetch() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = web_app("web-same", 2560.0, 1400.0, "keepers");
    let (fake, _heard, _) = fake(&mut app, &[(LINK, "article")], false);
    ctrl_shift_w(&mut app);
    land(&mut app);
    named(&mut app, NamedKey::Escape);
    ctrl_shift_w(&mut app);
    let text = drawn(&mut app, &gpu);
    assert!(app.scene.drew("The noon gun"), "at once: {text}");
    assert!(app.web_reads.1.recv_timeout(Duration::from_millis(200)).is_err(), "no second read");
    assert_eq!(*fake.asked.lock().unwrap(), [LINK]);
}

/// Case 12 (the PDF reader): its opener closes the reader, and the
/// reader's opener closes it.
#[test]
fn the_pdf_reader_and_the_web_reader_close_each_other() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = web_app("web-pdf", 2560.0, 1400.0, "keepers");
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    delve::pdf::fixture::write(&files, "book.pdf");
    std::fs::write(dir.join("pages/keepers.md"), format!("---\ntitle: Keepers and their clocks\nkind: work\nfile: book.pdf\nlink: {LINK}\nparents:\n  - topic\n---\nA work.\n")).unwrap();
    app.scene.reload();
    fake(&mut app, &[(LINK, "article")], false);
    ctrl_shift_w(&mut app);
    land(&mut app);
    assert!(app.scene.side_pane_is_open(scene::SidePane::Web));
    // The reader has the notes' place, so the chip isn't drawn: open the
    // PDF the way the Files pane's Enter does.
    assert!(app.scene.open_chip_for_test("book.pdf"));
    app.scene.pdf_wait();
    app.scene.frame(&gpu, Instant::now());
    app.scene.pdf_wait();
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf), "the PDF reader opened: {:?}", app.scene.said_text());
    assert!(!app.scene.side_pane_is_open(scene::SidePane::Web), "the web reader closed");
    ctrl_shift_w(&mut app);
    assert!(app.scene.side_pane_is_open(scene::SidePane::Web), "the web reader opened");
    assert!(!app.scene.side_pane_is_open(scene::SidePane::Pdf), "the PDF reader closed");
}

/// R (Shift+R) or r, through the keyboard.
fn press_r(app: &mut App, upper: bool) {
    if upper {
        key_with(app, Key::Character("R".into()), Some("R"), ModifiersState::SHIFT);
    } else {
        key_with(app, Key::Character("r".into()), Some("r"), ModifiersState::empty());
    }
}

/// What shows for `kind` (an article's words, or the thin note's).
fn shows(app: &mut App, gpu: &Gpu, kind: &str, state: &str, when: &str) {
    let text = drawn(app, gpu);
    if kind == "article" {
        assert!(app.scene.drew("The noon gun"), "{state} {when}: the article: {text}");
    } else {
        assert!(text.contains("The reader found almost nothing here."), "{state} {when}: the thin note: {text}");
        assert!(!app.scene.drew("The noon gun"), "{state} {when}: not the older article: {text}");
    }
}

/// 1d case 1: in each state R reads again: the reading state, the link
/// asked once more, R's answer shown; and R forgot the kept page, so Esc
/// then Ctrl+Shift+W shows what R got.
#[test]
fn r_reads_again_in_each_state() {
    let Some(gpu) = gpu() else { return };
    for (state, kind, upper) in [
        ("article", "article", true),
        ("kept", "article", false),
        ("thin", "thin", true),
        ("429", "429", false),
        ("dead", "dead", true),
        ("401", "401", false),
        ("pdf", "pdf", true),
        ("failed", "", false),
    ] {
        let (mut app, _dir) = web_app(&format!("web-r-{state}"), 2560.0, 1400.0, "keepers");
        let answers: Vec<(&str, &str)> = if kind.is_empty() { Vec::new() } else { vec![(LINK, kind)] };
        let (first, _heard, _) = fake(&mut app, &answers, false);
        ctrl_shift_w(&mut app);
        land(&mut app);
        if state == "kept" {
            named(&mut app, NamedKey::Escape);
            ctrl_shift_w(&mut app);
            assert!(app.web_reads.1.recv_timeout(Duration::from_millis(200)).is_err(), "kept: no fetch on opening");
            let text = drawn(&mut app, &gpu);
            assert!(app.scene.drew("The noon gun"), "kept: shown again: {text}");
        }
        assert_eq!(first.asked.lock().unwrap().len(), 1, "{state}: asked once before R");
        // R's answer differs from what shows, so what shows is what came back.
        let again = if kind == "article" { "thin" } else { "article" };
        let (second, heard, release) = fake(&mut app, &[(LINK, again)], true);
        press_r(&mut app, upper);
        let text = drawn(&mut app, &gpu);
        assert!(app.scene.drew("Reading harbour.example…"), "{state}: reading again: {text}");
        assert_eq!(heard.recv_timeout(WAIT).unwrap(), LINK, "{state}: asked once more");
        release.unwrap().send(()).unwrap();
        land(&mut app);
        shows(&mut app, &gpu, again, state, "after R");
        assert_eq!(*second.asked.lock().unwrap(), [LINK], "{state}: R asked once");
        // Esc, then Ctrl+Shift+W: what R got (a thin note is asked afresh).
        named(&mut app, NamedKey::Escape);
        let (third, _heard, _) = fake(&mut app, &[(LINK, again)], false);
        ctrl_shift_w(&mut app);
        if again == "thin" {
            land(&mut app);
            assert_eq!(*third.asked.lock().unwrap(), [LINK], "{state}: the kept page was forgotten");
        } else {
            assert!(third.asked.lock().unwrap().is_empty(), "{state}: R's article was kept");
        }
        shows(&mut app, &gpu, again, state, "opened again");
    }
}

/// 1d case 2: R while reading asks nothing more and says so.
#[test]
fn r_while_reading_asks_nothing_more() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = web_app("web-r-reading", 2560.0, 1400.0, "keepers");
    let (fake, heard, release) = fake(&mut app, &[(LINK, "article")], true);
    ctrl_shift_w(&mut app);
    assert_eq!(heard.recv_timeout(WAIT).unwrap(), LINK);
    press_r(&mut app, true);
    assert_eq!(app.scene.said_text(), Some("Still reading harbour.example…"));
    assert!(heard.recv_timeout(Duration::from_millis(200)).is_err(), "asked nothing more");
    release.unwrap().send(()).unwrap();
    land(&mut app);
    assert!(app.web_reads.1.recv_timeout(Duration::from_millis(200)).is_err(), "no second read");
    let text = drawn(&mut app, &gpu);
    assert!(app.scene.drew("The noon gun"), "{text}");
    assert_eq!(*fake.asked.lock().unwrap(), [LINK]);
}

/// 1d case 3: under LOCAL, R on the LOCAL note and on a page kept from
/// before LOCAL asks nothing, changes nothing shown, and says why.
#[test]
fn r_under_local_asks_nothing() {
    let Some(gpu) = gpu() else { return };
    let said = "LOCAL is on: Delve fetches nothing from the web";
    // The LOCAL note.
    let (mut app, _dir) = web_app("web-r-local", 2560.0, 1400.0, "keepers");
    app.scene.settings.local = true;
    let (fake_a, _heard, _) = fake(&mut app, &[(LINK, "article")], false);
    ctrl_shift_w(&mut app);
    let before = drawn(&mut app, &gpu);
    press_r(&mut app, true);
    assert_eq!(app.scene.said_text(), Some(said));
    assert!(app.web_reads.1.recv_timeout(Duration::from_millis(200)).is_err(), "no read");
    assert!(fake_a.asked.lock().unwrap().is_empty());
    let after = drawn(&mut app, &gpu);
    assert!(after.contains("LOCAL is on: Delve fetches nothing from the web.") && before.contains("LOCAL is on: Delve fetches nothing from the web."), "{after}");
    // A page read before LOCAL was turned on, shown again from the kept page.
    let (mut app, _dir) = web_app("web-r-local-kept", 2560.0, 1400.0, "keepers");
    let (fake_b, _heard, _) = fake(&mut app, &[(LINK, "article")], false);
    ctrl_shift_w(&mut app);
    land(&mut app);
    named(&mut app, NamedKey::Escape);
    app.scene.settings.local = true;
    ctrl_shift_w(&mut app);
    let text = drawn(&mut app, &gpu);
    assert!(app.scene.drew("The noon gun"), "kept: {text}");
    press_r(&mut app, false);
    assert_eq!(app.scene.said_text(), Some(said));
    assert!(app.web_reads.1.recv_timeout(Duration::from_millis(200)).is_err(), "no read");
    assert_eq!(*fake_b.asked.lock().unwrap(), [LINK], "asked only before LOCAL");
    let text = drawn(&mut app, &gpu);
    assert!(app.scene.drew("The noon gun"), "still the kept page: {text}");
}

/// 1d case 6: the palette lists `read link here` and `open link in
/// browser`; the browser row opens the link with no reader and no
/// fetch; both are dimmed and refused as Ctrl+Shift+W is where there's no
/// web link; with the reader open the browser row opens the reader's link.
#[test]
fn the_palette_reads_here_or_opens_the_browser() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = web_app("web-rows", 2560.0, 1400.0, "keepers");
    let (fake_a, _heard, _) = fake(&mut app, &[(LINK, "article")], false);
    // Ctrl+P, then "link".
    key_with(&mut app, Key::Character("p".into()), None, ModifiersState::CONTROL);
    for c in ["l", "i", "n", "k"] {
        key_with(&mut app, Key::Character(c.into()), Some(c), ModifiersState::empty());
    }
    let text = drawn(&mut app, &gpu);
    assert!(app.scene.drew("read link here") && app.scene.drew("open link in browser"), "both rows: {text}");
    named(&mut app, NamedKey::Escape);
    let rows = app.scene.command_rows("link");
    let row = |id: &str| rows.iter().find(|r| r.id == id).unwrap_or_else(|| panic!("{id} listed: {rows:?}")).clone();
    let here = row("core.open_link");
    assert_eq!((here.label.as_str(), here.key.as_str(), here.dimmed), ("read link here", "Ctrl+Shift+W", false));
    let browser = row("core.open_link_browser");
    // (The palette shows "—" for no key.)
    assert_eq!((browser.label.as_str(), browser.key.as_str(), browser.dimmed), ("open link in browser", "—", false));
    assert_eq!(browser.category, "OPEN");
    // The browser row: the link in the browser, no reader, no fetch.
    app.run_palette_action("core.open_link_browser", Instant::now());
    assert_eq!(app.opened_urls, vec![LINK.to_string()]);
    assert!(!app.scene.side_pane_is_open(scene::SidePane::Web), "no reader");
    assert!(app.web_reads.1.recv_timeout(Duration::from_millis(200)).is_err(), "no read");
    assert!(fake_a.asked.lock().unwrap().is_empty(), "asked nothing");
    // `read link here` is Ctrl+Shift+W: the reader, then the browser.
    app.run_palette_action("core.open_link", Instant::now());
    assert!(app.scene.side_pane_is_open(scene::SidePane::Web), "read here opened the reader");
    land(&mut app);
    assert_eq!(app.opened_urls.len(), 1, "no browser yet");
    // With the reader open the browser row opens its link, not the centre's.
    app.scene.go("rates", Instant::now(), true);
    app.run_palette_action("core.open_link_browser", Instant::now());
    assert_eq!(app.opened_urls, vec![LINK.to_string(), LINK.to_string()], "the reader's link");
    assert!(app.scene.side_pane_is_open(scene::SidePane::Web), "the reader stays");
    app.run_palette_action("core.open_link", Instant::now());
    assert_eq!(app.opened_urls.len(), 3, "read here with the reader open: the browser");
    // Not a work, no link, not a web link: both dimmed, both refused.
    for (focus, words) in [
        ("claim", "\"A claim\" has no link to open (a work's link: line)"),
        ("no-link", "\"A work with no link\" has no link to open (a work's link: line)"),
        ("ftp-work", "Only web links open from here (http or https), not \"ftp://x\""),
    ] {
        let (mut app, _dir) = web_app(&format!("web-rows-{focus}"), 2560.0, 1400.0, focus);
        let (fake, _heard, _) = fake(&mut app, &[], false);
        let rows = app.scene.command_rows("link");
        for id in ["core.open_link", "core.open_link_browser"] {
            assert!(rows.iter().find(|r| r.id == id).is_some_and(|r| r.dimmed), "{focus}: {id} dimmed: {rows:?}");
            app.run_palette_action(id, Instant::now());
            assert_eq!(app.scene.said_text(), Some(words), "{focus}: {id}");
            assert!(!app.scene.side_pane_is_open(scene::SidePane::Web), "{focus}: {id}: no reader");
        }
        assert!(app.opened_urls.is_empty(), "{focus}: no browser");
        assert!(fake.asked.lock().unwrap().is_empty(), "{focus}: asked nothing");
    }
}
