//! 10.10b-2d-2: the reader around a kept copy. Enter reads it, the strip
//! and the bar say so, and the notes for pages the reader can't show offer
//! `C` (a held key's one press: `src/app/web_keep_tests.rs`). No test
//! starts a browser or fetches; what shows is read off what the frame drew.

use std::fs;
use std::path::Path;
use std::time::Instant;

use delve::testdir::TestDir;
use delve::web::WebPage;
use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::super::side_pane::SidePane;
use super::super::tests::gpu;
use super::keep_tests::{app_with, drawn, flat, keep_library, press_c, shown, source_page, source_read, strip, SRC};
use super::tests::{ctrl_shift_w, key, page, read_in, scene_on, LINK, LINK_B};
use super::OpenedFor;
use crate::app::App;
use crate::gpu::Gpu;

const PDF: &str = "tide-tables.pdf";
const TXT: &str = "tide-tables.txt";
/// The canned article's one link.
const SOUND: &str = "https://harbour.example/notes/sound-delay";

/// Puts `name` in `files/`: a real PDF, or text.
fn put_file(dir: &Path, name: &str) {
    fs::create_dir_all(dir.join("files")).unwrap();
    if name.ends_with(".pdf") {
        delve::pdf::fixture::write_book(&dir.join("files"), name, 3);
    } else {
        fs::write(dir.join("files").join(name), "Lights to be shown from sunset.\n").unwrap();
    }
}

/// `SRC`'s copy, or the work `keepers`'s file, is `name`; the file itself
/// only when `here`.
fn keep_as(dir: &TestDir, work: bool, name: &str, here: bool) {
    if work {
        let path = dir.join("pages/keepers.md");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(path, text.replace("kind: work\n", &format!("kind: work\nfile: {name}\n"))).unwrap();
    } else {
        fs::write(dir.join("files-web.txt"), format!("{SRC}\t{name}\t2026-12-03\n")).unwrap();
    }
    if here {
        put_file(dir, name);
    }
}

/// The reader on the source's link, or on the work `keepers`'s, `kind` read.
fn read_on(dir: &TestDir, work: bool, w: f32, h: f32, kind: &str) -> App {
    if !work {
        return source_read(dir, w, h, source_page(kind));
    }
    let mut scene = scene_on(dir, w, h, "keepers");
    read_in(&mut scene, page(kind));
    app_with(scene)
}

fn named(app: &mut App, k: NamedKey) {
    key(app, Key::Named(k), ModifiersState::empty());
}

fn opened(app: &mut App) -> Vec<String> {
    std::mem::take(&mut app.opened_urls)
}

fn said(app: &App) -> &str {
    app.scene.said_text().unwrap_or_default()
}

/// A PDF's worker answered, and what it opened shows.
fn pdf_lands(app: &mut App, gpu: &Gpu) -> bool {
    for _ in 0..3 {
        app.scene.pdf_wait();
        app.scene.frame(gpu, Instant::now());
    }
    app.scene.side_pane_is_open(SidePane::Pdf)
}

/// The bank as drawn: each cap's keys and word, `(dim)` after a dimmed one.
fn bank(app: &mut App, gpu: &Gpu) -> Vec<String> {
    app.scene.frame(gpu, Instant::now());
    shown(&app.scene).into_iter().map(|(keys, word, dim)| format!("{keys}: {word}{}", if dim { " (dim)" } else { "" })).collect()
}

/// Tab until a link is chosen: the article's one link, scrolled into view.
fn choose_link(app: &mut App, gpu: &Gpu) {
    for _ in 0..60 {
        app.scene.frame(gpu, Instant::now());
        named(app, NamedKey::Tab);
        if app.scene.web_chosen().is_some() {
            return;
        }
        named(app, NamedKey::ArrowDown);
    }
    panic!("no link to choose");
}

