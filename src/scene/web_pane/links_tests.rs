//! 10.10b-1c: the web reader's links, Tab and Enter, drag-select and
//! Ctrl+C, and the reader in the page window. Every page comes from
//! `web::read` on the fake `Fetcher` (`tests/fixtures/web/`, or made-up
//! HTML built from the article fixture): no test reaches `CurlFetcher` or
//! the network. What opens is read off the URL queued for the browser
//! (`Scene::take_open_url`, or the App's `opened_urls` in dry mode).

use std::time::{Duration, Instant};

use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::super::side_pane::SidePane;
use super::super::tests::gpu;
use super::super::Scene;
use super::tests::{ctrl_shift_w, fetched, fixture, key, library, page, page_from, read_in, scene_on, LINK};
use super::{State, WebRead};
use crate::app::App;
use crate::gpu::Quad;
use crate::looks::Style;
use crate::plex::{Rect, PAGE_X};
use crate::theme::{Palette, Rgb, SELECTION_ALPHA};

/// The article fixture's one in-text link, as `extract` makes it.
const SOUND: &str = "https://harbour.example/notes/sound-delay";
const LOG: &str = "https://harbour.example/notes/log";
const RECKON: &str = "https://other.example/reckoning";

/// The article with two more links before the fixture's own, so Tab has
/// three to step through (the log, the reckoning, the sound delay).
fn three_links() -> super::WebPage {
    let html = String::from_utf8(fixture("article.html")).unwrap();
    let html = html
        .replace("wrote every correction in the station log", "wrote every correction in <a href=\"/notes/log\">the station log</a>")
        .replace("The third was dead reckoning", "The third was <a href=\"https://other.example/reckoning\">dead reckoning</a>");
    page_from(fetched(200, "text/html; charset=utf-8", html.into_bytes()))
}

/// Where the body's text is drawn (logical): the column's left, the top
/// its pieces hang from, and the body's clip. Read off the last frame
/// (the last piece's bottom, `last_line`), so it holds in either window.
fn origin(scene: &Scene) -> (f32, f32, Rect) {
    let r = scene.web_rect().expect("the reader shows");
    let pad = if r.w < 380.0 || r.h < 420.0 { 14.0 } else { 20.0 };
    let open = scene.docs.web.open.as_ref().expect("open");
    let cache = open.cache.as_ref().expect("the article is laid out");
    let last = cache.pieces.last().expect("pieces");
    let (bottom, _) = open.last_line.expect("a frame drew the body");
    let top = bottom - (last.y + last.shown.h);
    let body_y = top - 12.0 + open.scroll;
    (r.x + pad, top, Rect::new(r.x, body_y, r.w, (r.bottom() - body_y - 4.0).max(0.0)))
}

/// Every line box of the article's links that shows whole in the body.
fn link_boxes(scene: &Scene) -> Vec<(String, Rect, (usize, usize))> {
    let (ox, top, body) = origin(scene);
    let cache = scene.docs.web.open.as_ref().unwrap().cache.as_ref().unwrap();
    let mut out = Vec::new();
    for (i, p) in cache.pieces.iter().enumerate() {
        for (url, ur, n) in &p.urls {
            let at = Rect::new(ox + p.x + ur.x, top + p.y + ur.y, ur.w, ur.h);
            if at.y >= body.y && at.bottom() <= body.bottom() {
                out.push((url.clone(), at, (i, *n)));
            }
        }
    }
    out
}

/// The article's links that show whole in the body, in reading order, by
/// their first line's box (a wrapped link has a box on each line).
fn links(scene: &Scene) -> Vec<(String, Rect)> {
    let mut out: Vec<(String, Rect, (usize, usize))> = Vec::new();
    for (url, at, key) in link_boxes(scene) {
        if out.last().is_none_or(|l| l.2 != key) {
            out.push((url, at, key));
        }
    }
    out.into_iter().map(|(u, r, _)| (u, r)).collect()
}

fn link_rect(scene: &Scene, url: &str) -> Rect {
    links(scene).into_iter().find(|(u, _)| u == url).map(|(_, r)| r).unwrap_or_else(|| panic!("{url} shows whole: {:?}", links(scene)))
}

/// A line of plain text in view (whole in the body, 20 letters or more,
/// with no link on it): the line and where its piece's lines hang from
/// (logical). (Its `top` is the line's own, from the piece's.)
fn plain_line(scene: &Scene) -> (crate::text::TextLine, f32, f32) {
    let (ox, top, body) = origin(scene);
    let cache = scene.docs.web.open.as_ref().unwrap().cache.as_ref().unwrap();
    for p in &cache.pieces {
        let (px, py) = (ox + p.x, top + p.y);
        for line in &p.lines {
            let (y0, y1) = (py + line.top, py + line.top + line.height);
            let linked = p.urls.iter().any(|(_, r, _)| py + r.y < y1 && py + r.bottom() > y0);
            if !linked && y0 >= body.y && y1 <= body.bottom() && line.glyphs.len() > 20 {
                return (line.clone(), px, py);
            }
        }
    }
    panic!("no plain line in view")
}

