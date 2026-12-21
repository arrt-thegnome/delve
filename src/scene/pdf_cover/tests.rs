//! Tests for step 10.2d-1 (PDF 4a: the V reading cover and 2-page spread).
//! Mounted from `src/app/tests.rs` so they drive real `App::key_in`,
//! `App::ime_commit`, pointer drag/up, and `Scene::frame` quads.

use super::page_mode_tests::{ctrl, named, typed};
use super::*;
use crate::plex::Rect;
use crate::scene::bar::Job;
use crate::scene::SidePane;

struct HomeGuard;
impl Drop for HomeGuard {
    fn drop(&mut self) {
        delve::state::set_home(None);
    }
}

/// Copies the 24-page `fixtures/pdf-library/files/harbour-book.pdf` into a fresh
/// test app's `files/` folder and wires `claim` as a work page with `file: harbour-book.pdf`.
fn pdf_app(name: &str, w: f32, h: f32) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pdf-cover-{name}"), w, h);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/pdf-library/files/harbour-book.pdf");
    std::fs::copy(&src, files.join("harbour-book.pdf")).expect("copy harbour-book.pdf");
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Harbour Book\nkind: work\nfile: harbour-book.pdf\nparents:\n  - topic\nchildren:\n  - kid\n---\nNotes about the harbour.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    Some((app, dir, gpu))
}

fn open_cover(app: &mut App, gpu: &Gpu) {
    typed(app, "v");
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
}

fn open_side_pane(app: &mut App, gpu: &Gpu) {
    app.scene.frame(gpu, Instant::now());
    let (rect, ..) = app.scene.test_chips().into_iter().find(|c| c.1 == "harbour-book.pdf").expect("harbour-book.pdf chip");
    let s = app.scene.scale;
    app.cursor = (rect.mid().0 * s, rect.mid().1 * s);
    app.mouse_down();
    app.mouse_up();
    app.scene.pdf_wait();
    assert!(app.scene.side_pane_is_open(SidePane::Pdf), "side-pane PDF opened");
    app.scene.frame(gpu, Instant::now());
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
}

/// Case 1: Opening V on the map: opens Cover::Pdf on a work page with a `.pdf` file:,
/// keeps right side panel showing Notes; refuses on a page with no `.pdf`.
#[test]
fn v_opens_cover_on_pdf_and_refuses_without_pdf() {
    let Some((mut app, _dir, gpu)) = pdf_app("open", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_cover_open(), "V opens Cover::Pdf on a PDF work page");
    assert!(app.scene.pdf_open(), "PDF reader is open under Cover::Pdf");
    assert_eq!(format!("{:?}", app.scene.pane_shows()), "Notes", "right side panel keeps showing Notes");
    assert!(!app.scene.side_pane_is_open(SidePane::Pdf), "SidePane::Pdf yields while Cover::Pdf is open");

    // Close cover, move to a page with no PDF, press V -> refusal.
    typed(&mut app, "v");
    assert!(!app.scene.pdf_cover_open(), "V closes Cover::Pdf");
    app.scene.go("topic", Instant::now(), true);
    typed(&mut app, "v");
    assert!(!app.scene.pdf_cover_open(), "Cover::Pdf stays closed on non-PDF page");
    assert_eq!(app.scene.said_text(), Some("No PDF on this page"), "refusal message");
}

