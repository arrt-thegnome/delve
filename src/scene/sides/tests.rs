//! Step 7.6b-2's tests: the Sides view in the map's place (B on a
//! question), built from `fixtures/sides-library` copied into a `TestDir`.

use super::*;
use winit::keyboard::SmolStr;

/// A card as laid out.
#[derive(Debug, Clone)]
pub struct CardShown {
    /// None: the empty side's card.
    pub id: Option<String>,
    pub row: usize,
    pub side: Side,
    pub also: Option<usize>,
    pub rect: Rect,
}

/// A row as laid out: its middle box.
#[derive(Debug, Clone)]
pub struct RowShown {
    pub row: usize,
    pub centre: Rect,
}

impl Scene {
    /// The cards as laid out now (window coordinates).
    pub fn sides_cards(&mut self) -> Vec<CardShown> {
        let plan = self.sides_layout();
        let also = |k: CardKind| if let CardKind::Also(n) = k { Some(n) } else { None };
        plan.rows.iter().flat_map(|r| r.cards.iter().map(move |c| CardShown { id: c.id.clone(), row: r.row, side: c.side, also: also(c.kind), rect: c.rect })).collect()
    }

    /// The rows as laid out now: each row's middle box.
    pub fn sides_rows(&mut self) -> Vec<RowShown> {
        let mut rows: Vec<RowShown> = self.sides_layout().rows.iter().map(|r| RowShown { row: r.row, centre: r.centre }).collect();
        rows.sort_by_key(|r| r.row);
        rows
    }

    /// The rows' area (they scroll in it).
    pub fn sides_rows_rect(&mut self) -> Rect {
        self.sides_layout().area
    }
}

/// The fixture's question: 6 for, 2 against, 1 no stance, 3 cruxes an
/// agent proposed (Max More's page on cruxes 1 and 2, nothing against on 3).
pub(super) const Q: &str = "is-ai-as-god-talk-a-religion";
/// A question with sides and no crux.
const Q2: &str = "singularity-by-2045";

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(entry.file_name()));
        } else {
            std::fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

/// The fixture, copied, at `w`x`h` on `focus`.
pub(super) fn at(name: &str, w: f32, h: f32, focus: &str) -> (Scene, delve::testdir::TestDir) {
    let dir = delve::testdir::TestDir::new(&format!("sides-view-{name}"));
    copy_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/sides-library"), &dir);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.dry = Some(Default::default());
    scene.resize(w, h, 1.0);
    scene.go(focus, Instant::now(), true);
    (scene, dir)
}

/// The fixture with the view open on its question.
pub(super) fn open(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = at(name, w, h, Q);
    scene.toggle_sides(Instant::now());
    assert!(scene.sides_open(), "the view opens at {w}x{h}: {:?}", scene.said_text());
    (scene, dir)
}

pub(super) fn named(k: NamedKey) -> Key {
    Key::Named(k)
}

pub(super) fn ch(c: &str) -> Key {
    Key::Character(SmolStr::new(c))
}

pub(super) fn key(scene: &mut Scene, k: &Key) {
    assert!(scene.cover_key(k, None, false, false, false, Instant::now(), &|| None), "a cover is open and has the key");
}

pub(super) use delve_render::shared_gpu::test_gpu as gpu;

/// Everything the last frame drew, runs of spaces as one.
pub(super) fn drawn(scene: &Scene) -> String {
    scene.drawn_text().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn card<'a>(cards: &'a [CardShown], id: &str, row: usize) -> &'a CardShown {
    cards.iter().find(|c| c.id.as_deref() == Some(id) && c.row == row).unwrap_or_else(|| panic!("no card {id} on row {row}: {cards:?}"))
}

/// The quads drawn as an outline round `r` (within half a pixel), and
/// their dash lengths.
pub(super) fn outlines_round(quads: &[Quad], r: Rect, s: f32) -> Vec<f32> {
    let near = |a: f32, b: f32| (a - b).abs() <= 1.5 * s;
    quads.iter().filter(|q| q.shape[1] > 0.0 && q.segment.is_none() && near(q.rect[0], r.x * s) && near(q.rect[1], r.y * s) && near(q.rect[2], r.w * s) && near(q.rect[3], r.h * s)).map(|q| q.shape[2]).collect()
}

