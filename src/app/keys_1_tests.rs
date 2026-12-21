//! 9.7b (Keys 1: K1–K3, K5–K7) tests.

use std::cell::Cell;
use std::rc::Rc;

use delve::actions::{ActionScope, CoreAction};
use delve::config::LibraryFrom;
use winit::keyboard::{NativeKeyCode, PhysicalKey};

use super::page_mode_tests::{ctrl, key_with};
use super::welcome::start_on;
use super::*;
use crate::scene::bar::{BarGroup, Job};
use crate::scene::welcome::Chosen;
use crate::scene::SidePane;

/// Test 1 (K1): Ctrl+C on the map holds the selected page AND copies its title
/// while keeping a hold+copy status message; pressing Ctrl+C again lets go
/// without overwriting `scene.copied`.
#[test]
fn k1_ctrl_c_holds_and_copies_title_without_clobbering_status() {
    let (mut app, _dir) = app("k1-hold-copy", 1440.0, 900.0);
    app.scene.go("claim", Instant::now(), false);
    app.scene.selection = Selection::Center;
    assert!(app.scene.hold.is_none());
    assert!(app.scene.copied.is_none());

    ctrl(&mut app, "c");
    assert_eq!(app.scene.hold.as_deref(), Some("claim"), "Ctrl+C holds the selected page");
    assert_eq!(app.scene.copied.as_deref(), Some("Claim"), "Ctrl+C copies the page title");
    let said = app.scene.said_text().unwrap_or_default().to_string();
    assert!(
        said.contains("Claim") && said.contains("Ctrl+V") && said != "Copied \"Claim\"",
        "status must stay a hold+copy message, got: {said:?}"
    );

    // Pressing Ctrl+C again on the held page lets go without overwriting scene.copied.
    ctrl(&mut app, "c");
    assert!(app.scene.hold.is_none(), "second Ctrl+C lets go");
    assert_eq!(app.scene.copied.as_deref(), Some("Claim"), "letting go does not overwrite scene.copied");
    let after = app.scene.said_text().unwrap_or_default().to_string();
    assert!(after.starts_with("Let go of"), "letting go reports let-go status, got: {after:?}");
}

/// Test 2 (K1): Hold/DropHeld labels and map bar cap wording.
#[test]
fn k1_cap_labels_are_copy_let_go_and_paste_link() {
    assert_eq!(CoreAction::Hold.label(), "copy");
    assert_eq!(CoreAction::DropHeld.label(), "paste link");

    let (mut app, _dir) = app("k1-cap-labels", 2560.0, 1400.0);
    app.scene.go("claim", Instant::now(), false);
    app.scene.selection = Selection::Center;

    let find_cap = |groups: &[BarGroup], action_id: &str| -> Option<String> {
        groups
            .iter()
            .flat_map(|g| g.buttons())
            .find(|b| b.action.as_deref() == Some(action_id))
            .map(|b| b.word.clone())
    };

    let before = app.scene.bar_groups();
    assert_eq!(find_cap(&before, "core.hold").as_deref(), Some("copy"));
    assert_eq!(find_cap(&before, "core.drop_held"), None);

    app.scene.hold_selected();
    let held = app.scene.bar_groups();
    assert_eq!(find_cap(&held, "core.hold").as_deref(), Some("let go"));
    assert_eq!(find_cap(&held, "core.drop_held").as_deref(), Some("paste link"));
}

/// Test 3 (K1): Text selection in Reading still wins Ctrl+C without holding a page.
#[test]
fn k1_reading_text_selection_still_wins_ctrl_c() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = app("k1-reading-select", 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\n---\nLantern light across the water.\n",
    )
    .unwrap();
    app.scene.reload();
    app.scene.go("claim", Instant::now(), false);
    app.scene.frame(&gpu, Instant::now());

    let s = app.scene.scale;
    let (bx, top) = notes_body_origin(&app.scene);
    let y = (top + 10.0) * s;
    drag_select(&mut app, bx * s, y, (bx + 320.0) * s, y);
    app.scene.copied = None;
    ctrl(&mut app, "c");

    assert_eq!(app.scene.copied.as_deref(), Some("Lantern light across the water."));
    assert!(app.scene.hold.is_none(), "reading text selection must win Ctrl+C without holding");
}

