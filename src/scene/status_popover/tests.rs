use super::*;
use crate::plex::{Group, Selection};
use crate::scene::caps::test_scene;
use crate::scene::{Button, MapView, Modal, Mode, Picking};
use delve_render::shared_gpu::test_gpu as gpu;
use std::time::Instant;
use winit::keyboard::{Key, NamedKey};

fn drew_contains(scene: &Scene, needle: &str) -> bool {
    let put = scene.made.put.borrow();
    put.iter().any(|s| s.contains(needle)) || put.join(" ").contains(needle)
}

fn button_rect(scene: &Scene, target: Button) -> Option<Rect> {
    scene.buttons.iter().find(|(_, b)| *b == target).map(|(r, _)| *r)
}

#[test]
fn resolve_problem_page_matches_paths_and_existing_ids() {
    let (mut scene, _dir) = test_scene("status-resolve", 1440.0, 900.0);
    // Pick a real page id in the test scene (other than root).
    let existing = scene
        .graph
        .thoughts
        .keys()
        .find(|id| id.as_str() != crate::graph::ROOT)
        .expect("fixture has a non-root page")
        .clone();

    assert_eq!(
        resolve_problem_page(&format!("pages/{existing}.md: label 'BAD' is not valid"), &scene.graph),
        Some(existing.clone()),
        "pages/<slug>.md prefix resolves to existing page"
    );
    assert_eq!(
        resolve_problem_page(&format!("pages/{existing}.md has no frontmatter"), &scene.graph),
        Some(existing.clone()),
        "pages/<slug>.md without colon resolves"
    );
    assert_eq!(
        resolve_problem_page(&format!("'{existing}' and 'other-missing' give their link different labels"), &scene.graph),
        Some(existing.clone()),
        "leading quoted page id resolves"
    );
    assert_eq!(
        resolve_problem_page(&format!("{existing}: missing required field 'source'"), &scene.graph),
        Some(existing.clone()),
        "leading bare page id resolves"
    );
    assert_eq!(
        resolve_problem_page("pages/does-not-exist-xyz.md: broken frontmatter", &scene.graph),
        None,
        "missing pages/<slug>.md does not resolve"
    );
    assert_eq!(
        resolve_problem_page("a link points to 'missing-target-xyz', which doesn't exist", &scene.graph),
        None,
        "missing quoted target does not resolve"
    );

    // Ensure a single-letter page id "a" does not false-match English word "a" in a generic message.
    let mut a_thought = scene.graph.thoughts.get(&existing).unwrap().clone();
    a_thought.id = "a".into();
    scene.graph.thoughts.insert("a".into(), a_thought);
    assert_eq!(
        resolve_problem_page("a link points to 'still-missing', which doesn't exist", &scene.graph),
        None,
        "generic English 'a' does not false-match page id 'a'"
    );
}

#[test]
fn status_screen_registers_button_hover_and_toggle_at_all_panel_sizes() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();

    // Strip (default), Medium (1440x900 expanded), Full (2560x1400 expanded),
    // narrow board (1100x900 expanded, where screen_on_board() is true), and Small Strip.
    for (w, h, expand, label) in [
        (1440.0, 900.0, false, "Strip"),
        (1440.0, 900.0, true, "Medium"),
        (1100.0, 900.0, true, "Narrow board"),
        (2560.0, 1400.0, true, "Full"),
        (560.0, 480.0, false, "Small Strip"),
    ] {
        let (mut scene, _dir) = test_scene("status-btn", w, h);
        if expand {
            scene.set_deck_expanded(true);
        }
        scene.frame(&gpu, now);
        if label == "Narrow board" {
            assert!(scene.screen_on_board(), "1100x900 expanded uses screen_on_board()");
        }
        let screen = button_rect(&scene, Button::StatusScreen)
            .unwrap_or_else(|| panic!("{label}: Button::StatusScreen must be registered"));
        let cx = screen.x + screen.w / 2.0;
        let cy = screen.y + screen.h / 2.0;

        // Hover updates bar_hover and cursor becomes pointer.
        scene.point_at(cx, cy);
        assert_eq!(scene.bar_hover, Some(Button::StatusScreen), "{label}: hover sets bar_hover");
        assert!(scene.pointing(cx, cy), "{label}: hover shows pointer cursor");

        // Re-drawing while hovered draws a focus-coloured border around the panel screen.
        let hovered_quads = scene.frame(&gpu, now);
        if !scene.screen_on_board() {
            let focus_tint = Quad::solid(0.0, 0.0, 1.0, 1.0, scene.theme.focus, 1.0).tint;
            assert!(
                hovered_quads.iter().any(|q| q.tint[0..3] == focus_tint[0..3]),
                "{label}: hovered status screen highlights border with t.focus"
            );
        }

        // Click opens Modal::Status.
        scene.click(cx, cy, now);
        assert!(scene.modal_is_open(Modal::Status), "{label}: click opens Modal::Status");
        scene.frame(&gpu, now);

        // Re-clicking Button::StatusScreen closes Modal::Status.
        scene.click(cx, cy, now);
        assert!(!scene.modal_is_open(Modal::Status), "{label}: second click closes Modal::Status");
    }
}

