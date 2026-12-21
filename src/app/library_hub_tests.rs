//! Step 10.9b-1 tests: recent libraries store, top-bar library chip,
//! `CoreAction::LibraryHub`, `Esc` return to active map, in-place switch,
//! and `Shift+Enter` new-window spawn.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use delve::actions::CoreAction;
use delve::libraries::{known_libraries, read_recent, recent_file, record_recent, MAX_RECENT};
use delve::testdir::TestDir;
use winit::keyboard::{Key, ModifiersState, NamedKey, NativeKeyCode, PhysicalKey};

use super::*;
use crate::config::Config;
use crate::scene::welcome::Choice;

struct StateHomeGuard;

impl StateHomeGuard {
    fn set(dir: &Path) -> Self {
        delve::state::set_home(Some(dir.to_path_buf()));
        Self
    }
}

impl Drop for StateHomeGuard {
    fn drop(&mut self) {
        delve::state::set_home(None);
    }
}

struct ConfigOverrideGuard;

impl ConfigOverrideGuard {
    fn set(cfg: Config) -> Self {
        crate::config::set_override(Some(cfg));
        Self
    }
}

impl Drop for ConfigOverrideGuard {
    fn drop(&mut self) {
        crate::config::set_override(None);
    }
}

fn press(app: &mut App, key: Key, text: Option<&str>, mods: ModifiersState) {
    app.modifiers = mods;
    app.key_press(Win::Main, &key, PhysicalKey::Unidentified(NativeKeyCode::Unidentified), text, false);
    app.modifiers = ModifiersState::empty();
}

fn named(app: &mut App, key: NamedKey) {
    press(app, Key::Named(key), None, ModifiersState::empty());
}

fn typed(app: &mut App, s: &str) {
    for ch in s.chars() {
        let one = ch.to_string();
        press(app, Key::Character(one.as_str().into()), Some(&one), ModifiersState::empty());
    }
}

fn ctrl(app: &mut App, c: &str) {
    press(app, Key::Character(c.into()), None, ModifiersState::CONTROL);
}

fn retype(app: &mut App, s: &str) {
    ctrl(app, "a");
    named(app, NamedKey::Backspace);
    typed(app, s);
}

fn make_library(dir: &Path, pages: &[(&str, &str)]) {
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    for (id, title) in pages {
        std::fs::write(
            dir.join(format!("pages/{id}.md")),
            format!("---\ntitle: {title}\nparents:\n  - library\n---\nBody for {title}.\n"),
        )
        .unwrap();
    }
}

fn start_library_app(dir: &Path, w: f32, h: f32) -> App {
    let mut app = App::starting(super::welcome::Start::Library(dir.to_path_buf()), true);
    app.scene.resize(w, h, 1.0);
    app
}

fn open_hub_via_palette(app: &mut App) {
    ctrl(app, "p");
    typed(app, "switch or create library");
    named(app, NamedKey::Enter);
}

/// Case 1: `libraries::record_recent` & `known_libraries` prepend newest first,
/// deduplicate existing paths, cap at `MAX_RECENT`, merge `[libraries]` slugs
/// from `config.toml`, count `.md` files in `pages/`, mark missing folders
/// `exists: false` without crashing, and never write `config.toml`.
#[test]
fn recent_libraries_store_dedups_caps_merges_and_counts() {
    let holder = TestDir::new("hub-store");
    let recent = holder.join("state/delve/libraries");
    let cfg_dir = holder.join("config/delve");
    std::fs::create_dir_all(&cfg_dir).unwrap();
    let cfg_path = cfg_dir.join("config.toml");
    std::fs::write(&cfg_path, "# read-only config\n").unwrap();
    let cfg_before = std::fs::read_to_string(&cfg_path).unwrap();

    let lib_a = holder.join("alpha-notes");
    let lib_b = holder.join("beta-research");
    let lib_c = holder.join("gamma-vault");
    let missing = holder.join("vanished-lib");
    make_library(&lib_a, &[("one", "One"), ("two", "Two")]);
    make_library(&lib_b, &[("solo", "Solo")]);
    make_library(&lib_c, &[("p1", "P1"), ("p2", "P2"), ("p3", "P3")]);

    // Record more than MAX_RECENT folders, then re-record lib_a so it moves to the front.
    for i in 0..(MAX_RECENT + 3) {
        let extra = holder.join(format!("extra-{i:02}"));
        make_library(&extra, &[("x", "X")]);
        record_recent(&recent, &extra).unwrap();
    }
    record_recent(&recent, &lib_a).unwrap();
    record_recent(&recent, &lib_b).unwrap();
    record_recent(&recent, &missing).unwrap();
    record_recent(&recent, &lib_a).unwrap(); // duplicate -> moves to front, not duplicated

    let list = read_recent(&recent);
    assert_eq!(list.len(), MAX_RECENT, "recent list capped at MAX_RECENT ({MAX_RECENT})");
    let canon_a = std::fs::canonicalize(&lib_a).unwrap();
    let canon_b = std::fs::canonicalize(&lib_b).unwrap();
    let canon_c = std::fs::canonicalize(&lib_c).unwrap();
    assert_eq!(list[0], canon_a, "newest recorded path comes first");
    assert_eq!(list.iter().filter(|p| **p == canon_a).count(), 1, "no duplicate entries");

    // Merge with [libraries] from config.toml (one overlapping with recent, one only in config).
    let mut libraries = BTreeMap::new();
    libraries.insert("beta".into(), lib_b.clone());
    libraries.insert("gamma".into(), lib_c.clone());
    let cfg = Config { libraries, ..Config::default() };

    let known = known_libraries(&recent, &cfg, Some(&lib_a));
    assert_eq!(known[0].path, canon_a, "active library comes first");
    assert_eq!(known[0].name, "alpha-notes");
    assert_eq!(known[0].pages, Some(2), "counts .md files in pages/");
    assert!(known[0].exists);

    let b_entry = known.iter().find(|e| e.path == canon_b).expect("beta in known");
    assert_eq!(b_entry.slug.as_deref(), Some("beta"), "attaches [libraries] slug");
    assert_eq!(b_entry.pages, Some(1));
    assert!(b_entry.exists);

    let c_entry = known.iter().find(|e| e.path == canon_c).expect("gamma merged from config");
    assert_eq!(c_entry.slug.as_deref(), Some("gamma"));
    assert_eq!(c_entry.pages, Some(3));
    assert!(c_entry.exists);

    let missing_entry = known.iter().find(|e| e.path == missing).expect("missing folder kept with exists: false");
    assert!(!missing_entry.exists, "missing folder marked exists: false");
    assert_eq!(missing_entry.pages, None, "missing folder has pages: None");

    // config.toml is untouched.
    assert_eq!(std::fs::read_to_string(&cfg_path).unwrap(), cfg_before, "config.toml must stay read-only");
}

