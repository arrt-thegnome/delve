use super::*;
use crate::text::TextEngine;
use crate::theme::{Palette, Theme};
use crate::themes;

fn blocks_from_md(md: &str, width: f32) -> Vec<TextBlock> {
    let mut engine = TextEngine::new();
    let theme = Theme::dark();
    let mut out = Vec::new();
    let mut y = 0.0;
    for p in engine.markdown(md, width, 15.5, &theme) {
        y += p.gap;
        let h = p.bitmap.h as f32;
        out.push(TextBlock { x: p.indent, y, lines: p.lines, join_single: false });
        y += h;
    }
    out
}

#[test]
fn drag_threshold_distinguishes_plain_clicks_from_drag_selection() {
    let blocks = blocks_from_md("Alpha beta gamma delta.", 500.0);
    let slice = BlockSlice::Blocks(&blocks);
    let clip = Rect::new(0.0, 0.0, 500.0, 200.0);
    let now = Instant::now();
    let mut sel = TextSelection::default();

    // Moving < 4 logical px is a click, NOT a drag -> mouse_up returns false and leaves no selection.
    assert!(sel.mouse_down(slice, (0.0, 0.0), clip, 10.0, 10.0, now));
    assert!(!sel.mouse_drag(slice, (0.0, 0.0), 12.0, 10.0));
    assert!(!sel.mouse_up());
    assert!(!sel.has_selection());

    // Moving >= 4 logical px becomes a drag -> mouse_up returns true and extracts exact text.
    assert!(sel.mouse_down(slice, (0.0, 0.0), clip, 0.0, 10.0, now + Duration::from_secs(1)));
    assert!(sel.mouse_drag(slice, (0.0, 0.0), 400.0, 10.0));
    assert!(sel.mouse_up());
    assert_eq!(sel.selected_text(slice).as_deref(), Some("Alpha beta gamma delta."));
}

#[test]
fn double_click_selects_word_and_triple_click_selects_paragraph() {
    let blocks = blocks_from_md("Café résumé naïve.\n\nSecond paragraph.", 500.0);
    let slice = BlockSlice::Blocks(&blocks);
    let clip = Rect::new(0.0, 0.0, 500.0, 200.0);
    let t0 = Instant::now();
    let mut sel = TextSelection::default();

    // Click 1 -> plain click.
    assert!(sel.mouse_down(slice, (0.0, 0.0), clip, 8.0, 10.0, t0));
    assert!(!sel.mouse_up());
    // Click 2 -> selects "Café".
    assert!(sel.mouse_down(slice, (0.0, 0.0), clip, 8.0, 10.0, t0 + Duration::from_millis(120)));
    assert!(sel.mouse_up());
    assert_eq!(sel.selected_text(slice).as_deref(), Some("Café"));
    // Click 3 -> selects entire paragraph "Café résumé naïve.".
    assert!(sel.mouse_down(slice, (0.0, 0.0), clip, 8.0, 10.0, t0 + Duration::from_millis(240)));
    assert!(sel.mouse_up());
    assert_eq!(sel.selected_text(slice).as_deref(), Some("Café résumé naïve."));
}

#[test]
fn multiline_and_multiblock_selection_extracts_clean_breaks_and_clips_quads() {
    let blocks = blocks_from_md("First paragraph wraps onto two lines here.\n\nSecond paragraph.", 160.0);
    assert!(blocks[0].lines.len() >= 2);
    let slice = BlockSlice::Blocks(&blocks);
    let clip = Rect::new(0.0, 0.0, 160.0, 50.0);
    let mut sel = TextSelection::default();
    let last_line = blocks[1].lines.len() - 1;
    sel.select_range(
        TextPos { block: 0, line: 0, byte: 0 },
        TextPos { block: 1, line: last_line, byte: blocks[1].lines[last_line].text.len() },
    );
    assert_eq!(
        sel.selected_text(slice).as_deref(),
        Some("First paragraph wraps onto two lines here.\n\nSecond paragraph.")
    );
    let quads = sel.selection_quads(slice, (0.0, 0.0), clip, 1.0, Theme::dark().selected);
    assert!(!quads.is_empty());
    for q in &quads {
        assert!(q.rect[0] >= clip.x - 0.1 && q.rect[0] + q.rect[2] <= clip.right() + 0.1);
        assert!(q.rect[1] >= clip.y - 0.1 && q.rect[1] + q.rect[3] <= clip.bottom() + 0.1);
    }
}

/// The notes' ink and a link on the selection's fill (`text_selected` at
/// its alpha) over the notes' glass (`screen`), blended in linear light as
/// the GPU draws it (9.3e: the old sRGB blend passed where the frame
/// missed). Every place's own ground: `selection_contrast_tests.rs`.
#[test]
fn selection_highlight_preserves_wcag_aa_contrast_on_every_builtin_theme() {
    let blended = super::super::rules_pane::blended_contrast;
    let reg = themes::Registry::built_in();
    let mut all = vec![Palette::Dark.theme(), Palette::Light.theme()];
    for name in ["obsidian-dark", "obsidian-light", "silicon-rig-dark", "silicon-rig-light"] {
        all.push(reg.get(name).expect("built-in theme").theme.clone().expect("theme parses"));
    }
    for t in all {
        for (what, ink) in [("notes", t.notes), ("link", t.link)] {
            let ratio = blended(ink, t.text_selected, SELECTION_ALPHA, t.screen);
            assert!(ratio >= 4.5, "theme {}: {what} on the selection over screen: {ratio:.2} < 4.5", t.name);
        }
    }
}
