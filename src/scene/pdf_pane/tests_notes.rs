//! Tests for step 10.2e-3 (PDF 8: click highlight to select, Del to remove,
//! margin notes). Mounted from `src/app/tests.rs` so keyboard, mouse, IME,
//! and `Scene::frame` quads go through the real App entry points.

use super::page_mode_tests::{ctrl, named, typed};
use super::pdf_select_tests::{at, drag, opened, said};
use super::*;
use crate::scene::SidePane;

fn highlights_text(app: &App) -> Option<String> {
    std::fs::read_to_string(delve::highlights::path(&app.scene.dir, "book.pdf")).ok()
}

fn click_at(app: &mut App, pt: (f32, f32), now: Instant) {
    app.cursor = pt;
    app.scene.point_at(pt.0, pt.1);
    let _ = app.scene.text_mouse_down(pt.0, pt.1, now);
    let _ = app.scene.text_mouse_up();
}

fn click(app: &mut App, pt: (f32, f32)) {
    app.cursor = pt;
    app.scene.point_at(pt.0, pt.1);
    app.mouse_down();
    app.mouse_up();
}

fn click_word(app: &mut App, word: &str, nth: usize) {
    let pt = at(app, word, nth);
    click(app, pt);
}

fn highlight_words(app: &mut App, from: &str, to: &str) {
    let (a, b) = (at(app, from, 0), at(app, to, to.chars().count() - 1));
    drag(app, a, b);
    typed(app, "h");
}

fn focus_outline_count(app: &mut App, gpu: &Gpu) -> usize {
    let quads = app.scene.frame(gpu, Instant::now());
    let focus = crate::gpu::Quad::outline(0.0, 0.0, 10.0, 10.0, 0.01, 2.0, 0.0, app.scene.theme.focus, 1.0).tint;
    quads.iter().filter(|q| q.picture.is_none() && q.segment.is_none() && q.shape[1] > 0.0 && q.tint == focus).count()
}

fn highlight_tint_count(app: &mut App, gpu: &Gpu) -> usize {
    let quads = app.scene.frame(gpu, Instant::now());
    let tint = crate::gpu::Quad::solid(0.0, 0.0, 1.0, 1.0, app.scene.theme.highlight, crate::theme::HIGHLIGHT_ALPHA).tint;
    quads.iter().filter(|q| q.picture.is_none() && q.segment.is_none() && q.tint == tint).count()
}

fn open_cover(app: &mut App, gpu: &Gpu) {
    typed(app, "v");
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
}

/// Case 3: clicking a found highlight selects it (narrowest first, cycles on
/// repeated click over overlaps), draws its focus outline and docked strip,
/// and clears on blank/unhighlighted click or drag selection.
#[test]
fn click_selects_highlight_cycles_overlaps_and_clears_on_blank_or_drag() {
    let Some((mut app, _dir, gpu)) = opened("notes-pick") else { return };
    highlight_words(&mut app, "keepers", "harbour");
    highlight_words(&mut app, "watch", "quiet");
    app.scene.frame(&gpu, Instant::now());

    // Click on "watch" (covered by both highlights): picks narrowest ("watch the quiet", line 4).
    let watch = at(&app, "watch", 2);
    let t0 = Instant::now();
    click_at(&mut app, watch, t0);
    let picked = app.scene.pdf_picked_highlight().expect("highlight selected");
    assert_eq!(picked, (4, 2, "watch the quiet".into()));
    assert!(focus_outline_count(&mut app, &gpu) > 0, "selected highlight draws outline");
    assert!(app.scene.drew("p. 1 (2) · \"watch the quiet\""), "docked highlight strip draws page and quote");

    // Second click on the exact same spot (> MULTI_CLICK_WINDOW later) cycles to wider highlight (line 3).
    click_at(&mut app, watch, t0 + std::time::Duration::from_millis(500));
    let picked2 = app.scene.pdf_picked_highlight().expect("cycled to wider highlight");
    assert_eq!(picked2, (3, 2, "keepers watch the quiet harbour".into()));

    // Clicking unhighlighted text clears the picked highlight.
    let unhighlighted = at(&app, "Lantern", 1);
    click(&mut app, unhighlighted);
    assert_eq!(app.scene.pdf_picked_highlight(), None, "unhighlighted click clears selection");

    // Select again, then click blank paper margin -> clears.
    click(&mut app, watch);
    assert!(app.scene.pdf_picked_highlight().is_some());
    let pr = app.scene.pdf_page_rect(2).expect("page 2 rect");
    let s = app.scene.scale;
    click(&mut app, ((pr.x + 2.0) * s, (pr.y + pr.h - 4.0) * s));
    assert_eq!(app.scene.pdf_picked_highlight(), None, "blank paper click clears selection");

    // Select again, then drag a text selection -> clears picked highlight.
    click(&mut app, watch);
    assert!(app.scene.pdf_picked_highlight().is_some());
    let (a, b) = (at(&app, "Lantern", 0), at(&app, "Lantern", 6));
    drag(&mut app, a, b);
    assert_eq!(app.scene.pdf_picked_highlight(), None, "drag selection clears picked highlight");
}

