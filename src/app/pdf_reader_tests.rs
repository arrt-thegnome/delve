//! The PDF reader (10.2c-2) through the App: its keys through
//! `App::key_in` (so the bar's caps and refusals run too), Enter in the
//! Files pane, Esc back there, and the keys that still pass through it.

use super::page_mode_tests::{ctrl, key_with, named, typed};
use super::*;
use delve::pdf::fixture;

/// The test library's Claim as a work page whose `file:` is `book.pdf`
/// (the three-page fixture), with the reader opened on it by a click on
/// its chip and its pages landed.
fn opened(name: &str, w: f32, h: f32) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pdf-{name}"), w, h);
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
    app.scene.frame(&gpu, Instant::now());
    app.scene.pdf_wait();
    app.scene.frame(&gpu, Instant::now());
    Some((app, dir, gpu))
}

fn top(app: &App, page: usize) -> f32 {
    app.scene.pdf_page_top(page).unwrap_or_else(|| panic!("page {page}'s top"))
}

fn at(app: &App, y: f32) -> bool {
    (app.scene.pdf_scroll_y() - y).abs() < 0.5
}

/// Case 5: the reader's keys, each through `key_in`.
#[test]
fn the_readers_keys_move_the_column() {
    let Some((mut app, _dir, _gpu)) = opened("keys", 2560.0, 1400.0) else { return };
    assert!(at(&app, 0.0), "page 1 at the top");
    typed(&mut app, "]");
    assert!(at(&app, top(&app, 2)), "] puts page 2's top at the view's top: {}", app.scene.pdf_scroll_y());
    typed(&mut app, "[");
    assert!(at(&app, 0.0), "[ goes back: {}", app.scene.pdf_scroll_y());
    // [ on the first page stays and says nothing.
    let said = app.scene.said_text().map(String::from);
    typed(&mut app, "[");
    assert!(at(&app, 0.0));
    assert_eq!(app.scene.said_text().map(String::from), said, "[ on page 1 says nothing");
    named(&mut app, NamedKey::End);
    assert!(at(&app, top(&app, 3)), "End: the last page: {}", app.scene.pdf_scroll_y());
    typed(&mut app, "]");
    assert!(at(&app, top(&app, 3)), "] on the last page stays");
    assert_eq!(app.scene.said_text().map(String::from), said, "and says nothing");
    named(&mut app, NamedKey::Home);
    assert!(at(&app, 0.0), "Home: the first page");
    named(&mut app, NamedKey::PageDown);
    let page = app.scene.pdf_view_h() - 48.0;
    assert!(page > 100.0 && at(&app, page), "Page Down: the view's height less a line ({page}): {}", app.scene.pdf_scroll_y());
    // Space (a character since winit 0.31) as Page Down; Shift+Space back.
    named(&mut app, NamedKey::Home);
    typed(&mut app, " ");
    assert!(at(&app, page), "Space: as Page Down: {}", app.scene.pdf_scroll_y());
    key_with(&mut app, Key::Character(" ".into()), Some(" "), ModifiersState::SHIFT);
    assert!(at(&app, 0.0), "Shift+Space: back a page: {}", app.scene.pdf_scroll_y());
    named(&mut app, NamedKey::Home);
    named(&mut app, NamedKey::ArrowDown);
    assert!(at(&app, 48.0), "↓ 48 px: {}", app.scene.pdf_scroll_y());
    // Map keys do nothing and say nothing (`=` zooms since 10.2c-3).
    let (focus, scroll) = (app.scene.focus.clone(), app.scene.pdf_scroll_y());
    for c in ["l", "t"] {
        typed(&mut app, c);
        assert_eq!(app.scene.said_text().map(String::from), said, "{c}: Just changed as it was");
    }
    named(&mut app, NamedKey::Backspace);
    assert_eq!(app.scene.said_text().map(String::from), said, "Backspace: Just changed as it was");
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf), "still open");
    assert!(!app.scene.cover_open(), "no view opened (L, T)");
    assert_eq!((app.scene.focus.clone(), app.scene.pdf_scroll_y()), (focus, scroll), "nothing moved");
    // The reader's bank on the bar: the map's caps don't fire.
    assert!(!app.scene.bar_is_map());
    // Ctrl+, opens the settings, closing the reader.
    ctrl(&mut app, ",");
    assert!(app.scene.side_pane_is_open(scene::SidePane::Settings) && !app.scene.side_pane_is_open(scene::SidePane::Pdf));
}