/// Test 4 (K2): Pin moves from Ctrl+B to Ctrl+D.
#[test]
fn k2_pin_moves_to_ctrl_d_and_ctrl_b_no_longer_pins() {
    assert_eq!(CoreAction::TogglePin.default_key(), Some("Ctrl+D"));

    let (mut app, _dir) = app("k2-pin", 1440.0, 900.0);
    app.scene.go("claim", Instant::now(), false);
    assert!(!app.scene.is_pinned("claim"));

    // Ctrl+B no longer pins by default.
    ctrl(&mut app, "b");
    assert!(!app.scene.is_pinned("claim"), "Ctrl+B must not pin by default");

    // Ctrl+D pins and unpins.
    ctrl(&mut app, "d");
    assert!(app.scene.is_pinned("claim"), "Ctrl+D must pin the focused page");
    ctrl(&mut app, "d");
    assert!(!app.scene.is_pinned("claim"), "second Ctrl+D must unpin the focused page");
}

/// Test 5 (K2): Empty Ctrl+K hint mentions Ctrl+D (not Ctrl+B) for pinning.
#[test]
fn k2_empty_find_hint_mentions_ctrl_d() {
    let src = include_str!("../scene/find_go.rs");
    assert!(src.contains("Ctrl+D pins pages here"), "empty Find hint must mention Ctrl+D");
    assert!(!src.contains("Ctrl+B"), "empty Find hint must not mention Ctrl+B");
}

/// Test 6 (K3): Ctrl+O opens Find (same as Ctrl+K), Ctrl+Alt+O dispatches core.open_file.
#[test]
fn k3_ctrl_o_opens_find_and_ctrl_alt_o_dispatches_open_file() {
    assert_eq!(CoreAction::OpenFind.default_key(), Some("Ctrl+K"));
    assert_eq!(CoreAction::OpenFile.default_key(), Some("Ctrl+Alt+O"));

    let (mut app, _dir) = app("k3-find-and-open-file", 1440.0, 900.0);
    assert!(app.scene.find.is_none());

    // Pressing Ctrl+O on the map opens Find (Mode::Go), same as Ctrl+K.
    ctrl(&mut app, "o");
    assert!(
        matches!(app.scene.find.as_ref().map(|f| f.mode), Some(Mode::Go)),
        "Ctrl+O on the map must open Find (Mode::Go)"
    );

    // Close Find and verify Ctrl+Alt+O resolves to core.open_file.
    app.key_in(&Key::Named(NamedKey::Escape), None);
    assert!(app.scene.find.is_none());
    assert_eq!(
        app.resolve_action(ActionScope::Map, &Key::Character("o".into()), true, false, true).as_deref(),
        Some("core.open_file")
    );
    assert_eq!(
        app.resolve_action(ActionScope::Global, &Key::Character("o".into()), true, false, true),
        None
    );
}

/// Test 8 (K3): Welcome screen's Ctrl+O still triggers the folder dialog.
#[test]
fn k3_welcome_screen_ctrl_o_unchanged() {
    let dir = delve::testdir::TestDir::new("k3-welcome-ctrl-o");
    let home = dir.join("home");
    let looked = home.join(".local/share/delve/library");
    let (start, _) = start_on(&looked, LibraryFrom::Default, looked.clone(), home);
    let mut app = App::starting(start, true);
    app.scene.resize(1440.0, 900.0, 1.0);
    assert!(app.welcome().is_some(), "missing default library opens welcome screen");
    let asked = Rc::new(Cell::new(0usize));
    let asked_in = Rc::clone(&asked);
    app.chooser = Box::new(move |_, done| {
        asked_in.set(asked_in.get() + 1);
        done(Chosen::Cancelled);
    });
    // Open the "Open a library" box on the welcome screen, then press Ctrl+O through key_press.
    let send = |app: &mut App, key: Key, text: Option<&str>, mods: ModifiersState| {
        app.modifiers = mods;
        app.key_press(Win::Main, &key, PhysicalKey::Unidentified(NativeKeyCode::Unidentified), text, false);
        app.modifiers = ModifiersState::empty();
    };
    send(&mut app, Key::Named(NamedKey::ArrowDown), None, ModifiersState::empty());
    send(&mut app, Key::Named(NamedKey::Enter), None, ModifiersState::empty());
    send(&mut app, Key::Character("o".into()), None, ModifiersState::CONTROL);
    assert_eq!(asked.get(), 1, "Welcome screen Ctrl+O must still ask the folder dialog");
    assert!(app.scene.find.is_none(), "Welcome screen Ctrl+O must not open Find");
}