/// Case 4: Del removes selected highlight (and its note), Ctrl+Z restores both;
/// Del with nothing selected does nothing; in Cover::Pdf, Del removes while
/// Backspace still closes Cover::Pdf without removing.
#[test]
fn del_removes_highlight_and_ctrl_z_restores_in_side_pane_and_cover() {
    let Some((mut app, _dir, gpu)) = opened("notes-del") else { return };
    highlight_words(&mut app, "keepers", "quiet");
    delve::highlights::set_note(&app.scene.dir, "book.pdf", 3, "Important source").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    let before = highlights_text(&app).expect("file exists");

    // Del with nothing selected writes nothing.
    named(&mut app, NamedKey::Delete);
    assert_eq!(highlights_text(&app).as_deref(), Some(before.as_str()));

    // Select and press Delete -> removes highlight and its note (and empty file).
    click_word(&mut app, "watch", 2);
    assert!(app.scene.pdf_picked_highlight().is_some());
    named(&mut app, NamedKey::Delete);
    assert_eq!(app.scene.pdf_picked_highlight(), None);
    assert_eq!(highlights_text(&app), None, "empty file removed: {}", said(&app));
    assert_eq!(highlight_tint_count(&mut app, &gpu), 0, "tint removed on next frame");

    // Ctrl+Z restores both highlight and note and redraws tint.
    ctrl(&mut app, "z");
    assert_eq!(highlights_text(&app).as_deref(), Some(before.as_str()));
    assert!(highlight_tint_count(&mut app, &gpu) > 0, "tint restored after Ctrl+Z");

    // Promote to Cover::Pdf: Backspace closes cover without deleting highlight.
    open_cover(&mut app, &gpu);
    click_word(&mut app, "watch", 2);
    assert!(app.scene.pdf_picked_highlight().is_some());
    named(&mut app, NamedKey::Backspace);
    assert!(!app.scene.cover_open(), "Backspace still closes Cover::Pdf");
    assert_eq!(highlights_text(&app).as_deref(), Some(before.as_str()), "Backspace did not delete highlight");

    // Reopen Cover::Pdf (2-page spread already shows page 1 and page 2), select highlight, Delete removes it.
    open_cover(&mut app, &gpu);
    click_word(&mut app, "watch", 2);
    assert!(app.scene.pdf_picked_highlight().is_some());
    named(&mut app, NamedKey::Delete);
    assert_eq!(highlights_text(&app), None, "Del in Cover::Pdf removes highlight");

    // Ctrl+Z inside Cover::Pdf restores the highlight and note without closing the cover.
    ctrl(&mut app, "z");
    assert!(app.scene.cover_has_pdf(), "Cover::Pdf stays open on Ctrl+Z");
    assert_eq!(highlights_text(&app).as_deref(), Some(before.as_str()), "Ctrl+Z in Cover::Pdf restores highlight");
}

