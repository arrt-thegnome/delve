//! 10.10b-1d: the web reader's R try again (the scene half; through the
//! App in `src/app/web_read_tests.rs`), the bar's `try again R`, and the
//! notes' words: 401 and 402 worded apart, 429 and 503 their own, no note
//! saying its heading twice, and key names drawn as key chips. Every page
//! comes from `web::read` on the fake `Fetcher` (`tests.rs`'s `page`): no
//! test reaches `CurlFetcher` or the network.

use std::time::{Duration, Instant};

use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::super::bar::Item;
use super::super::side_pane::SidePane;
use super::super::tests::gpu;
use super::super::Scene;
use super::tests::{ctrl_shift_w, key, library, page, read_in, scene_on};
use crate::app::App;
use crate::gpu::{Gpu, Quad};
use crate::looks::Style;
use crate::theme::{Palette, Rgb};

/// What curl says when it can't reach the site (the failed fetch's words).
const FAILED: &str = "couldn't read https://harbour.example/keepers: curl: (6) Could not resolve host: harbour.example";

/// Every note, and its heading.
const NOTES: [(&str, &str); 14] = [
    ("thin", "The reader found almost nothing here."),
    ("cloudflare", "The site sent a robot check, not the article."),
    ("captcha", "The site sent a robot check, not the article."),
    ("429", "The site says too many requests."),
    ("503", "The site is busy, or sent a robot check."),
    ("dead", "The site has no page here."),
    ("410", "The site has no page here."),
    ("500", "The site answered with an error."),
    ("401", "The site wants you signed in."),
    ("402", "The site wants payment for this page."),
    ("pdf", "This link is a PDF, not a web page."),
    ("other", "This link isn't a page the reader reads."),
    ("failed", "Delve couldn't read the page."),
    ("local", "LOCAL is on: Delve fetches nothing from the web."),
];

fn rgb_of(q: &Quad) -> Rgb {
    [(q.tint[0] * 255.0).round() as u8, (q.tint[1] * 255.0).round() as u8, (q.tint[2] * 255.0).round() as u8]
}

/// The reader open on `state`: a note's kind (`tests.rs`'s `answer`),
/// `article`, `text`, `reading`, `failed` or `local`.
fn reader_on(dir: &delve::testdir::TestDir, w: f32, h: f32, state: &str) -> Scene {
    let mut scene = scene_on(dir, w, h, "keepers");
    match state {
        "local" => {
            scene.settings.local = true;
            assert!(scene.web_link().is_none());
        }
        "reading" => {
            assert!(scene.web_link().is_none());
        }
        "failed" => {
            assert!(scene.web_link().is_none());
            let read = scene.take_web_read().expect("a read");
            scene.web_read_answered(read, Err(FAILED.into()));
        }
        kind => read_in(&mut scene, page(kind)),
    }
    assert!(scene.side_pane_is_open(SidePane::Web), "{state}: open");
    scene
}

/// The reader's own quads (after a frame laid it out), and the words
/// each `put` drew and where (physical px).
fn reader_drawn(scene: &mut Scene, gpu: &Gpu) -> (Vec<Quad>, Vec<(String, [f32; 4])>) {
    scene.frame(gpu, Instant::now());
    scene.made.put_at.borrow_mut().clear();
    let quads = if scene.web_boxed() { scene.web_box_quads(gpu) } else { scene.web_quads(gpu) };
    let put = scene.made.put_at.borrow().clone();
    (quads, put)
}

