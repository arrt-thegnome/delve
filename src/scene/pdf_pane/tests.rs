//! The PDF reader in the side pane (10.2c-2): a `.pdf` chip opens it, the
//! fallbacks to the system app, the refusals, what it closes and what
//! closes it, the head line, the column's layout, the kept pixels, the
//! place kept, the page window, the wheel and the contrast. What's drawn
//! comes from `scene.frame()`. Tests that read a PDF need PDFium, and fail
//! with get-pdfium's sentence (in Just changed) where it's missing.
//! (Keys through `App::key_in`: `src/app/pdf_reader_tests.rs`.)

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::super::caps::test_scene;
use super::super::side_pane::{KeyAt, PanePress, PaneShows, SidePane};
use super::super::tests::gpu;
use super::super::*;
use crate::gpu::Gpu;
use delve::pdf::fixture;

/// The test library's Claim as a work page whose `file:` is book.pdf (the
/// three-page fixture: labels i, 1, 2; the third page landscape), its text
/// naming plain.pdf (no labels), a.png (not really one: a chip), s.mp3,
/// long.pdf (24 pages) and gone.pdf (not in files/). files/ also holds a
/// locked PDF, a damaged one (the files library's stand-in) and one that
/// isn't a PDF.
pub(super) fn reader_scene(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = test_scene(&format!("pdf-{name}"), w, h);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    fixture::write(&files, "book.pdf");
    fixture::write_unlabelled(&files, "plain.pdf");
    fixture::write_book(&files, "long.pdf", 24);
    fixture::write_locked(&files, "locked.pdf");
    std::fs::write(files.join("damaged.pdf"), "==> fixtures/files-library/files/damaged.pdf <==\n%PDF-1.4\n%%EOF\n").unwrap();
    std::fs::write(files.join("notes.pdf"), "just some text\n").unwrap();
    std::fs::write(files.join("a.png"), b"png").unwrap();
    std::fs::write(files.join("s.mp3"), b"mp3").unwrap();
    let claim = "---\ntitle: Claim\nkind: work\nfile: book.pdf\nparents:\n  - topic\nchildren:\n  - kid\n---\nFirst paragraph.\n\n![[plain.pdf]]\n\n![[a.png]]\n\n![[s.mp3]]\n\n![[long.pdf]]\n\n![[gone.pdf]]\n";
    std::fs::write(dir.join("pages/claim.md"), claim).unwrap();
    scene.reload();
    scene.go("claim", Instant::now(), false);
    (scene, dir)
}

pub(super) fn said(scene: &Scene) -> String {
    scene.said_text().unwrap_or_default().to_string()
}

/// Opens `name` (as a chip's click does) and waits for PDFium's answer.
fn open(scene: &mut Scene, name: &str) {
    assert!(scene.open_chip(name), "{name}: a chip");
    scene.pdf_wait();
}

/// The reader open on `name`, its pages landed and drawn: the quads.
pub(super) fn settled(scene: &mut Scene, gpu: &Gpu, name: &str) -> Vec<crate::gpu::Quad> {
    open(scene, name);
    assert!(scene.side_pane_is_open(SidePane::Pdf), "{name} opens in the reader: {}", said(scene));
    scene.frame(gpu, Instant::now());
    scene.pdf_wait();
    scene.frame(gpu, Instant::now())
}

/// A key to the panes at `UnderBoxes`, as `key_on` sends it (true: taken).
pub(super) fn key(scene: &mut Scene, key: Key, shift: bool) -> bool {
    let paste = || None;
    let press = PanePress { key: &key, text: None, ctrl: false, shift, alt: false, now: Instant::now(), paste: &paste, add: |s: &mut String, t: &str| s.push_str(t) };
    scene.side_pane_key(KeyAt::UnderBoxes, &press).is_some()
}

