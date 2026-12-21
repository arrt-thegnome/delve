use super::*;
use crate::{agents, graph};
use crate::plex::{Group, Selection};
use crate::scene::Mode;

// Polish 9.5c: a held key writes once.
#[path = "held_tests.rs"]
mod held_tests;

// 9.6b: the welcome screen.
#[path = "welcome_tests.rs"]
mod welcome_tests;

// Polish 5d: page mode.
#[path = "page_mode_tests.rs"]
mod page_mode_tests;

// One click to a debrief, and one decision target (beside the debrief's own tests).
#[path = "../scene/debrief_pane/entry_tests.rs"]
mod debrief_entry_tests;

// Polish 5e: page mode in every window and pane.
#[path = "page_mode_panes_tests.rs"]
mod page_mode_panes_tests;

// Polish 5f: what moves page mode's centre.
#[path = "page_mode_centre_tests.rs"]
mod page_mode_centre_tests;

// Polish 5g: page mode's links column, wider and with its sources.
#[path = "page_mode_links_tests.rs"]
mod page_mode_links_tests;

// 10.1c: LIKE THIS, the pages closest in meaning.
#[path = "like_this_tests.rs"]
mod like_this_tests;

// 10.2a-3: library files in the window (paste, `![[`, a chip's click).
#[path = "files_tests.rs"]
mod files_tests;

// 10.7b: drag-and-drop files onto pages (map, page mode, page window).
#[path = "file_drop_tests.rs"]
mod file_drop_tests;

// 10.10a-2a: .bib and .ris files dropped on a page, or imported from the
// Command Palette, become work pages under it.
#[path = "file_drop_ingest_tests.rs"]
mod file_drop_ingest_tests;

// 10.10a-2b: a DOI or ISBN looked up from the add box (a fake fetcher).
#[path = "lookup_tests.rs"]
mod lookup_tests;

// 10.10b-1b: Ctrl+Shift+W reads a work's link in the reader pane (a fake fetcher).
#[path = "web_read_tests.rs"]
mod web_read_tests;

// 10.10b-2d-1: C in the reader keeps a copy off the loop (a fake printer).
#[path = "web_keep_tests.rs"]
mod web_keep_tests;

// 10.2b-2: the Files pane (Ctrl+Shift+F).
#[path = "files_pane_tests.rs"]
mod files_pane_tests;

// 9.7b: Keys 1 (K1–K3, K5–K7).
#[path = "keys_1_tests.rs"]
mod keys_1_tests;

// 10.2b-3: the Files pane's actions (marks, F2, the preview).
#[path = "files_actions_tests.rs"]
mod files_actions_tests;
#[path = "files_trash_tests.rs"]
mod files_trash_tests;

// 10.2c-2: the PDF reader in the side pane, its keys through `key_in`.
#[path = "pdf_reader_tests.rs"]
mod pdf_reader_tests;
#[path = "../scene/pdf_cover/tests.rs"]
mod pdf_cover_tests;
#[path = "../scene/pdf_cover/tests_rail.rs"]
mod pdf_cover_rail_tests;
// 10.2e-1: selecting a PDF's text, Ctrl+C and Esc through `key_in`.
#[path = "pdf_select_tests.rs"]
mod pdf_select_tests;
// 10.2e-2b-1: H keeps the selection as a highlight, Ctrl+Z through `key_in`.
#[path = "pdf_marks_tests.rs"]
mod pdf_marks_tests;
// 10.2e-3: click highlight to select, Del to remove, N margin notes.
#[path = "../scene/pdf_pane/tests_notes.rs"]
mod pdf_notes_tests;
// 10.2e-4a: E Extract to Claim from a selected highlight.
#[path = "../scene/pdf_pane/tests_extract.rs"]
mod pdf_extract_tests;
#[path = "../scene/pdf_pane/tests_cite_jump.rs"]
mod pdf_cite_jump_tests;
// 10.2c-4: Ctrl+F in-PDF find.
#[path = "../scene/pdf_pane/tests_find.rs"]
mod pdf_find_tests;
// 10.7a: winit 0.31 (wake-ups, the window's life, drop, pointer, dictation).
#[path = "winit031_tests.rs"]
mod winit031_tests;
// 10.9a: new-user test mode (`delve --fresh [DIR]`, TEST pill, Command Palette launcher).
#[path = "fresh_tests.rs"]
mod fresh_tests;
// 10.9b-1: Library Hub store, top-bar chip, Ctrl+P & switch/new-window plumbing.
#[path = "library_hub_tests.rs"]
mod library_hub_tests;

#[test]
fn only_pages_are_committed_for_agents() {
    let folders = [PathBuf::from("/l/pages"), PathBuf::from("/l/thoughts")];
    assert!(is_page_path(Path::new("/l/pages/a.md"), &folders));
    assert!(is_page_path(Path::new("/l/thoughts/a.md"), &folders));
    assert!(!is_page_path(Path::new("/l/README.md"), &folders));
    assert!(!is_page_path(Path::new("/l/pages/sub/a.md"), &folders));
    assert!(!is_page_path(Path::new("/l/pages/a.txt"), &folders));
    assert!(!is_page_path(Path::new("/elsewhere/pages/a.md"), &folders));
    // The library's trash list goes with an agent's pages (10.2a-2: its
    // `delve files add` can take a name off it).
    assert!(is_page_path(Path::new("/l/files-gone.txt"), &folders));
    assert!(!is_page_path(Path::new("/l/pages/files-gone.txt"), &folders));
    assert!(!is_page_path(Path::new("/elsewhere/files-gone.txt"), &folders));
}

#[test]
fn dictation_and_typing_fill_the_box() {
    let mut q = String::new();
    add_text(&mut q, " macy conferences");
    add_text(&mut q, " who\nattended  them");
    assert_eq!(q, "macy conferences who attended them");
    let mut typed = String::from("macy");
    for c in [" ", "x", " ", " "] {
        add_text(&mut typed, c);
    }
    assert_eq!(typed, "macy x ", "a typed space is kept, a second one isn't");
    add_text(&mut typed, "\u{7}y");
    assert_eq!(typed, "macy x y");
}

// ---- the key caps on the bars: a click is the key ----

use delve_render::shared_gpu::test_gpu as gpu;

/// A window's App without a window, on the test library (no sync: it
/// isn't a git repo), at `w`x`h`.
fn app(name: &str, w: f32, h: f32) -> (App, delve::testdir::TestDir) {
    let (scene, dir) = scene::caps::test_scene(name, w, h);
    app_of(scene, dir)
}

/// A window's App without a window, on `scene` (built on `test_scene`).
fn app_of(scene: Scene, dir: delve::testdir::TestDir) -> (App, delve::testdir::TestDir) {
    let sync = sync::Sync::new(&dir, Instant::now());
    (App::new(scene, sync, None), dir)
}

// ---- the page window (Dec 2 2026) ----

/// The test library's Claim with notes long enough to scroll in a
/// small page window, and the page window open at `pw`x`ph`.
fn page_app(name: &str, w: f32, h: f32, pw: f32, ph: f32) -> (App, delve::testdir::TestDir) {
    let (mut app, dir) = app(name, w, h);
    let body: String = (0..60).map(|i| format!("Line {i} of the notes, long enough to wrap in the window.\n\n")).collect();
    std::fs::write(dir.join("pages/claim.md"), format!("---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\n{body}")).unwrap();
    app.scene.reload();
    app.scene.open_page_window(pw, ph, 1.0);
    (app, dir)
}

/// Moving on the map (Enter, Backspace, a click) changes the page
/// window's title; selecting a cell (arrows) changes This link there.
#[test]
fn the_page_window_follows_the_map() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = page_app("page-follow", 1440.0, 900.0, 720.0, 1280.0);
    assert!(app.scene.page_open());
    app.scene.page_frame(&gpu, Instant::now());
    assert!(app.scene.drew("Claim") && app.scene.drew("Select a cell"), "the page window shows Claim, no link selected");
    // ↓ selects the child: This link in the page window is its link.
    app.key_from(Win::Main, &Key::Named(NamedKey::ArrowDown), None);
    assert_eq!(app.scene.selection, Selection::Cell(Group::Children, 0));
    app.scene.page_frame(&gpu, Instant::now());
    assert!(!app.scene.drew("Select a cell") && (app.scene.drew("THIS LINK") || app.scene.drew("This link")) && app.scene.drew("Kid"), "This link: the child's");
    // Enter goes to it: the page window's title is Kid's.
    app.key_from(Win::Main, &Key::Named(NamedKey::Enter), None);
    assert_eq!(app.scene.focus, "kid");
    app.scene.page_frame(&gpu, Instant::now());
    assert!(app.scene.drew("Kid") && !app.scene.drew("Line 0 of the notes"), "the page window follows Enter");
    // Backspace comes back.
    app.key_from(Win::Main, &Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.focus, "claim");
    app.scene.page_frame(&gpu, Instant::now());
    assert!(app.scene.drew("Claim"), "the page window follows Backspace");
    // A click on the jump's cell in the main window goes there.
    app.scene.frame(&gpu, Instant::now());
    let cell = app.scene.layout.group(Group::Jumps).and_then(|g| g.cells.first().map(|(_, r)| *r)).expect("the jump's cell");
    app.cursor = (cell.x + cell.w / 2.0, cell.y + cell.h / 2.0);
    app.scene.point_at(app.cursor.0, app.cursor.1);
    app.mouse_down();
    assert!(!app.mouse_up());
    assert_eq!(app.scene.focus, "jump");
    app.scene.page_frame(&gpu, Instant::now());
    assert!(app.scene.drew("Jump"), "the page window follows a click");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A key pressed while the page window has the keyboard does what it
/// does in the main window: Tab gives the keys to the notes, ↓ and ↑
/// scroll them. Ctrl+Shift+P toggles the page window and keeps it.
#[test]
fn keys_in_the_page_window_work_as_in_the_main_one() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = page_app("page-keys", 1440.0, 900.0, 560.0, 480.0);
    assert!(app.scene.page_open());
    app.scene.page_frame(&gpu, Instant::now());
    app.key_from(Win::Page, &Key::Named(NamedKey::Tab), None);
    assert!(app.scene.notes_have_keys(), "Tab: the notes have the keys");
    app.key_from(Win::Page, &Key::Named(NamedKey::ArrowDown), None);
    app.scene.page_frame(&gpu, Instant::now());
    assert!(app.scene.notes_scroll > 0.0, "↓ scrolls the notes");
    app.key_from(Win::Page, &Key::Named(NamedKey::ArrowUp), None);
    assert_eq!(app.scene.notes_scroll, 0.0, "↑ scrolls them back");
    // Ctrl+Shift+P: off, and kept; again: on.
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    app.key_from(Win::Page, &Key::Character("P".into()), None);
    assert_eq!((app.want_page, app.scene.settings.page_window), (Some(false), false), "Ctrl+Shift+P closes it, kept off");
    app.key_from(Win::Main, &Key::Character("P".into()), None);
    assert_eq!((app.want_page, app.scene.settings.page_window), (Some(true), true), "and opens it, kept on");
    app.modifiers = ModifiersState::empty();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Closing the page window turns it off and brings the side panel back
/// in the main window; it doesn't quit. Closing the main window quits.
#[test]
fn closing_the_page_window_brings_the_side_panel_back() {
    let (mut app, dir) = page_app("page-close", 2560.0, 1400.0, 720.0, 1280.0);
    app.scene.settings.page_window = true;
    assert!(app.scene.page_open());
    assert!(!app.close_window(Win::Page), "closing the page window doesn't quit");
    assert!(!app.scene.page_open() && !app.scene.settings.page_window, "off, and kept off");
    let side = app.scene.layout.side.expect("the side panel is back");
    assert!(side.right() == 2560.0 && side.x < plex::PAGE_X, "in the main window");
    assert!(app.close_window(Win::Main), "closing the main window quits");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The page window had the keyboard when it closed: its focus goes
/// with it (no Focused(false) comes from a window that's gone). A late
/// event from it (its close sent twice) belongs to no window: it isn't
/// taken as the main window's, so it can't quit Delve.
#[test]
fn a_closed_page_window_keeps_no_focus_and_its_late_events_are_ignored() {
    let (mut app, dir) = page_app("page-gone", 2560.0, 1400.0, 720.0, 1280.0);
    app.focused = [false, true];
    app.scene.focused = true;
    app.close_window(Win::Page);
    assert_eq!(app.focused, [false, false], "the page window's focus went with it");
    assert!(!app.scene.focused, "no window has the keyboard");
    let (main, page) = (WindowId::from_raw(1), WindowId::from_raw(2));
    assert_eq!(which_window(main, Some(main), Some(page)), Some(Win::Main));
    assert_eq!(which_window(page, Some(main), Some(page)), Some(Win::Page));
    assert_eq!(which_window(page, Some(main), None), None, "the page window closed: its late close is nobody's");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Lays the bars out (a frame), then clicks the cap: down and up on it.
fn click_cap(app: &mut App, gpu: &Gpu, bar: scene::caps::Bar, label: &str) {
    app.scene.frame(gpu, Instant::now());
    let at = app.scene.cap_centre(bar, label).unwrap_or_else(|| panic!("no {label} cap on {bar:?}: {:?}", app.scene.cap_labels(bar)));
    app.cursor = at;
    app.scene.point_at(at.0, at.1);
    app.mouse_down();
    assert!(!app.mouse_up(), "{label} doesn't quit");
}

#[test]
fn a_cap_click_does_what_its_key_does() {
    let Some(gpu) = gpu() else { return };
    use scene::caps::Bar::{Bottom, Top};
    let (mut app, dir) = app("click", 2560.0, 1400.0);
    app.scene.set_deck_expanded(true);
    // Esc: back to the centre.
    app.scene.selection = Selection::Cell(Group::Children, 0);
    click_cap(&mut app, &gpu, Bottom, "Esc");
    assert_eq!(app.scene.selection, Selection::Center);
    // Tab: the notes take the keys; Tab again, What's running's title
    // (Nov 29 2026); Tab again gives the map them back.
    click_cap(&mut app, &gpu, Bottom, "Tab");
    assert!(app.scene.notes_have_keys());
    click_cap(&mut app, &gpu, Bottom, "Tab");
    assert!(!app.scene.notes_have_keys());
    assert!(app.scene.board_has_keys());
    click_cap(&mut app, &gpu, Bottom, "Tab");
    assert!(!app.scene.notes_have_keys() && !app.scene.board_has_keys());
    // Ctrl+, opens the settings; its Esc closes them.
    click_cap(&mut app, &gpu, Bottom, "Ctrl+,");
    assert!(app.scene.settings_open());
    click_cap(&mut app, &gpu, Bottom, "Esc");
    assert!(!app.scene.settings_open());
    // The chat's Ctrl+J closes it (opened as the key would).
    app.scene.toggle_chat();
    assert!(app.scene.chat_open());
    click_cap(&mut app, &gpu, Bottom, "Ctrl+J");
    assert!(!app.scene.chat_open());
    // The top bar's Ctrl+K opens Find, and again closes it.
    click_cap(&mut app, &gpu, Top, "Ctrl+K");
    assert_eq!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Go));
    click_cap(&mut app, &gpu, Top, "Ctrl+K");
    assert!(app.scene.find.is_none());
    // Del on the centre asks first (armed); Esc calls it off.
    click_cap(&mut app, &gpu, Bottom, "Del");
    assert!(app.scene.armed.is_some(), "the first Del on the centre asks");
    // Del on a child unlinks it at once, like the key.
    app.scene.selection = Selection::Cell(Group::Children, 0);
    click_cap(&mut app, &gpu, Bottom, "Del");
    assert!(app.scene.graph.neighbours("claim").children.is_empty(), "Del unlinked the child");
    // Backspace goes back to where it came from.
    click_cap(&mut app, &gpu, Bottom, "Backspace");
    assert_eq!(app.scene.focus, "topic");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Step 6.7b: a click on the VIEW bank's T cap opens the timeline, and
/// on the timeline closes it, as the key does.
#[test]
fn the_view_banks_t_cap_swaps_like_the_key() {
    let Some(gpu) = gpu() else { return };
    use scene::caps::Bar::Bottom;
    let dir = delve::testdir::TestDir::unmade("main-view");
    delve::timeline::write_fixture(&dir).unwrap();
    let (mut app, test_dir) = app("view-cap", 2560.0, 1400.0);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = app.scene.dry.take();
    scene.lens = None;
    scene.lens_file = dir.join("state/lens");
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.motion = false;
    scene.board.agents = agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(2560.0, 1400.0, 1.0);
    scene.set_deck_expanded(true);
    scene.go("q", Instant::now(), true);
    app.scene = scene;
    click_cap(&mut app, &gpu, Bottom, "T");
    assert!(app.scene.cover_hides_chat(), "the T cap opens the timeline");
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Timeline of")), "{:?}", app.scene.said_text());
    click_cap(&mut app, &gpu, Bottom, "T");
    assert!(!app.scene.cover_hides_chat(), "and on the timeline, closes it");
    assert_eq!(app.scene.focus, "q");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&test_dir);
}

/// Step 7.6b-2: the B key on a question opens the sides through the
/// window's keys, the B cap does the same, and B in the view goes back.
#[test]
fn the_b_key_and_cap_open_the_sides() {
    let Some(gpu) = gpu() else { return };
    fn copy(from: &std::path::Path, to: &std::path::Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
            if e.path().is_dir() {
                copy(&e.path(), &to.join(e.file_name()));
            } else {
                std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
            }
        }
    }
    let dir = delve::testdir::TestDir::new("app-sides");
    copy(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/sides-library"), &dir);
    let (mut app, test_dir) = app("sides-key", 2560.0, 1400.0);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = app.scene.dry.take();
    scene.lens = None;
    scene.lens_file = dir.join("state/lens");
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.motion = false;
    scene.board.agents = agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(2560.0, 1400.0, 1.0);
    scene.set_deck_expanded(true);
    scene.go("is-ai-as-god-talk-a-religion", Instant::now(), true);
    app.scene = scene;
    let b = Key::Character("b".into());
    app.key_in(&b, Some("b"));
    assert!(app.scene.said_text().is_some_and(|s| s.starts_with("Sides of")), "B opens the sides: {:?}", app.scene.said_text());
    assert!(app.scene.cover_hides_chat());
    app.key_in(&b, Some("b"));
    assert!(!app.scene.cover_hides_chat(), "B in the view goes back");
    click_cap(&mut app, &gpu, scene::caps::Bar::Bottom, "B");
    assert!(app.scene.cover_hides_chat(), "the B cap opens the sides");
    assert_eq!(app.scene.focus, "is-ai-as-god-talk-a-religion");
    let _ = std::fs::remove_dir_all(&test_dir);
}