#[test]
fn ctrl_q_still_quits_from_the_reader() {
    let Some((mut app, _dir, _gpu)) = opened("quit", 2560.0, 1400.0) else { return };
    app.modifiers = ModifiersState::CONTROL;
    let quit = app.key_in(&Key::Character("q".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(quit, "Ctrl+Q quits");
}

/// Case 1 (the Files pane's path) and case 6: Enter on the PDF's row opens
/// the reader; Esc gives the Files pane back with the same row chosen.
#[test]
fn enter_in_the_files_pane_opens_it_and_esc_goes_back_there() {
    let Some((mut app, _dir, _gpu)) = opened("files", 2560.0, 1400.0) else { return };
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.side_pane_is_open(scene::SidePane::Pdf), "Esc closed it");
    std::fs::write(_dir.join("files/aaa.txt"), "a").unwrap();
    key_with(&mut app, Key::Character("F".into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert!(app.scene.side_pane_is_open(scene::SidePane::Files));
    for _ in 0..4 {
        if app.scene.files_chosen().is_some_and(|r| r.name == "book.pdf") {
            break;
        }
        named(&mut app, NamedKey::ArrowDown);
    }
    assert_eq!(app.scene.files_chosen().map(|r| r.name.clone()).as_deref(), Some("book.pdf"));
    named(&mut app, NamedKey::Enter);
    app.scene.pdf_wait();
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf), "Enter opened the reader: {:?}", app.scene.said_text());
    assert!(app.opened_urls.is_empty(), "no system app: {:?}", app.opened_urls);
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.side_pane_is_open(scene::SidePane::Files), "Esc: the Files pane is back");
    assert_eq!(app.scene.files_chosen().map(|r| r.name.clone()).as_deref(), Some("book.pdf"), "the same row chosen");
}

// ---- 10.2c-3: G, zoom, the page window ----

/// The Claim's `file:` is long.pdf (24 pages: labels i to iv, then 1 to
/// 20); its text names plain.pdf (3 pages, no labels) and damaged.pdf.
/// The reader opened on long.pdf, its pages landed.
fn opened_long(name: &str) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pdf-{name}"), 2560.0, 1400.0);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    fixture::write_book(&files, "long.pdf", 24);
    fixture::write_unlabelled(&files, "plain.pdf");
    std::fs::write(files.join("damaged.pdf"), "==> a stand-in <==\n%PDF-1.4\n%%EOF\n").unwrap();
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: work\nfile: long.pdf\nparents:\n  - topic\nchildren:\n  - kid\n---\nText.\n\n![[plain.pdf]]\n\n![[damaged.pdf]]\n").unwrap();
    app.scene.reload();
    click_chip(&mut app, &gpu, "long.pdf");
    Some((app, dir, gpu))
}

/// A click on `name`'s chip; the reader opens on it, its pages landed.
fn click_chip(app: &mut App, gpu: &Gpu, name: &str) {
    app.scene.frame(gpu, Instant::now());
    let (rect, ..) = app.scene.test_chips().into_iter().find(|c| c.1 == name).unwrap_or_else(|| panic!("{name}'s chip"));
    let s = app.scene.scale;
    app.cursor = (rect.mid().0 * s, rect.mid().1 * s);
    app.mouse_down();
    app.mouse_up();
    app.scene.pdf_wait();
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf), "{name} opened: {:?}", app.scene.said_text());
    app.scene.frame(gpu, Instant::now());
    app.scene.pdf_wait();
    app.scene.frame(gpu, Instant::now());
}

/// `g`, then `text` key by key (a space as winit 0.31 sends Space), not yet Enter.
fn type_goto(app: &mut App, text: &str) {
    typed(app, "g");
    for c in text.chars() {
        typed(app, &c.to_string());
    }
}

fn go_to(app: &mut App, text: &str) {
    type_goto(app, text);
    named(app, NamedKey::Enter);
}

fn said(app: &App) -> String {
    app.scene.said_text().unwrap_or_default().to_string()
}