/// Case 2: Promoting from the side pane keeps exact page (5) and zoom (150%) without
/// restarting the worker; closing saves page 5 / 150% to pdf-places.
#[test]
fn promoting_from_side_pane_keeps_page_zoom_and_saves_place() {
    let Some((mut app, dir, gpu)) = pdf_app("promote", 2548.0, 1402.0) else { return };
    let state_dir = dir.join("state-home");
    delve::state::set_home(Some(state_dir.clone()));
    let _guard = HomeGuard;
    open_side_pane(&mut app, &gpu);
    // Scroll to page 5 and zoom to 150% (100 -> 125 -> 150).
    for _ in 0..4 {
        typed(&mut app, "]");
    }
    assert_eq!(app.scene.pdf_top_page(), 5, "at page 5 in side pane");
    typed(&mut app, "=");
    typed(&mut app, "=");
    assert_eq!(app.scene.pdf_zoom(), 150, "at 150% in side pane");

    // Press V to promote into Cover::Pdf.
    typed(&mut app, "v");
    assert!(app.scene.pdf_cover_open(), "V promotes side-pane PDF to Cover::Pdf");
    assert!(app.scene.pdf_open(), "still open without restarting worker");
    assert_eq!(app.scene.pdf_top_page(), 5, "kept page 5 on promote");
    assert_eq!(app.scene.pdf_zoom(), 150, "kept 150% zoom on promote");
    assert_eq!(format!("{:?}", app.scene.pane_shows()), "Notes", "right side panel shows Notes");

    // Esc closes cover, returns to map, saves page 5 / 150% to pdf-places.
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_cover_open(), "Esc closes Cover::Pdf");
    assert!(!app.scene.pdf_open(), "Esc closes PDF reader");
    let places = std::fs::read_to_string(state_dir.join("delve/pdf-places")).expect("pdf-places written");
    assert!(places.contains("harbour-book.pdf\t5\t") && places.contains("\t150\n"), "saved page 5 and 150%: {places:?}");
}

/// Case 3: 2-page spread default at 2548x1402, `2` toggles 1-page / 2-page keeping top page;
/// 1-page default at 1440x900 and 560x480; `2` at 560x480 refuses.
#[test]
fn spread_default_and_toggle_across_sizes() {
    let Some((mut app, _dir, gpu)) = pdf_app("spread", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_cover_open());
    assert!(app.scene.pdf_spread_active(), "2-page spread defaults ON at 2548x1402");
    let r1 = app.scene.pdf_page_rect(1).expect("page 1 rect");
    let r2 = app.scene.pdf_page_rect(2).expect("page 2 rect");
    assert!(r1.x + r1.w < r2.x, "page 1 left of page 2: r1={r1:?} r2={r2:?}");
    assert!((r1.y - r2.y).abs() < 0.5, "page 1 and 2 share top y: r1={r1:?} r2={r2:?}");

    typed(&mut app, "2");
    assert!(!app.scene.pdf_spread_active(), "2 switches to 1-page");
    assert_eq!(app.scene.said_text(), Some("1-page view"));
    assert_eq!(app.scene.pdf_top_page(), 1);

    typed(&mut app, "2");
    assert!(app.scene.pdf_spread_active(), "2 returns to 2-page spread");
    assert_eq!(app.scene.said_text(), Some("2-page spread"));

    // 1440x900 defaults OFF.
    let Some((mut app1440, _dir2, gpu2)) = pdf_app("spread-1440", 1440.0, 900.0) else { return };
    open_cover(&mut app1440, &gpu2);
    assert!(app1440.scene.pdf_cover_open());
    assert!(!app1440.scene.pdf_spread_active(), "spread defaults OFF at 1440x900");

    // 560x480 defaults OFF and pressing `2` refuses.
    let Some((mut app560, _dir3, gpu3)) = pdf_app("spread-560", 560.0, 480.0) else { return };
    open_cover(&mut app560, &gpu3);
    assert!(app560.scene.pdf_cover_open());
    assert!(!app560.scene.pdf_spread_active(), "spread defaults OFF at 560x480");
    typed(&mut app560, "2");
    assert!(!app560.scene.pdf_spread_active(), "stays 1-page at 560x480");
    assert_eq!(app560.scene.said_text(), Some("Widen the window for a 2-page spread"));
}

/// Case 4: Navigation in spread vs 1-page: `]` steps (1,2) -> (3,4), `[` back to 1;
/// `G` then `4` Enter lands on row (3,4); in 1-page `]` steps 1 -> 2.
#[test]
fn navigation_steps_by_row_in_spread_and_by_page_in_single() {
    let Some((mut app, _dir, gpu)) = pdf_app("nav", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_spread_active());
    assert_eq!(app.scene.pdf_top_page(), 1);
    typed(&mut app, "]");
    assert_eq!(app.scene.pdf_top_page(), 3, "] steps from (1,2) to (3,4)");
    typed(&mut app, "[");
    assert_eq!(app.scene.pdf_top_page(), 1, "[ steps back to (1,2)");

    // G then "iv" (harbour-book.pdf's printed label for physical page 4) Enter -> lands on row (3,4).
    typed(&mut app, "g");
    typed(&mut app, "i");
    typed(&mut app, "v");
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.pdf_top_page(), 3, "G iv (page 4) lands on row (3,4)");
    let r3 = app.scene.pdf_page_rect(3).expect("page 3 rect");
    let r4 = app.scene.pdf_page_rect(4).expect("page 4 rect");
    assert!((r3.y - r4.y).abs() < 0.5, "pages 3 and 4 on same row");

    // 1-page view: `]` steps 1 -> 2.
    typed(&mut app, "2");
    named(&mut app, NamedKey::Home);
    assert_eq!(app.scene.pdf_top_page(), 1);
    typed(&mut app, "]");
    assert_eq!(app.scene.pdf_top_page(), 2, "1-page ] steps 1 -> 2");
}

