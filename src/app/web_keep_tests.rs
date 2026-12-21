//! 10.10b-2d-1: the reader's `C` keeps a copy off the loop. The App runs
//! `web::keep::make` on its own thread with its fetcher and its printer;
//! here both are one fake keeping what it's asked, so no test starts a
//! browser or reaches the network. A test waits for the thread's answer
//! with `recv_timeout`, never `sleep`.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use delve::ingest::{Fetched, Fetcher};
use delve::testdir::TestDir;
use delve::web::keep::MAX_FILE_BYTES;
use delve::web::{Printer, WebPage};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey};

use super::page_mode_tests::{key_with, named};
use super::*;
use crate::scene::web_pane::keep_tests::{chip, drawn, flat, keep_library, press_c, shown, source_end, source_page, source_read, SRC, SRC_FINAL};
use crate::scene::web_pane::tests::{page, read_in, scene_on, LINK, LINK_B};

const WAIT: Duration = Duration::from_secs(20);
const PDF: &[u8] = b"%PDF-1.4\n% a made-up copy\n";
/// `how-the-lighthouse-keepers-kept-time`: the canned article's title.
const NAME: &str = "how-the-lighthouse-keepers-kept-time.pdf";

/// What the fake leaves at the path it's given.
#[derive(Clone, Copy)]
enum Gives {
    Pdf,
    /// A browser's page that isn't a PDF.
    Html,
    /// `%PDF-`, then nothing up to over the limit (a sparse file).
    TooBig,
    Fails,
}

struct Fake {
    gives: Gives,
    asked: Mutex<Vec<String>>,
}

impl Fake {
    fn answer(&self, how: &str, url: &str, out: &Path) -> Result<(), String> {
        self.asked.lock().unwrap().push(format!("{how} {url}"));
        match self.gives {
            Gives::Pdf => fs::write(out, PDF).unwrap(),
            Gives::Html => fs::write(out, "<p>no PDF</p>").unwrap(),
            Gives::TooBig => {
                fs::write(out, PDF).unwrap();
                fs::OpenOptions::new().write(true).open(out).unwrap().set_len(MAX_FILE_BYTES + 1).unwrap();
            }
            Gives::Fails => return Err(format!("chromium made no PDF of {url}")),
        }
        Ok(())
    }
}

impl Printer for Fake {
    fn print_pdf(&self, url: &str, out: &Path) -> Result<(), String> {
        self.answer("print", url, out)
    }
}

impl Fetcher for Fake {
    fn fetch_json(&self, _url: &str, _accept: &str) -> Result<String, String> {
        panic!("keeping asks for no JSON")
    }

    fn fetch_file(&self, url: &str, out: &Path, _max_bytes: u64) -> Result<Fetched, String> {
        self.answer("file", url, out)?;
        Ok(Fetched { status: 200, content_type: "application/pdf".into(), final_url: url.into(), body: Vec::new() })
    }
}

/// `app`'s fetcher and printer, both the one fake.
fn fake(app: &mut App, gives: Gives) -> Arc<Fake> {
    let fake = Arc::new(Fake { gives, asked: Mutex::new(Vec::new()) });
    app.fetcher = fake.clone();
    app.printer = fake.clone();
    fake
}

/// The reader on the source's link, `page` read in it, and the fake.
fn on_source(dir: &TestDir, page: WebPage, gives: Gives) -> (App, Arc<Fake>) {
    let mut app = source_read(dir, 2560.0, 1400.0, page);
    let fake = fake(&mut app, gives);
    (app, fake)
}

/// The reader on the work `keepers`, its article read, and the fake.
fn on_work(dir: &TestDir, gives: Gives) -> (App, Arc<Fake>) {
    let mut scene = scene_on(dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, page("article"));
    let mut app = App::new(scene, sync::Sync::off(Instant::now()), None);
    let fake = fake(&mut app, gives);
    (app, fake)
}

