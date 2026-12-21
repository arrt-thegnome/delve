//! Tests for step 10.2e-4b (PDF 10: bidirectional citation jump back from a
//! claim's source line to its PDF page and highlight). Mounted from
//! `src/app/tests.rs` so mouse clicks, keyboard Tab/arrows/Enter, and
//! `Scene::frame` quads go through the real App entry points.

use super::page_mode_tests::{named, typed};
use super::pdf_select_tests::said;
use super::*;
use crate::scene::{parse_cite_page, resolve_cites, PdfCite, SidePane};
use delve::pdf::fixture;

fn click(app: &mut App, pt: (f32, f32)) {
    app.cursor = pt;
    app.scene.point_at(pt.0, pt.1);
    app.mouse_down();
    app.mouse_up();
}

fn click_rect(app: &mut App, r: crate::plex::Rect) {
    let s = app.scene.scale;
    click(app, (r.mid().0 * s, r.mid().1 * s));
}

fn setup_book_library(name: &str) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pdf-cite-{name}"), 2560.0, 1400.0);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    fixture::write_book(&files, "book.pdf", 12);
    std::fs::write(
        dir.join("pages/book-work.md"),
        "---\ntitle: Harbour Book\nkind: work\nfile: book.pdf\nparents:\n  - topic\nchildren:\n  - extracted-claim\n  - manual-claim\n---\nA work page for book.pdf.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/extracted-claim.md"),
        "---\ntitle: Extracted Claim\nkind: claim\nparents:\n  - book-work\nsources:\n  - Harbour Book, p. 7\n---\nBody text.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/manual-claim.md"),
        "---\ntitle: Manual Claim\nkind: claim\nparents:\n  - book-work\nsources:\n  - Harbour Book, p. iv\n---\nBody text.\n",
    )
    .unwrap();
    let hl_dir = dir.join("highlights");
    std::fs::create_dir_all(&hl_dir).unwrap();
    std::fs::write(
        hl_dir.join("book.pdf.md"),
        "# Highlights: book.pdf\n\n- p. 7 (11): Chapter 7 . The lantern harbour\n  claim: extracted-claim\n",
    )
    .unwrap();
    app.scene.reload();
    Some((app, dir, gpu))
}

fn settle_pdf(app: &mut App, gpu: &Gpu) {
    for _ in 0..3 {
        app.scene.pdf_wait();
        app.scene.frame(gpu, Instant::now());
    }
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
}

