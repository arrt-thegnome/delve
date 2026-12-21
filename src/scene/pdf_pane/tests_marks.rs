//! PDF 7a (10.2e-2b-1): H in the reader keeps the selection as a
//! highlight in the library's `highlights/<name>.md`, and the reader holds
//! the file's highlights, found or not found on each page whose characters
//! have come. Presses and drags go through the scene's real entry points
//! (`tests_select.rs`'s helpers); keys through `side_pane_key`, as
//! `key_on` sends them. Ctrl+Z through `App::key_in`:
//! `src/app/pdf_marks_tests.rs`.

use std::time::{Duration, Instant};

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::{KeyAt, PanePress, SidePane};
use super::super::tests::gpu;
use super::super::*;
use super::tests::{key, reader_scene, said, settled};
use super::tests_select::{double_click_on, drag_words, frame, on_page_2, selected};
use delve::pdf::fixture;

/// The highlights file for `pdf` in the test library.
fn file(scene: &Scene, pdf: &str) -> std::path::PathBuf {
    delve::highlights::path(&scene.dir, pdf)
}

/// Its text, or None when there's no file.
fn text(scene: &Scene, pdf: &str) -> Option<String> {
    std::fs::read_to_string(file(scene, pdf)).ok()
}

/// `h` (or `H` with Shift) to the panes, as `key_on` sends it, with the
/// text the keyboard types (true: taken).
fn h(scene: &mut Scene, shift: bool) -> bool {
    press(scene, if shift { "H" } else { "h" }, false, shift)
}

fn press(scene: &mut Scene, c: &str, ctrl: bool, shift: bool) -> bool {
    let paste = || None;
    let k = Key::Character(c.into());
    let text = (!ctrl).then_some(c);
    let p = PanePress { key: &k, text, ctrl, shift, alt: false, now: Instant::now(), paste: &paste, add: |s: &mut String, t: &str| s.push_str(t) };
    scene.side_pane_key(KeyAt::UnderBoxes, &p).is_some()
}

/// Page 2's characters as the worker sent them.
fn chars(scene: &Scene, page: usize) -> Vec<char> {
    scene.pdf_glyphs(page).iter().map(|g| g.0).collect()
}

/// Where `quote` is found on `page` now (its first match).
fn found(scene: &Scene, page: usize, quote: &str) -> std::ops::Range<usize> {
    delve::highlights::find_on(&chars(scene, page), quote).unwrap_or_else(|| panic!("{quote:?} on page {page}"))
}

const HEAD: &str = "# Highlights: book.pdf\n\n";
const CASE_1: &str = "# Highlights: book.pdf\n\n- p. 1 (2): keepers watch the quiet\n";

/// Case 1: page 2's `keepers watch the quiet` dragged over, then `h`.
fn case_1(scene: &mut Scene, now: Instant) {
    drag_words(scene, 2, "keepers", "quiet", now);
    assert_eq!(selected(scene).as_deref(), Some("keepers watch the quiet"));
    assert!(h(scene, false), "the reader takes h");
}

// ---- 1: H keeps the selection as a highlight ----

#[test]
fn h_writes_the_selection_as_a_highlight_line_and_clears_it() {
    let Some((mut scene, _dir, _gpu)) = on_page_2("h", 2560.0, 1400.0) else { return };
    let (top, zoom, scroll, across) = (scene.pdf_top_page(), scene.pdf_zoom(), scene.pdf_scroll_y(), scene.pdf_across());
    case_1(&mut scene, Instant::now());
    assert_eq!(text(&scene, "book.pdf").as_deref(), Some(CASE_1), "{}", said(&scene));
    assert_eq!(said(&scene), "Highlighted p. 1 (2) of book.pdf · Ctrl+Z undoes");
    assert_eq!(selected(&scene), None, "the selection is gone");
    assert!(scene.side_pane_is_open(SidePane::Pdf), "the reader stays open");
    assert_eq!((scene.pdf_top_page(), scene.pdf_zoom(), scene.pdf_scroll_y(), scene.pdf_across()), (top, zoom, scroll, across), "the same page, zoom and scroll");
    let path = file(&scene, "book.pdf");
    assert!(scene.written.iter().any(|(paths, _)| paths.contains(&path)), "sync is handed the file: {:?}", scene.written);
    // Shift+H does the same on a new selection.
    drag_words(&mut scene, 2, "harbour", "night.", Instant::now() + Duration::from_secs(1));
    assert!(h(&mut scene, true), "the reader takes H");
    assert_eq!(text(&scene, "book.pdf").as_deref(), Some(format!("{CASE_1}- p. 1 (2): harbour every night.\n").as_str()), "{}", said(&scene));
    assert_eq!(selected(&scene), None);
}