/// Waits for the thread's answer and has the loop's poll land it, as
/// `AppEvent::WebKept` does.
fn land(app: &mut App) {
    let answer = app.web_keeps.1.recv_timeout(WAIT).expect("a keep finished");
    app.web_keeps.0.send(answer).unwrap();
    assert!(app.poll_web_keeps(), "the poll took it");
}

fn undo(app: &mut App) {
    key_with(app, Key::Character("z".into()), None, ModifiersState::CONTROL);
}

fn said(app: &App) -> String {
    app.scene.said_text().unwrap_or_default().to_string()
}

fn record(dir: &TestDir) -> String {
    fs::read_to_string(dir.join("files-web.txt")).unwrap_or_default()
}

fn work_text(dir: &TestDir) -> String {
    fs::read_to_string(dir.join("pages/keepers.md")).unwrap()
}

/// Every name in `files/`, hidden ones too.
fn held(dir: &TestDir) -> Vec<String> {
    fs::read_dir(dir.join("files")).into_iter().flatten().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
}

fn today() -> String {
    delve::clock::local_date(delve::clock::wall())
}

/// Case 1: one request for the App: the link, the page as read, whose it
/// is, and the title the copy is named after.
#[test]
fn c_leaves_one_request() {
    let dir = keep_library("keep-ask");
    let mut scene = std::mem::replace(&mut source_read(&dir, 1440.0, 900.0, source_page("thin")).scene, scene_on(&dir, 1440.0, 900.0, "topic"));
    let press = |scene: &mut Scene| {
        let key = Key::Character("c".into());
        let press = scene::PanePress { key: &key, text: Some("c"), ctrl: false, shift: false, alt: false, now: Instant::now(), paste: &|| None, add: |_, _| {} };
        assert!(scene.side_pane_key(scene::KeyAt::UnderBoxes, &press).is_some());
    };
    press(&mut scene);
    press(&mut scene);
    let keep = scene.take_web_keep().expect("a keep asked for");
    assert_eq!((keep.key.link.as_str(), format!("{:?}", keep.key.what)), (SRC, "Source".to_string()));
    assert_eq!((&keep.title, &keep.page), (&source_page("thin").title, &source_page("thin")), "named after the page's own title");
    assert_eq!(scene.take_web_keep(), None, "a second C asks no more");

    let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
    read_in(&mut scene, page("article"));
    press(&mut scene);
    let keep = scene.take_web_keep().expect("a keep asked for");
    assert_eq!((keep.key.link.as_str(), format!("{:?}", keep.key.what)), (LINK, "Work(\"keepers\")".to_string()));
    assert_eq!((keep.title.as_str(), keep.page), ("Keepers and their clocks", page("article")), "named after the work");
}

/// Case 2: a source's copy: its line, the strip, `↗ copy` on every page
/// citing it; one undo takes the line out and leaves the file.
#[test]
fn a_sources_copy_is_recorded() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("keep-source");
    let (mut app, fake) = on_source(&dir, source_page("article"), Gives::Pdf);
    press_c(&mut app);
    press_c(&mut app);
    land(&mut app);
    assert_eq!(*fake.asked.lock().unwrap(), [format!("print {SRC_FINAL}")], "one print, of the address it redirects to");
    let line = format!("{SRC}\t{NAME}\t{}\n", today());
    assert_eq!(record(&dir), line, "the link as the source line writes it");
    assert_eq!(said(&app), format!("Kept a copy of tides.example as {NAME} · Ctrl+Z undoes"));
    let text = drawn(&mut app.scene, &gpu);
    let (y, m, d) = (&today()[..4], today()[5..7].parse::<usize>().unwrap(), today()[8..].parse::<u32>().unwrap());
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m - 1];
    assert!(text.contains(&flat(&format!("Kept {month} {d} {y} as {NAME} · {} B.", PDF.len()))), "{text}");
    // (10.10b-2d-2: nothing opens by itself; Enter has the chip's place.)
    assert!(app.scene.web_open() && app.opened_urls.is_empty());
    assert!(shown(&app.scene).contains(&("Enter".into(), "read copy".into(), false)));
    press_c(&mut app);
    assert_eq!(said(&app), format!("Already kept as {NAME}"));

    // Ctrl+Z with the reader open: the strip follows the record.
    undo(&mut app);
    assert_eq!(record(&dir), "");
    assert_eq!(fs::read(dir.join("files").join(NAME)).unwrap(), PDF, "the file stays");
    assert!(drawn(&mut app.scene, &gpu).contains("Notkeptyet."));

    // Kept again (the same bytes are already there), and closed: the line,
    // on both pages.
    press_c(&mut app);
    land(&mut app);
    assert_eq!((record(&dir), held(&dir)), (line, vec![NAME.to_string()]), "no second file");
    named(&mut app, NamedKey::Escape);
    for id in ["cited", "also-cited"] {
        app.scene.go(id, Instant::now(), true);
        assert_eq!(source_end(&mut app.scene, &gpu), "↗copy", "{id}");
    }
    undo(&mut app);
    assert_eq!(source_end(&mut app.scene, &gpu), "↗web");
}

