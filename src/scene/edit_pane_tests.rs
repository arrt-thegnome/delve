//! Scene-level tests for the Note Editor Upgrade (Part A): in-editor undo/redo
//! vs post-save whole-edit rollback, mouse drag/double/triple-click selection
//! in both the docked main window and Page Window at scale 2.0, pick list
//! click priority, and click-outside save / conflict handling.

use std::time::{Duration, Instant};

use super::*;

fn edit_scene(name: &str, body: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = caps::test_scene(name, 1440.0, 900.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        format!("---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\n{body}\n"),
    )
    .unwrap();
    scene.reload();
    (scene, dir)
}

#[test]
fn scene_edit_undo_redo_keeps_editor_open_and_save_still_undoes_whole_edit() {
    let (mut scene, dir) = edit_scene("scene-edit-undo", "Original body.");
    let path = dir.join("pages/claim.md");
    let before_file = std::fs::read_to_string(&path).unwrap();

    scene.start_edit();
    assert!(scene.edit.is_some());
    scene.edit_with(|e, t| e.insert(t, " Added sentence."));
    assert_eq!(scene.edit.as_ref().unwrap().text(), "Original body. Added sentence.");

    // In-editor undo/redo keeps the editor open and reverts/reapplies text.
    assert!(scene.edit_undo());
    assert!(scene.edit.is_some(), "edit_undo must not close the editor");
    assert_eq!(scene.edit.as_ref().unwrap().text(), "Original body.");
    assert!(scene.edit_redo());
    assert!(scene.edit.is_some());
    assert_eq!(scene.edit.as_ref().unwrap().text(), "Original body. Added sentence.");

    // Saving (`end_edit`) followed by `scene.undo()` rolls back the entire saved edit in one step.
    assert!(scene.end_edit());
    assert!(scene.edit.is_none());
    assert!(std::fs::read_to_string(&path).unwrap().ends_with("Original body. Added sentence.\n"));
    scene.undo();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before_file);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ctrl+E shows a page link as the file has it, and saving with no edit
/// writes the file back byte for byte (polish 3c draws it as a link, on
/// screen only).
#[test]
fn writing_shows_a_page_link_as_the_file_has_it() {
    let body = "See [kid.md](kid.md) and [[Jump]].";
    let (mut scene, dir) = edit_scene("scene-edit-page-link", body);
    let path = dir.join("pages/claim.md");
    let before = std::fs::read(&path).unwrap();
    scene.start_edit();
    assert_eq!(scene.edit.as_ref().unwrap().text(), body);
    scene.end_edit();
    assert!(scene.edit.is_none());
    assert_eq!(std::fs::read(&path).unwrap(), before, "byte for byte");
}

