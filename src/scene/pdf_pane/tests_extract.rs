//! Tests for step 10.2e-4a (PDF 9: `E` Extract to Claim from a selected
//! highlight). Mounted from `src/app/tests.rs` so keyboard, mouse, IME,
//! and `Scene::frame` quads go through the real App entry points.

use super::page_mode_tests::{ctrl, named, typed};
use super::pdf_select_tests::{at, drag, opened, said};
use super::*;
use crate::scene::SidePane;

fn highlights_text(app: &App) -> Option<String> {
    std::fs::read_to_string(delve::highlights::path(&app.scene.dir, "book.pdf")).ok()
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

fn open_cover(app: &mut App, gpu: &Gpu) {
    typed(app, "v");
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
}

/// Case 3: E composer, IME dictation, create & Ctrl+Z undo in both side-pane
/// reader and Cover::Pdf.
#[test]
fn e_composer_ime_create_and_undo_in_side_pane_and_cover() {
    let Some((mut app, _dir, gpu)) = opened("extract-ime") else { return };
    highlight_words(&mut app, "keepers", "quiet");
    app.scene.frame(&gpu, Instant::now());

    // No highlight selected: E says calm message and opens no box.
    typed(&mut app, "e");
    assert!(!app.scene.pdf_extracting());
    assert_eq!(said(&app), "Click a highlight first to extract a claim");

    // Select highlight and press E -> opens composer, wants IME, suggested title selected.
    click_word(&mut app, "watch", 2);
    typed(&mut app, "e");
    assert!(app.scene.pdf_extracting());
    assert!(app.scene.side_pane_wants_ime(), "side pane wants IME while extract composer open");

    // Map hotkeys while composer is open must not trigger refused_cap.
    let before_said = said(&app);
    for ch in ["l", "t", "="] {
        typed(&mut app, ch);
    }
    assert_eq!(said(&app), before_said, "map hotkeys did not fire refused_cap");

    // Reopen cleanly so suggested title is selected, then dictate via pdf_ime -> replaces selection.
    named(&mut app, NamedKey::Escape);
    typed(&mut app, "e");
    assert!(app.scene.pdf_extracting());
    assert!(app.scene.pdf_ime("Harbour fees rose in 1922"));

    // Ctrl+Z while typing does not undo the highlight underneath.
    let hl_before = highlights_text(&app);
    ctrl(&mut app, "z");
    assert_eq!(highlights_text(&app), hl_before, "Ctrl+Z while typing did not undo highlight");
    assert!(app.scene.pdf_extracting(), "composer stays open on Ctrl+Z");

    // Enter creates draft claim page, records `  claim: ...`, closes composer, keeps highlight selected.
    named(&mut app, NamedKey::Enter);
    assert!(!app.scene.pdf_extracting());
    assert!(app.scene.pdf_picked_highlight().is_some(), "highlight stays selected after extract");
    let claim_id = "harbour-fees-rose-in-1922";
    let claim_path = app.scene.dir.join("pages").join(format!("{claim_id}.md"));
    assert!(claim_path.exists(), "claim page created: {}", said(&app));
    let saved = highlights_text(&app).unwrap_or_default();
    assert!(saved.contains(&format!("  claim: {claim_id}\n")), "{saved:?}");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("Claim: Harbour fees rose in 1922"), "strip shows linked claim title");

    // Deselect -> claim cue dot is drawn on the page.
    named(&mut app, NamedKey::Escape);
    assert_eq!(app.scene.pdf_picked_highlight(), None);
    let quads = app.scene.frame(&gpu, Instant::now());
    let dot_count = quads
        .iter()
        .filter(|q| q.picture.is_none() && q.segment.is_none() && (q.rect[2] - q.rect[3]).abs() < 0.5 && q.rect[2] >= 2.0 && q.rect[2] <= 8.0)
        .count();
    assert!(dot_count >= 1, "extracted highlight draws claim cue dot when deselected");

    // Ctrl+Z deletes claim page and removes `  claim: ...` in one undo step.
    ctrl(&mut app, "z");
    assert!(!claim_path.exists(), "Ctrl+Z deleted claim page");
    assert!(!highlights_text(&app).unwrap_or_default().contains("claim:"), "Ctrl+Z removed claim line");

    // Same flow in Cover::Pdf.
    open_cover(&mut app, &gpu);
    click_word(&mut app, "watch", 2);
    typed(&mut app, "e");
    assert!(app.scene.pdf_extracting());
    assert!(app.scene.cover_wants_ime(), "cover wants IME while extract composer open");
    assert!(app.scene.pdf_ime("Cover extracted claim"));
    named(&mut app, NamedKey::Enter);
    assert!(!app.scene.pdf_extracting());
    assert!(app.scene.dir.join("pages/cover-extracted-claim.md").exists());
    assert!(highlights_text(&app).unwrap_or_default().contains("  claim: cover-extracted-claim\n"));
    ctrl(&mut app, "z");
    assert!(!app.scene.dir.join("pages/cover-extracted-claim.md").exists());
    assert!(!highlights_text(&app).unwrap_or_default().contains("claim:"));
}