/// A dim button still answers: its click (or its key) says why in the
/// strip, with the key's own refusal, or the button's why where the key
/// alone says nothing.
#[test]
fn a_dim_button_says_why() {
    let Some(gpu) = gpu() else { return };
    use scene::caps::Bar::Bottom;
    let (mut app, dir) = app("dim", 2560.0, 1400.0);
    app.scene.set_deck_expanded(true);
    // Unlink on a sibling: the key's own refusal.
    app.scene.selection = Selection::Cell(Group::Siblings, 0);
    click_cap(&mut app, &gpu, Bottom, "Del");
    assert!(app.scene.said_text().is_some_and(|s| s.contains("aren't linked")), "{:?}", app.scene.said_text());
    // Ctrl+/ on a cell: questions are set on the centre.
    app.scene.selection = Selection::Cell(Group::Children, 0);
    click_cap(&mut app, &gpu, Bottom, "Ctrl+/");
    assert!(app.scene.said_text().is_some_and(|s| s.contains("Questions are set on the centre")));
    // Up a level at the Library: the key does nothing, so the button says why.
    app.scene.go(graph::ROOT, Instant::now(), true);
    click_cap(&mut app, &gpu, Bottom, "-");
    assert!(app.scene.said_text().is_some_and(|s| s.contains("top")), "{:?}", app.scene.said_text());
    // The same from the keyboard.
    app.scene.say("".into(), false);
    app.scene.frame(&gpu, Instant::now());
    app.key_in(&Key::Character("-".into()), Some("-"));
    assert!(app.scene.said_text().is_some_and(|s| s.contains("top")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A button's key on the keyboard sends the same signal as its click;
/// a dim one's sends none.
#[test]
fn a_key_sends_its_buttons_signal() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("signal", 2560.0, 1400.0);
    app.scene.set_deck_expanded(true);
    app.scene.motion = true;
    app.scene.ambient = true;
    app.scene.selection = Selection::Cell(Group::Children, 0);
    app.scene.frame(&gpu, Instant::now() + std::time::Duration::from_secs(1));
    app.modifiers = ModifiersState::CONTROL;
    app.key_in(&Key::Character(";".into()), None);
    assert_eq!(app.scene.pulse_aim(), Some(Some(scene::signal::Aim::Selected)), "Ctrl+;: to the selected card");
    // Ctrl+/ on a card is dim: no signal (the first has run its course by then).
    app.scene.frame(&gpu, Instant::now() + std::time::Duration::from_secs(2));
    assert_eq!(app.scene.pulse_aim(), None);
    app.key_in(&Key::Character("/".into()), None);
    assert_eq!(app.scene.pulse_aim(), None, "a dim button sends nothing");
    app.modifiers = ModifiersState::empty();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cap_let_go_off_it_does_nothing() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("cancel", 2560.0, 1400.0);
    app.scene.set_deck_expanded(true);
    app.scene.selection = Selection::Cell(Group::Children, 0);
    app.scene.frame(&gpu, Instant::now());
    let esc = app.scene.cap_centre(scene::caps::Bar::Bottom, "Esc").unwrap();
    app.cursor = esc;
    app.scene.point_at(esc.0, esc.1);
    app.mouse_down();
    // Dragged off onto the map (over the hub) and let go there: no Esc,
    // and no click on the hub either.
    let hub = app.scene.layout.hub.mid();
    app.cursor = hub;
    app.scene.point_at(hub.0, hub.1);
    assert!(!app.mouse_up());
    assert_eq!(app.scene.selection, Selection::Cell(Group::Children, 0), "nothing fired, nothing clicked");
    assert_eq!(app.scene.focus, "claim");
    // Pressed elsewhere and let go on a cap: nothing either.
    app.scene.frame(&gpu, Instant::now());
    app.cursor = (5.0, 5.0);
    app.mouse_down();
    app.cursor = esc;
    assert!(!app.mouse_up());
    assert_eq!(app.scene.selection, Selection::Cell(Group::Children, 0));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The narrow board's keys are caps too, and work the same.
#[test]
fn the_narrow_boards_caps_click() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("narrow", 560.0, 480.0);
    app.scene.set_deck_expanded(true);
    app.scene.selection = Selection::Cell(Group::Children, 0);
    click_cap(&mut app, &gpu, scene::caps::Bar::Bottom, "Enter");
    assert_eq!(app.scene.focus, "kid", "Enter opened the child");
    // Nothing is drawn past the board's right edge.
    app.scene.frame(&gpu, Instant::now());
    for label in app.scene.cap_labels(scene::caps::Bar::Bottom) {
        let (x, _) = app.scene.cap_centre(scene::caps::Bar::Bottom, &label).unwrap();
        assert!(x < 560.0, "{label} inside the window");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- overlays over the map (refactor 3b, `scene/modal.rs`) ----

/// The model list opened from the Expand box sits on top of it: it has
/// the keys, Esc closes only the list (the box stays), and Esc again the
/// box.
#[test]
fn the_model_list_over_the_expand_box_closes_first() {
    let (mut app, _dir) = app("expand-pick", 1440.0, 900.0);
    let esc = Key::Named(NamedKey::Escape);
    app.scene.start_expand();
    assert_eq!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Expand), "the Expand box opens");
    let picking = app.scene.box_picking().expect("the Expand box picks a model");
    app.scene.open_picker(picking);
    assert!(app.scene.picker.is_some(), "the model list opens over it");
    // ↓ moves the list, not the box.
    app.key_on(&Key::Named(NamedKey::ArrowDown), None);
    assert!(app.scene.picker.is_some() && app.scene.find.is_some());
    app.key_on(&esc, None);
    assert!(app.scene.picker.is_none(), "Esc closes the list");
    assert_eq!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Expand), "and leaves the Expand box open");
    app.key_on(&esc, None);
    assert!(app.scene.find.is_none(), "Esc again closes the box");
}

/// The right-click menu takes every key while open (the notes under it
/// don't move), and Esc gives the keys back to the notes that held them.
#[test]
fn the_menu_takes_the_keys_and_gives_them_back() {
    let (mut app, _dir) = app("menu-keys", 1440.0, 900.0);
    assert!(app.scene.keys_to_notes());
    app.scene.selection = Selection::Cell(Group::Children, 0);
    app.key_on(&Key::Named(NamedKey::ContextMenu), None);
    assert!(app.scene.menu_open(), "the Menu key opens the menu");
    assert!(!app.scene.notes_have_keys(), "the menu has the keys, not the notes");
    let selection = app.scene.selection;
    app.key_on(&Key::Named(NamedKey::ArrowDown), None);
    assert!(app.scene.menu_open(), "↓ moves in the menu");
    assert_eq!(app.scene.selection, selection, "and not on the map");
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(!app.scene.menu_open(), "Esc closes the menu");
    assert!(app.scene.notes_have_keys(), "and the notes have the keys again");
}

// ---- what has the notes' place (refactor 3c, `scene/side_pane.rs`) ----

/// Each side pane opens from its key, has the keys while open, and
/// closes cleanly, through the window's own key path: the settings
/// (Ctrl+,), HEALTH (Ctrl+G), the chat (Ctrl+J) and the guide (F1).
#[test]
fn each_side_pane_opens_takes_keys_and_closes() {
    let (mut app, _dir) = app("side-keys", 2560.0, 1400.0);
    let esc = Key::Named(NamedKey::Escape);
    let down = Key::Named(NamedKey::ArrowDown);
    let ctrl = |app: &mut App, c: &str| {
        app.modifiers = ModifiersState::CONTROL;
        app.key_on(&Key::Character(c.into()), None);
        app.modifiers = ModifiersState::empty();
    };
    let focus = app.scene.focus.clone();
    // The settings: ↓ chooses the next row, not a page on the map.
    ctrl(&mut app, ",");
    assert!(app.scene.settings_open(), "Ctrl+, opens the settings");
    app.key_on(&down, None);
    assert!(app.scene.settings_open() && app.scene.focus == focus && app.scene.selection == Selection::Center, "↓ is the settings'");
    app.key_on(&esc, None);
    assert!(!app.scene.settings_open(), "Esc closes them");
    // HEALTH: ↓ chooses a row, Esc closes it.
    ctrl(&mut app, "g");
    assert!(app.scene.health_open(), "Ctrl+G opens HEALTH");
    app.key_on(&down, None);
    assert!(app.scene.health_open() && app.scene.selection == Selection::Center, "↓ is HEALTH's");
    app.key_on(&esc, None);
    assert!(!app.scene.health_open(), "Esc closes it");
    // The chat: typing goes into its box; Ctrl+J closes it.
    ctrl(&mut app, "j");
    assert!(app.scene.chat_open() && app.scene.chat_has_keys(), "Ctrl+J opens the chat with the keys");
    app.key_on(&Key::Character("a".into()), Some("a"));
    assert_eq!(app.scene.chat.as_ref().map(|p| p.input.as_str()), Some("a"), "A is typed into the chat's box");
    ctrl(&mut app, "j");
    assert!(!app.scene.chat_open(), "Ctrl+J closes it");
    // The guide: F1 opens it, Esc closes it.
    app.key_on(&Key::Named(NamedKey::F1), None);
    assert!(app.scene.guide_open(), "F1 opens the guide");
    app.key_on(&esc, None);
    assert!(!app.scene.guide_open(), "Esc closes it");
    assert_eq!(app.scene.focus, focus, "the map never moved");
}

#[test]
fn check_library_dir_guides_missing_library() {
    let root = delve::testdir::TestDir::new("delve-missing-lib");
    let missing = root.join("does-not-exist");
    let err = check_library_dir(&missing).unwrap_err();
    assert!(err.contains("no library found"), "{err}");
    assert!(err.contains("delve init"), "{err}");
    assert!(err.contains("--dir"), "{err}");

    // An empty directory without pages/ or README.md is also rejected.
    let empty = root.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let err = check_library_dir(&empty).unwrap_err();
    assert!(err.contains("delve init"), "{err}");

    // A directory with pages/ passes.
    std::fs::create_dir_all(empty.join("pages")).unwrap();
    assert!(check_library_dir(&empty).is_ok());
}

// ---- Phase 5e: Action Registry, drawn caps, [bar], and plugin/workflow dispatch ----

fn sample_plugin_report() -> delve::plugin::DiscoveryReport {
    use delve::plugin::{ActionSpec, DiscoveryReport, LoadedPlugin, PluginManifest, PluginTier};
    DiscoveryReport {
        plugins_dir: PathBuf::from("/fake/plugins"),
        plugins: vec![LoadedPlugin {
            manifest: PluginManifest {
                schema_version: None,
                id: "inventory".into(),
                name: "Inventory Bridge".into(),
                version: "0.1.0".into(),
                description: String::new(),
                tier: PluginTier::Community,
                builtin: false,
                enabled: true,
                schema: None,
                actions: vec![
                    ActionSpec {
                        id: "open_po".into(),
                        label: "Open PO".into(),
                        scope: Some("kind:vendor".into()),
                        url: Some("https://inventory.example.com/po/{po_id}".into()),
                        command: None,
                        requires_network: true,
                        timeout_ms: None,
                    },
                    ActionSpec {
                        id: "check_ro".into(),
                        label: "Check RO".into(),
                        scope: None,
                        url: None,
                        command: Some(vec!["printenv".into(), "DELVE_READ_ONLY".into()]),
                        requires_network: false,
                        timeout_ms: Some(5_000),
                    },
                    ActionSpec {
                        id: "net_cmd".into(),
                        label: "Net Cmd".into(),
                        scope: None,
                        url: None,
                        command: Some(vec!["printenv".into(), "DELVE_READ_ONLY".into()]),
                        requires_network: true,
                        timeout_ms: Some(5_000),
                    },
                ],
                hooks: Vec::new(),
                adapters: Vec::new(),
                models: Vec::new(),
                panes: Vec::new(),
            },
            dir: PathBuf::from("/fake/plugins/inventory"),
            manifest_path: PathBuf::from("/fake/plugins/inventory/plugin.toml"),
            enabled: true,
            schema_path: None,
        }],
        errors: Vec::new(),
    }
}

