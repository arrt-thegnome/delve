use cosmic_text::Color;

use super::*;
use crate::theme::{Rgb, Theme};

fn editor(engine: &mut TextEngine, text: &str) -> BodyEdit {
    BodyEdit::new(engine, "x", "", text, 15.5, 600.0)
}

#[test]
fn typing_moving_and_deleting() {
    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "First line.\nSecond\n\n");
    assert!(!e.changed(), "trailing blank lines don't count");
    e.insert(&mut engine, " more");
    assert_eq!(e.text(), "First line.\nSecond more");
    e.enter(&mut engine);
    e.insert(&mut engine, "Third\r\nfourth\u{7}");
    assert_eq!(e.text(), "First line.\nSecond more\nThird\nfourth");
    e.backspace(&mut engine, true);
    assert_eq!(e.text(), "First line.\nSecond more\nThird\n");
    e.motion(&mut engine, Motion::BufferStart, false);
    e.motion(&mut engine, Motion::RightWord, true);
    assert_eq!(e.selected().as_deref(), Some("First"));
    e.insert(&mut engine, "One");
    assert_eq!(e.text(), "One line.\nSecond more\nThird\n");
    e.motion(&mut engine, Motion::End, false);
    e.delete(&mut engine, false);
    assert_eq!(e.text(), "One line.Second more\nThird\n", "Delete at a line's end joins the next");
    e.motion(&mut engine, Motion::Home, false);
    e.delete(&mut engine, true);
    assert!(e.text().starts_with(" line."), "{}", e.text());
    e.select_all(&mut engine);
    e.delete_selection(&mut engine);
    assert_eq!(e.text(), "");
    assert!(e.changed());
}

#[test]
fn the_pick_list_follows_double_brackets() {
    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "See ");
    assert_eq!(e.pick_query(), None);
    e.insert(&mut engine, "[[");
    assert_eq!(e.pick_query().as_deref(), Some(""));
    e.insert(&mut engine, "mac");
    assert_eq!(e.pick_query().as_deref(), Some("mac"));
    e.pick_choose(&mut engine, "Macy conferences");
    assert_eq!(e.text(), "See [[Macy conferences]]");
    assert_eq!(e.pick_query(), None, "closed once it's written");

    // Esc leaves the typed text and closes the list for that `[[`.
    e.insert(&mut engine, " and [[wie");
    e.pick_dismiss();
    assert_eq!(e.pick_query(), None);
    e.insert(&mut engine, "ner");
    assert_eq!(e.pick_query(), None, "still put away");
    assert!(e.text().ends_with("and [[wiener"));
    e.insert(&mut engine, " [[");
    assert_eq!(e.pick_query().as_deref(), Some(""), "a new [[ opens it again");

    // Not in code, and not past a bracket or line.
    let mut e = editor(&mut engine, "`[[");
    assert_eq!(e.pick_query(), None);
    let mut f = editor(&mut engine, "```\n[[");
    assert_eq!(f.pick_query(), None);
    e.insert(&mut engine, "`");
    f.insert(&mut engine, "\n```\n[[a]");
    assert_eq!(f.pick_query(), None);
    // A `]]` typed already is taken along.
    let mut g = editor(&mut engine, "[[ma]]");
    g.motion(&mut engine, Motion::Left, false);
    g.motion(&mut engine, Motion::Left, false);
    assert_eq!(g.pick_query().as_deref(), Some("ma"));
    g.pick_choose(&mut engine, "Macy");
    assert_eq!(g.text(), "[[Macy]]");
}

#[test]
fn it_draws_text_and_a_caret() {
    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "Some words\nand more");
    let theme = Theme::default();
    let bitmap = e.draw(&mut engine, 600, 100, (0.0, 0.0), &theme);
    assert!(bitmap.data.chunks(4).any(|p| p[3] > 200));
    let (x, y, line) = e.cursor_at().unwrap();
    assert!(x > 10.0 && y > 0.0 && line > 15.0, "at the end of the second line: {x} {y} {line}");
    assert!(e.height() >= 2.0 * line);
    e.click(&mut engine, 1.0, 1.0);
    assert_eq!(e.cursor_at().unwrap().1, 0.0, "a click on the first line moves there");
}

#[test]
fn enter_continues_lists_and_blockquotes_and_strips_empty_markers() {
    let mut engine = TextEngine::new();
    for (initial, want) in [
        ("- item", "- item\n- "),
        ("* item", "* item\n* "),
        ("1. first", "1. first\n2. "),
        ("  2. nested", "  2. nested\n  3. "),
        ("> quote", "> quote\n> "),
        ("> > nested quote", "> > nested quote\n> > "),
    ] {
        let mut e = editor(&mut engine, initial);
        e.enter(&mut engine);
        assert_eq!(e.text(), want, "continuation for {initial:?}");
    }

    // Pressing Enter on an empty marker line strips the prefix cleanly instead of continuing.
    for (initial, want) in [
        ("top\n- ", "top\n"),
        ("top\n3. ", "top\n"),
        ("top\n> ", "top\n"),
        ("top\n  * ", "top\n"),
    ] {
        let mut e = editor(&mut engine, initial);
        e.enter(&mut engine);
        assert_eq!(e.text(), want, "strip empty marker for {initial:?}");
    }

    // Pressing Enter while the cursor is inside the leading prefix before content
    // inserts a plain newline without duplicating the marker.
    let mut inside_bullet = editor(&mut engine, "- item");
    inside_bullet.cursor_to(&mut engine, 0, 1);
    inside_bullet.enter(&mut engine);
    assert_eq!(inside_bullet.text(), "-\n item");

    let mut inside_ordered = editor(&mut engine, "  1. first");
    inside_ordered.cursor_to(&mut engine, 0, 2);
    inside_ordered.enter(&mut engine);
    assert_eq!(inside_ordered.text(), "  \n1. first");
}