/// Case 2: a PDF link's own file is fetched, and text is written; a page
/// with no title is named after its site.
#[test]
fn a_pdf_link_and_text_are_kept_without_a_browser() {
    let dir = keep_library("keep-kinds");
    let (mut app, fake) = on_source(&dir, source_page("pdf"), Gives::Pdf);
    press_c(&mut app);
    land(&mut app);
    assert_eq!(*fake.asked.lock().unwrap(), [format!("file {SRC_FINAL}")]);
    assert!(record(&dir).contains("\ttides.example.pdf\t"), "{}", record(&dir));
    undo(&mut app);
    let (mut app, fake) = on_source(&dir, source_page("text"), Gives::Pdf);
    press_c(&mut app);
    land(&mut app);
    assert!(fake.asked.lock().unwrap().is_empty());
    assert!(record(&dir).contains("\ttides.example.txt\t"), "{}", record(&dir));
}

/// Case 3: a work's copy is its `file:`; one undo takes it off.
#[test]
fn a_works_copy_is_its_file() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("keep-work");
    let before = work_text(&dir);
    let (mut app, _) = on_work(&dir, Gives::Pdf);
    press_c(&mut app);
    land(&mut app);
    let name = "keepers-and-their-clocks.pdf";
    assert!(work_text(&dir).contains(&format!("file: {name}\n")), "{}", work_text(&dir));
    assert_eq!((record(&dir), held(&dir)), (String::new(), vec![name.to_string()]));
    assert!(drawn(&mut app.scene, &gpu).contains(&flat(&format!("Kept as {name} · {} B · the work's file.", PDF.len()))));
    undo(&mut app);
    assert_eq!((work_text(&dir), held(&dir)), (before, vec![name.to_string()]));
    assert!(drawn(&mut app.scene, &gpu).contains("Notkeptyet."));
}

/// The page stops being a work while its link is read: `C` is dimmed, and
/// no strip offers it.
#[test]
fn a_page_that_is_no_work_any_more_offers_no_copy() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("keep-no-work");
    let (mut app, _) = on_work(&dir, Gives::Pdf);
    assert!(drawn(&mut app.scene, &gpu).contains("Notkeptyet."));
    fs::write(dir.join("pages/keepers.md"), work_text(&dir).replace("kind: work\n", "kind: claim\n")).unwrap();
    app.scene.reload();
    let text = drawn(&mut app.scene, &gpu);
    assert!(text.contains("ByM.Arden"), "the reader is still open: {text}");
    assert!(!text.contains("Notkept"), "{text}");
    assert_eq!(chip(&app.scene), ("keep a copy".into(), true));
}