/// Case 1: nothing chosen, Enter opens the copy as its chip does: a PDF in
/// the PDF reader (the web reader gone), text in its own app (the reader
/// stays). For a source and a work; LOCAL on, and before the page is read.
#[test]
fn enter_reads_the_copy() {
    let Some(gpu) = gpu() else { return };
    for work in [false, true] {
        for (n, name) in [PDF, TXT].into_iter().enumerate() {
            let dir = keep_library(&format!("copy-enter-{work}-{n}"));
            keep_as(&dir, work, name, true);
            for state in ["read", "local", "reading"] {
                let mut app = if state == "reading" {
                    let mut scene = scene_on(&dir, 2560.0, 1400.0, if work { "keepers" } else { "cited" });
                    if work {
                        scene.open_web(LINK.into(), OpenedFor::Work);
                    } else {
                        scene.open_web(SRC.into(), OpenedFor::Source(1));
                    }
                    app_with(scene)
                } else {
                    read_on(&dir, work, 2560.0, 1400.0, "article")
                };
                app.scene.settings.local = state == "local";
                app.scene.frame(&gpu, Instant::now());
                named(&mut app, NamedKey::Enter);
                let what = format!("work {work}, {name}, {state}: {}", said(&app));
                if name == PDF && cfg!(feature = "pdf") {
                    assert!(pdf_lands(&mut app, &gpu), "{what}");
                    assert!(!app.scene.web_open(), "the PDF has the reader's place, {what}");
                    assert!(opened(&mut app).is_empty(), "{what}");
                } else {
                    assert_eq!(opened(&mut app), [dir.join("files").join(name).display().to_string()], "{what}");
                    assert!(app.scene.web_open(), "{what}");
                }
            }
        }
    }
}

/// Case 1: Tab's link first, then (a scroll or Esc lets go of it) the copy.
#[test]
fn a_chosen_link_comes_before_the_copy() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("copy-link-first");
    keep_as(&dir, false, TXT, true);
    let copy = dir.join("files").join(TXT).display().to_string();
    for let_go in [NamedKey::ArrowUp, NamedKey::Escape] {
        let mut app = read_on(&dir, false, 2560.0, 1400.0, "article");
        choose_link(&mut app, &gpu);
        named(&mut app, NamedKey::Enter);
        assert_eq!(opened(&mut app), [SOUND], "the link, not the copy");
        named(&mut app, let_go);
        assert!(app.scene.web_open() && app.scene.web_chosen().is_none(), "{let_go:?}");
        named(&mut app, NamedKey::Enter);
        assert_eq!(opened(&mut app), [copy.as_str()], "{let_go:?}");
    }
    // Ctrl+Shift+W is still the web page's, and R reads it again.
    let mut app = read_on(&dir, false, 2560.0, 1400.0, "article");
    ctrl_shift_w(&mut app);
    assert_eq!(opened(&mut app), [SRC]);
    app.scene.web_again();
    assert!(app.scene.take_web_read().is_some(), "R asks for the page");
    assert!(drawn(&mut app.scene, &gpu).contains("Enterreadsit."), "the strip stays");
}

/// Case 2: no copy, one still being made, one that failed, or one whose
/// file isn't here: Enter opens nothing, and only the last says why.
#[test]
fn enter_with_nothing_to_read_opens_nothing() {
    let Some(gpu) = gpu() else { return };
    for work in [false, true] {
        for state in ["none", "keeping", "failed", "not here", "no such name"] {
            let dir = keep_library(&format!("copy-none-{work}-{}", state.len()));
            match state {
                "not here" => keep_as(&dir, work, PDF, false),
                // (A name `files/` can't have: no chip opens it.)
                "no such name" => {
                    keep_as(&dir, work, "../README.md", false);
                    fs::create_dir_all(dir.join("files")).unwrap();
                }
                _ => {}
            }
            let mut app = read_on(&dir, work, 2560.0, 1400.0, "article");
            if matches!(state, "keeping" | "failed") {
                app.scene.web_keep();
                let keep = app.scene.take_web_keep().expect("a keep asked for");
                if state == "failed" {
                    app.scene.web_keep_answered(keep, Err("no browser".into()));
                }
            }
            app.scene.frame(&gpu, Instant::now());
            let before = said(&app).to_string();
            named(&mut app, NamedKey::Enter);
            assert!(!pdf_lands(&mut app, &gpu) && opened(&mut app).is_empty() && app.scene.web_open(), "work {work}, {state}");
            if state == "not here" {
                assert_eq!(said(&app), format!("Its copy {PDF} isn't on this machine yet: sync brings it"), "work {work}");
            } else if state != "no such name" {
                assert_eq!(said(&app), before, "work {work}, {state}");
            }
            assert!(!drawn(&mut app.scene, &gpu).contains("Enterreads"), "work {work}, {state}: nothing offers it");
        }
    }
}

