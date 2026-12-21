//! The Files pane's own tests: the rows, the seam's hooks, the bar, the box
//! over the map, contrast. Keys through the App are in
//! `src/app/files_pane_tests.rs`.

use super::super::caps::test_scene;
use super::super::side_pane::{PaneShows, SidePane};
use super::super::*;
use super::draw::{contrasts, EMPTY};
use super::rows_of;
use delve_render::shared_gpu::test_gpu as gpu;
use std::time::Instant;

/// The test library with `b.pdf` (Page B's `file:`, and an `![[b.pdf]]`
/// in Claim), `a.png` and `c.txt` (unlinked), and `extra` more unlinked
/// files.
fn scene(name: &str, w: f32, h: f32, extra: usize) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = test_scene(&format!("fpane-{name}"), w, h);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files/a.png"), vec![1u8; 2048]).unwrap();
    std::fs::write(dir.join("files/b.pdf"), vec![2u8; 3000]).unwrap();
    std::fs::write(dir.join("files/c.txt"), vec![3u8; 10]).unwrap();
    for i in 0..extra {
        std::fs::write(dir.join(format!("files/extra-{i:02}.pdf")), b"x").unwrap();
    }
    std::fs::write(dir.join("pages/pb.md"), "---\ntitle: Page B\nkind: work\nfile: b.pdf\nparents:\n  - topic\n---\nB.\n").unwrap();
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nSee [[Kid]].\n\n![[b.pdf]]\n").unwrap();
    scene.reload();
    (scene, dir)
}

#[test]
fn rows_are_unlinked_first_by_name_then_used_with_their_pages_by_title() {
    let (scene, dir) = scene("rows", 2560.0, 1400.0, 0);
    let rows = rows_of(&scene.graph, &dir);
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["a.png", "c.txt", "b.pdf"]);
    assert_eq!(rows[2].pages, ["claim", "pb"], "both pages, once each, by title");
    assert_eq!(rows[0].size, 2048);
    // A hidden file and a folder aren't listed; no folder, no rows (and none made).
    std::fs::write(dir.join("files/.sync"), b"x").unwrap();
    std::fs::create_dir_all(dir.join("files/sub")).unwrap();
    assert_eq!(rows_of(&scene.graph, &dir).len(), 3);
    let (bare, bare_dir) = test_scene("fpane-bare", 800.0, 600.0);
    assert!(rows_of(&bare.graph, &bare_dir).is_empty());
    assert!(!bare_dir.join("files").exists());
}

/// A used file's second line is its first page's title, "· +N" for more.
#[test]
fn a_used_rows_second_line_names_its_first_page_and_counts_the_rest() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("second", 2560.0, 1400.0, 0);
    assert!(scene.toggle_files(Instant::now()));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("Claim · +1"), "{}", scene.drawn_text());
    assert!(scene.drew("PDF · 3 KB"));
    // An unlinked file's second line: its type in a word (the mock-up's), and its size.
    assert!(scene.drew_where(|m| m == "image · 2 KB"), "{}", scene.drawn_text());
    assert!(scene.drew_where(|m| m.starts_with("txt · ")), "anything else by its extension");
}

/// The seam: open through `side_pane_is_open`, what the pane shows, the
/// room it takes, What's running folded, the notes' keys and ripples off,
/// and its own bank on the bar.
#[test]
fn the_seam_sees_the_files_pane() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("seam", 2560.0, 1400.0, 0);
    assert!(!scene.side_pane_is_open(SidePane::Files));
    assert!(scene.keys_to_notes());
    assert!(scene.toggle_files(Instant::now()));
    assert!(scene.side_pane_is_open(SidePane::Files));
    assert_eq!(scene.pane_shows(), PaneShows::Files);
    assert!(!scene.notes_have_keys(), "the notes have no keys under it");
    assert!(scene.side_pane_room().desk, "it takes This link's place too");
    scene.frame(&gpu, Instant::now());
    let (tag, hints) = scene.side_pane_hints().expect("its hints");
    assert_eq!(tag, "FILES");
    for key in ["↑↓ choose", "Tab next page", "Enter open", "O open folder", "Esc closes"] {
        assert!(hints.contains(key), "{key}: {hints}");
    }
    assert!(!scene.bar_is_map(), "the bar is the pane's, so a map key's cap never fires");
    let labels = scene.cap_labels(caps::Bar::Bottom);
    for cap in ["Enter", "O", "Esc", "Tab"] {
        assert!(labels.iter().any(|l| l == cap), "{cap} in the FILES bank: {labels:?}");
    }
    assert!(!scene.drew("This link"), "This link's place is the pane's");
    scene.close_files();
    assert!(!scene.side_pane_is_open(SidePane::Files));
    assert_eq!(scene.pane_shows(), PaneShows::Notes);
}