/// Case 2: `CoreAction::LibraryHub` is registered palette-only (`default_key: None`),
/// searchable via `Ctrl+P` (`"library"` / `"switch"`), and executing it opens
/// `app.welcome()` with `can_return() == true` while preserving the active `Scene`.
#[test]
fn command_palette_library_hub_opens_returnable_hub() {
    let holder = TestDir::new("hub-palette");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib = holder.join("my-research");
    make_library(&lib, &[("alpha", "Alpha")]);

    let core = CoreAction::from_id("core.library_hub").expect("CoreAction::LibraryHub registered");
    assert_eq!(core.default_key(), None, "LibraryHub must be palette-only by default");
    assert_eq!(core.default_bank(), None, "LibraryHub must not clutter the bottom key bar");

    let mut app = start_library_app(&lib, 1440.0, 900.0);
    app.scene.go("alpha", Instant::now(), false);
    assert_eq!(app.scene.focus, "alpha");

    // Search via Command Palette for "library" and "switch".
    let rows_lib = app.scene.command_rows("library");
    assert!(
        rows_lib.iter().any(|r| r.id == "core.library_hub" && !r.dimmed),
        "Command Palette searching 'library' must match core.library_hub: {rows_lib:?}"
    );
    let rows_switch = app.scene.command_rows("switch");
    assert!(
        rows_switch.iter().any(|r| r.id == "core.library_hub" && !r.dimmed),
        "Command Palette searching 'switch' must match core.library_hub: {rows_switch:?}"
    );

    // Open Ctrl+P, type "switch or create", press Enter.
    ctrl(&mut app, "p");
    typed(&mut app, "switch or create");
    named(&mut app, NamedKey::Enter);

    let w = app.welcome().expect("executing core.library_hub must open Welcome Hub");
    assert!(w.can_return(), "Hub opened over an active library must have can_return() == true");
    assert_eq!(app.scene.focus, "alpha", "underlying Scene focus must stay intact");
}

/// Case 3: `Scene::frame()` draws the library folder name chip next to `DELVE`
/// and registers `Button::Library` without overlapping right-side controls at
/// 2560x1400, 1440x900, and 560x480; clicking it opens the Library Hub.
#[test]
fn top_bar_library_chip_draws_without_overlap_and_click_opens_hub() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub-chip");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib = holder.join("store-notes");
    make_library(&lib, &[("a", "A")]);

    let mut app = start_library_app(&lib, 1440.0, 900.0);
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        app.scene.resize(w, h, 1.0);
        frame_of(&mut app.scene, None, &gpu, Instant::now());
        let chip = app
            .scene
            .library_chip_rect()
            .unwrap_or_else(|| panic!("library chip must be registered at {w}x{h}"));
        assert!(app.scene.drew("store-notes"), "chip must draw library folder name at {w}x{h}");
        if let Some(right_min_x) = app.scene.top_right_buttons_min_x() {
            assert!(
                chip.right() <= right_min_x,
                "chip ({:.1}..{:.1}) must not overlap right-side controls (min_x={:.1}) at {w}x{h}",
                chip.x,
                chip.right(),
                right_min_x
            );
        }
    }

    // Click the chip at 1440x900 -> opens the Library Hub.
    app.scene.resize(1440.0, 900.0, 1.0);
    frame_of(&mut app.scene, None, &gpu, Instant::now());
    let chip = app.scene.library_chip_rect().expect("chip rect");
    app.cursor = (chip.x + chip.w / 2.0, chip.y + chip.h / 2.0);
    app.mouse_down();
    app.mouse_up();
    assert!(
        app.welcome().is_some_and(|w| w.can_return()),
        "clicking top-bar library chip must open the Library Hub"
    );
}

/// Case 4: `Esc` returns cleanly to open map, preserving exact focused page and
/// history; when Create's box is open, first `Esc` closes the box and second
/// `Esc` returns to the map.
#[test]
fn esc_closes_sub_box_then_returns_to_open_map_intact() {
    let holder = TestDir::new("hub-esc");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib = holder.join("notes-esc");
    make_library(&lib, &[("one", "One"), ("two", "Two")]);

    let mut app = start_library_app(&lib, 1440.0, 900.0);
    let now = Instant::now();
    app.scene.go("one", now, true);
    app.scene.go("two", now, true);
    let history_before = app.scene.history.clone();
    assert_eq!(app.scene.focus, "two");
    assert!(!history_before.is_empty());

    open_hub_via_palette(&mut app);
    assert!(app.welcome().is_some_and(|w| w.can_return()));

    // Open Create's box (press 1 then Enter).
    typed(&mut app, "1");
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.welcome().unwrap().box_open(), Some(Choice::Create));

    // First Esc closes the Create box, staying in the Hub.
    named(&mut app, NamedKey::Escape);
    assert!(app.welcome().is_some(), "first Esc closes sub-box, stays in Hub");
    assert_eq!(app.welcome().unwrap().box_open(), None);

    // Second Esc closes the Hub and returns to the active map intact.
    named(&mut app, NamedKey::Escape);
    assert!(app.welcome().is_none(), "second Esc returns to open map");
    assert_eq!(app.scene.focus, "two", "focused page preserved");
    assert_eq!(app.scene.history, history_before, "navigation history preserved");
}

/// Case 5: Switch in place & switching to already-active library: opening a
/// second valid library swaps `app.scene.dir` to it, records both in
/// `recent_file()`, and clears `app.welcome()`; picking the currently open
/// library returns to it instead of hitting the "Already open" IPC refusal.
#[test]
fn switch_in_place_and_picking_active_library_returns() {
    let holder = TestDir::new("hub-switch");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib1 = holder.join("first-lib");
    let lib2 = holder.join("second-lib");
    make_library(&lib1, &[("a", "A")]);
    make_library(&lib2, &[("b", "B")]);

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    app.scene.go("a", Instant::now(), true);

    // Open Hub -> pick Open (2) -> type lib1 (already active) -> returns cleanly without "Already open".
    open_hub_via_palette(&mut app);
    typed(&mut app, "2");
    named(&mut app, NamedKey::Enter);
    retype(&mut app, &lib1.to_string_lossy());
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "picking currently active library returns to it");
    assert_eq!(app.scene.focus, "a", "active map state untouched on self-pick");

    // Open Hub again -> Open lib2 -> swaps scene.dir to lib2, records both in recent_file().
    open_hub_via_palette(&mut app);
    typed(&mut app, "2");
    named(&mut app, NamedKey::Enter);
    retype(&mut app, &lib2.to_string_lossy());
    named(&mut app, NamedKey::Enter);

    assert!(app.welcome().is_none(), "switching to second library closes Hub");
    let canon1 = std::fs::canonicalize(&lib1).unwrap();
    let canon2 = std::fs::canonicalize(&lib2).unwrap();
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon2, "scene.dir swapped to lib2");

    let recent = read_recent(&recent_file());
    assert!(recent.contains(&canon1), "first library recorded in recent_file(): {recent:?}");
    assert!(recent.contains(&canon2), "second library recorded in recent_file(): {recent:?}");
    assert_eq!(recent[0], canon2, "newly opened library is newest in recent_file()");
}