#[test]
fn rebound_keycaps_and_top_bar_caps_render_sink_and_preserve_signals() {
    let Some(gpu) = gpu() else { return };
    use delve::actions::ActionRegistry;
    use scene::caps::Bar::{Bottom, Top};
    use winit::keyboard::{KeyCode, PhysicalKey};

    let empty = delve::plugin::DiscoveryReport { plugins_dir: PathBuf::new(), plugins: Vec::new(), errors: Vec::new() };
    let actions = ActionRegistry::from_keymap_str(
        r#"
[keys.map]
"core.toggle_timeline" = "F6"
"core.ask" = "F7"
"core.expand" = "F8"
"core.label" = "F10"

[keys.global]
"core.open_find" = "Ctrl+F"
"core.toggle_line" = "Ctrl+Alt+O"
"core.open_review" = "F9"
"#,
        &empty,
    )
    .unwrap();

    let (mut app, dir) = app("rebound-caps", 2560.0, 1400.0);
    app.scene = app.scene.with_actions(actions);
    app.scene.set_deck_expanded(true);
    let now = Instant::now();
    app.scene.frame(&gpu, now);

    // Bottom bar renders F6 (not T) for timeline, and F7/F8/F9/F10 for ask/expand/review/label.
    let bottom = app.scene.cap_labels(Bottom);
    assert!(bottom.contains(&"F6".to_string()), "bottom caps should contain F6: {bottom:?}");
    assert!(!bottom.contains(&"T".to_string()), "old T cap should be gone: {bottom:?}");
    assert!(app.scene.drew("F6"), "rendered text must draw 'F6'");

    // Pressing F6 sinks the rebound timeline cap.
    assert!(app.scene.cap_key_down(&Key::Named(NamedKey::F6), PhysicalKey::Code(KeyCode::F6), false, false, false));
    assert!(app.scene.cap_key_up(PhysicalKey::Code(KeyCode::F6)));

    // Top bar renders Ctrl+F (Find) and Ctrl+Alt+O (LINE/LOCAL), and clicks fire their actions.
    let top = app.scene.cap_labels(Top);
    assert_eq!(top, vec!["Ctrl+Alt+O".to_string(), "Ctrl+F".to_string()]);
    assert!(app.scene.drew("Ctrl+F") && app.scene.drew("Ctrl+Alt+O"));
    click_cap(&mut app, &gpu, Top, "Ctrl+F");
    assert_eq!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Go));
    click_cap(&mut app, &gpu, Top, "Ctrl+F");
    assert!(app.scene.find.is_none());
    assert!(!app.scene.local());
    click_cap(&mut app, &gpu, Top, "Ctrl+Alt+O");
    assert!(app.scene.local(), "clicking rebound LINE/LOCAL cap toggles LOCAL");

    // In LOCAL, rebound core.ask (F7) and core.expand (F8) still dim and refuse by action ID!
    let f7_refused = app.scene.refused_cap(&Key::Named(NamedKey::F7), false, false, false);
    assert!(f7_refused.as_ref().and_then(|o| o.as_deref()).is_some_and(|w| w.contains("Ask")), "{f7_refused:?}");
    let f8_refused = app.scene.refused_cap(&Key::Named(NamedKey::F8), false, false, false);
    assert!(f8_refused.as_ref().and_then(|o| o.as_deref()).is_some_and(|w| w.contains("Expand")), "{f8_refused:?}");

    // Rebound core.label (F10) still preserves preview_of, bar_press_of (action ID), and start_pulse.
    app.scene.selection = Selection::Cell(Group::Children, 0);
    app.scene.motion = true;
    app.scene.ambient = true;
    let settled = now + Duration::from_secs(1);
    app.scene.frame(&gpu, settled);
    assert!(app.scene.preview_of("F10").is_some(), "preview_of resolves rebound F10 -> core.label");
    assert!(app.scene.preview_of("core.label").is_some(), "preview_of works by action ID");
    let pressed = app.scene.bar_press_of(&Key::Named(NamedKey::F10), false, false, false);
    assert_eq!(pressed.as_ref().map(|(id, _)| id.as_str()), Some("core.label"));
    let (_, rect) = pressed.unwrap();
    app.scene.start_pulse("core.label", rect, true, settled);
    assert_eq!(app.scene.pulse_aim(), Some(Some(scene::signal::Aim::Selected)), "pulse aims at Selected for rebound core.label");

    // Rebound core.open_review (F9) preserves Lamp::Waiting when review rows exist.
    std::fs::write(
        dir.join("pages/agent_note.md"),
        "---\ntitle: Agent Note\nkind: claim\nfrom: agent\nlabel: agent: DOCUMENTED\nparents:\n  - claim\n---\nBody.\n",
    )
    .unwrap();
    app.scene.reload();
    let review_btn = app
        .scene
        .bar_groups()
        .into_iter()
        .flat_map(|g| g.items)
        .find_map(|i| match i {
            scene::bar::Item::Btn(b) if b.action.as_deref() == Some("core.open_review") => Some(b),
            _ => None,
        })
        .expect("rebound review button");
    assert_eq!(review_btn.keys, vec!["F9".to_string()]);
    assert!(app.scene.lamp_of(&review_btn).is_some(), "lamp_of preserves review lamp on rebound F9");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bar_hide_custom_banks_unbound_plugin_button_and_hidden_safety_rail() {
    let Some(gpu) = gpu() else { return };
    use delve::actions::ActionRegistry;
    use scene::caps::Bar::Bottom;

    let plugins = sample_plugin_report();
    // 1. [bar] hide = ["core.expand"] + custom [bar.banks] with an unbound plugin button.
    let actions = ActionRegistry::from_keymap_str(
        r#"
[bar]
hide = ["core.expand"]

[bar.banks]
view = ["core.toggle_timeline", "plugin.inventory.open_po"]
"#,
        &plugins,
    )
    .unwrap();

    let (mut app, dir) = app("bar-overrides", 2560.0, 1400.0);
    std::fs::write(
        dir.join("schema.toml"),
        "name = \"Store\"\nversion = \"1\"\n\n[kinds.vendor]\ntakes_label = false\nfields.po_id = { type = \"text\" }\n",
    )
    .unwrap();
    // Add a vendor page with safe po_id so clicking the unbound plugin button opens the URL.
    std::fs::write(
        dir.join("pages/vendor.md"),
        "---\ntitle: Acme Vendor\nkind: vendor\npo_id: po-42\nparents:\n  - topic\n---\nVendor notes.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("vendor", Instant::now(), true);
    app.scene = app.scene.with_actions(actions);
    app.scene.frame(&gpu, Instant::now());

    // core.expand is hidden from the bar, but Ctrl+Shift+E still opens Expand from keyboard.
    let bottom = app.scene.cap_labels(Bottom);
    assert!(!bottom.contains(&"Ctrl+Shift+E".to_string()), "hidden from bar: {bottom:?}");
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    app.key_in(&Key::Character("E".into()), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Expand), "hotkey still works");
    app.scene.find = None;

    // Unbound plugin.inventory.open_po renders in VIEW bank and fires on mouse click!
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("Open PO"), "unbound plugin button renders its label");
    click_cap(&mut app, &gpu, Bottom, "plugin.inventory.open_po");
    assert_eq!(app.opened_urls, vec!["https://inventory.example.com/po/po-42".to_string()]);
    assert_eq!(app.scene.said_text(), Some("Opened Open PO"));

    // 2. [bar] hidden = true hides map key banks, while F1 and Ctrl+, remain reachable.
    let hidden_actions = ActionRegistry::from_keymap_str("[bar]\nhidden = true\n", &plugins).unwrap();
    app.scene = app.scene.with_actions(hidden_actions);
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.bar_shown().is_empty(), "bar_shown empty when [bar] hidden = true");
    assert!(app.scene.cap_labels(Bottom).is_empty(), "no bottom caps when [bar] hidden = true");
    // F1 toggles guide.
    app.key_in(&Key::Named(NamedKey::F1), None);
    assert!(app.scene.guide_open(), "F1 reaches guide with bar hidden");
    app.key_in(&Key::Named(NamedKey::F1), None);
    assert!(!app.scene.guide_open());
    // Ctrl+, toggles settings.
    app.modifiers = ModifiersState::CONTROL;
    app.key_in(&Key::Character(",".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.settings_open(), "Ctrl+, reaches settings with bar hidden");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn plugin_action_guardrails_scope_safe_id_local_readonly_command_and_workflow() {
    use delve::actions::ActionRegistry;

    let plugins = sample_plugin_report();
    let actions = ActionRegistry::from_keymap_str(
        r#"
[keys.map]
"plugin.inventory.open_po" = "F6"
"plugin.inventory.check_ro" = "F7"
"plugin.inventory.net_cmd" = "F8"
"workflow.morning_brief" = "F9"

[bar.banks]
view = ["plugin.inventory.open_po", "plugin.inventory.net_cmd"]
"#,
        &plugins,
    )
    .unwrap();

    let (mut app, dir) = app("plugin-guardrails", 2560.0, 1400.0);
    std::fs::write(
        dir.join("schema.toml"),
        "name = \"Store\"\nversion = \"1\"\n\n[kinds.vendor]\ntakes_label = false\nfields.po_id = { type = \"text\" }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/vendor_good.md"),
        "---\ntitle: Good Vendor\nkind: vendor\npo_id: po-99\nparents:\n  - topic\n---\nNotes.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/vendor_bad.md"),
        "---\ntitle: Bad Vendor\nkind: vendor\npo_id: ../escape bad\nparents:\n  - topic\n---\nNotes.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene = app.scene.with_actions(actions);

    // 1. Scope refusal on non-vendor page ("claim"): dimmed on bar with why + refuses when invoked.
    app.scene.go("claim", Instant::now(), true);
    let po_btn = app
        .scene
        .bar_groups()
        .into_iter()
        .flat_map(|g| g.items)
        .find_map(|i| match i {
            scene::bar::Item::Btn(b) if b.action.as_deref() == Some("plugin.inventory.open_po") => Some(b),
            _ => None,
        })
        .expect("plugin button on view bank");
    assert!(po_btn.dim, "scope=kind:vendor dims on claim page");
    assert!(po_btn.why.as_deref().is_some_and(|w| w.contains("vendor")), "{:?}", po_btn.why);
    app.key_in(&Key::Named(NamedKey::F6), None);
    assert!(app.opened_urls.is_empty());
    assert!(app.scene.said_text().is_some_and(|s| s.contains("vendor")), "{:?}", app.scene.said_text());

    // 2. Unsafe template value rejected on vendor_bad.
    app.scene.go("vendor_bad", Instant::now(), true);
    app.key_in(&Key::Named(NamedKey::F6), None);
    assert!(app.opened_urls.is_empty());
    assert!(app.scene.said_text().is_some_and(|s| s.contains("safe ID")), "{:?}", app.scene.said_text());

    // 3. LOCAL refuses requires_network = true (both url and command), dims on bar, never opening or spawning.
    app.scene.go("vendor_good", Instant::now(), true);
    app.scene.settings.local = true;
    let po_local = app
        .scene
        .bar_groups()
        .into_iter()
        .flat_map(|g| g.items)
        .find_map(|i| match i {
            scene::bar::Item::Btn(b) if b.action.as_deref() == Some("plugin.inventory.open_po") => Some(b),
            _ => None,
        })
        .expect("plugin button on view bank");
    assert!(po_local.dim && po_local.why.as_deref().is_some_and(|w| w.contains("LOCAL:")), "{po_local:?}");
    app.key_in(&Key::Named(NamedKey::F6), None);
    assert!(app.opened_urls.is_empty());
    assert!(app.scene.said_text().is_some_and(|s| s.contains("LOCAL:")), "{:?}", app.scene.said_text());
    app.key_in(&Key::Named(NamedKey::F8), None);
    assert_eq!(app.plugin_pending, 0, "network command never spawned in LOCAL");
    assert!(app.scene.said_text().is_some_and(|s| s.contains("LOCAL:")), "{:?}", app.scene.said_text());

    // 4. Local argv-only command runs in background with DELVE_READ_ONLY=1 and reports on Just changed.
    app.key_in(&Key::Named(NamedKey::F7), None);
    assert_eq!(app.plugin_pending, 1);
    let deadline = Instant::now() + Duration::from_secs(5);
    while app.plugin_pending > 0 && Instant::now() < deadline {
        if !app.poll_plugin_actions() {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert_eq!(app.plugin_pending, 0);
    assert_eq!(app.scene.said_text(), Some("Check RO: 1"), "DELVE_READ_ONLY=1 must be set");

    // 5. workflow.<id> reports cleanly on Just changed without crashing.
    app.key_in(&Key::Named(NamedKey::F9), None);
    assert_eq!(app.scene.said_text(), Some("Workflow 'morning_brief' is not installed yet"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn top_bar_cap_clicks_respect_modal_and_settings_guards() {
    let Some(gpu) = gpu() else { return };
    use scene::caps::Bar::Top;

    let (mut app, dir) = app("top-bar-guards", 2560.0, 1400.0);
    let now = Instant::now();

    // 1. Settings open: clicking top-bar FIND must NOT open Find behind Settings,
    //    while clicking LINE/LOCAL still toggles LOCAL (pre-cover global).
    assert!(app.scene.toggle_settings());
    assert!(app.scene.settings_open());
    click_cap(&mut app, &gpu, Top, "Ctrl+K");
    assert!(app.scene.find.is_none(), "FIND cap must not open Find behind Settings");
    assert!(!app.scene.local());
    click_cap(&mut app, &gpu, Top, "Ctrl+Shift+O");
    assert!(app.scene.local(), "LINE/LOCAL pre-cover global still toggles over Settings");
    app.scene.toggle_settings();
    assert!(!app.scene.settings_open());

    // 2. Right-click Modal::Menu open: clicking FIND or LINE/LOCAL must NOT act behind the menu.
    app.scene.menu_for_selection(now);
    assert!(app.scene.modal_is_open(scene::Modal::Menu));
    let local_before = app.scene.local();
    click_cap(&mut app, &gpu, Top, "Ctrl+K");
    assert!(app.scene.find.is_none(), "FIND cap must not open Find behind right-click Menu");
    click_cap(&mut app, &gpu, Top, "Ctrl+Shift+O");
    assert_eq!(app.scene.local(), local_before, "LINE/LOCAL cap must not toggle behind right-click Menu");
    app.scene.modal_close(scene::Modal::Menu);

    // 3. Modal::RunLog open: clicking FIND must NOT open Find behind RunLog.
    app.scene.toggle_run_log();
    assert!(app.scene.modal_is_open(scene::Modal::RunLog));
    click_cap(&mut app, &gpu, Top, "Ctrl+K");
    assert!(app.scene.find.is_none(), "FIND cap must not open Find behind RunLog");
    app.scene.modal_close(scene::Modal::RunLog);

    // 4. Modal::Picker open: clicking FIND must NOT open Find behind Picker.
    app.scene.toggle_chat();
    app.scene.open_picker(scene::Picking::Chat);
    assert!(app.scene.modal_is_open(scene::Modal::Picker));
    click_cap(&mut app, &gpu, Top, "Ctrl+K");
    assert!(app.scene.find.is_none(), "FIND cap must not open Find behind Picker");
    app.scene.modal_close(scene::Modal::Picker);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn studio_controls_preview_bar_sheet_scrim_and_record_ctrl_q() {
    let Some(gpu) = gpu() else { return };
    use scene::caps::Bar::{Bottom, Top};

    let (mut app, dir) = app("studio-87c-review-fixes", 2560.0, 1400.0);
    let now = Instant::now();
    assert!(app.scene.toggle_studio());
    // Switch to Controls tab via Alt+3.
    app.modifiers = ModifiersState::ALT;
    assert!(!app.key_in(&Key::Character("3".into()), None));
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.studio_controls_active());
    app.scene.frame(&gpu, now);

    // 1. Controls tab bottom bar is a pure live preview: no map refusals, no bar pulses,
    //    no bottom-bar cap clicks/hover firing actions or closing Studio.
    assert_eq!(app.scene.refused_cap(&Key::Named(NamedKey::Enter), false, false, false), None);
    assert_eq!(app.scene.refused_cap(&Key::Character("-".into()), false, false, false), None);
    assert_eq!(app.scene.refused_action("core.level_up"), None);
    assert!(app.scene.bar_press_of(&Key::Character("t".into()), false, false, false).is_none());
    assert!(app.scene.bar_press_of_action("core.toggle_timeline").is_none());

    // Pressing Enter on Selection::Center focuses the filter box without flashing a map refusal.
    assert!(!app.key_in(&Key::Named(NamedKey::Enter), None));
    assert!(
        app.scene.said_text().is_none_or(|s| !s.contains("centre")),
        "Enter on Controls tab must not flash map centre refusal: {:?}",
        app.scene.said_text()
    );
    // Exit filter edit.
    assert!(!app.key_in(&Key::Named(NamedKey::Escape), None));

    // Clicking previewed bottom-bar caps (Esc, settings ',', chat 'J') must not fire or close Studio.
    for lbl in ["Esc", ",", "J"] {
        app.scene.frame(&gpu, now);
        if let Some(at) = app.scene.cap_centre(Bottom, lbl) {
            assert!(!app.scene.pointing(at.0, at.1), "preview bottom-bar cap '{lbl}' must not show pointer");
            assert!(!app.scene.cap_press(at.0, at.1), "preview bottom-bar cap '{lbl}' must not capture press");
            click_cap(&mut app, &gpu, Bottom, lbl);
            assert!(app.scene.studio_open(), "clicking preview cap '{lbl}' must not close Studio");
            assert!(!app.scene.settings_open(), "clicking preview cap '{lbl}' must not open Settings");
            assert!(!app.scene.side_pane_is_open(scene::SidePane::Chat), "clicking preview cap '{lbl}' must not open Chat");
        }
    }

    // 2. Pressing Ctrl+Q while recording a hotkey in Controls must capture Ctrl+Q (and surface conflict)
    //    rather than quitting Delve immediately.
    app.scene.frame(&gpu, now);
    // Focus filter (row 0), type "toggle_chat", finish filter edit, move to row 1, press Enter to record.
    assert!(!app.key_in(&Key::Named(NamedKey::Enter), None));
    assert!(app.scene.side_pane_ime("toggle_chat", scene::ImeTo::Anywhere, |s, t| s.push_str(t)));
    assert!(!app.key_in(&Key::Named(NamedKey::Enter), None));
    assert!(!app.key_in(&Key::Named(NamedKey::ArrowDown), None));
    assert!(!app.key_in(&Key::Named(NamedKey::Enter), None));
    app.modifiers = ModifiersState::CONTROL;
    let quit = app.key_in(&Key::Character("q".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(!quit, "Ctrl+Q while recording a hotkey must NOT quit Delve");
    assert!(app.scene.studio_open(), "Studio must remain open after recording Ctrl+Q");
    assert!(
        app.scene.actions.conflicts().iter().any(|c| c.key == "Ctrl+Q" && c.kept_action == "core.quit" && c.dropped_action == "core.toggle_chat"),
        "Recording Ctrl+Q on core.toggle_chat must surface conflict with core.quit: {:?}",
        app.scene.actions.conflicts()
    );

    // 3. Expanded Command Studio Sheet (Alt+P): scrim blocks top-bar caps (no lift, no toggle, click collapses)
    //    while bottom-bar STUDIO caps below the scrim stay clickable and show pointer cursor on Theme tab.
    app.modifiers = ModifiersState::ALT;
    assert!(!app.key_in(&Key::Character("1".into()), None));
    app.modifiers = ModifiersState::empty();
    app.scene.studio_toggle_expanded();
    assert!(app.scene.studio_is_expanded());
    app.scene.frame(&gpu, now);

    // Bottom-bar STUDIO cap (Alt+T) sits below the scrim -> still shows pointer cursor.
    let toml_cap = app.scene.cap_centre(Bottom, "Alt+T").expect("Alt+T cap on STUDIO bottom bar");
    assert!(app.scene.pointing(toml_cap.0, toml_cap.1), "bottom-bar STUDIO cap below scrim must show pointer cursor");

    // Top-bar Ctrl+Shift+O (LINE/LOCAL) sits under the dim scrim -> no pointer, no toggle, click collapses sheet.
    let line_cap = app.scene.cap_centre(Top, "Ctrl+Shift+O").expect("Ctrl+Shift+O cap on top bar");
    assert!(!app.scene.pointing(line_cap.0, line_cap.1), "top-bar cap under scrim must not show pointer");
    assert!(!app.scene.cap_press(line_cap.0, line_cap.1), "top-bar cap under scrim must not capture press");
    let local_before = app.scene.local();
    click_cap(&mut app, &gpu, Top, "Ctrl+Shift+O");
    assert_eq!(app.scene.local(), local_before, "clicking top-bar LINE cap under scrim must not toggle LOCAL");
    assert!(!app.scene.studio_is_expanded(), "clicking scrim over top-bar cap must collapse Command Sheet");

    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn ipc_handoff_delivers_deep_links_replaces_stale_and_rejects_bad_payloads() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use delve::deeplink::DeepLink;

    let root = delve::testdir::TestDir::new("ipc-handoff");
    let ipc_base = root.join("run");
    let lib_dir = root.join("lib");
    std::fs::create_dir_all(&lib_dir).unwrap();

    // No live listener yet -> try_send_in returns Ok(false).
    let page_link = DeepLink::Page { id: "claim-a".into(), library: Some("main".into()) };
    let page_req = ipc::IpcRequest::DeepLink { link: page_link.clone() };
    assert!(!ipc::try_send_in(&ipc_base, &lib_dir, &page_req).unwrap());

    // Bind live listener and verify 0700 dir / 0600 socket permissions.
    let (tx, rx) = mpsc::channel::<ipc::IpcRequest>();
    let server = ipc::IpcServer::bind_in(&ipc_base, &lib_dir, move |req| {
        let _ = tx.send(req);
    })
    .unwrap();
    let sock_path = server.path().to_path_buf();
    assert_eq!(std::fs::metadata(&ipc_base).unwrap().permissions().mode() & 0o777, 0o700);
    assert_eq!(std::fs::metadata(&sock_path).unwrap().permissions().mode() & 0o777, 0o600);

    // 1. Valid DeepLink::Page delivers exact payload and returns Ok(true) ("ok").
    assert!(ipc::try_send_in(&ipc_base, &lib_dir, &page_req).unwrap());
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), page_req);

    // 2. Valid DeepLink::Review delivers exact payload and returns Ok(true).
    let review_req = ipc::IpcRequest::DeepLink {
        link: DeepLink::Review { pages: vec!["claim-a".into(), "claim-b".into()], library: None },
    };
    assert!(ipc::try_send_in(&ipc_base, &lib_dir, &review_req).unwrap());
    assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), review_req);

    // Helper to send raw bytes and read reply line.
    let send_raw = |payload: &[u8]| -> String {
        let mut s = UnixStream::connect(&sock_path).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        s.set_write_timeout(Some(Duration::from_secs(1))).unwrap();
        let _ = s.write_all(payload);
        let _ = s.flush();
        let mut line = String::new();
        let _ = BufReader::new(&s).read_line(&mut line);
        line
    };

    // 3. Oversized (> 16 KiB) payload receives "err:..." and never dispatches.
    let mut big = vec![b'a'; ipc::MAX_PAYLOAD_BYTES + 128];
    big.push(b'\n');
    let big_reply = send_raw(&big);
    assert!(big_reply.starts_with("err:"), "expected err: for oversized payload, got {big_reply:?}");

    // 4. Malformed JSON receives "err:..." and never dispatches.
    let bad_json_reply = send_raw(b"{not valid json\n");
    assert!(bad_json_reply.starts_with("err:"), "expected err: for bad JSON, got {bad_json_reply:?}");

    // 5. Unsafe page ID inside valid JSON receives "err:..." and never dispatches.
    let unsafe_reply = send_raw(b"{\"kind\":\"deep_link\",\"link\":{\"action\":\"page\",\"id\":\"../etc\"}}\n");
    assert!(unsafe_reply.starts_with("err:"), "expected err: for unsafe ID, got {unsafe_reply:?}");

    assert!(rx.try_recv().is_err(), "rejected payloads must never dispatch");

    // 6. Drop cleans up the socket file.
    drop(server);
    assert!(!sock_path.exists(), "socket file must be removed on Drop");

    // 7. Stale socket file left behind by a dead listener is cleanly replaced on bind.
    {
        let dead = UnixListener::bind(&sock_path).unwrap();
        drop(dead);
    }
    // A program another test is starting holds a copy of every open socket
    // for a moment, so the dropped listener can still take a connection and
    // then reset it. Wait until it's really dead.
    let give_up = std::time::Instant::now() + Duration::from_secs(10);
    while UnixStream::connect(&sock_path).is_ok() {
        assert!(std::time::Instant::now() < give_up, "a dropped listener still answers");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(sock_path.exists(), "stale socket file left on disk");
    assert!(!ipc::try_send_in(&ipc_base, &lib_dir, &page_req).unwrap(), "dead socket yields Ok(false)");

    let (tx2, rx2) = mpsc::channel::<ipc::IpcRequest>();
    let server2 = ipc::IpcServer::bind_in(&ipc_base, &lib_dir, move |req| {
        let _ = tx2.send(req);
    })
    .unwrap();
    assert!(ipc::try_send_in(&ipc_base, &lib_dir, &page_req).unwrap());
    assert_eq!(rx2.recv_timeout(Duration::from_secs(1)).unwrap(), page_req);
    drop(server2);
    assert!(!sock_path.exists());
}

#[test]
fn edit_key_ctrl_z_and_ctrl_shift_z_undo_and_redo_in_editor() {
    let (mut app, dir) = app("edit-undo-key", 1440.0, 900.0);
    app.scene.start_edit();
    assert!(app.scene.edit.is_some());
    let before = app.scene.edit.as_ref().unwrap().text();

    app.key_on(&Key::Character(" ".into()), Some(" "));
    app.key_on(&Key::Character("h".into()), Some("h"));
    app.key_on(&Key::Character("i".into()), Some("i"));
    let typed = app.scene.edit.as_ref().unwrap().text();
    assert_eq!(typed, format!("{before} hi"));

    // Ctrl+Z undoes inside the open editor without closing it.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("z".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.edit.is_some(), "editor must stay open on in-editor undo");
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), format!("{before} "));

    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("z".into()), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), before);

    // Ctrl+Shift+Z redoes inside the open editor.
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    app.key_on(&Key::Character("Z".into()), None);
    app.key_on(&Key::Character("Z".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.edit.is_some());
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), typed);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edit_key_tab_and_shift_tab_indent_and_outdent_outside_pick_list() {
    let (mut app, dir) = app("edit-tab-key", 1440.0, 900.0);
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\n- item\n").unwrap();
    app.scene.reload();
    app.scene.start_edit();
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), "- item");

    // Cursor at start of content on a list line: Tab indents the line, Shift+Tab outdents it.
    app.scene.edit_cursor_to(0, 2);
    app.key_on(&Key::Named(NamedKey::Tab), None);
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), "  - item");

    app.modifiers = ModifiersState::SHIFT;
    app.key_on(&Key::Named(NamedKey::Tab), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), "- item");

    // While `[[` pick list is open, Tab chooses the pick item instead of indenting.
    app.scene.edit_with(|e, t| {
        e.motion(t, cosmic_text::Motion::End, false);
        e.insert(t, " [[ki");
    });
    assert!(app.scene.pick_open());
    app.key_on(&Key::Named(NamedKey::Tab), None);
    assert!(!app.scene.pick_open());
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), "- item [[Kid]]");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edit_key_ctrl_f_opens_find_navigates_and_esc_closes_find_before_editor() {
    let (mut app, dir) = app("edit-ctrl-f-key", 1440.0, 900.0);
    let body = "Intro line\nFirst Macy mention\nSecond macy mention";
    std::fs::write(
        dir.join("pages/claim.md"),
        format!("---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\n{body}\n"),
    )
    .unwrap();
    app.scene.reload();
    app.scene.start_edit();
    app.scene.edit_cursor_to(0, 0);

    // Ctrl+F opens in-note find without leaving the editor.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("f".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.edit.is_some());

    // Typing "macy" updates the find query (not the note body!) and jumps to line 1.
    for ch in ["m", "a", "c", "y"] {
        app.key_on(&Key::Character(ch.into()), Some(ch));
    }
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), body, "typing in find bar must not mutate note body");
    let (_, y1, _) = app.scene.edit.as_ref().unwrap().cursor_at().unwrap();
    assert!(y1 > 0.0, "query match must jump cursor down from line 0");

    // Enter jumps to next match (line 2) without inserting a newline in the body.
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), body);
    let (_, y2, _) = app.scene.edit.as_ref().unwrap().cursor_at().unwrap();
    assert!(y2 > y1, "Enter must advance to the second match on line 2");

    // Shift+Enter jumps back to the first match (line 1).
    app.modifiers = ModifiersState::SHIFT;
    app.key_on(&Key::Named(NamedKey::Enter), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), body);
    let (_, y_back, _) = app.scene.edit.as_ref().unwrap().cursor_at().unwrap();
    assert_eq!(y_back, y1, "Shift+Enter must jump back to first match");

    // First Esc closes the find bar without closing the editor.
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(app.scene.edit.is_some(), "first Esc must close find bar only, keeping editor open");

    // Second Esc closes the editor as before.
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(app.scene.edit.is_none(), "second Esc must save and close editor");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edit_find_ime_commit_updates_find_query_not_body_and_prefills_single_line_selection() {
    let (mut app, dir) = app("edit-find-ime", 1440.0, 900.0);
    let body = "alpha beta\nFirst Macy line\nSecond macy line";
    std::fs::write(
        dir.join("pages/claim.md"),
        format!("---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\n{body}\n"),
    )
    .unwrap();
    app.scene.reload();
    app.scene.start_edit();
    app.scene.edit_cursor_to(0, 0);

    // Open find bar with Ctrl+F, then dictate "macy" via Ime::Commit.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("f".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.edit_find_open());

    app.ime_commit("macy");
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), body, "Ime::Commit goes to find query, never body");
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "macy");
    assert_eq!(app.scene.edit.as_ref().unwrap().find_matches(), (Some(0), 2));

    // Ctrl+Backspace clears the trailing word in the find query.
    app.ime_commit(" line");
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "macy line");
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "macy ");
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "macy");

    // Close find, select a single-line word ("beta"), press Ctrl+F -> pre-fills "beta".
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(!app.scene.edit_find_open());
    assert!(app.scene.edit.is_some());
    app.scene.edit_cursor_to(0, 6);
    app.scene.edit_with(|e, t| e.motion(t, cosmic_text::Motion::RightWord, true));
    assert_eq!(app.scene.edit.as_ref().unwrap().selected().as_deref(), Some("beta"));

    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("f".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.edit_find_open());
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "beta");
    assert_eq!(app.scene.edit.as_ref().unwrap().find_matches(), (Some(0), 1));

    let _ = std::fs::remove_dir_all(&dir);
}