// ---- 2: what's saved ----

#[test]
fn a_word_joined_across_a_hyphen_and_letters_with_no_text_are_saved() {
    let Some((mut scene, _dir, gpu)) = on_page_2("saved", 2560.0, 1400.0) else { return };
    double_click_on(&mut scene, "black", 1, Instant::now());
    assert!(h(&mut scene, false));
    assert_eq!(text(&scene, "book.pdf").as_deref(), Some(format!("{HEAD}- p. 1 (2): blackmail\n").as_str()), "{}", said(&scene));
    // A glyph with no text: saved as it is, found again, and counted.
    fixture::write_gaps(&scene.dir.join("files"), "gaps.pdf");
    settled(&mut scene, &gpu, "gaps.pdf");
    frame(&mut scene, &gpu);
    drag_words(&mut scene, 1, "watch", "water.", Instant::now() + Duration::from_secs(1));
    let raw = selected(&scene).unwrap_or_default();
    assert_eq!(raw.matches('\u{fffd}').count(), 2, "{raw:?}");
    assert!(h(&mut scene, false));
    let saved = text(&scene, "gaps.pdf").unwrap_or_default();
    assert_eq!(saved.matches('\u{fffd}').count(), 2, "{saved:?} {}", said(&scene));
    assert!(saved.starts_with("# Highlights: gaps.pdf\n\n- p. 1: watch"), "{saved:?}");
    // (Counted in the change's words, so Just changed shows one change.)
    assert_eq!(said(&scene), "Highlighted p. 1 of gaps.pdf · 2 letters the PDF gives no text for · Ctrl+Z undoes");
    assert_eq!(scene.last_change.as_deref(), Some("Highlighted p. 1 of gaps.pdf · 2 letters the PDF gives no text for"));
    let quote = saved.lines().nth(2).and_then(|l| l.strip_prefix("- p. 1: ")).unwrap_or_default().to_string();
    assert_eq!(scene.pdf_highlights(1), vec![found(&scene, 1, &quote)], "found again on its page");
}

// ---- 3: refused, writing nothing ----

/// Nothing written (the file byte for byte `before`), the selection as
/// it was, and a sentence in Just changed.
fn refused(scene: &mut Scene, before: Option<&str>, words: &str) {
    let sel = selected(scene);
    assert!(h(scene, false), "the reader takes h");
    assert_eq!(text(scene, "book.pdf").as_deref(), before, "nothing written");
    assert_eq!(selected(scene), sel, "the selection kept");
    assert_eq!(said(scene), words);
}