/// Every other pane that has the notes' place closes it as it opens, and
/// it closes them; a deep link closes it.
#[test]
fn it_and_every_sibling_pane_shut_each_other_out() {
    let now = Instant::now();
    let (mut scene, _dir) = scene("siblings", 2560.0, 1400.0, 0);
    type Opens = fn(&mut Scene) -> bool;
    let others: [(&str, Opens, SidePane); 4] = [
        ("settings", |s| s.toggle_settings(), SidePane::Settings),
        ("HEALTH", |s| s.toggle_health(Instant::now()), SidePane::Health),
        ("Studio", |s| s.toggle_studio(), SidePane::Studio),
        ("the chat", |s| {
            s.toggle_chat();
            true
        }, SidePane::Chat),
    ];
    for (what, open, pane) in others {
        assert!(scene.toggle_files(now));
        assert!(open(&mut scene), "{what} opens");
        assert!(!scene.side_pane_is_open(SidePane::Files), "{what} closed the files");
        assert!(scene.toggle_files(now), "the files open over {what}");
        assert!(!scene.side_pane_is_open(pane), "and {what} closed");
        scene.close_files();
    }
    scene.toggle_guide(now);
    assert!(scene.toggle_files(now));
    assert_eq!(scene.pane_shows(), PaneShows::Files, "the guide waits under it");
    scene.toggle_guide(now);
    assert!(!scene.side_pane_is_open(SidePane::Files), "F1 brings the guide forward");
    assert!(scene.toggle_files(now));
    scene.apply_deep_link(&delve::deeplink::DeepLink::Page { id: "kid".into(), library: None }, now);
    assert!(!scene.side_pane_is_open(SidePane::Files), "a deep link closes it");
}

/// No side panel (560x480): a box over the map. A click on a row chooses
/// it; anywhere else in the box does nothing more; a click on the map
/// outside it goes to the map. The wheel scrolls its rows.
#[test]
fn in_a_small_window_it_is_a_box_over_the_map() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = scene("box", 560.0, 480.0, 12);
    assert!(scene.layout.side.is_none());
    assert!(scene.toggle_files(now));
    scene.frame(&gpu, now);
    let r = scene.files_rect().expect("the box");
    assert!(r.y < scene.layout.die.bottom(), "over the map");
    assert!(scene.drew("FILES · 15") && scene.drew("MORE BELOW · WHEEL"), "{}", scene.drawn_text());
    // The second row chosen by a click on it.
    let (row, at) = scene.files_pane.as_ref().unwrap().hits[1];
    assert_eq!(at, 1);
    assert!(scene.side_pane_click(row.mid().0, row.mid().1, now));
    assert_eq!(scene.files_chosen().map(|r| r.name.as_str()), Some("c.txt"));
    // Its head: the box's, nothing else.
    assert!(scene.side_pane_click(r.mid().0, r.y + 4.0, now));
    assert_eq!(scene.files_chosen().map(|r| r.name.as_str()), Some("c.txt"));
    // The wheel over it scrolls.
    assert!(scene.side_pane_scroll(side_pane::Wheel::Rows, r.mid().0, r.mid().1, 2.0));
    assert!(scene.files_pane.as_ref().unwrap().scroll > 0.0);
    // Outside the box: not the pane's.
    assert!(!scene.side_pane_click(r.x - 2.0, r.y + 10.0, now) || r.x < 4.0);
    // The rows' text stays inside the box.
    scene.frame(&gpu, now);
    assert!(scene.files_pane.as_ref().unwrap().hits.iter().all(|(h, _)| h.y >= r.y && h.bottom() <= r.bottom()));
}

/// Writing behind it (the start_edit path, as a deep link or a box
/// could take it): the pane gives way.
#[test]
fn writing_closes_it() {
    let (mut scene, _dir) = scene("write", 2560.0, 1400.0, 0);
    assert!(scene.toggle_files(Instant::now()));
    scene.start_edit();
    assert!(scene.edit.is_some());
    assert!(!scene.side_pane_is_open(SidePane::Files));
}