#[test]
fn replace_and_apply_delta_handle_utf8_cursor_adjustment_and_errors() {
    let mut engine = TextEngine::new();
    let mut a = editor(&mut engine, "café — world");
    let mut b = editor(&mut engine, "café — world");
    b.cursor_to(&mut engine, 0, 12); // end of "café — world"
    assert_eq!(a.revision(), 0);

    // Insert, replace, and delete across multi-byte UTF-8 ("é" = 2B, "—" = 3B).
    let d1 = a.replace(&mut engine, 0..0, "hi ").unwrap();
    assert_eq!(d1, TextDelta { offset: 0, deleted_len: 0, inserted: "hi ".into() });
    assert_eq!(a.revision(), 1);
    let em_start = a.text().find('—').unwrap();
    let d2 = a.replace(&mut engine, em_start..(em_start + '—'.len_utf8()), "and").unwrap();
    assert_eq!(d2, TextDelta { offset: em_start, deleted_len: 3, inserted: "and".into() });
    let d3 = a.replace(&mut engine, 0..3, "").unwrap();
    assert_eq!(d3, TextDelta { offset: 0, deleted_len: 3, inserted: String::new() });
    assert_eq!(a.text(), "café and world");
    assert_eq!(a.revision(), 3);

    // Reject out-of-bounds, reversed, and mid-UTF-8-char ranges cleanly.
    let rev = a.revision();
    assert!(a.replace(&mut engine, 999..1000, "x").is_none());
    assert!(a.replace(&mut engine, std::ops::Range { start: 5, end: 2 }, "x").is_none());
    let e_pos = a.text().find('é').unwrap();
    assert!(a.replace(&mut engine, (e_pos + 1)..(e_pos + 2), "x").is_none());
    assert_eq!(a.revision(), rev);

    // Replay deltas onto `b`: matches text, adjusts cursor, does not push local undo.
    for d in [&d1, &d2, &d3] {
        assert!(b.apply_delta(&mut engine, d));
    }
    assert_eq!(b.text(), a.text());
    assert!(!b.undo(&mut engine), "remote deltas must not enter local undo stack");
    b.insert(&mut engine, "!");
    assert_eq!(b.text(), "café and world!", "local cursor stayed at end after remote edits");

    // Reject invalid remote deltas cleanly.
    assert!(!b.apply_delta(&mut engine, &TextDelta { offset: 999, deleted_len: 0, inserted: "x".into() }));
    assert!(!b.apply_delta(&mut engine, &TextDelta { offset: e_pos + 1, deleted_len: 1, inserted: "x".into() }));
}

#[test]
fn draw_remote_cursors_matches_empty_and_draws_caret_and_selection() {
    let mut engine = TextEngine::new();
    let theme = Theme::default();
    let mut e = editor(&mut engine, "Hello remote world");
    let plain = e.draw(&mut engine, 400, 60, (0.0, 0.0), &theme);
    assert!(e.remote_cursors.is_empty());
    let again = e.draw(&mut engine, 400, 60, (0.0, 0.0), &theme);
    assert_eq!(plain.data, again.data);

    e.remote_cursors.push(RemoteCursor {
        id: "peer-1".into(),
        byte_offset: 6,
        selection_end: Some(12),
        label: "Peer".into(),
        colour: theme.accent,
    });
    // Out-of-range offset must not panic.
    e.remote_cursors.push(RemoteCursor {
        id: "peer-oob".into(),
        byte_offset: 9999,
        selection_end: Some(12000),
        label: "OOB".into(),
        colour: theme.alarm,
    });
    let with_remote = e.draw(&mut engine, 400, 60, (0.0, 0.0), &theme);
    assert_ne!(plain.data, with_remote.data, "remote caret + selection should paint pixels");
}