#[test]
fn h_refuses_nothing_selected_the_same_words_and_words_found_earlier() {
    let Some((mut scene, _dir, _gpu)) = on_page_2("refused", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    refused(&mut scene, None, "Nothing selected to highlight: drag across words on a page, then H");
    assert!(!file(&scene, "book.pdf").parent().is_some_and(|d| d.exists()), "no highlights/ folder");
    case_1(&mut scene, now);
    drag_words(&mut scene, 2, "keepers", "quiet", now + Duration::from_secs(1));
    refused(&mut scene, Some(CASE_1), "\"keepers watch the quiet\" is already highlighted on page 2 (line 3 of highlights/book.pdf.md)");
    // `The` on line 2: its first match is line 1's `the`.
    double_click_on(&mut scene, "The", 0, now + Duration::from_secs(2));
    assert_eq!(selected(&scene).as_deref(), Some("The"));
    refused(&mut scene, Some(CASE_1), "\"The\" is also earlier on p. 1: a highlight is found again by its first match on its page, so take a few more words");
}

#[test]
fn h_waits_for_the_page_labels() {
    let Some((mut scene, _dir, _gpu)) = on_page_2("labels", 2560.0, 1400.0) else { return };
    drag_words(&mut scene, 2, "keepers", "quiet", Instant::now());
    scene.pdf_labels_only_to(1);
    refused(&mut scene, None, "Page labels are still being read: H again in a moment");
}

// ---- 4: words overlapping a highlight add a line ----

#[test]
fn words_overlapping_a_highlight_add_a_second_line() {
    let Some((mut scene, _dir, _gpu)) = on_page_2("overlap", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    case_1(&mut scene, now);
    drag_words(&mut scene, 2, "watch", "harbour", now + Duration::from_secs(1));
    assert!(h(&mut scene, false));
    assert_eq!(text(&scene, "book.pdf").as_deref(), Some(format!("{CASE_1}- p. 1 (2): watch the quiet harbour\n").as_str()), "{}", said(&scene));
    let want = vec![found(&scene, 2, "keepers watch the quiet"), found(&scene, 2, "watch the quiet harbour")];
    assert_eq!(scene.pdf_highlights(2), want, "both found on page 2");
    assert!(scene.pdf_missing(2).is_empty());
}

// ---- 6: found and not found, once a page's characters come ----

/// The highlights file for book.pdf, written before the reader opens: one
/// on page 2, one saved for page 2 that's on page 3, one unreadable line.
const BEFORE: &str = "# Highlights: book.pdf\n\n- p. 1 (2): harbour every night\n- p. 1 (2): Closing words\n- nonsense\n";

#[test]
fn a_pages_highlights_are_found_when_its_characters_come() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = reader_scene("found", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("highlights")).unwrap();
    std::fs::write(dir.join("highlights/book.pdf.md"), BEFORE).unwrap();
    // The worker held before the characters come: neither.
    assert!(scene.open_chip("book.pdf"));
    scene.pdf_wait();
    scene.pdf_hold(true);
    scene.frame(&gpu, Instant::now());
    assert!(scene.pdf_glyphs(2).is_empty(), "no characters yet");
    assert!(scene.pdf_highlights(2).is_empty() && scene.pdf_missing(2).is_empty(), "nothing found or not found yet");
    scene.pdf_hold(false);
    assert!(key(&mut scene, Key::Character("]".into()), false));
    frame(&mut scene, &gpu);
    assert_eq!(scene.pdf_highlights(2), vec![found(&scene, 2, "harbour every night")]);
    assert_eq!(scene.pdf_missing(2), vec![(4, "Closing words".to_string())]);
    // Page 3's characters: another page's highlights aren't searched there.
    assert!(key(&mut scene, Key::Named(NamedKey::End), false));
    frame(&mut scene, &gpu);
    assert!(!scene.pdf_glyphs(3).is_empty(), "page 3's characters came");
    assert!(scene.pdf_highlights(3).is_empty() && scene.pdf_missing(3).is_empty(), "page 3 has none");
    assert_eq!(text(&scene, "book.pdf").as_deref(), Some(BEFORE), "reading writes nothing");
}

// ---- 7: read again on every reload ----

#[test]
fn the_highlights_are_read_again_on_a_reload_and_per_pdf() {
    let Some((mut scene, dir, gpu)) = on_page_2("reload", 2560.0, 1400.0) else { return };
    assert!(scene.pdf_highlights(2).is_empty());
    // Added from outside, as `delve pdf … highlight` does.
    let page_chars = chars(&scene, 2);
    let page = delve::highlights::Page { number: 2, pages: 3, label: Some("1"), chars: &page_chars };
    delve::highlights::add(&dir, "book.pdf", &page, "the quiet harbour").expect("added");
    scene.reload();
    assert_eq!(scene.pdf_highlights(2), vec![found(&scene, 2, "the quiet harbour")], "read again");
    // A second one from outside: the window's watch on the library sees it.
    delve::highlights::add(&dir, "book.pdf", &page, "Lantern keepers").expect("added");
    assert!(scene.reload_if_changed(), "a change in highlights/ reloads");
    assert_eq!(scene.pdf_highlights(2).len(), 2);
    std::fs::remove_file(dir.join("highlights/book.pdf.md")).unwrap();
    scene.reload();
    assert!(scene.pdf_highlights(2).is_empty(), "gone with its file");
    // Another PDF reads its own file.
    delve::highlights::add(&dir, "book.pdf", &page, "the quiet harbour").expect("added");
    settled(&mut scene, &gpu, "long.pdf");
    frame(&mut scene, &gpu);
    assert!(!scene.pdf_glyphs(2).is_empty(), "long.pdf's page 2 characters came");
    assert!(scene.pdf_highlights(2).is_empty() && scene.pdf_missing(2).is_empty(), "long.pdf reads its own file, not book.pdf's");
    // A PDF with no highlights file: none made, nor the folder.
    let (mut scene, dir) = reader_scene("no-file", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "book.pdf");
    scene.reload();
    assert!(!dir.join("highlights").exists(), "no highlights/ folder made");
}

// ---- 8: where h is the reader's ----

#[test]
fn h_is_the_readers_only_while_it_has_the_keys() {
    let Some((mut scene, _dir, gpu)) = on_page_2("scopes", 2560.0, 1400.0) else { return };
    let now = Instant::now();
    drag_words(&mut scene, 2, "keepers", "quiet", now);
    let sel = selected(&scene);
    // HEALTH over the reader (its opening closes the reader, so the
    // reader is put back under it): HEALTH has the keys.
    let pane = scene.pdf_pane.pane.take();
    assert!(scene.open_health(now));
    scene.pdf_pane.pane = pane;
    h(&mut scene, false);
    assert_eq!(text(&scene, "book.pdf"), None, "HEALTH's h writes no highlight");
    assert_eq!(selected(&scene), sel, "the reader's selection stays");
    scene.close_health();
    // G's box: h types there.
    assert!(key(&mut scene, Key::Character("g".into()), false));
    assert!(h(&mut scene, false));
    assert_eq!(scene.pdf_goto_text().as_deref(), Some("h"), "typed into G's box");
    assert_eq!(text(&scene, "book.pdf"), None);
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false), "Esc shuts the box");
    // Ctrl+H passes on.
    assert!(!press(&mut scene, "h", true, false), "Ctrl+H goes on");
    assert_eq!(text(&scene, "book.pdf"), None);
    // The page window: H writes as in the main window.
    scene.open_page_window(720.0, 1280.0, 1.0);
    scene.page_frame(&gpu, Instant::now());
    assert_eq!(selected(&scene), sel);
    assert!(h(&mut scene, false));
    assert_eq!(text(&scene, "book.pdf").as_deref(), Some(CASE_1), "{}", said(&scene));
    scene.close_page_window();
    // The reader closed: h writes nothing.
    std::fs::remove_file(file(&scene, "book.pdf")).unwrap();
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    assert!(!scene.side_pane_is_open(SidePane::Pdf));
    h(&mut scene, false);
    assert_eq!(text(&scene, "book.pdf"), None, "no reader, no highlight");
}