/// Case 1: `parse_cite_page` and `resolve_cites` handle exact `  claim:`
/// entries and parent-work PDF fallbacks cleanly.
#[test]
fn parse_cite_page_and_resolve_cites() {
    assert_eq!(parse_cite_page("Harbour Book, p. 101"), Some("101".into()));
    assert_eq!(parse_cite_page("Harbour Book, p. iv"), Some("iv".into()));
    assert_eq!(parse_cite_page("See pp. 103-104 for details"), Some("103".into()));
    assert_eq!(parse_cite_page("See pp. 12–15, ch. 2"), Some("12".into()));
    assert_eq!(parse_cite_page("P. 7"), Some("7".into()));
    assert_eq!(parse_cite_page("top. 5"), None);
    assert_eq!(parse_cite_page("step. 2"), None);
    assert_eq!(parse_cite_page("p. ???"), None);
    assert_eq!(parse_cite_page("no page number here"), None);
    assert_eq!(parse_cite_page("Péter, History of X"), None);
    assert_eq!(parse_cite_page("O. P’s book, p. 42"), Some("42".into()));
    assert_eq!(parse_cite_page("p—see ch. 2"), None);

    let dir = delve::testdir::TestDir::new("delve-cite-resolve");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::create_dir_all(dir.join("highlights")).unwrap();
    std::fs::write(
        dir.join("pages/book-work.md"),
        "---\ntitle: Harbour Book\nkind: work\nfile: book.pdf\n---\nWork.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/extracted-claim.md"),
        "---\ntitle: Extracted Claim\nkind: claim\nparents:\n  - book-work\nsources:\n  - Other note\n  - Harbour Book, p. 7\n---\nText.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/manual-claim.md"),
        "---\ntitle: Manual Claim\nkind: claim\nparents:\n  - book-work\nsources:\n  - Harbour Book, p. iv\n  - Unrelated web note\n---\nText.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("highlights/book.pdf.md"),
        "# Highlights: book.pdf\n\n- p. 7 (11): Chapter 7 . The lantern harbour\n  claim: extracted-claim\n",
    )
    .unwrap();

    let graph = delve::graph::load(&dir);
    let extracted = graph.get("extracted-claim").unwrap();
    let cites = resolve_cites(&dir, &graph, extracted);
    assert_eq!(cites.len(), 2);
    assert_eq!(cites[0], None);
    assert_eq!(
        cites[1],
        Some(PdfCite {
            pdf: "book.pdf".into(),
            page: Some(11),
            label: Some("7".into()),
            quote: Some("Chapter 7 . The lantern harbour".into()),
        })
    );
    assert_eq!(cites[1].as_ref().unwrap().display_label(), "p. 7");

    let manual = graph.get("manual-claim").unwrap();
    let manual_cites = resolve_cites(&dir, &graph, manual);
    assert_eq!(manual_cites.len(), 2);
    assert_eq!(
        manual_cites[0],
        Some(PdfCite {
            pdf: "book.pdf".into(),
            page: None,
            label: Some("iv".into()),
            quote: None,
        })
    );
    assert_eq!(manual_cites[0].as_ref().unwrap().display_label(), "p. iv");
    assert_eq!(manual_cites[1], None);
}