/// A point in the middle of a plain line's third letter.
fn plain_point(scene: &Scene) -> (f32, f32) {
    let (line, px, py) = plain_line(scene);
    let g = &line.glyphs[2];
    (px + g.x + g.w * 0.5, py + line.top + line.height * 0.5)
}

/// A press, an optional move, a release, as the App sends them (the
/// release clicks unless a drag took it). Physical = logical (scale 1).
fn press(scene: &mut Scene, at: (f32, f32), to: Option<(f32, f32)>) {
    let now = Instant::now();
    let s = scene.scale;
    scene.text_mouse_down(at.0 * s, at.1 * s, now);
    let end = to.unwrap_or(at);
    if to.is_some() && scene.text_dragging() {
        scene.text_mouse_drag(end.0 * s, end.1 * s);
    }
    if !scene.text_mouse_up() {
        scene.click(end.0 * s, end.1 * s, now);
    }
}

/// `press`, in the page window: (lx, ly) are layout coordinates (past
/// `PAGE_X`), turned into the page window's pixels and back as its events are.
fn page_press(scene: &mut Scene, at: (f32, f32), to: Option<(f32, f32)>) {
    let now = Instant::now();
    let point = |s: &Scene, (lx, ly): (f32, f32)| s.page_point((lx - PAGE_X) * s.scale, ly * s.scale);
    scene.on_page(|s| {
        let (x, y) = point(s, at);
        s.text_mouse_down(x, y, now);
        let end = to.unwrap_or(at);
        let (ex, ey) = point(s, end);
        if to.is_some() && s.text_dragging() {
            s.text_mouse_drag(ex, ey);
        }
        if !s.text_mouse_up() {
            s.click(ex, ey, now);
        }
    });
}

fn rgb_of(q: &Quad) -> Rgb {
    [(q.tint[0] * 255.0).round() as u8, (q.tint[1] * 255.0).round() as u8, (q.tint[2] * 255.0).round() as u8]
}

/// The selection's quads on a frame: filled, in the selection's colour
/// (`text_selected` since 9.3e), at its alpha.
fn selected_quads(quads: &[Quad], t: &crate::theme::Theme) -> Vec<Quad> {
    let fill = t.roles().into_iter().find(|(n, _)| *n == "text_selected").map_or(t.selected, |(_, c)| c);
    quads.iter().filter(|q| q.picture.is_none() && q.segment.is_none() && q.shape[1] == 0.0 && rgb_of(q) == fill && (q.tint[3] - SELECTION_ALPHA).abs() < 0.01).cloned().collect()
}

/// An edge in `focus` round `r` (logical; `shift` moves it left by the
/// page window's offset): an outline, no fill.
fn focus_edge_round(quads: &[Quad], t: &crate::theme::Theme, r: Rect, s: f32, shift: f32) -> bool {
    quads.iter().any(|q| {
        let [x, y, w, h] = q.rect;
        q.shape[1] > 0.0 && rgb_of(q) == t.focus && x <= (r.x - shift) * s + 0.5 && y <= r.y * s + 0.5 && x + w >= (r.right() - shift) * s - 0.5 && y + h >= r.bottom() * s - 0.5 && w <= (r.w + 16.0) * s && h <= (r.h + 10.0) * s
    })
}

fn opened(app: &mut App) -> Vec<String> {
    std::mem::take(&mut app.opened_urls)
}

fn app_on(dir: &delve::testdir::TestDir, w: f32, h: f32, page: super::WebPage) -> App {
    let mut scene = scene_on(dir, w, h, "keepers");
    read_in(&mut scene, page);
    App::new(scene, crate::sync::Sync::off(Instant::now()), None)
}

fn named(app: &mut App, k: NamedKey) {
    key(app, Key::Named(k), ModifiersState::empty());
}

fn ctrl_c(app: &mut App) {
    key(app, Key::Character("c".into()), ModifiersState::CONTROL);
}

