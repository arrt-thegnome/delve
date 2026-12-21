//! The Files pane (10.2b-2) through the App: keys through `App::key_in`,
//! what's drawn from `scene.frame()`, and what Enter and O queue for the
//! system app (recorded, never a real app).

use super::page_mode_tests::{ctrl, key_with, named, typed};
use super::*;

/// The test library with `b.pdf` (Page B's `file:`), `a.png` and `c.txt`
/// (no page names them) in `files/`: 3,000, 2,048 and 10 bytes.
fn files_app(name: &str, w: f32, h: f32) -> (App, delve::testdir::TestDir) {
    let (mut app, dir) = app(&format!("fp-{name}"), w, h);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files/a.png"), vec![1u8; 2048]).unwrap();
    std::fs::write(dir.join("files/b.pdf"), vec![2u8; 3000]).unwrap();
    std::fs::write(dir.join("files/c.txt"), vec![3u8; 10]).unwrap();
    std::fs::write(dir.join("pages/pb.md"), "---\ntitle: Page B\nkind: work\nfile: b.pdf\nparents:\n  - topic\n---\nB's text.\n").unwrap();
    app.scene.reload();
    (app, dir)
}

fn ctrl_shift_f(app: &mut App) {
    key_with(app, Key::Character("F".into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
}

/// Where each of `words` was drawn, each after the one before, in the
/// last frame's order (10.2b-3: the preview above the rows names the
/// chosen file first).
fn order(app: &App, words: &[&str]) -> Vec<usize> {
    let text = app.scene.drawn_text();
    let mut from = 0;
    words
        .iter()
        .map(|w| {
            let at = from + text[from..].find(w).unwrap_or_else(|| panic!("{w} wasn't drawn after {from}: {text}"));
            from = at + w.len();
            at
        })
        .collect()
}

fn ascending(at: &[usize]) -> bool {
    at.windows(2).all(|p| p[0] < p[1])
}

#[test]
fn ctrl_shift_f_opens_the_files_pane_and_again_closes_it() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = files_app("key", 2560.0, 1400.0);
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew("FILES · 3"));
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("FILES · 3"), "the pane is open: {}", app.scene.drawn_text());
    assert!(app.scene.drew("ESC: CLOSE"));
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew("FILES · 3"), "closed again");
}

#[test]
fn the_files_cap_in_open_does_what_its_key_does() {
    let Some(gpu) = gpu() else { return };
    // (Wider than 2560: there the cap would take the keys to two rows, so it
    // isn't drawn; `panel.rs`, the_files_cap_never_moves_the_other_keys.)
    let (mut app, _dir) = files_app("cap", 3400.0, 1400.0);
    app.scene.set_deck_expanded(true);
    super::click_cap(&mut app, &gpu, scene::caps::Bar::Bottom, "Ctrl+Shift+F");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("FILES · 3"), "the cap opened it");
    // Its own bank has the keys now; Esc's cap closes it.
    super::click_cap(&mut app, &gpu, scene::caps::Bar::Bottom, "Esc");
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew("FILES · 3"));
    super::click_cap(&mut app, &gpu, scene::caps::Bar::Bottom, "Ctrl+Shift+F");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("FILES · 3"), "and again");
}

/// While writing, Ctrl+F still finds in the text, and Ctrl+Shift+F does
/// nothing (neither find nor the pane: `![[` is how a file goes in).
#[test]
fn while_writing_ctrl_shift_f_does_nothing_and_ctrl_f_still_finds() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = files_app("writing", 2560.0, 1400.0);
    app.scene.start_edit();
    assert!(app.scene.edit.is_some());
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.edit_find_open(), "Ctrl+Shift+F isn't find");
    assert!(!app.scene.drew("FILES · 3"), "nor the pane");
    assert!(app.scene.edit.is_some(), "still writing");
    ctrl(&mut app, "f");
    assert!(app.scene.edit_find_open(), "Ctrl+F finds");
    // In the find bar too: Ctrl+Shift+F doesn't start it again or type.
    ctrl_shift_f(&mut app);
    assert!(app.scene.edit_find_open() && app.scene.edit.is_some());
}

