//! PDF 7a (10.2e-2b-1) through the App: H by `App::key_in` keeps the
//! selection as a highlight, and Ctrl+Z takes it back. The rest of H's
//! cases: `src/scene/pdf_pane/tests_marks.rs`.

use super::page_mode_tests::{ctrl, typed};
use super::pdf_select_tests::{at, drag, opened, said};
use super::*;

/// The highlights file's text, or None when there's none.
fn text(app: &App) -> Option<String> {
    std::fs::read_to_string(delve::highlights::path(&app.scene.dir, "book.pdf")).ok()
}

/// A drag from `from`'s first letter to the last of `to` on page 2, then H.
fn highlight(app: &mut App, from: &str, to: &str) {
    let (a, b) = (at(app, from, 0), at(app, to, to.chars().count() - 1));
    drag(app, a, b);
    typed(app, "h");
}

const CASE_1: &str = "# Highlights: book.pdf\n\n- p. 1 (2): keepers watch the quiet\n";

/// Case 5: Ctrl+Z takes a highlight back: the file made by H goes, a
/// second line goes and leaves the file as it was; the reader stays.
#[test]
fn ctrl_z_takes_a_highlight_back_and_the_reader_stays() {
    let Some((mut app, _dir, _gpu)) = opened("marks-undo") else { return };
    let (top, scroll) = (app.scene.pdf_top_page(), app.scene.pdf_scroll_y());
    highlight(&mut app, "keepers", "quiet");
    assert_eq!(text(&app).as_deref(), Some(CASE_1), "{}", said(&app));
    assert_eq!(app.scene.pdf_highlights(2).len(), 1);
    ctrl(&mut app, "z");
    assert_eq!(text(&app), None, "the file H made is gone: {}", said(&app));
    assert!(!delve::highlights::path(&app.scene.dir, "book.pdf").exists());
    assert!(app.scene.pdf_highlights(2).is_empty(), "its mark goes");
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf), "the reader stays open");
    assert_eq!((app.scene.pdf_top_page(), app.scene.pdf_scroll_y()), (top, scroll), "on the same page");
    // Case 4's second line, then Ctrl+Z: case 1's file byte for byte.
    highlight(&mut app, "keepers", "quiet");
    highlight(&mut app, "watch", "harbour");
    assert_eq!(app.scene.pdf_highlights(2).len(), 2, "{}", said(&app));
    ctrl(&mut app, "z");
    assert_eq!(text(&app).as_deref(), Some(CASE_1));
    assert_eq!(app.scene.pdf_highlights(2).len(), 1, "the undone one's mark goes");
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf));
    assert_eq!(app.scene.pdf_top_page(), top);
}

/// The next frame's highlight tints and underlines (PDF 7b): solid quads
/// in the theme's `highlight` at `HIGHLIGHT_ALPHA`, and in its edge.
fn tints(app: &mut App, gpu: &crate::gpu::Gpu) -> (usize, usize) {
    let quads = app.scene.frame(gpu, std::time::Instant::now());
    let t = &app.scene.theme;
    let tint = crate::gpu::Quad::solid(0.0, 0.0, 1.0, 1.0, t.highlight, crate::theme::HIGHLIGHT_ALPHA).tint;
    let edge = crate::gpu::Quad::solid(0.0, 0.0, 1.0, 1.0, t.highlight_edge, 1.0).tint;
    let count = |c: [f32; 4]| quads.iter().filter(|q| q.picture.is_none() && q.segment.is_none() && q.tint == c).count();
    (count(tint), count(edge))
}

/// PDF 7b, case 2: H's highlight is tinted on the next frame, and Ctrl+Z
/// takes the tint away on the next.
#[test]
fn h_tints_at_once_and_ctrl_z_takes_the_tint_away() {
    let Some((mut app, _dir, gpu)) = opened("marks-drawn") else { return };
    assert_eq!(tints(&mut app, &gpu), (0, 0), "none yet");
    highlight(&mut app, "keepers", "quiet");
    assert_eq!(tints(&mut app, &gpu), (1, 1), "one line: a tint and its underline: {}", said(&app));
    ctrl(&mut app, "z");
    assert_eq!(tints(&mut app, &gpu), (0, 0), "gone with Ctrl+Z: {}", said(&app));
}