/// Test 1: B on the fixture's question opens `Cover::Sides` at
/// 2560×1400; B again closes it; so do Esc, Backspace and the back button.
#[test]
fn b_opens_the_sides_and_b_esc_backspace_and_back_close_them() {
    let now = Instant::now();
    let (mut scene, _dir) = open("open", 2560.0, 1400.0);
    assert_eq!(scene.sides_view().unwrap().data.question, Q);
    assert!(scene.said_text().is_some_and(|s| s.starts_with("Sides of Is AI-as-god talk a religion?")), "{:?}", scene.said_text());
    key(&mut scene, &ch("b"));
    assert!(!scene.sides_open(), "B goes back");
    assert_eq!(scene.focus, Q, "on the same centre");
    for k in [named(NamedKey::Escape), named(NamedKey::Backspace), ch("B")] {
        scene.toggle_sides(now);
        assert!(scene.sides_open());
        key(&mut scene, &k);
        assert!(!scene.sides_open(), "{k:?} goes back");
        assert_eq!(scene.focus, Q);
    }
    scene.toggle_sides(now);
    assert!(scene.cover_back(now), "the back button is the view's");
    assert!(!scene.sides_open(), "the back button goes back");
}

/// Test 2: B on a plain page is refused, says why, and opens nothing; the
/// VIEW cap `sides B` there is dimmed with the same why.
#[test]
fn b_on_a_plain_page_is_refused_with_why() {
    let (mut scene, _dir) = at("plain", 2560.0, 1400.0, "geraci");
    assert_eq!(scene.sides_refusal(), Some(NO_SIDES));
    scene.toggle_sides(Instant::now());
    assert!(!scene.sides_open(), "nothing opens");
    assert_eq!(scene.said_text(), Some(NO_SIDES), "it says why");
    let groups = scene.bar_groups();
    let view = groups.iter().find(|g| g.tag == "VIEW").expect("the map's VIEW bank");
    let cap = view.buttons().find(|b| b.keys == ["B"]).expect("a sides B cap");
    assert_eq!(cap.word, "sides");
    assert!(cap.dim, "dimmed on a plain page");
    assert_eq!(cap.why.as_deref(), Some(NO_SIDES), "with the same why");
    // On the question it's live.
    scene.go(Q, Instant::now(), true);
    let groups = scene.bar_groups();
    let cap = groups.iter().find(|g| g.tag == "VIEW").and_then(|g| g.buttons().find(|b| b.keys == ["B"]).cloned()).unwrap();
    assert!(!cap.dim, "live on the question");
}

/// Test 3 (changed in 7.6b-3a, which took the narrow refusal away): the
/// large layout where its five columns fit; an open view shrunk to
/// 1440×900 stays open and takes the compact columns.
#[test]
fn a_narrower_window_takes_the_compact_columns() {
    let (mut scene, _dir) = open("shrink", 2560.0, 1400.0);
    assert_eq!(scene.sides_size(), Some(compact::Size::Large));
    scene.resize(1440.0, 900.0, 1.0);
    assert!(scene.sides_open(), "the view stays when the window shrinks under it");
    assert_eq!(scene.sides_size(), Some(compact::Size::Compact));
    assert_eq!(scene.focus, Q);
}

/// Test 4: the head line, the plate's five rows with both sides' numbers,
/// and CHECK with the fixture's check line, word for word.
#[test]
fn the_head_plate_and_check_are_drawn() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("plate", 2560.0, 1400.0);
    scene.frame(&gpu, Instant::now());
    let text = drawn(&scene);
    assert!(text.contains("6 FOR · 2 AGAINST · 1 NO STANCE · 3 CRUXES, AN AGENT'S"), "{text}");
    // The headings in the look's case, as every heading is drawn.
    let (same, check) = (scene.heading_label("SAME STANDARD"), scene.heading_label("CHECK"));
    for words in [same.as_str(), "6 pages", "pages", "2 pages", "page labels", "3 documented", "2 disputed", "1 none", "2 documented", "links labelled", "4 of 6", "0 of 2", "sources read", "6 of 13", "2 of 4", "weak reads", check.as_str()] {
        assert!(scene.drew(words), "the plate draws {words:?}: {text}");
    }
    assert!(scene.drew_times("none") >= 2, "weak reads: none on both sides");
    assert!(scene.drew("Against's 2 links have no label yet; For has 4 of 6. Label them before weighing the sides."), "CHECK word for word: {text}");
}

