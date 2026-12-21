//! 10.10b-2d-1: `C` in the web reader keeps a copy (the scene half; the
//! thread and the landing through the App are in
//! `src/app/web_keep_tests.rs`). No test starts a browser or fetches: a
//! keep is the request the scene leaves, and what shows is read off what
//! the frame drew (the strip's words, the bar's chips).

use std::fs;
use std::time::Instant;

use delve::testdir::TestDir;
use delve::web::WebPage;
use winit::keyboard::{Key, ModifiersState};

use super::super::bar::Item;
use super::super::tests::gpu;
use super::super::Scene;
use super::tests::{key, library, page, scene_on};
use super::OpenedFor;
use crate::app::App;
use crate::gpu::Gpu;
use crate::looks::Style;
use crate::theme::Palette;

/// The source's link, as its line writes it, and where it redirects.
pub(crate) const SRC: &str = "https://tides.example/tables";
pub(crate) const SRC_FINAL: &str = "https://www.tides.example/history/tables";

/// `tests.rs`'s library, with two claims citing `SRC` and `filed`, a work
/// whose `file:` is set.
pub(crate) fn keep_library(name: &str) -> TestDir {
    let dir = library(name);
    let put = |id: &str, text: String| fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    for (id, title) in [("cited", "Cited"), ("also-cited", "Also cited")] {
        put(id, format!("---\ntitle: {title}\nkind: claim\nsources:\n  - Tide tables, {SRC} (read: full)\nparents:\n  - topic\n---\nA claim.\n"));
    }
    put("filed", "---\ntitle: A filed work\nkind: work\nlink: https://filed.example/x\nfile: filed.pdf\nparents:\n  - topic\n---\nA work.\n".into());
    dir
}

/// `kind`'s canned page (`tests.rs`), as read from the source's link.
pub(crate) fn source_page(kind: &str) -> WebPage {
    WebPage { url: SRC.into(), final_url: SRC_FINAL.into(), ..page(kind) }
}

/// The reader open on `cited`'s source line, `page` read in it.
pub(crate) fn source_read(dir: &TestDir, w: f32, h: f32, page: WebPage) -> App {
    let mut scene = scene_on(dir, w, h, "cited");
    scene.open_web(SRC.into(), OpenedFor::Source(1));
    let read = scene.take_web_read().expect("a read was asked for");
    scene.web_read_answered(read, Ok(page));
    app_with(scene)
}

pub(crate) fn app_with(scene: Scene) -> App {
    App::new(scene, crate::sync::Sync::off(Instant::now()), None)
}

pub(crate) fn press_c(app: &mut App) {
    key(app, Key::Character("c".into()), ModifiersState::empty());
}

/// What the frame drew, with no spaces, so it reads the same wherever it
/// wraps.
pub(crate) fn drawn(scene: &mut Scene, gpu: &Gpu) -> String {
    scene.frame(gpu, Instant::now());
    flat(&scene.drawn_text())
}

pub(crate) fn flat(text: &str) -> String {
    text.split_whitespace().collect()
}

/// The end of the centre's first source line as laid out, with no spaces.
pub(crate) fn source_end(scene: &mut Scene, gpu: &Gpu) -> String {
    scene.frame(gpu, Instant::now());
    let notes = scene.notes.as_ref().expect("the notes are laid out");
    let line: String = notes.pieces[notes.sources.expect("a Sources list")].lines.iter().map(|l| l.text.as_str()).collect();
    flat(&line).split_once("(read:full)").expect("the source line").1.to_string()
}

/// The chips the frame drew: each one's keys, word, and whether it's dim.
pub(crate) fn shown(scene: &Scene) -> Vec<(String, String, bool)> {
    let web = scene.bar_shown.iter().find(|g| g.tag == "WEB").expect("a WEB bank");
    web.items
        .iter()
        .filter_map(|i| match i {
            Item::Btn(b) => Some((b.keys.join(" "), b.word.clone(), b.dim)),
            _ => None,
        })
        .collect()
}

fn words(scene: &Scene) -> Vec<String> {
    shown(scene).into_iter().map(|(_, w, _)| w).collect()
}

/// The `C` chip as drawn: its word, and whether it's dim.
pub(crate) fn chip(scene: &Scene) -> (String, bool) {
    shown(scene).into_iter().find(|(k, ..)| k == "C").map(|(_, w, dim)| (w, dim)).expect("a C chip")
}