/// Case 4: a keep that fails says why, changes nothing, and `C` acts again.
#[test]
fn a_failed_keep_changes_nothing() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("keep-fails");
    let other = "https://a.example/x\tother.pdf\t2026-12-01\n";
    fs::write(dir.join("files-web.txt"), other).unwrap();
    let before = work_text(&dir);
    for (kind, gives, why) in [
        ("article", Gives::Fails, format!("chromium made no PDF of {SRC_FINAL}")),
        ("article", Gives::Html, format!("The browser made no PDF of {SRC_FINAL}, so nothing was kept")),
        ("pdf", Gives::TooBig, format!("{SRC_FINAL} is more than 50 MiB")),
    ] {
        let (mut app, _) = on_source(&dir, source_page(kind), gives);
        press_c(&mut app);
        land(&mut app);
        assert_eq!(said(&app), format!("Couldn't keep a copy of tides.example: {why}"));
        let text = drawn(&mut app.scene, &gpu);
        assert!(text.contains(&flat(&format!("The copy failed. C tries again. {why}"))), "{why}: {text}");
        assert_eq!((record(&dir).as_str(), held(&dir).len()), (other, 0), "{why}");
        assert_eq!(chip(&app.scene), ("keep a copy".into(), false));
        // R's answer doesn't clear it; C tries again.
        let answer = source_page(kind);
        named(&mut app, NamedKey::Home);
        key_with(&mut app, Key::Character("r".into()), None, ModifiersState::empty());
        let (read, _) = app.web_reads.1.recv_timeout(WAIT).unwrap();
        app.scene.web_read_answered(read, Ok(answer));
        assert!(drawn(&mut app.scene, &gpu).contains("Thecopyfailed."));
        self::fake(&mut app, Gives::Pdf);
        press_c(&mut app);
        land(&mut app);
        assert!(record(&dir).contains(SRC), "kept the second time");
        undo(&mut app);
        fs::remove_file(dir.join("files").join(&held(&dir)[0])).unwrap();
    }
    let (mut app, _) = on_work(&dir, Gives::Fails);
    press_c(&mut app);
    land(&mut app);
    assert_eq!((work_text(&dir), held(&dir).len()), (before, 0));
}

/// Case 4: the link got a copy, or the work a file, while the keep ran:
/// its words, and nothing written.
#[test]
fn a_landing_that_is_refused_writes_nothing() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("keep-refused");
    let (mut app, _) = on_source(&dir, source_page("article"), Gives::Pdf);
    press_c(&mut app);
    let theirs = format!("{SRC}\ttheirs.pdf\t2026-12-01\n");
    fs::write(dir.join("files-web.txt"), &theirs).unwrap();
    land(&mut app);
    assert_eq!((said(&app), record(&dir)), (format!("{SRC} already has the copy theirs.pdf"), theirs));
    assert!(drawn(&mut app.scene, &gpu).contains("theirs.pdfisn'tonthismachine"), "the strip says what the record does");

    let (mut app, _) = on_work(&dir, Gives::Pdf);
    press_c(&mut app);
    let theirs = work_text(&dir).replace("kind: work\n", "kind: work\nfile: theirs.pdf\n");
    fs::write(dir.join("pages/keepers.md"), &theirs).unwrap();
    land(&mut app);
    assert_eq!((said(&app), work_text(&dir)), ("\"Keepers and their clocks\" already has the file theirs.pdf".to_string(), theirs));
}

/// The same when the change on disk moved no stamp (a sync that keeps
/// times): the work's page is read again before its record is written, so
/// the strip says what's there and `C` doesn't offer to try again.
#[test]
fn a_works_keep_lands_on_the_page_as_it_is_on_disk() {
    let Some(gpu) = gpu() else { return };
    for (how, from, to) in [("a file", "kind: work\n", "kind: work\nfile: theirs.pdf\n"), ("no work", "kind: work\n", "kind: claim\n")] {
        let dir = keep_library(&format!("keep-unseen-{}", how.len()));
        fs::create_dir_all(dir.join("files")).unwrap();
        let (mut app, _) = on_work(&dir, Gives::Pdf);
        press_c(&mut app);
        let (path, stamp) = (dir.join("pages/keepers.md"), delve::graph::stamp(&dir));
        let was = fs::metadata(&path).unwrap().modified().unwrap();
        let theirs = work_text(&dir).replacen(from, to, 1);
        fs::write(&path, &theirs).unwrap();
        fs::File::options().write(true).open(&path).unwrap().set_modified(was).unwrap();
        assert_eq!(delve::graph::stamp(&dir), stamp, "the change shows in no stamp");
        land(&mut app);
        assert_eq!(work_text(&dir), theirs, "{how}");
        let text = drawn(&mut app.scene, &gpu);
        assert!(!text.contains("Ctriesagain"), "{how}: {text}");
        assert_eq!(text.contains("theirs.pdfisn'tonthismachine"), how == "a file", "{how}: {text}");
        assert_eq!(chip(&app.scene), ("keep a copy".into(), true), "{how}");
    }
}

