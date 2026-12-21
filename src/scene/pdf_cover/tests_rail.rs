//! Tests for step 10.2d-2 (PDF 4b: bookmarks outline & collapsible left rail
//! with Outline + Pages thumbnails). Mounted from `src/app/tests.rs` so they
//! drive real `App::key_in`, pointer clicks/hover, wheel, resize, reload, and
//! `Scene::frame` quads.

use super::page_mode_tests::{named, typed};
use super::*;
use crate::scene::RailTab;

/// Copies `fixtures/pdf-library/files/harbour-book.pdf` (and optionally its
/// highlights file) into a fresh test app and wires `claim` as a work page.
fn rail_app(name: &str, w: f32, h: f32, with_highlights: bool) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pdf-rail-{name}"), w, h);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::copy(repo.join("fixtures/pdf-library/files/harbour-book.pdf"), files.join("harbour-book.pdf")).expect("copy harbour-book.pdf");
    if with_highlights {
        let hl = dir.join("highlights");
        std::fs::create_dir_all(&hl).unwrap();
        std::fs::copy(
            repo.join("fixtures/pdf-library/highlights/harbour-book.pdf.md"),
            hl.join("harbour-book.pdf.md"),
        )
        .expect("copy highlights");
    }
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Harbour Book\nkind: work\nfile: harbour-book.pdf\nparents:\n  - topic\nchildren:\n  - kid\n---\nNotes about the harbour.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    Some((app, dir, gpu))
}

/// Same as `rail_app`, but uses `write_unlabelled` (no `/Outlines` bookmarks).
fn no_outline_app(name: &str, w: f32, h: f32) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pdf-rail-no-ol-{name}"), w, h);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    delve::pdf::fixture::write_unlabelled(&files, "plain.pdf");
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Plain PDF\nkind: work\nfile: plain.pdf\nparents:\n  - topic\nchildren:\n  - kid\n---\nNotes.\n",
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

fn click_logical(app: &mut App, x: f32, y: f32) {
    let s = app.scene.scale;
    app.cursor = (x * s, y * s);
    app.mouse_down();
    app.mouse_up();
}

/// Case 2: Rail default open & `O` toggle across 2548x1402, 1440x900, and 560x480.
#[test]
fn rail_default_open_and_o_toggle_across_sizes() {
    let Some((mut app, _dir, gpu)) = rail_app("toggle", 2548.0, 1402.0, false) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_rail_open(), "rail defaults OPEN at 2548x1402");
    assert!(app.scene.pdf_spread_active(), "2-page spread stays active beside rail at 2548x1402");
    let desk_open = app.scene.pdf_desk_rect().w;
    typed(&mut app, "]");
    let page_before = app.scene.pdf_top_page();
    assert_eq!(page_before, 3);

    typed(&mut app, "o");
    assert!(!app.scene.pdf_rail_open(), "O hides rail");
    assert_eq!(app.scene.said_text(), Some("Outline rail hidden"));
    let desk_hidden = app.scene.pdf_desk_rect().w;
    assert!(desk_hidden > desk_open + 200.0, "hiding rail widens desk: {desk_open} -> {desk_hidden}");
    assert_eq!(app.scene.pdf_top_page(), page_before, "hiding rail keeps top page");

    typed(&mut app, "o");
    assert!(app.scene.pdf_rail_open(), "O reopens rail");
    assert_eq!(app.scene.said_text(), Some("Outline rail open"));
    assert_eq!(app.scene.pdf_top_page(), page_before, "reopening rail keeps top page");

    // 1440x900: rail fits and defaults OPEN.
    let Some((mut app1440, _d2, g2)) = rail_app("toggle-1440", 1440.0, 900.0, false) else { return };
    open_cover(&mut app1440, &g2);
    assert!(app1440.scene.pdf_rail_open(), "rail defaults OPEN at 1440x900");

    // 560x480: rail does not fit; pressing O refuses.
    let Some((mut app560, _d3, g3)) = rail_app("toggle-560", 560.0, 480.0, false) else { return };
    open_cover(&mut app560, &g3);
    assert!(!app560.scene.pdf_rail_open(), "rail closed by default at 560x480");
    typed(&mut app560, "o");
    assert!(!app560.scene.pdf_rail_open(), "rail stays closed at 560x480");
    assert_eq!(app560.scene.said_text(), Some("Widen the window for the outline rail"));
}