#[test]
fn rows_list_the_unlinked_files_first_then_the_used_ones() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = files_app("rows", 2560.0, 1400.0);
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    // 5,058 bytes in all.
    assert!(app.scene.drew("FILES · 3 · 5 KB"), "{}", app.scene.drawn_text());
    // (A line break may split it: the drawn text, joined.)
    assert!(app.scene.drawn_text().contains("Files in this library's files/ folder. Not in git: they sync apart."), "{}", app.scene.drawn_text());
    let at = order(&app, &["UNLINKED 2", "a.png", "c.txt", "USED 1", "b.pdf"]);
    assert!(ascending(&at), "unlinked first, then used: {at:?}");
    assert!(app.scene.drew("no page names them") && app.scene.drew("by name"));
    // Right tags: UNLINKED, or TYPE · SIZE; under a used one its page.
    assert_eq!(app.scene.drew_times("UNLINKED"), 2, "{}", app.scene.drawn_text());
    assert!(app.scene.drew("PDF · 3 KB"));
    // An unlinked file's second line: its type in a word (the mock-up's
    // "image"; anything not an image, video, audio or PDF by extension).
    assert!(app.scene.drew("image · 2 KB") && app.scene.drew("txt · 10 B"), "an unlinked file's second line");
}

#[test]
fn choosing_a_row_moves_the_map_to_its_page_and_an_unlinked_one_leaves_it() {
    let Some(_gpu) = gpu() else { return };
    let (mut app, _dir) = files_app("follow", 2560.0, 1400.0);
    ctrl_shift_f(&mut app);
    assert_eq!(app.scene.focus, "claim", "a.png, unlinked, is chosen: the map stays");
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.focus, "claim", "c.txt: unlinked, the map stays");
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.focus, "pb", "b.pdf: the map goes to Page B");
    named(&mut app, NamedKey::ArrowUp);
    assert_eq!(app.scene.focus, "pb", "back on c.txt: the map stays where it is");
}

#[test]
fn tab_goes_to_the_chosen_files_next_page_and_wraps() {
    let Some(_gpu) = gpu() else { return };
    let (mut app, dir) = app("fp-tab", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    std::fs::write(dir.join("files/d.pdf"), b"d").unwrap();
    std::fs::write(dir.join("pages/pd1.md"), "---\ntitle: D one\nkind: work\nfile: d.pdf\nparents:\n  - topic\n---\nOne.\n").unwrap();
    std::fs::write(dir.join("pages/pd2.md"), "---\ntitle: D two\nparents:\n  - topic\n---\nTwo.\n\n![[d.pdf]]\n").unwrap();
    app.scene.reload();
    ctrl_shift_f(&mut app);
    assert_eq!(app.scene.focus, "pd1", "the map goes to the file's first page");
    named(&mut app, NamedKey::Tab);
    assert_eq!(app.scene.focus, "pd2", "Tab: its next page");
    named(&mut app, NamedKey::Tab);
    assert_eq!(app.scene.focus, "pd1", "and round to the first");
}

#[test]
fn enter_opens_the_chosen_file_and_o_opens_the_folder() {
    let Some(_gpu) = gpu() else { return };
    let (mut app, dir) = files_app("open", 2560.0, 1400.0);
    ctrl_shift_f(&mut app);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.opened_urls, vec![dir.join("files/b.pdf").display().to_string()], "b.pdf's full path");
    typed(&mut app, "o");
    assert_eq!(app.opened_urls.last(), Some(&dir.join("files").display().to_string()), "the files/ folder");
}

#[test]
fn esc_closes_and_a_page_naming_a_file_moves_it_to_used_on_reload() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = files_app("reload", 2560.0, 1400.0);
    ctrl_shift_f(&mut app);
    // a.png is chosen; a page edit names it.
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nSee [[Kid]].\n\n![[a.png]]\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    let at = order(&app, &["UNLINKED 1", "c.txt", "USED 2", "a.png", "b.pdf"]);
    assert!(ascending(&at), "a.png moved to USED: {at:?}");
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.opened_urls, vec![dir.join("files/a.png").display().to_string()], "the same file is still chosen");
    named(&mut app, NamedKey::Escape);
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew("FILES · 3"), "Esc closed it");
}

#[test]
fn an_empty_files_folder_and_no_folder_both_say_so() {
    let Some(gpu) = gpu() else { return };
    let empty = "No files in files/ yet. Paste one while writing, or use delve files add.";
    let (mut app, dir) = app("fp-empty", 2560.0, 1400.0);
    std::fs::create_dir_all(dir.join("files")).unwrap();
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("FILES · 0") && app.scene.drawn_text().contains(empty), "{}", app.scene.drawn_text());
    let (mut none, dir) = super::app("fp-none", 2560.0, 1400.0);
    ctrl_shift_f(&mut none);
    none.scene.frame(&gpu, Instant::now());
    assert!(none.scene.drawn_text().contains(empty));
    assert!(!dir.join("files").exists(), "opening it doesn't make the folder");
}