#[test]
fn status_screen_cue_shown_for_multiple_problems_or_open_popover() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("status-cue", 1440.0, 900.0);

    // 0 problems, closed -> no cue.
    scene.graph.problems.clear();
    assert_eq!(scene.status_screen_cue(), None, "no cue with 0 problems and closed");

    // 1 problem, closed -> no cue.
    scene.graph.problems.push("pages/one.md: missing field".into());
    assert_eq!(scene.status_screen_cue(), None, "no cue with 1 problem and closed");

    // >1 problems, closed -> compact count + upward cue.
    scene.graph.problems.push("pages/two.md: bad label".into());
    scene.graph.problems.push("pages/three.md: bad date".into());
    let cue = scene.status_screen_cue().expect("cue shown when problems.len() > 1");
    assert!(cue.contains('3'), "cue includes problem count: {cue}");

    // Drawn on screen without overlapping main text line.
    scene.frame(&gpu, now);
    assert!(
        drew_contains(&scene, &cue),
        "cue '{cue}' is drawn on the status screen"
    );

    // 0 problems, open -> compact cue still shown while open.
    scene.graph.problems.clear();
    scene.toggle_status_popover();
    let open_cue = scene.status_screen_cue().expect("cue shown when popover is open");
    assert!(!open_cue.is_empty());
}

#[test]
fn popover_lists_all_scan_problems_untruncated_and_jumps_on_click_and_enter() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("status-problems", 1440.0, 900.0);

    let mut ids: Vec<String> = scene
        .graph
        .thoughts
        .keys()
        .filter(|id| id.as_str() != scene.focus)
        .cloned()
        .collect();
    ids.sort();
    assert!(ids.len() >= 2, "test library needs at least 2 other pages");
    let first_id = ids[0].clone();
    let second_id = ids[1].clone();

    scene.graph.problems = vec![
        format!("pages/{first_id}.md: frontmatter has an unexpected field alpha_token_one"),
        "a link points to 'missing-ghost-page', which doesn't exist anywhere".into(),
        format!("'{second_id}' has a very long diagnostic suffix beta_token_two that must wrap cleanly across lines"),
    ];

    scene.toggle_status_popover();
    scene.frame(&gpu, now);

    assert!(drew_contains(&scene, "SCAN PROBLEMS"), "header shown");
    assert!(scene.made.put.borrow().iter().any(|s| s == "3"), "count badge '3' drawn as its own token");
    assert_eq!(scene.status_popover_scroll_max(), 0.0, "no scrollbar when all 3 problems fit");
    assert!(drew_contains(&scene, "alpha_token_one"), "problem 1 shown");
    assert!(drew_contains(&scene, "missing-ghost-page"), "problem 2 shown");
    assert!(drew_contains(&scene, "beta_token_two"), "problem 3 shown");

    // Selected row 0 resolves to first_id -> Open cue shown.
    assert!(drew_contains(&scene, "Open"), "selected resolvable row shows Open cue");

    // Click row 2 (third problem) -> focuses second_id and closes popover.
    let row2 = scene.status_popover_row_rect(2).expect("row 2 rect drawn");
    scene.click(row2.x + 12.0, row2.y + row2.h / 2.0, now);
    assert_eq!(scene.focus, second_id, "clicking problem row focuses resolved page");
    assert!(!scene.modal_is_open(Modal::Status), "jumping closes popover");

    // Open again, move to row 1 (unresolvable), Enter does not change focus or close; move to row 0, Enter focuses first_id.
    scene.toggle_status_popover();
    scene.frame(&gpu, now);
    assert!(scene.modal_first_key(&Key::Named(NamedKey::ArrowDown), false, false, false, now));
    assert_eq!(scene.status_popover_chosen(), Some(1));
    let before_focus = scene.focus.clone();
    assert!(scene.modal_first_key(&Key::Named(NamedKey::Enter), false, false, false, now));
    assert_eq!(scene.focus, before_focus, "Enter on unresolvable problem does not change focus");

    assert!(scene.modal_first_key(&Key::Named(NamedKey::ArrowUp), false, false, false, now));
    assert_eq!(scene.status_popover_chosen(), Some(0));
    assert!(scene.modal_first_key(&Key::Named(NamedKey::Enter), false, false, false, now));
    assert_eq!(scene.focus, first_id, "Enter on resolvable problem focuses page");
    assert!(!scene.modal_is_open(Modal::Status), "Enter jump closes popover");
}

