//! Tests for step 10.2c-4 (PDF 11: `Ctrl+F` in-PDF find). Mounted from
//! `src/app/tests.rs` so keyboard, IME, page window, `Cover::Pdf`, and
//! `Scene::frame` quads go through the real App entry points.

use super::page_mode_tests::{ctrl, named, typed};
use super::pdf_select_tests::{at, drag, opened, said};
use super::*;
use crate::scene::SidePane;
use delve::pdf::fixture;

fn ctrl_shift(app: &mut App, c: &str) {
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    app.key_in(&Key::Character(c.into()), None);
    app.modifiers = ModifiersState::empty();
}

fn shift_named(app: &mut App, key: NamedKey) {
    app.modifiers = ModifiersState::SHIFT;
    app.key_in(&Key::Named(key), None);
    app.modifiers = ModifiersState::empty();
}

fn settle_pdf(app: &mut App, gpu: &Gpu) {
    for _ in 0..3 {
        app.scene.pdf_wait();
        app.scene.frame(gpu, Instant::now());
    }
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
}

fn open_long_book(name: &str, w: f32, h: f32) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pdf-find-{name}"), 2560.0, 1400.0);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    fixture::write_book(&files, "long.pdf", 24);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Long Book\nkind: work\nfile: long.pdf\nparents:\n  - topic\nchildren:\n  - kid\n---\nSome note text with harbour inside.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    let (rect, ..) = app.scene.test_chips().into_iter().find(|c| c.1 == "long.pdf").expect("long.pdf chip");
    let s = app.scene.scale;
    app.cursor = (rect.mid().0 * s, rect.mid().1 * s);
    app.mouse_down();
    app.mouse_up();
    settle_pdf(&mut app, &gpu);
    assert!(app.scene.side_pane_is_open(SidePane::Pdf), "PDF reader opened");
    if (w - 2560.0).abs() > 0.5 || (h - 1400.0).abs() > 0.5 {
        app.scene.resize(w, h, 1.0);
        settle_pdf(&mut app, &gpu);
    }
    Some((app, dir, gpu))
}

/// Case 2: scope and mutual exclusion (`App::key_in`).
#[test]
fn ctrl_f_scope_and_mutual_exclusion() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = app("pdf-find-scope-map", 2560.0, 1400.0);
    app.scene.frame(&gpu, Instant::now());
    // Plain map: Ctrl+F does not open PDF find.
    ctrl(&mut app, "f");
    assert!(!app.scene.pdf_finding(), "Ctrl+F on plain map does not open PDF find");

    // Open PDF side pane: Ctrl+F opens PDF find; Esc closes it leaving PDF open.
    let Some((mut app, _dir, _gpu)) = opened("scope") else { return };
    ctrl(&mut app, "f");
    assert!(app.scene.pdf_finding(), "Ctrl+F opens PDF find in SidePane::Pdf");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_finding(), "Esc closes PDF find");
    assert!(app.scene.side_pane_is_open(SidePane::Pdf), "Esc leaves PDF reader open");

    // Guide covering SidePane::Pdf: Ctrl+F does not open PDF find.
    named(&mut app, NamedKey::F1);
    assert!(app.scene.side_pane_is_open(SidePane::Guide), "F1 opens Guide");
    ctrl(&mut app, "f");
    assert!(!app.scene.pdf_finding(), "Ctrl+F does not open PDF find while Guide covers it");
    named(&mut app, NamedKey::Escape);

    // Ctrl+Shift+F still opens Files pane, never PDF find.
    ctrl_shift(&mut app, "f");
    assert!(!app.scene.pdf_finding(), "Ctrl+Shift+F must not open PDF find");
    assert!(app.scene.side_pane_is_open(SidePane::Files), "Ctrl+Shift+F opens Files pane");
    named(&mut app, NamedKey::Escape);

    // During Ctrl+E writing, Ctrl+F opens in-note find and never PDF find.
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some(), "Ctrl+E opens note editor");
    ctrl(&mut app, "f");
    assert!(app.scene.edit_find_open(), "Ctrl+F during Ctrl+E opens in-note find");
    assert!(!app.scene.pdf_finding(), "Ctrl+F during Ctrl+E never opens PDF find");
}

