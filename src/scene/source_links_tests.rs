//! 10.10b-2c: a `↗ web` or `↗ copy` link on each source line. Keys go
//! through `App::key_in` and clicks through the scene, and what shows is
//! read off the laid-out lines and the boxes drawn. Nothing fetches: a
//! read is the request left for the App (`take_web_read`), or the one the
//! App's fake fetcher was asked for.

use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use delve::ingest::{Fetched, Fetcher};
use delve::testdir::TestDir;
use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::side_pane::SidePane;
use super::tests::gpu;
use super::web_pane::tests::{ctrl_shift_w, key, library, scene_on, LINK};
use super::Scene;
use crate::app::App;
use crate::gpu::Gpu;
use crate::plex::Rect;

const EBB75: &str = "https://nsarchive2.gwu.edu/NSAEBB/NSAEBB75/";
const ARMS: &str = "https://www.armscontrol.org/act/2017-10/news-briefs/man-who-saved-world-dies-77";
const EBB426: &str = "https://nsarchive2.gwu.edu/NSAEBB/NSAEBB426/";
const BOOK: &str = "https://harbour.example/book";
const COPY: &str = "the-submarines-of-october.pdf";

/// The five source lines: one link (kept), two sites, one site twice, no
/// link, and a PDF page link with a web link.
fn lines() -> [String; 5] {
    [
        format!("\"The Submarines of October\", Electronic Briefing Book No. 75 (Oct 31 2002), {EBB75} [primary / archival] (read: excerpts)"),
        format!("Arms Control Association, {ARMS}, with EBB No. 426, {EBB426} [secondary & archival] (read: full)"),
        "The Quran on Quran.com. https://quran.com/4/171 and https://quran.com/5/73".to_string(),
        "A newspaper piece (the old wp-srv URL failed to fetch) (read: refused)".to_string(),
        format!("Harbour Book, p. 7, {BOOK} (read: full)"),
    ]
}

/// The web reader's library, with `cited` (the five lines, under the work
/// `book-work`, whose file is a PDF), `noted` (a long note with two of
/// them), `cited-work` (a work with a link of its own and one source) and
/// the record naming a copy of the first link, its file here.
fn sources(name: &str) -> TestDir {
    let dir = library(name);
    let put = |id: &str, text: String| fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    let listed: String = lines().iter().map(|l| format!("  - {l}\n")).collect();
    put("book-work", "---\ntitle: Harbour Book\nkind: work\nfile: book.pdf\nparents:\n  - topic\n---\nA work.\n".into());
    put("cited", format!("---\ntitle: Cited\nkind: claim\nparents:\n  - book-work\nsources:\n{listed}---\nBody text.\n"));
    put("noted", format!("---\ntitle: Noted\nlong: true\nparents:\n  - topic\n---\n# Noted\n\nA long note.\n\n## Sources\n\n- {}\n- {}\n", lines()[0], lines()[1]));
    put("cited-work", format!("---\ntitle: Cited work\nkind: work\nlink: {LINK}\nsources:\n  - A review, {BOOK}\nparents:\n  - topic\n---\nA work.\n"));
    fs::create_dir_all(dir.join("files")).unwrap();
    for pdf in ["book.pdf", COPY] {
        delve::pdf::fixture::write_book(&dir.join("files"), pdf, 12);
    }
    fs::write(dir.join("files-web.txt"), format!("{EBB75}\t{COPY}\t2026-12-20\n")).unwrap();
    dir
}

/// Keeps each address it's asked for and answers none.
struct Asked(Mutex<Vec<String>>);

impl Fetcher for Asked {
    fn fetch_json(&self, _url: &str, _accept: &str) -> Result<String, String> {
        panic!("no JSON")
    }

    fn fetch_page(&self, url: &str) -> Result<Fetched, String> {
        self.0.lock().unwrap().push(url.to_string());
        Err("no network in tests".into())
    }
}

/// An App on `dir`, its fetcher the fake.
fn app_on(dir: &TestDir, w: f32, h: f32, focus: &str) -> (App, Arc<Asked>) {
    let mut app = App::new(scene_on(dir, w, h, focus), crate::sync::Sync::off(Instant::now()), None);
    let asked = Arc::new(Asked(Mutex::new(Vec::new())));
    app.fetcher = asked.clone();
    (app, asked)
}