/// Test 5: crux 1's row draws its For cards left of the crux and its
/// Against card right of it; each card shows its kind word and read N of
/// M, its link word and link label.
#[test]
fn crux_ones_cards_sit_on_their_sides() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("crux1", 2560.0, 1400.0);
    scene.frame(&gpu, Instant::now());
    let rows = scene.sides_rows();
    let crux = rows[0].centre;
    let cards = scene.sides_cards();
    for id in ["geraci", "noble", "o-gieblyn"] {
        let c = card(&cards, id, 0);
        assert!(c.rect.right() <= crux.x, "{id} is left of the crux: {:?} vs {crux:?}", c.rect);
        assert_eq!(c.side, Side::For);
    }
    let more = card(&cards, "max-more", 0);
    assert!(more.rect.x >= crux.right(), "Max More's is right of the crux");
    assert_eq!(more.side, Side::Against);
    let text = drawn(&scene);
    for words in ["claim · read 1 of 2", "claim · read 0 of 2", "claim · read 2 of 2", "for · documented", "for · disputed", "against · no label"] {
        assert!(text.contains(words), "a card draws {words:?}: {text}");
    }
}

/// Test 6: the page on cruxes 1 and 2 is drawn in full once, and on crux 2
/// as a dotted card that says `also on crux 1`.
#[test]
fn a_page_on_two_cruxes_is_drawn_in_full_once() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("also", 2560.0, 1400.0);
    let quads = scene.frame(&gpu, Instant::now());
    let cards = scene.sides_cards();
    let full: Vec<&CardShown> = cards.iter().filter(|c| c.id.as_deref() == Some("max-more") && c.also.is_none()).collect();
    assert_eq!(full.len(), 1, "drawn in full once: {cards:?}");
    assert_eq!(full[0].row, 0, "on crux 1");
    let also = card(&cards, "max-more", 1);
    assert_eq!(also.also, Some(1));
    assert!(scene.drew("also on crux 1"));
    let dashes = outlines_round(&quads, also.rect, scene.scale);
    assert!(dashes.iter().any(|d| *d > 0.0 && *d <= 3.0), "the also card's edge is dotted: {dashes:?}");
    let full_dashes = outlines_round(&quads, full[0].rect, scene.scale);
    assert!(full_dashes.contains(&0.0), "the full card's edge is solid: {full_dashes:?}");
}

/// Test 7: crux 3, with no Against page, draws the empty side's card with
/// `? ask for this side`.
#[test]
fn an_empty_side_draws_its_ask_card() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("empty", 2560.0, 1400.0);
    let quads = scene.frame(&gpu, Instant::now());
    let cards = scene.sides_cards();
    let gap = cards.iter().find(|c| c.row == 2 && c.id.is_none()).unwrap_or_else(|| panic!("crux 3's empty side: {cards:?}"));
    assert_eq!(gap.side, Side::Against);
    assert!(gap.rect.x >= scene.sides_rows()[2].centre.right(), "right of the crux");
    assert!(scene.drew("? ask for this side"));
    let dashes = outlines_round(&quads, gap.rect, scene.scale);
    assert!(dashes.iter().any(|d| *d > 3.0), "its edge is dashed: {dashes:?}");
    assert!(!cards.iter().any(|c| c.row == 0 && c.id.is_none()), "crux 1 has both sides: no empty card");
}

/// Test 8: a question with stanced children and no cruxes opens with the
/// sides alone and draws `No cruxes yet: ? asks for them`.
#[test]
fn a_question_with_no_cruxes_opens_with_the_sides_alone() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = at("no-cruxes", 2560.0, 1400.0, Q2);
    scene.toggle_sides(Instant::now());
    assert!(scene.sides_open(), "{:?}", scene.said_text());
    assert!(scene.sides_view().unwrap().data.cruxes.is_empty());
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("No cruxes yet: ? asks for them"), "{}", drawn(&scene));
    let cards = scene.sides_cards();
    let centre = scene.sides_rows()[0].centre;
    for id in ["forecast-2045", "compute-trend"] {
        assert!(card(&cards, id, 0).rect.right() <= centre.x, "{id} For, left");
    }
    assert!(card(&cards, "survey-no-date", 0).rect.x >= centre.right(), "Against, right");
}