// ---- 9: the bar ----

#[test]
fn the_bar_says_h_and_keeps_every_cap_at_560() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("bar", 560.0, 480.0);
    settled(&mut scene, &gpu, "book.pdf");
    assert!(scene.pdf_has_keys());
    assert!(scene.pdf_hints().1.contains("drag to select, Ctrl+C copy · H highlight"), "the reader's hints name H");
    let drawn: Vec<String> = scene.caps.iter().filter(|c| c.id.bar == super::super::caps::Bar::Bottom && c.rect.w > 0.0 && c.rect.right() <= 560.0).map(|c| c.id.label.clone()).collect();
    for cap in ["[", "]", "G", "-", "=", "Home", "End", "Esc"] {
        assert!(drawn.iter().any(|l| l == cap), "{cap} drawn at 560: {drawn:?}");
    }
}

// ==== PDF 7b (10.2e-2b-2): highlights drawn, a line for any not found ====

use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;

/// The reader on book.pdf with `text` as its highlights file (written
/// before it opens), page 2 at the top, drawn.
fn with_file(name: &str, text: &str, w: f32, h: f32) -> Option<(Scene, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut scene, dir) = reader_scene(name, w, h);
    std::fs::create_dir_all(dir.join("highlights")).unwrap();
    std::fs::write(dir.join("highlights/book.pdf.md"), text).unwrap();
    settled(&mut scene, &gpu, "book.pdf");
    assert!(key(&mut scene, Key::Character("]".into()), false));
    frame(&mut scene, &gpu);
    Some((scene, dir, gpu))
}

/// Quads, each with its place in the frame's list.
type Placed = Vec<(usize, Quad)>;