/// Case 6: the reader closed, on another link, or the centre moved: the
/// keep lands for what it started with, and one runs at a time.
#[test]
fn a_keep_lands_where_it_started() {
    let Some(gpu) = gpu() else { return };
    for how in ["closed", "another link", "the centre moved", "read again"] {
        let dir = keep_library(&format!("keep-moved-{}", how.len()));
        let (mut app, _) = on_source(&dir, source_page("article"), Gives::Pdf);
        press_c(&mut app);
        match how {
            "closed" => named(&mut app, NamedKey::Escape),
            "the centre moved" => app.scene.go("rates", Instant::now(), true),
            "read again" => key_with(&mut app, Key::Character("r".into()), None, ModifiersState::empty()),
            _ => {
                named(&mut app, NamedKey::Escape);
                app.scene.go("rates", Instant::now(), true);
                read_in(&mut app.scene, WebPage { url: LINK_B.into(), ..page("article") });
                assert!(drawn(&mut app.scene, &gpu).contains("Notkeptyet."), "the strip is its own link's");
                assert_eq!(chip(&app.scene), ("keeping…".into(), true));
                press_c(&mut app);
                assert_eq!(said(&app), "Still keeping a copy of tides.example");
                assert_eq!(app.scene.take_web_keep(), None);
            }
        }
        land(&mut app);
        assert_eq!(said(&app), format!("Kept a copy of tides.example as {NAME} · Ctrl+Z undoes"), "{how}");
        assert_eq!(record(&dir), format!("{SRC}\t{NAME}\t{}\n", today()), "{how}");
        let text = drawn(&mut app.scene, &gpu);
        match how {
            "another link" => assert!(text.contains("Notkeptyet."), "{text}"),
            "closed" => assert_eq!(source_end(&mut app.scene, &gpu), "↗copy"),
            _ => assert!(text.contains("Everypagethatcitesthisexactlink"), "{how}: {text}"),
        }
    }
    // A work's, with the reader closed and the centre elsewhere.
    let dir = keep_library("keep-moved-work");
    let (mut app, _) = on_work(&dir, Gives::Pdf);
    press_c(&mut app);
    named(&mut app, NamedKey::Escape);
    app.scene.go("claim", Instant::now(), true);
    land(&mut app);
    assert!(work_text(&dir).contains("file: keepers-and-their-clocks.pdf\n"));
}

/// Case 6's rule across libraries: the copy is recorded in the one it was
/// asked for in, and the window still runs one keep.
#[test]
fn a_keep_lands_in_its_own_library() {
    let Some(gpu) = gpu() else { return };
    let (dir, other) = (keep_library("keep-lib-a"), keep_library("keep-lib-b"));
    let switch = |app: &mut App, source: bool| {
        let mut scene = if source { source_read(&other, 1440.0, 900.0, source_page("article")).scene } else { on_work(&other, Gives::Pdf).0.scene };
        scene.carry_web_keep(&mut app.scene);
        app.scene = scene;
    };
    // The strip is this library's: not keeping, and no failure of a keep
    // asked for in the other (a source's link, then a work's id and link).
    for source in [true, false] {
        let (mut app, _) = if source { on_source(&dir, source_page("article"), Gives::Fails) } else { on_work(&dir, Gives::Fails) };
        press_c(&mut app);
        switch(&mut app, source);
        let text = drawn(&mut app.scene, &gpu);
        assert!(text.contains("Notkeptyet.") && !text.contains("Abrowserisprinting"), "while it runs: {text}");
        assert_eq!(chip(&app.scene), ("keeping…".into(), true), "still the window's one keep");
        land(&mut app);
        assert!(said(&app).starts_with("Couldn't keep a copy of "), "{}", said(&app));
        let text = drawn(&mut app.scene, &gpu);
        assert!(text.contains("Notkeptyet.") && !text.contains("Thecopyfailed."), "after it failed: {text}");
    }
    let (mut app, _) = on_source(&dir, source_page("article"), Gives::Pdf);
    press_c(&mut app);
    switch(&mut app, true);
    press_c(&mut app);
    assert_eq!(said(&app), "Still keeping a copy of tides.example");
    land(&mut app);
    assert_eq!((record(&dir), record(&other)), (format!("{SRC}\t{NAME}\t{}\n", today()), String::new()));
    assert_eq!(said(&app), format!("Kept a copy of tides.example as {NAME}, in the library it was asked for in"));
    undo(&mut app);
    assert_eq!(said(&app), "Nothing to undo");
}