/// Test 10 (K5): F1 guide cap lives in OPEN, opens the guide, and VIEW's T and L still show at 1440 wide.
#[test]
fn k5_f1_guide_cap_in_open_and_view_keeps_t_and_l_at_1440() {
    assert_eq!(CoreAction::Guide.default_bank(), Some("open"));

    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = app("k5-f1-guide", 2560.0, 1400.0);
    app.scene.set_deck_expanded(true);
    let now = Instant::now();
    app.scene.frame(&gpu, now);

    let groups = app.scene.bar_groups();
    let open = groups.iter().find(|g| g.job == Job::Open).expect("OPEN bank present");
    let guide_btn = open
        .buttons()
        .find(|b| b.action.as_deref() == Some("core.guide"))
        .expect("core.guide cap must be in OPEN");
    assert_eq!(guide_btn.keys, ["F1"]);
    assert_eq!(guide_btn.word, "guide");

    // Clicking the F1 guide cap opens the guide pane.
    let (_, cap_rect) = app
        .scene
        .bar_press_of_action("core.guide")
        .expect("F1 guide cap placed at 2560x1400");
    let s = app.scene.scale;
    app.cursor = (cap_rect.mid().0 * s, cap_rect.mid().1 * s);
    app.mouse_down();
    app.mouse_up();
    assert!(app.scene.side_pane_is_open(SidePane::Guide), "clicking F1 guide cap must open the guide");
    app.scene.toggle_guide(now);

    // At 1440 wide (900 and 700 tall), VIEW still shows T and L.
    for (w, h) in [(1440.0, 900.0), (1440.0, 700.0)] {
        app.scene.resize(w, h, 1.0);
        app.scene.frame(&gpu, now);
        let view = app
            .scene
            .bar_shown()
            .iter()
            .find(|g| g.job == Job::View)
            .unwrap_or_else(|| panic!("{w}x{h}: VIEW bank must still show"));
        let keys: Vec<&str> = view.buttons().map(|b| b.keys[0].as_str()).collect();
        assert!(keys.contains(&"T") && keys.contains(&"L"), "{w}x{h}: VIEW must keep T and L, got {keys:?}");
    }
}

/// Test 12 (K7): Idle pulse loses its bare P key; stays in Command Palette and Settings.
#[test]
fn k7_idle_pulse_loses_bare_p_key_but_stays_in_palette_and_settings() {
    assert_eq!(CoreAction::ToggleIdlePulse.default_key(), None);

    let (mut app, _dir) = app("k7-idle-pulse", 1440.0, 900.0);
    let before = app.scene.settings.idle_pulse;
    key_with(&mut app, Key::Character("p".into()), Some("p"), ModifiersState::empty());
    assert_eq!(app.scene.settings.idle_pulse, before, "bare P on the map must not toggle idle_pulse");

    // Still registered in ActionRegistry (Command Palette) and toggleable via action dispatch.
    let act = app.scene.actions.action("core.toggle_idle_pulse").expect("core.toggle_idle_pulse registered");
    assert_eq!(act.active_key, None);
    app.run_palette_action("core.toggle_idle_pulse", Instant::now());
    assert_eq!(app.scene.settings.idle_pulse, !before, "Command Palette still toggles idle_pulse");
}