/// Waits for the one read the App started: the address it asked for.
fn asked_for(app: &mut App) -> String {
    let (read, _) = app.web_reads.1.recv_timeout(std::time::Duration::from_secs(20)).expect("a read was started");
    read.url
}

fn press(app: &mut App, name: NamedKey) {
    key(app, Key::Named(name), ModifiersState::empty());
}

/// `text` with no spaces, so it reads the same wherever it wraps.
fn flat(text: &str) -> String {
    text.split_whitespace().collect()
}

/// Source `n`'s line as laid out, with no spaces (`flat`).
fn line(scene: &Scene, n: usize) -> String {
    let notes = scene.notes.as_ref().expect("the notes are laid out");
    let piece = &notes.pieces[notes.sources.expect("a Sources list") + n - 1];
    flat(&piece.lines.iter().map(|l| l.text.as_str()).collect::<String>())
}

/// Source `n`'s line, as laid out, ends in `end`.
fn assert_ends(scene: &Scene, n: usize, end: &str) {
    assert!(line(scene, n).ends_with(&flat(end)), "source {n} ends {end:?}: {}", line(scene, n));
}

/// The links at the source lines' ends, as drawn: `web:LINK`, `copy:NAME`
/// or `pdf:NAME:p. N`, a wrapped one once, with its first box.
fn ends(scene: &Scene) -> Vec<(String, Rect)> {
    let mut out: Vec<(String, Rect)> = Vec::new();
    for (r, what) in scene.test_url_hits() {
        let end = ["web:", "copy:", "pdf:"].iter().any(|p| what.starts_with(p));
        if end && out.last().is_none_or(|(w, _)| *w != what) {
            out.push((what, r));
        }
    }
    out
}

fn end_names(scene: &Scene) -> Vec<String> {
    ends(scene).into_iter().map(|(w, _)| w).collect()
}

/// The end link outlined now: the one whose first box starts where the
/// outline does (a source line's own outline starts left of its words).
fn outlined(scene: &Scene) -> Option<String> {
    let at = scene.notes_target()?.rects[0];
    let (x, y) = (at.x + scene.body_column().0, at.y + scene.text_top());
    ends(scene).into_iter().find(|(_, r)| (r.x - x).abs() < 0.5 && (r.y - y).abs() < 0.5).map(|(w, _)| w)
}

/// Tab, then → until `want` is outlined.
fn step_to(app: &mut App, gpu: &Gpu, want: &str) {
    if !app.scene.notes_have_keys() {
        press(app, NamedKey::Tab);
    }
    for _ in 0..40 {
        app.scene.frame(gpu, Instant::now());
        if outlined(&app.scene).as_deref() == Some(want) {
            return;
        }
        press(app, NamedKey::ArrowRight);
    }
    panic!("→ never reached {want}: {:?}", end_names(&app.scene));
}

fn click_end(app: &mut App, gpu: &Gpu, want: &str) {
    app.scene.frame(gpu, Instant::now());
    let (_, r) = ends(&app.scene).into_iter().find(|(w, _)| w == want).unwrap_or_else(|| panic!("{want} drawn: {:?}", end_names(&app.scene)));
    let s = app.scene.scale;
    let (x, y) = r.mid();
    assert!(app.scene.pointing(x * s, y * s), "a hand over {want}");
    app.scene.click(x * s, y * s, Instant::now());
}

/// The PDF reader is open (once PDFium, on its own thread, has the file).
fn pdf_opens(app: &mut App, gpu: &Gpu) -> bool {
    for _ in 0..3 {
        app.scene.pdf_wait();
        app.scene.frame(gpu, Instant::now());
    }
    app.scene.side_pane_is_open(SidePane::Pdf)
}