/// Case 1: a click on the in-text link queues it for the browser once and
/// keeps the reader where it was; a click on plain text queues nothing.
#[test]
fn a_click_on_a_link_opens_it_in_the_browser() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-click");
    assert_eq!(page("article").markdown.matches("(https://harbour.example/notes/sound-delay)").count(), 1, "extract made the link whole: {}", page("article").markdown);
    let mut scene = scene_on(&dir, 2560.0, 1400.0, "keepers");
    read_in(&mut scene, page("article"));
    scene.frame(&gpu, Instant::now());
    assert!(!scene.web_boxed(), "the notes' place");
    let r = link_rect(&scene, SOUND);
    let scroll = scene.web_scroll_for_test();
    press(&mut scene, r.mid(), None);
    assert_eq!(scene.take_open_url().as_deref(), Some(SOUND), "the link went to the browser");
    assert_eq!(scene.take_open_url(), None, "once");
    assert_eq!(scene.said_text(), Some("Opened harbour.example"));
    assert!(scene.side_pane_is_open(SidePane::Web), "the reader stays");
    assert_eq!(scene.web_scroll_for_test(), scroll, "at the same scroll");
    scene.frame(&gpu, Instant::now());
    let plain = plain_point(&scene);
    press(&mut scene, plain, None);
    assert_eq!(scene.take_open_url(), None, "plain text opens nothing");
    assert!(scene.side_pane_is_open(SidePane::Web), "and keeps the reader");
}

/// Case 2: the same in the box over the map (and at 1440x700, where the
/// reader keeps the notes' place); the veil still closes the box.
#[test]
fn a_click_on_a_link_in_the_box_opens_it() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-box");
    for (w, h) in [(560.0, 480.0), (1440.0, 700.0)] {
        let mut scene = scene_on(&dir, w, h, "keepers");
        read_in(&mut scene, page("article"));
        scene.frame(&gpu, Instant::now());
        // Scrolled until the link shows whole.
        for _ in 0..40 {
            if links(&scene).iter().any(|(u, _)| u == SOUND) {
                break;
            }
            scene.web_scroll(48.0);
            scene.frame(&gpu, Instant::now());
        }
        let r = link_rect(&scene, SOUND);
        press(&mut scene, r.mid(), None);
        assert_eq!(scene.take_open_url().as_deref(), Some(SOUND), "{w}x{h}: the link opened");
        assert!(scene.web_open(), "{w}x{h}: the reader stays");
        scene.frame(&gpu, Instant::now());
        let plain = plain_point(&scene);
        press(&mut scene, plain, None);
        assert_eq!(scene.take_open_url(), None, "{w}x{h}: plain text opens nothing");
        assert!(scene.web_open(), "{w}x{h}: and keeps the reader");
        if scene.web_boxed() {
            let r = scene.web_rect().unwrap();
            let veil = (r.x / 2.0, r.mid().1);
            press(&mut scene, veil, None);
            assert!(!scene.web_open(), "{w}x{h}: the veil closes it");
        }
    }
}

/// Case 3: a hand over a link, none over plain text, in the notes' place
/// and in the box.
#[test]
fn the_pointer_is_a_hand_over_a_link_only() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-hand");
    for (w, h) in [(2560.0, 1400.0), (560.0, 480.0)] {
        let mut scene = scene_on(&dir, w, h, "keepers");
        read_in(&mut scene, page("article"));
        scene.frame(&gpu, Instant::now());
        for _ in 0..40 {
            if links(&scene).iter().any(|(u, _)| u == SOUND) {
                break;
            }
            scene.web_scroll(48.0);
            scene.frame(&gpu, Instant::now());
        }
        let r = link_rect(&scene, SOUND);
        assert_eq!(scene.side_pane_pointing(r.mid().0, r.mid().1), Some(true), "{w}x{h}: a hand over the link");
        assert!(scene.pointing(r.mid().0, r.mid().1), "{w}x{h}: pointing");
        let (px, py) = plain_point(&scene);
        assert!(!scene.pointing(px, py), "{w}x{h}: no hand over plain text");
    }
}