/// The page quads drawn in the reader, physical px: the pixels (a picture
/// as wide as a page) and the paper (a filled white box), each `[x, y, w, h]`.
fn pages_drawn(scene: &Scene, quads: &[crate::gpu::Quad]) -> (Vec<[f32; 4]>, Vec<[f32; 4]>) {
    let r = scene.pdf_rect().expect("the reader's rect");
    let s = scene.scale;
    // (Within the reader's rect: the side panel's words under it are as wide.)
    let inside = |q: &crate::gpu::Quad| q.rect[0] >= r.x * s - 1.0 && q.rect[0] + q.rect[2] <= r.right() * s + 1.0 && q.rect[2] >= r.w * s * 0.5 && q.rect[1] >= r.y * s - 1.0 && q.rect[1] < r.bottom() * s;
    let pixels = quads.iter().filter(|q| inside(q) && q.picture.is_some()).map(|q| q.rect).collect();
    let paper = quads.iter().filter(|q| inside(q) && q.picture.is_none() && q.shape[1] == 0.0 && q.tint[0] > 0.99 && q.tint[1] > 0.99 && q.tint[2] > 0.99).map(|q| q.rect).collect();
    (pixels, paper)
}

// ---- 1: a .pdf chip opens the reader, by each path ----

#[test]
fn a_pdf_chip_opens_the_reader_by_a_click_and_by_enter_in_reading() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = reader_scene("paths", 2560.0, 1400.0);
    let now = Instant::now() + std::time::Duration::from_secs(2);
    scene.frame(&gpu, now);
    let chips = scene.test_chips();
    let mid = |name: &str| chips.iter().find(|c| c.1 == name).unwrap_or_else(|| panic!("{name}'s chip: {chips:?}")).0.mid();
    // A click on the `file:` chip.
    let (x, y) = mid("book.pdf");
    scene.click(x, y, now);
    scene.pdf_wait();
    assert!(scene.side_pane_is_open(SidePane::Pdf), "the click opened the reader: {}", said(&scene));
    assert_eq!(scene.pane_shows(), PaneShows::Pdf);
    assert_eq!(scene.take_open_file(), None, "no system app");
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    assert!(!scene.side_pane_is_open(SidePane::Pdf));
    // Enter on the outlined chip in Reading (Tab, then the arrows): the
    // `file:` chip is the first stop.
    scene.frame(&gpu, now);
    assert!(scene.keys_to_notes());
    assert!(scene.notes_step(true));
    assert!(scene.notes_enter(now));
    scene.pdf_wait();
    assert!(scene.side_pane_is_open(SidePane::Pdf), "Enter in Reading opened it: {}", said(&scene));
    assert_eq!(scene.take_open_file(), None);
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    // A .png chip and an .mp3 chip still go to the system app.
    scene.frame(&gpu, now);
    let chips = scene.test_chips();
    for name in ["a.png", "s.mp3"] {
        let (x, y) = chips.iter().find(|c| c.1 == name).unwrap_or_else(|| panic!("{name}'s chip")).0.mid();
        scene.click(x, y, now);
        scene.pdf_wait();
        assert_eq!(scene.take_open_file(), Some(dir.join("files").join(name)), "{name}: the system app");
        assert!(!scene.side_pane_is_open(SidePane::Pdf), "{name}: no reader");
    }
}

// ---- 2: when it can't, the system app, saying why ----

#[test]
fn a_pdf_that_cant_open_goes_to_the_system_app_saying_why() {
    let (mut scene, dir) = reader_scene("cant", 2560.0, 1400.0);
    let path = |n: &str| Some(dir.join("files").join(n));
    // PDFium missing: the lookup finds nothing.
    scene.pdf_pane.no_pdfium = true;
    open(&mut scene, "book.pdf");
    assert!(!scene.side_pane_is_open(SidePane::Pdf), "no reader without PDFium");
    assert_eq!(scene.take_open_file(), path("book.pdf"), "the system app instead");
    assert!(said(&scene).contains("scripts/get-pdfium") && said(&scene).contains("system viewer"), "{}", said(&scene));
    scene.pdf_pane.no_pdfium = false;
    for (name, why) in [("damaged.pdf", "damaged"), ("locked.pdf", "password"), ("notes.pdf", "isn't a PDF")] {
        open(&mut scene, name);
        assert!(!scene.side_pane_is_open(SidePane::Pdf), "{name}: no reader");
        assert_eq!(scene.take_open_file(), path(name), "{name}: the system app");
        let words = said(&scene);
        assert!(words.contains(why) && words.contains("system viewer") && !words.contains('\n'), "{name}: {words}");
    }
    // A missing file only says so, as before.
    assert!(scene.open_chip("gone.pdf"));
    scene.pdf_wait();
    assert_eq!(scene.take_open_file(), None);
    assert_eq!(said(&scene), "gone.pdf isn't in files/ on this machine");
}