/// Case 2: one link is `↗ web` at the line's end, a kept one `↗ copy`, a
/// kept one whose file isn't here `↗ web`, and a line with none is as today.
#[test]
fn one_link_says_web_or_copy_at_the_lines_end() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-one");
    let mut scene = scene_on(&dir, 2560.0, 4000.0, "cited");
    scene.frame(&gpu, Instant::now());
    assert_ends(&scene, 1, "(read: excerpts) ↗ copy");
    assert!(end_names(&scene).contains(&format!("copy:{COPY}")), "{:?}", end_names(&scene));
    assert_eq!(line(&scene, 4), flat(&lines()[3]), "a line with no link is drawn as today");
    // The file gone from this machine: the web page again, with no reload.
    fs::remove_file(dir.join("files").join(COPY)).unwrap();
    scene.frame(&gpu, Instant::now());
    assert_ends(&scene, 1, "(read: excerpts) ↗ web");
    assert!(end_names(&scene).contains(&format!("web:{EBB75}")), "{:?}", end_names(&scene));
    // The link inside the words stays plain text: one box a link.
    assert_eq!(scene.test_url_hits().iter().filter(|(_, w)| w.contains("NSAEBB75")).count(), 1);
}

/// Case 3: two links name their sites, two on one site the last part of
/// their path too, and a kept one beside one that isn't says which is which.
#[test]
fn two_links_name_their_sites() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-two");
    let mut scene = scene_on(&dir, 2560.0, 4000.0, "cited");
    scene.frame(&gpu, Instant::now());
    assert_ends(&scene, 2, "(read: full) ↗ web armscontrol.org ↗ web nsarchive2.gwu.edu");
    assert_ends(&scene, 3, "https://quran.com/5/73 ↗ web quran.com 171 ↗ web quran.com 73");
    fs::write(dir.join("files-web.txt"), format!("{ARMS}\t{COPY}\t2026-12-20\n")).unwrap();
    scene.frame(&gpu, Instant::now());
    assert_ends(&scene, 2, "↗ copy armscontrol.org ↗ web nsarchive2.gwu.edu");
    // (The other link's copy is off the record.)
    assert_ends(&scene, 1, "↗ web");
}

/// Case 4: the page link first, then the web link; → goes source line,
/// page link, web links, next source, ← the same way back, and Enter on the
/// line itself still lights its ticks.
#[test]
fn the_arrows_step_a_line_then_its_links() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-steps");
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    app.scene.frame(&gpu, Instant::now());
    assert_ends(&app.scene, 5, "(read: full) ↗ p. 7 ↗ web");
    press(&mut app, NamedKey::Tab);
    let mut seen = Vec::new();
    for _ in 0..12 {
        press(&mut app, NamedKey::ArrowRight);
        app.scene.frame(&gpu, Instant::now());
        seen.push(outlined(&app.scene).unwrap_or_else(|| "line".into()));
    }
    let web = |l: &str| format!("web:{l}");
    let order = vec![
        "line".to_string(),
        format!("copy:{COPY}"),
        "line".into(),
        web(ARMS),
        web(EBB426),
        "line".into(),
        web("https://quran.com/4/171"),
        web("https://quran.com/5/73"),
        "line".into(),
        "line".into(),
        "pdf:book.pdf:p. 7".into(),
        web(BOOK),
    ];
    assert_eq!(seen, order);
    for back in order.iter().rev().skip(1) {
        press(&mut app, NamedKey::ArrowLeft);
        app.scene.frame(&gpu, Instant::now());
        assert_eq!(&outlined(&app.scene).unwrap_or_else(|| "line".into()), back);
    }
    press(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.source_keyed.wanted(), Some(&1), "the line's own stop lights its ticks");
    assert!(!app.scene.side_pane_is_open(SidePane::Web));
}