/// Case 5: N margin note and IME dictation in both side pane and Cover::Pdf.
#[test]
fn n_margin_note_and_ime_dictation_in_side_pane_and_cover() {
    let Some((mut app, _dir, gpu)) = opened("notes-ime") else { return };
    highlight_words(&mut app, "keepers", "quiet");
    app.scene.frame(&gpu, Instant::now());

    // N with no highlight selected says calm message and opens no box.
    typed(&mut app, "n");
    assert!(!app.scene.pdf_editing_note());
    assert_eq!(said(&app), "Click a highlight first to add a note");

    // Select highlight and press N -> opens note box, wants IME.
    click_word(&mut app, "watch", 2);
    typed(&mut app, "n");
    assert!(app.scene.pdf_editing_note());
    assert!(app.scene.side_pane_wants_ime(), "side pane wants IME while note box open");

    // Typing map hotkeys while note box open does not trigger refused_cap.
    let before_said = said(&app);
    for ch in ["l", "t", "="] {
        typed(&mut app, ch);
    }
    for _ in 0..3 {
        named(&mut app, NamedKey::Backspace);
    }
    assert_eq!(said(&app), before_said, "map hotkeys did not fire refused_cap");

    // Dictate via pdf_ime, verify Ctrl+Z while typing does not undo the highlight underneath,
    // verify Ctrl+A + Ctrl+C copies from note box, and save with Enter.
    assert!(app.scene.pdf_ime("Dictated margin note"));
    let file_before_ctrl_z = highlights_text(&app);
    ctrl(&mut app, "z");
    assert_eq!(highlights_text(&app), file_before_ctrl_z, "Ctrl+Z while typing in note box does not undo highlight");
    assert!(app.scene.pdf_editing_note(), "note box stays open on Ctrl+Z");
    assert!(app.scene.pdf_picked_highlight().is_some(), "highlight stays selected on Ctrl+Z");
    ctrl(&mut app, "a");
    ctrl(&mut app, "c");
    assert_eq!(app.scene.copied.take().as_deref(), Some("Dictated margin note"), "side-pane note box Ctrl+C sets copied");
    assert!(said(&app).contains("Copied \"Dictated margin note\""), "PaneTook::Copied flushed clipboard: {}", said(&app));
    named(&mut app, NamedKey::Enter);
    assert!(!app.scene.pdf_editing_note());
    assert!(app.scene.pdf_picked_highlight().is_some(), "highlight stays selected after save");
    let saved = highlights_text(&app).unwrap_or_default();
    assert!(saved.contains("  note: Dictated margin note\n"), "{saved:?}");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("Dictated margin note"), "saved note is drawn in the docked strip");

    // Deselect -> noted highlight cue dot is drawn on the page.
    named(&mut app, NamedKey::Escape);
    assert_eq!(app.scene.pdf_picked_highlight(), None);
    let quads = app.scene.frame(&gpu, Instant::now());
    let edge = crate::gpu::Quad::solid(0.0, 0.0, 1.0, 1.0, app.scene.theme.highlight_edge, 1.0).tint;
    let dot_count = quads.iter().filter(|q| q.picture.is_none() && q.segment.is_none() && q.tint == edge && (q.rect[2] - q.rect[3]).abs() < 0.5 && q.rect[2] >= 2.0 && q.rect[2] <= 8.0).count();
    assert!(dot_count >= 1, "noted highlight draws cue dot when deselected");

    // Ctrl+Z undoes the note.
    ctrl(&mut app, "z");
    assert!(!highlights_text(&app).unwrap_or_default().contains("note:"));

    // Re-add (click another letter in the highlight to avoid double-click window), reopen N (pre-filled), Esc cancels.
    click_word(&mut app, "quiet", 2);
    typed(&mut app, "n");
    assert!(app.scene.pdf_ime("Keep me"));
    named(&mut app, NamedKey::Enter);
    typed(&mut app, "n");
    assert!(app.scene.pdf_ime(" extra"));
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_editing_note());
    assert!(app.scene.pdf_picked_highlight().is_some());
    assert!(highlights_text(&app).unwrap_or_default().contains("  note: Keep me\n"));

    // Reopen N, select all + Backspace + Enter clears the note.
    typed(&mut app, "n");
    ctrl(&mut app, "a");
    named(&mut app, NamedKey::Backspace);
    named(&mut app, NamedKey::Enter);
    assert!(!highlights_text(&app).unwrap_or_default().contains("note:"));

    // Same IME flow in Cover::Pdf (including Ctrl+Z ignored while typing).
    open_cover(&mut app, &gpu);
    click_word(&mut app, "watch", 2);
    typed(&mut app, "n");
    assert!(app.scene.pdf_editing_note());
    assert!(app.scene.cover_wants_ime(), "cover wants IME while note box open");
    assert!(app.scene.pdf_ime("Cover note"));
    let cover_before_ctrl_z = highlights_text(&app);
    ctrl(&mut app, "z");
    assert_eq!(highlights_text(&app), cover_before_ctrl_z, "Ctrl+Z in Cover::Pdf note box does not undo highlight");
    assert!(app.scene.pdf_editing_note());
    assert!(app.scene.pdf_picked_highlight().is_some());
    named(&mut app, NamedKey::Enter);
    assert!(!app.scene.pdf_editing_note());
    assert!(highlights_text(&app).unwrap_or_default().contains("  note: Cover note\n"));
}