// ---- 3: the player's refusals ----

#[test]
fn it_refuses_as_the_player_does() {
    let now = Instant::now();
    let (mut scene, _dir) = reader_scene("refuse", 2560.0, 1400.0);
    let refused = |scene: &mut Scene, what: &str| {
        open(scene, "book.pdf");
        assert!(!scene.side_pane_is_open(SidePane::Pdf), "{what}: nothing opens");
        assert_eq!(scene.take_open_file(), None, "{what}: nor the system app");
    };
    // Over Find's box, quietly.
    scene.apply_deep_link(&delve::deeplink::DeepLink::Review { pages: vec!["claim".into()], library: None }, now);
    assert!(scene.modal_is_open(Modal::Find));
    let before = said(&scene);
    refused(&mut scene, "Find's box");
    assert_eq!(said(&scene), before, "quiet, as the player");
    scene.modal_close(Modal::Find);
    // Over the model list, quietly.
    scene.toggle_chat();
    scene.open_picker(super::super::chat::Picking::Chat);
    assert!(scene.modal_is_open(Modal::Picker));
    let before = said(&scene);
    refused(&mut scene, "the model list");
    assert_eq!(said(&scene), before);
    scene.modal_close(Modal::Picker);
    scene.toggle_chat();
    // Over the menu, quietly.
    scene.menu_for_selection(now);
    assert!(scene.modal_is_open(Modal::Menu));
    let before = said(&scene);
    refused(&mut scene, "the menu");
    assert_eq!(said(&scene), before);
    scene.modal_close(Modal::Menu);
    // The chat answering: says why.
    scene.toggle_chat();
    scene.chat.as_mut().unwrap().input.set_text("Hello");
    assert!(scene.chat_send() && scene.chat_waiting());
    refused(&mut scene, "the chat answering");
    assert!(said(&scene).contains("still answering"), "{}", said(&scene));
    // The chat holding turns: says why.
    scene.chat_stop();
    assert!(!scene.chat.as_ref().unwrap().chat.turns.is_empty());
    refused(&mut scene, "the chat holding turns");
    assert!(said(&scene).contains("Ctrl+J"), "{}", said(&scene));
}

// ---- 4: what opening closes, and what closes it ----

#[test]
fn opening_closes_the_other_panes_and_they_close_it() {
    use crate::agents::State;
    use crate::scene::debrief_pane::tests::{by_hand, card};
    let now = Instant::now();
    let (mut scene, _dir) = reader_scene("closes", 2560.0, 1400.0);
    type Opens = fn(&mut Scene);
    let others: [(&str, Opens, SidePane); 6] = [
        ("the settings", |s| assert!(s.toggle_settings()), SidePane::Settings),
        ("HEALTH", |s| assert!(s.toggle_health(Instant::now())), SidePane::Health),
        ("a debrief", |s| assert!(s.open_debrief_with(card("1", State::Done, Some("Answer.")), by_hand(), Instant::now())), SidePane::Debrief),
        ("Studio", |s| assert!(s.toggle_studio()), SidePane::Studio),
        ("the Files pane", |s| assert!(s.toggle_files(Instant::now())), SidePane::Files),
        ("the chat", |s| s.toggle_chat(), SidePane::Chat),
    ];
    for (what, opens, pane) in others {
        scene.go("claim", now, false);
        opens(&mut scene);
        assert!(scene.side_pane_is_open(pane), "{what} opened");
        open(&mut scene, "book.pdf");
        assert!(scene.side_pane_is_open(SidePane::Pdf), "{what}: the reader opened: {}", said(&scene));
        assert!(!scene.side_pane_is_open(pane), "the reader closed {what}");
        // And the other way: it closes the reader.
        opens(&mut scene);
        assert!(!scene.side_pane_is_open(SidePane::Pdf), "{what} closed the reader");
        scene.close_settings();
        scene.close_studio();
        scene.close_files();
        scene.close_debrief();
        if scene.side_pane_is_open(SidePane::Health) {
            scene.toggle_health(now);
        }
        if scene.side_pane_is_open(SidePane::Chat) {
            scene.toggle_chat();
        }
    }
    // Writing ends.
    scene.go("claim", now, false);
    scene.start_edit();
    assert!(scene.edit.is_some());
    open(&mut scene, "book.pdf");
    assert!(scene.side_pane_is_open(SidePane::Pdf) && scene.edit.is_none(), "writing ended: {}", said(&scene));
    // Ctrl+E gives the notes' place back to writing.
    scene.start_edit();
    assert!(scene.edit.is_some() && !scene.side_pane_is_open(SidePane::Pdf));
}