/// The highlights' tints and underlines among `quads`, each with its
/// place in the list: solid quads in the theme's `highlight` at
/// `HIGHLIGHT_ALPHA` and in `highlight_edge` (2 px), in the column.
fn hl_marks(scene: &Scene, quads: &[Quad]) -> (Placed, Placed) {
    let t = &scene.theme;
    let tint = Quad::solid(0.0, 0.0, 1.0, 1.0, t.highlight, crate::theme::HIGHLIGHT_ALPHA).tint;
    let line = Quad::solid(0.0, 0.0, 1.0, 1.0, t.highlight_edge, 1.0).tint;
    let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.002);
    let top = scene.pdf_column().map_or(0.0, |c| c.y * scene.scale);
    let solid = |q: &Quad| q.picture.is_none() && q.segment.is_none() && q.shape[1] == 0.0 && q.rect[1] >= top - 0.5;
    let pick = |colour: [f32; 4], thin: bool| quads.iter().enumerate().filter(|(_, q)| solid(q) && near(q.tint, colour) && (!thin || q.rect[3] <= 2.0 * scene.scale + 0.5)).map(|(i, q)| (i, q.clone())).collect();
    (pick(tint, false), pick(line, true))
}

/// The selection's tint and underline quads' places in `quads`.
fn selection_at(scene: &Scene, quads: &[Quad]) -> Vec<usize> {
    let (tint, line) = super::select::marks(&scene.theme);
    let tint = Quad::solid(0.0, 0.0, 1.0, 1.0, tint, super::super::text_select::SELECTION_ALPHA).tint;
    let line = Quad::solid(0.0, 0.0, 1.0, 1.0, line, 1.0).tint;
    let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.002);
    let top = scene.pdf_column().map_or(0.0, |c| c.y * scene.scale);
    // (Solid quads only: the page frame's outline may share the line's colour.)
    let solid = |q: &Quad| q.picture.is_none() && q.segment.is_none() && q.shape[1] == 0.0 && q.rect[1] >= top - 0.5;
    quads.iter().enumerate().filter(|(_, q)| solid(q) && (near(q.tint, tint) || (near(q.tint, line) && q.rect[3] <= 2.0 * scene.scale + 0.5))).map(|(i, _)| i).collect()
}

/// The lines characters `at` of `page` touch, their boxes joined
/// (logical px, as drawn).
fn line_rows(scene: &Scene, page: usize, at: std::ops::Range<usize>) -> Vec<Rect> {
    let mut rows: Vec<Rect> = Vec::new();
    for (_, r) in &scene.pdf_glyphs(page)[at] {
        let Some(r) = r else { continue };
        match rows.last_mut() {
            Some(row) if r.y + r.h / 2.0 >= row.y && r.y + r.h / 2.0 <= row.bottom() => *row = row.union(r),
            _ => rows.push(*r),
        }
    }
    rows
}

/// One tint over each line each of `found` touches (within 1 px), a 2 px
/// underline along its foot, in file order, all clipped to the column.
fn check_highlights(scene: &Scene, quads: &[Quad], page: usize, found: &[std::ops::Range<usize>], what: &str) {
    let (tints, lines) = hl_marks(scene, quads);
    let want: Vec<Rect> = found.iter().flat_map(|r| line_rows(scene, page, r.clone())).collect();
    assert_eq!(tints.len(), want.len(), "{what}: one tint per line: {:?}", tints.iter().map(|q| q.1.rect).collect::<Vec<_>>());
    assert_eq!(lines.len(), want.len(), "{what}: one underline per line");
    let s = scene.scale;
    for ((_, q), row) in tints.iter().zip(&want) {
        let want = [row.x * s, row.y * s, row.w * s, row.h * s];
        assert!(q.rect.iter().zip(want).all(|(a, b)| (a - b).abs() <= 1.0), "{what}: tint {:?} over {want:?}", q.rect);
        assert_eq!(q.shape, Quad::solid(0.0, 0.0, 1.0, 1.0, [0; 3], 1.0).shape, "{what}: no corners");
        assert!(q.multiply, "{what}: the tint multiplies the page, so its print stays black");
    }
    for ((_, l), row) in lines.iter().zip(&want) {
        assert!((l.rect[1] + l.rect[3] - row.bottom() * s).abs() <= 1.0 && (l.rect[0] - row.x * s).abs() <= 1.0 && (l.rect[2] - row.w * s).abs() <= 1.0, "{what}: underline {:?} along {row:?}", l.rect);
        assert!((l.rect[3] - (2.0 * s).round()).abs() <= 0.5, "{what}: 2 px");
    }
    let col = scene.pdf_column().expect("a column");
    for (_, q) in tints.iter().chain(&lines) {
        let c = q.clip.expect("clipped to the column");
        assert!(c[0] >= col.x * s - 0.5 && c[1] >= col.y * s - 0.5 && c[0] + c[2] <= col.right() * s + 0.5 && c[1] + c[3] <= col.bottom() * s + 0.5, "{what}: inside the column: {c:?}");
    }
}

