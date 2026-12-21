//! File chips in the text (10.2a-3): what's drawn, a click on one, the
//! `![[` pick list on files, and the chips' contrast. Drawn from
//! `scene.frame()`, never from the pieces alone.

use std::time::Instant;

use super::super::caps::test_scene;
use super::super::tests::gpu;
use super::*;

/// A 300-character file name, for the cut test.
fn long_name() -> String {
    format!("{}.pdf", "a".repeat(296))
}

/// The test library's Claim as a work page: `file: a.pdf`, then a
/// paragraph, `![[b.pdf]]`, a paragraph, `![[gone.png]]` (in no
/// `files/`), and `![[LONG]]` (longer than a file name can be, so missing
/// too); `files/` holds a.pdf (2 KB) and b.pdf.
fn chips_scene(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = test_scene(&format!("chips-{name}"), w, h);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files/a.pdf"), vec![b'x'; 2048]).unwrap();
    std::fs::write(dir.join("files/b.pdf"), b"%PDF-1.4 b").unwrap();
    let claim = format!(
        "---\ntitle: Claim\nkind: claim\nfile: a.pdf\nparents:\n  - topic\nchildren:\n  - kid\n---\nFirst paragraph of the text.\n\n![[b.pdf]]\n\nSecond paragraph.\n\n![[gone.png]]\n\n![[{}]]\n",
        long_name()
    );
    std::fs::write(dir.join("pages/claim.md"), claim).unwrap();
    scene.reload();
    scene.go("claim", Instant::now(), false);
    (scene, dir)
}

fn chip<'a>(chips: &'a [(Rect, String, bool, bool)], name: &str) -> &'a (Rect, String, bool, bool) {
    chips.iter().find(|c| c.1 == name).unwrap_or_else(|| panic!("no chip for {name}: {chips:?}"))
}

#[test]
fn a_file_line_draws_a_chip_above_the_first_paragraph() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = chips_scene("file-line", 2560.0, 1400.0);
    scene.frame(&gpu, Instant::now());
    let chips = scene.test_chips();
    let (rect, _, present, file_line) = chip(&chips, "a.pdf").clone();
    assert!(present && file_line, "a.pdf is in files/ and is the work's file");
    // Its name and its kind line are drawn, as words, not the line as written.
    assert!(scene.drew("a.pdf"), "{}", scene.drawn_text());
    assert!(scene.drew("PDF · 2 KB · the work's file"), "{}", scene.drawn_text());
    // Its ring and ground are drawn round it: a quad of the chip's size.
    let quads = scene.frame(&gpu, Instant::now());
    let s = scene.scale;
    assert!(
        quads.iter().any(|q| (q.rect[0] - rect.x * s).abs() < 1.5 && (q.rect[1] - rect.y * s).abs() < 1.5 && (q.rect[2] - rect.w * s).abs() < 1.5 && (q.rect[3] - rect.h * s).abs() < 1.5),
        "a quad the chip's size at {rect:?}"
    );
    // Above the first paragraph: the first piece that isn't a chip is under it.
    let first_text = scene.test_piece_rects().into_iter().find(|r| !chips.iter().any(|c| (c.0.y - r.y).abs() < 1.0 || c.0.contains(r.x + 1.0, r.y + 1.0))).expect("the text's pieces");
    assert!(rect.bottom() <= first_text.y, "the chip {rect:?} is above the first paragraph {first_text:?}");
}

#[test]
fn an_embed_draws_a_chip_where_its_line_is_and_a_missing_one_says_so() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = chips_scene("embed", 2560.0, 1400.0);
    scene.frame(&gpu, Instant::now());
    let chips = scene.test_chips();
    let file = chip(&chips, "a.pdf").0;
    let (b, _, present, file_line) = chip(&chips, "b.pdf").clone();
    assert!(present && !file_line);
    assert!(b.y > file.bottom(), "b.pdf's chip is in the text, under the file's");
    assert!(scene.drew("PDF · 10 B"), "b.pdf's kind line, with no \"the work's file\": {}", scene.drawn_text());
    assert!(!scene.drew("![[b.pdf]]"), "the line as written isn't drawn");
    let (gone, _, present, _) = chip(&chips, "gone.png").clone();
    assert!(!present, "gone.png isn't in files/");
    assert!(gone.y > b.bottom(), "in reading order");
    assert!(scene.drew("MISSING: not in files/"), "the MISSING words, whole or cut: {}", scene.drawn_text());
    // Whole in page mode's wider column at 2560.
    assert!(scene.open_page_mode());
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew(MISSING), "the MISSING words whole in page mode at 2560: {}", scene.drawn_text());
}