// ---- 6: Esc goes back where it came from ----

#[test]
fn esc_gives_the_notes_back() {
    let (mut scene, _dir) = reader_scene("esc", 2560.0, 1400.0);
    open(&mut scene, "book.pdf");
    assert!(scene.side_pane_is_open(SidePane::Pdf));
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    assert!(!scene.side_pane_is_open(SidePane::Pdf));
    assert_eq!(scene.pane_shows(), PaneShows::Notes, "the notes are back");
}

// ---- 7: the head line, as drawn ----

#[test]
fn the_head_line_names_the_page_at_the_top() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("head", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "book.pdf");
    assert!(scene.drew(fixture::TITLE), "the title: {}", scene.drawn_text());
    assert!(scene.drew("p. i · 1 of 3"), "{}", scene.drawn_text());
    assert!(key(&mut scene, Key::Character("]".into()), false));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("p. 1 · 2 of 3"), "{}", scene.drawn_text());
    // A PDF with no labels: the count only.
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    settled(&mut scene, &gpu, "plain.pdf");
    assert!(key(&mut scene, Key::Character("]".into()), false));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("2 of 3") && !scene.drew_where(|m| m.starts_with("p. ")), "{}", scene.drawn_text());
}

// ---- 8: each page keeps its shape; a page not landed holds its place ----

#[test]
fn each_page_keeps_its_shape_and_a_waiting_page_holds_its_place() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("shape", 2560.0, 2400.0);
    // Held: the paper and the label, no pixels.
    open(&mut scene, "book.pdf");
    scene.pdf_hold(true);
    scene.frame(&gpu, Instant::now());
    scene.pdf_wait();
    let quads = scene.frame(&gpu, Instant::now());
    let (pixels, held_paper) = pages_drawn(&scene, &quads);
    assert!(pixels.is_empty(), "nothing landed while held: {pixels:?}");
    assert_eq!(held_paper.len(), 3, "three pages of paper: {held_paper:?}");
    assert!(scene.drew("p. i") && scene.drew("p. 1") && scene.drew("p. 2"), "each page's label in its paper: {}", scene.drawn_text());
    // Let go: the pixels land in the same rects.
    scene.pdf_hold(false);
    scene.pdf_wait();
    let quads = scene.frame(&gpu, Instant::now());
    let (pixels, _) = pages_drawn(&scene, &quads);
    assert_eq!(pixels.len(), 3, "three pages drawn: {pixels:?}");
    for (n, (p, (w, h))) in pixels.iter().zip(fixture::SIZES).enumerate() {
        let want = (p[2] * h / w).round();
        assert!((p[3] - want).abs() <= 1.0, "page {}: {}x{} drawn, its shape {w}x{h} wants {want} tall", n + 1, p[2], p[3]);
        assert_eq!(p, &held_paper[n], "page {} lands where its paper was", n + 1);
    }
    assert!(pixels[2][3] < pixels[2][2], "the third page is landscape");
}

// ---- 9: the kept pixels ----