const DRAWN: &str = "# Highlights: book.pdf\n\n- p. 1 (2): keepers watch the quiet harbour\n";

// ---- 7b-1: a found highlight is drawn over its words ----

#[test]
fn a_found_highlight_draws_a_tint_and_an_underline_per_line_under_the_selection() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = reader_scene("drawn", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("highlights")).unwrap();
    std::fs::write(dir.join("highlights/book.pdf.md"), DRAWN).unwrap();
    // The worker held before page 2's characters come: nothing drawn.
    assert!(scene.open_chip("book.pdf"));
    scene.pdf_wait();
    scene.pdf_hold(true);
    let quads = scene.frame(&gpu, Instant::now());
    assert!(scene.pdf_glyphs(2).is_empty(), "no characters yet");
    let (tints, lines) = hl_marks(&scene, &quads);
    assert!(tints.is_empty() && lines.is_empty(), "none before the characters come");
    scene.pdf_hold(false);
    assert!(key(&mut scene, Key::Character("]".into()), false));
    let quads = frame(&mut scene, &gpu);
    let at = found(&scene, 2, "keepers watch the quiet harbour");
    assert_eq!(line_rows(&scene, 2, at.clone()).len(), 2, "it runs over two lines");
    check_highlights(&scene, &quads, 2, std::slice::from_ref(&at), "100%");
    // A selection over the same words: the highlight's quads first.
    drag_words(&mut scene, 2, "keepers", "harbour", Instant::now());
    let quads = frame(&mut scene, &gpu);
    let (tints, lines) = hl_marks(&scene, &quads);
    let sel = selection_at(&scene, &quads);
    assert!(!sel.is_empty() && !tints.is_empty(), "both drawn");
    let last_hl = tints.iter().chain(&lines).map(|(i, _)| *i).max().unwrap_or(0);
    assert!(last_hl < sel.iter().copied().min().unwrap_or(0), "every highlight quad before the selection's");
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false), "Esc clears the selection");
    // 200%, scrolled across.
    for _ in 0..3 {
        assert!(key(&mut scene, Key::Character("=".into()), false));
    }
    assert_eq!(scene.pdf_zoom(), 200);
    assert!(key(&mut scene, Key::Named(NamedKey::ArrowRight), false));
    assert!(scene.pdf_across() > 0.0, "scrolled across");
    let quads = frame(&mut scene, &gpu);
    check_highlights(&scene, &quads, 2, std::slice::from_ref(&at), "200% across");
}

// ---- 7b-3: overlapping highlights each draw ----

#[test]
fn overlapping_highlights_stack_their_tints() {
    let both = "# Highlights: book.pdf\n\n- p. 1 (2): keepers watch\n- p. 1 (2): watch the quiet\n";
    let Some((mut scene, _dir, gpu)) = with_file("stack", both, 2560.0, 1400.0) else { return };
    let quads = frame(&mut scene, &gpu);
    let found_both = vec![found(&scene, 2, "keepers watch"), found(&scene, 2, "watch the quiet")];
    check_highlights(&scene, &quads, 2, &found_both, "two");
    let w = found_both[1].start;
    let (x, y) = scene.pdf_glyphs(2)[w].1.expect("watch's w has a box").mid();
    let s = scene.scale;
    let over = hl_marks(&scene, &quads).0.iter().filter(|(_, q)| (q.rect[0]..=q.rect[0] + q.rect[2]).contains(&(x * s)) && (q.rect[1]..=q.rect[1] + q.rect[3]).contains(&(y * s))).count();
    assert_eq!(over, 2, "two tints over watch");
}

// ---- 7b-4: not found, in the head line ----

const MISSING: &str = "# Highlights: book.pdf\n\n- p. 1 (2): keepers watch the quiet harbour\n- p. 1 (2): Closing words\n";

#[test]
fn the_head_line_counts_the_highlights_not_found_on_the_top_page() {
    let Some((mut scene, _dir, gpu)) = with_file("missing-head", MISSING, 2560.0, 1400.0) else { return };
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("p. 1 · 2 of 3 · 1 highlight not found"), "{}", scene.drawn_text());
    assert!(key(&mut scene, Key::Named(NamedKey::End), false));
    frame(&mut scene, &gpu);
    assert_eq!(scene.pdf_top_page(), 3);
    assert!(scene.drew_where(|m| m.starts_with("p. 2 · 3 of 3")) && !scene.drew("3 of 3 · 1 highlight"), "{}", scene.drawn_text());
    // The smallest window: the place words whole, the title cut first.
    let Some((mut scene, _dir, gpu)) = with_file("missing-small", MISSING, 560.0, 480.0) else { return };
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("p. 1 · 2 of 3 · 1 highlight not found"), "{}", scene.drawn_text());
}