/// Case 3: typing, IME dictation, pre-fill & key isolation (`App::key_in`).
#[test]
fn typing_ime_prefill_and_key_isolation() {
    let Some((mut app, _dir, gpu)) = opened("typing-ime") else { return };
    // Create a highlight first so we can check Ctrl+Z does not undo it while find is open.
    let (a, b) = (at(&app, "keepers", 0), at(&app, "quiet", 4));
    drag(&mut app, a, b);
    typed(&mut app, "h");
    app.scene.frame(&gpu, Instant::now());
    let hl_path = delve::highlights::path(&app.scene.dir, "book.pdf");
    let hl_before = std::fs::read_to_string(&hl_path).expect("highlight saved");

    ctrl(&mut app, "f");
    assert!(app.scene.pdf_finding());
    assert!(app.scene.side_pane_wants_ime(), "find bar wants IME");

    let before_said = said(&app);
    let before_zoom = app.scene.pdf_zoom();
    let before_page = app.scene.pdf_top_page();
    for ch in ["l", "t", "=", "g", "h", "v", "2"] {
        typed(&mut app, ch);
    }
    named(&mut app, NamedKey::Backspace);
    assert_eq!(app.scene.pdf_find_query().as_deref(), Some("lt=ghv"));
    assert_eq!(said(&app), before_said, "hotkeys did not trigger map/reader messages");
    assert_eq!(app.scene.pdf_zoom(), before_zoom, "typing '=' did not zoom");
    assert_eq!(app.scene.pdf_top_page(), before_page, "typing did not jump page");
    assert!(!app.scene.cover_has_pdf(), "typing 'v' did not open Cover::Pdf");

    // Ctrl+Z while find bar is open must NOT undo the highlight underneath.
    ctrl(&mut app, "z");
    assert!(app.scene.pdf_finding(), "Ctrl+Z keeps find bar open");
    assert_eq!(std::fs::read_to_string(&hl_path).unwrap(), hl_before, "Ctrl+Z did not undo highlight");

    // Ctrl+F while already open selects all text so IME/typing replaces it.
    ctrl(&mut app, "f");
    app.ime_commit("harbour");
    assert_eq!(app.scene.pdf_find_query().as_deref(), Some("harbour"));
    assert_eq!(said(&app), before_said, "IME commit kept said_text calm");

    // Close find, select "keepers", press Ctrl+F -> pre-fills and starts searching.
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_finding());
    let (a, b) = (at(&app, "keepers", 0), at(&app, "keepers", 6));
    drag(&mut app, a, b);
    ctrl(&mut app, "f");
    assert!(app.scene.pdf_finding());
    assert_eq!(app.scene.pdf_find_query().as_deref(), Some("keepers"));
    settle_pdf(&mut app, &gpu);
    assert!(app.scene.pdf_find_hits_count() >= 1, "pre-filled selection searched automatically");
}

/// Case 4: worker search, stepping, wrapping, zoom pan, miss, and page window.
#[test]
fn worker_search_stepping_wrapping_zoom_pan_and_page_window() {
    let Some((mut app, _dir, gpu)) = open_long_book("worker", 2560.0, 1400.0) else { return };
    // Start on page 5 via G.
    typed(&mut app, "g");
    app.ime_commit("5");
    named(&mut app, NamedKey::Enter);
    settle_pdf(&mut app, &gpu);
    let start_page = app.scene.pdf_top_page();
    assert!(start_page >= 5, "started on page >= 5, got {start_page}");

    // Search "harbour" across 24 pages.
    ctrl(&mut app, "f");
    app.ime_commit("harbour");
    settle_pdf(&mut app, &gpu);
    let total = app.scene.pdf_find_hits_count();
    assert!(total > 5, "expected multiple hits for 'harbour' in 24-page book, got {total}");
    let first_active = app.scene.pdf_find_active().expect("active hit selected");
    let first_page = app.scene.pdf_find_hit_page(first_active).expect("hit page");
    assert!(first_page >= start_page, "auto-jumped to first hit >= start_page ({first_page} vs {start_page})");
    assert!(app.scene.drew(&format!("{} / {}", first_active + 1, total)), "counter badge drawn");

    // Step forward wrapping N -> 1.
    for step in 1..=total {
        named(&mut app, NamedKey::Enter);
        let expected = (first_active + step) % total;
        assert_eq!(app.scene.pdf_find_active(), Some(expected), "Enter step {step} wrapped cleanly");
    }

    // Step backward wrapping 1 -> N.
    shift_named(&mut app, NamedKey::Enter);
    let expected_prev = (first_active + total - 1) % total;
    assert_eq!(app.scene.pdf_find_active(), Some(expected_prev), "Shift+Enter stepped backward");

    // At 200% zoom, panning away horizontally and stepping brings hit back in view.
    named(&mut app, NamedKey::Escape);
    for _ in 0..3 {
        typed(&mut app, "=");
    }
    assert_eq!(app.scene.pdf_zoom(), 200);
    app.scene.frame(&gpu, Instant::now());
    let max_across = app.scene.pdf_across_max();
    assert!(max_across > 20.0, "200% zoom has horizontal scroll range");
    ctrl(&mut app, "f");
    app.ime_commit("harbour");
    settle_pdf(&mut app, &gpu);
    // Pan all the way right, then step to a left-aligned hit so horizontal pan must adjust.
    app.scene.pdf_across_by(f32::MAX);
    let panned_right = app.scene.pdf_across();
    assert!(panned_right > 10.0);
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.pdf_across() < panned_right, "stepping at 200% panned horizontally toward hit");

    // Miss query -> "No matches".
    ctrl(&mut app, "f");
    app.ime_commit("zeppelin");
    settle_pdf(&mut app, &gpu);
    assert_eq!(app.scene.pdf_find_hits_count(), 0);
    assert!(app.scene.drew("No matches"), "miss draws 'No matches'");

    // Search again and pop out to page window (Ctrl+Shift+P): find stays open and works.
    ctrl(&mut app, "f");
    app.ime_commit("harbour");
    settle_pdf(&mut app, &gpu);
    let before_active = app.scene.pdf_find_active().unwrap();
    ctrl_shift(&mut app, "p");
    app.scene.open_page_window(720.0, 1280.0, 1.0);
    assert!(app.scene.pdf_finding(), "find bar stays open in page window");
    app.scene.page_frame(&gpu, Instant::now());
    named(&mut app, NamedKey::Enter);
    assert_ne!(app.scene.pdf_find_active(), Some(before_active), "Enter still steps in page window");
}