/// `letter` pressed, or held and repeating, as winit sends it to
/// `key_press`.
fn press(app: &mut App, letter: &str, mods: ModifiersState, repeat: bool) {
    let code = if letter == "c" { KeyCode::KeyC } else { KeyCode::KeyR };
    app.modifiers = mods;
    let text = mods.is_empty().then_some(letter);
    app.key_press(Win::Main, &Key::Character(letter.into()), PhysicalKey::Code(code), text, repeat);
    app.modifiers = ModifiersState::empty();
}

/// A held `C` asks for one keep a press: not again after a failure, not
/// once the page it was held over is read, not when Ctrl lets go first of a
/// held Ctrl+C. A held `R` reads once the same way.
#[test]
fn a_held_key_in_the_reader_acts_once() {
    let none = ModifiersState::empty();
    let dir = keep_library("keep-held");
    let (mut app, _) = on_source(&dir, source_page("article"), Gives::Fails);
    press(&mut app, "c", none, false);
    land(&mut app);
    press(&mut app, "c", none, true);
    assert!(said(&app).starts_with("Couldn't keep a copy of "), "after a failure: {}", said(&app));
    press(&mut app, "c", none, false);
    assert!(said(&app).starts_with("Keeping a copy of "), "a second press tries again: {}", said(&app));
    land(&mut app);

    let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
    assert!(scene.web_link().is_none(), "the reader opened, no browser");
    let read = scene.take_web_read().expect("a read was asked for");
    let mut app = App::new(scene, sync::Sync::off(Instant::now()), None);
    fake(&mut app, Gives::Fails);
    press(&mut app, "c", none, false);
    assert!(said(&app).starts_with("Still reading "), "{}", said(&app));
    app.scene.web_read_answered(read, Ok(page("article")));
    press(&mut app, "c", none, true);
    assert!(!said(&app).starts_with("Keeping"), "the read landed: {}", said(&app));

    let (mut app, _) = on_source(&dir, source_page("article"), Gives::Fails);
    press(&mut app, "c", ModifiersState::CONTROL, false);
    press(&mut app, "c", none, true);
    assert!(!said(&app).starts_with("Keeping"), "Ctrl let go first: {}", said(&app));

    let (mut app, _) = on_source(&dir, source_page("thin"), Gives::Fails);
    press(&mut app, "r", none, false);
    let (read, _) = app.web_reads.1.recv_timeout(WAIT).unwrap();
    app.scene.web_read_answered(read, Err("no answer".into()));
    let before = said(&app);
    press(&mut app, "r", none, true);
    assert_eq!(said(&app), before, "a held R reads once");
}

/// `key` pressed, then held for three repeats.
fn hold(app: &mut App, key: Key, code: KeyCode, mods: ModifiersState) {
    app.modifiers = mods;
    for repeat in [false, true, true, true] {
        app.key_press(Win::Main, &key, PhysicalKey::Code(code), None, repeat);
    }
    app.modifiers = ModifiersState::empty();
}