#[test]
fn the_farthest_pages_go_first_and_a_resize_stretches_the_old_pixels() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("cache", 2560.0, 1250.0);
    settled(&mut scene, &gpu, "long.pdf");
    let first: Vec<usize> = scene.pdf_kept().into_iter().map(|(p, _)| p).collect();
    assert!(first.contains(&1) && first.contains(&2), "the pages in view and the next: {first:?}");
    // About four pages' pixels: walking down drops the pages left behind.
    let one = {
        let (_, w) = scene.pdf_kept()[0];
        let (pw, ph) = fixture::BOOK_SIZE;
        (w as f32 * ph / pw).round() as usize * w as usize * 4
    };
    scene.pdf_set_cap(one * 4);
    for _ in 0..8 {
        assert!(key(&mut scene, Key::Character("]".into()), false));
        scene.frame(&gpu, Instant::now());
        scene.pdf_wait();
        scene.frame(&gpu, Instant::now());
    }
    let kept: Vec<usize> = scene.pdf_kept().into_iter().map(|(p, _)| p).collect();
    assert!(kept.len() <= 4 && kept.contains(&9), "the page in view kept, at most four: {kept:?}");
    assert!(!kept.contains(&1) && !kept.contains(&2), "the farthest went first: {kept:?}");
    // A new scale (the same window at 125%): new pixels asked for, the old
    // ones drawn stretched meanwhile.
    let old_w = scene.pdf_kept().iter().find(|(p, _)| *p == 9).unwrap().1;
    scene.pdf_hold(true);
    scene.resize(3200.0, 1750.0, 1.25);
    let quads = scene.frame(&gpu, Instant::now());
    let (pixels, _) = pages_drawn(&scene, &quads);
    assert!(!pixels.is_empty(), "the old pixels still draw");
    assert!(pixels.iter().all(|p| (p[2] - old_w as f32).abs() > 1.0), "stretched to the new width: {pixels:?}, kept {old_w}");
    assert!(scene.pdf_asked().iter().any(|(p, w)| *p == 9 && *w != old_w), "page 9 asked again at the new width: {:?}", scene.pdf_asked());
}

// ---- 10: the place is kept per PDF ----

#[test]
fn each_pdf_reopens_where_it_was_left() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("place", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    assert!(key(&mut scene, Key::Character("]".into()), false));
    assert!(key(&mut scene, Key::Character("]".into()), false));
    let at = scene.pdf_page_top(3).unwrap();
    assert!((scene.pdf_scroll_y() - at).abs() < 0.5, "page 3 at the top");
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    settled(&mut scene, &gpu, "long.pdf");
    assert!((scene.pdf_scroll_y() - scene.pdf_page_top(3).unwrap()).abs() < 0.5, "back at page 3: {}", scene.pdf_scroll_y());
    assert!(scene.drew("p. iii · 3 of 24"), "{}", scene.drawn_text());
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    settled(&mut scene, &gpu, "book.pdf");
    assert_eq!(scene.pdf_scroll_y(), 0.0, "another PDF starts at page 1");
}

// ---- 11: the page window: the reader moves there since 10.2c-3
// (`tests_more.rs`, `the_reader_moves_to_the_page_window_and_back`) ----

// ---- 12: the wheel ----

#[test]
fn the_wheel_over_the_reader_scrolls_its_column_only() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("wheel", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    let r = scene.pdf_rect().unwrap();
    let s = scene.scale;
    let (focus, scroll) = (scene.focus.clone(), scene.scroll);
    scene.scroll_at((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s, 2.0);
    assert!((scene.pdf_scroll_y() - 96.0).abs() < 0.5, "two notches, 48 px each: {}", scene.pdf_scroll_y());
    assert_eq!((scene.focus.clone(), scene.scroll), (focus, scroll), "nothing else moved");
    // Over the map: the map's wheel, the column stays.
    let die = scene.layout.die;
    scene.scroll_at((die.x + 20.0) * s, (die.y + die.h / 2.0) * s, 1.0);
    assert!((scene.pdf_scroll_y() - 96.0).abs() < 0.5, "the column stays");
}

// ---- 13: contrast ----

#[test]
fn the_reader_reads_in_every_palette() {
    let registry = crate::themes::Registry::built_in();
    let names: Vec<String> = registry.names().into_iter().map(String::from).collect();
    assert!(names.len() >= 4, "{names:?}");
    for name in names {
        let Some(Ok(t)) = registry.get(&name).map(|e| e.theme.clone()) else { continue };
        let list = super::contrasts(&t);
        assert!(list.len() >= 6, "{name}: the head line, the labels and the frame are checked: {list:?}");
        let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
        assert!(low.is_empty(), "{name}: {low:#?}");
    }
}

// ---- the shot fixture's PDF can't drift from its generator ----

/// Writes the shot library's PDF from its generator (run by hand with
/// `--ignored` after changing `fixture::book_bytes`).
#[test]
#[ignore]
fn write_the_shot_librarys_pdf() {
    let files = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/pdf-library/files");
    std::fs::create_dir_all(&files).unwrap();
    fixture::write_book(&files, "harbour-book.pdf", 24);
    // The damaged one: the same book cut in half.
    let book = fixture::book_bytes(24);
    std::fs::write(files.join("damaged.pdf"), &book[..book.len() / 2]).unwrap();
}

#[test]
fn the_shot_librarys_pdf_is_the_generators() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let committed = std::fs::read(repo.join("fixtures/pdf-library/files/harbour-book.pdf")).expect("fixtures/pdf-library/files/harbour-book.pdf");
    assert!(committed == fixture::book_bytes(24), "regenerate it with fixture::write_book(dir, \"harbour-book.pdf\", 24)");
    let damaged = std::fs::read(repo.join("fixtures/pdf-library/files/damaged.pdf")).expect("fixtures/pdf-library/files/damaged.pdf");
    assert!(damaged == committed[..committed.len() / 2], "damaged.pdf is the book cut in half (write_the_shot_librarys_pdf)");
}