/// Case 5: cancellation, stale generation safety, and skipped unreadable pages.
#[test]
fn cancellation_stale_generation_and_skipped_pages() {
    let Some((mut app, _dir, gpu)) = opened("stale-gen") else { return };
    ctrl(&mut app, "f");
    app.ime_commit("harbour");
    let gen1 = app.scene.pdf_find_gen();
    settle_pdf(&mut app, &gpu);
    assert!(gen1 > 0);

    ctrl(&mut app, "f");
    app.ime_commit("lantern");
    let gen2 = app.scene.pdf_find_gen();
    assert!(gen2 > gen1, "new query increments gen");
    settle_pdf(&mut app, &gpu);
    let lantern_hits = app.scene.pdf_find_hits_count();
    assert!(lantern_hits >= 1);

    // Stale chunk from gen1 must be ignored.
    app.scene.pdf_inject_find_chunk(gen1, vec![(1, vec![[10.0, 10.0, 50.0, 20.0]])], true, vec![1]);
    assert_eq!(app.scene.pdf_find_hits_count(), lantern_hits, "stale gen chunk ignored");

    // Esc closes and bumps gen; stale chunk from gen2 must not reopen find.
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_finding());
    app.scene.pdf_inject_find_chunk(gen2, vec![(1, vec![[10.0, 10.0, 50.0, 20.0]])], true, vec![]);
    assert!(!app.scene.pdf_finding(), "stale chunk after Esc does not reopen find");

    // Skipped unreadable page reports in Just changed without losing hits from other pages.
    ctrl(&mut app, "f");
    app.ime_commit("lantern");
    let gen3 = app.scene.pdf_find_gen();
    settle_pdf(&mut app, &gpu);
    let kept = app.scene.pdf_find_hits_count();
    app.scene.pdf_inject_find_chunk(gen3, vec![], true, vec![3]);
    assert_eq!(said(&app), "Skipped 1 unreadable page while searching");
    assert_eq!(app.scene.pdf_find_hits_count(), kept, "other pages' hits preserved");
}

/// Case 6: `Cover::Pdf` (`V`) integration, spread matches, and `Esc` order.
#[test]
fn cover_pdf_find_layout_spread_and_esc_order() {
    let Some((mut app, _dir, gpu)) = open_long_book("cover", 2560.0, 1400.0) else { return };
    typed(&mut app, "v");
    settle_pdf(&mut app, &gpu);
    assert!(app.scene.cover_has_pdf(), "V opens Cover::Pdf");

    ctrl(&mut app, "f");
    assert!(app.scene.pdf_finding(), "Ctrl+F opens find in Cover::Pdf");
    assert!(app.scene.cover_wants_ime(), "Cover::Pdf wants IME while find is open");

    app.ime_commit("harbour");
    settle_pdf(&mut app, &gpu);

    let bar = app.scene.pdf_find_bar_rect().expect("find bar rect in Cover::Pdf");
    if let Some(rail) = app.scene.pdf_rail_rect() {
        assert!(bar.x >= rail.right() - 0.5, "find bar does not overlap left rail: bar={bar:?}, rail={rail:?}");
    }
    let col = app.scene.pdf_column().expect("pdf column in Cover::Pdf");
    assert!(col.y >= bar.bottom() - 0.5, "pdf_column shifted below find bar: col={col:?}, bar={bar:?}");
    assert!(app.scene.pdf_find_hits_count() > 2, "matches found in Cover::Pdf");

    named(&mut app, NamedKey::Enter);
    let page_after_step = app.scene.pdf_top_page();
    assert!(page_after_step >= 1);

    // 1st Esc closes find bar and stays on matched page in Cover::Pdf.
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_finding(), "1st Esc closes find bar");
    assert!(app.scene.cover_has_pdf(), "1st Esc keeps Cover::Pdf open");
    assert_eq!(app.scene.pdf_top_page(), page_after_step, "1st Esc stays on matched page");

    // 2nd Esc closes Cover::Pdf.
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.cover_has_pdf(), "2nd Esc closes Cover::Pdf");
}

