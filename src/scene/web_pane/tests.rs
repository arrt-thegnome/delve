//! 10.10b-1b: the web reader pane (`SidePane::Web`). A work's link read
//! in the notes' place (a box over the map in a small window). Every page
//! here is built by `delve::web::read` on a fake `Fetcher` answering
//! canned `Fetched` values from `tests/fixtures/web/`: no test reaches
//! `CurlFetcher` or the network. The fetch's own thread is tested in
//! `src/app/web_read_tests.rs`.

use std::cell::RefCell;
use std::fs;
use std::time::Instant;

use delve::ingest::{Fetched, Fetcher};
use delve::testdir::TestDir;
use delve::web::{self, Kind, WebPage};
use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::super::side_pane::{PaneShows, SidePane};
use super::super::tests::gpu;
use super::super::Scene;
use crate::app::App;
use crate::looks::Style;
use crate::theme::Palette;

pub(crate) const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/web");
pub(crate) const LINK: &str = "https://harbour.example/keepers";
pub(crate) const LINK_B: &str = "https://news.example/rates";

/// Answers every URL with one canned value, keeping each URL asked.
struct Fake {
    answer: Result<Fetched, String>,
    asked: RefCell<Vec<String>>,
}

impl Fetcher for Fake {
    fn fetch_json(&self, _url: &str, _accept: &str) -> Result<String, String> {
        panic!("the reader never asks for JSON")
    }

    fn fetch_page(&self, url: &str) -> Result<Fetched, String> {
        self.asked.borrow_mut().push(url.to_string());
        self.answer.clone()
    }
}

pub(crate) fn fixture(name: &str) -> Vec<u8> {
    fs::read(format!("{FIXTURES}/{name}")).unwrap()
}

/// What the site answers: a fixture (or made-up bytes) with a status and type.
pub(crate) fn fetched(status: u16, content_type: &str, body: Vec<u8>) -> Fetched {
    Fetched { status, content_type: content_type.into(), final_url: LINK.into(), body }
}

/// The canned answer for each kind the cases name.
pub(crate) fn answer(kind: &str) -> Fetched {
    let html = "text/html; charset=utf-8";
    match kind {
        "article" => fetched(200, html, fixture("article.html")),
        "thin" => fetched(200, html, fixture("thin.html")),
        "cloudflare" => fetched(403, html, fixture("cloudflare.html")),
        "captcha" => fetched(200, html, fixture("captcha.html")),
        "429" => fetched(429, html, b"<html><body>Too many requests</body></html>".to_vec()),
        "401" => fetched(401, html, b"<html><body>Sign in</body></html>".to_vec()),
        "402" => fetched(402, html, b"<html><body>Subscribe</body></html>".to_vec()),
        "503" => fetched(503, html, b"<html><body>Service unavailable</body></html>".to_vec()),
        "dead" => fetched(404, html, b"<html><body>Not found</body></html>".to_vec()),
        "410" => fetched(410, html, b"<html><body>Gone</body></html>".to_vec()),
        "500" => fetched(500, html, b"<html><body>Internal error</body></html>".to_vec()),
        "pdf" => fetched(200, "application/pdf", b"%PDF-1.4\n% made up\n".to_vec()),
        "other" => fetched(200, "image/png", b"\x89PNG made up".to_vec()),
        "text" => fetched(200, "text/plain; charset=utf-8", b"# not a heading\nPlain words as they came, one two three.\n".to_vec()),
        other => panic!("no canned answer {other}"),
    }
}

/// `web::read` on the canned answer: the page the reader gets.
pub(crate) fn page(kind: &str) -> WebPage {
    page_from(answer(kind))
}

/// `web::read` on any canned answer (made-up HTML, say).
pub(crate) fn page_from(fetched: Fetched) -> WebPage {
    let fake = Fake { answer: Ok(fetched), asked: RefCell::new(Vec::new()) };
    web::read(LINK, false, &fake).unwrap()
}