/// Case 3: Default tab selection: Outline on book with bookmarks; Pages on PDF
/// without bookmarks, and switching to Outline renders "No outline in this PDF".
#[test]
fn default_tab_picks_outline_when_present_and_pages_when_absent() {
    let Some((mut app, _dir, gpu)) = rail_app("tab-default", 2548.0, 1402.0, false) else { return };
    open_cover(&mut app, &gpu);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Outline), "PDF with outline opens on Outline");

    let Some((mut plain, _d2, g2)) = no_outline_app("tab-plain", 2548.0, 1402.0) else { return };
    open_cover(&mut plain, &g2);
    assert_eq!(plain.scene.pdf_rail_tab(), Some(RailTab::Pages), "PDF without outline opens on Pages");
    named(&mut plain, NamedKey::Tab);
    assert_eq!(plain.scene.pdf_rail_tab(), Some(RailTab::Outline), "Tab switches to Outline");
    plain.scene.frame(&g2, Instant::now());
    assert!(
        !plain.scene.test_drawn_with("No outline in this PDF").is_empty(),
        "empty outline renders calm message"
    );
    let show_btn = plain.scene.pdf_rail_show_pages_rect().expect("Show Pages button rect");
    click_logical(&mut plain, show_btn.mid().0, show_btn.mid().1);
    assert_eq!(plain.scene.pdf_rail_tab(), Some(RailTab::Pages), "clicking Show Pages switches to Pages");
}

/// Case 4: Tab key and tab clicks toggle Outline <-> Pages and reset rail_scroll.
#[test]
fn tab_key_and_tab_clicks_switch_tabs_and_reset_scroll() {
    let Some((mut app, _dir, gpu)) = rail_app("tab-switch", 1440.0, 900.0, false) else { return };
    open_cover(&mut app, &gpu);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Outline));
    let rail = app.scene.pdf_rail_rect().expect("rail rect");
    let s = app.scene.scale;
    app.scene.cover_wheel_at((rail.x + 40.0) * s, (rail.y + 120.0) * s, 4.0, false);
    assert!(app.scene.pdf_rail_scroll() > 0.0, "rail scrolled before Tab");

    named(&mut app, NamedKey::Tab);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Pages), "Tab switches to Pages");
    assert_eq!(app.scene.pdf_rail_scroll(), 0.0, "Tab resets rail_scroll");

    app.scene.frame(&gpu, Instant::now());
    let (outline_tab, pages_tab) = app.scene.pdf_rail_tab_rects();
    let outline_rect = outline_tab.expect("Outline tab rect");
    let pages_rect = pages_tab.expect("Pages tab rect");

    click_logical(&mut app, outline_rect.mid().0, outline_rect.mid().1);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Outline), "clicking Outline tab switches back");

    click_logical(&mut app, pages_rect.mid().0, pages_rect.mid().1);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Pages), "clicking Pages tab switches to Pages");
}

/// Case 5: Clicking an outline item (Chapter 5 -> page 9) jumps PDF and marks it active.
#[test]
fn outline_click_jumps_to_chapter_and_marks_active() {
    let Some((mut app, _dir, gpu)) = rail_app("ol-jump", 2548.0, 1402.0, false) else { return };
    open_cover(&mut app, &gpu);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Outline));
    let items = app.scene.pdf_rail_item_rects();
    let (ch5_rect, ch5_page) = items.iter().copied().find(|(_, p)| *p == 9).expect("Chapter 5 (page 9) row in outline");
    assert_eq!(ch5_page, 9);
    click_logical(&mut app, ch5_rect.mid().0, ch5_rect.mid().1);
    assert_eq!(app.scene.pdf_top_page(), 9, "clicking Chapter 5 jumps to page 9");
    app.scene.frame(&gpu, Instant::now());
    assert_eq!(app.scene.pdf_rail_active_outline_page(), Some(9), "Chapter 5 row is marked active");
}