/// Case 7: layout across sizes (2560x1400, 1440x900, 560x480) and contrasts across themes.
#[test]
fn layout_across_sizes_and_theme_contrasts() {
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        let Some((mut app, _dir, gpu)) = open_long_book(&format!("size-{w:.0}x{h:.0}"), w, h) else { return };
        ctrl(&mut app, "f");
        app.ime_commit("harbour");
        settle_pdf(&mut app, &gpu);
        let rect = app.scene.pdf_rect().expect("pdf_rect");
        let bar = app.scene.pdf_find_bar_rect().expect("find bar rect");
        let col = app.scene.pdf_column().expect("pdf_column");
        assert!(bar.x >= rect.x - 0.5 && bar.right() <= rect.right() + 0.5, "{w}x{h}: bar inside pdf_rect horizontally");
        assert!(bar.y >= rect.y - 0.5 && bar.bottom() <= col.y + 0.5, "{w}x{h}: bar sits above pdf_column without clipping page 1");
    }

    let registry = crate::themes::Registry::built_in();
    for name in registry.names() {
        let Some(Ok(t)) = registry.get(name).map(|e| e.theme.clone()) else { continue };
        let list = crate::scene::pdf_contrasts(&t);
        assert!(list.iter().any(|(what, _, _)| what.contains("find bar")), "contrasts must cover find bar in {name}");
        assert!(list.iter().any(|(what, _, _)| what.contains("find match")), "contrasts must cover find match in {name}");
        for (what, ratio, need) in list {
            assert!(ratio >= need, "{name}: {what} is {ratio:.2}:1 (needs {need:.1}:1)");
        }
    }
}

/// Review fix 1: `Ctrl+F` closes an open `G`, `N`, or `E` box and opens find in
/// both side pane and `Cover::Pdf`.
#[test]
fn ctrl_f_closes_goto_note_and_extract_boxes_in_side_pane_and_cover() {
    use super::pdf_select_tests::{at, drag, opened};
    let Some((mut app, _dir, gpu)) = opened("ctrl-f-boxes") else { return };
    let (a, b) = (at(&app, "keepers", 0), at(&app, "quiet", 4));
    drag(&mut app, a, b);
    typed(&mut app, "h");
    app.scene.frame(&gpu, Instant::now());

    for in_cover in [false, true] {
        if in_cover && !app.scene.cover_has_pdf() {
            typed(&mut app, "v");
            settle_pdf(&mut app, &gpu);
            assert!(app.scene.cover_has_pdf());
        }
        // Over G box
        typed(&mut app, "g");
        assert!(app.scene.pdf_going_to(), "in_cover={in_cover}: G opened");
        ctrl(&mut app, "f");
        assert!(!app.scene.pdf_going_to(), "in_cover={in_cover}: Ctrl+F closed G");
        assert!(app.scene.pdf_finding(), "in_cover={in_cover}: Ctrl+F opened find over G");
        named(&mut app, NamedKey::Escape);
        assert!(!app.scene.pdf_finding());

        // Click highlight to select it, then test Ctrl+F over N and E.
        let pt = at(&app, "watch", 2);
        app.cursor = pt;
        app.scene.point_at(pt.0, pt.1);
        app.mouse_down();
        app.mouse_up();
        assert!(app.scene.pdf_picked_highlight().is_some(), "in_cover={in_cover}: highlight picked");

        // Over N box
        typed(&mut app, "n");
        assert!(app.scene.pdf_editing_note(), "in_cover={in_cover}: N opened");
        ctrl(&mut app, "f");
        assert!(!app.scene.pdf_editing_note(), "in_cover={in_cover}: Ctrl+F closed N");
        assert!(app.scene.pdf_finding(), "in_cover={in_cover}: Ctrl+F opened find over N");
        named(&mut app, NamedKey::Escape);

        // Over E box
        typed(&mut app, "e");
        assert!(app.scene.pdf_extracting(), "in_cover={in_cover}: E opened");
        ctrl(&mut app, "f");
        assert!(!app.scene.pdf_extracting(), "in_cover={in_cover}: Ctrl+F closed E");
        assert!(app.scene.pdf_finding(), "in_cover={in_cover}: Ctrl+F opened find over E");
        named(&mut app, NamedKey::Escape);
    }
}