/// Case 4: Tab, Tab, Shift+Tab, round past the last; the chosen link's
/// `focus` edge; Enter opens it; Esc clears the choice, then closes.
#[test]
fn tab_chooses_links_in_view_and_enter_opens_one() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-tab");
    let mut app = app_on(&dir, 2560.0, 1400.0, three_links());
    app.scene.frame(&gpu, Instant::now());
    let order: Vec<String> = links(&app.scene).into_iter().map(|(u, _)| u).collect();
    assert_eq!(order, vec![LOG.to_string(), RECKON.to_string(), SOUND.to_string()], "three links show whole");
    let t = app.scene.theme.clone();
    let s = app.scene.scale;
    let edge_on = |app: &mut App, url: &str| {
        let quads = app.scene.frame(&gpu, Instant::now());
        let r = link_rect(&app.scene, url);
        focus_edge_round(&quads, &t, r, s, 0.0)
    };
    assert!(!edge_on(&mut app, LOG), "nothing chosen yet");
    named(&mut app, NamedKey::Tab);
    assert!(edge_on(&mut app, LOG), "Tab: the first link");
    assert!(!edge_on(&mut app, RECKON));
    named(&mut app, NamedKey::Tab);
    assert!(edge_on(&mut app, RECKON) && !edge_on(&mut app, LOG), "Tab again: the next");
    key(&mut app, Key::Named(NamedKey::Tab), ModifiersState::SHIFT);
    assert!(edge_on(&mut app, LOG) && !edge_on(&mut app, RECKON), "Shift+Tab: the one before");
    named(&mut app, NamedKey::Tab);
    named(&mut app, NamedKey::Tab);
    assert!(edge_on(&mut app, SOUND), "the last");
    named(&mut app, NamedKey::Tab);
    assert!(edge_on(&mut app, LOG), "past the last: round to the first");
    let selection = app.scene.selection;
    let scroll = app.scene.web_scroll_for_test();
    named(&mut app, NamedKey::Enter);
    assert_eq!(opened(&mut app), vec![LOG.to_string()], "Enter opens the chosen link");
    assert_eq!(app.scene.said_text(), Some("Opened harbour.example"));
    assert!(app.scene.web_open() && app.scene.web_scroll_for_test() == scroll, "the reader stays, at the same scroll");
    assert_eq!(app.scene.selection, selection, "the map's selection never moved");
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.web_open(), "Esc with a link chosen keeps the reader");
    assert!(!edge_on(&mut app, LOG), "and clears the choice");
    named(&mut app, NamedKey::Enter);
    assert!(opened(&mut app).is_empty(), "nothing chosen: Enter opens nothing");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.web_open(), "Esc again closes it");
}

/// Case 5: no link to choose says so, and Enter opens nothing; any scroll
/// clears a chosen link.
#[test]
fn with_no_link_in_view_tab_says_so() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-none");
    let local = || {
        let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
        scene.settings.local = true;
        assert!(scene.web_link().is_none());
        scene
    };
    let read = |kind: &str| {
        let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
        read_in(&mut scene, page(kind));
        scene
    };
    let failed = || {
        let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
        assert!(scene.web_link().is_none());
        let r = scene.take_web_read().unwrap();
        scene.web_read_answered(r, Err("couldn't read it: curl: (6) Could not resolve host".into()));
        scene
    };
    let reading = || {
        let mut scene = scene_on(&dir, 1440.0, 900.0, "keepers");
        assert!(scene.web_link().is_none());
        scene
    };
    let mut cases: Vec<(&str, Scene)> = vec![("reading", reading()), ("local", local()), ("failed", failed()), ("text", read("text"))];
    for kind in ["thin", "cloudflare", "dead", "pdf", "other"] {
        cases.push((kind, read(kind)));
    }
    // The article in the box, at its top: the link is further down.
    let mut top = scene_on(&dir, 560.0, 480.0, "keepers");
    read_in(&mut top, page("article"));
    cases.push(("article at its top, 560x480", top));
    for (what, scene) in cases {
        let mut app = App::new(scene, crate::sync::Sync::off(Instant::now()), None);
        app.scene.frame(&gpu, Instant::now());
        if what.starts_with("article") {
            assert!(links(&app.scene).is_empty(), "{what}: no link shows");
        }
        named(&mut app, NamedKey::Tab);
        assert_eq!(app.scene.said_text(), Some("No link in view"), "{what}");
        assert!(app.scene.web_open(), "{what}: the reader stays");
        named(&mut app, NamedKey::Enter);
        assert!(opened(&mut app).is_empty(), "{what}: Enter opens nothing");
    }
    // A scroll (a key or the wheel) clears a chosen link.
    for how in ["down", "wheel"] {
        let mut app = app_on(&dir, 2560.0, 1400.0, three_links());
        let t = app.scene.theme.clone();
        app.scene.frame(&gpu, Instant::now());
        named(&mut app, NamedKey::Tab);
        let quads = app.scene.frame(&gpu, Instant::now());
        assert!(focus_edge_round(&quads, &t, link_rect(&app.scene, LOG), 1.0, 0.0), "{how}: chosen");
        match how {
            "down" => named(&mut app, NamedKey::ArrowDown),
            _ => {
                let r = app.scene.web_rect().unwrap();
                app.scene.scroll_at(r.mid().0, r.mid().1, 1.0);
            }
        }
        assert!(app.scene.web_scroll_for_test() > 0.0, "{how}: scrolled");
        let quads = app.scene.frame(&gpu, Instant::now());
        // (Review r1: no edge round any link in view, not only the one chosen.)
        assert!(app.scene.docs.web.open.as_ref().unwrap().chosen.is_none(), "{how}: nothing chosen after a scroll");
        for (url, r) in links(&app.scene) {
            assert!(!focus_edge_round(&quads, &t, r, 1.0, 0.0), "{how}: no edge round {url} after a scroll");
        }
        named(&mut app, NamedKey::Enter);
        assert!(opened(&mut app).is_empty(), "{how}: the choice went with the scroll");
    }
}