/// Test 9: the no-stance strip draws `No stance 1` and its card; `On no
/// crux: none` when nothing is loose, and the loose cards when something is.
#[test]
fn the_no_stance_strip_and_on_no_crux() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("strip", 2560.0, 1400.0);
    scene.frame(&gpu, Instant::now());
    let text = drawn(&scene);
    assert!(text.contains("No stance 1"), "{text}");
    assert!(scene.drew("On no crux: none"), "{text}");
    let n = scene.sides_view().unwrap().data.cruxes.len();
    let cards = scene.sides_cards();
    let rapture = card(&cards, "rapture-of-the-nerds", n + 1);
    assert_eq!(rapture.side, Side::NoStance);
    assert!(text.contains("position · read 1 of 2"), "its card: {text}");
    // Something loose: a For page on no crux.
    let (mut scene, dir) = at("loose", 2560.0, 1400.0, Q);
    std::fs::write(dir.join("pages/loose.md"), "---\ntitle: A loose page for\nkind: claim\nparents:\n  - is-ai-as-god-talk-a-religion | for\n---\nText.\n").unwrap();
    scene.reload();
    scene.go(Q, Instant::now(), true);
    scene.toggle_sides(Instant::now());
    scene.frame(&gpu, Instant::now());
    assert!(!scene.drew("On no crux: none"));
    assert!(scene.drew("On no crux"), "{}", drawn(&scene));
    let cards = scene.sides_cards();
    let loose = card(&cards, "loose", n);
    assert_eq!(loose.side, Side::For);
    assert!(loose.rect.right() <= scene.sides_rows()[n].centre.x, "left, on For's side");
}

/// Test 10: ↓ moves the chosen row from crux 1 to crux 2 and the side
/// pane's title follows; ↑ at the top stays. → then Enter centres that
/// card's page on the map. `?` goes back centred on the chosen crux with
/// the `?` box open.
#[test]
fn choosing_rows_and_cards() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("choose", 2560.0, 1400.0);
    let title = |scene: &mut Scene| scene.sides_side_words().into_iter().find(|(k, _)| k == "TITLE").map(|(_, v)| v);
    assert_eq!(scene.sides_view().unwrap().row, 0);
    assert_eq!(title(&mut scene).as_deref(), Some("Is the apocalypse's story shape enough to make it a religion, without worship?"));
    key(&mut scene, &named(NamedKey::ArrowUp));
    assert_eq!(scene.sides_view().unwrap().row, 0, "↑ at the top stays");
    key(&mut scene, &named(NamedKey::ArrowDown));
    assert_eq!(scene.sides_view().unwrap().row, 1);
    assert_eq!(title(&mut scene).as_deref(), Some("Is the religion talk its insiders' own?"));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew(&scene.label("THE CRUX")), "the side pane is drawn: {}", drawn(&scene));
    // The side pane's FOR and AGAINST, and ON THIS CRUX.
    let words = scene.sides_side_words();
    assert!(words.contains(&("FOR".to_string(), "1 page · 1 of 3 read".to_string())), "{words:?}");
    assert!(words.contains(&("AGAINST".to_string(), "2 pages · 2 of 4 read".to_string())), "{words:?}");
    assert!(words.iter().any(|(k, v)| k == "MADE BY" && v == "claude/claude-opus-5-5"), "{words:?}");
    key(&mut scene, &named(NamedKey::ArrowRight));
    assert_eq!(scene.sides_view().unwrap().card, Some(0));
    key(&mut scene, &named(NamedKey::Enter));
    assert!(!scene.sides_open(), "Enter goes back to the map");
    assert_eq!(scene.focus, "de-garis", "centred on crux 2's first For card");
    // ? on crux 2.
    scene.go(Q, Instant::now(), true);
    scene.toggle_sides(Instant::now());
    key(&mut scene, &named(NamedKey::ArrowDown));
    key(&mut scene, &ch("?"));
    assert!(!scene.sides_open());
    assert_eq!(scene.focus, "crux-insiders", "centred on the chosen crux");
    assert!(scene.find.as_ref().is_some_and(|f| f.mode == Mode::Ask), "the ? box is open");
    // Enter with no card: the crux.
    scene.find = None;
    scene.go(Q, Instant::now(), true);
    scene.toggle_sides(Instant::now());
    key(&mut scene, &named(NamedKey::Enter));
    assert_eq!(scene.focus, "crux-story-shape");
}