/// The longest name `files/` can hold (200 bytes, `files::NAME_RULE`; a
/// 300-character name can't be a file there) ends in "…" in its row in
/// the small window's box.
#[test]
fn a_long_name_ends_in_an_ellipsis_at_560() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = files_app("long", 560.0, 480.0);
    let long = format!("{}.pdf", "a".repeat(196));
    std::fs::write(dir.join("files").join(&long), b"x").unwrap();
    app.scene.reload();
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("FILES · 4"), "the box over the map: {}", app.scene.drawn_text());
    assert!(app.scene.drew_where(|m| m.starts_with("aaaa") && m.ends_with('…')), "cut with an ellipsis");
    assert!(!app.scene.drew(&long), "never whole");
}

// ---- the modes it shares the panel with (panes.md, retro 2026-12-11) ----

/// Ctrl+E while it's open: the pane gives way and writing starts; what's
/// typed goes into the text, never the pane.
#[test]
fn writing_closes_the_pane_and_typing_goes_to_the_text() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = files_app("ctrl-e", 2560.0, 1400.0);
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("FILES · 3"));
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some(), "writing: {:?}", app.scene.said_text());
    for c in ["l", "t", "o"] {
        typed(&mut app, c);
    }
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew("FILES · 3"), "the pane gave way");
    assert!(app.scene.edit.as_ref().is_some_and(|e| e.text().contains("lto")), "typing went into the text");
    assert!(app.opened_urls.is_empty(), "O opened nothing");
}

#[test]
fn the_pane_draws_in_the_page_window_when_that_has_the_side_panel() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = files_app("page-window", 2560.0, 1400.0);
    app.scene.open_page_window(720.0, 1280.0, 1.0);
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(!app.scene.drew("FILES · 3"), "not in the main window");
    app.scene.page_frame(&gpu, Instant::now());
    assert!(app.scene.drew("FILES · 3"), "in the page window");
    app.scene.close_page_window();
}

/// The chat, the settings and HEALTH each take the pane's place.
#[test]
fn another_side_pane_takes_its_place() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = files_app("others", 2560.0, 1400.0);
    for (what, key) in [("the chat", "j"), ("the settings", ","), ("HEALTH", "g")] {
        ctrl_shift_f(&mut app);
        app.scene.frame(&gpu, Instant::now());
        assert!(app.scene.drew("FILES · 3"), "{what}: open first");
        ctrl(&mut app, key);
        app.scene.frame(&gpu, Instant::now());
        assert!(!app.scene.drew("FILES · 3"), "{what} took its place");
        // Close what opened.
        ctrl(&mut app, key);
    }
}

/// More rows than fit at 1440x700: MORE BELOW, until ↓ reaches the last,
/// which then shows whole.
#[test]
fn a_short_window_scrolls_to_the_last_row() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = files_app("short", 1440.0, 700.0);
    for i in 0..20 {
        std::fs::write(dir.join(format!("files/extra-{i:02}.pdf")), b"x").unwrap();
    }
    app.scene.reload();
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("MORE BELOW · WHEEL"), "{}", app.scene.drawn_text());
    for _ in 0..30 {
        named(&mut app, NamedKey::ArrowDown);
    }
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("b.pdf"), "the last row shows");
    assert!(!app.scene.drew("MORE BELOW"), "scrolled to the end");
}

/// The centre moves while it's open: the rows stay, and the chosen one is
/// still the one Enter opens.
#[test]
fn the_centre_moving_keeps_the_chosen_row() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = files_app("centre", 2560.0, 1400.0);
    ctrl_shift_f(&mut app);
    named(&mut app, NamedKey::ArrowDown);
    app.scene.go("topic", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("FILES · 3"));
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.opened_urls, vec![dir.join("files/c.txt").display().to_string()]);
}

/// The everyday window (2548x1402): the title and every row whole, no
/// MORE BELOW.
#[test]
fn the_everyday_window_shows_every_row() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = files_app("everyday", 2548.0, 1402.0);
    ctrl_shift_f(&mut app);
    app.scene.frame(&gpu, Instant::now());
    for words in ["FILES · 3 · 5 KB", "a.png", "b.pdf", "c.txt", "Page B"] {
        assert!(app.scene.drew(words), "{words}: {}", app.scene.drawn_text());
    }
    assert!(!app.scene.drew("MORE BELOW"));
}