/// Case 2's rule: a keep running for another link leaves this one's Enter.
#[test]
fn another_links_keep_leaves_enter_alone() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("copy-other-keep");
    keep_as(&dir, false, TXT, true);
    let mut app = read_on(&dir, true, 2560.0, 1400.0, "article");
    press_c(&mut app);
    named(&mut app, NamedKey::Escape);
    app.scene.go("cited", Instant::now(), true);
    app.scene.open_web(SRC.into(), OpenedFor::Source(1));
    assert!(bank(&mut app, &gpu).contains(&"Enter: read copy".to_string()));
    named(&mut app, NamedKey::Enter);
    assert_eq!(opened(&mut app), [dir.join("files").join(TXT).display().to_string()]);
}

/// Case 3: the strip's last words, the bank and the hint line.
#[test]
fn the_strip_the_bar_and_the_hints_say_enter() {
    let Some(gpu) = gpu() else { return };
    for work in [false, true] {
        let dir = keep_library(&format!("copy-bar-{work}"));
        keep_as(&dir, work, TXT, true);
        let mut app = read_on(&dir, work, 2560.0, 1400.0, "article");
        let text = drawn(&mut app.scene, &gpu);
        let whose = if work { "thework'sfile.Enterreadsit." } else { "Everypagethatcitesthisexactlinkshowsthecopy.Enterreadsit." };
        assert!(text.contains(whose), "{text}");
        assert_eq!(bank(&mut app, &gpu), ["↑ ↓ PgUp: scroll", "Tab: link", "Enter: read copy", "Ctrl+Shift+W: browser", "Esc: back"]);
        assert_eq!(app.scene.mode_hints().unwrap().1, "↑↓ scroll · Tab link · Enter read copy · Ctrl+Shift+W browser · Esc back");
        press_c(&mut app);
        assert!(said(&app).contains(TXT), "C still says it has one: {}", said(&app));
        choose_link(&mut app, &gpu);
        assert_eq!(bank(&mut app, &gpu)[2], "Enter: open link");
        assert_eq!(app.scene.mode_hints().unwrap().1, "↑↓ scroll · Tab link · Enter open link · Ctrl+Shift+W browser · Esc back");
        named(&mut app, NamedKey::Escape);
        assert_eq!(bank(&mut app, &gpu)[2], "Enter: read copy");

        // The file gone from this machine: the dimmed C, no Enter.
        fs::remove_file(dir.join("files").join(TXT)).unwrap();
        assert_eq!(bank(&mut app, &gpu), ["↑ ↓ PgUp: scroll", "Tab: link", "C: keep a copy (dim)", "Ctrl+Shift+W: browser", "Esc: back"]);
        assert_eq!(app.scene.mode_hints().unwrap().1, "↑↓ scroll · Tab link · Ctrl+Shift+W browser · Esc back");
    }
}

/// The article's draw comes after the bar's: one that lets go of the
/// chosen link (the window made small) asks for one more frame, whose bar
/// says what Enter does now, and for none after it.
#[test]
fn the_bar_follows_a_link_the_draw_let_go() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("copy-let-go");
    keep_as(&dir, false, TXT, true);
    let mut app = read_on(&dir, false, 2560.0, 1400.0, "article");
    choose_link(&mut app, &gpu);
    assert_eq!(bank(&mut app, &gpu)[2], "Enter: open link");
    let now = Instant::now();
    assert_eq!(app.scene.web_bar_due(now), None, "the link still chosen: no frame due");
    app.scene.resize(560.0, 480.0, 1.0);
    app.scene.frame(&gpu, now);
    assert!(app.scene.web_chosen().is_none(), "the link is out of view");
    assert_eq!(app.scene.next_frame(now), Some(now), "the bar is due again");
    assert!(bank(&mut app, &gpu).contains(&"Enter: read copy".to_string()));
    assert_eq!(app.scene.web_bar_due(now), None, "once");
}