/// Case 5: Enter, or a click, on `↗ web` reads exactly that link, under
/// `Source N · web page`; R, the browser and the kept page work as for a
/// work's link; LOCAL asks nothing.
#[test]
fn web_opens_the_reader_on_that_link() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-web");
    let (mut app, asked) = app_on(&dir, 2560.0, 4000.0, "cited");
    step_to(&mut app, &gpu, &format!("web:{EBB426}"));
    press(&mut app, NamedKey::Enter);
    assert!(app.scene.side_pane_is_open(SidePane::Web), "{:?}", app.scene.said_text());
    assert_eq!(asked_for(&mut app), EBB426);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("Source 2 · web page") && !app.scene.drew("Work · web page"), "{}", app.scene.drawn_text());
    assert!(app.scene.drew("Cited"), "the centre's title");

    // A click, on the scene alone: the request it leaves.
    let mut scene = scene_on(&dir, 2560.0, 4000.0, "cited");
    scene.frame(&gpu, Instant::now());
    app.scene = scene;
    click_end(&mut app, &gpu, &format!("web:{BOOK}"));
    let read = app.scene.take_web_read().expect("a read asked for");
    assert_eq!(read.url, BOOK);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("Source 5 · web page"), "{}", app.scene.drawn_text());
    let mut page = super::web_pane::tests::page("article");
    page.url = BOOK.into();
    app.scene.web_read_answered(read, Ok(page));
    // R again, the browser, and the page kept for the link.
    key(&mut app, Key::Character("r".into()), ModifiersState::empty());
    assert_eq!(asked_for(&mut app), BOOK, "R reads it again");
    ctrl_shift_w(&mut app);
    assert_eq!(app.opened_urls, vec![BOOK.to_string()], "the reader's link in the browser");
    assert_eq!(asked.0.lock().unwrap().iter().filter(|u| u.as_str() == BOOK).count(), 1);

    // LOCAL: the note, and no request.
    let mut scene = scene_on(&dir, 2560.0, 4000.0, "cited");
    scene.settings.local = true;
    app.scene = scene;
    click_end(&mut app, &gpu, &format!("web:{BOOK}"));
    assert!(app.scene.side_pane_is_open(SidePane::Web));
    assert_eq!(app.scene.take_web_read(), None);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("LOCAL is on"), "{}", app.scene.drawn_text());
}

/// The same link twice shows the page read last with no second request.
#[test]
fn a_sources_page_read_last_shows_at_once() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-last");
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    click_end(&mut app, &gpu, &format!("web:{BOOK}"));
    let read = app.scene.take_web_read().expect("a read");
    let mut page = super::web_pane::tests::page("article");
    page.url = BOOK.into();
    app.scene.web_read_answered(read, Ok(page));
    press(&mut app, NamedKey::Escape);
    assert!(!app.scene.side_pane_is_open(SidePane::Web));
    click_end(&mut app, &gpu, &format!("web:{BOOK}"));
    assert!(app.scene.side_pane_is_open(SidePane::Web));
    assert_eq!(app.scene.take_web_read(), None, "no second fetch");
}

/// Case 6: `↗ copy` opens the kept file as its chip does, with no request,
/// LOCAL on or off: a PDF in Delve's reader, else the system's app.
#[test]
fn copy_opens_the_kept_file() {
    let Some(gpu) = gpu() else { return };
    for local in [false, true] {
        let dir = sources(&format!("src-copy-{local}"));
        let (mut app, asked) = app_on(&dir, 2560.0, 4000.0, "cited");
        app.scene.settings.local = local;
        step_to(&mut app, &gpu, &format!("copy:{COPY}"));
        press(&mut app, NamedKey::Enter);
        // (Without the PDF feature the system's app has it, as a chip's.)
        if cfg!(feature = "pdf") {
            assert!(pdf_opens(&mut app, &gpu), "local {local}: {:?}", app.scene.said_text());
        }
        assert!(!app.scene.side_pane_is_open(SidePane::Web));
        assert_eq!(app.scene.take_web_read(), None);

        // A copy that isn't a PDF, by a click.
        fs::write(dir.join("files/ebb.html"), "<p>made up</p>").unwrap();
        fs::write(dir.join("files-web.txt"), format!("{EBB75}\tebb.html\t2026-12-20\n")).unwrap();
        app.scene = scene_on(&dir, 2560.0, 4000.0, "cited");
        app.scene.settings.local = local;
        click_end(&mut app, &gpu, "copy:ebb.html");
        assert_eq!(app.scene.take_open_file(), Some(dir.join("files/ebb.html")), "local {local}");
        assert_eq!(app.scene.take_web_read(), None);
        assert!(asked.0.lock().unwrap().is_empty(), "nothing fetched");
    }
}