/// Case 6: Esc precedence: N box -> highlight selection -> close reader/cover.
#[test]
fn esc_precedence_in_side_pane_and_cover() {
    let Some((mut app, _dir, gpu)) = opened("notes-esc") else { return };
    highlight_words(&mut app, "keepers", "quiet");
    app.scene.frame(&gpu, Instant::now());

    // Side pane: N box -> picked highlight -> close reader.
    click_word(&mut app, "watch", 2);
    typed(&mut app, "n");
    assert!(app.scene.pdf_editing_note());

    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_editing_note(), "1st Esc closes note box");
    assert!(app.scene.pdf_picked_highlight().is_some(), "highlight stays selected");
    assert!(app.scene.side_pane_is_open(SidePane::Pdf));

    named(&mut app, NamedKey::Escape);
    assert_eq!(app.scene.pdf_picked_highlight(), None, "2nd Esc clears highlight selection");
    assert!(app.scene.side_pane_is_open(SidePane::Pdf), "reader stays open");

    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.side_pane_is_open(SidePane::Pdf), "3rd Esc closes reader");

    // Same order in Cover::Pdf (2-page spread already shows page 1 and page 2).
    open_cover(&mut app, &gpu);
    click_word(&mut app, "watch", 2);
    typed(&mut app, "n");
    assert!(app.scene.pdf_editing_note());

    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_editing_note());
    assert!(app.scene.pdf_picked_highlight().is_some());
    assert!(app.scene.cover_has_pdf());

    named(&mut app, NamedKey::Escape);
    assert_eq!(app.scene.pdf_picked_highlight(), None);
    assert!(app.scene.cover_has_pdf());

    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.cover_has_pdf());
}

