//! Unit tests for the shared IME-safe `TextInput` widget (UTF-8 char & word
//! boundaries, Shift selection & collapse, Ctrl+A/C/X/V, Delete/Backspace,
//! mid-string IME commits, horizontal scroll keeping the caret in view, and
//! coordinate hit-testing including scrolled text).

use winit::keyboard::{Key, NamedKey};

use super::{InputAction, TextInput};
use crate::text::{Look, TextEngine};

fn no_paste() -> Option<String> {
    None
}

#[test]
fn utf8_caret_movement_and_word_jumps_never_panic() {
    let mut input = TextInput::with_text("café — Bernays");
    let len = input.as_str().len();
    assert_eq!(input.cursor(), len);

    // Home and End.
    assert_eq!(input.key(&Key::Named(NamedKey::Home), None, false, false, &no_paste), InputAction::Moved);
    assert_eq!(input.cursor(), 0);
    assert_eq!(input.key(&Key::Named(NamedKey::End), None, false, false, &no_paste), InputAction::Moved);
    assert_eq!(input.cursor(), len);

    // Step left across every UTF-8 char boundary down to 0, then back right to len.
    let mut visited = vec![input.cursor()];
    while input.cursor() > 0 {
        input.key(&Key::Named(NamedKey::ArrowLeft), None, false, false, &no_paste);
        assert!(input.as_str().is_char_boundary(input.cursor()));
        visited.push(input.cursor());
    }
    assert_eq!(visited.len(), input.as_str().chars().count() + 1);
    while input.cursor() < len {
        input.key(&Key::Named(NamedKey::ArrowRight), None, false, false, &no_paste);
        assert!(input.as_str().is_char_boundary(input.cursor()));
    }
    assert_eq!(input.cursor(), len);

    // Ctrl+Left word jumps across multi-byte café and em-dash.
    input.key(&Key::Named(NamedKey::ArrowLeft), None, true, false, &no_paste);
    assert_eq!(&input.as_str()[input.cursor()..], "Bernays");
    input.key(&Key::Named(NamedKey::ArrowLeft), None, true, false, &no_paste);
    assert_eq!(&input.as_str()[input.cursor()..], "— Bernays");
    input.key(&Key::Named(NamedKey::ArrowLeft), None, true, false, &no_paste);
    assert_eq!(input.cursor(), 0);

    // Ctrl+Right word jumps forward cleanly.
    input.key(&Key::Named(NamedKey::ArrowRight), None, true, false, &no_paste);
    assert_eq!(&input.as_str()[..input.cursor()], "café");
    input.key(&Key::Named(NamedKey::ArrowRight), None, true, false, &no_paste);
    assert_eq!(&input.as_str()[..input.cursor()], "café —");
    input.key(&Key::Named(NamedKey::ArrowRight), None, true, false, &no_paste);
    assert_eq!(input.cursor(), len);
}

#[test]
fn shift_selection_extends_shrinks_and_collapses_on_unshifted_arrows() {
    let mut input = TextInput::with_text("café — Bernays");
    input.key(&Key::Named(NamedKey::Home), None, false, false, &no_paste);

    // Shift+Ctrl+Right selects "café".
    input.key(&Key::Named(NamedKey::ArrowRight), None, true, true, &no_paste);
    assert_eq!(input.selected_text(), Some("café"));

    // Shift+Right extends over the space.
    input.key(&Key::Named(NamedKey::ArrowRight), None, false, true, &no_paste);
    assert_eq!(input.selected_text(), Some("café "));

    // Shift+Left shrinks back to "café".
    input.key(&Key::Named(NamedKey::ArrowLeft), None, false, true, &no_paste);
    assert_eq!(input.selected_text(), Some("café"));

    // Unshifted Left collapses to the left edge (0).
    input.key(&Key::Named(NamedKey::ArrowLeft), None, false, false, &no_paste);
    assert_eq!(input.selected_range(), None);
    assert_eq!(input.cursor(), 0);

    // Shift+End selects whole string; unshifted Right collapses to right edge (len).
    input.key(&Key::Named(NamedKey::End), None, false, true, &no_paste);
    assert_eq!(input.selected_text(), Some("café — Bernays"));
    input.key(&Key::Named(NamedKey::ArrowRight), None, false, false, &no_paste);
    assert_eq!(input.selected_range(), None);
    assert_eq!(input.cursor(), input.as_str().len());

    // Shift+Home selects all backwards; Shift+Right shrinks from the left; shrinking back to anchor clears selection.
    input.key(&Key::Named(NamedKey::Home), None, false, true, &no_paste);
    assert_eq!(input.selected_text(), Some("café — Bernays"));
    input.key(&Key::Named(NamedKey::End), None, false, true, &no_paste);
    assert_eq!(input.selected_range(), None);
}