/// Case 7: the bar's Enter word and the hint line follow what's outlined,
/// and Enter does what each says.
#[test]
fn enters_word_follows_what_is_outlined() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-bar");
    for (what, word) in [("line", "light its ticks"), ("pdf:book.pdf:p. 7", "open PDF"), (&format!("web:{BOOK}"), "read it here"), (&format!("copy:{COPY}"), "read the copy")] {
        let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
        if what == "line" {
            app.scene.frame(&gpu, Instant::now());
            press(&mut app, NamedKey::Tab);
            press(&mut app, NamedKey::ArrowRight);
            app.scene.frame(&gpu, Instant::now());
        } else {
            step_to(&mut app, &gpu, what);
        }
        let (tag, hints) = app.scene.test_mode_hints().expect("the notes' hints");
        assert_eq!(tag, "NOTES");
        assert!(hints.contains(&format!("Enter {word} ")), "{what}: {hints}");
        assert!(app.scene.drew(word), "{what}: the bar says {word:?}: {}", app.scene.drawn_text());
        press(&mut app, NamedKey::Enter);
        let pdf = pdf_opens(&mut app, &gpu);
        let did = (app.scene.source_keyed.wanted().is_some(), app.scene.side_pane_is_open(SidePane::Web), pdf);
        let want = match word {
            "light its ticks" => (true, false, false),
            "read it here" => (false, true, false),
            _ => (false, false, cfg!(feature = "pdf")),
        };
        assert_eq!(did, want, "{what}: ticks, reader, PDF");
    }
}

/// Case 8: Ctrl+Shift+W reads the outlined link, kept or not, a source
/// line's first; a work's own link with nothing outlined; else it says how.
#[test]
fn ctrl_shift_w_reads_the_outlined_source() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-key");
    // A kept link: its web page again, then the browser.
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    step_to(&mut app, &gpu, &format!("copy:{COPY}"));
    ctrl_shift_w(&mut app);
    assert_eq!(asked_for(&mut app), EBB75);
    ctrl_shift_w(&mut app);
    assert_eq!(app.opened_urls, vec![EBB75.to_string()]);
    // A source line: its first link.
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    step_to(&mut app, &gpu, &format!("web:{EBB426}"));
    press(&mut app, NamedKey::ArrowLeft);
    press(&mut app, NamedKey::ArrowLeft);
    ctrl_shift_w(&mut app);
    assert_eq!(asked_for(&mut app), ARMS);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("Source 2 · web page"));
    // Nothing outlined, on a page that cites a link: how to.
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    app.scene.frame(&gpu, Instant::now());
    ctrl_shift_w(&mut app);
    assert_eq!(app.scene.said_text(), Some("Tab to a source's link, then Enter reads it here"));
    assert!(!app.scene.side_pane_is_open(SidePane::Web));
    // The map has the keys again: an outline left in the notes isn't one.
    step_to(&mut app, &gpu, &format!("web:{BOOK}"));
    press(&mut app, NamedKey::Escape);
    ctrl_shift_w(&mut app);
    assert!(!app.scene.side_pane_is_open(SidePane::Web), "nothing is outlined");
    // A page that cites none: today's words. A work: its own link.
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "claim");
    ctrl_shift_w(&mut app);
    assert_eq!(app.scene.said_text(), Some("\"A claim\" has no link to open (a work's link: line)"));
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited-work");
    app.scene.frame(&gpu, Instant::now());
    ctrl_shift_w(&mut app);
    assert_eq!(asked_for(&mut app), LINK);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("Work · web page"));
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited-work");
    step_to(&mut app, &gpu, &format!("web:{BOOK}"));
    ctrl_shift_w(&mut app);
    assert_eq!(asked_for(&mut app), BOOK, "the outlined source's, not the work's");
}