/// Test 11: T in the view opens the timeline on the same question; L says
/// why not and stays.
#[test]
fn t_swaps_to_the_timeline_and_l_says_why_not() {
    let (mut scene, _dir) = open("t", 2560.0, 1400.0);
    key(&mut scene, &ch("l"));
    assert!(scene.sides_open(), "L stays");
    assert_eq!(scene.said_text(), Some(NO_LINEAGE));
    for k in ["-", "="] {
        key(&mut scene, &ch(k));
        assert!(scene.sides_open());
        assert_eq!(scene.said_text(), Some(NO_LEVELS), "{k}");
    }
    key(&mut scene, &ch("t"));
    assert!(!scene.sides_open());
    assert!(scene.timeline_open(), "T opens the timeline");
    assert_eq!(scene.timeline_view().unwrap().data.question, Q, "on the same question");
}

/// Test 12: Ctrl+Enter and Alt+any letter in the view do nothing: the view
/// stays, no page changes, no label changes.
#[test]
fn ctrl_and_alt_keys_do_nothing() {
    let now = Instant::now();
    let (mut scene, dir) = open("ctrl", 2560.0, 1400.0);
    let before: Vec<(String, String)> = std::fs::read_dir(dir.join("pages")).unwrap().map(|e| e.unwrap().path()).map(|p| (p.display().to_string(), std::fs::read_to_string(&p).unwrap())).collect();
    let said = scene.said_text().map(str::to_string);
    assert!(scene.cover_key(&named(NamedKey::Enter), None, true, false, false, now, &|| None));
    assert!(scene.cover_key(&named(NamedKey::Backspace), None, true, false, false, now, &|| None));
    for c in ["a", "b", "l", "t", "e", "q", "x"] {
        assert!(scene.cover_key(&ch(c), None, false, false, true, now, &|| None));
        assert!(scene.cover_key(&ch(c), None, true, false, false, now, &|| None));
    }
    assert!(scene.sides_open(), "the view stays");
    assert_eq!(scene.focus, Q);
    assert_eq!(scene.said_text().map(str::to_string), said, "nothing said");
    let after: Vec<(String, String)> = std::fs::read_dir(dir.join("pages")).unwrap().map(|e| e.unwrap().path()).map(|p| (p.display().to_string(), std::fs::read_to_string(&p).unwrap())).collect();
    assert_eq!(before, after, "no page or label changes");
}