fn inside(inner: [f32; 4], outer: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5 && inner[1] >= outer[1] - 0.5 && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5 && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

/// Each piece of text drawn inside a filled `kbd` box: its words, and the
/// box.
fn chips(quads: &[Quad], put: &[(String, [f32; 4])], kbd: Rgb) -> Vec<(String, [f32; 4])> {
    let boxes: Vec<[f32; 4]> = quads.iter().filter(|q| q.picture.is_none() && q.segment.is_none() && q.shape[1] == 0.0 && q.tint[3] >= 0.99 && rgb_of(q) == kbd).map(|q| q.rect).collect();
    put.iter().filter_map(|(words, r)| boxes.iter().find(|b| inside(*r, **b)).map(|b| (words.clone(), *b))).collect()
}

/// The keys the WEB bank shows, with their words.
fn bank(scene: &Scene) -> Vec<(Vec<String>, String)> {
    let groups = scene.bar_groups();
    let web = groups.iter().find(|g| g.tag == "WEB").expect("a WEB bank");
    web.items
        .iter()
        .filter_map(|i| match i {
            Item::Btn(b) => Some((b.keys.clone(), b.word.clone())),
            _ => None,
        })
        .collect()
}

/// R to the reader, as `side_pane_key` hands it.
fn press_r(scene: &mut Scene) {
    let key = Key::Character("r".into());
    let press = super::super::side_pane::PanePress { key: &key, text: Some("r"), ctrl: false, shift: false, alt: false, now: Instant::now(), paste: &|| None, add: |_, _| {} };
    assert!(scene.web_key(&press));
}

/// Case 4: open, the first answer lands, R asks again; a late copy of
/// the first opening's answer then lands and is dropped; R's answer shows.
#[test]
fn a_late_answer_after_r_is_dropped() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-again-late");
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    assert!(scene.web_link().is_none());
    let first = scene.take_web_read().expect("the first read");
    scene.web_read_answered(first.clone(), Ok(page("429")));
    press_r(&mut scene);
    let again = scene.take_web_read().expect("R asked again");
    assert!(again.gen > first.gen, "R took a new opening number");
    assert_eq!(again.url, first.url);
    // The first opening's answer, late: dropped, still reading.
    scene.web_read_answered(first, Ok(page("thin")));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("Reading harbour.example…"), "{}", scene.drawn_text());
    assert!(!scene.drew("almost nothing"), "{}", scene.drawn_text());
    scene.web_read_answered(again, Ok(page("article")));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("The noon gun"), "R's answer: {}", scene.drawn_text());
}

/// Case 5: the WEB bank shows `try again R` on every note and a failed
/// fetch, between browser and back, and not on an article, a text page,
/// the reading state or LOCAL; the hint line names R where it works.
#[test]
fn the_bar_shows_try_again_on_notes() {
    let dir = library("web-again-bar");
    for state in ["thin", "cloudflare", "429", "503", "dead", "401", "402", "pdf", "other", "failed", "article", "text", "reading", "local"] {
        let scene = reader_on(&dir, 2560.0, 1400.0, state);
        let caps = bank(&scene);
        let words: Vec<&str> = caps.iter().map(|(_, w)| w.as_str()).collect();
        let (tag, hints) = scene.mode_hints().expect("the reader's hints");
        assert_eq!(tag, "WEB");
        if matches!(state, "article" | "text" | "reading" | "local") {
            assert_eq!(words, ["scroll", "link", "keep a copy", "browser", "back"], "{state}");
            assert!(!hints.contains("R try again"), "{state}: {hints}");
        } else {
            assert_eq!(words, ["scroll", "link", "keep a copy", "browser", "try again", "back"], "{state}");
            assert_eq!(caps[4].0, vec!["R".to_string()], "{state}");
            assert!(hints.contains("R try again"), "{state}: {hints}");
        }
    }
    // Review r1: LOCAL turned on while a note shows dims `try again R`,
    // and the hint line doesn't offer R either.
    for state in ["thin", "429", "failed"] {
        let mut scene = reader_on(&dir, 2560.0, 1400.0, state);
        scene.settings.local = true;
        let (_, hints) = scene.mode_hints().expect("the reader's hints");
        assert!(!hints.contains("R try again"), "{state} under LOCAL: {hints}");
    }
}

/// Case 5 at 560x480: when the bank doesn't fit, PgUp leaves scroll's cap
/// first, then `link`, then `try again` (10.10b-2d-1); back never drops.
#[test]
fn the_small_bar_keeps_back() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-again-small-bar");
    for state in ["thin", "cloudflare", "429", "failed", "article"] {
        let mut scene = reader_on(&dir, 560.0, 480.0, state);
        scene.frame(&gpu, Instant::now());
        let shown: Vec<String> = scene.bar_shown.iter().flat_map(|g| g.items.iter()).filter_map(|i| match i {
            Item::Btn(b) => Some(b.word.clone()),
            _ => None,
        }).collect();
        assert!(shown.iter().any(|w| w == "back"), "{state}: back stays: {shown:?}");
        assert!(shown.iter().any(|w| w == "browser") && shown.iter().any(|w| w == "keep a copy"), "{state}: {shown:?}");
        assert!(shown.iter().any(|w| w == "link") || !shown.iter().any(|w| w == "try again"), "{state}: link is back only once R is: {shown:?}");
    }
}