/// Case 8, the palette: its two link rows act on the source outlined when
/// the palette opened, and only then.
#[test]
fn the_palettes_link_rows_act_on_the_outlined_source() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-palette");
    let dimmed = |app: &App, id: &str| app.scene.command_rows("link").iter().find(|r| r.id == id).expect("listed").dimmed;
    let type_link = |app: &mut App, words: &str| {
        key(app, Key::Character("p".into()), ModifiersState::CONTROL);
        for c in words.chars() {
            app.key_in(&Key::Character(c.to_string().into()), Some(&c.to_string()));
        }
        app.scene.frame(&gpu, Instant::now());
    };
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    step_to(&mut app, &gpu, &format!("web:{EBB426}"));
    type_link(&mut app, "read link here");
    assert!(!dimmed(&app, "core.open_link") && !dimmed(&app, "core.open_link_browser"));
    press(&mut app, NamedKey::Enter);
    assert_eq!(asked_for(&mut app), EBB426);
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    step_to(&mut app, &gpu, &format!("copy:{COPY}"));
    type_link(&mut app, "open link in browser");
    press(&mut app, NamedKey::Enter);
    assert_eq!(app.opened_urls, vec![EBB75.to_string()], "the browser row: the link itself");
    // Closed with Esc, or with nothing outlined: dimmed, and nothing opens.
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    step_to(&mut app, &gpu, &format!("web:{BOOK}"));
    type_link(&mut app, "");
    press(&mut app, NamedKey::Escape);
    ctrl_shift_w(&mut app);
    assert!(!app.scene.side_pane_is_open(SidePane::Web), "the outline went with the palette");
    type_link(&mut app, "read link here");
    assert!(dimmed(&app, "core.open_link") && dimmed(&app, "core.open_link_browser"));
    press(&mut app, NamedKey::Enter);
    assert!(!app.scene.side_pane_is_open(SidePane::Web));
    assert_eq!(app.scene.said_text(), Some("Tab to a source's link, then Enter reads it here"));
}

/// A palette row that opens another box (Find) uses up the source kept for
/// the palette: the link rows don't act on it from that box.
#[test]
fn a_row_that_opens_a_box_lets_go_of_the_outlined_source() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-palette-box");
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    step_to(&mut app, &gpu, &format!("web:{EBB426}"));
    key(&mut app, Key::Character("p".into()), ModifiersState::CONTROL);
    for c in "find".chars() {
        app.key_in(&Key::Character(c.to_string().into()), Some(&c.to_string()));
    }
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.web_link_is_here(), "kept while the palette is open");
    assert_eq!(app.scene.command_rows("find").first().map(|r| r.id.to_string()).as_deref(), Some("core.open_find"));
    press(&mut app, NamedKey::Enter);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.modal_is_open(super::Modal::Find), "Find opened");
    assert!(!app.scene.web_link_is_here(), "the source went with the row");
}

/// `↗ web` clicked in the notes beside the PDF desk: the desk closes with
/// its PDF, and the reader has the keys (Esc closes it).
#[test]
fn web_beside_the_pdf_desk_closes_the_desk() {
    let Some(gpu) = gpu() else { return };
    if !cfg!(feature = "pdf") {
        return;
    }
    let dir = sources("src-desk");
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    step_to(&mut app, &gpu, &format!("copy:{COPY}"));
    press(&mut app, NamedKey::Enter);
    assert!(pdf_opens(&mut app, &gpu), "{:?}", app.scene.said_text());
    app.scene.toggle_pdf_cover(Instant::now());
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.pdf_cover_view().is_some(), "the desk is open");
    click_end(&mut app, &gpu, &format!("web:{EBB426}"));
    assert!(app.scene.side_pane_is_open(SidePane::Web), "{:?}", app.scene.said_text());
    assert!(app.scene.pdf_cover_view().is_none(), "the desk closed with its PDF");
    press(&mut app, NamedKey::Escape);
    assert!(!app.scene.web_open(), "Esc reaches the reader");
}

/// Case 9: a long note's source list, in the side panel.
#[test]
fn a_long_notes_sources_have_the_links() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-long");
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "noted");
    app.scene.frame(&gpu, Instant::now());
    assert_ends(&app.scene, 1, "↗ copy");
    assert_ends(&app.scene, 2, "↗ web armscontrol.org ↗ web nsarchive2.gwu.edu");
    step_to(&mut app, &gpu, &format!("web:{ARMS}"));
    press(&mut app, NamedKey::Enter);
    assert_eq!(asked_for(&mut app), ARMS);
}