/// Case 1: not kept, then `C`: the strip and the chip say keeping, and a
/// second `C` says so again.
#[test]
fn c_says_it_is_keeping_a_copy() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("keep-c");
    for kind in ["article", "thin", "pdf", "text"] {
        let mut app = source_read(&dir, 2560.0, 1400.0, source_page(kind));
        let text = drawn(&mut app.scene, &gpu);
        // (A thin page's and a PDF link's offer is in the note, 10.10b-2d-2.)
        let noted = matches!(kind, "thin" | "pdf");
        assert_eq!(text.contains("Notkeptyet.") && text.contains("Ckeepsacopyinfiles/"), !noted, "{kind}: {text}");
        assert_eq!(chip(&app.scene), ("keep a copy".into(), false), "{kind}");
        press_c(&mut app);
        assert_eq!(app.scene.said_text(), Some("Keeping a copy of tides.example…"), "{kind}");
        let text = drawn(&mut app.scene, &gpu);
        assert!(text.contains("Keepingacopy…") && !text.contains("Notkeptyet."), "{kind}: {text}");
        assert_eq!(chip(&app.scene), ("keeping…".into(), true), "{kind}");
        press_c(&mut app);
        assert_eq!(app.scene.said_text(), Some("Still keeping a copy of tides.example"), "{kind}");
    }
}

/// Case 5: where `C` keeps nothing, what it says; the chip is dimmed.
#[test]
fn c_says_why_it_keeps_nothing() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("keep-nothing");
    let said = |app: &mut App, want: &str, state: &str| {
        app.scene.frame(&gpu, Instant::now());
        if state == "kept" {
            // (With the copy here, Enter has the chip's place, 10.10b-2d-2.)
            assert_eq!(words(&app.scene)[2], "read copy");
        } else {
            assert_eq!(chip(&app.scene), ("keep a copy".into(), true), "{state}: the chip is dimmed");
        }
        press_c(app);
        assert_eq!(app.scene.said_text(), Some(want), "{state}");
        assert!(!drawn(&mut app.scene, &gpu).contains("Keepingacopy…"), "{state}");
    };
    let open = |focus: &str, link: &str, opened: OpenedFor| {
        let mut scene = scene_on(&dir, 2560.0, 1400.0, focus);
        scene.open_web(link.into(), opened);
        scene
    };
    // Still reading, and a fetch that failed.
    let mut app = app_with(open("cited", SRC, OpenedFor::Source(1)));
    let read = app.scene.take_web_read().unwrap();
    said(&mut app, "Still reading tides.example…", "reading");
    app.scene.web_read_answered(read, Err("curl: (6) Could not resolve host".into()));
    said(&mut app, "The page wasn't read, so there is nothing to keep", "failed");
    // Nothing to keep: blocked, dead, another type, text with no words.
    let mut empty = source_page("text");
    (empty.markdown, empty.words) = (String::new(), 0);
    for (state, page) in [("cloudflare", source_page("cloudflare")), ("429", source_page("429")), ("dead", source_page("dead")), ("401", source_page("401")), ("other", source_page("other")), ("no words", empty)] {
        let mut app = source_read(&dir, 2560.0, 1400.0, page);
        said(&mut app, "There is nothing to keep here", state);
    }
    // LOCAL, turned on over a page read.
    let mut app = source_read(&dir, 2560.0, 1400.0, source_page("article"));
    app.scene.settings.local = true;
    said(&mut app, "LOCAL is on: Delve fetches nothing from the web", "local");
    // A work with a file.
    let mut scene = open("filed", "https://filed.example/x", OpenedFor::Work);
    let read = scene.take_web_read().unwrap();
    scene.web_read_answered(read, Ok(page("article")));
    said(&mut app_with(scene), "\"A filed work\" already has the file filed.pdf", "a work's file");
    // A copy the record names, its file not here, then here.
    fs::write(dir.join("files-web.txt"), format!("{SRC}\ttide-tables.pdf\t2026-12-03\n")).unwrap();
    let mut app = source_read(&dir, 2560.0, 1400.0, source_page("article"));
    said(&mut app, "Its copy tide-tables.pdf isn't on this machine yet: sync brings it", "not here");
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(dir.join("files/tide-tables.pdf"), "%PDF-1.4\n").unwrap();
    said(&mut app, "Already kept as tide-tables.pdf", "kept");
}