/// Case 5 (the keys): each key the bank names does what it says on a
/// note and a failed fetch: R asks the App again (the tests' fetcher
/// refuses, so its request comes back).
#[test]
fn each_key_the_bank_names_works_on_a_note() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-again-keys");
    // (Review r1: every note case 5 names, not a sample of them.)
    for state in ["thin", "cloudflare", "captcha", "429", "503", "dead", "410", "500", "401", "402", "pdf", "other", "failed"] {
        let mut app = App::new(scene_on(&dir, 1440.0, 900.0, "keepers"), crate::sync::Sync::off(Instant::now()), None);
        ctrl_shift_w(&mut app);
        let (read, _) = app.web_reads.1.recv_timeout(Duration::from_secs(20)).expect("the read came back");
        let gen = read.gen;
        match state {
            "failed" => app.scene.web_read_answered(read, Err(FAILED.into())),
            kind => app.scene.web_read_answered(read, Ok(page(kind))),
        }
        app.scene.frame(&gpu, Instant::now());
        let names: Vec<String> = bank(&app.scene).into_iter().map(|(k, _)| k[0].clone()).collect();
        assert_eq!(names, ["↑", "Tab", "C", "Ctrl+Shift+W", "R", "Esc"], "{state}");
        let selection = app.scene.selection;
        key(&mut app, Key::Named(NamedKey::PageDown), ModifiersState::empty());
        key(&mut app, Key::Named(NamedKey::ArrowUp), ModifiersState::empty());
        assert_eq!(app.scene.selection, selection, "{state}: scroll keys never move the map");
        key(&mut app, Key::Named(NamedKey::Tab), ModifiersState::empty());
        assert_eq!(app.scene.said_text(), Some("No link in view"), "{state}: Tab");
        ctrl_shift_w(&mut app);
        assert_eq!(app.opened_urls, vec![super::tests::LINK.to_string()], "{state}: browser");
        key(&mut app, Key::Character("R".into()), ModifiersState::SHIFT);
        let (again, _) = app.web_reads.1.recv_timeout(Duration::from_secs(20)).expect("R asked again");
        assert!(again.gen > gen, "{state}: a new opening");
        key(&mut app, Key::Named(NamedKey::Escape), ModifiersState::empty());
        assert!(!app.scene.side_pane_is_open(SidePane::Web), "{state}: Esc closed it");
    }
}

/// Case 7: 401 and 402 are worded apart from a dead link, with the guard
/// edge; `says()` words them apart too.
#[test]
fn a_401_and_a_402_are_worded_apart() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-again-401");
    for (kind, heading, status, says) in [
        ("401", "The site wants you signed in.", "HTTP 401", "the site wants a sign-in (HTTP 401): open it in your browser"),
        ("402", "The site wants payment for this page.", "HTTP 402", "the site wants payment (HTTP 402): open it in your browser"),
    ] {
        assert_eq!(page(kind).says().as_deref(), Some(says), "{kind}: delve web's words");
        let mut scene = reader_on(&dir, 2560.0, 1400.0, kind);
        let (quads, put) = reader_drawn(&mut scene, &gpu);
        let text = put.iter().map(|(w, _)| w.as_str()).collect::<Vec<_>>().join(" ");
        assert!(text.contains(heading), "{kind}: {text}");
        assert!(text.contains(status), "{kind}: names the status: {text}");
        assert!(text.contains("may already"), "{kind}: the browser may have access: {text}");
        assert!(!text.contains("no page here") && !text.contains("answered with an error"), "{kind}: not a dead link: {text}");
        let t = scene.theme.clone();
        let edges: Vec<Rgb> = quads.iter().filter(|q| q.picture.is_none() && q.shape[1] == 0.0 && (q.rect[2] - 3.0).abs() < 0.01).map(rgb_of).filter(|c| *c == t.guard || *c == t.alarm).collect();
        assert_eq!(edges, vec![t.guard], "{kind}: the guard edge, not alarm");
    }
}

/// Case 8: 429 has its own heading and says to wait and that R tries
/// again; 503 says busy or a robot check, and R.
#[test]
fn a_429_and_a_503_say_r_tries_again() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-again-429");
    let mut scene = reader_on(&dir, 2560.0, 1400.0, "429");
    let (_, put) = reader_drawn(&mut scene, &gpu);
    let text = put.iter().map(|(w, _)| w.as_str()).collect::<Vec<_>>().join(" ");
    assert!(text.contains("The site says too many requests."), "{text}");
    assert!(!text.contains("robot check"), "not the robot-check heading: {text}");
    assert!(text.contains("Wait a little") && text.contains("tries again"), "{text}");
    let mut scene = reader_on(&dir, 2560.0, 1400.0, "503");
    let (_, put) = reader_drawn(&mut scene, &gpu);
    let text = put.iter().map(|(w, _)| w.as_str()).collect::<Vec<_>>().join(" ");
    assert!(text.contains("busy") && text.contains("robot check") && text.contains("tries again"), "{text}");
}