#[test]
fn the_empty_line_draws_with_no_rows() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = test_scene("fpane-empty", 1440.0, 900.0);
    assert!(scene.toggle_files(Instant::now()));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("FILES · 0 · 0 B") && scene.drawn_text().contains(EMPTY), "{}", scene.drawn_text());
    assert!(!scene.drew("UNLINKED") && !scene.drew("USED"), "no headings over no rows");
}

/// The preview (10.2b-3): a used PDF says both its uses; an unlinked
/// file says no page uses it.
#[test]
fn the_preview_says_what_the_chosen_file_is_and_who_uses_it() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = scene("preview", 2560.0, 1400.0, 0);
    assert!(scene.toggle_files(now));
    scene.frame(&gpu, now);
    assert!(scene.drew("Not used by any page") && scene.drew("IMAGE · 2 KB"), "a.png: {}", scene.drawn_text());
    scene.files_choose(2, now);
    scene.frame(&gpu, now);
    // (Wrapped where the pane is narrow: the drawn text, joined.)
    assert!(scene.drawn_text().contains("Used by 2 pages, as a file and in the text"), "b.pdf: {}", scene.drawn_text());
    // (When it came shares the kind and size's line.)
    assert!(scene.drawn_text().contains(" · Added "), "{}", scene.drawn_text());
}

/// In a short window with more rows than fit, the preview drops out and
/// the rows start at the pane's top; in a taller one it's there and the
/// rows start under it.
#[test]
fn in_a_short_window_the_preview_drops_out() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let first_row = |scene: &Scene| scene.files_pane.as_ref().unwrap().hits.iter().map(|(r, _)| r.y).fold(f32::MAX, f32::min);
    let (mut tall, _d1) = scene("preview-tall", 1440.0, 900.0, 12);
    assert!(tall.toggle_files(now));
    tall.frame(&gpu, now);
    assert!(tall.drew("Not used by any page"), "1440x900 has the preview: {}", tall.drawn_text());
    let (mut short, _d2) = scene("preview-short", 1440.0, 700.0, 12);
    assert!(short.toggle_files(now));
    short.frame(&gpu, now);
    assert!(!short.drew("Not used by any page") && !short.drew_where(|m| m.starts_with("Added ")), "1440x700: no preview: {}", short.drawn_text());
    let (top, r) = (first_row(&short), short.files_rect().unwrap());
    assert!(top - r.y < 140.0, "the rows start at the pane's top: {top} in {r:?}");
    let tall_r = tall.files_rect().unwrap();
    assert!(first_row(&tall) - tall_r.y > top - r.y + 60.0, "under the preview at 900");
}

/// The marked rows' edge reads 3:1 and the preview's words 4.5:1 (10.2b-3).
#[test]
fn the_marks_and_the_preview_are_in_the_contrast_list() {
    let registry = crate::themes::Registry::built_in();
    let name = registry.names().into_iter().next().map(String::from).expect("a palette");
    let t = registry.get(&name).and_then(|e| e.theme.clone().ok()).expect("its theme");
    let list = contrasts(&t);
    for what in ["mark: the marked edge", "words: preview name", "words: preview facts"] {
        assert!(list.iter().any(|(w, ..)| w.starts_with(what)), "{what} in {list:#?}");
    }
}

/// The title, rows and tags read 4.5:1, the chosen row's edge and the
/// type marks 3:1, in every built-in palette.
#[test]
fn the_pane_reads_in_every_palette() {
    let registry = crate::themes::Registry::built_in();
    let names: Vec<String> = registry.names().into_iter().map(String::from).collect();
    assert!(names.len() >= 4, "{names:?}");
    for name in names {
        let Some(Ok(t)) = registry.get(&name).map(|e| e.theme.clone()) else { continue };
        let list = contrasts(&t);
        let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
        assert!(low.is_empty(), "{name}: {low:#?}");
    }
}

// ---- PDF 7b (10.2e-2b-2): a file with highlights that no page names ----

/// The test library and `loose.pdf`, which no page names, with a
/// highlights file of two lines; the trash a fake one.
fn highlighted(name: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = scene(name, 2560.0, 1400.0, 0);
    std::fs::write(dir.join("files/loose.pdf"), vec![4u8; 2048]).unwrap();
    std::fs::create_dir_all(dir.join("highlights")).unwrap();
    std::fs::write(dir.join("highlights/loose.pdf.md"), "# Highlights: loose.pdf\n\n- p. 1: First words\n- p. 2: Second words\n").unwrap();
    super::fake_trash(&dir.join("bin"), true);
    scene.reload();
    (scene, dir)
}