/// Test 13: every cover hook's arm.
#[test]
fn every_cover_hook_keeps_the_map_hidden() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = open("hooks", 2560.0, 1400.0);
    scene.frame(&gpu, now);
    let r = scene.sides_rect();
    let s = scene.scale;
    // A click on the view's empty ground reaches nothing on the map.
    let focus = scene.focus.clone();
    scene.click((r.x + 30.0) * s, (r.bottom() - 30.0) * s, now);
    assert!(scene.sides_open(), "a click stays in the view");
    assert_eq!(scene.focus, focus);
    // A click on a card chooses it.
    let cards = scene.sides_cards();
    let c = card(&cards, "amodei", 1).rect;
    scene.click((c.x + c.w / 2.0) * s, (c.y + c.h / 2.0) * s, now);
    assert!(scene.sides_open());
    assert_eq!((scene.sides_view().unwrap().row, scene.sides_view().unwrap().card), (1, Some(1)), "the click chose Amodei's card");
    scene.right_click((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s, now);
    assert!(scene.menu.is_none(), "no menu for a page under the view");
    scene.motion = true;
    scene.ambient = true;
    scene.settings.ripple = crate::settings::Style::Ripple;
    assert!(!scene.ripple_on(now), "no ripple under the view");
    scene.motion = false;
    assert!(scene.cover_hides_chat(), "a commit goes nowhere");
    match scene.cover_top_words() {
        Some(super::super::cover::TopWords::Sides { title, .. }) => assert_eq!(title, "Is AI-as-god talk a religion?"),
        _ => panic!("the top bar draws the view's words"),
    }
    scene.frame(&gpu, now);
    assert!(scene.drew(&scene.label("SIDES")), "the top bar names the view");
    // The map's top-bar words exactly as `top_quads` puts them (What's
    // running's own "Review · …" line isn't one), drawn on the map and
    // not under the view.
    let review = scene.review_rows_all().len();
    assert!(review > 0, "the fixture has agent pages waiting, so REVIEW shows on the map");
    let words = [scene.label("FIND"), scene.label(&format!("REVIEW {review}"))];
    scene.take_sides();
    scene.frame(&gpu, now);
    // (`drew_times` ignores case, so a "find" key cap elsewhere counts too:
    // the view draws fewer, by its top bar's one.)
    let on_map: Vec<usize> = words.iter().map(|w| scene.drew_times(w)).collect();
    for (w, n) in words.iter().zip(&on_map) {
        assert!(*n >= 1, "the map draws {w:?} on its top bar");
    }
    scene.toggle_sides(now);
    scene.frame(&gpu, now);
    for (w, n) in words.iter().zip(&on_map) {
        assert!(scene.drew_times(w) < *n, "no {w:?} on the top bar under the view ({} of {n})", scene.drew_times(w));
    }
    // The keys bar: VIEW map B, timeline T, lineage L dimmed; MOVE; THIS CRUX.
    let groups = scene.bar_groups();
    let tags: Vec<&str> = groups.iter().map(|g| g.tag.as_str()).collect();
    assert_eq!(tags, ["VIEW", "MOVE", "THIS CRUX"], "{groups:?}");
    let view: Vec<(&str, &str, bool)> = groups[0].buttons().map(|b| (b.keys[0].as_str(), b.word.as_str(), b.dim)).collect();
    assert_eq!(view, [("B", "map", false), ("T", "timeline", false), ("L", "lineage", true)]);
    // Just changed.
    let lines: Vec<String> = scene.cover_screen_lines(1400.0, 6).unwrap().into_iter().map(|l| l.text).collect();
    let lines = lines.join(" ");
    for words in ["Sides of Is AI-as-god talk a religion?:", "9 pages · 3 cruxes · B: the map", "3 CRUXES, AN AGENT'S, WAITING"] {
        assert!(lines.contains(words), "Just changed says {words:?}: {lines}");
    }
}

/// The smallest window (by width, then height) the view opens in, at `h`
/// tall, and at its width.
pub(super) fn smallest() -> (f32, f32) {
    let (mut scene, _dir) = at("smallest", 2560.0, 1400.0, Q);
    // (Since 7.6b-3a smaller windows open in smaller layouts: this is the
    // smallest the large layout takes.)
    let large = |scene: &Scene| scene.sides_size() == Some(compact::Size::Large);
    let w = (1200..2560).step_by(10).map(|w| w as f32).find(|&w| {
        scene.resize(w, 1400.0, 1.0);
        large(&scene)
    });
    let w = w.expect("the view opens below 2560 wide");
    let h = (400..1400).step_by(10).map(|h| h as f32).find(|&h| {
        scene.resize(w, h, 1.0);
        large(&scene)
    });
    (w, h.expect("the view opens below 1400 tall"))
}