#[test]
fn grouped_undo_and_redo_coalesce_words_and_round_trip_operations() {
    use std::time::{Duration, Instant};

    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "");
    let t0 = Instant::now();
    // Single word typed within 600ms coalesces into one undo step.
    for (i, ch) in ["h", "e", "l", "l", "o"].iter().enumerate() {
        let len = e.text().len();
        e.replace_at(&mut engine, len..len, ch, t0 + Duration::from_millis(i as u64 * 100)).unwrap();
    }
    // Space breaks the word boundary; pause > 600ms breaks again.
    let len = e.text().len();
    e.replace_at(&mut engine, len..len, " ", t0 + Duration::from_millis(500)).unwrap();
    let len = e.text().len();
    e.replace_at(&mut engine, len..len, "a", t0 + Duration::from_millis(550)).unwrap();
    let len = e.text().len();
    e.replace_at(&mut engine, len..len, "b", t0 + Duration::from_millis(1300)).unwrap();
    assert_eq!(e.text(), "hello ab");

    assert!(e.undo(&mut engine));
    assert_eq!(e.text(), "hello a", "pause > 600ms split 'b'");
    assert!(e.undo(&mut engine));
    assert_eq!(e.text(), "hello ", "space split 'a'");
    assert!(e.undo(&mut engine));
    assert_eq!(e.text(), "hello");
    assert!(e.undo(&mut engine));
    assert_eq!(e.text(), "", "whole word 'hello' undid in one step");
    assert!(!e.undo(&mut engine));

    assert!(e.redo(&mut engine));
    assert_eq!(e.text(), "hello");
    // New edit clears redo stack.
    e.insert(&mut engine, "!");
    assert!(!e.redo(&mut engine), "new edit clears redo stack");
    assert_eq!(e.text(), "hello!");

    // Round-trip backspace, delete, enter continuation, pick_choose, indent/outdent, multi-char IME/paste.
    let mut r = editor(&mut engine, "- item");
    r.enter(&mut engine);
    assert_eq!(r.text(), "- item\n- ");
    assert!(r.undo(&mut engine));
    assert_eq!(r.text(), "- item", "continuation undone in one step");
    assert!(r.redo(&mut engine));
    assert_eq!(r.text(), "- item\n- ");

    r.insert(&mut engine, "pasted phrase");
    assert_eq!(r.text(), "- item\n- pasted phrase");
    assert!(r.undo(&mut engine));
    assert_eq!(r.text(), "- item\n- ");
    assert!(r.redo(&mut engine));

    r.backspace(&mut engine, true);
    assert_eq!(r.text(), "- item\n- pasted ");
    assert!(r.undo(&mut engine));
    assert_eq!(r.text(), "- item\n- pasted phrase");

    r.cursor_to(&mut engine, 0, 2);
    r.delete(&mut engine, false);
    assert_eq!(r.text(), "- tem\n- pasted phrase");
    assert!(r.undo(&mut engine));
    assert_eq!(r.text(), "- item\n- pasted phrase");
    r.insert(&mut engine, "X");
    assert_eq!(r.text(), "- Xitem\n- pasted phrase", "cursor restored to col 2");
    assert!(r.undo(&mut engine));

    r.motion(&mut engine, Motion::BufferEnd, false);
    r.insert(&mut engine, " [[mac");
    r.pick_choose(&mut engine, "Macy");
    assert_eq!(r.text(), "- item\n- pasted phrase [[Macy]]");
    assert!(r.undo(&mut engine));
    assert_eq!(r.text(), "- item\n- pasted phrase [[mac");
    assert!(r.redo(&mut engine));
    assert_eq!(r.text(), "- item\n- pasted phrase [[Macy]]");
}

#[test]
fn indent_and_outdent_single_line_and_multiline_selection() {
    let mut engine = TextEngine::new();
    // Single list line at/before content vs mid-text.
    let mut e = editor(&mut engine, "- item");
    e.cursor_to(&mut engine, 0, 2);
    e.indent(&mut engine);
    assert_eq!(e.text(), "  - item");
    e.outdent(&mut engine);
    assert_eq!(e.text(), "- item");

    e.cursor_to(&mut engine, 0, 4);
    e.indent(&mut engine);
    assert_eq!(e.text(), "- it  em", "mid-text inserts two spaces");
    assert!(e.undo(&mut engine));
    assert_eq!(e.text(), "- item");

    // Multi-line selection indent/outdent (including leading tab) as one undo step.
    let mut m = editor(&mut engine, "alpha\n\tbeta\n gamma");
    m.select_all(&mut engine);
    m.indent(&mut engine);
    assert_eq!(m.text(), "  alpha\n  \tbeta\n   gamma");
    assert!(m.undo(&mut engine));
    assert_eq!(m.text(), "alpha\n\tbeta\n gamma");
    assert!(m.redo(&mut engine));
    assert_eq!(m.text(), "  alpha\n  \tbeta\n   gamma");

    // Outdent strips 2 spaces on each indented line, then 1 tab / 1 space on the next pass.
    m.outdent(&mut engine);
    assert_eq!(m.text(), "alpha\n\tbeta\n gamma");
    m.outdent(&mut engine);
    assert_eq!(m.text(), "alpha\nbeta\ngamma", "strips leading tab and single leading space");
    assert!(m.undo(&mut engine));
    assert_eq!(m.text(), "alpha\n\tbeta\n gamma");
}

#[test]
fn mouse_click_drag_double_click_and_triple_click_select_text() {
    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "alpha beta gamma\nsecond line here");
    e.cursor_to(&mut engine, 0, 7); // inside "beta"
    let (bx, by, lh) = e.cursor_at().unwrap();

    e.double_click(&mut engine, bx, by + lh * 0.5);
    assert_eq!(e.selected().as_deref(), Some("beta"));

    e.triple_click(&mut engine, bx, by + lh * 0.5);
    assert_eq!(e.selected().as_deref(), Some("alpha beta gamma"));

    e.cursor_to(&mut engine, 0, 0);
    let (sx, sy, _) = e.cursor_at().unwrap();
    e.cursor_to(&mut engine, 0, 10);
    let (ex, ey, _) = e.cursor_at().unwrap();
    e.click(&mut engine, sx, sy + lh * 0.5);
    e.drag(&mut engine, ex, ey + lh * 0.5);
    assert_eq!(e.selected().as_deref(), Some("alpha beta"));
}