#[test]
fn a_highlight_saved_past_the_last_page_is_not_found_on_the_last() {
    let past = "# Highlights: book.pdf\n\n- p. 9: Far words\n";
    let Some((mut scene, _dir, gpu)) = with_file("past", past, 2560.0, 1400.0) else { return };
    assert!(key(&mut scene, Key::Named(NamedKey::End), false));
    frame(&mut scene, &gpu);
    assert_eq!(scene.pdf_top_page(), 3);
    assert_eq!(scene.pdf_missing(3), vec![(3, "Far words".to_string())]);
    assert!(scene.drew("p. 2 · 3 of 3 · 1 highlight not found"), "{}", scene.drawn_text());
    assert_eq!(said(&scene), "1 highlight not found on p. 9: \"Far words\" (highlights/book.pdf.md line 3)");
}

// ---- 7b-5: not found, in Just changed once a page ----

const NOT_FOUND: &str = "1 highlight not found on p. 1 (2): \"Closing words\" (highlights/book.pdf.md line 4)";

#[test]
fn just_changed_names_a_highlight_not_found_once_a_page() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = reader_scene("missing-said", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("highlights")).unwrap();
    std::fs::write(dir.join("highlights/book.pdf.md"), MISSING).unwrap();
    assert!(scene.open_chip("book.pdf"));
    scene.pdf_wait();
    scene.pdf_hold(true);
    scene.frame(&gpu, Instant::now());
    assert!(!said(&scene).contains("not found"), "nothing before its characters come: {}", said(&scene));
    scene.pdf_hold(false);
    assert!(key(&mut scene, Key::Character("]".into()), false));
    frame(&mut scene, &gpu);
    assert_eq!(said(&scene), NOT_FOUND);
    // Away and back, and a reload: not again.
    scene.say("marker".into(), false);
    for k in [Key::Named(NamedKey::End), Key::Named(NamedKey::Home), Key::Character("]".into())] {
        assert!(key(&mut scene, k, false));
        frame(&mut scene, &gpu);
    }
    scene.reload();
    frame(&mut scene, &gpu);
    assert_eq!(said(&scene), "marker", "said once");
    // Esc, and open it again: said again.
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    assert!(!scene.side_pane_is_open(SidePane::Pdf));
    settled(&mut scene, &gpu, "book.pdf");
    frame(&mut scene, &gpu);
    assert_eq!(said(&scene), NOT_FOUND, "said again after reopening");
    // A page with every highlight found says nothing.
    let Some((scene, _dir, _gpu)) = with_file("found-said", DRAWN, 2560.0, 1400.0) else { return };
    assert!(!said(&scene).contains("not found"), "{}", said(&scene));
}

// ---- 7b-6: the colours read in every built-in theme ----

#[test]
fn the_highlights_read_in_every_built_in_theme() {
    let registry = crate::themes::Registry::built_in();
    for name in registry.names() {
        let Some(Ok(t)) = registry.get(name).map(|e| e.theme.clone()) else { continue };
        let list = super::contrasts(&t);
        for part in ["the highlight's underline on white paper", "black text under one highlight", "black text under two highlights", "black text under two highlights and the selection", "the highlight's tint and the selection's on white paper"] {
            assert!(list.iter().any(|(what, _, _)| what.contains(part)), "{name}: {part} checked: {list:?}");
        }
        let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
        assert!(low.is_empty(), "{name}: {low:#?}");
    }
}