/// Review r1: a choice made by Tab never names another link after the
/// body is laid out again (a resize, the page window): either nothing is
/// chosen (no edge, Enter opens nothing) or it is still the same link.
#[test]
fn a_chosen_link_stays_the_same_link_or_none_after_a_relayout() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-relayout");
    for how in ["resize to 560x480", "resize to 1440x900", "the page window"] {
        let mut app = app_on(&dir, 2560.0, 1400.0, three_links());
        app.scene.frame(&gpu, Instant::now());
        for _ in 0..3 {
            named(&mut app, NamedKey::Tab);
            app.scene.frame(&gpu, Instant::now());
        }
        let chosen_url = |app: &App| {
            let open = app.scene.docs.web.open.as_ref().unwrap();
            open.chosen.map(|k| open.links.iter().find(|l| l.key == k).map(|l| l.url.clone()))
        };
        assert_eq!(chosen_url(&app), Some(Some(SOUND.to_string())), "{how}: three Tabs choose the third link");
        let t = app.scene.theme.clone();
        let (quads, shift) = match how {
            "resize to 560x480" => {
                app.scene.resize(560.0, 480.0, 1.0);
                (app.scene.frame(&gpu, Instant::now()), 0.0)
            }
            "resize to 1440x900" => {
                app.scene.resize(1440.0, 900.0, 1.0);
                (app.scene.frame(&gpu, Instant::now()), 0.0)
            }
            _ => {
                app.scene.open_page_window(720.0, 900.0, 1.0);
                app.scene.frame(&gpu, Instant::now());
                (app.scene.page_frame(&gpu, Instant::now()), PAGE_X)
            }
        };
        match chosen_url(&app) {
            None => {
                for (url, r) in links(&app.scene) {
                    assert!(!focus_edge_round(&quads, &t, r, 1.0, shift), "{how}: nothing chosen, yet an edge round {url}");
                }
                named(&mut app, NamedKey::Enter);
                assert!(opened(&mut app).is_empty() && app.scene.take_open_url().is_none(), "{how}: nothing chosen, Enter opens nothing");
            }
            Some(url) => {
                assert_eq!(url.as_deref(), Some(SOUND), "{how}: the choice names another link, or none, after the relayout");
                named(&mut app, NamedKey::Enter);
                let mut got = opened(&mut app);
                got.extend(app.scene.take_open_url());
                assert_eq!(got, vec![SOUND.to_string()], "{how}: Enter opens the link that was chosen");
            }
        }
    }
}