/// Case 6: `Shift+Enter` on Open/Create validates/scaffolds the folder, invokes
/// the dry-run `spawn_library(dir)` hook with that canonical path, records it
/// in `recent_file()`, and leaves the current window's library open.
#[test]
fn shift_enter_spawns_new_window_and_keeps_current_library() {
    let holder = TestDir::new("hub-shift-enter");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib1 = holder.join("main-lib");
    let lib2 = holder.join("side-lib");
    let lib3 = holder.join("fresh-created-lib");
    make_library(&lib1, &[("a", "A")]);
    make_library(&lib2, &[("b", "B")]);

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    let canon1 = std::fs::canonicalize(&lib1).unwrap();

    // Shift+Enter on Open with lib2.
    open_hub_via_palette(&mut app);
    typed(&mut app, "2");
    named(&mut app, NamedKey::Enter);
    retype(&mut app, &lib2.to_string_lossy());
    press(&mut app, Key::Named(NamedKey::Enter), None, ModifiersState::SHIFT);

    let canon2 = std::fs::canonicalize(&lib2).unwrap();
    assert_eq!(app.spawned_libraries, vec![canon2.clone()], "Shift+Enter on Open must spawn lib2");
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon1, "current window keeps lib1");
    assert!(app.welcome().is_none(), "Hub closes after Shift+Enter when opened over active map");
    assert!(read_recent(&recent_file()).contains(&canon2), "lib2 recorded in recent_file()");

    // Shift+Enter on Create with lib3 -> scaffolds lib3 and spawns it in a new window.
    open_hub_via_palette(&mut app);
    typed(&mut app, "1");
    named(&mut app, NamedKey::Enter); // Create box
    retype(&mut app, &lib3.to_string_lossy());
    press(&mut app, Key::Named(NamedKey::Enter), None, ModifiersState::SHIFT);

    let canon3 = std::fs::canonicalize(&lib3).unwrap();
    assert!(lib3.join("pages").is_dir(), "Shift+Enter on Create must scaffold the new library");
    assert_eq!(app.spawned_libraries, vec![canon2, canon3.clone()], "Shift+Enter on Create must spawn lib3");
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon1, "current window still keeps lib1");
    assert!(read_recent(&recent_file()).contains(&canon3), "lib3 recorded in recent_file()");
}

/// Top-bar library chip contrast (>= 4.5:1 across every built-in theme in Dark
/// and Light palettes), >= 12 px font size, clean coexistence with the `--fresh`
/// `TEST` pill, and absence on cover views.
#[test]
fn top_bar_library_chip_contrast_fresh_pill_and_covers() {
    use crate::theme::Palette;
    use crate::themes;

    const { assert!(Scene::LIBRARY_CHIP_FONT_PX >= 12.0); }
    let built_ins = [
        ("obsidian-dark", themes::built_in_obsidian(Palette::Dark)),
        ("obsidian-light", themes::built_in_obsidian(Palette::Light)),
        ("silicon-rig-dark", themes::built_in_theme(Palette::Dark)),
        ("silicon-rig-light", themes::built_in_theme(Palette::Light)),
    ];
    for (name, t) in &built_ins {
        for (what, ratio, needed) in Scene::library_chip_contrasts(t) {
            assert!(
                ratio >= needed,
                "{name}: {what} contrast {ratio:.2}:1 < {needed:.1}:1"
            );
        }
    }

    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub-chip-fresh");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib = holder.join("library");
    make_library(&lib, &[("a", "A")]);

    let mut app = start_library_app(&lib, 1440.0, 900.0);
    app.scene.board.fresh_sandbox = Some(holder.join("sandbox"));
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        app.scene.resize(w, h, 1.0);
        frame_of(&mut app.scene, None, &gpu, Instant::now());
        assert!(app.scene.drew("TEST"), "TEST pill drawn at {w}x{h}");
        if let Some(chip) = app.scene.library_chip_rect() {
            if let Some(right_min_x) = app.scene.top_right_buttons_min_x() {
                assert!(
                    chip.right() <= right_min_x,
                    "chip with TEST pill ({:.1}..{:.1}) must not overlap right-side controls (min_x={:.1}) at {w}x{h}",
                    chip.x,
                    chip.right(),
                    right_min_x
                );
            }
        }
    }

    // Cover views keep the top bar clean (no library chip).
    app.scene.board.fresh_sandbox = None;
    app.scene.resize(1440.0, 900.0, 1.0);
    app.scene.toggle_timeline(Instant::now());
    frame_of(&mut app.scene, None, &gpu, Instant::now());
    assert!(app.scene.library_chip_rect().is_none(), "cover views must not draw the library chip");
}

/// Review fix 1: switching libraries saves unsaved body edits from the previous
/// library before replacing `Scene`.
#[test]
fn switch_in_place_saves_unsaved_body_edits() {
    let holder = TestDir::new("hub-save-edit");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib1 = holder.join("edit-lib-one");
    let lib2 = holder.join("edit-lib-two");
    make_library(&lib1, &[("alpha", "Alpha")]);
    make_library(&lib2, &[("beta", "Beta")]);

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    app.scene.go("alpha", Instant::now(), false);
    // Enter body edit mode (Ctrl+E) and type unsaved text without pressing Ctrl+S or Esc.
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some(), "Ctrl+E must open body editor");
    typed(&mut app, "UNSAVED_SWITCH_SENTINEL ");

    // Open Library Hub directly (as clicking the top-bar library chip does),
    // leaving the unsaved body editor open until the switch commits.
    app.open_library_hub();
    assert!(app.scene.edit.is_some(), "body editor still open underneath Hub before switch");
    typed(&mut app, "2");
    named(&mut app, NamedKey::Enter);
    retype(&mut app, &lib2.to_string_lossy());
    named(&mut app, NamedKey::Enter);

    assert!(app.welcome().is_none(), "switch must close Hub");
    let saved = std::fs::read_to_string(lib1.join("pages/alpha.md")).unwrap();
    assert!(
        saved.contains("UNSAVED_SWITCH_SENTINEL"),
        "switching libraries must save unsaved body edits to disk; got:\n{saved}"
    );
}

/// Review fix 2 (updated for 10.9b-2): opening the Hub over an active library
/// shows "Your libraries" and "Back to library" (never the false "No library
/// yet" error) and lists `Esc` ("back to map") in the key hint line.
#[test]
fn hub_notice_is_truthful_and_shows_esc_back_to_map() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub-notice");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib = holder.join("active-research");
    make_library(&lib, &[("a", "A")]);

    let mut app = start_library_app(&lib, 1440.0, 900.0);
    open_hub_via_palette(&mut app);
    let mut hub = app.welcome.take().expect("Hub open");
    app.scene.welcome_frame(&gpu, &mut hub);
    app.welcome = Some(hub);

    assert!(
        app.scene.drew("Your libraries"),
        "Hub opened over an active library must show 'Your libraries'"
    );
    assert!(
        app.scene.drew("Back to library"),
        "Hub opened over an active library must show 'Back to library' button"
    );
    assert!(
        !app.scene.drew("No library yet"),
        "Hub opened over an active library must NEVER say 'No library yet'"
    );
    assert!(
        app.scene.drew("back to map"),
        "Hub choices screen must hint 'back to map' for Esc"
    );
}

/// Review fix 3: in Page Mode at narrow widths and large UI scale, the top-bar
/// library chip never overlaps the `PAGE` badge or right-side controls (`LENS`).
#[test]
fn top_bar_chip_respects_page_mode_and_narrow_ui_scale() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub-page-mode");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib = holder.join("very-long-library-name-for-narrow-page-mode");
    make_library(&lib, &[("a", "A")]);

    let mut app = start_library_app(&lib, 560.0, 480.0);
    app.scene.go("a", Instant::now(), false);
    app.scene.hold = Some("a".into());
    assert!(app.scene.open_page_mode(), "enter Page Mode");
    for (w, h) in [(560.0, 480.0), (500.0, 480.0)] {
        for ui_steps in 0..=3 {
            app.scene.resize(w, h, 1.0);
            frame_of(&mut app.scene, None, &gpu, Instant::now());
            let right_min_x = app.scene.top_right_buttons_min_x().expect("right controls");
            let page_word = app.scene.page_word_rect().expect("PAGE badge rect");
            assert!(
                page_word.right() <= right_min_x,
                "PAGE badge ({:.1}..{:.1}) must not overlap right controls ({:.1}) at {w}x{h} ui_steps={ui_steps}",
                page_word.x,
                page_word.right(),
                right_min_x
            );
            if let Some(chip) = app.scene.library_chip_rect() {
                assert!(
                    chip.right() <= page_word.x,
                    "chip ({:.1}..{:.1}) must not overlap PAGE badge ({:.1}) at {w}x{h} ui_steps={ui_steps}",
                    chip.x,
                    chip.right(),
                    page_word.x
                );
                assert!(
                    chip.right() <= right_min_x,
                    "chip ({:.1}..{:.1}) must not overlap right controls ({:.1}) at {w}x{h} ui_steps={ui_steps}",
                    chip.x,
                    chip.right(),
                    right_min_x
                );
            }
            app.scene.step_text_size(scene::Which::Ui, 1);
        }
        app.scene.reset_text_sizes();
    }
}