/// Case 1: G finds a printed label first, then the Nth page.
#[test]
fn g_goes_to_a_printed_page_then_a_page_number() {
    let Some((mut app, _dir, gpu)) = opened_long("goto") else { return };
    go_to(&mut app, "3");
    assert!(at(&app, top(&app, 7)), "the page labelled 3 (the 7th): {}", app.scene.pdf_scroll_y());
    assert_eq!(app.scene.pdf_goto_text(), None, "the box closed");
    go_to(&mut app, "p. iv");
    assert!(at(&app, top(&app, 4)), "p. iv: the 4th page");
    named(&mut app, NamedKey::Home);
    go_to(&mut app, "IV");
    assert!(at(&app, top(&app, 4)), "IV, case-blind");
    go_to(&mut app, "pp. 2");
    assert!(at(&app, top(&app, 6)), "pp. 2: the page labelled 2");
    go_to(&mut app, "24");
    assert!(at(&app, top(&app, 24)), "24: no such label, the 24th page");
    // Misses: the box stays with its text and Just changed says why.
    for miss in ["0", "25", "zz"] {
        let was = app.scene.pdf_scroll_y();
        go_to(&mut app, miss);
        assert_eq!(app.scene.pdf_goto_text().as_deref(), Some(miss), "{miss}: the box stays with its text");
        assert_eq!(said(&app), format!("No page \"{miss}\" here: labels i to 20, or 1 to 24"));
        assert!(at(&app, was), "{miss}: nothing moved");
        named(&mut app, NamedKey::Escape);
        assert_eq!(app.scene.pdf_goto_text(), None);
    }
    // A PDF with no labels: the number, and the miss says only 1 to M.
    named(&mut app, NamedKey::Escape);
    click_chip(&mut app, &gpu, "plain.pdf");
    go_to(&mut app, "2");
    assert!(at(&app, top(&app, 2)), "page 2 of plain.pdf");
    go_to(&mut app, "9");
    assert_eq!(said(&app), "No page \"9\" here: 1 to 3");
}

/// Case 2: the box takes every plain key and dictation, draws, and Esc
/// closes only it.
#[test]
fn the_go_to_box_takes_the_keys_until_esc() {
    let Some((mut app, _dir, gpu)) = opened_long("goto-box") else { return };
    typed(&mut app, "]");
    let was = app.scene.pdf_scroll_y();
    type_goto(&mut app, "]=");
    assert_eq!(app.scene.pdf_goto_text().as_deref(), Some("]="), "] and = typed into the box");
    assert!(at(&app, was) && app.scene.pdf_zoom() == 100, "the reader didn't move or zoom");
    app.ime_commit("12");
    assert_eq!(app.scene.pdf_goto_text().as_deref(), Some("]=12"), "dictation lands in the box");
    app.scene.frame(&gpu, Instant::now());
    // (Exactly: the bar's G cap says "go to" too.)
    assert!(app.scene.drew_where(|m| m == "Go to p."), "drawn: {}", app.scene.drawn_text());
    named(&mut app, NamedKey::Escape);
    assert_eq!(app.scene.pdf_goto_text(), None, "Esc closed the box");
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf) && at(&app, was), "the reader stays on the same page");
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew_where(|m| m == "Go to p."), "gone: {}", app.scene.drawn_text());
}

/// Case 3: the zoom keys and their steps; the ends stay and say nothing.
#[test]
fn the_zoom_keys_step_through_50_to_300() {
    let Some((mut app, _dir, _gpu)) = opened_long("zoom") else { return };
    assert_eq!(app.scene.pdf_zoom(), 100);
    typed(&mut app, "=");
    assert_eq!((app.scene.pdf_zoom(), said(&app)), (125, "Zoom 125%".to_string()));
    typed(&mut app, "+");
    assert_eq!((app.scene.pdf_zoom(), said(&app)), (150, "Zoom 150%".to_string()));
    typed(&mut app, "0");
    assert_eq!((app.scene.pdf_zoom(), said(&app)), (100, "Zoom 100%".to_string()));
    for want in [80, 67, 50] {
        typed(&mut app, "-");
        assert_eq!(app.scene.pdf_zoom(), want);
    }
    let was = said(&app);
    typed(&mut app, "-");
    assert_eq!((app.scene.pdf_zoom(), said(&app)), (50, was), "- at 50 stays and says nothing");
    for want in [67, 80, 100, 125, 150, 200, 300] {
        typed(&mut app, "=");
        assert_eq!(app.scene.pdf_zoom(), want);
    }
    let was = said(&app);
    typed(&mut app, "=");
    assert_eq!((app.scene.pdf_zoom(), said(&app)), (300, was), "= at 300 stays and says nothing");
    typed(&mut app, "-");
    typed(&mut app, "0");
    assert_eq!(app.scene.pdf_zoom(), 100, "0 from 200");
}

/// Case 6: Ctrl+=, Ctrl+- and Ctrl+0 are still the text size.
#[test]
fn ctrl_zoom_keys_still_change_the_text_size() {
    let Some((mut app, _dir, _gpu)) = opened_long("ctrl-zoom") else { return };
    let size = app.scene.text_size(scene::Which::Reading);
    ctrl(&mut app, "=");
    assert!(app.scene.text_size(scene::Which::Reading) > size, "Ctrl+= the text size up");
    ctrl(&mut app, "-");
    ctrl(&mut app, "-");
    assert!(app.scene.text_size(scene::Which::Reading) < size, "Ctrl+- down");
    ctrl(&mut app, "0");
    assert_eq!(app.scene.text_size(scene::Which::Reading), 100, "Ctrl+0 back");
    assert_eq!(app.scene.pdf_zoom(), 100, "the reader's zoom didn't change");
    assert!(app.scene.side_pane_is_open(scene::SidePane::Pdf));
}