/// Case 2: Reading Pane renders clickable `↗ p. LABEL` link without modifying
/// `.md`, while preserving `Target::Source(1)` for tick-lighting.
#[test]
fn reading_pane_renders_pdf_cite_link_without_modifying_md() {
    let Some((mut app, dir, gpu)) = setup_book_library("render-link") else { return };
    let extracted_path = dir.join("pages/extracted-claim.md");
    let before_md = std::fs::read_to_string(&extracted_path).unwrap();

    app.scene.go("extracted-claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    let hits = app.scene.test_pdf_cite_hits();
    assert_eq!(hits.len(), 1, "expected one PdfCite hit on extracted-claim");
    assert_eq!(hits[0].1.pdf, "book.pdf");
    assert_eq!(hits[0].1.display_label(), "p. 7");
    assert_eq!(std::fs::read_to_string(&extracted_path).unwrap(), before_md, ".md file unchanged");

    // Hovering the link shows pointer cursor and tooltip.
    let s = app.scene.scale;
    let (hx, hy) = (hits[0].0.mid().0 * s, hits[0].0.mid().1 * s);
    assert!(app.scene.pointing(hx, hy), "pointer cursor over PdfCite link");
    app.scene.point_at(hx, hy);
    app.scene.frame(&gpu, Instant::now());
    assert_eq!(app.scene.test_tip().as_deref(), Some("Open book.pdf at p. 7"));

    // Source 1 row is still intact as a reading target before the PdfCite link.
    named(&mut app, NamedKey::Tab);
    assert!(app.scene.notes_have_keys());
    named(&mut app, NamedKey::ArrowRight);
    assert!(app.scene.notes_enter(Instant::now()));
    assert!(!app.scene.side_pane_is_open(SidePane::Pdf), "first target on source line is Target::Source(1), not PdfCite");

    // Hand-written claim citing p. iv also renders its PdfCite link.
    named(&mut app, NamedKey::Escape);
    app.scene.go("manual-claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    let manual_hits = app.scene.test_pdf_cite_hits();
    assert_eq!(manual_hits.len(), 1, "expected one PdfCite hit on manual-claim");
    assert_eq!(manual_hits[0].1.pdf, "book.pdf");
    assert_eq!(manual_hits[0].1.display_label(), "p. iv");
}

/// Case 3: Clicking `↗ p. 7` on an extracted claim opens `book.pdf` in the
/// side-pane reader, overrides a saved `pdf-places` position, lands on page 11
/// (`p. 7`), and selects the matching highlight.
#[test]
fn click_pdf_cite_opens_side_pane_overrides_place_and_picks_highlight() {
    let Some((mut app, _dir, gpu)) = setup_book_library("click-side") else { return };

    // First open and close book.pdf at page 1 so a kept place on page 1 exists.
    app.scene.go("book-work", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    let (chip_rect, ..) = app.scene.test_chips().into_iter().find(|c| c.1 == "book.pdf").expect("book.pdf chip");
    click_rect(&mut app, chip_rect);
    settle_pdf(&mut app, &gpu);
    assert_eq!(app.scene.pdf_top_page(), 1);
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.side_pane_is_open(SidePane::Pdf));

    // Focus extracted claim and click its `↗ p. 7` citation link.
    app.scene.go("extracted-claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    let hits = app.scene.test_pdf_cite_hits();
    assert_eq!(hits.len(), 1, "expected PdfCite hit");
    click_rect(&mut app, hits[0].0);
    settle_pdf(&mut app, &gpu);

    assert!(app.scene.side_pane_is_open(SidePane::Pdf), "side-pane PDF reader opened");
    assert_eq!(app.scene.pdf_top_page(), 11, "overrode saved page 1 to land on page 11 (p. 7)");
    assert_eq!(
        app.scene.pdf_picked_highlight(),
        Some((3, 11, "Chapter 7 . The lantern harbour".into())),
        "exact highlight selected"
    );
}

/// Case 4: Clicking `↗ p. iv` on a hand-written claim (no `  claim:` entry)
/// opens `book.pdf`, waits for `Done::Labels`, and lands on printed page `iv`
/// (1-based page 4).
#[test]
fn click_pdf_cite_by_printed_label_lands_on_page() {
    let Some((mut app, _dir, gpu)) = setup_book_library("click-label") else { return };

    app.scene.go("manual-claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    let hits = app.scene.test_pdf_cite_hits();
    assert_eq!(hits.len(), 1, "expected PdfCite hit on manual-claim");
    click_rect(&mut app, hits[0].0);
    settle_pdf(&mut app, &gpu);

    assert!(app.scene.side_pane_is_open(SidePane::Pdf), "side-pane PDF reader opened");
    assert_eq!(app.scene.pdf_top_page(), 4, "landed on printed page iv (1-based page 4)");
    assert_eq!(app.scene.pdf_picked_highlight(), None);
}

/// Case 5: With `Cover::Pdf` already open on `book.pdf` at page 1, focusing
/// an extracted claim in the right side panel and clicking its `↗ p. 7` link
/// jumps the open `Cover::Pdf` spread straight to page 11 and selects the
/// highlight without closing `Cover::Pdf`.
#[test]
fn cover_pdf_right_side_panel_cite_jump_keeps_cover_and_picks_highlight() {
    let Some((mut app, _dir, gpu)) = setup_book_library("cover-jump") else { return };

    app.scene.go("book-work", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    let (chip_rect, ..) = app.scene.test_chips().into_iter().find(|c| c.1 == "book.pdf").expect("book.pdf chip");
    click_rect(&mut app, chip_rect);
    settle_pdf(&mut app, &gpu);
    typed(&mut app, "v");
    settle_pdf(&mut app, &gpu);
    assert!(app.scene.cover_has_pdf());
    assert_eq!(app.scene.pdf_top_page(), 1);

    // Focus extracted claim so it renders in Cover::Pdf's live right side panel.
    app.scene.go("extracted-claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    let hits = app.scene.test_pdf_cite_hits();
    assert_eq!(hits.len(), 1, "expected PdfCite hit in Cover::Pdf right side panel");
    let s = app.scene.scale;
    let (hx, hy) = (hits[0].0.mid().0 * s, hits[0].0.mid().1 * s);
    assert!(app.scene.pointing(hx, hy), "pointer cursor over PdfCite link in Cover::Pdf right side panel");
    app.scene.point_at(hx, hy);
    app.scene.frame(&gpu, Instant::now());
    assert_eq!(app.scene.test_tip().as_deref(), Some("Open book.pdf at p. 7"));

    click_rect(&mut app, hits[0].0);
    settle_pdf(&mut app, &gpu);

    assert!(app.scene.cover_has_pdf(), "Cover::Pdf stayed open");
    assert_eq!(app.scene.pdf_top_page(), 11, "Cover::Pdf jumped to page 11 (p. 7)");
    assert_eq!(
        app.scene.pdf_picked_highlight(),
        Some((3, 11, "Chapter 7 . The lantern harbour".into())),
        "exact highlight selected in Cover::Pdf"
    );

    // Now jump to manual-claim (quote: None) while the same PDF is open with a
    // picked highlight: page jumps to iv (4) and the stale picked highlight clears.
    app.scene.go("manual-claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    let manual_hits = app.scene.test_pdf_cite_hits();
    assert_eq!(manual_hits.len(), 1, "expected PdfCite hit on manual-claim in Cover::Pdf");
    click_rect(&mut app, manual_hits[0].0);
    settle_pdf(&mut app, &gpu);

    assert!(app.scene.cover_has_pdf(), "Cover::Pdf stayed open on second jump");
    assert_eq!(
        app.scene.pdf_top_page(),
        3,
        "Cover::Pdf jumped to the 3–4 spread containing printed page iv (4)"
    );
    assert_eq!(
        app.scene.pdf_picked_highlight(),
        None,
        "stale picked highlight cleared when jumping to a citation without a quote"
    );
}

/// Case 6: Keyboard `Tab` -> `ArrowRight` -> `Enter` on `Target::PdfCite`
/// opens the PDF at its cited page; missing PDF in `files/` refuses calmly.
#[test]
fn keyboard_enter_on_pdf_cite_and_missing_pdf_refusal() {
    let Some((mut app, dir, gpu)) = setup_book_library("keyboard-and-missing") else { return };

    app.scene.go("extracted-claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    named(&mut app, NamedKey::Tab);
    assert!(app.scene.notes_have_keys());
    // Step 1: Target::Source(1); Step 2: Target::PdfCite(...)
    named(&mut app, NamedKey::ArrowRight);
    named(&mut app, NamedKey::ArrowRight);
    named(&mut app, NamedKey::Enter);
    settle_pdf(&mut app, &gpu);

    assert!(app.scene.side_pane_is_open(SidePane::Pdf), "Enter on Target::PdfCite opened PDF");
    assert_eq!(app.scene.pdf_top_page(), 11, "landed on page 11 (p. 7)");
    assert_eq!(
        app.scene.pdf_picked_highlight(),
        Some((3, 11, "Chapter 7 . The lantern harbour".into()))
    );

    // Close reader, remove files/book.pdf, and click the citation link -> calm refusal.
    named(&mut app, NamedKey::Escape); // clears picked highlight
    named(&mut app, NamedKey::Escape); // closes reader
    assert!(!app.scene.side_pane_is_open(SidePane::Pdf));
    std::fs::remove_file(dir.join("files/book.pdf")).unwrap();

    app.scene.frame(&gpu, Instant::now());
    let hits = app.scene.test_pdf_cite_hits();
    assert_eq!(hits.len(), 1);
    click_rect(&mut app, hits[0].0);
    assert!(!app.scene.side_pane_is_open(SidePane::Pdf), "missing PDF did not open reader");
    assert_eq!(said(&app), "book.pdf isn't in files/ on this machine");
}