/// Review fix 4 + non-blocking edge cases: symlink dedup, relative/newline
/// rejection, legacy `thoughts/` count, >22-char truncation + hover, modal/cover
/// Hub opening, cold-start Shift+Enter note, and Esc IME sync.
#[test]
fn hub_edge_cases_store_truncation_hover_modals_cold_start_and_ime() {
    let holder = TestDir::new("hub-edges");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());

    // 1. Store edge cases: relative path & newline rejection, symlink dedup, legacy thoughts/.
    let recent = holder.join("state/delve/libraries");
    assert!(record_recent(&recent, Path::new("relative/dir")).is_err(), "relative path rejected");
    assert!(record_recent(&recent, Path::new("/tmp/bad\npath")).is_err(), "newline path rejected");
    assert!(record_recent(&recent, Path::new("/tmp/bad\rpath")).is_err(), "CR path rejected");

    let legacy = holder.join("legacy-thoughts");
    std::fs::create_dir_all(legacy.join("thoughts")).unwrap();
    std::fs::write(legacy.join("thoughts/t1.md"), "# T1\n").unwrap();
    std::fs::write(legacy.join("thoughts/t2.md"), "# T2\n").unwrap();
    let link = holder.join("legacy-symlink");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&legacy, &link).unwrap();
    record_recent(&recent, &legacy).unwrap();
    #[cfg(unix)]
    record_recent(&recent, &link).unwrap();
    assert_eq!(read_recent(&recent).len(), 1, "symlink must deduplicate with target");
    let known = known_libraries(&recent, &Config::default(), None);
    assert_eq!(known[0].pages, Some(2), "legacy thoughts/ .md files counted");

    // 2. >22-char truncation, hover state, modal close, cover Hub open, and Esc IME sync.
    let long_lib = holder.join("abcdefghijklmnopqrstuvwxyz-28");
    make_library(&long_lib, &[("a", "A")]);
    let mut app = start_library_app(&long_lib, 1440.0, 900.0);
    if let Some(gpu) = gpu() {
        frame_of(&mut app.scene, None, &gpu, Instant::now());
        assert!(app.scene.drew("abcdefghijklmnopqrstu… ▾"), "long library name truncated at 22 chars");
        let chip = app.scene.library_chip_rect().expect("chip rect");
        let (cx, cy) = (chip.x + chip.w / 2.0, chip.y + chip.h / 2.0);
        assert!(app.scene.point_at(cx, cy), "hovering chip triggers redraw");
        assert!(app.scene.pointing(cx, cy), "hovering chip shows pointer cursor");
    }

    // Open Find modal -> CoreAction::LibraryHub closes modal and opens Hub.
    ctrl(&mut app, "k");
    assert!(app.scene.modal_is_open(crate::scene::Modal::Find));
    app.open_library_hub();
    assert!(!app.scene.modal_is_open(crate::scene::Modal::Find), "opening Hub closes Find modal");
    assert!(app.welcome().is_some_and(|w| w.can_return()));

    // Enter Create box (IME active) -> Esc -> Esc returns to map and turns IME back off.
    typed(&mut app, "1");
    named(&mut app, NamedKey::Enter);
    app.sync_ime();
    assert!(app.ime, "IME active inside Hub Create box");
    named(&mut app, NamedKey::Escape);
    named(&mut app, NamedKey::Escape);
    assert!(app.welcome().is_none());
    assert!(!app.ime, "Esc returning to map must sync IME off");

    // Works over a cover view too (Timeline) when dispatched directly or via rebound key.
    app.scene.toggle_timeline(Instant::now());
    assert!(app.scene.cover_open());
    app.run_palette_action("core.library_hub", Instant::now());
    assert!(app.welcome().is_some_and(|w| w.can_return()), "core.library_hub works over covers");

    // 3. Cold-start Shift+Enter (can_return == false) keeps Hub open with calm "Opened:" note.
    let target = holder.join("cold-target");
    make_library(&target, &[("x", "X")]);
    let mut cold = App::starting(
        super::welcome::Start::Welcome(Box::new(crate::scene::welcome::Welcome::new(
            holder.join("missing"),
            crate::scene::welcome::Why::Default,
            holder.join("default-lib"),
            holder.to_path_buf(),
        ))),
        true,
    );
    cold.scene.resize(1440.0, 900.0, 1.0);
    assert!(cold.welcome().is_some_and(|w| !w.can_return()));
    typed(&mut cold, "2");
    named(&mut cold, NamedKey::Enter);
    retype(&mut cold, &target.to_string_lossy());
    press(&mut cold, Key::Named(NamedKey::Enter), None, ModifiersState::SHIFT);
    let canon_target = std::fs::canonicalize(&target).unwrap();
    assert_eq!(cold.spawned_libraries, vec![canon_target]);
    assert!(cold.welcome().is_some(), "cold-start Shift+Enter keeps Welcome Hub open");
}