/// Test 14: the longest text at the smallest window the view opens in: a
/// crux title, a card title and a settles line longer than any real one
/// stay inside their boxes.
#[test]
fn the_longest_text_stays_inside_its_boxes() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = smallest();
    assert!(w > 1440.0, "1440 is too narrow: {w}");
    let (mut scene, dir) = at("longest", w, h, Q);
    let long = |word: &str| (0..40).map(|i| format!("{word}{i}")).collect::<Vec<_>>().join(" ");
    let (crux_title, card_title, settles) = (long("crux"), long("card"), long("settles"));
    std::fs::write(dir.join("pages/crux-story-shape.md"), format!("---\ntitle: {crux_title}?\nkind: question\nfrom: agent\nsettles: {settles}\nchildren:\n  - geraci\n  - noble\n  - o-gieblyn\n  - max-more\n---\nText.\n")).unwrap();
    std::fs::write(dir.join("pages/geraci.md"), format!("---\ntitle: {card_title}\nkind: claim\nparents:\n  - is-ai-as-god-talk-a-religion | for | DOCUMENTED\n---\nText.\n")).unwrap();
    scene.reload();
    scene.go(Q, Instant::now(), true);
    scene.toggle_sides(Instant::now());
    assert!(scene.sides_open(), "{:?}", scene.said_text());
    let quads = scene.frame(&gpu, Instant::now());
    let s = scene.scale;
    let rows = scene.sides_rows();
    let cards = scene.sides_cards();
    let mut boxes: Vec<(String, Rect)> = rows.iter().map(|r| (format!("row {}", r.row), r.centre)).collect();
    boxes.extend(cards.iter().map(|c| (format!("card {:?}", c.id), c.rect)));
    // Only the rows' own quads, which carry the rows' area as their clip: a
    // tall row runs under the keys bar, whose banks aren't the row's.
    let area = scene.sides_rows_rect();
    let clip = Some([area.x * s, area.y * s, area.w * s, area.h * s]);
    for (name, b) in &boxes {
        for q in quads.iter().filter(|q| q.segment.is_none() && q.clip == clip) {
            let (x, y) = (q.rect[0] / s, q.rect[1] / s);
            if b.contains(x + 0.5, y + 0.5) {
                assert!(x + q.rect[2] / s <= b.right() + 0.5 && y + q.rect[3] / s <= b.bottom() + 0.5, "{name} {b:?}: a quad runs out: {:?}", q.rect);
            }
        }
    }
    for (what, long) in [("crux title", &crux_title), ("card title", &card_title), ("settles", &settles)] {
        let cut = scene.drew_where(|m| m.ends_with('…') && long.contains(m.trim_end_matches('…').trim()));
        assert!(cut, "the {what} ends in …");
    }
}

/// Test 15: rows that don't fit scroll: at the smallest height the view
/// opens in, the wheel reaches the last row, and the No stance strip's card
/// shows whole at the end.
#[test]
fn the_wheel_reaches_the_last_row() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = smallest();
    let (mut scene, _dir) = at("wheel", w, h, Q);
    scene.toggle_sides(Instant::now());
    scene.frame(&gpu, Instant::now());
    let area = scene.sides_rows_rect();
    let n = scene.sides_view().unwrap().data.cruxes.len() + 1;
    let inside = |scene: &mut Scene| {
        let r = card(&scene.sides_cards(), "rapture-of-the-nerds", n).rect;
        area.contains(r.x, r.y) && r.bottom() <= area.bottom() + 0.5 && r.right() <= area.right() + 0.5
    };
    assert!(!inside(&mut scene), "at the smallest height the last row starts out of view");
    for _ in 0..60 {
        scene.cover_wheel_at(0.0, 0.0, 1.0, false);
    }
    scene.frame(&gpu, Instant::now());
    assert!(inside(&mut scene), "the wheel brings the No stance card into view whole");
    let scrolled = scene.sides_view().unwrap().scroll;
    scene.cover_wheel_at(0.0, 0.0, 5.0, false);
    assert_eq!(scene.sides_view().unwrap().scroll, scrolled, "no further than the end");
}

/// Test 16: `cover_reload`: the question's page gone, the view closes,
/// saying why; a crux added, the view shows it.
#[test]
fn a_reload_rebuilds_or_closes_the_view() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = open("reload", 2560.0, 1400.0);
    key(&mut scene, &named(NamedKey::ArrowDown));
    std::fs::write(dir.join("pages/crux-new.md"), "---\ntitle: Is there a creed?\nkind: question\nparents:\n  - is-ai-as-god-talk-a-religion | crux\nchildren:\n  - amodei\n---\nText.\n").unwrap();
    scene.reload();
    assert!(scene.sides_open());
    assert_eq!(scene.sides_view().unwrap().data.cruxes.len(), 4, "the new crux is there");
    assert_eq!(scene.sides_view().unwrap().row, 1, "the chosen row kept");
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("Is there a creed?"), "and drawn");
    std::fs::remove_file(dir.join("pages/is-ai-as-god-talk-a-religion.md")).unwrap();
    scene.reload();
    assert!(!scene.sides_open(), "its question gone: back on the map");
    assert!(scene.said_text().is_some_and(|s| s.starts_with("Sides closed")), "{:?}", scene.said_text());
}