#[test]
fn a_long_name_is_cut_inside_its_chip_at_560() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = chips_scene("long", 560.0, 480.0);
    // At 560 the text is under the map: page mode shows it.
    scene.open_page_mode();
    scene.frame(&gpu, Instant::now());
    scene.scroll_notes(f32::INFINITY);
    scene.frame(&gpu, Instant::now());
    let chips = scene.test_chips();
    let (rect, ..) = chip(&chips, &long_name()).clone();
    assert!(rect.right() <= 560.0, "the chip fits the window: {rect:?}");
    assert!(scene.drew_where(|m| m.starts_with("aaaa") && m.ends_with('…')), "the name ends in …: {}", scene.drawn_text());
    assert!(!scene.drew(&long_name()), "never whole");
}

#[test]
fn a_click_on_a_chip_opens_its_file_and_a_missing_one_says_why() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = chips_scene("click", 2560.0, 1400.0);
    let now = Instant::now() + std::time::Duration::from_secs(2);
    scene.frame(&gpu, now);
    let chips = scene.test_chips();
    let (x, y) = chip(&chips, "b.pdf").0.mid();
    scene.click(x, y, now);
    // (A stand-in, not a real PDF: the reader can't open it, so the system app.)
    scene.pdf_wait();
    assert_eq!(scene.take_open_file(), Some(dir.join("files").join("b.pdf")), "the full path is queued for the system app");
    assert_eq!(scene.focus, "claim", "the map stays");
    let (x, y) = chip(&chips, "gone.png").0.mid();
    scene.click(x, y, now);
    assert_eq!(scene.take_open_file(), None, "nothing opens");
    assert_eq!(scene.said_text(), Some("gone.png isn't in files/ on this machine"));
}

#[test]
fn chips_draw_in_page_mode_and_the_page_window() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = chips_scene("places", 2560.0, 1400.0);
    assert!(scene.open_page_mode());
    scene.frame(&gpu, Instant::now());
    assert!(scene.test_chips().iter().any(|c| c.1 == "b.pdf"), "page mode");
    scene.close_page_mode();
    scene.open_page_window(1000.0, 1200.0, 1.0);
    scene.frame(&gpu, Instant::now());
    scene.page_frame(&gpu, Instant::now());
    assert!(scene.drew("b.pdf"), "the page window: {}", scene.drawn_text());
}

/// Typing `![[` while writing opens the pick list on `files/`, unlinked
/// first; `[[` still lists pages; choosing writes `![[NAME]]`.
#[test]
fn the_pick_list_after_a_bang_lists_files_unlinked_first() {
    let (mut scene, dir) = chips_scene("pick", 2560.0, 1400.0);
    std::fs::write(dir.join("files/c-unlinked.pdf"), b"c").unwrap();
    scene.start_edit();
    scene.edit_with(|e, t| e.cursor_to(t, 0, 0));
    scene.edit_with(|e, t| e.insert(t, "![["));
    assert!(scene.pick_open());
    let names: Vec<String> = scene.pick_results().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names.first().map(String::as_str), Some("c-unlinked.pdf"), "unlinked first: {names:?}");
    assert!(names.contains(&"a.pdf".to_string()) && names.contains(&"b.pdf".to_string()), "{names:?}");
    assert!(!names.contains(&"kid".to_string()), "files, not pages: {names:?}");
    scene.edit_with(|e, t| e.insert(t, "b."));
    let names: Vec<String> = scene.pick_results().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, vec!["b.pdf".to_string()], "narrowed as typed");
    assert!(scene.pick_enter());
    let text = scene.edit.as_ref().unwrap().text();
    assert!(text.starts_with("![[b.pdf]]"), "{text:?}");
    // `[[` still lists pages.
    scene.edit_with(|e, t| e.insert(t, " [[Ki"));
    let ids: Vec<String> = scene.pick_results().into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, vec!["kid".to_string()]);
}