/// A library with works: `keepers` (LINK), `rates` (LINK_B), `ftp-work`
/// (an ftp link), `no-link` (a work with none), and a claim.
pub(crate) fn library(name: &str) -> TestDir {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let pages = [
        ("topic", "---\ntitle: Topic\nchildren:\n  - keepers\n  - rates\n  - ftp-work\n  - no-link\n  - claim\n---\nA topic.\n".to_string()),
        ("keepers", format!("---\ntitle: Keepers and their clocks\nkind: work\nformat: article\nlink: {LINK}\nparents:\n  - topic\n---\nA work.\n")),
        ("rates", format!("---\ntitle: Shipping rates fall again\nkind: work\nformat: article\nlink: {LINK_B}\nparents:\n  - topic\n---\nA work.\n")),
        ("ftp-work", "---\ntitle: An ftp work\nkind: work\nlink: ftp://x\nparents:\n  - topic\n---\nA work.\n".to_string()),
        ("no-link", "---\ntitle: A work with no link\nkind: work\nparents:\n  - topic\n---\nA work.\n".to_string()),
        ("claim", "---\ntitle: A claim\nkind: claim\nparents:\n  - topic\n---\nA claim.\n".to_string()),
    ];
    for (id, text) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

/// A scene on `library` at `w`x`h`, centred on `focus`.
pub(crate) fn scene_on(dir: &TestDir, w: f32, h: f32, focus: &str) -> Scene {
    let mut scene = Scene::new(dir.to_path_buf());
    scene.actions = delve::actions::ActionRegistry::default_only();
    scene.dry = Some(Default::default());
    scene.settings_file = dir.join("state/settings");
    scene.motion = false;
    scene.resize(w, h, 1.0);
    scene.go(focus, Instant::now(), true);
    scene
}

/// What the cases read off the reader (test-only).
impl Scene {
    /// A plain key to the reader, as `side_pane_key` hands it.
    fn web_key_test(&mut self, key: NamedKey) {
        let key = Key::Named(key);
        let press = super::super::side_pane::PanePress { key: &key, text: None, ctrl: false, shift: false, alt: false, now: Instant::now(), paste: &|| None, add: |_, _| {} };
        assert!(self.web_key(&press));
    }

    pub(crate) fn web_scroll_for_test(&self) -> f32 {
        self.docs.web.open.as_ref().map_or(0.0, |o| o.scroll)
    }

    /// The box's quads, and how many of them are the veil and the box's
    /// own frame (`look().modal`), not the reader's.
    fn web_box_quads_for_test(&mut self, gpu: &crate::gpu::Gpu) -> (Vec<crate::gpu::Quad>, usize) {
        let r = self.health_box_rect();
        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let skip = self.look().modal(&self.ctx(), r, veil).len();
        (self.web_box_quads(gpu), skip)
    }

    /// The pane's quads in the notes' place, and how many are its ground.
    fn web_pane_quads_for_test(&mut self, gpu: &crate::gpu::Gpu) -> (Vec<crate::gpu::Quad>, usize) {
        let skip = self.look().pane(&self.ctx(), self.layout.notes).len();
        (self.web_quads(gpu), skip)
    }

    fn web_last_line_for_test(&self) -> Option<(f32, bool)> {
        self.docs.web.open.as_ref()?.last_line
    }

    /// A file chip's opener (the PDF reader for a `.pdf`).
    pub(crate) fn open_chip_for_test(&mut self, name: &str) -> bool {
        self.open_chip(name)
    }
}

/// Opens the reader on the centre and lands `page` as its answer.
pub(crate) fn read_in(scene: &mut Scene, page: WebPage) {
    assert!(scene.web_link().is_none(), "the reader opened, no browser");
    let read = scene.take_web_read().expect("a read was asked for");
    scene.web_read_answered(read, Ok(page));
}

pub(crate) fn key(app: &mut App, key: Key, mods: ModifiersState) {
    app.modifiers = mods;
    app.key_in(&key, None);
    app.modifiers = ModifiersState::empty();
}

pub(crate) fn ctrl_shift_w(app: &mut App) {
    key(app, Key::Character("W".into()), ModifiersState::CONTROL | ModifiersState::SHIFT);
}

/// Case 2: an article lands: the header, the site strip and the body,
/// its last paragraph after End.
#[test]
fn an_article_draws_its_header_strip_and_body() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-article");
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, page("article"));
    assert_eq!(scene.pane_shows(), PaneShows::Web);
    scene.frame(&gpu, Instant::now());
    let words = page("article").words;
    let minutes = words.div_ceil(230).max(1);
    for line in ["Work · web page", "Harbour History Society", &format!("{words} words · {minutes} min"), "The noon gun"] {
        assert!(scene.drew(line), "{line:?} not drawn: {}", scene.drawn_text());
    }
    // (The title wraps onto a second line in the pane.)
    assert!(scene.drawn_text().contains("How the lighthouse keepers kept time"), "{}", scene.drawn_text());
    assert!(!scene.drew("attention"), "the last paragraph is below the fold at first");
    // The byline once: the article's own line says it, so no italic copy.
    assert_eq!(scene.drawn_text().matches("M. Arden").count(), 1, "{}", scene.drawn_text());
    scene.web_key_test(NamedKey::End);
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("attention"), "End shows the last paragraph: {}", scene.drawn_text());

    // An article with no title: the work's.
    let mut untitled = page("article");
    untitled.title.clear();
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, untitled);
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("Keepers and their clocks"), "{}", scene.drawn_text());
    // No site name: the host.
    let mut siteless = page("article");
    siteless.site.clear();
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, siteless);
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("harbour.example"), "{}", scene.drawn_text());
    // A byline the article's text doesn't say: drawn at the top.
    let mut bylined = page("article");
    bylined.byline = "R. Quayle".into();
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, bylined);
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("By R. Quayle"), "{}", scene.drawn_text());
    // Review r2: a byline that already starts "By" (dom_smoothie takes it
    // from the page's own byline line) gets no second "By", any case.
    for said in ["By R. Quayle", "by R. Quayle", "BY R. Quayle"] {
        let mut bylined = page("article");
        bylined.byline = said.into();
        let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
        read_in(&mut scene, bylined);
        scene.frame(&gpu, Instant::now());
        assert!(scene.drew(said), "{said}: {}", scene.drawn_text());
        assert!(!scene.drew_where(|s| s.to_lowercase().contains("by by")), "{said}: {}", scene.drawn_text());
    }
}