/// Review fix: T in the view checks the timeline's refusal first. A
/// question whose only child is a crux (and no parent) has sides but no
/// timeline: T says why and the view stays, and the T cap is dimmed with
/// the same why.
#[test]
fn t_where_the_timeline_refuses_keeps_the_sides() {
    let (mut scene, dir) = at("t-refused", 2560.0, 1400.0, Q);
    std::fs::write(dir.join("pages/lone-question.md"), "---\ntitle: A lone question?\nkind: question\nchildren:\n  - lone-crux | crux\n---\nText.\n").unwrap();
    std::fs::write(dir.join("pages/lone-crux.md"), "---\ntitle: A lone crux?\nkind: question\n---\nText.\n").unwrap();
    scene.reload();
    scene.go("lone-question", Instant::now(), true);
    scene.toggle_sides(Instant::now());
    assert!(scene.sides_open(), "a crux alone gives sides: {:?}", scene.said_text());
    let why = scene.timeline_refusal().expect("the timeline refuses a question with only a crux");
    let groups = scene.cover_mode_groups();
    let t = groups[0].buttons().find(|b| b.keys[0] == "T").expect("a T cap");
    assert!(t.dim, "the T cap is dimmed where the timeline refuses");
    assert_eq!(t.why.as_deref(), Some(why), "with the timeline's why");
    key(&mut scene, &ch("t"));
    assert!(scene.sides_open(), "T leaves the view open when the timeline refuses");
    assert!(!scene.timeline_open());
    assert_eq!(scene.said_text(), Some(why));
    // Where the timeline opens, the cap is live.
    scene.toggle_sides(Instant::now());
    scene.go(Q, Instant::now(), true);
    scene.toggle_sides(Instant::now());
    let groups = scene.cover_mode_groups();
    assert!(!groups[0].buttons().find(|b| b.keys[0] == "T").unwrap().dim, "live on the fixture's question");
}

/// Review fix: Enter's line names B only where B would open the sides on
/// the new centre: a card's page, a crux, and the question itself.
#[test]
fn enter_says_b_only_where_b_works() {
    for card in [true, false] {
        let (mut scene, _dir) = open(if card { "enter-card" } else { "enter-crux" }, 2560.0, 1400.0);
        if card {
            key(&mut scene, &named(NamedKey::ArrowRight));
        }
        key(&mut scene, &named(NamedKey::Enter));
        assert!(!scene.sides_open());
        let said = scene.said_text().unwrap_or_default().to_string();
        assert_eq!(said.contains("B: its sides"), scene.sides_refusal().is_none(), "card {card}, centre {}: {said:?}", scene.focus);
    }
    let (mut scene, _dir) = open("enter-q", 2560.0, 1400.0);
    scene.sides_centre(Q, Instant::now());
    assert!(scene.said_text().unwrap_or_default().contains("B: its sides"), "{:?}", scene.said_text());
}

/// Review fix: "More below" shows exactly when a row's drawn box or card
/// runs past the rows' area, at every height the view opens in.
#[test]
fn the_more_badge_shows_only_when_something_is_hidden() {
    let Some(gpu) = gpu() else { return };
    let (_, min_h) = smallest();
    let mut seen = [false, false];
    // Every 2 px, so the few px around where the rows just fit are met.
    let (mut scene, _dir) = open("badge", 2560.0, 1400.0);
    for h in (min_h as i32..=2400).step_by(2) {
        scene.resize(2560.0, h as f32, 1.0);
        assert!(scene.sides_open(), "open at {h} tall");
        scene.frame(&gpu, Instant::now());
        let area = scene.sides_rows_rect();
        let mut boxes: Vec<Rect> = scene.sides_rows().iter().map(|r| r.centre).collect();
        boxes.extend(scene.sides_cards().iter().map(|c| c.rect));
        let below = boxes.iter().any(|b| b.bottom() > area.bottom() + 0.5);
        let badge = scene.drew(&scene.label("MORE BELOW · THE WHEEL"));
        assert_eq!(badge, below, "at {h} tall: something hidden below {below}, badge {badge}");
        seen[below as usize] = true;
    }
    assert!(seen[0] && seen[1], "the heights cover both cases: {seen:?}");
}