/// The same with the reader in the page window: it asks the main window
/// for a frame once, not at every draw of its own, since a main window
/// nobody can see may not draw for a long while.
#[test]
fn the_page_window_asks_for_the_bar_once() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("copy-let-go-page");
    keep_as(&dir, false, TXT, true);
    let mut app = read_on(&dir, false, 2560.0, 1400.0, "article");
    choose_link(&mut app, &gpu);
    app.scene.open_page_window(560.0, 480.0, 1.0);
    app.scene.page_frame(&gpu, Instant::now());
    assert!(app.scene.web_chosen().is_none(), "the link is out of view");
    assert!(app.scene.web_bar_asked(), "the main window's bar is due");
    for _ in 0..2 {
        app.scene.page_frame(&gpu, Instant::now());
        assert!(!app.scene.web_bar_asked(), "asked for once, with no main frame since");
    }
    assert!(bank(&mut app, &gpu).contains(&"Enter: read copy".to_string()), "the main window's next frame says it");
}

/// Case 3 at 560x480: PgUp goes, then `link Tab`, then R; Enter and `back`
/// stay. The strip shows whole.
#[test]
fn a_small_bar_keeps_enter_and_back() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("copy-small");
    keep_as(&dir, false, TXT, true);
    for kind in ["article", "thin"] {
        let mut app = read_on(&dir, false, 560.0, 480.0, kind);
        let (_, text) = strip(&mut app.scene, &gpu, "Kept Dec 3 2026");
        assert!(text.iter().map(|(w, _)| flat(w)).collect::<String>().ends_with("Enterreadsit."), "{kind}: {text:?}");
        let now = bank(&mut app, &gpu);
        assert!(now.contains(&"Enter: read copy".to_string()), "{kind}: {now:?}");
        assert_eq!(now.last().map(String::as_str), Some("Esc: back"), "{kind}");
        assert_eq!(now[0], "↑ ↓: scroll", "{kind}: PgUp went first");
        assert!(app.scene.caps.iter().all(|c| c.rect.right() <= 560.0), "{kind}: {:?}", app.scene.caps);
        let mut groups = app.scene.bar_groups();
        let keys = |groups: &[super::super::bar::BarGroup]| -> Vec<String> {
            groups[0].items.iter().filter_map(|i| if let super::super::bar::Item::Btn(b) = i { Some(b.keys.join(" ")) } else { None }).collect()
        };
        let mut left: Vec<&str> = vec!["↑ ↓", "Tab", "Enter", "Ctrl+Shift+W", "R", "Esc"];
        if kind == "article" {
            left.retain(|k| *k != "R");
        }
        for drop in ["PgUp", "Tab", "R"] {
            if drop == "R" && kind == "article" {
                continue;
            }
            assert!(super::super::bar::drop_one(&mut groups));
            left.retain(|k| *k != drop);
            assert_eq!(keys(&groups), left, "{kind}: {drop} went");
        }
    }
}

const THIN: &str = "CkeepsitasaPDFinstead(abrowserprintsthepage,scriptsandall),thenEnterreadsit.";
const FILE: &str = "Ckeepsthefile,thenEnterreadsit.";