/// Case 3: a Text page draws as it came, a `#` line no heading.
#[test]
fn a_text_page_draws_as_it_came() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-text");
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    let text = page("text");
    assert_eq!(text.kind, Kind::Text);
    read_in(&mut scene, text.clone());
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("# not a heading"), "the # stays: {}", scene.drawn_text());
    assert!(scene.drew("Plain words as they came"), "{}", scene.drawn_text());
    assert!(scene.drew(&format!("{} words", text.words)), "{}", scene.drawn_text());
}

/// Case 4: each kind that isn't read draws one note: its heading, what
/// `says()` gives, and the browser line; no article body.
#[test]
fn each_other_kind_draws_one_note() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-kinds");
    let thin_words = format!("the reader got {} words.", page("thin").words);
    // (Review r1 on 10.10b-1d: each kind's body is checked, not only its heading.)
    for (kind, heading, body) in [
        ("thin", "The reader found almost nothing here.", thin_words.as_str()),
        ("cloudflare", "The site sent a robot check, not the article.", "(HTTP 403), so there is nothing to read here."),
        ("captcha", "The site sent a robot check, not the article.", "\"checking your browser\" page, so there is nothing to read here."),
        ("429", "The site says too many requests.", "(HTTP 429)."),
        ("dead", "The site has no page here.", "harbour.example answered HTTP 404."),
        ("410", "The site has no page here.", "harbour.example answered HTTP 410."),
        ("500", "The site answered with an error.", "harbour.example answered HTTP 500, not the page."),
        ("pdf", "This link is a PDF, not a web page.", "It is 1 KB."),
        ("other", "This link isn't a page the reader reads.", "It is image/png."),
    ] {
        let got = page(kind);
        assert!(!matches!(got.kind, Kind::Article | Kind::Text), "{kind}: {:?}", got.kind);
        assert!(got.says().is_some(), "{kind}: delve web says why");
        let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
        read_in(&mut scene, got);
        scene.frame(&gpu, Instant::now());
        // (A heading may wrap onto a second line.)
        assert!(scene.drawn_text().contains(heading), "{kind}: {heading:?}: {}", scene.drawn_text());
        assert!(scene.drawn_text().contains(body), "{kind}: body {body:?}: {}", scene.drawn_text());
        if kind == "captcha" {
            assert!(!scene.drawn_text().contains("HTTP 200"), "a robot check sent with a 200 names no status: {}", scene.drawn_text());
        }
        // (10.10b-1d: the body's own words, `again_tests.rs`; the key a chip.)
        assert!(scene.drawn_text().contains("Ctrl+Shift+W opens it in your browser."), "{kind}: {}", scene.drawn_text());
        assert!(!scene.drew("The noon gun"), "{kind}: no body");
    }
}