// ---- Polish Step 1a: shared IME-safe text input (Find, Rename, Chat, in-note Ctrl+F) ----

fn type_str(app: &mut App, s: &str) {
    app.modifiers = ModifiersState::empty();
    for ch in s.chars() {
        let one = ch.to_string();
        app.key_on(&Key::Character(one.as_str().into()), Some(&one));
    }
}

#[test]
fn find_ctrl_a_backspace_repro_and_click_inside_keeps_open() {
    let (mut app, dir) = app("find-ctrl-a-repro", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/crystallizing.md"),
        "---\ntitle: Crystallizing Public Opinion\nkind: work\nparents:\n  - topic\n---\nBook.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("pages/bernays.md"),
        "---\ntitle: Edward Bernays\nkind: thing\nparents:\n  - topic\n---\nPerson.\n",
    )
    .unwrap();
    app.scene.reload();

    // Walk repro: open Find (Ctrl+K), type "Crystallizing", Ctrl+A + Backspace empties query completely.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("k".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.modal_is_open(scene::Modal::Find));

    type_str(&mut app, "Crystallizing");
    let hits = app.scene.find_results();
    assert_eq!(hits.len(), 1, "Crystallizing matches one page: {hits:?}");
    assert_eq!(hits[0].0, "crystallizing");

    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("a".into()), None);
    app.modifiers = ModifiersState::empty();
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    let after_clear = app.scene.find_results();
    assert!(
        !after_clear.iter().any(|(id, _)| id == "crystallizing"),
        "Ctrl+A + Backspace must clear Find query completely so empty-state Recent/Pinned returns instead of Crystallizing, got {after_clear:?}"
    );
    assert_eq!(app.scene.find.as_ref().map(|f| f.query()), Some(""));

    type_str(&mut app, "Bernays");
    let bernays_hits = app.scene.find_results();
    assert_eq!(
        bernays_hits,
        vec![("bernays".to_string(), "Edward Bernays".to_string())],
        "typing after Ctrl+A + Backspace must search for Bernays alone, not CrystallizinBernays"
    );

    // Clicking inside Find's text input places caret without closing Find; clicking outside closes it.
    if let Some(gpu) = gpu() {
        app.scene.frame(&gpu, Instant::now());
        let s = app.scene.scale;
        let box_x = (app.scene.layout.size.0 - 560.0) / 2.0;
        let input_x = (box_x + 24.0) * s;
        let input_y = (app.scene.layout.top.bottom() + 12.0 + 30.0 + 10.0) * s;
        app.cursor = (input_x, input_y);
        app.mouse_down();
        assert!(!app.mouse_up());
        assert!(
            app.scene.modal_is_open(scene::Modal::Find),
            "clicking inside Find's text input must keep Find open"
        );

        // Clicking outside find_box still closes Find.
        app.cursor = (20.0 * s, 400.0 * s);
        app.mouse_down();
        assert!(!app.mouse_up());
        assert!(
            !app.scene.modal_is_open(scene::Modal::Find),
            "clicking outside Find's box must still close Find"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rename_box_mid_text_caret_ime_selection_delete_and_copy_cut() {
    let (mut app, dir) = app("rename-mid-text", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Alpha Beta\nkind: claim\nparents:\n  - topic\n---\nBody.\n",
    )
    .unwrap();
    app.scene.reload();
    assert_eq!(app.scene.thought().title, "Alpha Beta");

    // Open Rename (F2): pre-filled with "Alpha Beta".
    app.key_on(&Key::Named(NamedKey::F2), None);
    assert!(app.scene.modal_is_open(scene::Modal::Find));

    // Home -> ArrowRight -> Delete removes 'l', then typing 'l' restores "Alpha Beta".
    app.key_on(&Key::Named(NamedKey::Home), None);
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.key_on(&Key::Named(NamedKey::Delete), None);
    type_str(&mut app, "l");

    // Home -> Ctrl+ArrowRight lands after "Alpha"; Ime::Commit(" Mid") inserts mid-string.
    app.key_on(&Key::Named(NamedKey::Home), None);
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.modifiers = ModifiersState::empty();
    app.ime_commit(" Mid");

    // Select "Mid" with Shift+Ctrl+ArrowLeft; verify Ctrl+C copies "Mid" without mutating.
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    app.key_on(&Key::Named(NamedKey::ArrowLeft), None);
    app.modifiers = ModifiersState::empty();

    let no_paste = || None;
    let press_copy = scene::PanePress {
        key: &Key::Character("c".into()),
        text: None,
        ctrl: true,
        shift: false,
        alt: false,
        now: Instant::now(),
        paste: &no_paste,
        add: add_text,
    };
    assert!(app.scene.modal_key(&press_copy).is_some());
    assert_eq!(
        app.scene.copied.take().as_deref(),
        Some("Mid"),
        "Ctrl+C in Rename must copy selected slice"
    );

    // Ctrl+X cuts "Mid", leaving "Alpha  Beta" with caret before the second space; Delete removes extra space; Ime::Commit inserts "New ".
    let press_cut = scene::PanePress {
        key: &Key::Character("x".into()),
        text: None,
        ctrl: true,
        shift: false,
        alt: false,
        now: Instant::now(),
        paste: &no_paste,
        add: add_text,
    };
    assert!(app.scene.modal_key(&press_cut).is_some());
    assert_eq!(
        app.scene.copied.take().as_deref(),
        Some("Mid"),
        "Ctrl+X in Rename must cut selected slice"
    );
    app.key_on(&Key::Named(NamedKey::Delete), None);
    app.ime_commit("New ");

    // Enter commits the renamed title.
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert_eq!(
        app.scene.thought().title,
        "Alpha New Beta",
        "mid-text editing, IME commit, Delete, and Ctrl+X must edit at caret"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chat_input_editing_ime_clipboard_empty_passthrough_and_focus_click() {
    let (mut app, dir) = app("chat-text-input", 1440.0, 900.0);
    app.scene.dry = Some(scene::Dry::default());
    app.scene.sign_ins.got.insert(crate::models::Backend::Claude, crate::models::SignIn::Ready);

    // Open Chat (Ctrl+J).
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("j".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.chat_open());

    // 1. Ctrl+A + Backspace clears typed text completely (Enter then sends nothing).
    type_str(&mut app, "hello world");
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("a".into()), None);
    app.modifiers = ModifiersState::empty();
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert!(
        app.scene.chat.as_ref().unwrap().chat.turns.is_empty(),
        "Ctrl+A + Backspace must empty Chat input so Enter sends nothing"
    );

    // 2. Home + Ctrl+Right + Ime::Commit(" brave") produces "hello brave world".
    type_str(&mut app, "hello world");
    app.key_on(&Key::Named(NamedKey::Home), None);
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.modifiers = ModifiersState::empty();
    app.ime_commit(" brave");
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert_eq!(
        app.scene.chat.as_ref().unwrap().chat.turns.last().map(|t| t.text.as_str()),
        Some("hello brave world"),
        "Home + Ctrl+Right + Ime::Commit must insert mid-sentence in Chat"
    );
    // Stop dry pending reply with Esc.
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(!app.scene.chat_waiting());

    // 3. Delete removes forward from caret.
    type_str(&mut app, "hello world");
    app.key_on(&Key::Named(NamedKey::Home), None);
    app.key_on(&Key::Named(NamedKey::Delete), None);
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert_eq!(
        app.scene.chat.as_ref().unwrap().chat.turns.last().map(|t| t.text.as_str()),
        Some("ello world"),
        "Home + Delete must delete forward in Chat"
    );
    app.key_on(&Key::Named(NamedKey::Escape), None);

    // 4. Ctrl+A + Ctrl+C copies "hello world" to scene.copied; Ctrl+X cuts it.
    type_str(&mut app, "hello world");
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("a".into()), None);
    app.modifiers = ModifiersState::empty();
    let no_paste = || None;
    let press_copy = scene::PanePress {
        key: &Key::Character("c".into()),
        text: None,
        ctrl: true,
        shift: false,
        alt: false,
        now: Instant::now(),
        paste: &no_paste,
        add: add_text,
    };
    assert_eq!(
        app.scene.side_pane_key(scene::KeyAt::Typing, &press_copy),
        Some(scene::PaneTook::Copied)
    );
    assert_eq!(app.scene.copied.take().as_deref(), Some("hello world"));

    let press_cut = scene::PanePress {
        key: &Key::Character("x".into()),
        text: None,
        ctrl: true,
        shift: false,
        alt: false,
        now: Instant::now(),
        paste: &no_paste,
        add: add_text,
    };
    assert_eq!(
        app.scene.side_pane_key(scene::KeyAt::Typing, &press_cut),
        Some(scene::PaneTook::Copied)
    );
    assert_eq!(app.scene.copied.take().as_deref(), Some("hello world"));
    // Cutting emptied the box: Enter sends nothing.
    let turns_before = app.scene.chat.as_ref().unwrap().chat.turns.len();
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert_eq!(app.scene.chat.as_ref().unwrap().chat.turns.len(), turns_before);
    // (Enter went on to the map, as an empty box's keys do: on the centre it
    // opens page mode since polish 5d. Back to the map.)
    app.scene.close_page_mode();

    // 5. When Chat input is empty: plain arrows/Home navigate map, Ctrl+Left/Right/Delete absorbed, Ctrl+C falls through to Hold.
    app.scene.selection = Selection::Center;
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    assert_ne!(app.scene.selection, Selection::Center, "plain ArrowRight with empty Chat navigates map");
    app.key_on(&Key::Named(NamedKey::Home), None);
    assert_eq!(app.scene.focus, "library", "plain Home with empty Chat navigates map to root");

    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Named(NamedKey::ArrowLeft), None);
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.modifiers = ModifiersState::empty();
    app.key_on(&Key::Named(NamedKey::Delete), None);
    assert!(!app.scene.modal_is_open(scene::Modal::Find), "Ctrl+ArrowLeft/Right in empty Chat must stay absorbed");
    assert!(app.scene.armed.is_none(), "Delete in empty Chat must not arm Archive on the map");

    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("c".into()), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.hold.as_deref(), Some("library"), "Ctrl+C with no Chat selection falls through to map Hold");

    // 6. Ctrl+M cycles model; Esc clears non-empty input; with debrief loaded Shift+Enter sends a / run, Esc hands focus back to debrief, and clicking Chat input restores focus and places caret.
    let model_before = app.scene.chat.as_ref().unwrap().chat.model.clone();
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("m".into()), None);
    app.modifiers = ModifiersState::empty();
    assert_ne!(app.scene.chat.as_ref().unwrap().chat.model, model_before, "Ctrl+M still cycles model");

    for extra in ["kid2", "kid3"] {
        std::fs::write(
            dir.join(format!("pages/{extra}.md")),
            format!("---\ntitle: {extra}\nkind: claim\nparents:\n  - claim\n---\nChild.\n"),
        )
        .unwrap();
    }
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.shot_debrief("weak", Instant::now()).unwrap();
    app.scene.debrief_reply();
    assert!(app.scene.chat_has_keys());
    type_str(&mut app, "check primary source");
    app.modifiers = ModifiersState::SHIFT;
    app.key_on(&Key::Named(NamedKey::Enter), None);
    app.modifiers = ModifiersState::empty();
    assert!(
        app.scene.dry.as_ref().unwrap().runs.iter().any(|(w, _)| w.contains("check primary source")),
        "Shift+Enter must still send a / reply run to loaded debrief"
    );

    // Empty input + Esc hands focus back to debrief.
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(!app.scene.chat_has_keys(), "Esc on empty Chat beside debrief hands keys back to debrief");

    // Clicking inside Chat's input box hands focus back to Chat and places caret.
    if let Some(gpu) = gpu() {
        // (The debrief is still open. In this window the chat shares its
        // reading frame; in a wider one it has a column beside the stop.)
        app.scene.resize(1800.0, 900.0, 1.0);
        app.scene.frame(&gpu, Instant::now());
        let s = app.scene.scale;
        let chat = app.scene.debrief_chat_beside().expect("a column of its own");
        let input_x = (chat.x + 40.0) * s;
        let input_y = (chat.bottom() - 24.0) * s;
        app.cursor = (input_x, input_y);
        app.mouse_down();
        assert!(!app.mouse_up());
        assert!(app.scene.chat_has_keys(), "clicking inside Chat input box must give Chat keyboard focus");

        // Page Window (Ctrl+Shift+P): clicking and dragging inside Chat's input box places caret and selects.
        // (An open debrief keeps the chat beside it in the main window.)
        app.scene.close_debrief();
        app.scene.open_page_window(720.0, 1280.0, 2.0);
        type_str(&mut app, "alpha beta");
        app.scene.page_frame(&gpu, Instant::now());
        let (pw_x1, pw_x2, pw_y) = app.scene.on_page(|scene| {
            let ps = scene.scale;
            let pn = scene.layout.notes;
            let pad = if pn.w >= 600.0 { 28.0 } else { 16.0 };
            let iy = pn.bottom() - 24.0;
            ((pn.x + pad + 12.0) * ps, (pn.x + pad + 140.0) * ps, iy * ps)
        });
        assert!(app.scene.on_page(|scene| scene.input_mouse_down(pw_x1, pw_y)));
        assert!(app.scene.input_dragging());
        assert!(app.scene.on_page(|scene| scene.input_mouse_drag(pw_x2, pw_y)));
        assert!(app.scene.on_page(|scene| scene.input_mouse_up()));
        assert!(
            app.scene.chat.as_ref().unwrap().input.selected_text().is_some_and(|t| !t.is_empty()),
            "dragging inside Chat input in Page Window must select text"
        );
        app.scene.close_page_window();
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edit_find_ctrl_a_caret_ime_delete_and_clipboard_keep_body_untouched() {
    let (mut app, dir) = app("edit-find-text-input", 1440.0, 900.0);
    let body = "alpha beta gamma\nalpha delta";
    std::fs::write(
        dir.join("pages/claim.md"),
        format!("---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\n{body}\n"),
    )
    .unwrap();
    app.scene.reload();
    app.scene.start_edit();
    app.scene.edit_cursor_to(0, 0);

    // Open Ctrl+F find bar and type "alpha beta".
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("f".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.edit_find_open());
    type_str(&mut app, "alpha beta");
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "alpha beta");

    // Ctrl+A + Backspace clears the query completely.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("a".into()), None);
    app.modifiers = ModifiersState::empty();
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "");
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), body);

    // Home + ArrowRight + Delete + Ime::Commit edits at caret without touching body.
    type_str(&mut app, "alpha beta");
    app.key_on(&Key::Named(NamedKey::Home), None);
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.key_on(&Key::Named(NamedKey::Delete), None);
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "apha beta");
    app.ime_commit("l");
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "alpha beta");
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), body);

    // Select "beta" from end with Shift+Ctrl+ArrowLeft; Ctrl+C keeps query, Ctrl+X removes "beta".
    app.key_on(&Key::Named(NamedKey::End), None);
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    app.key_on(&Key::Named(NamedKey::ArrowLeft), None);
    app.modifiers = ModifiersState::empty();
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("c".into()), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "alpha beta");

    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("x".into()), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "alpha ");
    // Trim trailing space with Backspace -> "alpha" matches 2 occurrences.
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.edit.as_ref().unwrap().find_query(), "alpha");
    assert_eq!(app.scene.edit.as_ref().unwrap().find_matches().1, 2);

    // Enter / Shift+Enter / Esc still navigate and close.
    let (_, y0, _) = app.scene.edit.as_ref().unwrap().cursor_at().unwrap();
    app.key_on(&Key::Named(NamedKey::Enter), None);
    let (_, y1, _) = app.scene.edit.as_ref().unwrap().cursor_at().unwrap();
    assert!(y1 > y0, "Enter jumps to next match");
    app.modifiers = ModifiersState::SHIFT;
    app.key_on(&Key::Named(NamedKey::Enter), None);
    app.modifiers = ModifiersState::empty();
    let (_, y_back, _) = app.scene.edit.as_ref().unwrap().cursor_at().unwrap();
    assert_eq!(y_back, y0, "Shift+Enter jumps back to previous match");
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(!app.scene.edit_find_open() && app.scene.edit.is_some());
    assert_eq!(app.scene.edit.as_ref().unwrap().text(), body);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn review_1a_focus_loss_cross_window_drag_and_edit_find_single_line_paste() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("review-1a-fixes", 1440.0, 900.0);

    // 1. Focus loss (`focus_changed(false)`) clears `input_dragging()` on Find, Chat, and Ctrl+F,
    //    so returning to the window never keeps dragging or swallows the next click.
    app.scene.find = Some(crate::scene::Find::with_query(crate::scene::Mode::Go, "alpha beta gamma"));
    app.scene.frame(&gpu, Instant::now());
    let s = app.scene.scale;
    let find_x = (app.scene.layout.size.0 - 560.0) / 2.0 + 28.0;
    let find_y = app.scene.layout.top.bottom() + 12.0 + 40.0;
    assert!(app.scene.input_mouse_down(find_x * s, find_y * s));
    assert!(app.scene.input_dragging(), "Find drag active");
    app.focus_changed(false);
    assert!(!app.scene.input_dragging(), "Find drag must clear on focus loss");
    assert!(!app.scene.input_mouse_up(), "subsequent mouse_up must not swallow a click after focus loss");

    // Cross-window drag isolation: Find lives on Main Window; Page Window drag/down/click must be ignored.
    app.scene.open_page_window(720.0, 1280.0, 2.0);
    app.scene.frame(&gpu, Instant::now());
    app.scene.page_frame(&gpu, Instant::now());
    assert!(app.scene.input_mouse_down(find_x * s, find_y * s));
    let before_find = (
        app.scene.find.as_ref().unwrap().input.cursor(),
        app.scene.find.as_ref().unwrap().input.selected_range(),
    );
    assert!(
        !app.scene.on_page(|sc| sc.input_mouse_drag(1000.0, 40.0)),
        "Page Window drag must not move Main Window Find selection"
    );
    assert_eq!(
        (
            app.scene.find.as_ref().unwrap().input.cursor(),
            app.scene.find.as_ref().unwrap().input.selected_range(),
        ),
        before_find,
        "Find selection must stay unchanged after Page Window pointer movement"
    );
    app.focus_changed(false);
    app.scene.close_find();

    // 2. Chat in Page Window: focus loss clears drag, and Main Window pointer movement must not drag it.
    app.scene.toggle_chat();
    app.scene.chat.as_mut().unwrap().input.set_text("alpha beta gamma");
    app.scene.page_frame(&gpu, Instant::now());
    let (pw_x1, pw_y) = app.scene.on_page(|sc| {
        let ps = sc.scale;
        let pn = sc.layout.notes;
        let pad = if pn.w >= 600.0 { 28.0 } else { 16.0 };
        ((pn.x + pad + 60.0) * ps, (pn.bottom() - 24.0) * ps)
    });
    assert!(app.scene.on_page(|sc| sc.input_mouse_down(pw_x1, pw_y)));
    assert!(app.scene.input_dragging(), "Chat drag active in Page Window");
    let before_chat = (
        app.scene.chat.as_ref().unwrap().input.cursor(),
        app.scene.chat.as_ref().unwrap().input.selected_range(),
    );
    assert!(
        !app.scene.input_mouse_drag(10.0, 10.0),
        "Main Window pointer movement must not drag Page Window Chat selection"
    );
    assert_eq!(
        (
            app.scene.chat.as_ref().unwrap().input.cursor(),
            app.scene.chat.as_ref().unwrap().input.selected_range(),
        ),
        before_chat,
        "Chat selection must stay unchanged after Main Window pointer movement"
    );
    app.focus_changed(false);
    assert!(!app.scene.input_dragging(), "Chat drag must clear on focus loss");
    app.scene.toggle_chat();

    // 3. In-note Ctrl+F in Page Window: focus loss clears drag, and Main Window drag/click must be ignored.
    app.scene.start_edit();
    app.scene.edit_find_start();
    app.scene.edit_find_set_query("alpha beta");
    app.scene.page_frame(&gpu, Instant::now());
    let (ef_x, ef_y) = app.scene.on_page(|sc| {
        let ps = sc.scale;
        let pn = sc.layout.notes;
        ((pn.x + pn.w * 0.5) * ps, (pn.y + 18.0 + 15.0) * ps)
    });
    assert!(app.scene.on_page(|sc| sc.input_mouse_down(ef_x, ef_y)));
    assert!(app.scene.input_dragging(), "Ctrl+F drag active in Page Window");
    assert!(
        !app.scene.input_mouse_drag(10.0, 10.0),
        "Main Window pointer movement must not drag Page Window Ctrl+F selection"
    );
    app.focus_changed(false);
    assert!(!app.scene.input_dragging(), "Ctrl+F drag must clear on focus loss");
    app.scene.close_page_window();
    app.scene.edit_find_close();
    app.scene.end_edit();

    // 4. App::edit_key must route in-note Ctrl+F paste through single-line `paste`, never raw `paste_text`.
    let app_src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
    assert!(
        app_src.contains("self.scene.edit_find_key(key, text, ctrl, shift, alt, &paste)"),
        "edit_key must pass single-line `&paste` (trimmed, 300-char cap) to edit_find_key"
    );
    assert!(
        !app_src.contains("self.scene.edit_find_key(key, text, ctrl, shift, alt, &paste_text)"),
        "edit_key must not pass raw multi-line `&paste_text` to edit_find_key"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sigpipe_is_ignored_for_serve_gui_and_explainer_and_returns_broken_pipe_error() {
    let main_src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")).unwrap();
    let app_src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app.rs")).unwrap();
    let cli_write_src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/cli/write.rs")).unwrap();
    // Long-running server, ffmpeg explainer, live `delve chat` (TCP/curl/CLI stdin),
    // and GUI/IPC paths must restore SIG_IGN so peer disconnects return Err(BrokenPipe)
    // and run Drop cleanup (e.g. CurlSecretConfig) instead of killing the process.
    assert!(
        main_src.contains("ignore_sigpipe") && app_src.contains("ignore_sigpipe"),
        "serve/explainer in main.rs and GUI/IPC in app.rs must restore SIG_IGN via ignore_sigpipe()"
    );
    let chat_dry = cli_write_src.find("if options.dry_run {").expect("chat dry_run branch");
    let chat_start = cli_write_src.find("models::start_with_registry(").expect("chat start_with_registry");
    let chat_ignore = cli_write_src.find("ignore_sigpipe()").expect("cli/write.rs must restore SIG_IGN before live delve chat");
    assert!(
        chat_dry < chat_ignore && chat_ignore < chat_start,
        "ignore_sigpipe() in cli/write.rs must run after dry_run early return and before models::start_with_registry"
    );
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::net::UnixStream;
        super::platform::ignore_sigpipe();
        let (mut writer, reader) = UnixStream::pair().unwrap();
        drop(reader);
        let err = writer.write_all(b"ping").expect_err("write to closed peer must fail with BrokenPipe");
        assert_eq!(err.kind(), std::io::ErrorKind::BrokenPipe);
    }
}