/// 10.10b-2d-2, case 5: Ctrl+Shift+W held opens the reader and no browser,
/// on a work and on an outlined source; held in the reader, the browser
/// once, and once more on a second press.
#[test]
fn a_held_ctrl_shift_w_opens_once() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("keep-held-w");
    let w = |app: &mut App| hold(app, Key::Character("W".into()), KeyCode::KeyW, ModifiersState::CONTROL | ModifiersState::SHIFT);
    for (focus, link) in [("keepers", LINK), ("cited", SRC)] {
        let mut app = App::new(scene_on(&dir, 2560.0, 1400.0, focus), sync::Sync::off(Instant::now()), None);
        fake(&mut app, Gives::Fails);
        if focus == "cited" {
            app.scene.frame(&gpu, Instant::now());
            assert!(app.scene.keys_to_notes() && app.scene.notes_step(true), "its source is outlined");
        }
        w(&mut app);
        assert!(app.scene.web_open(), "{focus}: {}", said(&app));
        assert!(app.opened_urls.is_empty(), "{focus}: no browser: {:?}", app.opened_urls);
        w(&mut app);
        assert_eq!(app.opened_urls, [link], "{focus}: held in the reader");
        w(&mut app);
        assert_eq!(app.opened_urls, [link, link], "{focus}: let go and pressed again");
    }
}

/// Case 5 and 1: a held Enter opens the chosen link once, or the copy once
/// (a PDF takes the reader's place while the key is down), and an arrow
/// still repeats.
#[test]
fn a_held_enter_opens_once() {
    let Some(gpu) = gpu() else { return };
    let none = ModifiersState::empty();
    let enter = |app: &mut App| hold(app, Key::Named(NamedKey::Enter), KeyCode::Enter, none);
    let dir = keep_library("keep-held-enter");
    let (mut app, _) = on_source(&dir, source_page("article"), Gives::Fails);
    app.scene.resize(560.0, 480.0, 1.0);
    app.scene.frame(&gpu, Instant::now());
    let before = app.scene.web_scroll_for_test();
    hold(&mut app, Key::Named(NamedKey::ArrowDown), KeyCode::ArrowDown, none);
    assert_eq!(app.scene.web_scroll_for_test() - before, 4.0 * 48.0, "a held arrow repeats");
    for _ in 0..40 {
        app.scene.frame(&gpu, Instant::now());
        named(&mut app, NamedKey::Tab);
        if said(&app).ends_with("Enter opens it in your browser") {
            break;
        }
        named(&mut app, NamedKey::ArrowDown);
    }
    enter(&mut app);
    assert_eq!(app.opened_urls.len(), 1, "a chosen link: {:?}", app.opened_urls);
    enter(&mut app);
    assert_eq!(app.opened_urls.len(), 2, "pressed again");

    // The copy, text: its app, once a press.
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(dir.join("files/tides.txt"), "Tides.\n").unwrap();
    fs::write(dir.join("files-web.txt"), format!("{SRC}\ttides.txt\t2026-12-03\n")).unwrap();
    let (mut app, _) = on_source(&dir, source_page("article"), Gives::Fails);
    enter(&mut app);
    enter(&mut app);
    assert_eq!(app.opened_urls.len(), 2, "two presses: {:?}", app.opened_urls);

    // A PDF: the repeats after the reader gave way reach nothing under it.
    delve::pdf::fixture::write_book(&dir.join("files"), "tides.pdf", 3);
    fs::write(dir.join("files-web.txt"), format!("{SRC}\ttides.pdf\t2026-12-03\n")).unwrap();
    let (mut app, _) = on_source(&dir, source_page("article"), Gives::Fails);
    let press = |app: &mut App, repeat: bool| app.key_press(Win::Main, &Key::Named(NamedKey::Enter), PhysicalKey::Code(KeyCode::Enter), None, repeat);
    press(&mut app, false);
    if cfg!(feature = "pdf") {
        for _ in 0..3 {
            app.scene.pdf_wait();
            app.scene.frame(&gpu, Instant::now());
        }
        assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf), "{}", said(&app));
        // (Closed while the key is down: the notes or the map under it.)
        named(&mut app, NamedKey::Escape);
        let (focus, before) = (app.scene.focus.clone(), said(&app));
        press(&mut app, true);
        assert_eq!((&app.scene.focus, said(&app), app.scene.web_open()), (&focus, before, false));
        assert!(app.opened_urls.is_empty() && !app.scene.side_pane_is_open(scene::SidePane::Pdf));
    }
}

