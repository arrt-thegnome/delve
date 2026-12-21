//! PDF 5 (10.2e-1) through the App: a drag by the mouse (`mouse_down`,
//! the pointer moved, `mouse_up`), Shift+click with the App's own Shift,
//! Ctrl+C and Esc through `App::key_in`. The rest of the selection's
//! cases: `src/scene/pdf_pane/tests_select.rs`.

use super::page_mode_tests::{ctrl, named, typed};
use super::*;
use delve::pdf::fixture;

/// The reader on the Claim's `file:` book.pdf (the three-page fixture),
/// opened by a click on its chip, page 2 at the top, landed.
pub(super) fn opened(name: &str) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pdf-select-{name}"), 2560.0, 1400.0);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    fixture::write(&files, "book.pdf");
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: work\nfile: book.pdf\nparents:\n  - topic\nchildren:\n  - kid\n---\nText.\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    let (rect, ..) = app.scene.test_chips().into_iter().find(|c| c.1 == "book.pdf").expect("book.pdf's chip");
    let s = app.scene.scale;
    app.cursor = (rect.mid().0 * s, rect.mid().1 * s);
    app.mouse_down();
    app.mouse_up();
    app.scene.pdf_wait();
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf), "the reader opened: {:?}", app.scene.said_text());
    typed(&mut app, "]");
    for _ in 0..2 {
        app.scene.frame(&gpu, Instant::now());
        app.scene.pdf_wait();
    }
    app.scene.frame(&gpu, Instant::now());
    Some((app, dir, gpu))
}

/// The middle of the `nth` letter of the first `word` on page 2, physical px.
pub(super) fn at(app: &App, word: &str, nth: usize) -> (f32, f32) {
    let glyphs = app.scene.pdf_glyphs(2);
    let text: Vec<char> = glyphs.iter().map(|g| g.0).collect();
    let want: Vec<char> = word.chars().collect();
    let start = text.windows(want.len()).position(|w| w == want.as_slice()).unwrap_or_else(|| panic!("{word:?} on page 2"));
    let (x, y) = glyphs[start + nth].1.expect("a box").mid();
    (x * app.scene.scale, y * app.scene.scale)
}

/// A press at `from`, the pointer moved to `to`, let go there.
pub(super) fn drag(app: &mut App, from: (f32, f32), to: (f32, f32)) {
    app.cursor = from;
    app.mouse_down();
    app.cursor = to;
    app.scene.point_at(to.0, to.1);
    app.mouse_up();
}

pub(super) fn said(app: &App) -> String {
    app.scene.said_text().unwrap_or_default().to_string()
}

/// Case 6: Ctrl+C copies the selection, and with none passes on.
#[test]
fn ctrl_c_copies_the_selection_and_passes_on_without_one() {
    let Some((mut app, _dir, _gpu)) = opened("copy") else { return };
    // Nothing selected: Ctrl+C is the map's (it picks up the thought and copies its title).
    assert!(app.scene.hold.is_none());
    ctrl(&mut app, "c");
    assert_eq!(app.scene.copied.take().as_deref(), Some("Claim"), "map Ctrl+C copies the thought title");
    assert!(app.scene.hold.is_some(), "the map's Ctrl+C ran: {}", said(&app));
    app.scene.hold = None;
    let (from, to) = (at(&app, "Lantern", 0), at(&app, "hidden.", 6));
    drag(&mut app, from, to);
    ctrl(&mut app, "c");
    assert_eq!(app.scene.copied.take().as_deref(), Some("Lantern keepers watch the quiet harbour every night. The blackmail letters stayed hidden."));
    assert_eq!(said(&app), "Copied \"Lantern keepers watch the quiet harbour…\" (p. 1)");
    assert!(app.scene.hold.is_none(), "the copy took Ctrl+C");
}

/// Shift+click through the App: Shift held as the button goes down.
#[test]
fn shift_click_extends_with_the_apps_shift() {
    let Some((mut app, _dir, _gpu)) = opened("shift") else { return };
    let (from, to) = (at(&app, "keepers", 0), at(&app, "keepers", 6));
    drag(&mut app, from, to);
    app.modifiers = ModifiersState::SHIFT;
    let quiet = at(&app, "quiet", 4);
    drag(&mut app, quiet, quiet);
    app.modifiers = ModifiersState::empty();
    let text = app.scene.pdf_selected().map(|s| s.1);
    assert_eq!(text.as_deref(), Some("keepers watch the quiet"), "{}", said(&app));
}

/// Case 7: Esc clears first, then closes; G's box takes Esc first.
#[test]
fn esc_clears_the_selection_then_closes_the_reader() {
    let Some((mut app, _dir, _gpu)) = opened("esc") else { return };
    let (from, to) = (at(&app, "keepers", 0), at(&app, "quiet", 4));
    drag(&mut app, from, to);
    assert!(app.scene.pdf_selected().is_some());
    let page = app.scene.pdf_top_page();
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.pdf_selected().is_none(), "Esc cleared it");
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf) && app.scene.pdf_top_page() == page, "the reader stays, on the same page");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.side_pane_is_open(scene::SidePane::Pdf), "the second Esc closes it");
    // G's box open: Esc closes the box, the selection stays.
    let Some((mut app, _dir, _gpu)) = opened("esc-goto") else { return };
    let (from, to) = (at(&app, "keepers", 0), at(&app, "quiet", 4));
    drag(&mut app, from, to);
    typed(&mut app, "g");
    assert!(app.scene.pdf_going_to());
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_going_to(), "the box closed");
    assert!(app.scene.pdf_selected().is_some(), "the selection stays");
}