/// Case 4: E on an already-extracted highlight jumps to the claim in both
/// side-pane reader and Cover::Pdf without opening the composer or duplicating.
#[test]
fn e_on_extracted_highlight_jumps_to_claim() {
    let Some((mut app, _dir, gpu)) = opened("extract-jump") else { return };
    highlight_words(&mut app, "keepers", "quiet");
    app.scene.frame(&gpu, Instant::now());

    click_word(&mut app, "watch", 2);
    typed(&mut app, "e");
    assert!(app.scene.pdf_ime("Jump target claim"));
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.graph.get("jump-target-claim").map(|t| t.title.as_str()), Some("Jump target claim"));

    // Press E again in side pane -> jumps scene.focus to claim, does not open composer.
    let pages_before = std::fs::read_dir(app.scene.dir.join("pages")).unwrap().count();
    typed(&mut app, "e");
    assert!(!app.scene.pdf_extracting(), "composer did not open for existing claim");
    assert_eq!(app.scene.focus, "jump-target-claim");
    assert_eq!(std::fs::read_dir(app.scene.dir.join("pages")).unwrap().count(), pages_before);

    // Move focus back to the work page and test in Cover::Pdf.
    let work_id = app.scene.graph.thoughts.values().find(|t| t.file.trim() == "book.pdf").unwrap().id.clone();
    app.scene.go(&work_id, Instant::now(), false);
    open_cover(&mut app, &gpu);
    click_word(&mut app, "watch", 2);
    typed(&mut app, "e");
    assert!(!app.scene.pdf_extracting());
    assert_eq!(app.scene.focus, "jump-target-claim");
    assert!(said(&app).contains("Opened claim \"Jump target claim\""), "{}", said(&app));
}

/// Case 5: Esc precedence (E composer -> highlight selection -> close reader/cover)
/// and stale-file guard on Enter.
#[test]
fn esc_precedence_and_stale_file_guard() {
    let Some((mut app, _dir, gpu)) = opened("extract-esc") else { return };
    highlight_words(&mut app, "keepers", "quiet");
    app.scene.frame(&gpu, Instant::now());

    // Side pane Esc order.
    click_word(&mut app, "watch", 2);
    typed(&mut app, "e");
    assert!(app.scene.pdf_extracting());

    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_extracting(), "1st Esc closes extract composer");
    assert!(app.scene.pdf_picked_highlight().is_some(), "highlight stays selected");
    assert!(app.scene.side_pane_is_open(SidePane::Pdf));

    named(&mut app, NamedKey::Escape);
    assert_eq!(app.scene.pdf_picked_highlight(), None, "2nd Esc clears highlight selection");
    assert!(app.scene.side_pane_is_open(SidePane::Pdf));

    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.side_pane_is_open(SidePane::Pdf), "3rd Esc closes reader");

    // Cover::Pdf Esc order.
    open_cover(&mut app, &gpu);
    click_word(&mut app, "watch", 2);
    typed(&mut app, "e");
    assert!(app.scene.pdf_extracting());
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.pdf_extracting());
    assert!(app.scene.pdf_picked_highlight().is_some());
    assert!(app.scene.cover_has_pdf());
    named(&mut app, NamedKey::Escape);
    assert_eq!(app.scene.pdf_picked_highlight(), None);
    assert!(app.scene.cover_has_pdf());
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.cover_has_pdf());

    // Stale-file guard: externally modify highlights/book.pdf.md before pressing Enter.
    open_cover(&mut app, &gpu);
    click_word(&mut app, "watch", 2);
    typed(&mut app, "e");
    assert!(app.scene.pdf_ime("Stale guard claim"));
    let hl_path = delve::highlights::path(&app.scene.dir, "book.pdf");
    let modified = "# Highlights: book.pdf\n\n- p. 1 (2): completely different quote\n";
    std::fs::write(&hl_path, modified).unwrap();
    named(&mut app, NamedKey::Enter);
    assert!(!app.scene.dir.join("pages/stale-guard-claim.md").exists(), "stale file refused safely");
    assert_eq!(std::fs::read_to_string(&hl_path).unwrap(), modified);
}