#[test]
fn word_and_line_selection_survive_undo_and_apply_delta() {
    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "alpha beta gamma\nsecond line");

    // Double-click inside "beta" (col 7), backspace, then undo restores full "beta" selection.
    e.cursor_to(&mut engine, 0, 7);
    let (bx, by, lh) = e.cursor_at().unwrap();
    e.double_click(&mut engine, bx, by + lh * 0.5);
    assert_eq!(e.selected().as_deref(), Some("beta"));
    e.backspace(&mut engine, false);
    assert_eq!(e.text(), "alpha  gamma\nsecond line");
    assert!(e.undo(&mut engine));
    assert_eq!(e.text(), "alpha beta gamma\nsecond line");
    assert_eq!(e.selected().as_deref(), Some("beta"), "undo must restore full word selection");

    // Triple-click at col 0, backspace, then undo restores full line selection.
    e.cursor_to(&mut engine, 0, 0);
    let (lx, ly, _) = e.cursor_at().unwrap();
    e.triple_click(&mut engine, lx, ly + lh * 0.5);
    assert_eq!(e.selected().as_deref(), Some("alpha beta gamma"));
    e.backspace(&mut engine, false);
    assert_eq!(e.text(), "\nsecond line");
    assert!(e.undo(&mut engine));
    assert_eq!(e.text(), "alpha beta gamma\nsecond line");
    assert_eq!(e.selected().as_deref(), Some("alpha beta gamma"), "undo must restore full line selection");

    // Remote apply_delta while word selection is active preserves full selected word.
    e.double_click(&mut engine, bx, by + lh * 0.5);
    assert_eq!(e.selected().as_deref(), Some("beta"));
    assert!(e.apply_delta(&mut engine, &TextDelta { offset: 0, deleted_len: 0, inserted: ">> ".into() }));
    assert_eq!(e.text(), ">> alpha beta gamma\nsecond line");
    assert_eq!(e.selected().as_deref(), Some("beta"), "apply_delta must preserve full word selection");
}

#[test]
fn boundary_word_delete_and_backspace_do_not_leave_degenerate_selection() {
    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "hello world");
    // Cursor starts at BufferEnd: Ctrl+Delete is a no-op and must not break Ctrl+Backspace.
    e.delete(&mut engine, true);
    assert_eq!(e.text(), "hello world");
    e.backspace(&mut engine, true);
    assert_eq!(e.text(), "hello ", "Ctrl+Backspace after boundary Ctrl+Delete removes whole word");

    // Mirror at BufferStart: Ctrl+Backspace is a no-op and must not break Ctrl+Delete.
    let mut f = editor(&mut engine, "hello world");
    f.motion(&mut engine, Motion::BufferStart, false);
    f.backspace(&mut engine, true);
    assert_eq!(f.text(), "hello world");
    f.delete(&mut engine, true);
    assert_eq!(f.text(), " world", "Ctrl+Delete after boundary Ctrl+Backspace removes whole word");

    // Shift+Left then Shift+Right back to anchor leaves empty selection; Ctrl+Backspace still deletes word.
    let mut g = editor(&mut engine, "hello world");
    g.motion(&mut engine, Motion::Left, true);
    g.motion(&mut engine, Motion::Right, true);
    g.backspace(&mut engine, true);
    assert_eq!(g.text(), "hello ", "Ctrl+Backspace after empty Shift selection removes whole word");
}

#[test]
fn apply_delta_rebases_disjoint_undo_and_drops_overlapping_history() {
    let mut engine = TextEngine::new();

    // Disjoint remote insert before local edit: undo removes only the local edit cleanly.
    let mut e = editor(&mut engine, "world");
    e.insert(&mut engine, "!");
    assert_eq!(e.text(), "world!");
    assert!(e.apply_delta(&mut engine, &TextDelta { offset: 0, deleted_len: 0, inserted: "hello ".into() }));
    assert_eq!(e.text(), "hello world!");
    assert!(e.undo(&mut engine));
    assert_eq!(e.text(), "hello world", "rebased undo must remove local '!' without touching remote prefix");
    assert!(e.redo(&mut engine));
    assert_eq!(e.text(), "hello world!");

    // Multi-byte UTF-8 remote insert before local edit: undo must stay on char boundaries and remove '!'.
    let mut u = editor(&mut engine, "world");
    u.insert(&mut engine, "!");
    assert!(u.apply_delta(&mut engine, &TextDelta { offset: 0, deleted_len: 0, inserted: "——".into() }));
    assert_eq!(u.text(), "——world!");
    assert!(u.undo(&mut engine));
    assert_eq!(u.text(), "——world");

    // Overlapping remote edit invalidates conflicting local undo instead of corrupting text or returning true.
    let mut c = editor(&mut engine, "world");
    c.insert(&mut engine, "!");
    assert!(c.apply_delta(&mut engine, &TextDelta { offset: 4, deleted_len: 2, inserted: "D?".into() }));
    assert_eq!(c.text(), "worlD?");
    let rev_before = c.revision();
    assert!(!c.undo(&mut engine), "overlapping remote delta must drop conflicting local undo");
    assert_eq!(c.text(), "worlD?");
    assert_eq!(c.revision(), rev_before);
}