#[test]
fn ctrl_a_replaces_selection_via_typing_ime_backspace_delete_and_paste() {
    // Typing replaces Ctrl+A selection.
    let mut input = TextInput::with_text("Crystallizing");
    input.key(&Key::Character("a".into()), None, true, false, &no_paste);
    assert_eq!(input.selected_text(), Some("Crystallizing"));
    assert_eq!(input.key(&Key::Character("B".into()), Some("B"), false, false, &no_paste), InputAction::Changed);
    assert_eq!(input.as_str(), "B");
    assert_eq!(input.cursor(), 1);

    // Backspace clears Ctrl+A selection.
    input.set_text("Crystallizing");
    input.key(&Key::Character("a".into()), None, true, false, &no_paste);
    assert_eq!(input.key(&Key::Named(NamedKey::Backspace), None, false, false, &no_paste), InputAction::Changed);
    assert_eq!(input.as_str(), "");
    assert_eq!(input.cursor(), 0);

    // Delete clears Ctrl+A selection.
    input.set_text("Crystallizing");
    input.key(&Key::Character("a".into()), None, true, false, &no_paste);
    assert_eq!(input.key(&Key::Named(NamedKey::Delete), None, false, false, &no_paste), InputAction::Changed);
    assert_eq!(input.as_str(), "");

    // Ime::Commit replaces Ctrl+A selection.
    input.set_text("old query");
    input.select_all();
    assert!(input.insert_single_line("new query"));
    assert_eq!(input.as_str(), "new query");
    assert_eq!(input.cursor(), "new query".len());

    // Ctrl+V replaces Ctrl+A selection with single-line normalized paste.
    input.set_text("replace me");
    input.select_all();
    let paste = || Some("pasted\n  line".to_string());
    assert_eq!(input.key(&Key::Character("v".into()), None, true, false, &paste), InputAction::Changed);
    assert_eq!(input.as_str(), "pasted line");
    assert_eq!(input.cursor(), "pasted line".len());
}

#[test]
fn copy_cut_delete_and_backspace_word_and_char() {
    let mut input = TextInput::with_text("alpha beta gamma");
    // Ctrl+C with no selection is Ignored.
    assert_eq!(input.key(&Key::Character("c".into()), None, true, false, &no_paste), InputAction::Ignored);
    assert_eq!(input.key(&Key::Character("x".into()), None, true, false, &no_paste), InputAction::Ignored);

    // Select "gamma" and copy without mutating.
    input.key(&Key::Named(NamedKey::ArrowLeft), None, true, true, &no_paste);
    assert_eq!(input.key(&Key::Character("c".into()), None, true, false, &no_paste), InputAction::Copy("gamma".into()));
    assert_eq!(input.as_str(), "alpha beta gamma");

    // Cut removes "gamma".
    assert_eq!(input.key(&Key::Character("x".into()), None, true, false, &no_paste), InputAction::Cut("gamma".into()));
    assert_eq!(input.as_str(), "alpha beta ");

    // Ctrl+Backspace removes "beta " back to "alpha ".
    assert_eq!(input.key(&Key::Named(NamedKey::Backspace), None, true, false, &no_paste), InputAction::Changed);
    assert_eq!(input.as_str(), "alpha ");

    // Home, Delete removes 'a'; Ctrl+Delete removes rest of "lpha".
    input.key(&Key::Named(NamedKey::Home), None, false, false, &no_paste);
    assert_eq!(input.key(&Key::Named(NamedKey::Delete), None, false, false, &no_paste), InputAction::Changed);
    assert_eq!(input.as_str(), "lpha ");
    assert_eq!(input.key(&Key::Named(NamedKey::Delete), None, true, false, &no_paste), InputAction::Changed);
    assert_eq!(input.as_str(), " ");
}