/// Case 8: a PDF that can't open while only the page window draws: the
/// system app is asked from the page window's frame.
#[test]
fn a_failed_open_is_taken_after_the_page_windows_frame() {
    let Some((mut app, _dir, gpu)) = opened_long("page-url") else { return };
    named(&mut app, NamedKey::Escape);
    app.scene.open_page_window(720.0, 1280.0, 1.0);
    app.scene.page_frame(&gpu, Instant::now());
    let chip = app.scene.on_page(|scene| scene.test_chips()).into_iter().find(|c| c.1 == "damaged.pdf");
    let Some((rect, ..)) = chip else { panic!("damaged.pdf's chip in the page window") };
    // Its click (in the page window), then only the page window draws.
    app.scene.on_page(|scene| scene.click(rect.mid().0, rect.mid().1, Instant::now()));
    let end = Instant::now() + std::time::Duration::from_secs(10);
    while app.opened_urls.is_empty() && Instant::now() < end {
        app.page_drew(&gpu, Instant::now());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.opened_urls.iter().any(|u| u.ends_with("damaged.pdf")), "the system app asked: {:?} ({:?})", app.opened_urls, app.scene.said_text());
}

/// Merge review round 1: while G's box is open the bar is the box's (its
/// own words, as F2's RENAME), so keys typed into it press no reader cap.
#[test]
fn the_bar_is_the_go_to_boxs_while_it_is_open() {
    let Some((mut app, _dir, gpu)) = opened_long("goto-bar") else { return };
    let press = |app: &App, key: Key| app.scene.bar_press_of(&key, false, false, false);
    let keys = || [Key::Character("-".into()), Key::Character("[".into()), Key::Named(NamedKey::Home), Key::Named(NamedKey::Escape)];
    app.scene.frame(&gpu, Instant::now());
    for key in keys() {
        assert!(press(&app, key.clone()).is_some(), "the reader's bar has {key:?} (so the test means something)");
    }
    assert!(app.scene.drew_where(|m| m == "back"), "the reader's Esc cap says back");
    typed(&mut app, "g");
    app.scene.frame(&gpu, Instant::now());
    for key in keys().into_iter().take(3) {
        assert_eq!(press(&app, key.clone()), None, "{key:?} presses no cap while the box is open");
    }
    // Esc's cap is the box's own: it says what Esc does there.
    assert!(app.scene.drew_where(|m| m == "closes the box") && !app.scene.drew_where(|m| m == "back"), "Esc's cap: {}", app.scene.drawn_text());
    assert!(app.scene.drew_where(|m| m.contains("goes there")), "the box's words on the bar: {}", app.scene.drawn_text());
    // Typed into the box, they type: nothing pages, zooms or closes.
    let was = app.scene.pdf_scroll_y();
    typed(&mut app, "-");
    named(&mut app, NamedKey::Home);
    typed(&mut app, "[");
    assert_eq!(app.scene.pdf_goto_text().as_deref(), Some("[-"), "Home moved the caret to the start");
    assert!(at(&app, was) && app.scene.pdf_zoom() == 100);
    named(&mut app, NamedKey::Escape);
    app.scene.frame(&gpu, Instant::now());
    assert!(press(&app, Key::Character("-".into())).is_some(), "the reader's bar is back");
}

/// Merge review round 1: a touchpad's scroll down with a little drift
/// sideways is a scroll down; across only with Shift or mostly sideways.
#[test]
fn a_mostly_upright_scroll_is_not_taken_as_across() {
    use winit::dpi::PhysicalPosition;
    use winit::event::MouseScrollDelta::{LineDelta, PixelDelta};
    let px = |x: f64, y: f64| PixelDelta(PhysicalPosition { x, y });
    assert_eq!(page_win::across_of(px(0.5, 30.0), -0.75, false), 0.0, "drift: down, not across");
    assert_eq!(page_win::across_of(px(-30.0, 2.0), -0.05, false), 0.75, "mostly sideways: across");
    assert_eq!(page_win::across_of(LineDelta(0.2, -1.0), 1.0, false), 0.0);
    assert_eq!(page_win::across_of(LineDelta(-1.0, 0.0), 0.0, false), 1.0);
    assert_eq!(page_win::across_of(px(0.5, 30.0), -0.75, true), -0.75, "Shift: the wheel's lines across");
}