/// Case 9: page mode's text.
#[test]
fn page_mode_has_the_links() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-pm");
    let (mut app, _) = app_on(&dir, 2560.0, 4000.0, "cited");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.open_page_mode());
    app.scene.frame(&gpu, Instant::now());
    assert!(end_names(&app.scene).contains(&format!("web:{BOOK}")), "{:?}", end_names(&app.scene));
    step_to(&mut app, &gpu, &format!("web:{BOOK}"));
    press(&mut app, NamedKey::Enter);
    assert_eq!(asked_for(&mut app), BOOK);
}

/// Case 9: the page window, by Enter and by a click there.
#[test]
fn the_page_window_has_the_links() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-pw");
    for click in [false, true] {
        let (mut app, _) = app_on(&dir, 2560.0, 1400.0, "cited");
        app.scene.open_page_window(720.0, 1900.0, 1.0);
        app.scene.page_frame(&gpu, Instant::now());
        let hits = |scene: &mut Scene| scene.on_page(|s| ends(s));
        let want = format!("web:{ARMS}");
        let (_, r) = hits(&mut app.scene).into_iter().find(|(w, _)| *w == want).expect("drawn in the page window");
        if click {
            app.scene.on_page(|s| s.click(r.mid().0 * s.scale, r.mid().1 * s.scale, Instant::now()));
            assert_eq!(app.scene.take_web_read().expect("a read").url, ARMS);
        } else {
            press(&mut app, NamedKey::Tab);
            for _ in 0..4 {
                press(&mut app, NamedKey::ArrowRight);
                app.scene.page_frame(&gpu, Instant::now());
            }
            press(&mut app, NamedKey::Enter);
            assert_eq!(asked_for(&mut app), ARMS);
        }
        app.scene.page_frame(&gpu, Instant::now());
        assert!(app.scene.drew("Source 2 · web page"), "{}", app.scene.drawn_text());
    }
}

/// In the smallest window and a short one, → from a source line taller
/// than the notes goes on to its links, each outlined whole in view.
#[test]
fn small_windows_scroll_each_link_into_view() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-small");
    for (w, h) in [(560.0, 480.0), (1440.0, 700.0)] {
        let (mut app, _) = app_on(&dir, w, h, "cited");
        app.scene.frame(&gpu, Instant::now());
        app.scene.scroll_notes(f32::INFINITY);
        app.scene.frame(&gpu, Instant::now());
        app.scene.scroll_notes(-f32::MAX);
        let mut seen = Vec::new();
        press(&mut app, NamedKey::Tab);
        for _ in 0..40 {
            app.scene.frame(&gpu, Instant::now());
            let glass = app.scene.notes_glass_below_props();
            if let Some(what) = outlined(&app.scene) {
                let at = app.scene.test_outlined().unwrap();
                assert!(at.y >= glass.y && at.bottom() <= glass.bottom(), "{w}x{h}: {what} {at:?} whole in {glass:?}");
                if seen.last() != Some(&what) {
                    seen.push(what);
                }
            }
            let was = app.scene.notes_at;
            press(&mut app, NamedKey::ArrowRight);
            if app.scene.notes_at == was {
                press(&mut app, NamedKey::ArrowDown);
            }
        }
        assert_eq!(seen.len(), 7, "{w}x{h}: every link was a stop: {seen:?}");
    }
}

/// A source line taller than the notes: → from it reaches its link with
/// no ↓ first, though the link was below the fold.
#[test]
fn right_from_a_tall_line_reaches_its_link() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-tall");
    let long = format!("{} {BOOK}", "A very long source line with many words in it. ".repeat(30));
    fs::write(dir.join("pages/tall.md"), format!("---\ntitle: Tall\nkind: claim\nparents:\n  - topic\nsources:\n  - {long}\n---\nBody.\n")).unwrap();
    let (mut app, _) = app_on(&dir, 560.0, 480.0, "tall");
    app.scene.frame(&gpu, Instant::now());
    press(&mut app, NamedKey::Tab);
    for _ in 0..8 {
        press(&mut app, NamedKey::ArrowRight);
        if app.scene.notes_at.is_some() {
            break;
        }
        press(&mut app, NamedKey::ArrowDown);
    }
    assert_eq!(app.scene.notes_at, Some(0), "the line is outlined");
    press(&mut app, NamedKey::ArrowRight);
    app.scene.frame(&gpu, Instant::now());
    assert_eq!(outlined(&app.scene), Some(format!("web:{BOOK}")), "{:?}", end_names(&app.scene));
}