#[test]
fn ime_commit_mid_string_normalizes_and_advances_caret() {
    let mut input = TextInput::with_text("helloworld");
    input.key(&Key::Named(NamedKey::Home), None, false, false, &no_paste);
    for _ in 0..5 {
        input.key(&Key::Named(NamedKey::ArrowRight), None, false, false, &no_paste);
    }
    assert!(input.insert_single_line(" inserted "));
    assert_eq!(input.as_str(), "hello inserted world");
    assert_eq!(&input.as_str()[..input.cursor()], "hello inserted ");

    // Newlines, tabs, and control characters normalize cleanly mid-string.
    assert!(input.insert_single_line("more\t\ntext\u{7}! "));
    assert_eq!(input.as_str(), "hello inserted more text! world");
    assert_eq!(&input.as_str()[..input.cursor()], "hello inserted more text! ");
}

#[test]
fn horizontal_scroll_keeps_caret_in_view_and_hit_test_handles_scrolled_utf8() {
    let mut engine = TextEngine::new();
    let look = Look::read(17.0);
    let scale = 1.0;
    let avail_w = 120.0;
    let long = "café — Edward Bernays Crystallizing Public Opinion 1923 résumé naïve propaganda";
    let mut input = TextInput::with_text(long);

    // Caret at end scrolls right so caret sits within [0, avail_w].
    input.sync_scroll(&mut engine, look, scale, avail_w);
    assert!(input.scroll_x() > 0.0, "overflowing text at end must scroll right");
    let end_w = engine.measure(long, look);
    let caret_vis = end_w - input.scroll_x();
    assert!(caret_vis >= -0.5 && caret_vis <= avail_w + 0.5, "caret visible: {caret_vis} in 0..={avail_w}");

    // Clicking inside the scrolled box lands on a valid UTF-8 boundary past the scrolled-off prefix.
    input.set_cursor_at_x(&mut engine, look, scale, 20.0, avail_w, 20.0 + 40.0);
    assert!(input.as_str().is_char_boundary(input.cursor()));
    assert!(input.cursor() > 10 && input.cursor() < long.len(), "scrolled click lands mid-string: {}", input.cursor());

    // Drag-selecting from left to right inside the box selects a non-empty valid UTF-8 slice.
    input.mouse_down(&mut engine, look, scale, 20.0, avail_w, 20.0 + 10.0);
    assert!(input.is_dragging());
    assert!(input.drag_to_x(&mut engine, look, scale, 20.0, avail_w, 20.0 + 90.0));
    assert!(input.selected_text().is_some_and(|s| !s.is_empty()));
    assert!(input.mouse_up());
    assert!(!input.is_dragging());

    // Moving Home scrolls back to 0.
    input.key(&Key::Named(NamedKey::Home), None, false, false, &no_paste);
    input.sync_scroll(&mut engine, look, scale, avail_w);
    assert_eq!(input.scroll_x(), 0.0, "Home scrolls back to 0");

    // Clicking at x=0 hits 0; clicking near the first char boundary hits a valid UTF-8 offset.
    assert_eq!(input.offset_at_x(&mut engine, look, scale, 0.0), 0);
    let cafe_w = engine.measure("café", look);
    assert_eq!(input.offset_at_x(&mut engine, look, scale, cafe_w), "café".len());
}
