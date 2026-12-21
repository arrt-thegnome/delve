//! PDF 5 (10.2e-1): selecting text on a page with the mouse, drawing it,
//! copying it, and what keeps and clears it. Presses, drags and releases
//! go through the scene's real entry points (`text_mouse_down`,
//! `text_mouse_drag`, `text_mouse_up`, then `click` when the release
//! didn't take it, as the App sends them), at points taken from the
//! characters' boxes as drawn. Ctrl+C and Esc through `App::key_in`:
//! `src/app/pdf_select_tests.rs`.

use std::time::{Duration, Instant};

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::SidePane;
use super::super::tests::gpu;
use super::super::*;
use super::tests::{key, reader_scene, said, settled};
use crate::gpu::{Gpu, Quad};
use delve::pdf::fixture;

/// Page `page`'s characters as drawn now, in text order, each with its
/// box in logical px (None: a line end PDFium added, which has none).
fn glyphs(scene: &Scene, page: usize) -> Vec<(char, Option<Rect>)> {
    let glyphs = scene.pdf_glyphs(page);
    assert!(!glyphs.is_empty(), "page {page}'s characters have come");
    glyphs
}

/// The middle of the `nth` character (from 0) of the first `word` on
/// `page`, logical px.
fn at(scene: &Scene, page: usize, word: &str, nth: usize) -> (f32, f32) {
    let glyphs = glyphs(scene, page);
    let text: Vec<char> = glyphs.iter().map(|g| g.0).collect();
    let want: Vec<char> = word.chars().collect();
    let start = text.windows(want.len()).position(|w| w == want.as_slice()).unwrap_or_else(|| panic!("{word:?} on page {page}: {:?}", text.iter().collect::<String>()));
    glyphs[start + nth].1.unwrap_or_else(|| panic!("{word:?}'s letter {nth} has a box")).mid()
}

/// The last character of `word` on `page`.
fn at_end(scene: &Scene, page: usize, word: &str) -> (f32, f32) {
    at(scene, page, word, word.chars().count() - 1)
}

/// A press at `from`, the pointer moved to `to`, and let go there, as the
/// App sends them (logical px in; physical to the scene).
fn drag(scene: &mut Scene, from: (f32, f32), to: (f32, f32), now: Instant) {
    let s = scene.scale;
    scene.text_mouse_down(from.0 * s, from.1 * s, now);
    if scene.text_dragging() {
        scene.text_mouse_drag(to.0 * s, to.1 * s);
    }
    if !scene.text_mouse_up() {
        scene.click(to.0 * s, to.1 * s, now);
    }
}

/// A click at `p` (a press and let go in place).
fn click(scene: &mut Scene, p: (f32, f32), now: Instant) {
    drag(scene, p, p, now);
}

/// A double-click at `p`.
fn double_click(scene: &mut Scene, p: (f32, f32), now: Instant) {
    click(scene, p, now);
    click(scene, p, now + Duration::from_millis(120));
}

/// A drag on `page` from `from`'s first letter to `to`'s last.
pub(super) fn drag_words(scene: &mut Scene, page: usize, from: &str, to: &str, now: Instant) {
    let (a, b) = (at(scene, page, from, 0), at_end(scene, page, to));
    drag(scene, a, b, now);
}

/// A double-click on the `nth` letter of `word` on page 2.
pub(super) fn double_click_on(scene: &mut Scene, word: &str, nth: usize, now: Instant) {
    let p = at(scene, 2, word, nth);
    double_click(scene, p, now);
}

/// The selection's raw text (line ends as PDFium reads them, U+0002 as
/// `-`), or None.
pub(super) fn selected(scene: &Scene) -> Option<String> {
    scene.pdf_selected().map(|(_, text)| text.replace('\u{2}', "-"))
}

/// The reader on book.pdf with page 2 at the top, drawn.
pub(super) fn on_page_2(name: &str, w: f32, h: f32) -> Option<(Scene, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut scene, dir) = reader_scene(name, w, h);
    settled(&mut scene, &gpu, "book.pdf");
    assert!(key(&mut scene, Key::Character("]".into()), false));
    frame(&mut scene, &gpu);
    Some((scene, dir, gpu))
}