/// Case 7: the bank's order, the hint line, and what 560 wide drops.
#[test]
fn the_bank_has_keep_a_copy() {
    let Some(gpu) = gpu() else { return };
    let dir = keep_library("keep-bar");
    let mut app = source_read(&dir, 2560.0, 1400.0, source_page("article"));
    app.scene.frame(&gpu, Instant::now());
    assert_eq!(words(&app.scene), ["scroll", "link", "keep a copy", "browser", "back"]);
    assert_eq!(app.scene.mode_hints().unwrap().1, "↑↓ scroll · Tab link · C keep a copy · Ctrl+Shift+W browser · Esc back");
    let mut app = source_read(&dir, 2560.0, 1400.0, source_page("thin"));
    app.scene.frame(&gpu, Instant::now());
    assert_eq!(words(&app.scene), ["scroll", "link", "keep a copy", "browser", "try again", "back"]);
    assert_eq!(app.scene.mode_hints().unwrap().1, "↑↓ scroll · Tab link · C keep a copy · Ctrl+Shift+W browser · R try again · Esc back");

    // 560x480: PgUp goes, then `link Tab`, then R; `C` and `back` stay.
    let mut app = source_read(&dir, 560.0, 480.0, source_page("article"));
    app.scene.frame(&gpu, Instant::now());
    let all = shown(&app.scene);
    assert_eq!(all[0].0, "↑ ↓", "{all:?}");
    assert_eq!(words(&app.scene), ["scroll", "link", "keep a copy", "browser", "back"], "without R, PgUp is enough");
    press_c(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert_eq!(words(&app.scene), ["scroll", "link", "keeping…", "browser", "back"], "the dimmed C keeps its slot");
    assert_eq!(chip(&app.scene), ("keeping…".into(), true));
    let mut app = source_read(&dir, 560.0, 480.0, source_page("thin"));
    app.scene.frame(&gpu, Instant::now());
    assert_eq!(words(&app.scene), ["scroll", "keep a copy", "browser", "back"]);
    // Every cap on the bar is inside the window.
    assert!(app.scene.caps.iter().all(|c| c.rect.right() <= 560.0), "{:?}", app.scene.caps);

    // Dropped by hand, whatever the width: PgUp, `link Tab`, R, and at the
    // last only `back`.
    let mut groups = app.scene.bar_groups();
    let keys = |groups: &[super::super::bar::BarGroup]| -> Vec<String> {
        groups[0].items.iter().filter_map(|i| if let Item::Btn(b) = i { Some(b.keys.join(" ")) } else { None }).collect()
    };
    assert_eq!(keys(&groups), ["↑ ↓ PgUp", "Tab", "C", "Ctrl+Shift+W", "R", "Esc"]);
    for left in [vec!["↑ ↓", "Tab", "C", "Ctrl+Shift+W", "R", "Esc"], vec!["↑ ↓", "C", "Ctrl+Shift+W", "R", "Esc"], vec!["↑ ↓", "C", "Ctrl+Shift+W", "Esc"]] {
        assert!(super::super::bar::drop_one(&mut groups));
        assert_eq!(keys(&groups), left);
    }
    while super::super::bar::drop_one(&mut groups) {
        assert_eq!(keys(&groups).last().map(String::as_str), Some("Esc"), "back never drops");
    }
}

/// The strip's box as drawn (physical px), and each piece of text in it.
pub(crate) fn strip(scene: &mut Scene, gpu: &Gpu, lead: &str) -> ([f32; 4], Vec<(String, [f32; 4])>) {
    let quads = scene.frame(gpu, Instant::now());
    let put = scene.made.put_at.borrow().clone();
    let holds = |b: [f32; 4], r: [f32; 4]| r[0] >= b[0] && r[1] >= b[1] && r[0] + r[2] <= b[0] + b[2] && r[1] + r[3] <= b[1] + b[3];
    // The status line may say the same words: the strip's are inside the reader.
    let reader = scene.web_rect().expect("the reader");
    let s = scene.scale;
    let reader = [reader.x * s, reader.y * s, reader.w * s, reader.h * s];
    let at = put.iter().position(|(w, r)| w.starts_with(lead) && holds(reader, *r)).unwrap_or_else(|| panic!("{lead:?} drawn: {put:?}"));
    let words = put[at].1;
    let fill = scene.theme.bench.map(|c| f32::from(c) / 255.0);
    let filled = |q: &&crate::gpu::Quad| q.picture.is_none() && q.segment.is_none() && q.shape[0] > 0.0 && q.shape[1] == 0.0 && (0..3).all(|i| (q.tint[i] - fill[i]).abs() < 0.002);
    let area = |r: &[f32; 4]| r[2] * r[3];
    let found = quads.iter().filter(filled).map(|q| q.rect).filter(|r| holds(*r, words)).min_by(|a, b| area(a).total_cmp(&area(b))).unwrap_or_else(|| panic!("a box round {lead:?} at {words:?}"));
    // The text that touches the box's band, across the reader's width.
    let touches = |r: &[f32; 4]| r[1] < found[1] + found[3] && r[1] + r[3] > found[1] && r[0] < found[0] + found[2] && r[0] + r[2] > found[0];
    let text: Vec<_> = put[at - 1..].iter().take_while(|(_, r)| touches(r)).cloned().collect();
    assert!(text.iter().all(|(_, r)| holds(found, *r)), "every piece inside {found:?}: {text:?}");
    (found, text)
}

/// Each state's strip at 560x480: whole, above the article, the bank still
/// showing `back`; its words end in `…` only when they outgrow it.
#[test]
fn the_strip_shows_whole_in_a_small_window() {
    let Some(gpu) = gpu() else { return };
    let long = format!("{}.pdf", "a-long-name-".repeat(10).chars().take(116).collect::<String>());
    let solid = format!("{}.pdf", "n".repeat(116));
    let why = "The browser gave up on this page for a reason worth reading. ".repeat(5).chars().take(300).collect::<String>();
    assert_eq!((long.len(), solid.len(), why.len()), (120, 120, 300));
    for (w, h) in [(560.0, 480.0), (1440.0, 700.0), (2560.0, 1400.0)] {
        for state in ["not", "keeping", "kept", "failed", "long name", "one long word", "long reason", "not here"] {
            let dir = keep_library(&format!("keep-strip-{}-{w}", state.len()));
            fs::create_dir_all(dir.join("files")).unwrap();
            let name = match state {
                "long name" => long.as_str(),
                "one long word" => solid.as_str(),
                _ => "tide-tables.pdf",
            };
            if matches!(state, "kept" | "long name" | "one long word" | "not here") {
                fs::write(dir.join("files-web.txt"), format!("{SRC}\t{name}\t2026-12-03\n")).unwrap();
                if state != "not here" {
                    fs::write(dir.join("files").join(name), [b'x'; 2048]).unwrap();
                }
            }
            let scene = &mut source_read(&dir, w, h, source_page("article")).scene;
            if matches!(state, "keeping" | "failed" | "long reason") {
                scene.web_keep();
                let keep = scene.take_web_keep().expect("a keep asked for");
                if state != "keeping" {
                    scene.web_keep_answered(keep, Err(if state == "failed" { "chromium made no PDF".into() } else { why.clone() }));
                }
            }
            let lead = match state {
                "not" => "Not kept yet.",
                "keeping" => "Keeping a copy…",
                "failed" | "long reason" => "The copy failed. C tries again.",
                "not here" => "Its copy isn't here yet.",
                _ => "Kept Dec 3 2026",
            };
            let (r, text) = strip(scene, &gpu, lead);
            let reader = scene.web_rect().unwrap();
            assert!(r[0] >= reader.x && r[0] + r[2] <= reader.right() && r[1] + r[3] < reader.bottom() - 40.0, "{state} {w}x{h}: {r:?} in {reader:?}, room for the article under it");
            let said: String = text.iter().skip(1).map(|(w, _)| flat(w)).collect();
            let whole = match state {
                "kept" | "long name" | "one long word" => flat(&format!("{lead} as {name} · 2 KB. Every page that cites this exact link shows the copy. Enter reads it.")),
                "long reason" => flat(&format!("{lead} {why}")),
                "failed" => flat(&format!("{lead} chromium made no PDF")),
                "not" => flat(&format!("{lead} C keeps a copy in files/, so the source survives if the site goes.")),
                "keeping" => flat(&format!("{lead} A browser is printing the page to a PDF. This can take a minute; the window keeps working.")),
                _ => flat(&format!("{lead} {name} isn't on this machine: sync brings it.")),
            };
            match said.strip_suffix('…') {
                Some(start) if said != whole => assert!(whole.starts_with(start) && state.contains("long"), "{state} {w}x{h}: {said}"),
                _ => assert_eq!(said, whole, "{state} {w}x{h}"),
            }
            assert_eq!(words(scene).last().map(String::as_str), Some("back"), "{state} {w}x{h}");
        }
    }
}

/// The strip's marks take 3:1 in every built-in theme (its words, 4.5:1:
/// `contrast_pairs` in `tests.rs`).
#[test]
fn the_strips_marks_pass_contrast() {
    let dir = keep_library("keep-contrast");
    for (style, palette) in [(Style::Default, Palette::Dark), (Style::Default, Palette::Light), (Style::SiliconRig, Palette::Dark), (Style::SiliconRig, Palette::Light)] {
        let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
        scene.set_style(style);
        scene.set_palette(palette);
        for (what, ink, fill) in super::keep_strip::mark_pairs(&scene.theme) {
            let ratio = super::super::rules_pane::blended_contrast(ink, fill, 1.0, fill);
            assert!(ratio >= 3.0, "{}: {what} {ratio:.2}:1 < 3:1", scene.theme.name);
        }
    }
}