/// Case 7: 180-char quote and 200-char margin note stay strictly inside the
/// docked strip and column at 560x480 and 2548x1402.
#[test]
fn long_quote_and_note_stay_inside_strip_at_narrow_and_wide() {
    let long_note = "A very long margin note ".repeat(9);
    assert!(long_note.len() >= 200);
    for (w, h) in [(560.0_f32, 480.0_f32), (2548.0_f32, 1402.0_f32)] {
        let Some((mut app, _dir, gpu)) = opened(&format!("strip-{w:.0}")) else { return };
        app.scene.resize(w, h, 1.0);
        app.scene.frame(&gpu, Instant::now());
        app.scene.pdf_wait();
        app.scene.frame(&gpu, Instant::now());

        highlight_words(&mut app, "Lantern", "hidden.");
        delve::highlights::set_note(&app.scene.dir, "book.pdf", 3, &long_note).unwrap();
        app.scene.reload();
        app.scene.frame(&gpu, Instant::now());

        click_word(&mut app, "watch", 2);
        assert!(app.scene.pdf_picked_highlight().is_some(), "selected at {w}x{h}");
        let col = app.scene.pdf_col_rect().expect("pdf column");
        let quads = app.scene.frame(&gpu, Instant::now());
        let s = app.scene.scale;
        let strip_top = (col.bottom() - 80.0) * s;
        // Exclude adjacent panels/borders that start right at col.bottom() or col.right().
        let in_strip: Vec<_> = quads.iter().filter(|q| q.rect[1] >= strip_top && q.rect[1] < col.bottom() * s - 0.5 && q.rect[0] >= col.x * s - 1.0 && q.rect[0] < col.right() * s - 0.5).collect();
        assert!(!in_strip.is_empty(), "strip quads drawn at {w}x{h}");
        for q in in_strip {
            assert!(q.rect[0] >= col.x * s - 1.0, "quad left inside col at {w}x{h}: {:?}", q.rect);
            assert!(q.rect[0] + q.rect[2] <= col.right() * s + 1.0, "quad right inside col at {w}x{h}: {:?}", q.rect);
            assert!(q.rect[1] + q.rect[3] <= col.bottom() * s + 1.0, "quad bottom inside col at {w}x{h}: {:?}", q.rect);
        }
        assert!(app.scene.drew("…"), "long quote/note elided with ellipsis at {w}x{h}");
        // PageDown steps by clipped height (col.h - 74 - 48) when a noted highlight is picked.
        named(&mut app, NamedKey::Home);
        let scroll_before = app.scene.pdf_scroll_y();
        named(&mut app, NamedKey::PageDown);
        let step_picked = app.scene.pdf_scroll_y() - scroll_before;
        let want_step = ((col.h - 74.0).max(0.0) - 48.0).max(48.0);
        assert!((step_picked - want_step).abs() <= 1.5, "PageDown stepped {step_picked} instead of clipped {want_step} at {w}x{h}");
    }
    // Clicking a highlight whose last line sits inside the bottom strip zone scrolls it above the strip.
    let Some((mut app, _dir, gpu)) = opened("strip-scroll") else { return };
    app.scene.resize(560.0, 480.0, 1.0);
    app.scene.frame(&gpu, Instant::now());
    app.scene.pdf_wait();
    app.scene.frame(&gpu, Instant::now());
    highlight_words(&mut app, "Lantern", "hidden.");
    app.scene.frame(&gpu, Instant::now());
    let col = app.scene.pdf_col_rect().expect("pdf column");
    let hl_bottom = |app: &App| {
        let glyphs = app.scene.pdf_glyphs(2);
        let range = app.scene.pdf_highlights(2).into_iter().next().expect("highlight range");
        glyphs[range].iter().filter_map(|(_, r)| *r).map(|r| r.y + r.h).fold(0.0_f32, f32::max)
    };
    // Scroll with ArrowUp/ArrowDown until the highlight's last line sits inside the bottom 58 px strip zone.
    for _ in 0..20 {
        let b = hl_bottom(&app);
        if b >= col.bottom() - 40.0 && b <= col.bottom() - 2.0 {
            break;
        }
        named(&mut app, if b < col.bottom() - 40.0 { NamedKey::ArrowUp } else { NamedKey::ArrowDown });
        app.scene.frame(&gpu, Instant::now());
    }
    let before_bottom = hl_bottom(&app);
    assert!(before_bottom > col.bottom() - 58.0, "precondition: highlight bottom {before_bottom} sits inside 58 px strip zone (top {})", col.bottom() - 58.0);
    let before_scroll = app.scene.pdf_scroll_y();
    click_word(&mut app, "watch", 2);
    assert!(app.scene.pdf_picked_highlight().is_some());
    assert!(app.scene.pdf_scroll_y() > before_scroll, "clicking highlight under strip scrolled it into view");
    let after_bottom = hl_bottom(&app);
    assert!(after_bottom <= col.bottom() - 58.0 + 1.0, "highlight bottom {after_bottom} is above strip top {}", col.bottom() - 58.0);
    // Opening N (taller 72 px note box) keeps the highlight above the taller strip too.
    typed(&mut app, "n");
    assert!(app.scene.pdf_editing_note());
    let after_note_bottom = hl_bottom(&app);
    assert!(after_note_bottom <= col.bottom() - 72.0 + 1.0, "highlight bottom {after_note_bottom} is above note strip top {}", col.bottom() - 72.0);
}

/// Case 8: all new highlight-strip and note-box text/mark pairs pass 4.5:1 / 3.0:1
/// in draw::contrasts across every built-in theme.
#[test]
fn strip_and_note_box_contrasts_pass_every_theme() {
    let registry = crate::themes::Registry::built_in();
    for name in registry.names() {
        let Some(Ok(t)) = registry.get(name).map(|e| e.theme.clone()) else { continue };
        let list = crate::scene::pdf_contrasts(&t);
        assert!(list.iter().any(|(what, _, _)| what.contains("highlight strip")), "contrasts must cover highlight strip in {name}");
        for (what, ratio, need) in list {
            assert!(ratio >= need, "{name}: {what} is {ratio:.2}:1 (needs {need:.1}:1)");
        }
    }
}