/// Del to the open pane, as `key_on` sends it.
fn del(scene: &mut Scene) {
    let paste = || None;
    let k = winit::keyboard::Key::Named(winit::keyboard::NamedKey::Delete);
    let press = super::super::side_pane::PanePress { key: &k, text: None, ctrl: false, shift: false, alt: false, now: Instant::now(), paste: &paste, add: |s: &mut String, t: &str| s.push_str(t) };
    scene.files_key(&press);
}

const KEEPS: &str = "loose.pdf has 2 highlights in highlights/loose.pdf.md (a file with highlights stays: remove that file first to trash it)";

#[test]
fn a_file_with_highlights_no_page_names_is_listed_with_the_used_ones() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = highlighted("hl-rows");
    let rows = rows_of(&scene.graph, &dir);
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["a.png", "c.txt", "b.pdf", "loose.pdf"], "after UNLINKED's rows, with the used ones");
    assert!(scene.toggle_files(Instant::now()));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("2 highlights · no page names it"), "{}", scene.drawn_text());
    assert!(scene.drew("UNLINKED 2") && scene.drew("USED 2"), "{}", scene.drawn_text());
    assert_eq!(scene.drew_times("UNLINKED"), 2, "a.png's and c.txt's tags only: {}", scene.drawn_text());
    assert_eq!(scene.drew_times("PDF · 2 KB"), 1, "loose.pdf's tag is its type and size: {}", scene.drawn_text());
}

#[test]
fn del_refuses_a_file_with_highlights_at_once() {
    let (mut scene, dir) = highlighted("hl-del");
    assert!(scene.toggle_files(Instant::now()));
    scene.files_choose(3, Instant::now());
    assert_eq!(scene.files_chosen().map(|r| r.name.as_str()), Some("loose.pdf"));
    del(&mut scene);
    assert_eq!(scene.said_text(), Some(KEEPS), "refused at once, no Del again");
    del(&mut scene);
    assert_eq!(scene.said_text(), Some(KEEPS));
    assert!(dir.join("files/loose.pdf").is_file(), "it stays in files/");
    // Marked with an unlinked file: both refused.
    scene.files_pane.as_mut().unwrap().marks = ["c.txt".to_string(), "loose.pdf".to_string()].into();
    del(&mut scene);
    assert_eq!(scene.said_text(), Some(format!("{KEEPS} · nothing was trashed").as_str()));
    assert!(dir.join("files/c.txt").is_file() && dir.join("files/loose.pdf").is_file(), "nothing went");
    // The control: an unlinked file with no highlights file still asks.
    scene.files_pane.as_mut().unwrap().marks.clear();
    scene.files_choose(1, Instant::now());
    del(&mut scene);
    assert!(scene.said_text().is_some_and(|s| s.starts_with("Del again sends c.txt")), "{:?}", scene.said_text());
    assert!(dir.join("files/c.txt").is_file());
}

// ---- A: attach the chosen file to a page ----

fn press(scene: &mut Scene, key: winit::keyboard::Key, text: Option<&str>) {
    let paste = || None;
    let now = Instant::now();
    let p = super::super::side_pane::PanePress { key: &key, text, ctrl: false, shift: false, alt: false, now, paste: &paste, add: |s: &mut String, t: &str| s.push_str(t) };
    scene.files_key(&p);
}

fn enter(scene: &mut Scene) {
    press(scene, winit::keyboard::Key::Named(winit::keyboard::NamedKey::Enter), None);
}

fn letter(scene: &mut Scene, c: &str) {
    press(scene, winit::keyboard::Key::Character(c.into()), Some(c));
}

/// A work with no file line, and an aka name.
fn bare_work(dir: &std::path::Path) {
    std::fs::write(dir.join("pages/bare.md"), "---\ntitle: Bare Work\nkind: work\naka: Bare Book\nparents:\n  - topic\n---\nThe book.\n").unwrap();
}