/// Case 4: a thin page's note and a PDF link's offer `C`, as a key chip,
/// and no strip says it too; the strip and no offer once `C` was pressed.
#[test]
fn the_notes_offer_c() {
    let Some(gpu) = gpu() else { return };
    for work in [false, true] {
        for (kind, offer) in [("thin", THIN), ("pdf", FILE)] {
            let what = format!("work {work}, {kind}");
            let dir = keep_library(&format!("copy-note-{work}-{kind}"));
            let mut app = read_on(&dir, work, 2560.0, 1400.0, kind);
            let text = drawn(&mut app.scene, &gpu);
            assert!(text.contains(offer), "{what}: {text}");
            assert!(!text.contains("Notkept"), "{what}: {text}");
            let note = app.scene.web_note().expect("a note");
            assert!(note.lines.iter().any(|l| l.starts_with("`C` ") && l.contains("`Enter`")), "{what}: both keys are chips");
            assert!(note.lines.last().unwrap().starts_with("`Ctrl+Shift+W`"), "{what}: the browser line is last");
            assert!(bank(&mut app, &gpu).contains(&"C: keep a copy".to_string()), "{what}");

            press_c(&mut app);
            let text = drawn(&mut app.scene, &gpu);
            assert!(text.contains("Keepingacopy…") && !text.contains(offer), "{what}, keeping: {text}");
            // (The App's own keep fails with no browser; R and Enter later,
            // a kept file: the strip, and still no offer.)
            let mut app = read_on(&dir, work, 2560.0, 1400.0, kind);
            app.scene.web_keep();
            let keep = app.scene.take_web_keep().unwrap();
            app.scene.web_keep_answered(keep, Err("no browser".into()));
            let text = drawn(&mut app.scene, &gpu);
            assert!(text.contains("Thecopyfailed.Ctriesagain.") && !text.contains(offer), "{what}, failed: {text}");

            let mut app = read_on(&dir, work, 2560.0, 1400.0, kind);
            app.scene.settings.local = true;
            let text = drawn(&mut app.scene, &gpu);
            assert!(text.contains("Notkept.LOCALison") && !text.contains(offer), "{what}, LOCAL: {text}");

            keep_as(&dir, work, TXT, true);
            let mut app = read_on(&dir, work, 2560.0, 1400.0, kind);
            let text = drawn(&mut app.scene, &gpu);
            assert!(text.contains("Enterreadsit.") && !text.contains(offer), "{what}, kept: {text}");
        }
    }
    // A note with nothing to keep offers nothing.
    let dir = keep_library("copy-note-none");
    for kind in ["cloudflare", "dead", "401", "other"] {
        let text = drawn(&mut read_on(&dir, false, 2560.0, 1400.0, kind).scene, &gpu);
        assert!(!text.contains("Ckeeps"), "{kind}: {text}");
    }
}

/// The thin note shows whole in the smallest window, in both palettes'
/// layout (one).
#[test]
fn the_thin_note_shows_whole_in_a_small_window() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("copy-note-small");
    let mut app = read_on(&dir, false, 560.0, 480.0, "thin");
    app.scene.frame(&gpu, Instant::now());
    let open = app.scene.docs.web.open.as_ref().unwrap();
    assert!(open.scroll_max <= 0.5, "nothing of it is below the fold: {}", open.scroll_max);
}

/// Case 4: an archive.org item read as its full text says what it is.
#[test]
fn an_archive_item_says_it_is_the_full_text() {
    let Some(gpu) = gpu() else { return };
    for work in [false, true] {
        let dir = keep_library(&format!("copy-archive-{work}"));
        let item = |url: &str| WebPage { url: url.into(), full_text: true, site: "archive.org".into(), title: "The Bohemian Jinks".into(), ..page("text") };
        let open = || {
            if work {
                let mut scene = scene_on(&dir, 2560.0, 1400.0, "rates");
                read_in(&mut scene, item(LINK_B));
                app_with(scene)
            } else {
                source_read(&dir, 2560.0, 1400.0, item(SRC))
            }
        };
        let mut app = open();
        let text = drawn(&mut app.scene, &gpu);
        assert!(text.contains(&flat("archive.org item: showing its full-text file, not the viewer page. C keeps the text in files/.")), "{text}");
        assert!(!text.contains("Notkept") && text.contains("archive.org·fulltext"), "{text}");
        assert_eq!(said(&app), "Reading The Bohemian Jinks (archive.org full text)");
        app.scene.settings.local = true;
        assert!(drawn(&mut app.scene, &gpu).contains("Notkept.LOCALison"));
        let mut app = open();
        press_c(&mut app);
        assert!(!drawn(&mut app.scene, &gpu).contains("archive.orgitem:"));
    }
}

/// What Just changed says when such a page opens: that `C` keeps it, only
/// while it would.
#[test]
fn opening_a_page_the_reader_cant_show_says_c_keeps_it() {
    let dir = keep_library("copy-said");
    let words = page("thin").words;
    assert_eq!(said(&read_on(&dir, false, 2560.0, 1400.0, "thin")), format!("{words} words: C keeps it as a PDF"));
    assert_eq!(said(&read_on(&dir, true, 2560.0, 1400.0, "pdf")), "A PDF link: C keeps the file");
    keep_as(&dir, false, TXT, true);
    assert!(!said(&read_on(&dir, false, 2560.0, 1400.0, "thin")).contains("C keeps"));
}