/// Case 6: a drag over two lines selects them and Ctrl+C copies exactly
/// those words; a double-click takes one word; a drag that starts on a
/// link selects and opens nothing; a short press on one opens it.
#[test]
fn a_drag_selects_and_ctrl_c_copies_it() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-select");
    let mut app = app_on(&dir, 2560.0, 1400.0, page("article"));
    app.scene.set_palette(Palette::Dark);
    let t = app.scene.theme.clone();
    let quads = app.scene.frame(&gpu, Instant::now());
    assert!(selected_quads(&quads, &t).is_empty(), "nothing selected yet");
    // From the third letter of a plain paragraph's first line to the
    // seventh letter of its second.
    let (ox, top, _) = origin(&app.scene);
    let (piece_lines, px, py) = {
        let cache = app.scene.docs.web.open.as_ref().unwrap().cache.as_ref().unwrap();
        let p = cache.pieces.iter().find(|p| p.urls.is_empty() && p.lines.len() >= 2 && p.lines[0].glyphs.len() > 20).expect("a plain paragraph of two lines");
        (p.lines.clone(), ox + p.x, top + p.y)
    };
    let (l0, l1) = (&piece_lines[0], &piece_lines[1]);
    let (g0, g1) = (&l0.glyphs[2], &l1.glyphs[6]);
    let from = (px + g0.x + g0.w * 0.2, py + l0.top + l0.height * 0.5);
    let to = (px + g1.x + g1.w * 0.8, py + l1.top + l1.height * 0.5);
    press(&mut app.scene, from, Some(to));
    assert!(app.scene.take_open_url().is_none());
    let quads = app.scene.frame(&gpu, Instant::now());
    let sel = selected_quads(&quads, &t);
    assert!(sel.len() >= 2, "two lines selected: {} quads", sel.len());
    let want = format!("{}{}{}", &l0.text[g0.start..], l0.after, &l1.text[..g1.end]);
    ctrl_c(&mut app);
    assert_eq!(app.scene.copied.take().as_deref(), Some(want.as_str()), "Ctrl+C copies the dragged words");
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Copied")), "{:?}", app.scene.said_text());
    // A double-click: one word.
    let word_at = l0.text.find("the ").map(|i| i + 1).unwrap_or(4);
    let g = l0.glyphs.iter().find(|g| g.start >= word_at).unwrap();
    let at = (px + g.x + g.w * 0.5, py + l0.top + l0.height * 0.5);
    press(&mut app.scene, at, None);
    press(&mut app.scene, at, None);
    let word: String = {
        let start = l0.text[..g.start].rfind(|c: char| !c.is_alphanumeric()).map_or(0, |i| i + 1);
        let end = l0.text[g.start..].find(|c: char| !c.is_alphanumeric()).map_or(l0.text.len(), |i| g.start + i);
        l0.text[start..end].to_string()
    };
    ctrl_c(&mut app);
    assert_eq!(app.scene.copied.take().as_deref(), Some(word.as_str()), "a double-click takes one word");
    named(&mut app, NamedKey::Escape);
    // A drag from the link: nothing selected, nothing opened.
    app.scene.frame(&gpu, Instant::now());
    let r = link_rect(&app.scene, SOUND);
    press(&mut app.scene, r.mid(), Some((r.mid().0 + 80.0, r.mid().1 + 40.0)));
    assert_eq!(app.scene.take_open_url(), None, "a drag from a link opens nothing");
    let quads = app.scene.frame(&gpu, Instant::now());
    assert!(selected_quads(&quads, &t).is_empty(), "and selects nothing");
    // A press and release under the drag threshold on it opens it.
    press(&mut app.scene, r.mid(), Some((r.mid().0 + 2.0, r.mid().1)));
    assert_eq!(app.scene.take_open_url().as_deref(), Some(SOUND), "a short press opens it");
    // A drag over the link's whole paragraph: the link's words are
    // copied with the rest.
    let (ox, top, _) = origin(&app.scene);
    let (lines, px, py) = {
        let cache = app.scene.docs.web.open.as_ref().unwrap().cache.as_ref().unwrap();
        let p = cache.pieces.iter().find(|p| p.urls.iter().any(|(u, ..)| u == SOUND)).unwrap();
        (p.lines.clone(), ox + p.x, top + p.y)
    };
    let (first, last) = (&lines[0], lines.last().unwrap());
    let end = last.glyphs.last().unwrap();
    press(&mut app.scene, (px + first.glyphs[0].x + 0.5, py + first.top + first.height * 0.5), Some((px + end.x + end.w, py + last.top + last.height * 0.5)));
    let quads = app.scene.frame(&gpu, Instant::now());
    assert!(!selected_quads(&quads, &t).is_empty(), "the paragraph is selected");
    ctrl_c(&mut app);
    assert!(app.scene.copied.take().is_some_and(|c| c.contains("about four seconds")), "the link's words are copied with the rest");
}

/// Case 7: what clears a selection, and Ctrl+C with none.
#[test]
fn what_clears_a_selection() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-clear");
    let select = |app: &mut App| {
        app.scene.frame(&gpu, Instant::now());
        let (line, px, py) = plain_line(&app.scene);
        let (a, b) = (&line.glyphs[1], &line.glyphs[12]);
        press(&mut app.scene, (px + a.x + 1.0, py + line.top + 4.0), Some((px + b.x + b.w - 1.0, py + line.top + 4.0)));
        let t = app.scene.theme.clone();
        let quads = app.scene.frame(&gpu, Instant::now());
        assert!(!selected_quads(&quads, &t).is_empty(), "selected");
    };
    let has_sel = |app: &mut App| {
        let t = app.scene.theme.clone();
        let quads = app.scene.frame(&gpu, Instant::now());
        !selected_quads(&quads, &t).is_empty()
    };
    // Esc clears it first; Esc again closes.
    let mut app = app_on(&dir, 2560.0, 1400.0, page("article"));
    select(&mut app);
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.web_open() && !has_sel(&mut app), "Esc clears the selection, the reader stays");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.web_open(), "Esc again closes");
    // A press on the map clears it (wide window).
    let mut app = app_on(&dir, 2560.0, 1400.0, page("article"));
    select(&mut app);
    let die = app.scene.layout.die;
    let s = app.scene.scale;
    app.scene.text_mouse_down((die.x + 30.0) * s, (die.bottom() - 30.0) * s, Instant::now());
    app.scene.text_mouse_up();
    assert!(!has_sel(&mut app), "a press on the map clears it");
    // Scrolling keeps it.
    select(&mut app);
    named(&mut app, NamedKey::ArrowDown);
    assert!(app.scene.web_scroll_for_test() > 0.0 && has_sel(&mut app), "a scroll keeps it");
    // A new answer for the reader drops it.
    let gen = {
        let open = app.scene.docs.web.open.as_mut().unwrap();
        open.state = State::Reading;
        open.gen
    };
    app.scene.web_read_answered(WebRead { gen, url: LINK.into() }, Ok(page("article")));
    assert!(!has_sel(&mut app), "a new answer drops it");
    // Closing drops it.
    app.scene.copied = None;
    select(&mut app);
    app.scene.close_web();
    ctrl_shift_w(&mut app);
    assert!(app.scene.web_open(), "the same link again shows the last page at once");
    assert!(!has_sel(&mut app), "closing dropped it");
    // With nothing selected, Ctrl+C does as before the reader had a
    // selection: it holds the centre and copies its title.
    app.scene.copied = None;
    ctrl_c(&mut app);
    assert_eq!(app.scene.copied.take().as_deref(), Some("Keepers and their clocks"), "Ctrl+C with nothing selected: as before");
    assert!(app.scene.web_open(), "and the reader stays");
}