// ---- Merge review round 1 ----

/// A page PDFium can't draw is asked for once: its paper says so, Just
/// changed says it once, and no frames are due for it.
#[test]
fn a_page_that_fails_is_not_asked_for_again() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("fails", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    scene.pdf_hold(true);
    let w = scene.pdf_kept().iter().find(|(p, _)| *p == 2).map(|(_, w)| *w).expect("page 2 kept");
    // Page 2 drops out of the cache and fails when asked again.
    scene.pdf_set_cap(0);
    assert!(key(&mut scene, Key::Named(NamedKey::End), false));
    scene.frame(&gpu, Instant::now());
    assert!(key(&mut scene, Key::Named(NamedKey::Home), false));
    scene.frame(&gpu, Instant::now());
    scene.pdf_fail_page(2, w);
    let said_after = said(&scene);
    assert!(said_after.contains("Page 2") && said_after.contains("didn't draw"), "said once: {said_after}");
    for _ in 0..3 {
        scene.frame(&gpu, Instant::now());
        assert!(!scene.pdf_asked().iter().any(|(p, _)| *p == 2), "page 2 isn't asked for again: {:?}", scene.pdf_asked());
    }
    assert!(scene.drew("p. ii · didn't draw"), "its paper says so: {}", scene.drawn_text());
    assert_eq!(said(&scene), said_after, "said only once");
}

/// The reader's thread gone after the PDF opened: nothing more is asked,
/// no frames are due, and Just changed says so once.
#[test]
fn a_stopped_reader_asks_nothing_more() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("stopped", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    scene.pdf_stop_worker();
    assert!(said(&scene).contains("stopped"), "{}", said(&scene));
    assert!(key(&mut scene, Key::Named(NamedKey::End), false));
    scene.frame(&gpu, Instant::now());
    scene.frame(&gpu, Instant::now());
    assert!(scene.pdf_asked().is_empty(), "nothing asked: {:?}", scene.pdf_asked());
    assert!(!scene.pdf_pending(), "no frames due");
}

/// The pages kept from the cap are those the column asks for: in view
/// and one each side, so the next page isn't dropped and asked again.
#[test]
fn the_cap_keeps_the_page_each_side_of_the_view() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("near", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    scene.pdf_set_cap(1);
    for _ in 0..4 {
        assert!(key(&mut scene, Key::Character("]".into()), false));
    }
    for _ in 0..3 {
        scene.frame(&gpu, Instant::now());
        scene.pdf_wait();
    }
    scene.frame(&gpu, Instant::now());
    let kept: Vec<usize> = scene.pdf_kept().into_iter().map(|(p, _)| p).collect();
    assert!(kept.contains(&4) && kept.contains(&5), "page 5 at the top, page 4 above it kept: {kept:?}");
    assert!(scene.pdf_asked().is_empty(), "nothing asked again: {:?}", scene.pdf_asked());
}