/// Review fix 5: detached page window reconciles cleanly across in-place
/// library switches and ignores interactive pointer/wheel events while Hub is open.
#[test]
fn detached_page_window_reconciles_on_switch_and_blocks_events_under_hub() {
    use winit::dpi::PhysicalPosition;
    use winit::event::{ButtonSource, ElementState, MouseButton, MouseScrollDelta, WindowEvent};

    let holder = TestDir::new("hub-page-win");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib = holder.join("pw-lib");
    make_library(&lib, &[("a", "A")]);

    // 1. Existing OS page window + new library wants page_window -> re-attaches without dropping.
    let mut app = start_library_app(&lib, 1440.0, 900.0);
    app.scene.settings.page_window = true;
    let (drop_page, want_page) = super::welcome::reconcile_page_on_switch(&mut app.scene, Some((720.0, 1280.0, 1.0)), true);
    assert!(!drop_page, "keep existing page window when new library has page_window=true");
    assert_eq!(want_page, None, "do not request a second OS page window");
    assert!(app.scene.page_open(), "new Scene must attach to existing page window");

    // 2. Existing OS page window + new library does NOT want page_window -> drops OS window.
    let mut app2 = start_library_app(&lib, 1440.0, 900.0);
    app2.scene.settings.page_window = false;
    let (drop_page, want_page) = super::welcome::reconcile_page_on_switch(&mut app2.scene, Some((720.0, 1280.0, 1.0)), true);
    assert!(drop_page, "drop existing page window when new library has page_window=false");
    assert_eq!(want_page, None);
    assert!(!app2.scene.page_open());

    // 3. No OS page window + live + page_window=true -> requests opening page window.
    let mut app3 = start_library_app(&lib, 1440.0, 900.0);
    app3.scene.settings.page_window = true;
    let (drop_page, want_page) = super::welcome::reconcile_page_on_switch(&mut app3.scene, None, true);
    assert!(!drop_page);
    assert_eq!(want_page, Some(true));

    // 4. While Hub/Welcome is open, interactive pointer/wheel events in the page window are blocked,
    //    while CloseRequested, RedrawRequested, and Focused still pass through.
    let click = WindowEvent::PointerButton {
        device_id: None,
        primary: true,
        state: ElementState::Released,
        position: PhysicalPosition::new(100.0, 100.0),
        button: ButtonSource::Mouse(MouseButton::Left),
        is_macos_activation_click: false,
    };
    let wheel = WindowEvent::MouseWheel {
        device_id: None,
        delta: MouseScrollDelta::LineDelta(0.0, -3.0),
        phase: winit::event::TouchPhase::Moved,
        source: winit::event::ScrollSource::Wheel,
    };
    let moved = WindowEvent::PointerMoved {
        device_id: None,
        primary: true,
        position: PhysicalPosition::new(100.0, 100.0),
        source: winit::event::PointerSource::Mouse,
    };
    assert!(super::page_win::page_event_blocked_by_welcome(true, &click));
    assert!(super::page_win::page_event_blocked_by_welcome(true, &wheel));
    assert!(super::page_win::page_event_blocked_by_welcome(true, &moved));
    assert!(!super::page_win::page_event_blocked_by_welcome(false, &click));
    assert!(!super::page_win::page_event_blocked_by_welcome(true, &WindowEvent::CloseRequested));
    assert!(!super::page_win::page_event_blocked_by_welcome(true, &WindowEvent::RedrawRequested));
    assert!(!super::page_win::page_event_blocked_by_welcome(true, &WindowEvent::Focused(true)));
}

// ---- Step 10.9b-2 tests: Hub UI list, Back button, unified nav & shots ----

fn click_rect(app: &mut App, r: crate::plex::Rect) {
    app.cursor = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    app.mouse_down();
    app.mouse_up();
}

fn rects_overlap(a: crate::plex::Rect, b: crate::plex::Rect) -> bool {
    a.x < b.right() - 0.5 && a.right() > b.x + 0.5 && a.y < b.bottom() - 0.5 && a.bottom() > b.y + 0.5
}

fn draw_welcome(app: &mut App, gpu: &crate::gpu::Gpu) -> Vec<crate::gpu::Quad> {
    let mut w = app.welcome.take().expect("Welcome/Hub must be open");
    let quads = app.scene.welcome_frame(gpu, &mut w);
    app.welcome = Some(w);
    quads
}

/// 10.9b-2 Case 1: "Your libraries" rendering & cold-start hiding.
#[test]
fn hub_your_libraries_renders_badges_counts_tilde_pin_and_hides_on_cold_start() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub2-render");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let lib1 = holder.join("main-research");
    let lib2 = holder.join("store-notes");
    make_library(&lib1, &[("a", "A"), ("b", "B")]);
    make_library(&lib2, &[("only", "Only")]);

    let mut libraries = BTreeMap::new();
    libraries.insert("work".into(), lib2.clone());
    let cfg = Config {
        library_dir: Some(lib1.clone()),
        libraries,
        ..Config::default()
    };
    let _cfg = ConfigOverrideGuard::set(cfg);

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    // Construct Hub directly with explicit entries including a >1,000 page count
    // to verify comma formatting, tilde paths, OPEN/slug badges, and pin note.
    let canon1 = std::fs::canonicalize(&lib1).unwrap();
    let canon2 = std::fs::canonicalize(&lib2).unwrap();
    let entries = vec![
        delve::libraries::LibraryEntry {
            path: canon1.clone(),
            name: "main-research".into(),
            slug: None,
            pages: Some(1_531),
            exists: true,
        },
        delve::libraries::LibraryEntry {
            path: canon2.clone(),
            name: "store-notes".into(),
            slug: Some("work".into()),
            pages: Some(1),
            exists: true,
        },
    ];
    let hub = crate::scene::welcome::Welcome::for_hub(
        canon1.clone(),
        entries.clone(),
        Some(canon1.clone()),
        holder.join("default-lib"),
        holder.to_path_buf(),
        None,
    );
    app.welcome = Some(hub);
    draw_welcome(&mut app, &gpu);

    assert!(app.scene.drew("Your libraries"), "must draw 'Your libraries' section heading");
    assert!(app.scene.drew("main-research"), "must draw active library folder name");
    assert!(app.scene.drew("store-notes"), "must draw second library folder name");
    assert!(app.scene.drew("OPEN"), "must draw OPEN badge on active row");
    assert!(app.scene.drew("work"), "must draw slug badge on configured entry");
    assert!(app.scene.drew("1,531 pages"), "must comma-format page counts");
    assert!(app.scene.drew("1 page"), "must use singular '1 page'");
    assert!(app.scene.drew("~/main-research"), "must draw tilde-shortened path");
    assert!(app.scene.drew("config.toml"), "must draw config.toml pin note when pinned_by_config is Some");
    assert!(app.welcome().unwrap().pin_note_rect().is_some(), "pin note rect recorded when pinned");

    // When pinned_by_config is None, omit the pin note.
    let hub_unpinned = crate::scene::welcome::Welcome::for_hub(
        canon1,
        entries,
        None,
        holder.join("default-lib"),
        holder.to_path_buf(),
        None,
    );
    app.welcome = Some(hub_unpinned);
    draw_welcome(&mut app, &gpu);
    assert!(!app.scene.drew("Startup opens"), "pin note omitted when pinned_by_config is None");
    assert!(app.welcome().unwrap().pin_note_rect().is_none(), "pin_note_rect is None when unpinned");

    // Cold-start Welcome (!can_return()) never draws "Your libraries" or "Back to library".
    let mut cold = App::starting(
        super::welcome::Start::Welcome(Box::new(crate::scene::welcome::Welcome::new(
            holder.join("missing"),
            crate::scene::welcome::Why::Default,
            holder.join("default-lib"),
            holder.to_path_buf(),
        ))),
        true,
    );
    cold.scene.resize(1440.0, 900.0, 1.0);
    draw_welcome(&mut cold, &gpu);
    assert!(!cold.scene.drew("Your libraries"), "cold-start Welcome must hide 'Your libraries'");
    assert!(!cold.scene.drew("Back to library"), "cold-start Welcome must hide 'Back to library'");
    assert!(cold.welcome().unwrap().back_to_map_rect().is_none());
}