#[test]
fn popover_scrolls_with_wheel_and_arrows_and_clamps_in_window() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();

    for (w, h) in [(2560.0, 1440.0), (1440.0, 900.0), (560.0, 480.0)] {
        let (mut scene, _dir) = test_scene("status-scroll", w, h);
        scene.graph.problems = (1..=18)
            .map(|i| format!("pages/problem-page-{i:02}-with-a-fairly-long-slug.md: scan issue number {i} explaining what needs attention"))
            .collect();
        scene.toggle_status_popover();
        scene.frame(&gpu, now);

        let area = scene.status_popover_area().expect("popover drawn");
        let screen = button_rect(&scene, Button::StatusScreen).expect("status screen drawn");
        assert!(area.x >= 0.0 && area.right() <= w + 0.5, "{w}x{h}: horizontally clamped: {area:?}");
        assert!(area.y >= scene.layout.top.bottom() && area.bottom() <= h + 0.5, "{w}x{h}: vertically clamped below top bar: {area:?}");
        assert!(area.bottom() <= screen.y + 0.5, "{w}x{h}: anchored above status screen ({area:?} vs {screen:?})");

        // Wheel scrolls down and back up.
        assert_eq!(scene.status_popover_scroll_offset(), 0.0);
        scene.scroll_at(area.x + 20.0, area.y + 20.0, 3.0);
        scene.frame(&gpu, now);
        assert!(scene.status_popover_scroll_offset() > 0.0, "{w}x{h}: wheel scrolls down");
        scene.scroll_at(area.x + 20.0, area.y + 20.0, -20.0);
        scene.frame(&gpu, now);
        assert_eq!(scene.status_popover_scroll_offset(), 0.0, "{w}x{h}: wheel scrolls back to top");

        // ArrowDown steps through rows and scrolls into view.
        for _ in 0..17 {
            assert!(scene.modal_first_key(&Key::Named(NamedKey::ArrowDown), false, false, false, now));
        }
        scene.frame(&gpu, now);
        assert_eq!(scene.status_popover_chosen(), Some(17));
        assert!(scene.status_popover_scroll_offset() > 0.0, "{w}x{h}: ArrowDown scrolls last row into view");
    }
}

#[test]
fn popover_shows_full_said_and_just_changed_history_or_nothing_yet() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("status-messages", 1440.0, 900.0);
    scene.graph.problems.clear();
    scene.said = None;
    scene.last_change = None;
    scene.toggle_status_popover();
    scene.frame(&gpu, now);
    assert!(drew_contains(&scene, "Nothing yet"), "empty state says Nothing yet");

    // Add undoable change + long said message.
    scene.selection = Selection::Cell(Group::Children, 0);
    scene.cycle_label();
    scene.cycle_label();
    let long_err = "Could not sync remote library because the network timed out while checking upstream branch status omega_end_marker";
    scene.say(long_err.into(), true);
    scene.frame(&gpu, now);

    assert!(drew_contains(&scene, "omega_end_marker"), "full wrapped said message is not truncated");
    assert!(drew_contains(&scene, "Ctrl+Z puts it back"), "undo hint shown for latest change");
    assert_eq!(scene.status_popover_scroll_max(), 0.0, "no scrollbar when status messages fit");

    // Undo -> "Saved to the library".
    scene.undo();
    scene.frame(&gpu, now);
    assert!(drew_contains(&scene, "Saved to the library"), "saved hint shown after undo");
}