/// Case 5: G box IME and key capture under Cover::Pdf.
#[test]
fn goto_box_captures_keys_and_ime_under_cover() {
    let Some((mut app, _dir, gpu)) = pdf_app("goto-ime", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    let die = app.scene.layout.die;
    let in_die = |quads: &[crate::gpu::Quad]| {
        quads.iter().filter(|q| q.rect[0] >= die.x && q.rect[0] < die.right() && q.rect[1] >= die.y && q.rect[1] < die.bottom()).count()
    };
    let before_quads = in_die(&app.scene.frame(&gpu, Instant::now()));
    typed(&mut app, "g");
    assert!(app.scene.pdf_going_to(), "g opens G's box");
    app.sync_ime();
    assert!(app.ime, "IME enabled while G's box is open under Cover::Pdf");
    let after_quads = in_die(&app.scene.frame(&gpu, Instant::now()));
    assert!(after_quads > before_quads, "G's box drawn in scene.frame() quads inside the reading desk ({before_quads} -> {after_quads})");

    let said = app.scene.said_text().map(str::to_string);
    for c in ["l", "t", "v", "2"] {
        typed(&mut app, c);
        assert!(app.scene.pdf_cover_open(), "{c} did not close Cover::Pdf");
        assert_eq!(app.scene.said_text().map(str::to_string), said, "{c} did not fire map refusal");
    }
    assert_eq!(app.scene.pdf_goto_text().as_deref(), Some("ltv2"));

    app.ime_commit("9");
    assert_eq!(app.scene.pdf_goto_text().as_deref(), Some("ltv29"), "IME commit landed in G box");

    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_going_to(), "Esc closed G's box");
    assert!(app.scene.pdf_cover_open(), "Cover::Pdf stayed open after closing G's box");
}

/// Case 6: Selection, Ctrl+C copy, and H highlight on the right-hand page (page 2) of a 2-page spread.
#[test]
fn select_copy_and_highlight_on_right_page_of_spread() {
    let Some((mut app, dir, gpu)) = pdf_app("select-right", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_spread_active());
    let glyphs = app.scene.pdf_glyphs(2);
    let boxes: Vec<Rect> = glyphs.iter().filter_map(|(_, r)| *r).collect();
    assert!(boxes.len() >= 10, "page 2 glyphs loaded in spread");
    let first = boxes[0];
    let last = boxes[9.min(boxes.len() - 1)];
    let s = app.scene.scale;

    app.cursor = (first.mid().0 * s, first.mid().1 * s);
    app.mouse_down();
    app.cursor = (last.mid().0 * s, last.mid().1 * s);
    app.scene.point_at(app.cursor.0, app.cursor.1);
    app.mouse_up();

    let (sel_page, sel_text) = app.scene.pdf_selected().expect("selection on page 2");
    assert_eq!(sel_page, 2, "selection is on right-hand page 2");
    assert!(!sel_text.trim().is_empty(), "selected text non-empty");

    // Ctrl+C copies page 2's text.
    ctrl(&mut app, "c");
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Copied \"")), "Ctrl+C copied: {:?}", app.scene.said_text());

    // H writes highlight for page 2 into highlights/harbour-book.pdf.md.
    typed(&mut app, "h");
    let hl_path = dir.join("highlights/harbour-book.pdf.md");
    let hl_text = std::fs::read_to_string(&hl_path).expect("highlight file written");
    assert!(hl_text.contains("(2):"), "highlight saved for page 2: {hl_text}");

    // Multiply quad drawn inside page 2's rect.
    let r2 = app.scene.pdf_page_rect(2).expect("page 2 rect");
    let quads = app.scene.frame(&gpu, Instant::now());
    let has_hl_quad = quads.iter().any(|q| {
        let qx = q.rect[0] / s;
        let qy = q.rect[1] / s;
        qx >= r2.x - 1.0 && qx <= r2.right() + 1.0 && qy >= r2.y - 1.0 && qy <= r2.bottom() + 1.0 && q.tint[3] < 0.99
    });
    assert!(has_hl_quad, "highlight tint drawn inside page 2 rect");

    // Select again, verify first Esc clears selection and second Esc closes cover.
    app.cursor = (first.mid().0 * s, first.mid().1 * s);
    app.mouse_down();
    app.cursor = (last.mid().0 * s, last.mid().1 * s);
    app.scene.point_at(app.cursor.0, app.cursor.1);
    app.mouse_up();
    assert!(app.scene.pdf_selected().is_some());
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.pdf_selected().is_none(), "first Esc clears selection");
    assert!(app.scene.pdf_cover_open(), "cover stays open after clearing selection");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_cover_open(), "second Esc closes cover");
}