/// A box over the reader has the keys: a held letter types there.
#[test]
fn a_held_letter_still_types_in_a_box_over_the_reader() {
    let dir = keep_library("keep-held-box");
    let (mut app, _) = on_source(&dir, source_page("article"), Gives::Fails);
    key_with(&mut app, Key::Character("k".into()), None, ModifiersState::CONTROL);
    for repeat in [false, true, true] {
        press(&mut app, "c", ModifiersState::empty(), repeat);
    }
    assert_eq!(app.scene.find.as_ref().map(|f| f.query().to_string()).as_deref(), Some("ccc"));
}

/// Writing on the work's page when its copy lands: the words are saved
/// after, with the `file:` line, and nothing asks about a change on disk.
#[test]
fn writing_goes_on_when_the_works_copy_lands() {
    let dir = keep_library("keep-writing");
    let (mut app, _) = on_work(&dir, Gives::Pdf);
    press_c(&mut app);
    named(&mut app, NamedKey::Escape);
    key_with(&mut app, Key::Character("e".into()), None, ModifiersState::CONTROL);
    app.scene.edit_with(|edit, text| edit.insert(text, "Typed. "));
    land(&mut app);
    assert!(app.scene.end_edit(), "{}", said(&app));
    let text = work_text(&dir);
    assert!(text.contains("file: keepers-and-their-clocks.pdf\n") && text.contains("Typed."), "{text}");
}

/// 10.10b-2d-3, case 4: a name the library speaks for, its file not here
/// yet, is stepped over, for a source's copy and a work's: one the record
/// lists, a page's `file:`, or a page's text. The trash list's names are
/// free.
#[test]
fn a_keep_leaves_the_names_a_sync_will_bring() {
    let work = "keepers-and-their-clocks.pdf";
    for how in ["the record", "a file line", "a page's text", "two in a row", "the trash list"] {
        for source in [true, false] {
            let dir = keep_library(&format!("keep-spoken-{}-{source}", how.len()));
            let name = if source { NAME } else { work };
            let second = name.replace(".pdf", "-2.pdf");
            let page = |lines: &str, text: &str| fs::write(dir.join("pages/speaks.md"), format!("---\ntitle: Speaks\n{lines}parents:\n  - topic\n---\n{text}\n")).unwrap();
            let listed = |name: &str| format!("https://a.example/x\t{name}\t2026-12-01\n");
            match how {
                "the record" => fs::write(dir.join("files-web.txt"), listed(name)).unwrap(),
                "a file line" => page(&format!("kind: work\nfile: {name}\n"), "A work."),
                "a page's text" => page("", &format!("![[{name}]]")),
                "two in a row" => {
                    fs::write(dir.join("files-web.txt"), listed(name)).unwrap();
                    page("", &format!("![[{second}]]"));
                }
                _ => fs::write(dir.join("files-gone.txt"), format!("{name}\t2026-12-01\n")).unwrap(),
            }
            let (mut app, _) = if source { on_source(&dir, source_page("article"), Gives::Pdf) } else { on_work(&dir, Gives::Pdf) };
            press_c(&mut app);
            land(&mut app);
            let want = match how {
                "two in a row" => name.replace(".pdf", "-3.pdf"),
                "the trash list" => name.to_string(),
                _ => second,
            };
            assert_eq!(held(&dir), std::slice::from_ref(&want), "{how}, source: {source}: {}", said(&app));
            if source {
                assert!(record(&dir).contains(&format!("{SRC}\t{want}\t")), "{how}: {}", record(&dir));
            } else {
                assert!(work_text(&dir).contains(&format!("file: {want}\n")), "{how}: {}", work_text(&dir));
            }
        }
    }
}