/// A frame with the pages landed (and their characters with them).
pub(super) fn frame(scene: &mut Scene, gpu: &Gpu) -> Vec<Quad> {
    scene.frame(gpu, Instant::now());
    scene.pdf_wait();
    scene.frame(gpu, Instant::now())
}

/// The selection's tint and underline quads among `quads`.
fn marks(scene: &Scene, quads: &[Quad]) -> (Vec<Quad>, Vec<Quad>) {
    let (tint, line) = super::select::marks(&scene.theme);
    let tint = Quad::solid(0.0, 0.0, 1.0, 1.0, tint, super::super::text_select::SELECTION_ALPHA).tint;
    let line = Quad::solid(0.0, 0.0, 1.0, 1.0, line, 1.0).tint;
    let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.002);
    // (In the column, under the head band: its progress line may share
    // the underline's colour.)
    let top = scene.pdf_column().map_or(0.0, |c| c.y * scene.scale);
    let solid = |q: &&Quad| q.picture.is_none() && q.segment.is_none() && q.shape[1] == 0.0 && q.rect[1] >= top - 0.5;
    let tints = quads.iter().filter(solid).filter(|q| near(q.tint, tint)).cloned().collect();
    let lines = quads.iter().filter(solid).filter(|q| near(q.tint, line) && q.rect[3] <= 2.0 * scene.scale + 0.5).cloned().collect();
    (tints, lines)
}

// ---- 1: a drag selects from the press's letter to the pointer's ----