/// 10.9b-2 Case 2: Top-right `← Back to library Esc` button: no overlap with
/// "Delve" or `TEST · SANDBOX` at 2560x1400, 1440x900, 560x480; hover sets
/// `welcome_pointing`; click returns cleanly to open map with focus & history intact.
#[test]
fn hub_back_to_library_button_layout_hover_and_click_return() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub2-back");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib = holder.join("back-lib");
    make_library(&lib, &[("one", "One"), ("two", "Two")]);

    let mut app = start_library_app(&lib, 1440.0, 900.0);
    let now = Instant::now();
    app.scene.go("one", now, true);
    app.scene.go("two", now, true);
    let history_before = app.scene.history.clone();

    // Test with --fresh sandbox active so both TEST · SANDBOX and Back to library are drawn.
    app.scene.board.fresh_sandbox = Some(holder.join("sandbox"));
    app.open_library_hub();

    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        app.scene.resize(w, h, 1.0);
        draw_welcome(&mut app, &gpu);
        let wel = app.welcome().unwrap();
        let back = wel
            .back_to_map_rect()
            .unwrap_or_else(|| panic!("Back to library button must be drawn at {w}x{h}"));
        assert!(app.scene.drew("Back to library"), "button text drawn at {w}x{h}");
        if let Some(brand) = wel.fresh_brand_rect {
            assert!(
                !rects_overlap(brand, back),
                "brand {brand:?} and Back button {back:?} must not overlap at {w}x{h}"
            );
        }
        if let Some(pill) = wel.fresh_pill_rect {
            assert!(
                !rects_overlap(pill, back),
                "TEST · SANDBOX {pill:?} and Back button {back:?} must not overlap at {w}x{h}"
            );
        }
        assert!(
            app.scene.welcome_pointing(wel, back.x + back.w / 2.0, back.y + back.h / 2.0),
            "hovering Back to library button must set welcome_pointing == true at {w}x{h}"
        );
    }

    // Click Back to library at 1440x900 -> returns to map with focus & history intact.
    app.scene.resize(1440.0, 900.0, 1.0);
    draw_welcome(&mut app, &gpu);
    let back = app.welcome().unwrap().back_to_map_rect().unwrap();
    click_rect(&mut app, back);
    assert!(app.welcome().is_none(), "clicking Back to library must close Hub");
    assert_eq!(app.scene.focus, "two", "focus preserved on Back click");
    assert_eq!(app.scene.history, history_before, "history preserved on Back click");
}

/// 10.9b-2 Case 3: Mouse actions on "Your libraries" rows: Return, Switch,
/// New window, and missing-library refusal.
#[test]
fn hub_row_mouse_actions_return_switch_new_window_and_missing_refusal() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub2-mouse");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let lib1 = holder.join("alpha-lib");
    let lib2 = holder.join("beta-lib");
    let missing = holder.join("gone-lib");
    make_library(&lib1, &[("a", "A")]);
    make_library(&lib2, &[("b", "B")]);
    record_recent(&recent_file(), &missing).unwrap();
    record_recent(&recent_file(), &lib2).unwrap();
    record_recent(&recent_file(), &lib1).unwrap();
    let _cfg = ConfigOverrideGuard::set(Config::default());

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    let canon1 = std::fs::canonicalize(&lib1).unwrap();
    let canon2 = std::fs::canonicalize(&lib2).unwrap();

    // 1. Click Return on active row (index 0) -> closes Hub, keeps lib1.
    app.open_library_hub();
    draw_welcome(&mut app, &gpu);
    let ret_btn = app.welcome().unwrap().hub_primary_button_rect(0).expect("Return button on active row");
    click_rect(&mut app, ret_btn);
    assert!(app.welcome().is_none(), "clicking Return closes Hub");
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon1);

    // 2. Click New window on lib2 (index 1) -> spawns lib2, keeps lib1 open.
    app.open_library_hub();
    draw_welcome(&mut app, &gpu);
    let nw_btn = app.welcome().unwrap().hub_new_window_button_rect(1).expect("New window button on row 1");
    click_rect(&mut app, nw_btn);
    assert_eq!(app.spawned_libraries, vec![canon2.clone()], "New window spawns lib2");
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon1, "active library stays lib1");
    assert!(app.welcome().is_none(), "Hub closes after New window spawn");

    // 3. Click missing library row (index 2) -> shows refusal message, keeps Hub & active map.
    app.open_library_hub();
    draw_welcome(&mut app, &gpu);
    let missing_row = app.welcome().unwrap().hub_row_rect(2).expect("missing library row rect");
    click_rect(&mut app, missing_row);
    assert!(app.welcome().is_some(), "clicking missing library keeps Hub open");
    assert!(
        app.welcome().unwrap().message().is_some_and(|m| m.contains("Folder not found:")),
        "clicking missing library must show 'Folder not found:' refusal; got {:?}",
        app.welcome().unwrap().message()
    );
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon1, "active library untouched");

    // 4. Click Switch on lib2 (index 1) -> switches app.scene.dir in place to lib2.
    draw_welcome(&mut app, &gpu);
    let switch_btn = app.welcome().unwrap().hub_primary_button_rect(1).expect("Switch button on row 1");
    click_rect(&mut app, switch_btn);
    assert!(app.welcome().is_none(), "clicking Switch closes Hub");
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon2, "scene.dir switched to lib2");
}

/// 10.9b-2 Case 4: Unified keyboard navigation across "Your libraries" and choices 1-4.
#[test]
fn hub_keyboard_navigation_across_libraries_and_choices() {
    use crate::scene::welcome::HubFocus;

    let holder = TestDir::new("hub2-keys");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let lib1 = holder.join("first-nav");
    let lib2 = holder.join("second-nav");
    make_library(&lib1, &[("a", "A")]);
    make_library(&lib2, &[("b", "B")]);
    record_recent(&recent_file(), &lib2).unwrap();
    record_recent(&recent_file(), &lib1).unwrap();
    let _cfg = ConfigOverrideGuard::set(Config::default());

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    let canon1 = std::fs::canonicalize(&lib1).unwrap();
    let canon2 = std::fs::canonicalize(&lib2).unwrap();

    app.open_library_hub();
    assert_eq!(app.welcome().unwrap().hub_focus(), Some(HubFocus::Library(0)), "defaults to Library(0)");

    // Down -> Library(1) -> Choice(Create) -> Choice(Open), then Up back to Library(1).
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.welcome().unwrap().hub_focus(), Some(HubFocus::Library(1)));
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.welcome().unwrap().hub_focus(), Some(HubFocus::Choice(Choice::Create)));
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.welcome().unwrap().hub_focus(), Some(HubFocus::Choice(Choice::Open)));
    named(&mut app, NamedKey::ArrowUp);
    assert_eq!(app.welcome().unwrap().hub_focus(), Some(HubFocus::Choice(Choice::Create)));
    named(&mut app, NamedKey::ArrowUp);
    assert_eq!(app.welcome().unwrap().hub_focus(), Some(HubFocus::Library(1)));

    // 1-4 jump directly to Create/Open/Sample/Import.
    typed(&mut app, "4");
    assert_eq!(app.welcome().unwrap().hub_focus(), Some(HubFocus::Choice(Choice::Import)));
    typed(&mut app, "1");
    assert_eq!(app.welcome().unwrap().hub_focus(), Some(HubFocus::Choice(Choice::Create)));

    // Enter opens Create box; first Esc closes box, second Esc returns to map.
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.welcome().unwrap().box_open(), Some(Choice::Create));
    named(&mut app, NamedKey::Escape);
    assert_eq!(app.welcome().unwrap().box_open(), None);
    assert!(app.welcome().is_some());
    named(&mut app, NamedKey::Escape);
    assert!(app.welcome().is_none());

    // Reopen Hub: Enter on active row (Library(0)) returns to map.
    app.open_library_hub();
    assert_eq!(app.welcome().unwrap().hub_focus(), Some(HubFocus::Library(0)));
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "Enter on active row returns to map");
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon1);

    // Reopen Hub: Down to Library(1), Shift+Enter spawns new window.
    app.open_library_hub();
    named(&mut app, NamedKey::ArrowDown);
    press(&mut app, Key::Named(NamedKey::Enter), None, ModifiersState::SHIFT);
    assert_eq!(app.spawned_libraries, vec![canon2.clone()]);
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon1);

    // Reopen Hub: Down to Library(1), Enter switches in place.
    app.open_library_hub();
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none());
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon2);
}