/// A new column width keeps the page at the top, and the place kept on
/// close is measured at the width it was read at, even with the guide
/// over the reader.
#[test]
fn a_new_width_keeps_the_place() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("width", 2560.0, 1400.0);
    settled(&mut scene, &gpu, "long.pdf");
    for _ in 0..4 {
        assert!(key(&mut scene, Key::Character("]".into()), false));
    }
    assert!(key(&mut scene, Key::Named(NamedKey::ArrowDown), false));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("5 of 24"), "{}", scene.drawn_text());
    // A narrower window: still page 5 at the top, a little way down it.
    scene.resize(1440.0, 900.0, 1.0);
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("5 of 24"), "page 5 still at the top: {}", scene.drawn_text());
    let into = scene.pdf_scroll_y() - scene.pdf_page_top(5).unwrap();
    assert!(into > 0.5, "a little way down it: {into}");
    // End, then the small window's box: the last page still shows.
    assert!(key(&mut scene, Key::Named(NamedKey::End), false));
    scene.frame(&gpu, Instant::now());
    scene.resize(560.0, 480.0, 1.0);
    let quads = scene.frame(&gpu, Instant::now());
    let (pixels, paper) = pages_drawn(&scene, &quads);
    assert!(!pixels.is_empty() || !paper.is_empty(), "the last page draws in the box");
    assert!(scene.drew("24 of 24"), "{}", scene.drawn_text());
    // Back to the big window, page 3, the guide over it, then the
    // settings close the reader: page 3 is kept.
    scene.resize(2560.0, 1400.0, 1.0);
    scene.frame(&gpu, Instant::now());
    assert!(key(&mut scene, Key::Named(NamedKey::Home), false));
    assert!(key(&mut scene, Key::Character("]".into()), false));
    assert!(key(&mut scene, Key::Character("]".into()), false));
    scene.frame(&gpu, Instant::now());
    scene.open_guide(Instant::now());
    scene.frame(&gpu, Instant::now());
    assert!(scene.toggle_settings());
    assert!(!scene.side_pane_is_open(SidePane::Pdf));
    scene.close_settings();
    if scene.side_pane_is_open(SidePane::Guide) {
        scene.toggle_guide(Instant::now());
    }
    settled(&mut scene, &gpu, "long.pdf");
    assert!(scene.drew("p. iii · 3 of 24"), "back at page 3: {}", scene.drawn_text());
}

/// Each page is asked for once: page 1 just opened (the page before the
/// view is page 1 too), and the last page after End.
#[test]
fn each_page_is_asked_for_once() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("once", 2560.0, 1400.0);
    open(&mut scene, "long.pdf");
    scene.pdf_hold(true);
    scene.frame(&gpu, Instant::now());
    let pages = |scene: &Scene| scene.pdf_asked().iter().map(|(p, _)| *p).collect::<Vec<usize>>();
    let asked = pages(&scene);
    assert!(asked.contains(&1), "{asked:?}");
    let mut seen = asked.clone();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), asked.len(), "each page once: {asked:?}");
    assert!(key(&mut scene, Key::Named(NamedKey::End), false));
    scene.frame(&gpu, Instant::now());
    let asked = pages(&scene);
    assert_eq!(asked.iter().filter(|p| **p == 24).count(), 1, "the last page once: {asked:?}");
    // Esc says so, and Just changed no longer reads as if it were open.
    assert!(key(&mut scene, Key::Named(NamedKey::Escape), false));
    assert!(said(&scene).contains("closed") && !said(&scene).contains("Esc back"), "{}", said(&scene));
}

/// The reader has the whole column, as direction A: This link's place
/// too, and What's running folds to one line.
#[test]
fn the_reader_has_the_whole_column() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = reader_scene("room", 2548.0, 1402.0);
    settled(&mut scene, &gpu, "long.pdf");
    assert!(matches!(scene.side_pane_board(), super::super::side_pane::Board::Folded), "What's running folds");
    let side = scene.layout.side.expect("a side panel");
    let r = scene.pdf_rect().expect("the reader's rect");
    assert!(r.h >= side.h * 0.75, "the reader {} of the column's {}", r.h, side.h);
}