/// 10.10b-2b: a PDF over the reader's cap was never fetched, so its note
/// gives no size (not "1 KB").
#[test]
fn a_pdf_that_wasnt_fetched_gives_no_size() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-big-pdf");
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, WebPage { bytes: 0, ..page("pdf") });
    scene.frame(&gpu, Instant::now());
    assert!(scene.drawn_text().contains("The reader didn't fetch it, so its size isn't known."), "{}", scene.drawn_text());
    assert!(!scene.drawn_text().contains("KB"), "{}", scene.drawn_text());
}

/// Case 5 (the scene half): LOCAL on, the reader opens on its note and
/// asks for nothing.
#[test]
fn local_opens_the_note_and_asks_nothing() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-local");
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    scene.settings.local = true;
    assert!(scene.web_link().is_none());
    assert!(scene.take_web_read().is_none(), "nothing fetched under LOCAL");
    assert!(scene.side_pane_is_open(SidePane::Web));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drawn_text().contains("LOCAL is on: Delve fetches nothing from the web."), "{}", scene.drawn_text());
    assert!(scene.drew_where(|s| s.contains("harbour.example")), "names the host: {}", scene.drawn_text());
}

/// Case 6 (the scene half): a failed fetch's words in a note.
#[test]
fn a_failed_fetch_draws_its_words() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-failed");
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    assert!(scene.web_link().is_none());
    let read = scene.take_web_read().unwrap();
    scene.web_read_answered(read, Err("couldn't read https://harbour.example/keepers: curl: (6) Could not resolve host".into()));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew_where(|s| s.contains("Could not resolve host") || s.contains("couldn't read")), "{}", scene.drawn_text());
    // (10.10b-1d: the key is a chip, its own piece.)
    assert!(scene.drawn_text().contains("Ctrl+Shift+W opens it in your browser."), "{}", scene.drawn_text());
}

/// Case 9: Esc closes; the notes come back and the map takes the keys.
#[test]
fn esc_closes_and_the_map_takes_keys_again() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-esc");
    let scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    let mut app = App::new(scene, crate::sync::Sync::off(Instant::now()), None);
    assert!(app.scene.web_link().is_none());
    let read = app.scene.take_web_read().unwrap();
    app.scene.web_read_answered(read, Ok(page("article")));
    let before = app.scene.selection;
    key(&mut app, Key::Named(NamedKey::ArrowUp), ModifiersState::empty());
    assert_eq!(app.scene.selection, before, "the reader has the keys: ↑ doesn't move the map's selection");
    key(&mut app, Key::Named(NamedKey::Escape), ModifiersState::empty());
    assert!(!app.scene.side_pane_is_open(SidePane::Web));
    assert_eq!(app.scene.pane_shows(), PaneShows::Notes);
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew("Work · web page"), "the reader is gone: {}", app.scene.drawn_text());
    key(&mut app, Key::Named(NamedKey::ArrowUp), ModifiersState::empty());
    assert_ne!(app.scene.selection, before, "↑ moves the map's selection to the parent");
}