// ---- Polish Step 1b: Fuzzy Command Palette (Ctrl+P + > in Ctrl+K) ----

#[test]
fn command_palette_ctrl_p_ime_and_app_level_dispatch() {
    let (mut app, dir) = app("cmd-palette-ime", 1440.0, 900.0);
    app.scene.apply_style();

    // Pressing Ctrl+P opens the Command Palette.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("p".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.modal_is_open(scene::Modal::Find), "Ctrl+P opens the Command Palette");

    // Dictating via Ime::Commit("studio") filters to Studio, and Enter closes palette and opens Studio.
    app.ime_commit("studio");
    let hits = app.scene.find_results();
    assert_eq!(
        hits.first().map(|(id, _)| id.as_str()),
        Some("core.toggle_studio"),
        "typing/dictating 'studio' ranks core.toggle_studio first: {hits:?}"
    );
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert!(!app.scene.modal_is_open(scene::Modal::Find), "Enter closes Command Palette");
    assert!(
        app.scene.side_pane_is_open(scene::SidePane::Studio),
        "Enter on Studio opens the Studio side pane"
    );

    // Close Studio so we can test App-level actions cleanly through Ctrl+P.
    app.scene.toggle_studio();
    assert!(!app.scene.side_pane_is_open(scene::SidePane::Studio));

    // App-level toggle palette ("dark/light").
    let before_palette = app.scene.theme.palette;
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("p".into()), None);
    app.modifiers = ModifiersState::empty();
    type_str(&mut app, "dark/light");
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert!(!app.scene.modal_is_open(scene::Modal::Find));
    assert_ne!(app.scene.theme.palette, before_palette, "dark/light toggles theme palette via App::dispatch_action");

    // App-level toggle page window ("page window").
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("p".into()), None);
    app.modifiers = ModifiersState::empty();
    type_str(&mut app, "page window");
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert!(!app.scene.modal_is_open(scene::Modal::Find));
    assert_eq!(app.want_page, Some(true), "page window sets want_page via App::dispatch_action");

    // App-level guide ("guide").
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("p".into()), None);
    app.modifiers = ModifiersState::empty();
    type_str(&mut app, "guide");
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert!(!app.scene.modal_is_open(scene::Modal::Find));
    assert!(app.scene.side_pane_is_open(scene::SidePane::Guide), "guide opens Guide pane");

    // App-level quit ("quit") returns true from key_in.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("p".into()), None);
    app.modifiers = ModifiersState::empty();
    type_str(&mut app, "quit");
    let quit = app.key_in(&Key::Named(NamedKey::Enter), None);
    assert!(quit, "activating core.quit from Command Palette must signal quit = true");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn command_palette_gt_prefix_in_ctrl_k_and_backspace_return() {
    let (mut app, dir) = app("cmd-palette-gt", 1440.0, 900.0);

    // Open Find (Ctrl+K), then type ">" on empty query -> switches to Command Palette.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("k".into()), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Go));

    app.key_on(&Key::Character(">".into()), Some(">"));
    assert!(app.scene.modal_is_open(scene::Modal::Find));
    assert_ne!(
        app.scene.find.as_ref().map(|f| f.mode),
        Some(Mode::Go),
        "typing '>' on empty Ctrl+K switches out of Mode::Go into Command Palette"
    );
    assert_eq!(app.scene.find.as_ref().map(|f| f.query()), Some(""));
    assert!(
        app.scene.find_results().len() >= 45,
        "empty Command Palette lists all registered actions"
    );

    // Pressing Backspace on the empty Command Palette opened via '>' returns to Mode::Go.
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(
        app.scene.find.as_ref().map(|f| f.mode),
        Some(Mode::Go),
        "Backspace on empty '>' Command Palette returns to Ctrl+K (Mode::Go)"
    );

    // Typing '>' when Ctrl+K already has query text does NOT switch modes.
    type_str(&mut app, "abc");
    app.key_on(&Key::Character(">".into()), Some(">"));
    assert_eq!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Go));
    assert_eq!(app.scene.find.as_ref().map(|f| f.query()), Some("abc>"));
    app.key_on(&Key::Named(NamedKey::Escape), None);

    // Backspace on empty Command Palette opened directly via Ctrl+P stays in Command Palette.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("p".into()), None);
    app.modifiers = ModifiersState::empty();
    let mode_after_open = app.scene.find.as_ref().map(|f| f.mode);
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(
        app.scene.find.as_ref().map(|f| f.mode),
        mode_after_open,
        "Backspace on empty Ctrl+P palette must stay in Command Palette"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn command_palette_keeps_dimmed_actions_visible_and_reports_refusal() {
    use delve::actions::ActionRegistry;

    let plugins = sample_plugin_report();
    let actions = ActionRegistry::from_keymap_str("", &plugins).unwrap();
    let (mut app, dir) = app("cmd-palette-dim", 1440.0, 900.0);
    app.scene = app.scene.with_actions(actions);
    app.scene.go("claim", Instant::now(), true);

    // Plugin action with scope = "kind:vendor" stays visible on a "claim" page and reports refusal.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("p".into()), None);
    app.modifiers = ModifiersState::empty();
    type_str(&mut app, "open po");
    let hits = app.scene.find_results();
    assert!(
        hits.iter().any(|(id, _)| id == "plugin.inventory.open_po"),
        "scope-refused plugin action must stay visible in Command Palette: {hits:?}"
    );
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert!(!app.scene.modal_is_open(scene::Modal::Find));
    assert!(app.opened_urls.is_empty());
    assert!(
        app.scene.said_text().is_some_and(|s| s.contains("vendor")),
        "activating scope-refused plugin action reports refusal on Just changed: {:?}",
        app.scene.said_text()
    );

    // LOCAL mode keeps paid map action (`core.expand`) visible and reports refusal when activated.
    app.scene.settings.local = true;
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("p".into()), None);
    app.modifiers = ModifiersState::empty();
    type_str(&mut app, "expand");
    let hits = app.scene.find_results();
    assert_eq!(
        hits.first().map(|(id, _)| id.as_str()),
        Some("core.expand"),
        "LOCAL-refused action must stay visible in Command Palette: {hits:?}"
    );
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert!(!app.scene.modal_is_open(scene::Modal::Find), "LOCAL refusal must not open Expand box");
    assert!(
        app.scene.said_text().is_some_and(|s| s.contains("LOCAL")),
        "activating LOCAL-refused action reports LOCAL refusal on Just changed: {:?}",
        app.scene.said_text()
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn command_palette_wheel_scroll_row_click_and_input_click() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("cmd-palette-mouse", 1440.0, 900.0);
    app.scene.apply_style();

    // Open Command Palette via Ctrl+P and render one frame.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("p".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.modal_is_open(scene::Modal::Find));
    let total = app.scene.find_results().len();
    assert!(total >= 45, "expected 50+ actions in palette, got {total}");
    app.scene.frame(&gpu, Instant::now());

    let s = app.scene.scale;
    let cx = app.scene.layout.size.0 / 2.0;
    let box_y = app.scene.layout.top.bottom() + 12.0;
    let input_y = box_y + 44.0;
    let row0_y = box_y + 66.0 + 6.0 + 16.0;

    // Type a query, click inside the palette's TextInput -> places caret without closing palette.
    type_str(&mut app, "studio");
    app.scene.frame(&gpu, Instant::now());
    app.cursor = (cx * s, input_y * s);
    app.mouse_down();
    assert!(!app.mouse_up());
    assert!(
        app.scene.modal_is_open(scene::Modal::Find),
        "clicking inside Command Palette TextInput must not close the palette"
    );

    // Ctrl+A + Backspace clears the filter cleanly without closing the palette.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("a".into()), None);
    app.modifiers = ModifiersState::empty();
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert!(app.scene.modal_is_open(scene::Modal::Find));
    assert_eq!(app.scene.find.as_ref().map(|f| f.query()), Some(""));
    app.scene.frame(&gpu, Instant::now());

    // Record first row title before scrolling, then wheel down over the list.
    let first_label = app.scene.find_results()[0].1.clone();
    assert!(app.scene.drew(&first_label), "first row '{first_label}' drawn before scroll");
    app.scene.scroll_at(cx * s, (row0_y + 68.0) * s, 5.0);
    app.scene.frame(&gpu, Instant::now());
    assert!(
        !app.scene.drew(&first_label),
        "scrolling down 5 rows must advance viewport past first row '{first_label}'"
    );

    // Filter to a specific action ("dark/light") and click row 0 to execute it cleanly.
    let before_palette = app.scene.theme.palette;
    type_str(&mut app, "dark/light");
    app.scene.frame(&gpu, Instant::now());
    app.cursor = (cx * s, row0_y * s);
    app.mouse_down();
    assert!(!app.mouse_up());
    assert!(!app.scene.modal_is_open(scene::Modal::Find), "clicking a row closes the palette");
    assert_ne!(
        app.scene.theme.palette, before_palette,
        "clicking row 0 executes the clicked action (dark/light)"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

struct StateHomeGuard;

impl StateHomeGuard {
    fn set(dir: &Path) -> Self {
        delve::state::set_home(Some(dir.to_path_buf()));
        StateHomeGuard
    }
}

impl Drop for StateHomeGuard {
    fn drop(&mut self) {
        delve::state::set_home(None);
    }
}

#[test]
fn ctrl_b_pins_and_unpins_and_shows_in_empty_ctrl_k() {
    let state_dir = delve::testdir::TestDir::new("app-ctrl-b-pins-state");
    let _guard = StateHomeGuard::set(&state_dir);
    let (mut app, dir) = app("app-ctrl-b-pins", 1440.0, 900.0);
    std::fs::write(dir.join("pages/a.md"), "---\ntitle: Page Alpha\nparents:\n  - topic\n---\nAlpha body.\n").unwrap();
    std::fs::write(dir.join("pages/b.md"), "---\ntitle: Page Beta\nparents:\n  - topic\n---\nBeta body.\n").unwrap();
    std::fs::write(dir.join("pages/c.md"), "---\ntitle: Page Gamma\nparents:\n  - topic\n---\nGamma body.\n").unwrap();
    app.scene.reload();

    let now = Instant::now();
    app.scene.go("a", now, true);
    // Pin page A via Ctrl+D.
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("d".into()), None);
    app.modifiers = ModifiersState::empty();

    app.scene.go("b", now, true);
    app.scene.go("c", now, true);

    // Open empty Ctrl+K: pinned A comes first, then recent B (no duplicate A).
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("k".into()), None);
    app.modifiers = ModifiersState::empty();
    let results = app.scene.find_results();
    let ids: Vec<&str> = results.iter().map(|(id, _)| id.as_str()).collect();
    assert!(ids.len() >= 2, "expected pinned + recent rows, got {results:?}");
    assert_eq!(ids[0], "a", "pinned page A must be first in empty Ctrl+K: {results:?}");
    assert_eq!(ids[1], "b", "most recent non-pinned page B must follow pinned A: {results:?}");
    assert_eq!(ids.iter().filter(|&&id| id == "a").count(), 1, "pinned page A must not be duplicated in Recent: {results:?}");

    // '>' on empty Ctrl+K still switches to Command Palette, and Backspace returns to Pinned + Recent.
    app.key_on(&Key::Character(">".into()), Some(">"));
    assert_eq!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Commands { from_find: true }));
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Go));
    assert_eq!(app.scene.find_results().first().map(|(id, _)| id.as_str()), Some("a"));

    // Close Ctrl+K, go to A, unpin via Ctrl+D, visit B -> C, confirm A is no longer pinned ahead of B.
    app.key_on(&Key::Named(NamedKey::Escape), None);
    app.scene.go("a", now, true);
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("d".into()), None);
    app.modifiers = ModifiersState::empty();
    app.scene.go("b", now, true);
    app.scene.go("c", now, true);
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("k".into()), None);
    app.modifiers = ModifiersState::empty();
    let after_unpin: Vec<String> = app.scene.find_results().into_iter().map(|(id, _)| id).collect();
    assert_eq!(after_unpin.first().map(String::as_str), Some("b"), "after unpinning A, recent B must be first: {after_unpin:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

// ---- Polish Step 3a (9.3a): reading, debrief & chat text selection, Ctrl+C copy & clickable Markdown URLs ----

fn press_ctrl_c(app: &mut App) {
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("c".into()), None);
    app.modifiers = ModifiersState::empty();
}

fn has_selection_quad_in(quads: &[crate::gpu::Quad], area: crate::plex::Rect, scale: f32, rgb: [u8; 3]) -> bool {
    let expected = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
    quads.iter().any(|q| {
        q.picture.is_none()
            && q.segment.is_none()
            && q.rect[2] > 2.0
            && q.rect[3] > 6.0
            && (q.tint[0] - expected[0]).abs() < 0.02
            && (q.tint[1] - expected[1]).abs() < 0.02
            && (q.tint[2] - expected[2]).abs() < 0.02
            && q.tint[3] > 0.05
            && q.tint[3] < 0.8
            && q.rect[0] >= area.x * scale - 1.0
            && q.rect[1] >= area.y * scale - 1.0
            && q.rect[0] + q.rect[2] <= area.right() * scale + 1.0
            && q.rect[1] + q.rect[3] <= area.bottom() * scale + 1.0
    })
}

fn drag_select(app: &mut App, x1: f32, y1: f32, x2: f32, y2: f32) {
    app.cursor = (x1, y1);
    app.scene.point_at(x1, y1);
    app.mouse_down();
    app.cursor = (x2, y2);
    app.scene.point_at(x2, y2);
    assert!(!app.mouse_up());
}