#[test]
fn apply_delta_deleting_at_zero_length_local_boundary_translates_remote_consistently() {
    let mut engine = TextEngine::new();

    // Undo boundary: remote delete starts at the exact offset of a pure local delete (op_len == 0).
    let mut u = editor(&mut engine, "abd");
    u.insert(&mut engine, "d"); // "abdd", group 0: insert "d" at 3
    u.cursor_to(&mut engine, 0, 1);
    u.motion(&mut engine, Motion::Right, true);
    u.motion(&mut engine, Motion::Right, true);
    assert_eq!(u.selected().as_deref(), Some("bd"));
    u.delete_selection(&mut engine); // "ad", group 1: delete "bd" at 1..3
    assert_eq!(u.text(), "ad");
    assert!(u.apply_delta(&mut engine, &TextDelta { offset: 1, deleted_len: 1, inserted: String::new() }));
    assert_eq!(u.text(), "a");
    assert!(u.undo(&mut engine), "group 1 stays valid and restores 'bd'");
    assert_eq!(u.text(), "abd");
    assert!(!u.undo(&mut engine), "group 0 was deleted by remote and must be dropped, not delete original 'd'");
    assert_eq!(u.text(), "abd");

    // Redo boundary: mirror trigger with pure local insert followed by delete, undone twice.
    let mut r = editor(&mut engine, "abc");
    r.cursor_to(&mut engine, 0, 1);
    r.insert(&mut engine, "b"); // "abbc", group 0: insert "b" at 1
    r.delete(&mut engine, false); // "abc", group 1: delete "b" at 2..3
    assert_eq!(r.text(), "abc");
    assert!(r.undo(&mut engine));
    assert_eq!(r.text(), "abbc");
    assert!(r.undo(&mut engine));
    assert_eq!(r.text(), "abc");
    assert!(r.apply_delta(&mut engine, &TextDelta { offset: 1, deleted_len: 1, inserted: String::new() }));
    assert_eq!(r.text(), "ac");
    assert!(r.redo(&mut engine), "group 0 stays valid and re-inserts 'b'");
    assert_eq!(r.text(), "abc");
    assert!(!r.redo(&mut engine), "group 1's target was deleted by remote and must be dropped");
    assert_eq!(r.text(), "abc");
}

#[test]
fn live_markdown_wikilinks_and_labels_style_spans_preserving_raw_text_and_offsets() {
    use cosmic_text::{Style, Weight};
    use crate::theme::{contrast, Palette};

    let mut engine = TextEngine::new();
    let sample = concat!(
        "# Heading\n",
        "Plain **bold** and *italic* and `code` here.\n",
        "```\n",
        "[[not a link]] DOCUMENTED\n",
        "```\n",
        "> quote line\n",
        "See [[Macy conferences]] — DOCUMENTED, DISPUTED, FALSE."
    );
    let mut e = editor(&mut engine, sample);

    for theme in [
        Theme::dark(),
        Theme::light(),
        crate::themes::built_in_obsidian(Palette::Dark),
        crate::themes::built_in_obsidian(Palette::Light),
    ] {
        let _ = e.draw(&mut engine, 640, 320, (0.0, 0.0), &theme);
        // Raw text and exact byte offsets remain untouched.
        assert_eq!(e.text(), sample);

        let rgb = |c: Rgb| Color::rgb(c[0], c[1], c[2]);
        let notes_name = engine.notes_name();
        let read_family = text::plain_attrs(&notes_name).family;

        e.editor.with_buffer(|buffer| {
            // Line 0: `# Heading` -> bold + fg_bright
            let h = buffer.lines[0].attrs_list().get_span(2);
            assert_eq!(h.weight, Weight::BOLD, "heading bold ({})", theme.name);
            assert_eq!(h.color_opt, Some(rgb(theme.fg_bright)), "heading fg_bright ({})", theme.name);

            // Line 1: `Plain **bold** and *italic* and `code` here.`
            let l1 = buffer.lines[1].text();
            let bold_idx = l1.find("bold").unwrap();
            let italic_idx = l1.find("italic").unwrap();
            let code_idx = l1.find("code").unwrap();
            let b = buffer.lines[1].attrs_list().get_span(bold_idx);
            assert_eq!(b.weight, Weight::BOLD, "bold weight ({})", theme.name);
            assert_eq!(b.color_opt, Some(rgb(theme.fg_bright)), "bold fg_bright ({})", theme.name);
            let it = buffer.lines[1].attrs_list().get_span(italic_idx);
            assert_eq!(it.style, Style::Italic, "italic style ({})", theme.name);
            let cd = buffer.lines[1].attrs_list().get_span(code_idx);
            assert_ne!(cd.family, read_family, "inline code uses monospace data face ({})", theme.name);

            // Line 3: inside fenced block `[[not a link]] DOCUMENTED` -> monospace, no wikilink/label colour
            let l3 = buffer.lines[3].text();
            let not_link = buffer.lines[3].attrs_list().get_span(l3.find("not a link").unwrap());
            assert_ne!(not_link.family, read_family, "fenced code uses monospace data face ({})", theme.name);
            assert_ne!(not_link.color_opt, Some(rgb(theme.accent_bright)), "fenced code suppresses wikilink");
            let not_doc = buffer.lines[3].attrs_list().get_span(l3.find("DOCUMENTED").unwrap());
            assert_ne!(not_doc.family, read_family, "fenced label uses monospace data face");
            assert_ne!(not_doc.color_opt, Some(rgb(theme.documented)), "fenced code suppresses label colour");

            // Line 5: `> quote line` -> italic
            let q = buffer.lines[5].attrs_list().get_span(2);
            assert_eq!(q.style, Style::Italic, "blockquote italic ({})", theme.name);

            // Line 6: `See [[Macy conferences]] — DOCUMENTED, DISPUTED, FALSE.`
            let l6 = buffer.lines[6].text();
            let link = buffer.lines[6].attrs_list().get_span(l6.find("Macy").unwrap());
            assert_eq!(link.color_opt, Some(rgb(theme.accent_bright)), "wikilink accent_bright ({})", theme.name);
            let doc = buffer.lines[6].attrs_list().get_span(l6.find("DOCUMENTED").unwrap());
            assert_eq!(doc.color_opt, Some(rgb(theme.documented)), "DOCUMENTED colour ({})", theme.name);
            let disp = buffer.lines[6].attrs_list().get_span(l6.find("DISPUTED").unwrap());
            assert_eq!(disp.color_opt, Some(rgb(theme.disputed)), "DISPUTED colour ({})", theme.name);
            let fal = buffer.lines[6].attrs_list().get_span(l6.find("FALSE").unwrap());
            assert_eq!(fal.color_opt, Some(rgb(theme.false_)), "FALSE colour ({})", theme.name);

            // Every styled span colour meets WCAG 4.5:1 against theme.bg.
            for line in &buffer.lines {
                for (_, span) in line.attrs_list().spans_iter() {
                    if let Some(c) = span.color_opt {
                        let got = [c.r(), c.g(), c.b()];
                        assert!(
                            contrast(got, theme.bg) >= 4.5,
                            "colour {got:?} on bg {:?} in {} ({:?}) has contrast {:.2} < 4.5",
                            theme.bg,
                            theme.name,
                            theme.palette,
                            contrast(got, theme.bg)
                        );
                    }
                }
            }
        });
    }
}