/// The App's read for the opening it asked for (the tests' fetcher
/// refuses), answered with `page`.
fn land(app: &mut App, page: super::WebPage) {
    let (read, _) = app.web_reads.1.recv_timeout(Duration::from_secs(20)).expect("the read came back");
    app.scene.web_read_answered(read, Ok(page));
}

/// Case 8: the reader in the page window: drawn there, nothing of it in
/// the main window; a link click, the wheel, a drag and Ctrl+C there; the
/// keys from either window.
#[test]
fn the_reader_works_in_the_page_window() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-page");
    let scene = scene_on(&dir, 1440.0, 900.0, "keepers");
    let mut app = App::new(scene, crate::sync::Sync::off(Instant::now()), None);
    app.scene.open_page_window(720.0, 900.0, 1.0);
    ctrl_shift_w(&mut app);
    assert!(app.scene.web_open(), "Ctrl+Shift+W opened the reader");
    land(&mut app, three_links());
    app.scene.set_palette(Palette::Dark);
    let t = app.scene.theme.clone();
    let main = app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew("Work · web page"), "the main window draws none of it: {}", app.scene.drawn_text());
    assert!(!app.scene.web_boxed(), "no box");
    let size = app.scene.size;
    assert!(!main.iter().any(|q| q.rect[0] <= 0.5 && q.rect[1] <= 0.5 && q.rect[2] >= size.0 - 0.5 && q.tint[3] < 1.0 && q.tint[3] > 0.0 && q.picture.is_none()), "no veil over the main window");
    let die = app.scene.layout.die;
    app.scene.click(die.mid().0 * app.scene.scale, die.mid().1 * app.scene.scale, Instant::now());
    assert!(app.scene.web_open(), "a click on the map hits the map, not a veil");
    app.scene.page_frame(&gpu, Instant::now());
    assert!(app.scene.drew("Work · web page"), "the page window draws it: {}", app.scene.drawn_text());
    let r = app.scene.web_rect().unwrap();
    assert!(r.x >= PAGE_X, "in the page window's part of the layout");
    // A link click there.
    let lr = link_rect(&app.scene, LOG);
    page_press(&mut app.scene, lr.mid(), None);
    assert_eq!(app.scene.take_open_url().as_deref(), Some(LOG), "a link click in the page window opens it");
    // The wheel.
    app.scene.on_page(|s| {
        let (x, y) = s.page_point((r.mid().0 - PAGE_X) * s.scale, r.mid().1 * s.scale);
        s.scroll_at(x, y, 2.0);
    });
    assert!(app.scene.web_scroll_for_test() > 0.0, "the wheel scrolls it there");
    named(&mut app, NamedKey::Home);
    assert_eq!(app.scene.web_scroll_for_test(), 0.0, "Home, pressed from either window");
    // A drag selects, Ctrl+C copies.
    app.scene.page_frame(&gpu, Instant::now());
    let (line, px, py) = plain_line(&app.scene);
    let (a, b) = (&line.glyphs[0], &line.glyphs[10]);
    page_press(&mut app.scene, (px + a.x + 1.0, py + line.top + 4.0), Some((px + b.x + b.w - 1.0, py + line.top + 4.0)));
    let quads = app.scene.page_frame(&gpu, Instant::now());
    assert!(!selected_quads(&quads, &t).is_empty(), "the drag selected in the page window");
    ctrl_c(&mut app);
    assert_eq!(app.scene.copied.take().as_deref(), Some(&line.text[a.start..b.end]), "Ctrl+C copies it");
    named(&mut app, NamedKey::Escape);
    // The keys: ↓, Tab, Enter, Esc.
    named(&mut app, NamedKey::ArrowDown);
    assert!(app.scene.web_scroll_for_test() > 0.0, "↓ scrolls");
    named(&mut app, NamedKey::Home);
    app.scene.page_frame(&gpu, Instant::now());
    named(&mut app, NamedKey::Tab);
    let quads = app.scene.page_frame(&gpu, Instant::now());
    let s = app.scene.on_page(|s| s.scale);
    assert!(focus_edge_round(&quads, &t, link_rect(&app.scene, LOG), s, PAGE_X), "Tab chose the first link, drawn in the page window");
    named(&mut app, NamedKey::Enter);
    assert_eq!(opened(&mut app), vec![LOG.to_string()], "Enter opens it");
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.web_open(), "Esc clears the choice");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.web_open(), "Esc again closes");
}