/// Case 7: Zoom in spread: `=` -> 125%, arrows scroll across, `0` -> 100%;
/// Ctrl+= / Ctrl+- / Ctrl+0 change global text size without changing PDF zoom.
#[test]
fn zoom_in_spread_and_global_text_size_keys() {
    let Some((mut app, _dir, gpu)) = pdf_app("zoom", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_spread_active());
    assert_eq!(app.scene.pdf_zoom(), 100);
    typed(&mut app, "=");
    assert_eq!(app.scene.pdf_zoom(), 125);
    assert!(app.scene.pdf_across_max() > 0.0, "125% spread is horizontally scrollable at 2548x1402");
    let before = app.scene.pdf_across();
    named(&mut app, NamedKey::ArrowRight);
    let after_right = app.scene.pdf_across();
    assert!(after_right > before, "ArrowRight scrolls across ({before} -> {after_right})");
    named(&mut app, NamedKey::ArrowLeft);
    assert!(app.scene.pdf_across() < after_right, "ArrowLeft scrolls back ({after_right} -> {})", app.scene.pdf_across());
    typed(&mut app, "0");
    assert_eq!(app.scene.pdf_zoom(), 100);

    // Ctrl+= / Ctrl+- / Ctrl+0 change global text size without changing PDF zoom.
    let size0 = app.scene.text_size(scene::Which::Reading);
    ctrl(&mut app, "=");
    assert_eq!(app.scene.pdf_zoom(), 100, "Ctrl+= does not change PDF zoom");
    assert!(app.scene.text_size(scene::Which::Reading) > size0, "Ctrl+= increases global text size");
    ctrl(&mut app, "-");
    assert_eq!(app.scene.pdf_zoom(), 100, "Ctrl+- does not change PDF zoom");
    ctrl(&mut app, "0");
    assert_eq!(app.scene.pdf_zoom(), 100, "Ctrl+0 does not change PDF zoom");
}