#[test]
fn code_fence_and_inline_backticks_suppress_wikilinks_and_labels_and_restyle_live() {
    let mut engine = TextEngine::new();
    let theme = Theme::dark();
    let rgb = |c: Rgb| Color::rgb(c[0], c[1], c[2]);

    // Inline backticks suppress wikilink and label styling; completing a wikilink live styles it immediately.
    let mut e = editor(&mut engine, "`[[inside]] FALSE` and [[Macy");
    let _ = e.draw(&mut engine, 600, 120, (0.0, 0.0), &theme);
    e.editor.with_buffer(|buffer| {
        let l0 = buffer.lines[0].text();
        let inside = buffer.lines[0].attrs_list().get_span(l0.find("inside").unwrap());
        assert_ne!(inside.color_opt, Some(rgb(theme.accent_bright)), "inline code suppresses wikilink");
        let fal = buffer.lines[0].attrs_list().get_span(l0.find("FALSE").unwrap());
        assert_ne!(fal.color_opt, Some(rgb(theme.false_)), "inline code suppresses label");
        let open_link = buffer.lines[0].attrs_list().get_span(l0.find("Macy").unwrap());
        assert_ne!(open_link.color_opt, Some(rgb(theme.accent_bright)), "unclosed [[ not styled yet");
    });

    // Completing `]]` styles `[[Macy]]` live on the very next draw.
    e.insert(&mut engine, "]]");
    let _ = e.draw(&mut engine, 600, 120, (0.0, 0.0), &theme);
    e.editor.with_buffer(|buffer| {
        let l0 = buffer.lines[0].text();
        let closed_link = buffer.lines[0].attrs_list().get_span(l0.find("Macy").unwrap());
        assert_eq!(closed_link.color_opt, Some(rgb(theme.accent_bright)), "completed [[Macy]] styled live");
    });

    // Unclosed fence suppresses styling on following lines; closing the fence re-styles them live.
    let mut f = editor(&mut engine, "```\ncode\n[[Macy]] DOCUMENTED");
    let _ = f.draw(&mut engine, 600, 160, (0.0, 0.0), &theme);
    f.editor.with_buffer(|buffer| {
        let l2 = buffer.lines[2].text();
        assert_ne!(buffer.lines[2].attrs_list().get_span(l2.find("Macy").unwrap()).color_opt, Some(rgb(theme.accent_bright)));
        assert_ne!(buffer.lines[2].attrs_list().get_span(l2.find("DOCUMENTED").unwrap()).color_opt, Some(rgb(theme.documented)));
    });
    // Insert a closing fence between line 1 and line 2.
    f.cursor_to(&mut engine, 1, 4);
    f.insert(&mut engine, "\n```");
    let _ = f.draw(&mut engine, 600, 160, (0.0, 0.0), &theme);
    f.editor.with_buffer(|buffer| {
        let l3 = buffer.lines[3].text();
        assert_eq!(buffer.lines[3].attrs_list().get_span(l3.find("Macy").unwrap()).color_opt, Some(rgb(theme.accent_bright)));
        assert_eq!(buffer.lines[3].attrs_list().get_span(l3.find("DOCUMENTED").unwrap()).color_opt, Some(rgb(theme.documented)));
    });
}