/// 10.9b-2 Case 5: `New window` button inside expanded Create and Open boxes
/// in Hub mode; omitted on cold-start Welcome.
#[test]
fn hub_create_and_open_boxes_have_new_window_button_omitted_on_cold_start() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub2-box-nw");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib1 = holder.join("active-nw");
    let lib2 = holder.join("open-nw");
    let lib3 = holder.join("create-nw");
    make_library(&lib1, &[("a", "A")]);
    make_library(&lib2, &[("b", "B")]);

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    let canon1 = std::fs::canonicalize(&lib1).unwrap();
    let canon2 = std::fs::canonicalize(&lib2).unwrap();

    // Expanded Create box in Hub mode -> click "New window" scaffolds and spawns lib3.
    app.open_library_hub();
    typed(&mut app, "1");
    named(&mut app, NamedKey::Enter);
    retype(&mut app, &lib3.to_string_lossy());
    draw_welcome(&mut app, &gpu);
    let create_nw = app.welcome().unwrap().box_new_window_rect().expect("Create box must have New window button in Hub mode");
    click_rect(&mut app, create_nw);
    let canon3 = std::fs::canonicalize(&lib3).unwrap();
    assert!(lib3.join("pages").is_dir(), "clicking New window in Create must scaffold lib3");
    assert_eq!(app.spawned_libraries, vec![canon3.clone()]);
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon1);

    // Expanded Open box in Hub mode -> click "New window" validates and spawns lib2.
    app.open_library_hub();
    typed(&mut app, "2");
    named(&mut app, NamedKey::Enter);
    retype(&mut app, &lib2.to_string_lossy());
    draw_welcome(&mut app, &gpu);
    let open_nw = app.welcome().unwrap().box_new_window_rect().expect("Open box must have New window button in Hub mode");
    click_rect(&mut app, open_nw);
    assert_eq!(app.spawned_libraries, vec![canon3, canon2]);
    assert_eq!(std::fs::canonicalize(&app.scene.dir).unwrap(), canon1);

    // Cold-start Welcome omits the Hub-only "New window" button.
    let mut cold = App::starting(
        super::welcome::Start::Welcome(Box::new(crate::scene::welcome::Welcome::new(
            holder.join("missing"),
            crate::scene::welcome::Why::Default,
            holder.join("default-lib"),
            holder.to_path_buf(),
        ))),
        true,
    );
    cold.scene.resize(1440.0, 900.0, 1.0);
    named(&mut cold, NamedKey::Enter); // Create box on cold start
    draw_welcome(&mut cold, &gpu);
    assert!(cold.welcome().unwrap().box_new_window_rect().is_none(), "cold-start Create must omit New window button");
}

/// 10.9b-2 Case 6: Contrast (>= 4.5:1 across Obsidian Dark/Light & Silicon Rig
/// Dark/Light), font size >= 12 px, non-overlapping rects, no half-clipped rows
/// at 2560x1400, 1440x900, and 560x480.
#[test]
fn hub_contrast_font_size_and_layout_bounds() {
    use crate::theme::Palette;
    use crate::themes;

    const { assert!(Scene::HUB_MIN_FONT_PX >= 12.0); }
    let built_ins = [
        ("obsidian-dark", themes::built_in_obsidian(Palette::Dark)),
        ("obsidian-light", themes::built_in_obsidian(Palette::Light)),
        ("silicon-rig-dark", themes::built_in_theme(Palette::Dark)),
        ("silicon-rig-light", themes::built_in_theme(Palette::Light)),
    ];
    for (name, t) in &built_ins {
        let pairs = Scene::hub_contrasts(t);
        assert!(!pairs.is_empty(), "hub_contrasts must cover Hub UI colors");
        for (what, ratio, needed) in pairs {
            assert!(
                ratio >= needed,
                "{name}: {what} contrast {ratio:.2}:1 < {needed:.1}:1"
            );
        }
    }

    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub2-bounds");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib1 = holder.join("bounds-one");
    let lib2 = holder.join("bounds-two");
    let lib3 = holder.join("bounds-three");
    make_library(&lib1, &[("a", "A")]);
    make_library(&lib2, &[("b", "B")]);
    make_library(&lib3, &[("c", "C")]);

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    let entries = vec![
        delve::libraries::LibraryEntry { path: lib1.clone(), name: "bounds-one".into(), slug: None, pages: Some(1_531), exists: true },
        delve::libraries::LibraryEntry { path: lib2.clone(), name: "bounds-two".into(), slug: Some("work".into()), pages: Some(42), exists: true },
        delve::libraries::LibraryEntry { path: lib3.clone(), name: "bounds-three".into(), slug: Some("sample".into()), pages: Some(13), exists: true },
    ];
    app.welcome = Some(crate::scene::welcome::Welcome::for_hub(
        lib1.clone(),
        entries,
        Some(lib1.clone()),
        holder.join("default-lib"),
        holder.to_path_buf(),
        None,
    ));

    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        app.scene.resize(w, h, 1.0);
        draw_welcome(&mut app, &gpu);
        let wel = app.welcome().unwrap();
        let rows = wel.visible_hub_row_rects();
        assert!(!rows.is_empty(), "at least one library row visible at {w}x{h}");
        for &(idx, r) in &rows {
            assert!(r.y >= 0.0 && r.bottom() <= h + 0.5, "hub row {idx} ({r:?}) must not be clipped at {w}x{h}");
            if let Some(p) = wel.hub_primary_button_rect(idx) {
                assert!(p.x >= r.x && p.right() <= r.right() + 0.5 && p.y >= r.y && p.bottom() <= r.bottom() + 0.5, "primary button inside row {idx} at {w}x{h}");
                if let Some(nw) = wel.hub_new_window_button_rect(idx) {
                    assert!(!rects_overlap(p, nw), "Switch and New window buttons must not overlap on row {idx} at {w}x{h}");
                }
            }
        }
        for pair in rows.windows(2) {
            assert!(!rects_overlap(pair[0].1, pair[1].1), "hub rows must not overlap at {w}x{h}");
        }
    }
}

/// Review r1 fix 1: very long library folder names truncate with `…` instead of
/// colliding with right-side action buttons or pushing OPEN/MISSING badges off-card.
#[test]
fn hub_long_library_name_truncates_and_keeps_badges() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub2-long-name");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let long_name = "an-exceedingly-long-research-library-folder-name-that-would-otherwise-run-into-buttons";
    let lib1 = holder.join(long_name);
    let lib2 = holder.join(format!("{long_name}-second"));
    make_library(&lib1, &[("a", "A")]);
    make_library(&lib2, &[("b", "B")]);

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    let entries = vec![
        delve::libraries::LibraryEntry { path: lib1.clone(), name: long_name.into(), slug: Some("work".into()), pages: Some(12), exists: true },
        delve::libraries::LibraryEntry { path: lib2.clone(), name: format!("{long_name}-second"), slug: None, pages: None, exists: false },
    ];
    app.welcome = Some(crate::scene::welcome::Welcome::for_hub(
        lib1.clone(),
        entries,
        None,
        holder.join("default-lib"),
        holder.to_path_buf(),
        None,
    ));

    for (w, h) in [(1440.0, 900.0), (560.0, 480.0)] {
        app.scene.resize(w, h, 1.0);
        draw_welcome(&mut app, &gpu);
        assert!(
            !app.scene.drew(long_name),
            "long folder name must be truncated with ellipsis, not drawn raw at {w}x{h}"
        );
        assert!(app.scene.drew("OPEN"), "OPEN badge must remain visible beside truncated active name at {w}x{h}");
        if w >= 1440.0 {
            assert!(app.scene.drew("MISSING"), "MISSING badge must remain visible beside truncated missing name at {w}x{h}");
        }
    }
}