fn notes_body_origin(scene: &Scene) -> (f32, f32) {
    let area = scene.layout.notes;
    let pad = if area.w >= 700.0 { 48.0 } else { 20.0 };
    (area.x + pad, area.y + 22.0)
}

#[test]
fn reading_pane_drag_select_copy_multiclick_hold_fallback_and_wiki_links() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("read-select-copy", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nAlpha beta gamma delta.\n\nSee [[Kid]] for details.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());

    let s = app.scene.scale;
    let (bx, top) = notes_body_origin(&app.scene);
    let line0_y = top + 10.0;

    // 1. Drag across the first line in Reading Pane -> visible t.text_selected highlight quads + Ctrl+C copies exact text without triggering Hold.
    drag_select(&mut app, bx * s, line0_y * s, (bx + 260.0) * s, line0_y * s);
    let quads = app.scene.frame(&gpu, Instant::now());
    assert!(
        has_selection_quad_in(&quads, app.scene.layout.notes, s, app.scene.theme.text_selected),
        "dragging across Reading Pane text must emit visible t.text_selected highlight quads inside the notes glass"
    );
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(
        app.scene.copied.as_deref(),
        Some("Alpha beta gamma delta."),
        "Ctrl+C must copy the selected Reading Pane text into scene.copied"
    );
    assert!(
        app.scene.said_text().is_some_and(|m| m.starts_with("Copied ")),
        "Ctrl+C copy must report 'Copied …' on Just changed, got: {:?}",
        app.scene.said_text()
    );
    assert!(
        app.scene.hold.is_none(),
        "Ctrl+C with active Reading Pane selection must not trigger CoreAction::Hold"
    );

    // 2. Esc clears selection; with no selection, Ctrl+C STILL executes CoreAction::Hold.
    app.key_on(&Key::Named(NamedKey::Escape), None);
    let quads_after_esc = app.scene.frame(&gpu, Instant::now());
    assert!(
        !has_selection_quad_in(&quads_after_esc, app.scene.layout.notes, s, app.scene.theme.text_selected),
        "Esc must clear the Reading Pane text selection"
    );
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(
        app.scene.hold.as_deref(),
        Some("claim"),
        "Ctrl+C with no Reading Pane selection must still trigger CoreAction::Hold"
    );

    // 3. Double-clicking a word of a thought's own text opens writing with
    // that word selected (plan 9.3d; it only selected it in reading
    // before); a third click selects its line in the editor, and Esc
    // closes writing with nothing typed. (Ctrl+C isn't pressed while
    // writing: it writes the desktop's clipboard. `write_at_tests.rs`
    // checks what it would copy.)
    let word_pt = ((bx + 12.0) * s, line0_y * s);
    app.cursor = word_pt;
    app.mouse_down();
    assert!(!app.mouse_up());
    app.mouse_down();
    assert!(!app.mouse_up());
    assert_eq!(
        app.scene.edit.as_ref().and_then(|e| e.selected()).as_deref(),
        Some("Alpha"),
        "double-clicking a word in Reading Pane opens writing with that word selected"
    );

    app.mouse_down();
    assert!(!app.mouse_up());
    assert_eq!(
        app.scene.edit.as_ref().and_then(|e| e.selected()).as_deref(),
        Some("Alpha beta gamma delta."),
        "triple-clicking selects the line in the editor"
    );
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(app.scene.edit.is_none(), "Esc closes writing");

    // 4. Clicking elsewhere clears selection.
    let die = app.scene.layout.die;
    app.cursor = ((die.x + 12.0) * s, (die.y + 12.0) * s);
    app.mouse_down();
    assert!(!app.mouse_up());
    let quads_cleared = app.scene.frame(&gpu, Instant::now());
    assert!(
        !has_selection_quad_in(&quads_cleared, app.scene.layout.notes, s, app.scene.theme.text_selected),
        "clicking outside Reading Pane must clear its text selection"
    );

    // 5. Clicking a [[Kid]] wiki link (press + release without drag) STILL navigates to Kid.
    let para2_y = top + 46.0;
    let kid_x = bx + 42.0;
    app.cursor = (kid_x * s, para2_y * s);
    app.scene.point_at(kid_x * s, para2_y * s);
    app.mouse_down();
    assert!(!app.mouse_up());
    assert_eq!(
        app.scene.focus, "kid",
        "clicking a [[Kid]] wiki link without dragging must still navigate to kid"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn forward_history_alt_right_clears_on_new_nav_and_works_in_reading_keys() {
    let state_dir = delve::testdir::TestDir::new("app-forward-hist-state");
    let _guard = StateHomeGuard::set(&state_dir);
    let (mut app, dir) = app("app-forward-hist", 1440.0, 900.0);
    std::fs::write(dir.join("pages/a.md"), "---\ntitle: Page A\nparents:\n  - topic\n---\nA.\n").unwrap();
    std::fs::write(dir.join("pages/b.md"), "---\ntitle: Page B\nparents:\n  - topic\n---\nB.\n").unwrap();
    std::fs::write(dir.join("pages/c.md"), "---\ntitle: Page C\nparents:\n  - topic\n---\nC.\n").unwrap();
    std::fs::write(dir.join("pages/d.md"), "---\ntitle: Page D\nparents:\n  - topic\n---\nD.\n").unwrap();
    app.scene.reload();

    let now = Instant::now();
    app.scene.go("a", now, true);
    app.scene.go("b", now, true);
    app.scene.go("c", now, true);
    assert_eq!(app.scene.focus, "c");

    // Back -> B, Alt+Right -> C.
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.focus, "b");
    app.modifiers = ModifiersState::ALT;
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.focus, "c", "Alt+Right must step forward to C");

    // Back twice -> A, Alt+Right twice -> C.
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.focus, "a");
    app.modifiers = ModifiersState::ALT;
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    assert_eq!(app.scene.focus, "b");
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.focus, "c");

    // Back to B, navigate to brand-new D -> forward stack clears.
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.focus, "b");
    app.scene.go("d", now, true);
    app.modifiers = ModifiersState::ALT;
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.focus, "d", "navigating to new page D must clear forward history");

    // Reading pane keys must NOT swallow Alt+Right (same as Alt+Left).
    app.scene.go("c", now, true);
    app.key_on(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.focus, "d");
    assert!(app.scene.keys_to_notes());
    assert!(app.scene.notes_have_keys());
    app.modifiers = ModifiersState::ALT;
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.focus, "c", "Alt+Right must work even while notes have keys");

    assert!(app.scene.keys_to_notes());
    app.modifiers = ModifiersState::ALT;
    app.key_on(&Key::Named(NamedKey::ArrowLeft), None);
    app.modifiers = ModifiersState::empty();
    assert_eq!(app.scene.focus, "d", "Alt+Left must also work while notes have keys");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clickable_markdown_urls_in_reading_debrief_chat_and_unsafe_rejection() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("markdown-urls", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\n---\n[Source Paper](https://example.com/paper)\n\n[bad](javascript:alert(1))\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());

    let s = app.scene.scale;
    let (bx, top) = notes_body_origin(&app.scene);
    let safe_pt = ((bx + 24.0) * s, (top + 10.0) * s);
    let bad_pt = ((bx + 12.0) * s, (top + 46.0) * s);

    // 1. Hovering a safe [Source Paper](https://example.com/paper) link shows its URL in tip and pointer hand.
    app.cursor = safe_pt;
    app.scene.point_at(safe_pt.0, safe_pt.1);
    app.scene.frame(&gpu, Instant::now());
    assert!(
        app.scene.pointing(safe_pt.0, safe_pt.1),
        "hovering a safe Markdown URL link must switch cursor to pointer hand"
    );
    assert!(
        app.scene.drew("https://example.com/paper"),
        "hovering a safe Markdown URL link must show the URL in tooltip"
    );

    // Clicking it opens the URL via opened_urls and keeps focus on claim.
    app.mouse_down();
    assert!(!app.mouse_up());
    assert_eq!(
        app.opened_urls,
        vec!["https://example.com/paper".to_string()],
        "clicking [Source Paper](https://example.com/paper) must open the URL"
    );
    assert_eq!(app.scene.focus, "claim", "clicking a web URL must not navigate away from the centre page");

    // 2. Clicking an unsafe [bad](javascript:alert(1)) link does nothing.
    app.cursor = bad_pt;
    app.scene.point_at(bad_pt.0, bad_pt.1);
    assert!(
        !app.scene.pointing(bad_pt.0, bad_pt.1),
        "unsafe javascript: link must not show a clickable pointer hand"
    );
    app.mouse_down();
    assert!(!app.mouse_up());
    assert_eq!(
        app.opened_urls.len(),
        1,
        "clicking an unsafe javascript: Markdown link must not open anything"
    );

    // 3. Clickable Markdown URL inside Debrief prose opens via opened_urls.
    let mut card = crate::agents::Card {
        id: "run-url".into(),
        mode: crate::agents::RunMode::Free,
        model: Some("claude/claude-opus-5-5".into()),
        request: "Check docs".into(),
        focus: "claim".into(),
        started: 100,
        ended: Some(200),
        state: crate::agents::State::Done,
        doing: "Done".into(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: Some("[Docs](https://example.com/docs) explains the design.".into()),
        cost: None,
    };
    for page in [false, true] {
        let view = debrief_in_view(&mut app, &gpu, card.clone(), page);
        // (The link starts the first line under the title.)
        let words = app.scene.debrief_first_piece();
        let pt = ((words.x + 20.0) * s, (words.y + 10.0) * s);
        app.opened_urls.clear();
        app.cursor = pt;
        app.scene.point_at(pt.0, pt.1);
        app.mouse_down();
        assert!(!app.mouse_up());
        assert!(
            app.opened_urls.contains(&"https://example.com/docs".to_string()),
            "{view}: clicking [Docs](https://example.com/docs) in Debrief must open the URL; got {:?}",
            app.opened_urls
        );
        leave_debrief(&mut app, page);
    }

    // 4. Clickable Markdown URL inside Navigator Chat answer opens via opened_urls.
    app.scene.toggle_chat();
    let model = app.scene.chat.as_ref().unwrap().chat.model.clone();
    app.scene.chat.as_mut().unwrap().chat.turns.push(crate::models::Turn {
        who: crate::models::Who::Model(model),
        text: "[Chat Docs](https://example.com/chat-docs) covers this.".into(),
    });
    app.scene.frame(&gpu, Instant::now());
    let area = app.scene.layout.notes;
    let pad = if area.w >= 600.0 { 28.0 } else { 16.0 };
    // Header (10 + 34) + WHO line (20) + mid first line (10)
    let chat_link = ((area.x + pad + 28.0) * s, (area.y + 74.0) * s);
    app.cursor = chat_link;
    app.scene.point_at(chat_link.0, chat_link.1);
    app.mouse_down();
    assert!(!app.mouse_up());
    assert!(
        app.opened_urls.contains(&"https://example.com/chat-docs".to_string()),
        "clicking [Chat Docs](https://example.com/chat-docs) in Navigator Chat must open the URL; got {:?}",
        app.opened_urls
    );
    let _ = &mut card;
    let _ = std::fs::remove_dir_all(&dir);
}

/// Opens `card`'s debrief from the map or page mode, drawn once; returns
/// the view's name.
fn debrief_in_view(app: &mut App, gpu: &Gpu, card: crate::agents::Card, page: bool) -> &'static str {
    if page && !app.scene.page_view() {
        assert!(app.scene.open_page_mode(), "page mode opens");
    }
    app.scene.open_debrief(card, Instant::now());
    app.scene.frame(gpu, Instant::now());
    assert!(app.scene.debrief_screen_on() && app.scene.page_view() == page);
    if page { "page" } else { "map" }
}

/// Closes it, and the page mode `debrief_in_view` opened.
fn leave_debrief(app: &mut App, page: bool) {
    app.scene.close_debrief();
    if page {
        app.scene.close_page_mode();
    }
}

#[test]
fn debrief_chat_and_page_window_drag_select_and_copy() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("debrief-chat-pw-select", 1440.0, 900.0);
    app.scene.go("claim", Instant::now(), false);
    let s = app.scene.scale;

    // 1. Debrief drag-select + Ctrl+C copy.
    let card = crate::agents::Card {
        id: "run-sel".into(),
        mode: crate::agents::RunMode::Free,
        model: Some("claude/claude-opus-5-5".into()),
        request: "Summarize evidence".into(),
        focus: "claim".into(),
        started: 100,
        ended: Some(200),
        state: crate::agents::State::Done,
        doing: "Done".into(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: Some("Debrief evidence line one.".into()),
        cost: None,
    };
    for page in [false, true] {
        let view = debrief_in_view(&mut app, &gpu, card.clone(), page);
        let words = app.scene.debrief_words_rect();
        let y = (words.y + 10.0) * s;
        drag_select(&mut app, (words.x + 2.0) * s, y, (words.x + 300.0) * s, y);
        app.scene.copied = None;
        press_ctrl_c(&mut app);
        assert_eq!(
            app.scene.copied.as_deref(),
            Some("Debrief evidence line one."),
            "{view}: Ctrl+C in Debrief must copy the drag-selected Debrief prose"
        );
        leave_debrief(&mut app, page);
    }

    // 2. Navigator Chat: drag-select user bubble and assistant bubble; input TextInput Ctrl+C stays intact.
    app.scene.toggle_chat();
    let model = app.scene.chat.as_ref().unwrap().chat.model.clone();
    {
        let turns = &mut app.scene.chat.as_mut().unwrap().chat.turns;
        turns.push(crate::models::Turn {
            who: crate::models::Who::User,
            text: "User question alpha beta.".into(),
        });
        turns.push(crate::models::Turn {
            who: crate::models::Who::Model(model),
            text: "Assistant answer gamma delta.".into(),
        });
    }
    app.scene.frame(&gpu, Instant::now());
    let area = app.scene.layout.notes;
    let pad = if area.w >= 600.0 { 28.0 } else { 16.0 };
    let x1 = (area.x + pad) * s;
    let x2 = (area.x + pad + 320.0) * s;
    // User bubble line: header 10+34=44, YOU label 20 -> y = area.y + 64 + 10 = area.y + 74
    let user_y = (area.y + 74.0) * s;
    drag_select(&mut app, x1, user_y, x2, user_y);
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(
        app.scene.copied.as_deref(),
        Some("User question alpha beta."),
        "Ctrl+C in Navigator Chat must copy selected user bubble text"
    );

    // Assistant bubble line follows user block (head 20 + line_h ~21 + gap 14 = ~55) + assistant head 20 -> ~area.y + 149.
    // Find exact y by scanning down past the user bubble until selection yields assistant text.
    let mut got_assistant = None;
    for dy_off in [125.0f32, 132.0, 140.0, 148.0, 156.0] {
        let ay = (area.y + dy_off) * s;
        drag_select(&mut app, x1, ay, x2, ay);
        app.scene.copied = None;
        press_ctrl_c(&mut app);
        if app.scene.copied.as_deref() == Some("Assistant answer gamma delta.") {
            got_assistant = app.scene.copied.clone();
            break;
        }
    }
    assert_eq!(
        got_assistant.as_deref(),
        Some("Assistant answer gamma delta."),
        "Ctrl+C in Navigator Chat must copy selected assistant bubble text"
    );

    // When Chat's TextInput itself has a selection, Ctrl+C copies from TextInput without clobbering it.
    type_str(&mut app, "draft input");
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character("a".into()), None);
    app.modifiers = ModifiersState::empty();
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(
        app.scene.copied.as_deref(),
        Some("draft input"),
        "when Chat TextInput has a selection, Ctrl+C must copy from TextInput"
    );
    app.scene.toggle_chat();

    // 3. Detached Page Window (Ctrl+Shift+P): drag-select + copy and clickable Markdown link.
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nPage window quote.\n\n[Guide Link](https://example.com/pw)\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.open_page_window(720.0, 1280.0, 1.0);
    app.scene.page_frame(&gpu, Instant::now());
    let (pw_bx, pw_top) = notes_body_origin(&app.scene);
    drag_select(&mut app, pw_bx, pw_top + 10.0, pw_bx + 260.0, pw_top + 10.0);
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(
        app.scene.copied.as_deref(),
        Some("Page window quote."),
        "drag-select + Ctrl+C must work in the detached Page Window"
    );
    let pw_link = (pw_bx + 24.0, pw_top + 46.0);
    app.cursor = pw_link;
    app.scene.point_at(pw_link.0, pw_link.1);
    app.mouse_down();
    assert!(!app.mouse_up());
    assert!(
        app.opened_urls.contains(&"https://example.com/pw".to_string()),
        "clicking a Markdown URL link in the detached Page Window must open it; got {:?}",
        app.opened_urls
    );
    app.scene.close_page_window();

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn docs_document_text_selection_copy_and_markdown_urls() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (rel, terms) in [
        ("README.md", &["Ctrl+C", "http://"][..]),
        ("GUIDE.md", &["Ctrl+C", "http://"][..]),
        ("docs/reference/ui-and-views.md", &["Ctrl+C", "http://"][..]),
    ] {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        for term in terms {
            assert!(
                text.contains(term),
                "{rel} must document text selection/copy and clickable Markdown URLs (missing {term:?})"
            );
        }
    }
}

#[test]
fn reading_keyboard_tab_arrows_enter_opens_markdown_url_and_page_window_scale2_selects() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("reading-kb-url-pw2", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nOpen [Spec](https://example.com/spec) via keyboard.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());

    // Tab gives notes focus, ArrowRight outlines Target::Url, Enter queues and opens the URL.
    app.key_on(&Key::Named(NamedKey::Tab), None);
    assert!(app.scene.notes_have_keys());
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert_eq!(app.opened_urls, vec!["https://example.com/spec".to_string()]);

    // Page Window at scale 2.0: on_page text_mouse_down/drag/up selects exact text.
    app.scene.open_page_window(720.0, 1280.0, 2.0);
    app.scene.page_frame(&gpu, Instant::now());
    let (x1, x2, y) = app.scene.on_page(|scene| {
        let ps = scene.scale;
        let (bx, top) = notes_body_origin(scene);
        (bx * ps, (bx + 260.0) * ps, (top + 10.0) * ps)
    });
    assert!(app.scene.on_page(|scene| scene.text_mouse_down(x1, y, Instant::now())));
    assert!(app.scene.on_page(|scene| scene.text_mouse_drag(x2, y)));
    assert!(app.scene.on_page(|scene| scene.text_mouse_up()));
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(app.scene.copied.as_deref(), Some("Open Spec via keyboard."));
    app.scene.close_page_window();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hidden_debrief_selections_never_hijack_chat_or_overlay_panes() {
    for page in [false, true] {
        hidden_selections_stay_hidden(page);
    }
}

fn hidden_selections_stay_hidden(page: bool) {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app(if page { "debrief-hidden-sel-page" } else { "debrief-hidden-sel-map" }, 1440.0, 560.0);
    let s = app.scene.scale;
    app.scene.go("claim", Instant::now(), false);

    // Build a finished run debrief whose answer stop has prose in the docked pane.
    let card = crate::agents::Card {
        id: "r-hidden".into(),
        mode: crate::agents::RunMode::Free,
        model: Some("claude/claude-opus-5-5".into()),
        request: "Compare claim evidence".into(),
        focus: "claim".into(),
        started: 100,
        ended: Some(200),
        state: crate::agents::State::Done,
        doing: "Done".into(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: Some("Hidden debrief body prose here.".into()),
        cost: None,
    };
    let view = debrief_in_view(&mut app, &gpu, card.clone(), page);

    // Select prose inside the stop first.
    let words = app.scene.debrief_words_rect();
    let selected_dy = (words.y + 10.0) * s;
    drag_select(&mut app, (words.x + 2.0) * s, selected_dy, (words.x + 320.0) * s, selected_dy);
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(app.scene.copied.as_deref(), Some("Hidden debrief body prose here."), "{view}: precondition: must select Debrief body prose");

    // Case (c): Open Settings over the Debrief -> Ctrl+C must NOT copy hidden Debrief prose,
    // and pressing at the exact previously-selected Debrief y must NOT hit hidden Debrief selection.
    app.scene.toggle_settings();
    app.scene.frame(&gpu, Instant::now());
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_ne!(
        app.scene.copied.as_deref(),
        Some("Hidden debrief body prose here."),
        "{view}: Ctrl+C while Settings covers Debrief must not copy hidden Debrief prose"
    );
    let hit = app.scene.text_mouse_down((words.x + 2.0) * s, selected_dy, Instant::now());
    if page {
        // Page mode's own text is back in the middle (the settings close the
        // debrief), so the press is on that: the page's words, drawn there.
        assert!(!app.scene.debrief_open() && app.scene.text_area().contains(words.x + 2.0, words.y + 10.0), "{view}: only the page's text is under the press");
    } else {
        assert!(!hit, "{view}: mouse press in Settings must not hit hidden Debrief selection");
    }
    app.scene.text_mouse_up();
    app.scene.toggle_settings();

    // The debrief again, its prose selected, for the chat over it.
    debrief_in_view(&mut app, &gpu, card, page);
    drag_select(&mut app, (words.x + 2.0) * s, selected_dy, (words.x + 320.0) * s, selected_dy);
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(app.scene.copied.as_deref(), Some("Hidden debrief body prose here."), "{view}: selected again");

    // Case (b): On a short window (< SPLIT_MIN), open Chat over the Debrief so Chat takes
    // the whole side pane (`PaneShows::Chat`). Clicking/dragging in Chat must stay in Chat
    // (not flip back to Debrief) and copy Chat transcript, never hidden Debrief body!
    app.scene.frame(&gpu, Instant::now());
    app.scene.toggle_chat();
    assert!(
        app.scene.side_pane_is_open(scene::SidePane::Chat) && app.scene.debrief_screen_on(),
        "{view}: toggle_chat must open Chat over Debrief"
    );
    if let Some(chat) = app.scene.chat.as_mut() {
        chat.chat.turns.push(crate::models::Turn {
            who: crate::models::Who::User,
            text: "Chat transcript visible now.".into(),
        });
    }
    app.scene.frame(&gpu, Instant::now());

    // First verify Ctrl+C before clicking Chat does NOT copy hidden Debrief prose.
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_ne!(
        app.scene.copied.as_deref(),
        Some("Hidden debrief body prose here."),
        "Ctrl+C while Chat covers Debrief must not copy hidden Debrief prose"
    );

    // Now drag across the Chat message: must select and copy Chat text without flipping back to Debrief.
    let area = app.scene.layout.notes;
    let pad = if area.w >= 600.0 { 28.0 } else { 16.0 };
    let mut got_chat = None;
    for dy_off in (50..=170).step_by(10) {
        let cy = (area.y + dy_off as f32) * s;
        drag_select(&mut app, (area.x + pad) * s, cy, (area.x + pad + 320.0) * s, cy);
        app.scene.copied = None;
        press_ctrl_c(&mut app);
        if app.scene.copied.as_deref() == Some("Chat transcript visible now.") {
            got_chat = app.scene.copied.clone();
            break;
        }
    }
    assert_eq!(
        got_chat.as_deref(),
        Some("Chat transcript visible now."),
        "dragging in Chat over a docked Debrief must select and copy Chat text"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn multiline_user_chat_copy_preserves_hard_line_breaks_and_soft_wraps() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("chat-multiline-copy", 1440.0, 900.0);
    let s = app.scene.scale;
    app.scene.go("claim", Instant::now(), false);
    app.scene.toggle_chat();
    {
        let turns = &mut app.scene.chat.as_mut().unwrap().chat.turns;
        turns.push(crate::models::Turn {
            who: crate::models::Who::User,
            text: "line one\nline two\n\npara two".into(),
        });
    }
    app.scene.frame(&gpu, Instant::now());

    let area = app.scene.layout.notes;
    let pad = if area.w >= 600.0 { 28.0 } else { 16.0 };
    let x1 = (area.x + pad) * s;
    let x2 = (area.x + pad + 320.0) * s;
    let y1 = (area.y + 74.0) * s;
    let y2 = (area.y + 150.0) * s;
    drag_select(&mut app, x1, y1, x2, y2);
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(
        app.scene.copied.as_deref(),
        Some("line one\nline two\n\npara two"),
        "copying a multi-line user chat message must preserve hard line breaks and blank lines"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A chat with something said in it, open, through the window's keys.
fn app_with_a_said_chat(name: &str) -> (App, delve::testdir::TestDir) {
    let (mut app, dir) = app(name, 1440.0, 900.0);
    app.scene.toggle_chat();
    app.scene.chat.as_mut().unwrap().chat.turns.push(crate::models::Turn { who: crate::models::Who::User, text: "What's here?".into() });
    (app, dir)
}

/// Dec 8 2026: Esc's close ask lasts exactly one key, including keys the
/// app takes before the chat sees them (Ctrl+K opens Find over the chat).
/// Without that, Esc, Ctrl+K, Esc (closes Find), Esc threw the chat away.
#[test]
fn a_close_ask_is_cancelled_by_a_key_the_chat_never_sees() {
    // Through `key_from`, as the window sends every key (`key_on` skips
    // `key_in`, where the ask is called off).
    let esc = Key::Named(NamedKey::Escape);
    let (mut app, _dir) = app_with_a_said_chat("close-ask-ctrl-k");
    app.key_from(Win::Main, &esc, None);
    assert!(app.scene.chat_open(), "the first Esc asks");
    app.modifiers = ModifiersState::CONTROL;
    app.key_from(Win::Main, &Key::Character("k".into()), None);
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.find.is_some(), "Ctrl+K opens Find over the chat");
    app.key_from(Win::Main, &esc, None);
    assert!(app.scene.find.is_none() && app.scene.chat_open(), "Esc closes Find");
    app.key_from(Win::Main, &esc, None);
    assert!(app.scene.chat_open(), "Ctrl+K cancelled the ask: this Esc asks again");
    app.key_from(Win::Main, &esc, None);
    assert!(!app.scene.chat_open(), "and the next one closes");
}

/// A held Esc asks once: its repeats never answer the ask (9.5c's rule),
/// so holding Esc can't throw the chat away.
#[test]
fn a_held_esc_asks_once_and_never_closes_the_chat() {
    let (mut app, _dir) = app_with_a_said_chat("close-ask-held");
    let (esc, physical) = (Key::Named(NamedKey::Escape), winit::keyboard::PhysicalKey::Code(winit::keyboard::KeyCode::Escape));
    app.key_press(Win::Main, &esc, physical, None, false);
    for _ in 0..5 {
        app.key_press(Win::Main, &esc, physical, None, true);
    }
    assert!(app.scene.chat_open(), "a held Esc only asks");
    app.key_press(Win::Main, &esc, physical, None, false);
    assert!(!app.scene.chat_open(), "a second, separate press closes it");
}

/// The CHAT bar's Esc cap does what Esc does: a click asks, and a second
/// click closes (round 2 review: the press called the ask off before the
/// click's Esc fired, so it asked forever).
#[test]
fn two_clicks_on_the_esc_cap_close_a_said_chat() {
    let Some(gpu) = gpu() else { return };
    use scene::caps::Bar::Bottom;
    let (mut app, _dir) = app_with_a_said_chat("close-ask-cap");
    click_cap(&mut app, &gpu, Bottom, "Esc");
    assert!(app.scene.chat_open() && app.scene.chat_close_asked(), "the first click asks");
    click_cap(&mut app, &gpu, Bottom, "Esc");
    assert!(!app.scene.chat_open(), "the second click closes, as a second Esc would");
}

/// A right-click and the mouse's Back and Forward buttons call the ask off
/// too (round 3 review: the right-click's menu took the next Esc, so Esc,
/// right-click, Esc, Esc threw the chat away).
#[test]
fn a_close_ask_is_cancelled_by_a_right_click_and_the_side_buttons() {
    let esc = Key::Named(NamedKey::Escape);
    let (mut app, _dir) = app_with_a_said_chat("close-ask-right");
    for (what, press) in [
        ("a right-click", (|app: &mut App| app.scene.right_click(5.0, 5.0, Instant::now())) as fn(&mut App)),
        ("Back", |app: &mut App| app.mouse_back()),
        ("Forward", |app: &mut App| app.mouse_forward()),
        // Round 4: a link from outside opens the review list over the chat.
        ("a Review link", |app: &mut App| app.scene.apply_deep_link(&delve::deeplink::DeepLink::Review { pages: Vec::new(), library: None }, Instant::now())),
        ("a Page link", |app: &mut App| app.scene.apply_deep_link(&delve::deeplink::DeepLink::Page { id: "claim".into(), library: None }, Instant::now())),
    ] {
        app.key_from(Win::Main, &esc, None);
        assert!(app.scene.chat_close_asked(), "{what}: Esc asks");
        press(&mut app);
        assert!(!app.scene.chat_close_asked(), "{what} calls the ask off");
        assert!(app.scene.chat_open());
        app.scene.menu = None;
        app.scene.close_find();
    }
}

/// A mouse press anywhere between the two Escs cancels the ask too.
#[test]
fn a_close_ask_is_cancelled_by_a_mouse_press() {
    let esc = Key::Named(NamedKey::Escape);
    let (mut app, _dir) = app_with_a_said_chat("close-ask-mouse");
    app.key_from(Win::Main, &esc, None);
    assert!(app.scene.chat_close_asked());
    app.cursor = (5.0, 5.0);
    app.mouse_down();
    app.key_from(Win::Main, &esc, None);
    assert!(app.scene.chat_open(), "a press cancelled the ask: this Esc asks again");
    app.key_from(Win::Main, &esc, None);
    assert!(!app.scene.chat_open());
}

#[test]
fn hidden_reading_selection_never_eats_esc_when_chat_or_debrief_is_open() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("hidden-reading-esc", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nAlpha beta gamma delta.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());

    // Drag-select a quote in Reading and verify Ctrl+C copies it.
    let s = app.scene.scale;
    let (bx, top) = notes_body_origin(&app.scene);
    let y = (top + 10.0) * s;
    drag_select(&mut app, bx * s, y, (bx + 220.0) * s, y);
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(app.scene.copied.as_deref(), Some("Alpha beta gamma delta."), "Reading selection must be active before opening Chat");

    // Open Chat (hiding Reading), then press Esc in the empty Chat. Since
    // Dec 8 2026 that Esc closes the chat (it used to reach the map's
    // select_centre); either way it must not be eaten by the hidden Reading
    // selection.
    app.scene.toggle_chat();
    app.scene.frame(&gpu, Instant::now());
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(!app.scene.chat_open(), "Esc in empty Chat must close it, not be eaten by a hidden Reading selection");
    app.scene.frame(&gpu, Instant::now());

    // Now re-select in Reading, open a docked Debrief (hiding Reading), and press Esc:
    // the first Esc must close Debrief rather than silently clearing the hidden Reading selection.
    drag_select(&mut app, bx * s, y, (bx + 220.0) * s, y);
    let card = crate::agents::Card {
        id: "run-esc".into(),
        mode: crate::agents::RunMode::Free,
        model: Some("claude/claude-opus-5-5".into()),
        request: "Check Esc".into(),
        focus: "claim".into(),
        started: 100,
        ended: Some(200),
        state: crate::agents::State::Done,
        doing: "Done".into(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: Some("Docked debrief summary.".into()),
        cost: None,
    };
    app.scene.open_debrief(card, Instant::now());
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.side_pane_is_open(scene::SidePane::Debrief));
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert!(
        !app.scene.side_pane_is_open(scene::SidePane::Debrief),
        "first Esc on a docked Debrief must close it, not be eaten by a hidden Reading selection"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn wrapped_markdown_url_merges_into_one_tab_stop() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("wrapped-url-tab", 1100.0, 900.0);
    let md = "\
---
title: Claim
kind: claim
parents:
  - topic
---

Read [A very long source paper title that wraps across two or more visual lines in a narrow pane](https://example.com/wrapped) and then [Tail](https://example.com/tail).
";
    std::fs::write(dir.join("pages/claim.md"), md).unwrap();
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());

    // Tab into notes, ArrowRight + Enter opens the wrapped URL once.
    app.key_on(&Key::Named(NamedKey::Tab), None);
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert_eq!(app.opened_urls, vec!["https://example.com/wrapped".to_string()]);

    // One more ArrowRight + Enter must advance straight to Tail (not stop twice on wrapped).
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    app.key_on(&Key::Named(NamedKey::Enter), None);
    assert_eq!(
        app.opened_urls,
        vec![
            "https://example.com/wrapped".to_string(),
            "https://example.com/tail".to_string(),
        ],
        "a wrapped Markdown web link must be a single Tab stop, not two"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hidden_side_pane_blocks_reading_copy_and_esc() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("hidden-side-pane-reading", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nAlpha beta gamma delta.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());

    // Drag-select a quote while Reading Pane is visible.
    let s = app.scene.scale;
    let (bx, top) = notes_body_origin(&app.scene);
    let y = (top + 10.0) * s;
    drag_select(&mut app, bx * s, y, (bx + 220.0) * s, y);
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(app.scene.copied.as_deref(), Some("Alpha beta gamma delta."));

    // Hide the side pane (side_placement = Hidden -> layout.notes has zero size).
    app.scene.apply_layout_cfg(delve::layout::LayoutConfig {
        side_placement: delve::layout::SidePlacement::Hidden,
        ..delve::layout::LayoutConfig::default()
    });
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.layout.notes.w <= 0.0 || app.scene.layout.notes.h <= 0.0);

    // Ctrl+C must NOT copy invisible Reading text; it must run CoreAction::Hold (copying page title).
    app.scene.copied = None;
    app.scene.hold = None;
    press_ctrl_c(&mut app);
    assert_eq!(app.scene.copied.as_deref(), Some("Claim"), "Ctrl+C with hidden side pane copies page title, not hidden Reading text");
    assert_eq!(app.scene.hold.as_deref(), Some("claim"), "Ctrl+C with hidden side pane must trigger CoreAction::Hold");

    // Esc must reach the map (select_centre), not be eaten by the hidden Reading selection.
    app.key_on(&Key::Named(NamedKey::ArrowRight), None);
    assert_ne!(app.scene.selection, delve_render::plex::Selection::Center);
    app.key_on(&Key::Named(NamedKey::Escape), None);
    assert_eq!(
        app.scene.selection,
        delve_render::plex::Selection::Center,
        "Esc with hidden side pane must not be eaten by hidden Reading selection"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chat_transcript_drag_clears_input_selection_for_ctrl_c() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("chat-input-vs-transcript-copy", 1440.0, 900.0);
    let s = app.scene.scale;
    app.scene.go("claim", Instant::now(), false);
    app.scene.toggle_chat();
    let model = app.scene.chat.as_ref().unwrap().chat.model.clone();
    {
        let chat = app.scene.chat.as_mut().unwrap();
        chat.chat.turns.push(crate::models::Turn {
            who: crate::models::Who::Model(model),
            text: "Transcript reply text.".into(),
        });
        chat.input.set_text("draft");
        chat.input.select_all();
    }
    app.scene.frame(&gpu, Instant::now());

    // Drag-select the transcript reply above the input box.
    let area = app.scene.layout.notes;
    let pad = if area.w >= 600.0 { 28.0 } else { 16.0 };
    let y = (area.y + 74.0) * s;
    drag_select(&mut app, (area.x + pad) * s, y, (area.x + pad + 260.0) * s, y);

    // Ctrl+C must copy the transcript selection just made, not the stale input selection.
    app.scene.copied = None;
    press_ctrl_c(&mut app);
    assert_eq!(
        app.scene.copied.as_deref(),
        Some("Transcript reply text."),
        "dragging in Chat transcript must clear input selection so Ctrl+C copies the transcript"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn focus_loss_and_page_window_toggle_end_active_text_drag() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("focus-loss-text-drag", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nAlpha beta gamma delta.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());

    let s = app.scene.scale;
    let (bx, top) = notes_body_origin(&app.scene);
    let pt = ((bx + 10.0) * s, (top + 10.0) * s);

    // 1. Focus loss mid-drag must end the text drag.
    app.cursor = pt;
    app.scene.point_at(pt.0, pt.1);
    app.mouse_down();
    assert!(app.scene.text_dragging(), "mouse_down in Reading prose starts text drag");
    app.focus_changed(false);
    assert!(!app.scene.text_dragging(), "focus_changed(false) must end active text drag");

    // 2. Opening and closing Page Window mid-drag must end the text drag.
    // (A press 10 px on, so it isn't the second click of a double-click,
    // which opens writing since plan 9.3d.)
    app.cursor = (pt.0 + 10.0 * s, pt.1);
    app.mouse_down();
    assert!(app.scene.text_dragging());
    app.scene.open_page_window(600.0, 800.0, 1.0);
    assert!(!app.scene.text_dragging(), "open_page_window must end active text drag");

    app.scene.page_frame(&gpu, Instant::now());
    let (pbx, ptop) = notes_body_origin(&app.scene);
    app.scene.on_page(|sc| {
        sc.text_mouse_down((pbx + 10.0) * sc.scale, (ptop + 10.0) * sc.scale, Instant::now());
    });
    assert!(app.scene.text_dragging());
    app.scene.close_page_window();
    assert!(!app.scene.text_dragging(), "close_page_window must end active text drag");

    let _ = std::fs::remove_dir_all(&dir);
}

// ---- Polish Step 4 (9.4): In-Window Properties Metadata & Source Editor ----

fn press_ctrl_key(app: &mut App, ch: &str) {
    app.modifiers = ModifiersState::CONTROL;
    app.key_on(&Key::Character(ch.into()), None);
    app.modifiers = ModifiersState::empty();
}

fn press_ctrl_shift_key(app: &mut App, ch: &str) {
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    app.key_on(&Key::Character(ch.into()), None);
    app.modifiers = ModifiersState::empty();
}

fn press_named(app: &mut App, key: NamedKey) {
    app.modifiers = ModifiersState::empty();
    app.key_on(&Key::Named(key), None);
}

#[test]
fn properties_toggle_palette_menu_and_non_thought_guard() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("props-toggle-guard", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nwhen: 1946\nwhere: New York\nsubjects: [history, media]\nstops: at Le Bon\nparents:\n  - topic\n---\nBody text.\n",
    )
    .unwrap();
    app.scene.reload();
    let now = Instant::now();
    app.scene.go("claim", now, false);

    // Command palette lists "edit properties" with Ctrl+I.
    let rows = app.scene.command_rows("edit properties");
    assert!(
        rows.iter().any(|r| r.id == "core.toggle_properties" && r.label == "edit properties" && r.key == "Ctrl+I"),
        "Command Palette must list core.toggle_properties: {rows:?}"
    );

    // Hub right-click menu on a Kind::Thought has enabled "Edit properties".
    app.scene.frame(&gpu, now);
    app.scene.selection = Selection::Center;
    app.scene.menu_for_selection(now);
    let hub_rows = app.scene.menu_rows();
    let props_row = hub_rows.iter().find(|r| r.words == "Edit properties").expect("Edit properties in hub menu");
    assert!(props_row.why.is_none(), "enabled on Kind::Thought: {:?}", props_row.why);
    press_named(&mut app, NamedKey::Escape);

    // Hub right-click menu on Kind::Root has "Edit properties" greyed with a reason.
    app.scene.go(graph::ROOT, now, true);
    app.scene.frame(&gpu, now);
    app.scene.selection = Selection::Center;
    app.scene.menu_for_selection(now);
    let root_rows = app.scene.menu_rows();
    let root_props = root_rows.iter().find(|r| r.words == "Edit properties").expect("Edit properties in root hub menu");
    assert!(root_props.why.is_some(), "greyed on Kind::Root");
    press_named(&mut app, NamedKey::Escape);

    // Ctrl+I on Kind::Root refuses with a message mentioning Ctrl+Alt+O and does not open Properties.
    press_ctrl_key(&mut app, "i");
    let said = app.scene.said_text().unwrap_or("");
    assert!(said.contains("Ctrl+Alt+O"), "refusal must mention Ctrl+Alt+O: '{said}'");
    app.scene.frame(&gpu, now);
    assert!(!app.scene.drew("PROPERTIES"), "Properties must stay closed on Root");

    // Ctrl+I on Kind::Thought opens Properties pre-populated with current metadata; Ctrl+I / Esc close it.
    app.scene.go("claim", now, true);
    press_ctrl_key(&mut app, "i");
    app.scene.frame(&gpu, now);
    assert!(app.scene.drew("PROPERTIES"), "Ctrl+I must open Properties on a Thought");
    assert!(app.scene.drew("1946"), "when pre-populated");
    assert!(app.scene.drew("New York"), "where pre-populated");
    assert!(app.scene.drew("history, media"), "subjects pre-populated");
    assert!(app.scene.drew("at Le Bon"), "stops pre-populated");

    press_named(&mut app, NamedKey::Escape);
    app.scene.frame(&gpu, now);
    assert!(!app.scene.drew("PROPERTIES"), "Esc closes Properties when no draft is dirty");

    press_ctrl_key(&mut app, "i");
    app.scene.frame(&gpu, now);
    assert!(app.scene.drew("PROPERTIES"), "Ctrl+I reopens Properties");
    press_ctrl_key(&mut app, "i");
    app.scene.frame(&gpu, now);
    assert!(!app.scene.drew("PROPERTIES"), "Ctrl+I toggles Properties closed");

    // Navigating to another Thought refreshes drafts; navigating to Root closes Properties.
    press_ctrl_key(&mut app, "i");
    app.scene.go("kid", now, true);
    app.scene.frame(&gpu, now);
    assert!(app.scene.drew("PROPERTIES"), "Properties stays open on another Thought");
    assert!(!app.scene.drew("history, media") && !app.scene.drew("at Le Bon"), "old page metadata must not linger");
    app.scene.go(graph::ROOT, now, true);
    app.scene.frame(&gpu, now);
    assert!(!app.scene.drew("PROPERTIES"), "navigating to Root closes Properties");

    // Opening Note Editor (Ctrl+E), Studio, Settings, Health, or Chat closes Properties,
    // and opening Properties while Note Editor is open saves/closes Note Editor.
    app.scene.go("claim", now, true);
    press_ctrl_key(&mut app, "i");
    press_ctrl_key(&mut app, "e");
    assert!(app.scene.edit.is_some(), "Ctrl+E opens Note Editor");
    app.scene.frame(&gpu, now);
    assert!(!app.scene.drew("PROPERTIES"), "Ctrl+E closes Properties");
    press_ctrl_key(&mut app, "i");
    assert!(app.scene.edit.is_none(), "Ctrl+I saves/closes open Note Editor");
    app.scene.frame(&gpu, now);
    assert!(app.scene.drew("PROPERTIES"), "Ctrl+I opens Properties after closing Note Editor");

    press_ctrl_shift_key(&mut app, "d");
    assert!(app.scene.side_pane_is_open(SidePane::Studio));
    press_ctrl_shift_key(&mut app, "d");
    app.scene.frame(&gpu, now);
    assert!(!app.scene.drew("PROPERTIES"), "opening Studio closed Properties");

    press_ctrl_key(&mut app, "i");
    press_ctrl_key(&mut app, ",");
    assert!(app.scene.side_pane_is_open(SidePane::Settings));
    press_ctrl_key(&mut app, ",");
    app.scene.frame(&gpu, now);
    assert!(!app.scene.drew("PROPERTIES"), "opening Settings closed Properties");

    press_ctrl_key(&mut app, "i");
    press_ctrl_key(&mut app, "g");
    assert!(app.scene.side_pane_is_open(SidePane::Health));
    press_ctrl_key(&mut app, "g");
    app.scene.frame(&gpu, now);
    assert!(!app.scene.drew("PROPERTIES"), "opening Health closed Properties");

    press_ctrl_key(&mut app, "i");
    press_ctrl_key(&mut app, "j");
    assert!(app.scene.side_pane_is_open(SidePane::Chat));
    press_ctrl_key(&mut app, "j");
    app.scene.frame(&gpu, now);
    assert!(!app.scene.drew("PROPERTIES"), "opening Chat closed Properties");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn properties_metadata_mutations_ime_and_undo() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("props-mutations-undo", 1440.0, 900.0);
    let initial = "---\n# keep this comment\ntitle: Claim\nkind: claim\nlabel: DOCUMENTED\ncustom_note: untouched\nparents:\n  - topic\n---\nExact body prose.\n";
    let path = dir.join("pages/claim.md");
    std::fs::write(&path, initial).unwrap();
    app.scene.reload();
    let now = Instant::now();
    app.scene.go("claim", now, false);

    // Open Properties: focus starts on Kind (currently Claim).
    press_ctrl_key(&mut app, "i");

    // 1. Kind -> Question: writes kind: question + state: open, removes label:, Ctrl+Z restores exact bytes.
    press_named(&mut app, NamedKey::ArrowRight);
    press_named(&mut app, NamedKey::Enter);
    let after_kind = std::fs::read_to_string(&path).unwrap();
    assert!(after_kind.contains("kind: question"), "expected kind: question:\n{after_kind}");
    assert!(after_kind.contains("state: open"), "expected state: open:\n{after_kind}");
    assert!(!after_kind.contains("label:"), "question must remove label:\n{after_kind}");
    assert!(after_kind.contains("# keep this comment") && after_kind.contains("custom_note: untouched") && after_kind.ends_with("Exact body prose.\n"));
    press_ctrl_key(&mut app, "z");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial, "Ctrl+Z restores exact file after kind edit");

    // 2. When via IME commit, commit on Enter, undo via Ctrl+Z, and clear on empty.
    press_named(&mut app, NamedKey::Tab); // -> When
    app.ime_commit("1946");
    press_named(&mut app, NamedKey::Enter);
    let after_when = std::fs::read_to_string(&path).unwrap();
    assert!(after_when.contains("when: 1946"), "expected when: 1946:\n{after_when}");
    assert!(after_when.contains("# keep this comment") && after_when.ends_with("Exact body prose.\n"));
    // Clear when to empty -> removes when: line.
    press_ctrl_key(&mut app, "a");
    press_named(&mut app, NamedKey::Backspace);
    press_named(&mut app, NamedKey::Enter);
    let after_when_clear = std::fs::read_to_string(&path).unwrap();
    assert!(!after_when_clear.contains("when:"), "empty when clears frontmatter line:\n{after_when_clear}");
    press_ctrl_key(&mut app, "z");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), after_when, "Ctrl+Z restores when: 1946");
    app.scene.frame(&gpu, now);
    assert!(app.scene.drew("1946"), "open Properties refreshes input value on Ctrl+Z");
    press_ctrl_key(&mut app, "z");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial, "second Ctrl+Z restores initial");

    // 3. Where via IME commit + Ctrl+Z.
    press_named(&mut app, NamedKey::Tab); // -> Where
    app.ime_commit("New York");
    press_named(&mut app, NamedKey::Enter);
    let after_where = std::fs::read_to_string(&path).unwrap();
    assert!(after_where.contains("where: New York"), "expected where: New York:\n{after_where}");
    press_ctrl_key(&mut app, "z");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);

    // 4. Subjects via IME commit + invalid subject error keeps draft + Ctrl+Z.
    press_named(&mut app, NamedKey::Tab); // -> Subjects
    app.ime_commit("bad:word");
    press_named(&mut app, NamedKey::Enter);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial, "invalid subject must not write");
    assert!(app.scene.said_text().unwrap_or("").contains("isn't a subject"), "error in Just changed: {:?}", app.scene.said_text());
    app.scene.frame(&gpu, now);
    assert!(app.scene.drew("bad:word"), "draft text kept after validation error");
    press_ctrl_key(&mut app, "a");
    app.ime_commit("history, media");
    press_named(&mut app, NamedKey::Enter);
    let after_subj = std::fs::read_to_string(&path).unwrap();
    assert!(after_subj.contains("subjects: [history, media]"), "expected subjects:\n{after_subj}");
    press_ctrl_key(&mut app, "z");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);

    // 5. Stops via IME commit + Ctrl+Z.
    press_named(&mut app, NamedKey::Tab); // -> Stops
    app.ime_commit("at Le Bon");
    press_named(&mut app, NamedKey::Enter);
    let after_stops = std::fs::read_to_string(&path).unwrap();
    assert!(after_stops.contains("stops: at Le Bon"), "expected stops:\n{after_stops}");
    press_ctrl_key(&mut app, "z");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn properties_add_source_with_read_depth_and_undo() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("props-add-source", 1440.0, 900.0);
    let initial = "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nBody text.\n";
    let path = dir.join("pages/claim.md");
    std::fs::write(&path, initial).unwrap();
    app.scene.reload();
    let now = Instant::now();
    app.scene.go("claim", now, false);

    press_ctrl_key(&mut app, "i");
    // Tab 5 times: Kind -> When -> Where -> Subjects -> Stops -> Source.
    for _ in 0..5 {
        press_named(&mut app, NamedKey::Tab);
    }

    // Empty source refuses cleanly and writes nothing.
    press_named(&mut app, NamedKey::Enter);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
    assert!(app.scene.said_text().unwrap_or("").contains("source"), "empty source refusal: {:?}", app.scene.said_text());

    // Source already containing (read: full) refuses without losing draft.
    app.ime_commit("Bernays (1928) (read: full)");
    press_named(&mut app, NamedKey::Enter);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
    assert!(app.scene.said_text().unwrap_or("").contains("already says (read:"), "duplicate read tag error: {:?}", app.scene.said_text());
    app.scene.frame(&gpu, now);
    assert!(app.scene.drew("Bernays (1928)"), "draft kept on source_text error");

    // Replace with clean source, pick `full` via ReadDepth (default is `excerpts`, ArrowLeft -> `full`), commit on Enter.
    press_ctrl_key(&mut app, "a");
    app.ime_commit("Bernays, Propaganda (1928), p. 9");
    press_named(&mut app, NamedKey::Tab); // -> ReadDepth
    press_named(&mut app, NamedKey::ArrowLeft); // excerpts -> full
    press_named(&mut app, NamedKey::Enter);

    let after = std::fs::read_to_string(&path).unwrap();
    assert!(after.contains("Bernays, Propaganda (1928), p. 9 (read: full)"), "expected formatted source:\n{after}");
    assert_eq!(app.scene.thought().sources.len(), 1);
    app.scene.frame(&gpu, now);
    assert_eq!(app.scene.rendered_source_count(), 1, "Reading Pane shows numbered ## Sources live");

    // Ctrl+Z undoes cleanly.
    press_ctrl_key(&mut app, "z");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
    assert!(app.scene.thought().sources.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn properties_ime_shortcuts_page_window_and_docs() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = page_app("props-ime-page", 1440.0, 900.0, 620.0, 900.0);
    let now = Instant::now();
    app.scene.go("claim", now, true);
    press_ctrl_key(&mut app, "i");
    press_named(&mut app, NamedKey::Tab); // -> When (TextInput focused)

    // Single-letter map shortcuts must not leak to the map while editing Properties!
    for ch in ["t", "l", "h"] {
        app.key_on(&Key::Character(ch.into()), Some(ch));
    }
    assert!(!app.scene.cover_open(), "T/L must not open Timeline/Lineage");
    assert_eq!(app.scene.focus, "claim", "focus must not leave claim");
    press_named(&mut app, NamedKey::Backspace);
    assert_eq!(app.scene.focus, "claim", "Backspace must not navigate back");

    // Works in detached Page Window too.
    app.scene.page_frame(&gpu, now);
    assert!(app.scene.drew("PROPERTIES"), "Properties renders inside detached Page Window");

    // Docs document Ctrl+I Properties editing and read depth.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    let guide = std::fs::read_to_string(root.join("GUIDE.md")).unwrap();
    let ref_ui = std::fs::read_to_string(root.join("docs/reference/ui-and-views.md")).unwrap();
    assert!(readme.contains("Ctrl+I"), "README.md must document Ctrl+I");
    assert!(guide.contains("Ctrl+I"), "GUIDE.md must document Ctrl+I");
    assert!(ref_ui.contains("Ctrl+I") && ref_ui.contains("excerpts"), "docs/reference/ui-and-views.md must document Ctrl+I and read depth");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn properties_typing_through_key_in_never_flashes_refused_map_caps_or_starts_pulses() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = page_app("props-key-in-no-refusal", 1440.0, 900.0, 620.0, 900.0);
    let now = Instant::now();
    app.scene.go("claim", now, false);
    app.scene.history.clear();
    app.scene.frame(&gpu, now);
    press_ctrl_key(&mut app, "i");
    assert!(!app.scene.bar_is_map(), "Properties open must leave map bar mode (shows PROPERTIES mode hints)");
    app.scene.frame(&gpu, now);

    // Focus Where (empty on fixture's claim) and type 'l', '=', 't', Backspace through real `key_in`.
    press_named(&mut app, NamedKey::Tab); // When
    press_named(&mut app, NamedKey::Tab); // Where
    let before = app.scene.said_text().map(str::to_string);
    for ch in ["l", "=", "t"] {
        app.key_in(&Key::Character(ch.into()), Some(ch));
        assert_eq!(app.scene.said_text().map(str::to_string), before, "typing '{ch}' into Properties must never flash a map-cap refusal in Just changed");
    }
    app.key_in(&Key::Named(NamedKey::Backspace), None);
    assert_eq!(app.scene.said_text().map(str::to_string), before, "Backspace in Properties with empty history must not flash a map-cap refusal");
    assert_eq!(app.scene.focus, "claim");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Polish 9.5a: the review list's new keys reach it through the real
/// key path (`key_in`): G groups by run, Space is the list's, ⇧Enter and
/// ⇧Delete refuse on a row no run claims, and none flashes a map cap.
#[test]
fn the_review_lists_new_keys_come_through_key_in() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("review-sets-keys", 1440.0, 900.0);
    let golf = "---\ntitle: Golf\nkind: claim\nlabel: agent: DISPUTED\nparents:\n  - topic\n---\nText.\n";
    std::fs::write(dir.join("pages/golf.md"), golf).unwrap();
    app.scene.reload();
    app.modifiers = ModifiersState::CONTROL;
    app.key_in(&Key::Character("r".into()), Some("r"));
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.find.as_ref().is_some_and(|f| f.mode == Mode::Review), "Ctrl+R opens the list");
    let before = app.scene.said_text().map(str::to_string);
    app.key_in(&Key::Character("g".into()), Some("g"));
    assert_eq!(app.scene.said_text().map(str::to_string), before, "G is the list's, no map refusal");
    app.scene.frame(&gpu, Instant::now());
    assert!(app.scene.drew("NOT FROM A RUN · 1"), "G grouped the list by run");
    app.key_in(&Key::Character(" ".into()), Some(" "));
    assert!(app.scene.find.as_ref().is_some_and(|f| f.mode == Mode::Review), "Space keeps the list open");
    app.modifiers = ModifiersState::SHIFT;
    app.key_in(&Key::Named(NamedKey::Enter), None);
    assert_eq!(std::fs::read_to_string(dir.join("pages/golf.md")).unwrap(), golf, "⇧Enter wrote nothing");
    assert!(app.scene.said_text().is_some_and(|s| s.contains("run")), "{:?}", app.scene.said_text());
    app.key_in(&Key::Named(NamedKey::Delete), None);
    app.key_in(&Key::Named(NamedKey::Delete), None);
    assert_eq!(std::fs::read_to_string(dir.join("pages/golf.md")).unwrap(), golf, "⇧Delete wrote nothing");
    assert!(app.scene.find.as_ref().is_some_and(|f| f.mode == Mode::Review), "the list stays open");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.5c (Dec 8 2026): the hand-kept list of keys that never repeat holds
/// only the palette and style toggles. ⇧Enter and ⇧Delete in the review
/// list (review round 1) and Del on HEALTH's strays (9.5b) left it: the
/// general rule in `App::key_press` acts on them once per press, tested
/// through held keys in `held_tests.rs`.
#[test]
fn only_the_toggles_are_kept_from_repeating_by_hand() {
    let (mut app, _dir) = app("hand-list", 1440.0, 900.0);
    let delete = Key::Named(NamedKey::Delete);
    app.modifiers = ModifiersState::CONTROL;
    app.key_in(&Key::Character("r".into()), Some("r"));
    app.modifiers = ModifiersState::SHIFT;
    assert!(!app.is_non_repeating_global(&delete), "⇧Delete in the list: the general rule");
    assert!(!app.is_non_repeating_global(&Key::Named(NamedKey::Enter)), "⇧Enter in the list: the general rule");
    app.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT;
    assert!(app.is_non_repeating_global(&Key::Character("T".into())), "Ctrl+Shift+T switches once");
}

/// 9.7d: Ctrl+L opens the standalone label picker through `App::key_in`, swallows
/// map hotkeys without flashing cap refusals or pulses, and toggles closed on Ctrl+L.
#[test]
fn ctrl_l_label_picker_through_key_in_swallows_map_keys_and_toggles_closed() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("lc2-ctrl-l-key-in", 1440.0, 900.0);
    let now = Instant::now();
    let before_file = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    app.scene.go("claim", now, true);
    app.scene.frame(&gpu, now);

    app.modifiers = ModifiersState::CONTROL;
    app.key_in(&Key::Character("l".into()), Some("l"));
    app.modifiers = ModifiersState::empty();
    assert!(app.scene.modal_is_open(crate::scene::Modal::Menu), "Ctrl+L opens label picker");
    assert!(!app.scene.bar_is_map(), "label picker replaces map bar with LABEL hints");
    assert_eq!(std::fs::read_to_string(dir.join("pages/claim.md")).unwrap(), before_file, "opening picker writes nothing");
    app.scene.frame(&gpu, now);

    let before_said = app.scene.said_text().map(str::to_string);
    for ch in ["t", "=", "l"] {
        app.key_in(&Key::Character(ch.into()), Some(ch));
        assert!(app.scene.modal_is_open(crate::scene::Modal::Menu), "'{ch}' keeps label picker open");
        assert!(!app.scene.cover_open(), "'{ch}' must not open a cover under picker");
        assert_eq!(app.scene.said_text().map(str::to_string), before_said, "'{ch}' must not flash a refusal");
    }

    // Ctrl+L again toggles closed with nothing written.
    app.modifiers = ModifiersState::CONTROL;
    app.key_in(&Key::Character("l".into()), Some("l"));
    app.modifiers = ModifiersState::empty();
    assert!(!app.scene.modal_is_open(crate::scene::Modal::Menu), "second Ctrl+L closes picker");
    assert_eq!(std::fs::read_to_string(dir.join("pages/claim.md")).unwrap(), before_file, "closing picker writes nothing");
    let _ = std::fs::remove_dir_all(&dir);
}