#[test]
fn text_engine_exposes_data_name_for_code_spans() {
    let mut engine = TextEngine::new();
    let data_name = engine.data_name();
    assert!(!data_name.is_empty());
    let data_family = text::plain_attrs(&data_name).family;
    let mut e = editor(&mut engine, "Text `inline` end\n```\nfenced\n```");
    let _ = e.draw(&mut engine, 600, 160, (0.0, 0.0), &Theme::dark());
    e.editor.with_buffer(|buffer| {
        let l0 = buffer.lines[0].text();
        assert_eq!(buffer.lines[0].attrs_list().get_span(l0.find("inline").unwrap()).family, data_family);
        assert_eq!(buffer.lines[2].attrs_list().get_span(0).family, data_family);
    });
}

#[test]
fn find_matches_case_insensitive_wraps_next_prev_prefills_and_draws_highlights() {
    let mut engine = TextEngine::new();
    // Includes multi-byte UTF-8 ('é', '—', 'İ') to ensure char-safe byte offsets.
    let mut e = editor(&mut engine, "Café Macy — one\nsecond MACY line\nthird macy İ end");
    e.cursor_to(&mut engine, 0, 0);

    // Prefill opens find bar and jumps to first match.
    e.find_open(&mut engine, Some("macy"));
    assert!(e.is_find_open());
    assert_eq!(e.find_query(), "macy");
    assert_eq!(e.find_matches(), (Some(0), 3));
    let (_, y0, _) = e.cursor_at().unwrap();

    // Next advances across lines and wraps around.
    assert!(e.find_next(&mut engine));
    assert_eq!(e.find_matches(), (Some(1), 3));
    let (_, y1, _) = e.cursor_at().unwrap();
    assert!(y1 > y0);

    assert!(e.find_next(&mut engine));
    assert_eq!(e.find_matches(), (Some(2), 3));
    let (_, y2, _) = e.cursor_at().unwrap();
    assert!(y2 > y1);

    assert!(e.find_next(&mut engine));
    assert_eq!(e.find_matches(), (Some(0), 3), "find_next wraps to match 0");
    assert_eq!(e.cursor_at().unwrap().1, y0);

    // Prev wraps backwards to last match.
    assert!(e.find_prev(&mut engine));
    assert_eq!(e.find_matches(), (Some(2), 3), "find_prev wraps to last match");
    assert_eq!(e.cursor_at().unwrap().1, y2);

    // UTF-8 case-insensitive match on accented characters.
    e.find_set_query(&mut engine, "CAFÉ");
    assert_eq!(e.find_matches(), (Some(0), 1));
    assert_eq!(e.cursor_at().unwrap().1, y0);

    // Drawing with find open renders visible match highlight pixels distinct from find closed.
    let theme = Theme::dark();
    let with_find = e.draw(&mut engine, 600, 160, (0.0, 0.0), &theme);
    e.find_close();
    assert!(!e.is_find_open());
    let without_find = e.draw(&mut engine, 600, 160, (0.0, 0.0), &theme);
    assert_ne!(with_find.data, without_find.data, "open find bar must render visible match highlights");

    // Non-matching query returns (None, 0) and find_next/find_prev return false cleanly.
    e.find_open(&mut engine, Some("zzz-missing"));
    assert_eq!(e.find_matches(), (None, 0));
    assert!(!e.find_next(&mut engine));
    assert!(!e.find_prev(&mut engine));
}

#[test]
fn find_stays_synced_across_body_edits_and_undo_without_stale_offsets() {
    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "alpha beta\nalpha gamma");
    e.find_open(&mut engine, Some("alpha"));
    assert_eq!(e.find_matches(), (Some(0), 2));

    // Close find, edit body removing one match, reopen find -> synced cleanly.
    e.find_close();
    e.cursor_to(&mut engine, 0, 0);
    for _ in 0..5 {
        e.delete(&mut engine, false);
    }
    e.find_open(&mut engine, None);
    assert_eq!(e.find_matches(), (Some(0), 1));
    let _ = e.draw(&mut engine, 600, 120, (0.0, 0.0), &Theme::dark());

    // Undo while find is open restores the deleted word and re-syncs matches without panic.
    while e.undo(&mut engine) {}
    assert_eq!(e.find_matches().1, 2);
    assert!(e.find_next(&mut engine));
    let _ = e.draw(&mut engine, 600, 120, (0.0, 0.0), &Theme::dark());
}