/// A sibling pane's name, its `SidePane` and its opener.
type Opener = (&'static str, SidePane, fn(&mut Scene));

/// Case 12: one pane at a time, both ways, for each sibling.
#[test]
fn the_reader_and_every_other_pane_close_each_other() {
    let dir = library("web-siblings");
    let openers: [Opener; 8] = [
        ("settings", SidePane::Settings, |s| {
            s.toggle_settings();
        }),
        ("studio", SidePane::Studio, |s| {
            s.toggle_studio();
        }),
        ("health", SidePane::Health, |s| {
            s.toggle_health(Instant::now());
        }),
        ("files", SidePane::Files, |s| {
            s.toggle_files(Instant::now());
        }),
        ("rules", SidePane::Rules, |s| {
            s.open_rules();
        }),
        ("chat", SidePane::Chat, |s| s.toggle_chat()),
        ("guide", SidePane::Guide, |s| s.open_guide(Instant::now())),
        ("debrief", SidePane::Debrief, |s| {
            use super::super::debrief_pane::tests::{by_hand, card};
            s.open_debrief_with(card("1", crate::agents::State::Done, Some("It rests on [[Evidence]].")), by_hand(), Instant::now());
        }),
    ];
    for (name, pane, open) in openers {
        // The other pane first, then the reader.
        let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
        open(&mut scene);
        assert!(scene.side_pane_is_open(pane), "{name} opened");
        // (HEALTH chooses its first row, moving the centre: back to the work.)
        scene.go("keepers", Instant::now(), true);
        assert!(scene.web_link().is_none());
        assert!(scene.side_pane_is_open(SidePane::Web), "{name}: the reader opened: {:?}", scene.said_text());
        assert!(!scene.side_pane_is_open(pane), "{name} closed when the reader opened");
        // The reader first, then the other pane.
        open(&mut scene);
        assert!(scene.side_pane_is_open(pane), "{name} opened over the reader");
        assert!(!scene.side_pane_is_open(SidePane::Web), "the reader closed when {name} opened");
    }
    // (The PDF reader, which needs its worker: `src/app/web_read_tests.rs`.)
}

/// Case 13: small windows box it over the map, every quad inside the box,
/// End shows the last line inside it; a wide window has it in the notes' place.
#[test]
fn small_windows_draw_a_box_over_the_map() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-small");
    // 560x480 has no side panel: a box over the map. 1440x700 keeps its
    // side panel, so the reader has the notes' place there, as Truth
    // rules does; its quads stay inside that place.
    for (w, h, boxed_here) in [(560.0, 480.0, true), (1440.0, 700.0, false)] {
        let mut scene = scene_on(&dir, w, h, "keepers");
        read_in(&mut scene, page("article"));
        scene.frame(&gpu, Instant::now());
        let r = scene.web_rect().expect("the box");
        assert_eq!(scene.web_boxed(), boxed_here, "{w}x{h}");
        let s = scene.scale;
        let (boxed, skip) = if boxed_here { scene.web_box_quads_for_test(&gpu) } else { scene.web_pane_quads_for_test(&gpu) };
        assert!(boxed.len() > skip, "{w}x{h}: the box drew");
        for q in &boxed[skip..] {
            let [x, y, qw, qh] = q.rect;
            let (x0, y0, x1, y1) = match q.clip {
                Some([cx, cy, cw, ch]) => (x.max(cx), y.max(cy), (x + qw).min(cx + cw), (y + qh).min(cy + ch)),
                None => (x, y, x + qw, y + qh),
            };
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            assert!(x0 >= r.x * s - 1.0 && y0 >= r.y * s - 1.0 && x1 <= r.right() * s + 1.0 && y1 <= r.bottom() * s + 1.0, "{w}x{h}: {:?} outside {r:?}", q.rect);
        }
        scene.web_key_test(NamedKey::End);
        scene.frame(&gpu, Instant::now());
        assert!(scene.drew("attention"), "{w}x{h}: End shows the last line: {}", scene.drawn_text());
        let (bottom, inside) = scene.web_last_line_for_test().expect("the body drew its last line");
        assert!(inside && bottom <= r.bottom(), "{w}x{h}: the last line ends at {bottom}, the box at {}", r.bottom());
    }
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, page("article"));
    scene.frame(&gpu, Instant::now());
    assert!(!scene.web_boxed(), "2560x1400: in the notes' place");
    assert_eq!(scene.web_rect(), Some(scene.layout.notes));
}

/// Case 14: a long title and site name fit at 560x480, ending in "…".
#[test]
fn long_words_fit_the_box() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-long");
    let mut long = page("article");
    long.title = "Lighthouse ".repeat(20).trim_end().to_string() + "!";
    long.site = "harbourhistory".repeat(9).chars().take(120).collect();
    assert_eq!(long.site.chars().count(), 120);
    assert!(long.title.chars().count() >= 200);
    let mut scene = scene_on(&dir, 560.0, 480.0, "keepers");
    read_in(&mut scene, long);
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew_where(|s| s.starts_with("Lighthouse") && s.ends_with('…')), "the title ends in …: {}", scene.drawn_text());
    assert!(scene.drew_where(|s| s.starts_with("harbourhistory") && s.ends_with('…')), "the site ends in …: {}", scene.drawn_text());
    let r = scene.web_rect().unwrap();
    let (boxed, skip) = scene.web_box_quads_for_test(&gpu);
    let s = scene.scale;
    assert!(boxed[skip..].iter().all(|q| q.clip.is_some() || q.rect[0] + q.rect[2] <= r.right() * s + 1.0), "nothing past the box's right edge");
}