/// Case 8: Top bar and bottom bar: TopWords::Pdf draws at 2548x1402 without overflow at 560x480;
/// VIEW bank on map has `V` `pdf` (dimmed with why when no PDF).
#[test]
fn top_bar_and_view_bank_pdf_cap() {
    let Some((mut app, _dir, gpu)) = pdf_app("bars", 2548.0, 1402.0) else { return };
    // Map VIEW bank has V pdf lit on a PDF work page.
    let groups = app.scene.bar_groups();
    let view = groups.iter().find(|g| g.job == Job::View).expect("VIEW bank on map");
    let v_btn = view.buttons().find(|b| b.keys.iter().any(|k| k == "V")).expect("V cap in VIEW bank");
    assert_eq!(v_btn.word, "pdf");
    assert!(!v_btn.dim, "V cap lit on PDF work page");

    // On a page with no PDF, V cap is dimmed with refusal why.
    app.scene.go("topic", Instant::now(), true);
    let groups = app.scene.bar_groups();
    let view = groups.iter().find(|g| g.job == Job::View).expect("VIEW bank on map");
    let v_btn = view.buttons().find(|b| b.keys.iter().any(|k| k == "V")).expect("V cap in VIEW bank");
    assert!(v_btn.dim, "V cap dimmed on non-PDF page");
    assert_eq!(v_btn.why.as_deref(), Some("No PDF on this page"));

    // Map header view switcher at 2548x1402 shows the PDF V pill.
    app.scene.go("claim", Instant::now(), true);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew_where(|m| m == "PDF"), "map header view switcher draws PDF pill");

    // Open cover at 2548x1402 and check TopWords::Pdf draws PDF (caps) and 2-PAGE.
    open_cover(&mut app, &gpu);
    let quads_wide = app.scene.frame(&gpu, Instant::now());
    let top_bottom_wide = app.scene.layout.top.bottom();
    let top_quads_wide = quads_wide.iter().filter(|q| q.rect[1] < top_bottom_wide - 0.5).count();
    assert!(top_quads_wide >= 5, "TopWords::Pdf draws PDF DESK, title, place, mode: {top_quads_wide}");
    assert!(app.scene.drew_where(|m| m.contains("PDF DESK") || m.contains("PDF desk")), "top bar keeps PDF in capitals");
    assert!(!app.scene.drew_where(|m| m.contains("Pdf desk")), "top bar must not sentence-case PDF to Pdf");
    assert!(app.scene.drew_where(|m| m.contains("2-PAGE")), "top bar draws 2-PAGE mode");

    // Resize to 560x480 and verify no top-bar quad overflows right edge.
    app.scene.resize(560.0, 480.0, 1.0);
    let quads_narrow = app.scene.frame(&gpu, Instant::now());
    let top_bottom = app.scene.layout.top.bottom();
    for q in &quads_narrow {
        if q.rect[1] < top_bottom - 0.5 {
            assert!(q.rect[0] + q.rect[2] <= 560.5, "top-bar quad overflows 560: x={} w={}", q.rect[0], q.rect[2]);
        }
    }
}

/// Case 10: Reload and resize: reload keeps cover open when PDF still exists;
/// resizing 2548x1402 -> 1000x800 drops to 1-page keeping top page, and back restores 2-page spread.
#[test]
fn reload_keeps_cover_and_resize_switches_spread_cleanly() {
    let Some((mut app, _dir, gpu)) = pdf_app("reload-resize", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_spread_active());
    typed(&mut app, "]");
    assert_eq!(app.scene.pdf_top_page(), 3);

    // Reload graph while cover is open: stays open.
    app.scene.reload();
    assert!(app.scene.pdf_cover_open(), "reload keeps Cover::Pdf open when PDF exists");
    assert_eq!(app.scene.pdf_top_page(), 3, "reload keeps top page");

    // Resize down to 1000x800 -> drops to 1-page keeping top page 3.
    app.scene.resize(1000.0, 800.0, 1.0);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.pdf_cover_open());
    assert!(!app.scene.pdf_spread_active(), "1000x800 drops to 1-page");
    assert_eq!(app.scene.pdf_top_page(), 3, "resize down keeps top page 3");

    // Resize back to 2548x1402 -> restores 2-page spread.
    app.scene.resize(2548.0, 1402.0, 1.0);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.pdf_spread_active(), "resize back restores 2-page spread");
    assert_eq!(app.scene.pdf_top_page(), 3, "resize back keeps top page 3");
}

/// Review fix 1: right-hand page missing highlights show in TopWords::Pdf in 2-page spread.
#[test]
fn spread_top_bar_counts_right_page_missing_highlights() {
    let Some((mut app, dir, gpu)) = pdf_app("missing-right", 2548.0, 1402.0) else { return };
    let hl_dir = dir.join(delve::highlights::FOLDER);
    std::fs::create_dir_all(&hl_dir).unwrap();
    std::fs::write(hl_dir.join("harbour-book.pdf.md"), "- p. ii (2): nonexistent quote never on page two\n").unwrap();
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_spread_active());
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("· 1 highlight not found"), "top bar should draw right-page missing highlight count");
}