#[test]
fn a_on_a_work_with_no_file_writes_its_file_line() {
    let (mut scene, dir) = scene("attach-file", 2560.0, 1400.0, 0);
    bare_work(&dir);
    scene.reload();
    scene.go("bare", Instant::now(), true);
    assert!(scene.toggle_files(Instant::now()));
    scene.files_choose(1, Instant::now());
    assert_eq!(scene.files_chosen().map(|r| r.name.as_str()), Some("c.txt"));
    letter(&mut scene, "a");
    assert!(scene.files_attaching());
    assert_eq!(scene.side_pane_hints().map(|h| h.0), Some("ATTACH"));
    enter(&mut scene);
    assert!(!scene.files_attaching());
    let page = std::fs::read_to_string(dir.join("pages/bare.md")).unwrap();
    assert!(page.contains("file: c.txt\n"), "{page}");
    assert!(!page.contains("![[c.txt]]"), "a work with no file line gets file:, not an embed");
    assert!(scene.said_text().is_some_and(|s| s.contains("has the file c.txt") && s.contains("Ctrl+Z")), "{:?}", scene.said_text());
    // The same file again: nothing is written.
    let before = page.clone();
    letter(&mut scene, "a");
    enter(&mut scene);
    assert_eq!(std::fs::read_to_string(dir.join("pages/bare.md")).unwrap(), before);
    assert_eq!(scene.said_text(), Some("\"Bare Work\" already names c.txt"));
    scene.undo();
    let undone = std::fs::read_to_string(dir.join("pages/bare.md")).unwrap();
    assert!(!undone.contains("file:"), "{undone}");
}

#[test]
fn a_on_any_other_page_names_the_file_at_the_end_of_its_text() {
    let (mut scene, dir) = scene("attach-text", 2560.0, 1400.0, 0);
    scene.go("claim", Instant::now(), true);
    assert!(scene.toggle_files(Instant::now()));
    scene.files_choose(0, Instant::now());
    letter(&mut scene, "a");
    enter(&mut scene);
    let page = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    assert!(page.contains("![[a.png]]\n"), "{page}");
    assert!(!page.contains("file:"), "a claim keeps the file in its text");
    assert!(page.contains("![[b.pdf]]"), "the embed it had stays");
    // A work that already has a file line takes the new one in its text.
    scene.go("pb", Instant::now(), true);
    letter(&mut scene, "a");
    enter(&mut scene);
    let work = std::fs::read_to_string(dir.join("pages/pb.md")).unwrap();
    assert!(work.contains("file: b.pdf\n") && work.contains("![[a.png]]\n"), "{work}");
}

#[test]
fn the_box_starts_on_the_centre_page_and_an_aka_name_finds_one() {
    let (mut scene, dir) = scene("attach-aka", 2560.0, 1400.0, 0);
    bare_work(&dir);
    scene.reload();
    scene.go("claim", Instant::now(), true);
    assert!(scene.toggle_files(Instant::now()));
    scene.files_choose(1, Instant::now());
    letter(&mut scene, "a");
    assert!(scene.said_text().is_some_and(|s| s.contains("c.txt") && s.contains("centre")), "{:?}", scene.said_text());
    // The centre title is selected, so dictation takes its place.
    assert!(scene.files_ime("Bare Book"));
    enter(&mut scene);
    let page = std::fs::read_to_string(dir.join("pages/bare.md")).unwrap();
    assert!(page.contains("file: c.txt\n"), "{page}");
}

#[test]
fn esc_and_a_missing_name_and_a_page_delve_cannot_write_leave_the_file() {
    let (mut scene, dir) = scene("attach-refuse", 2560.0, 1400.0, 0);
    assert!(scene.toggle_files(Instant::now()));
    scene.files_choose(0, Instant::now());
    letter(&mut scene, "a");
    press(&mut scene, winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape), None);
    assert!(!scene.files_attaching());
    assert_eq!(scene.said_text(), Some("Left a.png unattached"));
    assert!(!std::fs::read_to_string(dir.join("pages/claim.md")).unwrap().contains("a.png"));
    letter(&mut scene, "a");
    assert!(scene.files_ime("zzzz-no-such-page"));
    enter(&mut scene);
    assert!(scene.files_attaching(), "a name no page has keeps the box");
    assert_eq!(scene.said_text(), Some("No page by that name"));
    press(&mut scene, winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape), None);
    scene.go("library", Instant::now(), true);
    letter(&mut scene, "a");
    enter(&mut scene);
    assert!(scene.files_attaching());
    assert!(scene.said_text().is_some_and(|s| s.contains("Ctrl+Alt+O")), "{:?}", scene.said_text());
    assert!(dir.join("files/a.png").is_file());
}

#[test]
fn the_attach_box_draws_the_centre_title() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("attach-draw", 2560.0, 1400.0, 0);
    scene.go("pb", Instant::now(), true);
    assert!(scene.toggle_files(Instant::now()));
    letter(&mut scene, "a");
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("ATTACH") && scene.drew("Page B"), "{}", scene.drawn_text());
}