/// Case 6: Pages tab renders thumbnails in Pane::thumbs without evicting main cache
/// or requesting chars for off-screen thumbnail pages; clicking thumbnail 6 jumps to page 6.
#[test]
fn pages_tab_renders_thumbnails_without_evicting_main_cache_or_chars() {
    let Some((mut app, _dir, gpu)) = rail_app("thumbs", 2548.0, 1402.0, false) else { return };
    open_cover(&mut app, &gpu);
    let main_before = app.scene.pdf_kept();
    assert!(!main_before.is_empty(), "main pages rendered before switching to Pages tab");
    let chars_before = app.scene.pdf_chars_pages();

    named(&mut app, NamedKey::Tab);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Pages));
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.pdf_wait(), "pdf_wait lands thumbnails");
    app.scene.frame(&gpu, Instant::now());

    let thumbs = app.scene.pdf_thumbs_kept();
    assert!(!thumbs.is_empty(), "thumbnails landed in Pane::thumbs");
    for (p, _) in &main_before {
        assert!(app.scene.pdf_kept().iter().any(|(kp, _)| kp == p), "main page {p} not evicted by thumbnails");
    }
    assert_eq!(app.scene.pdf_chars_pages(), chars_before, "thumbnails never request chars for off-screen pages");

    // Scroll rail if needed to bring thumbnail 6 into view, then click it.
    let rail = app.scene.pdf_rail_rect().expect("rail rect");
    let s = app.scene.scale;
    for _ in 0..8 {
        if app.scene.pdf_rail_item_rects().iter().any(|(_, p)| *p == 6) {
            break;
        }
        app.scene.cover_wheel_at((rail.x + 40.0) * s, (rail.y + 120.0) * s, 3.0, false);
        app.scene.frame(&gpu, Instant::now());
    }
    let (thumb6_rect, _) = app.scene.pdf_rail_item_rects().into_iter().find(|(_, p)| *p == 6).expect("thumbnail 6 visible");
    click_logical(&mut app, thumb6_rect.mid().0, thumb6_rect.mid().1);
    // In 2-page spread, page 6 sits on row (5, 6) so top_page is 5; in 1-page, 6.
    let top = app.scene.pdf_top_page();
    assert!(top == 5 || top == 6, "clicking thumbnail 6 jumps to page 6's row (got {top})");

    // Switching back to Outline clears pending thumbnail asks while keeping cache.
    named(&mut app, NamedKey::Tab);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Outline));
    assert!(app.scene.pdf_thumbs_asked_empty(), "switching to Outline clears pending thumbnail requests");
}

/// Case 7: Highlight count badges ("3 hl") in both Outline and Pages rail on page 11.
#[test]
fn highlight_count_badges_appear_in_outline_and_pages_tabs() {
    let Some((mut app, _dir, gpu)) = rail_app("hl-badges", 2548.0, 1402.0, true) else { return };
    open_cover(&mut app, &gpu);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Outline));
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.test_drawn_with("3 hl").is_empty(), "Outline tab draws '3 hl' badge for page 11's chapter");

    named(&mut app, NamedKey::Tab);
    assert_eq!(app.scene.pdf_rail_tab(), Some(RailTab::Pages));
    let rail = app.scene.pdf_rail_rect().expect("rail rect");
    let s = app.scene.scale;
    for _ in 0..20 {
        app.scene.frame(&gpu, Instant::now());
        if !app.scene.test_drawn_with("3 hl").is_empty() {
            break;
        }
        app.scene.cover_wheel_at((rail.x + 40.0) * s, (rail.y + 120.0) * s, 4.0, false);
    }
    assert!(!app.scene.test_drawn_with("3 hl").is_empty(), "Pages tab draws '3 hl' badge on thumbnail 11");
}