/// Review fix 2: wheel in detached page window does not scroll the main window's PDF cover.
#[test]
fn page_window_wheel_does_not_scroll_pdf_cover() {
    let Some((mut app, _dir, gpu)) = pdf_app("page-win-wheel", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    app.scene.open_page_window(720.0, 1280.0, 1.0);
    app.scene.page_frame(&gpu, Instant::now());
    let before = app.scene.pdf_scroll_y();
    // Scroll at a logical point inside the page window (offset by page_window::SHIFT).
    let px = (app.scene.layout.notes.x + 20.0) * app.scene.scale;
    let py = (app.scene.layout.notes.y + 40.0) * app.scene.scale;
    app.scene.scroll_at(px, py, 3.0);
    assert_eq!(app.scene.pdf_scroll_y(), before, "page-window wheel must not scroll main window's PDF cover");
}

/// Review fix 3: Esc closes Cover::Pdf even if pdf_geometry() returns None.
#[test]
fn escape_closes_cover_even_without_pdf_geometry() {
    let Some((mut app, _dir, gpu)) = pdf_app("esc-no-geom", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_cover_open());
    app.scene.pdf_drop_pane();
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_cover_open(), "Esc must close Cover::Pdf even without pdf_geometry");
}

/// Review fix 4: spread greeting names the spread page range.
#[test]
fn spread_greeting_names_spread_range() {
    let Some((mut app, _dir, gpu)) = pdf_app("spread-greet", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    let said = app.scene.said_text().unwrap_or_default();
    assert!(said.contains("1–2 of 24"), "spread greeting should name 1–2 of 24, got: {said}");
}

/// Review fix 3: at a wide desktop window (2548x1402), both spread pages fit whole vertically.
#[test]
fn spread_pages_fit_whole_at_wide_size() {
    let Some((mut app, _dir, gpu)) = pdf_app("spread-whole", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_spread_active());
    let b1 = app.scene.pdf_page_rect(1).expect("page 1 box");
    let b2 = app.scene.pdf_page_rect(2).expect("page 2 box");
    let floor = app.scene.layout.panel.y;
    assert!(b1.bottom() <= floor + 0.5, "page 1 bottom ({}) must fit above bottom bar ({floor})", b1.bottom());
    assert!(b2.bottom() <= floor + 0.5, "page 2 bottom ({}) must fit above bottom bar ({floor})", b2.bottom());
}

/// Opus review fix 5: wheel over the right side panel beside Cover::Pdf does not scroll the PDF.
#[test]
fn side_panel_wheel_does_not_scroll_pdf_cover() {
    let Some((mut app, _dir, gpu)) = pdf_app("side-wheel", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    let side = app.scene.layout.side.expect("right side panel at 2548x1402");
    let before = app.scene.pdf_scroll_y();
    let px = (side.x + 20.0) * app.scene.scale;
    let py = (app.scene.layout.notes.y + 40.0) * app.scene.scale;
    assert!(!app.scene.cover_wheel_at(px, py, 3.0, false), "cover_wheel_at must yield over right side panel");
    app.scene.scroll_at(px, py, 3.0);
    assert_eq!(app.scene.pdf_scroll_y(), before, "wheel over right side panel must not scroll PDF cover");
}

/// Opus review r2 fix: selecting notes text in the right side panel beside Cover::Pdf
/// copies on Ctrl+C, and Esc clears the notes selection before closing the cover.
#[test]
fn side_panel_notes_selection_copies_and_clears_under_pdf_cover() {
    let Some((mut app, _dir, gpu)) = pdf_app("side-copy", 2548.0, 1402.0) else { return };
    open_cover(&mut app, &gpu);
    app.scene.frame(&gpu, Instant::now());
    let notes = app.scene.layout.notes;
    let s = app.scene.scale;
    // Drag across the notes text in the right side panel.
    let y = (notes.y + 90.0) * s;
    let x0 = (notes.x + 24.0) * s;
    let x1 = (notes.x + 220.0) * s;
    let now = Instant::now();
    assert!(app.scene.text_mouse_down(x0, y, now), "press in side-panel notes starts selection");
    app.scene.text_mouse_drag(x1, y);
    app.scene.text_mouse_up();
    // Ctrl+C copies the selected notes text.
    ctrl(&mut app, "c");
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Copied")), "Ctrl+C copies side-panel notes selection, got: {:?}", app.scene.said_text());
    // First Esc clears the notes selection while keeping Cover::Pdf open.
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.pdf_cover_open(), "first Esc clears notes selection without closing Cover::Pdf");
    // Second Esc closes Cover::Pdf.
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_cover_open(), "second Esc closes Cover::Pdf");
}