#[test]
fn a_drag_selects_from_the_press_to_the_pointer_either_way() {
    let Some((mut scene, _dir, _gpu)) = on_page_2("drag", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    let (k, t) = (at(&scene, 2, "keepers", 0), at_end(&scene, 2, "quiet"));
    drag(&mut scene, k, t, now);
    assert_eq!(selected(&scene).as_deref(), Some("keepers watch the quiet"), "{}", said(&scene));
    assert_eq!(scene.pdf_selected().map(|s| s.0), Some(2), "on page 2");
    drag(&mut scene, t, k, now + Duration::from_secs(1));
    assert_eq!(selected(&scene).as_deref(), Some("keepers watch the quiet"), "right to left: the same");
}

// ---- 2: a selection holds to the page the press landed on ----

#[test]
fn a_drag_holds_to_its_page() {
    let Some((mut scene, _dir, _gpu)) = on_page_2("hold", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    let lantern = at(&scene, 2, "Lantern", 0);
    let page = scene.pdf_page_rect(2).expect("page 2 drawn");
    let last_line = glyphs(&scene, 2).iter().filter_map(|g| g.1).map(|r| r.bottom()).fold(0.0, f32::max);
    // Below the last line, still on the paper.
    drag(&mut scene, lantern, (lantern.0 + 40.0, last_line + 30.0), now);
    let text = selected(&scene).unwrap_or_default();
    assert!(text.starts_with("Lantern") && text.ends_with("water."), "to the last character: {text:?}");
    // Onto page 3.
    let third = scene.pdf_page_rect(3).expect("page 3 in view at 1400 tall");
    drag(&mut scene, lantern, (third.x + 30.0, third.y + 30.0), now + Duration::from_secs(1));
    let onto = selected(&scene).unwrap_or_default();
    assert_eq!(onto, text, "onto page 3: held at page 2's last");
    assert_eq!(scene.pdf_selected().map(|s| s.0), Some(2));
    // Above the page: held at its first.
    let hidden = at(&scene, 2, "hidden", 0);
    drag(&mut scene, hidden, (page.x + 50.0, page.y - 8.0), now + Duration::from_secs(2));
    let up = selected(&scene).unwrap_or_default();
    assert!(up.starts_with("Lantern") && up.ends_with('h'), "to its first character: {up:?}");
}

// ---- 3: under 4 px is a click ----

#[test]
fn a_press_moved_under_4_px_is_a_click_that_clears() {
    let Some((mut scene, _dir, _gpu)) = on_page_2("click", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    let (k, t) = (at(&scene, 2, "keepers", 0), at_end(&scene, 2, "quiet"));
    drag(&mut scene, k, t, now);
    assert!(selected(&scene).is_some(), "a selection first");
    let w = at(&scene, 2, "watch", 1);
    drag(&mut scene, w, (w.0 + 3.0, w.1), now + Duration::from_secs(1));
    assert_eq!(selected(&scene), None, "3 px: a click, and the selection cleared");
    drag(&mut scene, w, (w.0 + 4.0, w.1), now + Duration::from_secs(2));
    assert!(selected(&scene).is_some(), "4 px: a drag selects");
}

// ---- 4: a double-click takes a word; Shift+click extends ----

#[test]
fn a_double_click_takes_a_word_and_shift_click_extends() {
    let Some((mut scene, _dir, _gpu)) = on_page_2("word", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    double_click_on(&mut scene, "black", 2, now);
    assert_eq!(selected(&scene).as_deref(), Some("black-mail"), "the word across the line end");
    assert!(scene.copy_text_selection());
    assert_eq!(scene.copied.take().as_deref(), Some("blackmail"), "copied joined");
    double_click_on(&mut scene, "night.", 2, now + Duration::from_secs(1));
    assert_eq!(selected(&scene).as_deref(), Some("night"), "letters only");
    // Shift+click on hidden after selecting Lantern.
    double_click_on(&mut scene, "Lantern", 3, now + Duration::from_secs(2));
    assert_eq!(selected(&scene).as_deref(), Some("Lantern"));
    scene.pointer_shift(true);
    let hidden = at(&scene, 2, "hidden", 2);
    click(&mut scene, hidden, now + Duration::from_secs(3));
    let text = selected(&scene).unwrap_or_default();
    assert!(text.starts_with("Lantern") && text.ends_with("hid"), "extended to the clicked letter: {text:?}");
    // Shift+click on page 3: a new selection there.
    let third = scene.pdf_page_rect(3).expect("page 3 in view");
    let closing = at(&scene, 3, "Closing", 0);
    assert!(third.contains(closing.0, closing.1));
    click(&mut scene, closing, now + Duration::from_secs(4));
    scene.pointer_shift(false);
    assert_eq!(scene.pdf_selected().map(|s| s.0), Some(3), "a new one on page 3");
}

// ---- 5: drawn over the words, a tint and an underline per line ----

/// Each tint quad over its line's selected boxes (physical, within 1 px),
/// an underline under each, and every mark inside the column.
fn check_marks(scene: &Scene, quads: &[Quad], want_lines: usize, what: &str) {
    let (tints, lines) = marks(scene, quads);
    assert_eq!(tints.len(), want_lines, "{what}: one tint per line: {:?}", tints.iter().map(|q| q.rect).collect::<Vec<_>>());
    assert_eq!(lines.len(), want_lines, "{what}: one underline per line");
    let s = scene.scale;
    let (page, range) = scene.pdf_selection_range().expect("a selection");
    let glyphs = scene.pdf_glyphs(page);
    let mut rows: Vec<Rect> = Vec::new();
    for (_, r) in glyphs[range.0..=range.1].iter() {
        let Some(r) = r else { continue };
        match rows.last_mut() {
            Some(row) if r.y + r.h / 2.0 >= row.y && r.y + r.h / 2.0 <= row.bottom() => *row = row.union(r),
            _ => rows.push(*r),
        }
    }
    assert_eq!(rows.len(), want_lines, "{what}: the selected boxes' lines");
    for (q, row) in tints.iter().zip(&rows) {
        let want = [row.x * s, row.y * s, row.w * s, row.h * s];
        assert!(q.rect.iter().zip(want).all(|(a, b)| (a - b).abs() <= 1.0), "{what}: tint {:?} over {want:?}", q.rect);
    }
    for (l, row) in lines.iter().zip(&rows) {
        assert!((l.rect[1] + l.rect[3] - row.bottom() * s).abs() <= 1.0 && (l.rect[0] - row.x * s).abs() <= 1.0, "{what}: underline {:?} along {row:?}", l.rect);
    }
    let col = scene.pdf_column().expect("a column");
    for q in tints.iter().chain(&lines) {
        let c = q.clip.expect("clipped to the column");
        assert!(c[0] >= col.x * s - 0.5 && c[1] >= col.y * s - 0.5 && c[0] + c[2] <= col.right() * s + 0.5 && c[1] + c[3] <= col.bottom() * s + 0.5, "{what}: inside the column: {c:?}");
    }
}

#[test]
fn the_selection_draws_a_tint_and_an_underline_per_line_at_every_zoom() {
    let Some((mut scene, _dir, gpu)) = on_page_2("drawn", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    let quads = frame(&mut scene, &gpu);
    assert_eq!(marks(&scene, &quads).0.len(), 0, "nothing selected: nothing drawn");
    drag_words(&mut scene, 2, "Lantern", "hidden", now);
    let quads = frame(&mut scene, &gpu);
    check_marks(&scene, &quads, 3, "100%");
    for _ in 0..3 {
        assert!(key(&mut scene, Key::Character("=".into()), false));
    }
    assert_eq!(scene.pdf_zoom(), 200);
    assert!(key(&mut scene, Key::Named(NamedKey::ArrowRight), false));
    assert!(scene.pdf_across() > 0.0, "scrolled across");
    let quads = frame(&mut scene, &gpu);
    check_marks(&scene, &quads, 3, "200% across");
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    assert!(scene.side_pane_is_open(SidePane::Pdf), "Esc cleared the selection only");
    let quads = frame(&mut scene, &gpu);
    let (tints, lines) = marks(&scene, &quads);
    assert!(tints.is_empty() && lines.is_empty(), "none after Esc");
}

// ---- 6: the copied text, and a glyph with no text ----

#[test]
fn copy_joins_lines_and_counts_letters_with_no_text() {
    let Some((mut scene, _dir, _gpu)) = on_page_2("copy", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    drag_words(&mut scene, 2, "Lantern", "hidden.", now);
    assert!(scene.copy_text_selection());
    assert_eq!(scene.copied.take().as_deref(), Some("Lantern keepers watch the quiet harbour every night. The blackmail letters stayed hidden."));
    assert_eq!(said(&scene), "Copied \"Lantern keepers watch the quiet harbour…\" (p. 1)");
    // A glyph with no text: copied as it is, and counted.
    let files = scene.dir.join("files");
    fixture::write_gaps(&files, "gaps.pdf");
    assert!(scene.open_chip("gaps.pdf"));
    scene.pdf_wait();
    let Some(gpu) = gpu() else { return };
    frame(&mut scene, &gpu);
    drag_words(&mut scene, 1, "watch", "water.", now + Duration::from_secs(1));
    assert!(scene.copy_text_selection());
    let copied = scene.copied.take().unwrap_or_default();
    assert_eq!(copied.matches('\u{fffd}').count(), 2, "{copied:?}");
    assert!(said(&scene).ends_with("(p. 1), 2 letters the PDF gives no text for"), "{}", said(&scene));
}

// ---- 8: kept through moves, cleared by closing ----

#[test]
fn the_selection_is_kept_through_moves_and_the_page_window() {
    let Some((mut scene, _dir, gpu)) = on_page_2("kept", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    drag_words(&mut scene, 2, "keepers", "quiet", now);
    let want = selected(&scene);
    assert!(want.is_some());
    assert!(key(&mut scene, Key::Character("]".into()), false));
    assert!(key(&mut scene, Key::Character("=".into()), false));
    assert!(key(&mut scene, Key::Character("g".into()), false));
    assert!(scene.pdf_goto_ime("1"));
    assert!(key(&mut scene, Key::Named(NamedKey::Enter), false));
    assert!(!scene.pdf_going_to());
    assert_eq!(selected(&scene), want, "kept through ], =, G");
    assert!(key(&mut scene, Key::Character("0".into()), false));
    // The page window: drawn there, and a drag there selects.
    scene.open_page_window(720.0, 1280.0, 1.0);
    scene.page_frame(&gpu, Instant::now());
    scene.pdf_wait();
    let quads = scene.page_frame(&gpu, Instant::now());
    assert_eq!(selected(&scene), want, "kept through Ctrl+Shift+P");
    let lines = scene.on_page(|s| marks(s, &quads).0.len());
    assert_eq!(lines, 1, "drawn in the page window");
    let (from, to) = scene.on_page(|s| (at(s, 2, "harbour", 0), at_end(s, 2, "every")));
    scene.on_page(|s| drag(s, from, to, now + Duration::from_secs(1)));
    assert_eq!(selected(&scene).as_deref(), Some("harbour every"), "a drag in the page window selects");
    scene.close_page_window();
    // Closed and opened again: gone.
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false), "Esc clears");
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false), "Esc closes");
    assert!(!scene.side_pane_is_open(SidePane::Pdf));
    settled(&mut scene, &gpu, "book.pdf");
    assert_eq!(selected(&scene), None, "gone after closing");
    // Another PDF opened: gone. (It opened at its kept place: G 1 went
    // to the page labelled 1, page 2.)
    assert_eq!(scene.pdf_top_page(), 2);
    frame(&mut scene, &gpu);
    drag_words(&mut scene, 2, "keepers", "quiet", now + Duration::from_secs(2));
    assert!(selected(&scene).is_some());
    assert!(scene.open_chip("plain.pdf"));
    scene.pdf_wait();
    assert_eq!(selected(&scene), None, "gone with another PDF");
}

#[test]
fn one_selection_at_a_time_with_the_debrief() {
    let Some((mut scene, _dir, gpu)) = on_page_2("debrief", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    drag_words(&mut scene, 2, "keepers", "quiet", now);
    assert!(selected(&scene).is_some());
    // A debrief takes the notes' place: the reader gives way, its
    // selection with it.
    scene.board.agents.cards = vec![super::super::debrief_pane::tests::card("1", crate::agents::State::Done, Some("Lantern keepers watch the quiet harbour every night."))];
    scene.card_clicked("1", now);
    assert!(scene.side_pane_is_open(SidePane::Debrief), "{}", said(&scene));
    scene.frame(&gpu, now);
    let body = scene.debrief.as_ref().map(|d| d.body_sel.clip).expect("the debrief's body");
    let s = scene.scale;
    assert!(scene.text_mouse_down((body.x + 2.0) * s, (body.y + 8.0) * s, now));
    scene.text_mouse_drag((body.x + 200.0) * s, (body.y + 8.0) * s);
    scene.text_mouse_up();
    assert_eq!(selected(&scene), None, "the reader's selection went with it");
    assert!(scene.copy_text_selection(), "the debrief's selection copies");
    // The reader again: the debrief gives way, and its selection.
    settled(&mut scene, &gpu, "book.pdf");
    assert!(!scene.side_pane_is_open(SidePane::Debrief));
    scene.copied = None;
    assert!(!scene.copy_text_selection(), "no selection left anywhere");
    // (It opened at its kept place: page 2 at the top.)
    assert_eq!(scene.pdf_top_page(), 2);
    frame(&mut scene, &gpu);
    drag_words(&mut scene, 2, "keepers", "quiet", now + Duration::from_secs(1));
    assert!(scene.copy_text_selection());
    assert_eq!(scene.copied.take().as_deref(), Some("keepers watch the quiet"), "the reader's own");
}

// ---- 9: a page with no text, characters not come yet, the contrast ----

#[test]
fn a_page_with_no_text_says_so_once_and_one_not_come_says_nothing() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = reader_scene("no-text", 2560.0, 1400.0);
    fixture::write_gaps(&dir.join("files"), "gaps.pdf");
    settled(&mut scene, &gpu, "gaps.pdf");
    // A selection on page 1 first: a drag on the page with no text takes
    // it away, as a click there does (review round 1).
    drag_words(&mut scene, 1, "Lantern", "watch", Instant::now() - Duration::from_secs(5));
    assert!(selected(&scene).is_some(), "page 1 selected first");
    assert!(key(&mut scene, Key::Character("]".into()), false));
    frame(&mut scene, &gpu);
    let page = scene.pdf_page_rect(2).expect("page 2 drawn");
    let (a, b) = ((page.x + 40.0, page.y + 60.0), (page.x + 200.0, page.y + 120.0));
    drag(&mut scene, a, b, Instant::now());
    assert_eq!(selected(&scene), None, "nothing to select, and page 1's selection is gone");
    assert_eq!(said(&scene), "No text on page 2 to select: it's a picture of the page");
    assert!(key(&mut scene, Key::Character("=".into()), false));
    let zoomed = said(&scene);
    frame(&mut scene, &gpu);
    let page = scene.pdf_page_rect(2).expect("page 2 drawn");
    drag(&mut scene, (page.x + 40.0, page.y + 60.0), (page.x + 200.0, page.y + 120.0), Instant::now() + Duration::from_secs(1));
    assert_eq!(said(&scene), zoomed, "said once per page");
    // The worker held: page 1's characters haven't come.
    let (mut scene, _dir) = reader_scene("not-come", 2560.0, 1400.0);
    assert!(scene.open_chip("book.pdf"));
    scene.pdf_wait();
    scene.pdf_hold(true);
    scene.frame(&gpu, Instant::now());
    assert!(scene.pdf_glyphs(1).is_empty(), "no characters yet");
    let before = said(&scene);
    let page = scene.pdf_page_rect(1).expect("page 1's paper drawn");
    drag(&mut scene, (page.x + 40.0, page.y + 40.0), (page.x + 200.0, page.y + 60.0), Instant::now() + Duration::from_secs(2));
    assert_eq!(selected(&scene), None);
    assert_eq!(said(&scene), before, "says nothing");
}

/// Review round 1: a page's characters live as long as its picture. The
/// worker sends them before it renders the page, so a page the view has
/// left keeps them while its picture is on its way; they go only when the
/// cache drops that picture, and come again with its next render.
#[test]
fn a_pages_characters_go_only_with_its_picture() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("chars-life", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    assert!(!scene.pdf_glyphs(1).is_empty(), "page 1's characters came");
    // Page 20's characters came, its picture not yet, the view elsewhere.
    let pane = scene.pdf_pane.pane.as_mut().expect("open");
    let one = pane.chars.get(&1).cloned().expect("page 1's");
    pane.chars.insert(20, one);
    assert!(!pane.cache.pages.contains_key(&20) && !(pane.near.0..=pane.near.1).contains(&20));
    scene.frame(&gpu, Instant::now());
    assert!(scene.pdf_pane.pane.as_ref().is_some_and(|p| p.chars.contains_key(&20)), "kept while its picture is on its way");
    // Over the cap at the end, page 1's picture goes, and its characters.
    scene.pdf_set_cap(1);
    assert!(key(&mut scene, Key::Named(NamedKey::End), false));
    frame(&mut scene, &gpu);
    frame(&mut scene, &gpu);
    let pane = scene.pdf_pane.pane.as_ref().expect("open");
    assert!(!pane.cache.pages.contains_key(&1), "page 1's picture trimmed");
    assert!(!pane.chars.contains_key(&1), "page 1's characters went with it");
    // Back at the top, they come again with its render.
    assert!(key(&mut scene, Key::Named(NamedKey::Home), false));
    frame(&mut scene, &gpu);
    frame(&mut scene, &gpu);
    assert!(!scene.pdf_glyphs(1).is_empty(), "page 1's characters came again");
}

#[test]
fn the_selection_reads_in_every_palette() {
    let registry = crate::themes::Registry::built_in();
    for name in registry.names() {
        let Some(Ok(t)) = registry.get(name).map(|e| e.theme.clone()) else { continue };
        let list = super::contrasts(&t);
        for part in ["the selection's underline on white paper", "the selection's underline on bench", "the selection's underline on screen", "the selection's underline on the box over the map", "black text under the selection"] {
            assert!(list.iter().any(|(what, _, _)| what.contains(part)), "{name}: {part} checked: {list:?}");
        }
        let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
        assert!(low.is_empty(), "{name}: {low:#?}");
    }
}