/// Review r1 fix 2: Shift+Enter on the active library row refuses instead of
/// spawning a duplicate window, and wel_keys only advertises valid keys per row.
#[test]
fn hub_shift_enter_on_active_row_refuses_and_keys_match_row_state() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub2-active-shift");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib1 = holder.join("open-lib");
    let lib2 = holder.join("other-lib");
    let gone = holder.join("gone-lib");
    make_library(&lib1, &[("a", "A")]);
    make_library(&lib2, &[("b", "B")]);
    record_recent(&recent_file(), &gone).unwrap();
    record_recent(&recent_file(), &lib2).unwrap();
    record_recent(&recent_file(), &lib1).unwrap();

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    app.open_library_hub();

    // Active row (index 0): wel_keys shows "return to map" and omits "Shift+Enter" / "new window".
    draw_welcome(&mut app, &gpu);
    assert!(app.scene.drew_where(|m| m == "return to map"), "active row key bar must advertise 'return to map'");
    assert!(!app.scene.drew_where(|m| m == "Shift+Enter"), "active row key bar must omit Shift+Enter cap");
    assert!(!app.scene.drew_where(|m| m == "new window"), "active row key bar must omit 'new window' hint");

    // Shift+Enter on active row refuses calmly and does not spawn a duplicate process.
    press(&mut app, Key::Named(NamedKey::Enter), None, ModifiersState::SHIFT);
    assert!(app.spawned_libraries.is_empty(), "Shift+Enter on active row must not spawn a duplicate window");
    assert!(app.welcome().is_some(), "Hub stays open with refusal on active Shift+Enter");
    assert!(
        app.welcome().unwrap().message().is_some_and(|m| m.contains("Already open:")),
        "active Shift+Enter must show 'Already open:' refusal; got {:?}",
        app.welcome().unwrap().message()
    );

    // Move to other existing row (index 1): wel_keys advertises both "switch" and "Shift+Enter".
    named(&mut app, NamedKey::ArrowDown);
    draw_welcome(&mut app, &gpu);
    assert!(app.scene.drew_where(|m| m == "switch"), "other existing row key bar must advertise 'switch'");
    assert!(app.scene.drew_where(|m| m == "Shift+Enter"), "other existing row key bar must advertise Shift+Enter cap");

    // Move to missing row (index 2): wel_keys omits both Enter and Shift+Enter caps.
    named(&mut app, NamedKey::ArrowDown);
    draw_welcome(&mut app, &gpu);
    assert!(!app.scene.drew_where(|m| m == "Shift+Enter"), "missing row key bar must omit Shift+Enter cap");
    assert!(!app.scene.drew_where(|m| m == "Enter"), "missing row key bar must omit Enter cap");
}

/// Review r1 fix 3: clicking Switch or New window on a library row while a
/// choice box is open closes the choice box before acting.
#[test]
fn hub_clicking_library_action_closes_open_choice_box() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub2-close-box");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let lib1 = holder.join("box-active");
    let lib2 = holder.join("box-other");
    make_library(&lib1, &[("a", "A")]);
    make_library(&lib2, &[("b", "B")]);
    record_recent(&recent_file(), &lib2).unwrap();
    record_recent(&recent_file(), &lib1).unwrap();

    let mut app = start_library_app(&lib1, 1440.0, 900.0);
    app.open_library_hub();
    // Open the Create box first.
    typed(&mut app, "1");
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.welcome().unwrap().box_open(), Some(Choice::Create));

    draw_welcome(&mut app, &gpu);
    let nw_btn = app.welcome().unwrap().hub_new_window_button_rect(1).expect("New window button on row 1");
    // Simulate a spawn failure? Even on success, hub_activate_library must close the open choice box.
    // Call welcome.click directly via hub_activate_library path by clicking New window while Create is open.
    let mut w = app.welcome.take().unwrap();
    let did = app.scene.welcome_click(&mut w, nw_btn.x + nw_btn.w / 2.0, nw_btn.y + nw_btn.h / 2.0);
    assert!(matches!(did, crate::scene::welcome::WelcomeDid::OpenNewWindow(_)));
    assert_eq!(w.box_open(), None, "clicking New window on a library row must close any open choice box");
    app.welcome = Some(w);
}

/// Review r1 fix 4 & polish 2: scrolled folded list indicator reflects rows above/below,
/// and very narrow --fresh Hub still draws TEST · SANDBOX without overlapping Back.
#[test]
fn hub_scrolled_more_indicator_is_truthful_and_very_narrow_fresh_wraps() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("hub2-scroll-more");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let _cfg = ConfigOverrideGuard::set(Config::default());
    let mut libs = Vec::new();
    let mut entries = Vec::new();
    for i in 0..7 {
        let p = holder.join(format!("lib-{i}"));
        make_library(&p, &[("a", "A")]);
        entries.push(delve::libraries::LibraryEntry {
            path: p.clone(),
            name: format!("lib-{i}"),
            slug: None,
            pages: Some(i + 1),
            exists: true,
        });
        libs.push(p);
    }

    let mut app = start_library_app(&libs[0], 1440.0, 900.0);
    app.welcome = Some(crate::scene::welcome::Welcome::for_hub(
        libs[0].clone(),
        entries,
        None,
        holder.join("default-lib"),
        holder.to_path_buf(),
        Some(holder.join("sandbox")),
    ));

    // At top (focus = 0, visible 0..5): 2 below.
    draw_welcome(&mut app, &gpu);
    assert!(app.scene.drew("+ 2 more"), "at top must show '+ 2 more'");
    assert!(!app.scene.drew("above"), "at top must not claim rows above");

    // Scroll down to index 5 (visible 1..6): 1 above, 1 below.
    for _ in 0..5 {
        named(&mut app, NamedKey::ArrowDown);
    }
    draw_welcome(&mut app, &gpu);
    assert!(app.scene.drew("1 above") && app.scene.drew("1 more below"), "mid-scroll must report rows above and below");

    // Scroll to last index 6 (visible 2..7): 2 above, 0 below.
    named(&mut app, NamedKey::ArrowDown);
    draw_welcome(&mut app, &gpu);
    assert!(app.scene.drew("2 above"), "at bottom must report 2 above");
    assert!(!app.scene.drew("+ 2 more"), "at bottom must not say '+ 2 more' below");

    // Very narrow --fresh Hub (360x480) wraps TEST · SANDBOX cleanly instead of dropping it.
    app.scene.resize(360.0, 480.0, 1.0);
    draw_welcome(&mut app, &gpu);
    let wel = app.welcome().unwrap();
    let pill = wel.fresh_pill_rect.expect("TEST · SANDBOX must still draw at 360x480");
    let back = wel.back_to_map_rect().expect("Back button must still draw at 360x480");
    assert!(!rects_overlap(pill, back), "wrapped TEST · SANDBOX and Back must not overlap at 360x480");
}