/// Black print under the selection as the GPU draws it, alone, over one
/// highlight's tint and over two, in every built-in theme: the scene's
/// own tint quads laid again over a strip of print and white paper, and
/// the pixels read back. 4.5:1 each.
#[test]
fn print_under_the_selection_reads_in_every_built_in_theme() {
    let both = "# Highlights: book.pdf\n\n- p. 1 (2): keepers watch\n- p. 1 (2): watch the quiet\n";
    let Some((mut scene, _dir, mut gpu)) = with_file("sel-print", both, 2560.0, 1400.0) else { return };
    drag_words(&mut scene, 2, "keepers", "harbour", Instant::now());
    let registry = crate::themes::Registry::built_in();
    let pixel = |p: &[u8], x: usize| -> [u8; 3] { [p[x * 4], p[x * 4 + 1], p[x * 4 + 2]] };
    for name in registry.names() {
        let Some(Ok(t)) = registry.get(name).map(|e| e.theme.clone()) else { continue };
        scene.theme = t;
        let quads = frame(&mut scene, &gpu);
        let (tints, _) = hl_marks(&scene, &quads);
        let sel_tint = Quad::solid(0.0, 0.0, 1.0, 1.0, super::select::marks(&scene.theme).0, super::super::text_select::SELECTION_ALPHA).tint;
        let sel = selection_at(&scene, &quads).into_iter().map(|i| quads[i].clone()).find(|q| q.tint == sel_tint).expect("the selection's tint");
        let hl = tints.first().map(|(_, q)| q.clone()).expect("a highlight's tint");
        // Print on x 0..2, white paper on x 2..4; the tints laid over both.
        let at = |q: &Quad| Quad { rect: [0.0, 0.0, 4.0, 1.0], clip: None, camera: 0, ..q.clone() };
        const PRINT: crate::theme::Rgb = [0, 0, 0];
        for (what, under) in [("the selection alone", 0), ("one highlight and the selection", 1), ("two highlights and the selection", 2)] {
            let mut strip = vec![Quad::solid(0.0, 0.0, 2.0, 1.0, PRINT, 1.0), Quad::solid(2.0, 0.0, 2.0, 1.0, super::draw::PAPER, 1.0)];
            strip.extend(std::iter::repeat_n(at(&hl), under));
            strip.push(at(&sel));
            let p = gpu.draw_to_pixels_view(4, 1, PRINT, &strip, &crate::gpu::View::default()).unwrap();
            let (print, paper) = (pixel(&p, 1), pixel(&p, 3));
            let ratio = crate::theme::contrast(print, paper);
            assert!(ratio >= 4.5, "{name}: black print under {what}: {print:?} on {paper:?} is {ratio:.2}:1");
        }
    }
}

// ---- 7b-5b: several pages not found in one poll ----

/// Two pages whose highlights aren't found, their characters taken in one
/// poll: one line names them both (the count, the pages, the first).
#[test]
fn two_pages_not_found_in_one_poll_are_named_in_one_line() {
    // Page 2's and page 3's characters, as the worker sends them.
    let Some((mut first, _d, gpu)) = with_file("two-pages-chars", DRAWN, 2560.0, 1400.0) else { return };
    assert!(key(&mut first, Key::Named(NamedKey::End), false));
    frame(&mut first, &gpu);
    let pane = first.pdf_pane.pane.as_ref().expect("open");
    let (two, three) = (pane.chars.get(&2).cloned().expect("page 2's"), pane.chars.get(&3).cloned().expect("page 3's"));
    // page 3's words saved for page 2, page 2's for page 3.
    let crossed = "# Highlights: book.pdf\n\n- p. 1 (2): Closing words\n- p. 2 (3): keepers watch\n";
    let (mut scene, dir) = reader_scene("two-pages", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("highlights")).unwrap();
    std::fs::write(dir.join("highlights/book.pdf.md"), crossed).unwrap();
    assert!(scene.open_chip("book.pdf"));
    scene.pdf_wait();
    scene.pdf_hold(true);
    scene.frame(&gpu, Instant::now());
    let (tx, rx) = std::sync::mpsc::channel();
    let pane = scene.pdf_pane.pane.as_mut().expect("open");
    pane.chars.clear();
    pane.worker.done = rx;
    scene.say("marker".into(), false);
    tx.send(super::worker::Done::Chars { page: 2, glyphs: two }).unwrap();
    tx.send(super::worker::Done::Chars { page: 3, glyphs: three }).unwrap();
    assert!(scene.pdf_receive(None), "both came");
    assert_eq!(scene.pdf_missing(2).len(), 1, "page 2's");
    assert_eq!(scene.pdf_missing(3).len(), 1, "page 3's");
    assert_eq!(said(&scene), "2 highlights not found on 2 pages, first on p. 1 (2): \"Closing words\" (highlights/book.pdf.md line 3)");
    // Said once.
    scene.say("marker".into(), false);
    scene.pdf_receive(None);
    scene.frame(&gpu, Instant::now());
    assert_eq!(said(&scene), "marker");
    drop(tx);
}