/// Case 8: Independent rail wheel scroll & pointer hover (`pdf_cover_pointing`).
#[test]
fn independent_rail_wheel_scroll_and_pointer_hover() {
    let Some((mut app, _dir, gpu)) = rail_app("wheel-hover", 1440.0, 900.0, false) else { return };
    open_cover(&mut app, &gpu);
    let rail = app.scene.pdf_rail_rect().expect("rail rect");
    let desk = app.scene.pdf_desk_rect();
    let s = app.scene.scale;

    let pdf_before = app.scene.pdf_scroll_y();
    let rail_before = app.scene.pdf_rail_scroll();
    assert!(app.scene.cover_wheel_at((rail.x + 40.0) * s, (rail.y + 120.0) * s, 3.0, false));
    assert!(app.scene.pdf_rail_scroll() > rail_before, "wheel over rail scrolls rail");
    assert_eq!(app.scene.pdf_scroll_y(), pdf_before, "wheel over rail does not scroll PDF desk");

    let rail_after = app.scene.pdf_rail_scroll();
    assert!(app.scene.cover_wheel_at((desk.x + 80.0) * s, (desk.y + 120.0) * s, 3.0, false));
    assert!(app.scene.pdf_scroll_y() > pdf_before, "wheel over desk scrolls PDF desk");
    assert_eq!(app.scene.pdf_rail_scroll(), rail_after, "wheel over desk does not scroll rail");

    let (outline_tab, _) = app.scene.pdf_rail_tab_rects();
    let tab_r = outline_tab.expect("Outline tab rect");
    assert!(app.scene.pointing(tab_r.mid().0 * s, tab_r.mid().1 * s), "hand over rail tab");
    let first_item = app.scene.pdf_rail_item_rects().first().copied().expect("first outline item").0;
    assert!(app.scene.pointing(first_item.mid().0 * s, first_item.mid().1 * s), "hand over rail row");
    assert!(!app.scene.pointing((desk.x + 6.0) * s, (desk.y + 6.0) * s), "no hand over blank desk margin");
}

/// Case 9: Resize down to 560x480 hides rail keeping top page; resize back restores
/// it; graph reload keeps rail open and refreshes highlight counts.
#[test]
fn resize_hides_and_restores_rail_and_reload_updates_badges() {
    let Some((mut app, dir, gpu)) = rail_app("resize-reload", 2548.0, 1402.0, false) else { return };
    open_cover(&mut app, &gpu);
    assert!(app.scene.pdf_rail_open());
    typed(&mut app, "]");
    typed(&mut app, "]");
    let page = app.scene.pdf_top_page();
    assert_eq!(page, 5);

    app.scene.resize(560.0, 480.0, 1.0);
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.pdf_rail_open(), "narrow window hides rail");
    assert_eq!(app.scene.pdf_top_page(), page, "hiding rail on resize keeps top page");

    app.scene.resize(2548.0, 1402.0, 1.0);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.pdf_rail_open(), "widening restores rail when user did not hide it");
    assert_eq!(app.scene.pdf_top_page(), page, "restoring rail keeps top page");

    // Scroll rail in a shorter window, then resize taller: scroll clamps BEFORE
    // drawing so the first frame shows top items with no stale over-scroll.
    app.scene.resize(1440.0, 700.0, 1.0);
    app.scene.frame(&gpu, Instant::now());
    let rail = app.scene.pdf_rail_rect().expect("rail at 1440x700");
    let s = app.scene.scale;
    app.scene.cover_wheel_at((rail.x + 40.0) * s, (rail.y + 120.0) * s, 20.0, false);
    assert!(app.scene.pdf_rail_scroll() > 0.0, "rail scrolled in short window");
    app.scene.resize(2548.0, 1402.0, 1.0);
    app.scene.frame(&gpu, Instant::now());
    assert_eq!(app.scene.pdf_rail_scroll(), 0.0, "rail scroll clamped before draw on taller resize");
    assert!(
        app.scene.pdf_rail_item_rects().iter().any(|(_, p)| *p == 1),
        "first outline item visible on the very first frame after taller resize"
    );

    // Add highlights file on disk and reload -> rail stays open and shows "3 hl".
    let hl_dir = dir.join("highlights");
    std::fs::create_dir_all(&hl_dir).unwrap();
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::copy(
        repo.join("fixtures/pdf-library/highlights/harbour-book.pdf.md"),
        hl_dir.join("harbour-book.pdf.md"),
    )
    .unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.pdf_rail_open(), "reload keeps rail open");
    assert!(!app.scene.test_drawn_with("3 hl").is_empty(), "reload updates highlight count badges");
}

/// Contrast check across every built-in theme (4.5:1 text, 3:1 marks).
#[test]
fn the_rail_reads_in_every_palette() {
    let registry = crate::themes::Registry::built_in();
    let names: Vec<String> = registry.names().into_iter().map(String::from).collect();
    assert!(names.len() >= 4, "{names:?}");
    for name in names {
        let Some(Ok(t)) = registry.get(&name).map(|e| e.theme.clone()) else { continue };
        let list = crate::scene::rail_contrasts(&t);
        let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
        assert!(low.is_empty(), "{name}: {low:#?}");
    }
}