/// Case 6: 180-char quote + 120-char claim title + 180-char margin note stay
/// strictly inside the docked strip rect without overflowing col at 560x480 and 2548x1402.
#[test]
fn long_title_quote_and_note_stay_inside_strip_at_narrow_and_wide() {
    let long_title = "Very long extracted claim title about harbour fees and municipal shipping records ".repeat(2);
    assert!(long_title.len() >= 120);
    let long_note = "A detailed margin note referencing primary ledger volumes ".repeat(4);
    assert!(long_note.len() >= 180);

    for (w, h) in [(560.0_f32, 480.0_f32), (2548.0_f32, 1402.0_f32)] {
        let Some((mut app, _dir, gpu)) = opened(&format!("extract-strip-{w:.0}")) else { return };
        app.scene.resize(w, h, 1.0);
        app.scene.frame(&gpu, Instant::now());
        app.scene.pdf_wait();
        app.scene.frame(&gpu, Instant::now());

        highlight_words(&mut app, "Lantern", "hidden.");
        delve::highlights::set_note(&app.scene.dir, "book.pdf", 3, &long_note).unwrap();
        let g = delve::graph::load(&app.scene.dir);
        let _ = delve::write::extract_claim(&app.scene.dir, &g, "book.pdf", 3, &long_title, None).unwrap();
        app.scene.reload();
        app.scene.frame(&gpu, Instant::now());

        click_word(&mut app, "watch", 2);
        assert!(app.scene.pdf_picked_highlight().is_some(), "selected at {w}x{h}");
        let col = app.scene.pdf_col_rect().expect("pdf column");
        let quads = app.scene.frame(&gpu, Instant::now());
        let s = app.scene.scale;
        let strip_top = (col.bottom() - 100.0) * s;
        let in_strip: Vec<_> = quads
            .iter()
            .filter(|q| q.rect[1] >= strip_top && q.rect[1] < col.bottom() * s - 0.5 && q.rect[0] >= col.x * s - 1.0 && q.rect[0] < col.right() * s - 0.5)
            .collect();
        assert!(!in_strip.is_empty(), "strip quads drawn at {w}x{h}");
        for q in in_strip {
            assert!(q.rect[0] >= col.x * s - 1.0, "quad left inside col at {w}x{h}: {:?}", q.rect);
            assert!(q.rect[0] + q.rect[2] <= col.right() * s + 1.0, "quad right inside col at {w}x{h}: {:?}", q.rect);
            assert!(q.rect[1] + q.rect[3] <= col.bottom() * s + 1.0, "quad bottom inside col at {w}x{h}: {:?}", q.rect);
        }
    }
}

/// Case 7: all new extract/claim-dot colour pairs pass 4.5:1 / 3.0:1 in
/// draw::contrasts across every built-in theme.
#[test]
fn extract_and_claim_dot_contrasts_pass_every_theme() {
    let registry = crate::themes::Registry::built_in();
    for name in registry.names() {
        let Some(Ok(t)) = registry.get(name).map(|e| e.theme.clone()) else { continue };
        let list = crate::scene::pdf_contrasts(&t);
        assert!(list.iter().any(|(what, _, _)| what.contains("claim dot")), "contrasts must cover claim dot in {name}");
        assert!(list.iter().any(|(what, _, _)| what.contains("highlight strip claim")), "contrasts must cover strip claim line in {name}");
        for (what, ratio, need) in list {
            assert!(ratio >= need, "{name}: {what} is {ratio:.2}:1 (needs {need:.1}:1)");
        }
    }
}