#[test]
fn draw_caches_bitmap_and_invalidates_on_every_state_change() {
    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "First line with Macy\nSecond line with Macy");
    let dark = Theme::dark();
    let light = Theme::light();

    // First draw is a cache miss; identical second draw hits cache.
    let b1 = e.draw(&mut engine, 600, 160, (0.0, 0.0), &dark);
    assert_eq!(e.cache_hits(), 0);
    let b2 = e.draw(&mut engine, 600, 160, (0.0, 0.0), &dark);
    assert_eq!(e.cache_hits(), 1);
    assert_eq!(b1.data, b2.data);

    let expect_miss = |edit: &mut BodyEdit, eng: &mut TextEngine, w: u32, h: u32, at: (f32, f32), theme: &Theme, why: &str| {
        let hits = edit.cache_hits();
        let _ = edit.draw(eng, w, h, at, theme);
        assert_eq!(edit.cache_hits(), hits, "cache must invalidate on {why}");
        let _ = edit.draw(eng, w, h, at, theme);
        assert_eq!(edit.cache_hits(), hits + 1, "repeat draw after {why} must hit cache");
    };

    // 1. Text / revision change.
    e.insert(&mut engine, "!");
    expect_miss(&mut e, &mut engine, 600, 160, (0.0, 0.0), &dark, "text edit");

    // 2. Cursor movement.
    e.cursor_to(&mut engine, 0, 0);
    expect_miss(&mut e, &mut engine, 600, 160, (0.0, 0.0), &dark, "cursor move");

    // 3. Selection change.
    e.motion(&mut engine, Motion::RightWord, true);
    expect_miss(&mut e, &mut engine, 600, 160, (0.0, 0.0), &dark, "selection");

    // 4. Remote cursors change.
    e.remote_cursors.push(RemoteCursor {
        id: "peer".into(),
        byte_offset: 6,
        selection_end: Some(10),
        label: "Peer".into(),
        colour: dark.accent_bright,
    });
    expect_miss(&mut e, &mut engine, 600, 160, (0.0, 0.0), &dark, "remote_cursors");

    // 5. Find open / query / active match change.
    e.find_open(&mut engine, Some("macy"));
    expect_miss(&mut e, &mut engine, 600, 160, (0.0, 0.0), &dark, "find open");
    assert!(e.find_next(&mut engine));
    expect_miss(&mut e, &mut engine, 600, 160, (0.0, 0.0), &dark, "find active match");

    // 6. Scroll offset `at` change.
    expect_miss(&mut e, &mut engine, 600, 160, (0.0, -12.0), &dark, "scroll offset");

    // 7. Viewport `(w, h)` change.
    expect_miss(&mut e, &mut engine, 640, 160, (0.0, -12.0), &dark, "viewport size");

    // 8. Theme change.
    expect_miss(&mut e, &mut engine, 640, 160, (0.0, -12.0), &light, "theme change");

    // 9. Layout fit size change.
    e.fit(&mut engine, 20.0, 500.0);
    expect_miss(&mut e, &mut engine, 640, 160, (0.0, -12.0), &light, "layout fit");
}

#[test]
fn find_open_with_selection_lands_on_selected_occurrence_not_next() {
    let mut engine = TextEngine::new();
    let mut e = editor(&mut engine, "alpha beta\nsecond beta");
    // Select first "beta" left-to-right (cursor sits at end of selection, offset 10).
    e.cursor_to(&mut engine, 0, 6);
    e.motion(&mut engine, Motion::RightWord, true);
    assert_eq!(e.selected().as_deref(), Some("beta"));
    let sel = e.selected();
    e.find_open(&mut engine, sel.as_deref());
    assert_eq!(e.find_matches(), (Some(0), 2), "Ctrl+F on selected first occurrence must stay on match 0, not jump to match 1");
}

#[test]
fn draw_cache_invalidates_on_cursor_affinity_change_at_wrap_boundary() {
    let mut engine = TextEngine::new();
    let theme = Theme::dark();
    // Narrow width forces soft wrapping inside line 0.
    let mut e = BodyEdit::new(&mut engine, "x", "", "alpha beta gamma delta epsilon zeta", 15.5, 110.0);
    // Find the exact byte index where the second visual run starts on line 0.
    let wrap_index = e.editor.with_buffer(|buffer| {
        buffer
            .layout_runs()
            .nth(1)
            .and_then(|run| run.glyphs.first().map(|g| g.start))
            .expect("paragraph wraps onto a second visual line")
    });
    e.editor.set_selection(Selection::None);
    e.editor.set_cursor(cosmic_text::Cursor::new_with_affinity(0, wrap_index, cosmic_text::Affinity::Before));
    let _ = e.draw(&mut engine, 140, 120, (4.0, 0.0), &theme);
    assert_eq!(e.cache_hits(), 0);

    // Same (line, index), opposite Affinity -> must invalidate DrawKey cache (and repeat hits cache).
    e.editor.set_cursor(cosmic_text::Cursor::new_with_affinity(0, wrap_index, cosmic_text::Affinity::After));
    let _ = e.draw(&mut engine, 140, 120, (4.0, 0.0), &theme);
    assert_eq!(e.cache_hits(), 0, "changing Cursor::affinity at wrap boundary must miss draw cache");
    let _ = e.draw(&mut engine, 140, 120, (4.0, 0.0), &theme);
    assert_eq!(e.cache_hits(), 1, "identical Affinity::After draw must hit cache");
}

#[test]
fn bold_wrapping_wikilink_styles_both_bold_and_link_accent() {
    let mut engine = TextEngine::new();
    let theme = Theme::dark();
    let text = "**See [[Macy conferences]]**";
    let mut e = editor(&mut engine, text);
    let _ = e.draw(&mut engine, 600, 80, (0.0, 0.0), &theme);
    let see_off = text.find("See").unwrap();
    let link_off = text.find("Macy").unwrap();
    let (see_weight, link_color) = e.editor.with_buffer(|buffer| {
        let al = buffer.lines[0].attrs_list();
        (al.get_span(see_off).weight, al.get_span(link_off).color_opt)
    });
    assert_eq!(see_weight, cosmic_text::Weight::BOLD, "bold wrapper around wikilink must style 'See' bold");
    let want = Color::rgb(theme.accent_bright[0], theme.accent_bright[1], theme.accent_bright[2]);
    assert_eq!(link_color, Some(want), "wikilink inside bold must keep link accent colour");
}