/// The narrowest notes: a page link and two web links wrap, none over
/// another or past the column, every word of each drawn; a 200-character
/// link on a site the line has twice names a path part cut with `…`.
#[test]
fn links_wrap_whole_in_the_narrowest_notes() {
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-narrow");
    let long = format!("https://harbour.example/{}", "x".repeat(200 - "https://harbour.example/".len()));
    let text = format!("---\ntitle: Narrow\nkind: claim\nparents:\n  - book-work\nsources:\n  - Harbour Book, p. 7, {ARMS} and {EBB426} (read: full)\n  - Twice, {BOOK} and {long} (read: full)\n---\nBody.\n");
    fs::write(dir.join("pages/narrow.md"), text).unwrap();
    for (w, h) in [(1440.0, 4000.0), (560.0, 4000.0)] {
        let mut scene = scene_on(&dir, w, h, "narrow");
        scene.frame(&gpu, Instant::now());
        assert_ends(&scene, 1, "↗ p. 7 ↗ web armscontrol.org ↗ web nsarchive2.gwu.edu");
        let two = line(&scene, 2);
        let cut = two.rsplit("↗web").next().unwrap();
        assert!(cut.starts_with("harbour.examplex") && cut.ends_with('…') && cut.chars().count() <= 48, "{w}: {two}");
        assert_eq!(ends(&scene).len(), 5, "{w}: {:?}", end_names(&scene));
        let (x, bw) = scene.body_column();
        let boxes: Vec<Rect> = scene.test_url_hits().into_iter().map(|(r, _)| r).collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(a.x >= x && a.right() <= x + bw + 1.0, "{w}: {a:?} in the column");
            for b in &boxes[i + 1..] {
                let over = a.x < b.right() - 0.5 && b.x < a.right() - 0.5 && a.y < b.bottom() - 0.5 && b.y < a.bottom() - 0.5;
                assert!(!over, "{w}: {a:?} over {b:?}");
            }
        }
    }
}

/// The links read 4.5:1 on the ground the notes draw, and the focus edge
/// round one 3:1, in both looks and palettes.
#[test]
fn the_links_and_their_edge_read_on_the_notes_ground() {
    use super::rules_pane::blended_contrast;
    use crate::looks::Style;
    use crate::theme::Palette;
    let Some(gpu) = gpu() else { return };
    let dir = sources("src-contrast");
    for style in [Style::Default, Style::SiliconRig] {
        for palette in [Palette::Dark, Palette::Light] {
            let (mut app, _) = app_on(&dir, 2560.0, 1400.0, "cited");
            app.scene.set_style(style);
            app.scene.set_palette(palette);
            step_to(&mut app, &gpu, &format!("web:{EBB426}"));
            let quads = app.scene.frame(&gpu, Instant::now());
            let (_, r) = ends(&app.scene).into_iter().find(|(w, _)| w.ends_with(EBB426)).unwrap();
            let (mx, my) = r.mid();
            // What's filled under the link, outlined: the notes' ground only.
            let under = quads.iter().rfind(|q| q.picture.is_none() && q.segment.is_none() && q.gradient.is_none() && q.shape[1] == 0.0 && !q.feather && q.camera == 0 && q.tint[3] > 0.999 && q.rect[0] <= mx && q.rect[1] <= my && q.rect[0] + q.rect[2] >= mx && q.rect[1] + q.rect[3] >= my).expect("a ground");
            let ground = [0, 1, 2].map(|i| (under.tint[i] * 255.0).round() as u8);
            let t = &app.scene.theme;
            let ratio = |ink| blended_contrast(ink, ground, 1.0, ground);
            assert!(ratio(t.link) >= 4.5, "{style:?} {palette:?}: link {:.2}", ratio(t.link));
            assert!(ratio(t.focus) >= 3.0, "{style:?} {palette:?}: edge {:.2}", ratio(t.focus));
        }
    }
}