#[test]
fn an_empty_files_folder_says_how_to_add_one() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = chips_scene("pick-none", 2560.0, 1400.0);
    for name in ["a.pdf", "b.pdf"] {
        std::fs::remove_file(dir.join("files").join(name)).unwrap();
    }
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, "![["));
    assert!(scene.pick_open() && scene.pick_results().is_empty());
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("No files in files/ yet. Paste one, or use delve files add"), "{}", scene.drawn_text());
}

/// Review of 10.2a-3: a code example that reads `![[b.pdf]]` (inline code
/// alone in a paragraph, as `delve import` wrote embeds, and a fenced
/// block) stays words, and the real line under them is the chip.
#[test]
fn a_code_example_never_takes_a_chips_place() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = test_scene("chips-code", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files/b.pdf"), b"b").unwrap();
    let claim = "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\n`![[b.pdf]]`\n\n```\n![[b.pdf]]\n```\n\nMiddle paragraph.\n\n![[b.pdf]]\n";
    std::fs::write(dir.join("pages/claim.md"), claim).unwrap();
    scene.reload();
    scene.go("claim", Instant::now(), false);
    scene.frame(&gpu, Instant::now());
    let chips = scene.test_chips();
    assert_eq!(chips.len(), 1, "one real line, one chip: {chips:?}");
    let rects = scene.test_piece_rects();
    let last = rects.iter().map(|r| r.y).fold(f32::MIN, f32::max);
    assert!((chips[0].0.y - last).abs() < 1.0, "the chip is the last block, the real line: {chips:?} {rects:?}");
}

/// Review of 10.2a-3 (round 2): selecting a chip and copying gives its
/// line as written, `file: a.pdf` and `![[b.pdf]]`, with no hidden mark.
#[test]
fn copying_a_chip_copies_its_line_as_written() {
    use super::super::text_select::TextPos;
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = chips_scene("copy", 2560.0, 1400.0);
    scene.frame(&gpu, Instant::now());
    let chip_blocks: Vec<(usize, usize, usize)> = scene.notes.as_ref().unwrap().pieces.iter().enumerate().filter(|(_, p)| p.chip.is_some()).map(|(i, p)| (i, p.lines.len() - 1, p.lines.last().unwrap().text.len())).collect();
    let mut copied = Vec::new();
    for (block, line, byte) in chip_blocks.into_iter().take(2) {
        scene.notes.as_mut().unwrap().select.select_range(TextPos { block, line: 0, byte: 0 }, TextPos { block, line, byte });
        assert!(scene.copy_text_selection());
        copied.push(scene.copied.take().unwrap_or_default());
    }
    assert_eq!(copied, vec!["file: a.pdf".to_string(), "![[b.pdf]]".to_string()]);
    assert!(copied.iter().all(|c| !c.contains('\u{2060}')));
}

/// Review of 10.2a-3 (round 2): a name in `files/` whose `![[name]]` line
/// couldn't read back (a bracket in it, put there by a file manager) isn't
/// offered by the `![[` pick list.
#[test]
fn the_pick_list_offers_only_names_a_file_line_can_hold() {
    let (mut scene, dir) = chips_scene("pick-brackets", 2560.0, 1400.0);
    std::fs::write(dir.join("files/Smith [2019].pdf"), b"s").unwrap();
    std::fs::write(dir.join("files/Smith (2020).pdf"), b"s").unwrap();
    scene.start_edit();
    scene.edit_with(|e, t| e.cursor_to(t, 0, 0));
    scene.edit_with(|e, t| e.insert(t, "![[Smi"));
    let names: Vec<String> = scene.pick_results().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, vec!["Smith (2020).pdf".to_string()]);
}

/// The chip's words read 4.5:1 and its ring 3:1 against the panel, in
/// every built-in theme.
#[test]
fn chips_read_in_every_palette() {
    let registry = crate::themes::Registry::built_in();
    let names: Vec<String> = registry.names().into_iter().map(String::from).collect();
    assert!(names.len() >= 4, "{names:?}");
    for name in names {
        let Some(Ok(t)) = registry.get(&name).map(|e| e.theme.clone()) else { continue };
        let list = contrasts(&t);
        assert!(list.len() >= 6, "{name}: every word and the ring are checked");
        let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
        assert!(low.is_empty(), "{name}: {low:#?}");
    }
}