/// Case 9: no note's body says its heading again; the thin note says
/// `almost nothing` once.
#[test]
fn no_note_says_its_heading_twice() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-again-twice");
    for (state, heading) in NOTES {
        let mut scene = reader_on(&dir, 2560.0, 1400.0, state);
        let (_, put) = reader_drawn(&mut scene, &gpu);
        let text = put.iter().map(|(w, _)| w.as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
        let words = heading.to_lowercase();
        let words = words.strip_suffix('.').unwrap_or(&words);
        assert_eq!(text.matches(words).count(), 1, "{state}: {words:?} once: {text}");
        if state == "thin" {
            assert_eq!(text.matches("almost nothing").count(), 1, "{text}");
        }
    }
}

/// Case 10: every key a note names is a key chip (`kbd`, the key's words
/// inside, never split); at 560x480 the thin, blocked and 401 notes'
/// chips are inside the note box.
#[test]
fn key_names_draw_as_key_chips() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-again-chips");
    for (state, heading) in NOTES {
        for (w, h) in [(2560.0, 1400.0), (560.0, 480.0)] {
            let mut scene = reader_on(&dir, w, h, state);
            let (quads, put) = reader_drawn(&mut scene, &gpu);
            let t = scene.theme.clone();
            let found = chips(&quads, &put, t.kbd);
            // (A robot check says R tries again too, as the mock-up's blocked note does.)
            let keys: Vec<&str> = if matches!(state, "429" | "503" | "failed" | "cloudflare" | "captcha") { vec!["Ctrl+Shift+W", "R"] } else { vec!["Ctrl+Shift+W"] };
            if matches!(state, "cloudflare" | "captcha") {
                assert!(scene.drawn_text().contains("tries again."), "{state} {w}x{h}: {}", scene.drawn_text());
            }
            for k in &keys {
                assert!(found.iter().any(|(words, _)| words == k), "{state} {w}x{h}: {k} as a chip: {found:?} in {put:?}");
            }
            // A key's name is never plain words, nor split.
            for (words, _) in &put {
                if words.contains("Ctrl+") || words.contains("Shift+W") {
                    assert!(found.iter().any(|(c, _)| c == words) && words == "Ctrl+Shift+W", "{state} {w}x{h}: {words:?} is plain or split");
                }
            }
            if w < 600.0 && matches!(state, "thin" | "cloudflare" | "401") {
                let head = put.iter().find(|(words, _)| words.len() > 5 && heading.starts_with(words.as_str())).expect("the heading").1;
                let note = quads
                    .iter()
                    .filter(|q| q.picture.is_none() && q.shape[1] == 0.0 && q.shape[0] > 0.0 && rgb_of(q) == t.bench && inside(head, q.rect))
                    .map(|q| q.rect)
                    .min_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3])))
                    .expect("the note box");
                for (words, chip) in &found {
                    assert!(inside(*chip, note), "{state}: {words} chip {chip:?} inside the note {note:?}");
                }
            }
        }
    }
}

/// Case 11: a chip's text measures 4.5:1 on `kbd` in every built-in
/// theme (the headings and bodies: `the_reader_text_contrast_passes_every_theme`).
#[test]
fn a_chip_passes_contrast_in_every_theme() {
    let dir = library("web-again-contrast");
    for (style, palette, label) in [
        (Style::Default, Palette::Dark, "obsidian-dark"),
        (Style::Default, Palette::Light, "obsidian-light"),
        (Style::SiliconRig, Palette::Dark, "silicon-rig-dark"),
        (Style::SiliconRig, Palette::Light, "silicon-rig-light"),
    ] {
        let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
        scene.set_style(style);
        scene.set_palette(palette);
        let pairs = super::contrast_pairs(&scene.theme);
        let (_, ink, fill) = pairs.iter().find(|(what, ..)| *what == "note key").copied().expect("the chip's pair is measured");
        assert_eq!(fill, scene.theme.kbd, "{label}: on kbd");
        let ratio = super::super::rules_pane::blended_contrast(ink, fill, 1.0, fill);
        assert!(ratio >= 4.5, "{label}: chip {ratio:.2}:1 < 4.5:1");
    }
}