#[test]
fn scene_edit_mouse_drag_and_multiclick_main_and_page_window() {
    let (mut scene, dir) = edit_scene("scene-edit-mouse", "alpha beta gamma\nsecond line here");
    let t0 = Instant::now();

    // 1. Docked main window at scale 1.0.
    scene.start_edit();
    let (body_x, _) = scene.body_column();
    let top = scene.text_top();
    let s = scene.scale;
    scene.edit_cursor_to(0, 0);
    let (sx, sy, lh) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
    scene.edit_cursor_to(0, 10);
    let (ex, ey, _) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
    let p_start = (body_x * s + sx, top * s + sy + lh * 0.5);
    let p_end = (body_x * s + ex, top * s + ey + lh * 0.5);

    assert!(scene.edit_mouse_down(p_start.0, p_start.1, t0));
    assert!(scene.edit_dragging());
    assert!(scene.edit_mouse_drag(p_end.0, p_end.1));
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("alpha beta"));
    assert!(scene.edit_mouse_up(), "release ends drag and consumes release");
    assert!(!scene.edit_dragging());
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("alpha beta"), "selection preserved on mouse up");

    // Double-click and triple-click within 400ms and <= 6 logical px.
    scene.edit_cursor_to(0, 7);
    let (bx, by, lh) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
    let p_word = (body_x * s + bx, top * s + by + lh * 0.5);
    let t1 = t0 + Duration::from_secs(1);
    assert!(scene.edit_mouse_down(p_word.0, p_word.1, t1));
    assert!(scene.edit_mouse_up());
    assert!(scene.edit_mouse_down(p_word.0 + 2.0, p_word.1, t1 + Duration::from_millis(150)));
    assert!(scene.edit_mouse_up());
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("beta"));
    assert!(scene.edit_mouse_down(p_word.0 + 3.0, p_word.1, t1 + Duration::from_millis(300)));
    assert!(scene.edit_mouse_up());
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("alpha beta gamma"));
    assert!(scene.end_edit());

    // 2. Page Window at scale 2.0 via `on_page`.
    scene.open_page_window(720.0, 1280.0, 2.0);
    scene.start_edit();
    scene.on_page(|scene| {
        let (body_x, _) = scene.body_column();
        let top = scene.text_top();
        let s = scene.scale;
        assert!((s - 2.0 * scene.ui_k).abs() < 0.01);
        scene.edit_cursor_to(0, 0);
        let (sx, sy, lh) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
        scene.edit_cursor_to(0, 10);
        let (ex, ey, _) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
        let p_start = (body_x * s + sx, top * s + sy + lh * 0.5);
        let p_end = (body_x * s + ex, top * s + ey + lh * 0.5);

        let tp = t0 + Duration::from_secs(3);
        assert!(scene.edit_mouse_down(p_start.0, p_start.1, tp));
        assert!(scene.edit_mouse_drag(p_end.0, p_end.1));
        assert!(scene.edit_mouse_up());
        assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("alpha beta"));

        // Rapid double- and triple-click at scale 2.0 (4 physical px = 2 logical px <= 6).
        scene.edit_cursor_to(0, 7);
        let (bx, by, lh) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
        let p_word = (body_x * s + bx, top * s + by + lh * 0.5);
        let tp2 = tp + Duration::from_secs(1);
        assert!(scene.edit_mouse_down(p_word.0, p_word.1, tp2));
        assert!(scene.edit_mouse_up());
        assert!(scene.edit_mouse_down(p_word.0 + 4.0, p_word.1, tp2 + Duration::from_millis(120)));
        assert!(scene.edit_mouse_up());
        assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("beta"));
        assert!(scene.edit_mouse_down(p_word.0 + 4.0, p_word.1, tp2 + Duration::from_millis(240)));
        assert!(scene.edit_mouse_up());
        assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("alpha beta gamma"));
    });
    assert!(scene.end_edit());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scene_edit_pick_list_click_and_outside_click_preserve_save_and_conflict() {
    let (mut scene, dir) = edit_scene("scene-edit-pick-outside", "Body.");
    let t0 = Instant::now();
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, " [[ki"));
    assert!(scene.pick_open());
    // Populate pick_rows at a rect overlapping the editor column.
    let (body_x, _) = scene.body_column();
    let pick_rect = Rect::new(body_x + 10.0, scene.text_top() + 30.0, 200.0, 28.0);
    scene.pick_rows = vec![(pick_rect, "kid".into())];

    // Pressing on a pick row must NOT start a text drag; release calls click -> pick_click.
    let px = (pick_rect.x + 12.0) * scene.scale;
    let py = (pick_rect.y + 12.0) * scene.scale;
    assert!(!scene.edit_mouse_down(px, py, t0), "pick list row takes priority over editor drag");
    assert!(!scene.edit_mouse_up());
    scene.click(px, py, t0);
    assert!(!scene.pick_open());
    assert_eq!(scene.edit.as_ref().unwrap().text(), "Body. [[Kid]]");

    // Clicking outside the editor column saves and closes the editor.
    let out_x = (scene.layout.die.x + 20.0) * scene.scale;
    let out_y = (scene.layout.die.y + 20.0) * scene.scale;
    assert!(!scene.edit_mouse_down(out_x, out_y, t0 + Duration::from_secs(1)));
    scene.click(out_x, out_y, t0 + Duration::from_secs(1));
    assert!(scene.edit.is_none(), "outside click saved and closed editor");
    assert!(std::fs::read_to_string(dir.join("pages/claim.md")).unwrap().ends_with("Body. [[Kid]]\n"));

    // Outside click when file changed on disk holds on ChangedOnDisk conflict.
    scene.start_edit();
    scene.edit_with(|e, t| e.insert(t, " Local."));
    let path = dir.join("pages/claim.md");
    let on_disk = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{on_disk}Remote line.\n")).unwrap();
    assert!(!scene.edit_mouse_down(out_x, out_y, t0 + Duration::from_secs(2)));
    scene.click(out_x, out_y, t0 + Duration::from_secs(2));
    assert!(scene.edit.as_ref().is_some_and(|e| e.conflict), "conflict holds editor open");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn edit_mouse_respects_pane_shows_and_resets_on_page_window_close() {
    let (mut scene, dir) = caps::test_scene("scene-edit-guide-page", 2548.0, 1402.0);
    std::fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nalpha beta gamma\n",
    )
    .unwrap();
    scene.reload();
    let t0 = Instant::now();

    // Guide covering the side pane (`pane_shows() == Guide`) blocks editor mouse down.
    scene.toggle_guide(t0);
    assert!(scene.side_pane_is_open(side_pane::SidePane::Guide));
    assert_eq!(scene.pane_shows(), side_pane::PaneShows::Guide);
    scene.start_edit();
    assert!(scene.edit.is_some());
    let (body_x, _) = scene.body_column();
    let top = scene.text_top();
    let s = scene.scale;
    scene.edit_cursor_to(0, 7);
    let (bx, by, lh) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
    let p_word = (body_x * s + bx, top * s + by + lh * 0.5);
    // Writing on the map has the notes' place over a guide in the pane (the
    // first walk's Ctrl+E step): the writing box shows, so its clicks land.
    assert_eq!(scene.pane_shows(), side_pane::PaneShows::Notes, "writing shows over the guide");
    assert!(scene.guide.is_some(), "the guide stays open under the writing");
    assert!(scene.edit_mouse_down(p_word.0, p_word.1, t0), "a click on the shown writing box lands");
    assert!(scene.edit_mouse_up());
    let t0 = t0 + Duration::from_secs(5);

    // Closing Guide restores `pane_shows() == Notes`, allowing double-click selection.
    scene.toggle_guide(t0);
    assert_eq!(scene.pane_shows(), side_pane::PaneShows::Notes);
    assert!(scene.edit_mouse_down(p_word.0, p_word.1, t0));
    assert!(scene.edit_mouse_up());
    assert!(scene.edit_mouse_down(p_word.0, p_word.1, t0 + Duration::from_millis(120)));
    assert!(scene.edit_mouse_up());
    assert_eq!(scene.edit.as_ref().unwrap().selected().as_deref(), Some("beta"));

    // Closing Page Window mid-drag clears `edit_dragging()`.
    scene.open_page_window(720.0, 1280.0, 1.0);
    scene.on_page(|scene| {
        let (body_x, _) = scene.body_column();
        let top = scene.text_top();
        let s = scene.scale;
        scene.edit_cursor_to(0, 0);
        let (sx, sy, lh) = scene.edit.as_ref().unwrap().cursor_at().unwrap();
        assert!(scene.edit_mouse_down(body_x * s + sx, top * s + sy + lh * 0.5, t0 + Duration::from_secs(2)));
        assert!(scene.edit_dragging());
    });
    scene.close_page_window();
    assert!(!scene.edit_dragging(), "close_page_window must reset active drag state");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scene_edit_find_shifts_text_top_and_avoids_overlapping_first_line_at_small_and_large_sizes() {
    for (w, h, reading_pct) in [(1440.0, 900.0, 100), (560.0, 480.0, 100), (560.0, 480.0, 160), (2548.0, 1402.0, 160)] {
        let (mut scene, dir) = caps::test_scene(&format!("scene-edit-find-{w}-{h}-{reading_pct}"), w, h);
        std::fs::write(
            dir.join("pages/claim.md"),
            "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\n---\nalpha beta gamma\nsecond line macy\n",
        )
        .unwrap();
        scene.reload();
        scene.settings.reading_size = reading_pct;
        scene.relayout();

        scene.start_edit();
        assert!(!scene.edit_find_open());
        let top_closed = scene.text_top();

        scene.edit_find_start();
        assert!(scene.edit_find_open());
        scene.edit_find_set_query("macy");
        let bar = scene.edit_find_bar_rect().expect("find bar rect when open");
        let top_open = scene.text_top();
        assert!(top_open > top_closed, "text_top must shift down when find bar is open ({w}x{h} r{reading_pct})");

        // At notes_scroll == 0, line 0 starts strictly below the find bar bottom (zero overlap).
        scene.notes_scroll = 0.0;
        let line0_top = scene.text_top();
        assert!(
            line0_top > bar.bottom(),
            "line 0 top ({line0_top}) must sit below find bar bottom ({}) at {w}x{h} r{reading_pct}",
            bar.bottom()
        );
        // Find bar stays inside the writing frame.
        let (body_x, col_w) = scene.body_column();
        let frame = Rect::new(body_x - 14.0, scene.layout.notes.y + 8.0, col_w + 28.0, scene.layout.notes.h - 16.0);
        assert!(bar.x >= frame.x && bar.right() <= frame.right(), "find bar fits horizontally inside writing frame");
        assert!(bar.y >= frame.y && bar.bottom() <= frame.bottom(), "find bar fits vertically inside writing frame");

        // Clicking line 0 with find open uses the shifted `text_top()` and lands on line 0, not behind the bar.
        let s = scene.scale;
        let click_x = (body_x + 4.0) * s;
        let click_y = (line0_top + 6.0) * s;
        let t0 = Instant::now();
        assert!(scene.edit_mouse_down(click_x, click_y, t0));
        assert!(scene.edit_mouse_up());
        assert_eq!(scene.edit.as_ref().unwrap().cursor_at().unwrap().1, 0.0, "click lands on line 0");

        // Clicking the find bar keeps the editor open and does not trigger a drag.
        let bar_px = (bar.x + 12.0) * s;
        let bar_py = (bar.y + bar.h * 0.5) * s;
        assert!(!scene.edit_mouse_down(bar_px, bar_py, t0 + Duration::from_secs(1)));
        scene.click(bar_px, bar_py, t0 + Duration::from_secs(1));
        assert!(scene.edit.is_some() && scene.edit_find_open(), "clicking find bar keeps editor and find bar open");

        scene.edit_find_close();
        assert!(!scene.edit_find_open());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn scene_scroll_notes_reaches_last_line_when_edit_find_is_open() {
    let body: String = (0..80).map(|i| format!("Line {i} of a tall note with Macy at the end.")).collect::<Vec<_>>().join("\n");
    let (mut scene, dir) = edit_scene("scene-edit-find-scroll", &body);
    scene.start_edit();
    scene.scroll_notes(1.0e6);
    let max_closed = scene.notes_scroll;

    // Opening the find bar shrinks visible text room by `edit_find_offset()`, so wheel scroll must reach deeper.
    scene.edit_find_start();
    let offset = scene.edit_find_offset();
    assert!(offset > 0.0);
    scene.scroll_notes(1.0e6);
    let max_open = scene.notes_scroll;
    assert!(
        (max_open - (max_closed + offset)).abs() < 1.0,
        "scroll_notes must allow scrolling {offset}px deeper with find open (closed={max_closed}, open={max_open})"
    );

    // Closing the find bar re-clamps `notes_scroll` back to the closed maximum.
    scene.edit_find_close();
    assert!(
        (scene.notes_scroll - max_closed).abs() < 1.0,
        "closing find bar must re-clamp notes_scroll (got {}, want {max_closed})",
        scene.notes_scroll
    );
    let _ = std::fs::remove_dir_all(&dir);
}