/// Case 15 (the bar): the WEB bank while the reader has the keys.
#[test]
fn the_bar_shows_the_web_bank() {
    let dir = library("web-bar");
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    assert!(scene.web_link().is_none());
    let groups = scene.bar_groups();
    let web = groups.iter().find(|g| g.tag == "WEB").expect("a WEB bank");
    let caps: Vec<(Vec<String>, String)> = web
        .items
        .iter()
        .filter_map(|i| match i {
            super::super::bar::Item::Btn(b) => Some((b.keys.clone(), b.word.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        caps,
        vec![
            (vec!["↑".to_string(), "↓".to_string(), "PgUp".to_string()], "scroll".to_string()),
            // (10.10b-1c: Tab chooses a link.)
            (vec!["Tab".to_string()], "link".to_string()),
            // (10.10b-2d-1: C keeps a copy.)
            (vec!["C".to_string()], "keep a copy".to_string()),
            (vec!["Ctrl+Shift+W".to_string()], "browser".to_string()),
            (vec!["Esc".to_string()], "back".to_string()),
        ]
    );
    for (keys, _) in &caps {
        for k in keys {
            assert!(super::super::caps::chord(k).is_some(), "{k} is a key the bar can press");
        }
    }
    let (tag, hints) = scene.mode_hints().expect("the reader's hints");
    assert_eq!(tag, "WEB");
    assert!(hints.contains("Esc") && hints.contains("Tab link"), "{hints}");
}

/// Case 15 (the keys): each key the bank names does what it says, in
/// each state.
#[test]
fn each_key_the_bank_names_works_in_each_state() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-bar-keys");
    for state in ["reading", "article", "thin", "local"] {
        let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
        scene.settings.local = state == "local";
        let mut app = App::new(scene, crate::sync::Sync::off(Instant::now()), None);
        ctrl_shift_w(&mut app);
        assert!(app.scene.side_pane_is_open(SidePane::Web), "{state}: open");
        // The App started the read on its thread (tests' fetcher refuses):
        // its request comes back, and the canned page lands for it.
        if state != "local" {
            let (read, _) = app.web_reads.1.recv_timeout(std::time::Duration::from_secs(20)).expect("the read came back");
            match state {
                "article" => app.scene.web_read_answered(read, Ok(page("article"))),
                "thin" => app.scene.web_read_answered(read, Ok(page("thin"))),
                _ => {}
            }
        }
        app.scene.frame(&gpu, Instant::now());
        let selection = app.scene.selection;
        // Scroll: ↓ and PgUp move the article (and never the map).
        key(&mut app, Key::Named(NamedKey::PageDown), ModifiersState::empty());
        let down = app.scene.web_scroll_for_test();
        if state == "article" {
            assert!(down > 0.0, "{state}: PgDn scrolled");
        }
        key(&mut app, Key::Named(NamedKey::PageUp), ModifiersState::empty());
        assert_eq!(app.scene.web_scroll_for_test(), 0.0, "{state}: PgUp scrolled back");
        key(&mut app, Key::Named(NamedKey::ArrowDown), ModifiersState::empty());
        if state == "article" {
            assert!(app.scene.web_scroll_for_test() > 0.0, "{state}: ↓ scrolled");
        }
        key(&mut app, Key::Named(NamedKey::ArrowUp), ModifiersState::empty());
        assert_eq!(app.scene.web_scroll_for_test(), 0.0, "{state}: ↑ scrolled back");
        assert_eq!(app.scene.selection, selection, "{state}: the arrows never move the map's selection");
        // Browser: Ctrl+Shift+W opens the link; the reader stays.
        ctrl_shift_w(&mut app);
        assert_eq!(app.opened_urls, vec![LINK.to_string()], "{state}: the browser had the link");
        assert!(app.scene.side_pane_is_open(SidePane::Web), "{state}: the reader stays open");
        // Back: Esc closes.
        key(&mut app, Key::Named(NamedKey::Escape), ModifiersState::empty());
        assert!(!app.scene.side_pane_is_open(SidePane::Web), "{state}: Esc closed it");
    }
}

/// Case 16: the notes' text and the strip's measure 4.5:1 on their fill
/// in every built-in theme.
#[test]
fn the_reader_text_contrast_passes_every_theme() {
    let dir = library("web-contrast");
    for (style, palette, label) in [
        (Style::Default, Palette::Dark, "obsidian-dark"),
        (Style::Default, Palette::Light, "obsidian-light"),
        (Style::SiliconRig, Palette::Dark, "silicon-rig-dark"),
        (Style::SiliconRig, Palette::Light, "silicon-rig-light"),
    ] {
        let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
        scene.set_style(style);
        scene.set_palette(palette);
        for (what, ink, fill) in super::contrast_pairs(&scene.theme) {
            let ratio = super::super::rules_pane::blended_contrast(ink, fill, 1.0, fill);
            assert!(ratio >= 4.5, "{label}: {what} {ratio:.2}:1 < 4.5:1");
        }
    }
}

/// Case 8 (the scene half): refused as today, nothing opened, nothing asked.
#[test]
fn a_page_without_a_web_link_is_refused_as_today() {
    let dir = library("web-refused");
    for (focus, words) in [
        ("claim", "\"A claim\" has no link to open (a work's link: line)"),
        ("no-link", "\"A work with no link\" has no link to open (a work's link: line)"),
        ("ftp-work", "Only web links open from here (http or https), not \"ftp://x\""),
    ] {
        let mut scene = scene_on(&dir, 2560.0, 1400.0, focus);
        assert!(scene.web_link().is_none());
        assert_eq!(scene.said_text(), Some(words), "{focus}");
        assert!(!scene.side_pane_is_open(SidePane::Web), "{focus}: no reader");
        assert!(scene.take_web_read().is_none(), "{focus}: nothing asked");
    }
}

/// Case 10 (the scene half): an answer for another opening is dropped.
#[test]
fn a_late_answer_is_dropped() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-late");
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    assert!(scene.web_link().is_none());
    let a = scene.take_web_read().unwrap();
    scene.close_web();
    scene.go("rates", Instant::now(), true);
    assert!(scene.web_link().is_none());
    let b = scene.take_web_read().unwrap();
    assert_eq!(b.url, LINK_B);
    scene.web_read_answered(a.clone(), Ok(page("article")));
    scene.frame(&gpu, Instant::now());
    assert!(!scene.drew("The noon gun"), "A's answer dropped");
    assert!(scene.drew("Reading news.example…"), "{}", scene.drawn_text());
    scene.web_read_answered(b, Ok(page("cloudflare")));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drawn_text().contains("The site sent a robot check, not the article."), "{}", scene.drawn_text());
    scene.close_web();
    scene.web_read_answered(a, Ok(page("article")));
    assert!(!scene.side_pane_is_open(SidePane::Web), "an answer with nothing open opens nothing");
}

/// Case 11 (the scene half): the same link again shows the kept page.
#[test]
fn the_same_link_again_shows_the_last_page_at_once() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-again");
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, page("article"));
    scene.close_web();
    assert!(scene.web_link().is_none());
    assert!(scene.take_web_read().is_none(), "no second fetch");
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("The noon gun"), "shown at once: {}", scene.drawn_text());
    // Text is kept too.
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, page("text"));
    scene.close_web();
    assert!(scene.web_link().is_none());
    assert!(scene.take_web_read().is_none(), "text: no second fetch");
}

/// Review r1: a page that isn't read (a 429's "try again later", a robot
/// check, a dead link, a thin page, a PDF, other) is never kept: Esc, then
/// Ctrl+Shift+W on the same work fetches again.
#[test]
fn a_page_not_read_is_fetched_again() {
    let dir = library("web-again-not-read");
    for kind in ["429", "cloudflare", "captcha", "dead", "500", "thin", "pdf", "other"] {
        let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
        read_in(&mut scene, page(kind));
        scene.close_web();
        assert!(scene.web_link().is_none(), "{kind}: the reader opened, no browser");
        assert!(scene.take_web_read().is_some(), "{kind}: asked the site again");
    }
}