/// Review fix 2: stepping between chunks sets `jumped` (preventing a later
/// chunk from overwriting the user's pick) and `Shift+Enter` with `active == None`
/// picks the last available hit.
#[test]
fn stepping_between_chunks_locks_jumped_and_shift_enter_wraps_to_last() {
    let Some((mut app, _dir, gpu)) = open_long_book("step-chunks", 2560.0, 1400.0) else { return };
    // Go to page 10 so start_page == 10.
    typed(&mut app, "g");
    app.ime_commit("10");
    named(&mut app, NamedKey::Enter);
    settle_pdf(&mut app, &gpu);
    assert!(app.scene.pdf_top_page() >= 10);

    // Open find (empty query -> no worker hits) and inject chunk 1 before start_page.
    ctrl(&mut app, "f");
    let gen = app.scene.pdf_find_gen();
    app.scene.pdf_inject_find_chunk(
        gen,
        vec![(1, vec![[50.0, 100.0, 120.0, 115.0]]), (2, vec![[50.0, 100.0, 120.0, 115.0]])],
        false,
        vec![],
    );
    assert_eq!(app.scene.pdf_find_active(), None, "no hit >= start_page yet");

    // Shift+Enter with active == None picks the last hit (index 1, page 2).
    shift_named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.pdf_find_active(), Some(1), "Shift+Enter picks last hit when active is None");

    // Later chunk containing a hit on start_page must NOT hijack active.
    app.scene.pdf_inject_find_chunk(gen, vec![(14, vec![[50.0, 100.0, 120.0, 115.0]])], true, vec![]);
    assert_eq!(app.scene.pdf_find_active(), Some(1), "later chunk must not overwrite stepped hit");
}

/// Review fix 3: jumping to a citation on the same open PDF closes the find bar
/// and cancels any in-flight search.
#[test]
fn cite_jump_on_same_pdf_closes_open_find_bar_and_cancels_search() {
    let Some((mut app, _dir, gpu)) = open_long_book("cite-closes-find", 2560.0, 1400.0) else { return };
    typed(&mut app, "v");
    settle_pdf(&mut app, &gpu);
    ctrl(&mut app, "f");
    app.ime_commit("harbour");
    settle_pdf(&mut app, &gpu);
    assert!(app.scene.pdf_finding());
    let gen_before = app.scene.pdf_find_gen();

    let cite = crate::scene::PdfCite { pdf: "long.pdf".into(), page: Some(7), label: None, quote: None };
    assert!(app.scene.open_pdf_at(&cite));
    assert!(!app.scene.pdf_finding(), "cite jump on same PDF must close find bar");
    assert!(app.scene.pdf_find_gen() > gen_before, "cite jump must bump find gen to cancel in-flight search");
    assert_eq!(app.scene.pdf_top_page(), 7, "jumped to cited page 7");

    // Stale chunk from before the jump must not reopen find or move away.
    app.scene.pdf_inject_find_chunk(gen_before, vec![(1, vec![[10.0, 10.0, 50.0, 20.0]])], true, vec![]);
    assert!(!app.scene.pdf_finding());
    assert_eq!(app.scene.pdf_top_page(), 7);
}

/// Review note fix: opening F1 Guide over a PDF with Ctrl+F open blocks IME
/// commits from leaking into the hidden find bar.
#[test]
fn guide_over_pdf_blocks_ime_to_hidden_find_box() {
    let Some((mut app, _dir, _gpu)) = open_long_book("guide-ime", 2560.0, 1400.0) else { return };
    ctrl(&mut app, "f");
    assert!(app.scene.pdf_finding());
    assert!(app.scene.side_pane_wants_ime());

    named(&mut app, NamedKey::F1);
    assert!(app.scene.side_pane_is_open(scene::SidePane::Guide));
    assert!(!app.scene.side_pane_wants_ime(), "hidden PDF find box must not want IME under Guide");
    app.ime_commit("leaked");
    assert_eq!(app.scene.pdf_find_query().as_deref(), Some(""), "IME commit must not leak into hidden find box");
}