/// Case 9: Ctrl+Shift+P moves the box into the page window and back, its
/// page and scroll kept, with no second fetch.
#[test]
fn the_reader_moves_between_windows() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-move");
    let mut scene = scene_on(&dir, 560.0, 480.0, "keepers");
    read_in(&mut scene, page("article"));
    scene.frame(&gpu, Instant::now());
    assert!(scene.web_boxed());
    scene.web_scroll(96.0);
    scene.frame(&gpu, Instant::now());
    let scroll = scene.web_scroll_for_test();
    assert!(scroll > 0.0);
    scene.open_page_window(720.0, 900.0, 1.0);
    scene.frame(&gpu, Instant::now());
    scene.page_frame(&gpu, Instant::now());
    assert!(scene.web_open() && !scene.web_boxed(), "in the page window");
    assert!(scene.drew("Work · web page") && scene.drew("lighthouse"), "its page: {}", scene.drawn_text());
    assert_eq!(scene.web_scroll_for_test(), scroll, "its scroll kept");
    assert_eq!(scene.take_web_read(), None, "no second fetch");
    scene.close_page_window();
    scene.frame(&gpu, Instant::now());
    assert!(scene.web_boxed(), "back as the box");
    assert!(scene.drew("Work · web page"), "{}", scene.drawn_text());
    assert_eq!(scene.web_scroll_for_test(), scroll, "its scroll kept");
    assert_eq!(scene.take_web_read(), None, "no second fetch");
    assert!(matches!(scene.docs.web.open.as_ref().map(|o| &o.state), Some(State::Read(_))), "the page kept");
}

/// Case 10: the chosen link's edge 3:1 on the pane's ground; the article's
/// text and its links 4.5:1 on the selection's fill at its alpha, blended
/// in linear light as the GPU draws it. The ground is read off the frame
/// (the last opaque fill under the body's middle): the notes' place and
/// the box, in each look (the rig draws both as its terminal). The fill is
/// the one the frame draws (9.3e: `text_selected`), with no exceptions.
#[test]
fn the_chosen_edge_and_the_selection_contrast_in_every_theme() {
    let Some(gpu) = gpu() else { return };
    let dir = library("web-1c-contrast");
    for (style, palette, label) in [
        (Style::Default, Palette::Dark, "obsidian-dark"),
        (Style::Default, Palette::Light, "obsidian-light"),
        (Style::SiliconRig, Palette::Dark, "silicon-rig-dark"),
        (Style::SiliconRig, Palette::Light, "silicon-rig-light"),
    ] {
        for (w, h) in [(2560.0, 1400.0), (560.0, 480.0)] {
            let mut scene = scene_on(&dir, w, h, "keepers");
            scene.set_style(style);
            scene.set_palette(palette);
            read_in(&mut scene, page("article"));
            let quads = scene.frame(&gpu, Instant::now());
            let (_, _, body) = origin(&scene);
            let s = scene.scale;
            let (mx, my) = (body.mid().0 * s, body.mid().1 * s);
            let ground = quads
                .iter()
                .filter(|q| q.picture.is_none() && q.segment.is_none() && q.gradient.is_none() && q.shape[1] == 0.0 && q.tint[3] >= 0.999)
                .rfind(|q| q.rect[0] <= mx && q.rect[1] <= my && q.rect[0] + q.rect[2] >= mx && q.rect[1] + q.rect[3] >= my)
                .map(rgb_of)
                .expect("a ground under the body");
            let t = &scene.theme;
            let blended = super::super::rules_pane::blended_contrast;
            let edge = blended(t.focus, ground, 1.0, ground);
            assert!(edge >= 3.0, "{label} {w}x{h}: the chosen edge {edge:.2}:1 < 3:1");
            let fill = t.roles().into_iter().find(|(n, _)| *n == "text_selected").map(|(_, c)| c).unwrap_or_else(|| panic!("{label}: names text_selected"));
            for (what, ink) in [("text", t.notes), ("link", t.link)] {
                let ratio = blended(ink, fill, SELECTION_ALPHA, ground);
                assert!(ratio >= 4.5, "{label} {w}x{h}: {what} on the selection {ratio:.2}:1 < 4.5:1");
            }
        }
    }
}