#[test]
fn popover_dismisses_on_esc_outside_click_other_modals_and_works_over_cover() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = test_scene("status-dismiss", 1440.0, 900.0);

    // Esc closes.
    scene.toggle_status_popover();
    assert!(scene.modal_is_open(Modal::Status));
    assert!(scene.modal_first_key(&Key::Named(NamedKey::Escape), false, false, false, now));
    assert!(!scene.modal_is_open(Modal::Status), "Esc closes popover");

    // Outside click closes without clicking through.
    scene.toggle_status_popover();
    scene.frame(&gpu, now);
    let area = scene.status_popover_area().expect("area drawn");
    let focus_before = scene.focus.clone();
    scene.click(area.right() + 60.0, area.y + 20.0, now);
    assert!(!scene.modal_is_open(Modal::Status), "outside click closes popover");
    assert_eq!(scene.focus, focus_before, "outside click does not navigate map");

    // Opening Find closes Modal::Status.
    scene.toggle_status_popover();
    scene.toggle_box(Mode::Go);
    assert!(scene.modal_is_open(Modal::Find));
    assert!(!scene.modal_is_open(Modal::Status), "opening Find closes Status");
    scene.modal_close(Modal::Find);

    // Opening RunLog closes Modal::Status.
    scene.toggle_status_popover();
    scene.toggle_run_log();
    assert!(scene.modal_is_open(Modal::RunLog));
    assert!(!scene.modal_is_open(Modal::Status), "opening RunLog closes Status");
    scene.modal_close(Modal::RunLog);

    // Opening Picker closes Modal::Status.
    scene.toggle_status_popover();
    scene.open_picker(Picking::Chat);
    assert!(scene.modal_is_open(Modal::Picker));
    assert!(!scene.modal_is_open(Modal::Status), "opening Picker closes Status");
    scene.modal_close(Modal::Picker);

    // Opening Menu closes Modal::Status.
    scene.toggle_status_popover();
    scene.menu_for_selection(now);
    assert!(scene.modal_is_open(Modal::Menu));
    assert!(!scene.modal_is_open(Modal::Status), "opening Menu closes Status");
    scene.modal_close(Modal::Menu);

    // Opening a side pane (Settings, Health, Files) closes Modal::Status.
    scene.toggle_status_popover();
    scene.open_settings();
    assert!(!scene.modal_is_open(Modal::Status), "opening Settings closes Status");
    scene.close_settings();

    scene.toggle_status_popover();
    scene.open_health(now);
    assert!(!scene.modal_is_open(Modal::Status), "opening Health closes Status");
    scene.close_health();

    scene.toggle_status_popover();
    scene.open_files(now);
    assert!(!scene.modal_is_open(Modal::Status), "opening Files closes Status");
    scene.close_files();

    // Over a cover view (Timeline): StatusScreen click opens popover, Esc closes popover without closing Timeline.
    let tl_dir = delve::testdir::TestDir::unmade("status-over-cover");
    delve::timeline::write_fixture(&tl_dir).unwrap();
    let mut tl_scene = Scene::new(tl_dir.to_path_buf());
    tl_scene.motion = false;
    tl_scene.resize(1440.0, 900.0, 1.0);
    tl_scene.go("q", now, true);
    let target_page = tl_scene
        .graph
        .thoughts
        .keys()
        .find(|id| id.as_str() != "q")
        .unwrap()
        .clone();
    tl_scene.graph.problems = vec![format!("pages/{target_page}.md: cover problem check")];
    tl_scene.press(Button::MapView(MapView::Timeline), now);
    assert!(tl_scene.cover_open(), "Timeline cover open");
    tl_scene.frame(&gpu, now);

    let screen = button_rect(&tl_scene, Button::StatusScreen).expect("StatusScreen drawn over cover");
    tl_scene.click(screen.x + 20.0, screen.y + screen.h / 2.0, now);
    assert!(tl_scene.modal_is_open(Modal::Status), "clicking StatusScreen opens popover over cover");
    tl_scene.frame(&gpu, now);
    assert!(drew_contains(&tl_scene, "cover problem check"), "popover draws over cover (Depth::OverCover)");

    // Esc closes popover while keeping Timeline open.
    assert!(tl_scene.modal_first_key(&Key::Named(NamedKey::Escape), false, false, false, now));
    assert!(!tl_scene.modal_is_open(Modal::Status), "Esc closes popover over cover");
    assert!(tl_scene.cover_open(), "Timeline stays open after Esc closes popover");

    // Re-open over cover and press Enter -> closes cover, focuses target page on map, closes popover.
    tl_scene.click(screen.x + 20.0, screen.y + screen.h / 2.0, now);
    tl_scene.frame(&gpu, now);
    assert!(tl_scene.modal_first_key(&Key::Named(NamedKey::Enter), false, false, false, now));
    assert!(!tl_scene.modal_is_open(Modal::Status));
    assert!(!tl_scene.cover_open(), "jumping to page from cover closes cover");
    assert_eq!(tl_scene.focus, target_page, "jumping from cover focuses resolved page");
}
