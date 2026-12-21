//! Shared mouse text selection, `Ctrl+C` copy, and clickable Markdown web URL
//! support for Reading Pane, Debrief, Navigator Chat, and the Page Window.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::NotePiece;
use crate::gpu::Quad;
use crate::plex::Rect;
use crate::text::{GlyphSpan, TextLine};
use crate::theme::Rgb;

/// Translucent selection fill alpha (matches `text_input::SELECTION_ALPHA`,
/// keeping contrast >= 4.5:1 on both dark and light palettes).
/// (The theme's, which the PDF highlight's checks lay under it.)
pub(super) const SELECTION_ALPHA: f32 = crate::theme::SELECTION_ALPHA;
/// (Shared with the PDF reader's selection, `pdf_pane/select.rs`.)
pub(super) const DRAG_THRESHOLD: f32 = 4.0;
pub(super) const MULTI_CLICK_WINDOW: Duration = Duration::from_millis(400);
pub(super) const MULTI_CLICK_DIST: f32 = 6.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LinkTarget {
    Page(String),
    DebriefFix { at: usize, id: String },
    Url(String),
    /// A file chip, by its name in `files/` (`file_chips.rs`).
    File(String),
    /// A PDF page citation link (`↗ p. LABEL`) appended to a source line.
    PdfCite(super::pdf_pane::PdfCite),
    /// A web link's `↗ web` or `↗ copy` at a source line's end (`source_links.rs`).
    SourceLink(super::source_links::SourceLink),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct TextPos {
    pub block: usize,
    pub line: usize,
    pub byte: usize,
}

#[derive(Debug, Clone)]
pub(super) struct TextBlock {
    pub x: f32,
    pub y: f32,
    pub lines: Vec<TextLine>,
    /// True when consecutive blocks belong to the same message (joined by `\n`).
    pub join_single: bool,
}

#[derive(Clone, Copy)]
pub(super) enum BlockSlice<'a> {
    Pieces(&'a [NotePiece]),
    Blocks(&'a [TextBlock]),
}

impl<'a> BlockSlice<'a> {
    pub(super) fn len(self) -> usize {
        match self {
            BlockSlice::Pieces(p) => p.len(),
            BlockSlice::Blocks(b) => b.len(),
        }
    }

    pub(super) fn is_empty(self) -> bool {
        self.len() == 0
    }

    pub(super) fn get(self, idx: usize) -> Option<(f32, f32, &'a [TextLine], bool)> {
        match self {
            BlockSlice::Pieces(p) => p.get(idx).map(|x| (x.x, x.y, x.lines.as_slice(), false)),
            BlockSlice::Blocks(b) => b.get(idx).map(|x| (x.x, x.y, x.lines.as_slice(), x.join_single)),
        }
    }
}

#[derive(Default, Debug, Clone)]
pub(super) struct TextSelection {
    anchor: Option<TextPos>,
    caret: Option<TextPos>,
    pressed: bool,
    dragged: bool,
    multi_selected: bool,
    press_pos: (f32, f32),
    last_click_at: Option<Instant>,
    last_click_pos: (f32, f32),
    click_count: u8,
}

#[derive(Default, Debug, Clone)]
pub(super) struct PaneSelection {
    pub(super) select: TextSelection,
    pub(super) origin: (f32, f32),
    pub(super) clip: Rect,
}

impl PaneSelection {
    pub(super) fn prep_pieces(&mut self, pieces: &[NotePiece], origin: (f32, f32), clip: Rect, scale: f32, colour: Rgb) -> Vec<Quad> {
        self.origin = origin;
        self.clip = clip;
        self.select.selection_quads(BlockSlice::Pieces(pieces), origin, clip, scale, colour)
    }

    pub(super) fn down_pieces(&mut self, pieces: &[NotePiece], lx: f32, ly: f32, now: Instant) -> bool {
        self.select.mouse_down(BlockSlice::Pieces(pieces), self.origin, self.clip, lx, ly, now)
    }

    pub(super) fn drag_pieces(&mut self, pieces: &[NotePiece], lx: f32, ly: f32) -> bool {
        self.select.is_pressed() && self.select.mouse_drag(BlockSlice::Pieces(pieces), self.origin, lx, ly)
    }
}

/// Builds a selectable `TextBlock` for plain-text lines (e.g. Chat user/note turns),
/// preserving hard line breaks (`true`) vs soft wraps (`false`) and caching glyph geometry.
#[allow(clippy::too_many_arguments)]
pub(super) fn plain_block(
    lines: &[(String, bool)],
    x: f32,
    y: f32,
    line_h: f32,
    scale: f32,
    size_key: u32,
    cache: &mut HashMap<(String, u32), TextLine>,
    mut shape: impl FnMut(&str) -> TextLine,
) -> Option<TextBlock> {
    let mut tlines = Vec::with_capacity(lines.len());
    for (li, (line, hard_break)) in lines.iter().enumerate() {
        let gkey = (line.clone(), size_key);
        let mut tl = if let Some(cached) = cache.get(&gkey) {
            cached.clone()
        } else {
            let built = scale_line(&shape(line), scale);
            if cache.len() > 600 {
                cache.clear();
            }
            cache.insert(gkey, built.clone());
            built
        };
        tl.top = li as f32 * line_h;
        tl.height = line_h;
        tl.after = if li + 1 < lines.len() {
            if *hard_break { "\n" } else { " " }
        } else {
            ""
        }
        .into();
        tlines.push(tl);
    }
    (!tlines.is_empty()).then_some(TextBlock { x, y, lines: tlines, join_single: false })
}

impl TextSelection {
    pub(super) fn ordered(&self) -> Option<(TextPos, TextPos)> {
        let (a, b) = (self.anchor?, self.caret?);
        (a != b).then(|| if a < b { (a, b) } else { (b, a) })
    }

    pub(super) fn has_selection(&self) -> bool {
        self.ordered().is_some()
    }

    pub(super) fn is_pressed(&self) -> bool {
        self.pressed
    }

    /// Which click of a run the last press was: 1, 2 (a word), 3 (a paragraph).
    pub(super) fn clicks(&self) -> u8 {
        self.click_count
    }

    /// Clears active selection while keeping multi-click timing intact.
    pub(super) fn clear(&mut self) -> bool {
        let had = self.has_selection() || self.pressed;
        self.anchor = None;
        self.caret = None;
        self.pressed = false;
        self.dragged = false;
        self.multi_selected = false;
        had
    }

    #[cfg(any(test, feature = "shot-harness"))]
    pub(super) fn select_range(&mut self, start: TextPos, end: TextPos) {
        self.anchor = Some(start);
        self.caret = Some(end);
        self.pressed = false;
        self.dragged = false;
        self.multi_selected = false;
    }

    pub(super) fn mouse_down(&mut self, blocks: BlockSlice<'_>, origin: (f32, f32), clip: Rect, lx: f32, ly: f32, now: Instant) -> bool {
        if !clip.contains(lx, ly) || blocks.is_empty() {
            return false;
        }
        let rapid = self.last_click_at.is_some_and(|at| now.saturating_duration_since(at) <= MULTI_CLICK_WINDOW);
        let close = (lx - self.last_click_pos.0).hypot(ly - self.last_click_pos.1) <= MULTI_CLICK_DIST;
        let count = if rapid && close { match self.click_count { 1 => 2, 2 => 3, _ => 1 } } else { 1 };
        self.last_click_at = Some(now);
        self.last_click_pos = (lx, ly);
        self.click_count = count;
        self.press_pos = (lx, ly);
        self.pressed = true;
        self.dragged = false;
        // A double-click takes the word of the letter under the pointer, not
        // of the nearest gap: on a word's last letter's right half, the gap
        // is the space after it.
        let Some(pos) = hit_pos(blocks, origin, lx, ly, count == 2) else {
            self.pressed = false;
            return false;
        };
        let (a, b, multi) = match count {
            1 => (pos, pos, false),
            2 => { let (ws, we) = word_bounds(blocks, pos); (ws, we, ws != we) }
            _ => { let (ps, pe) = paragraph_bounds(blocks, pos); (ps, pe, ps != pe) }
        };
        self.anchor = Some(a);
        self.caret = Some(b);
        self.multi_selected = multi;
        true
    }

    pub(super) fn mouse_drag(&mut self, blocks: BlockSlice<'_>, origin: (f32, f32), lx: f32, ly: f32) -> bool {
        if !self.pressed || blocks.is_empty() {
            return false;
        }
        if !self.dragged && (lx - self.press_pos.0).hypot(ly - self.press_pos.1) < DRAG_THRESHOLD {
            return false;
        }
        self.dragged = true;
        let Some(pos) = hit_pos(blocks, origin, lx, ly, false) else { return false };
        let changed = self.caret != Some(pos);
        self.caret = Some(pos);
        changed
    }

    /// Returns `true` only when a drag or double/triple-click selected text
    /// (suppressing fall-through `click`); plain clicks return `false`.
    pub(super) fn mouse_up(&mut self) -> bool {
        if !self.pressed {
            return false;
        }
        self.pressed = false;
        let consumed = self.dragged || self.multi_selected;
        self.dragged = false;
        self.multi_selected = false;
        if !consumed {
            self.anchor = None;
            self.caret = None;
        }
        consumed
    }

    pub(super) fn selected_text(&self, blocks: BlockSlice<'_>) -> Option<String> {
        let (start, end) = self.ordered()?;
        let mut out = String::new();
        for bi in start.block..=end.block {
            let Some((_, _, lines, join_single)) = blocks.get(bi) else { break };
            if bi > start.block && !out.is_empty() {
                let prev_single = blocks.get(bi - 1).is_some_and(|x| x.3);
                out.push_str(if prev_single || join_single { "\n" } else { "\n\n" });
            }
            if lines.is_empty() { continue; }
            let l0 = if bi == start.block { start.line.min(lines.len() - 1) } else { 0 };
            let l1 = if bi == end.block { end.line.min(lines.len() - 1) } else { lines.len() - 1 };
            for (offset, line) in lines[l0..=l1].iter().enumerate() {
                let li = l0 + offset;
                let b0 = if bi == start.block && li == start.line { clamp_boundary(&line.text, start.byte) } else { 0 };
                let b1 = if bi == end.block && li == end.line { clamp_boundary(&line.text, end.byte) } else { line.text.len() };
                if b1 > b0 { out.push_str(&line.text[b0..b1]); }
                if li < l1 { out.push_str(&line.after); }
            }
        }
        (!out.is_empty()).then_some(out)
    }

    pub(super) fn selection_quads(&self, blocks: BlockSlice<'_>, origin: (f32, f32), clip: Rect, scale: f32, colour: Rgb) -> Vec<Quad> {
        let Some((start, end)) = self.ordered() else { return Vec::new() };
        let mut quads = Vec::new();
        for bi in start.block..=end.block {
            let Some((bx, by, lines, _)) = blocks.get(bi) else { break };
            if lines.is_empty() { continue; }
            let l0 = if bi == start.block { start.line.min(lines.len() - 1) } else { 0 };
            let l1 = if bi == end.block { end.line.min(lines.len() - 1) } else { lines.len() - 1 };
            for (offset, line) in lines[l0..=l1].iter().enumerate() {
                let li = l0 + offset;
                let b0 = if bi == start.block && li == start.line { clamp_boundary(&line.text, start.byte) } else { 0 };
                let b1 = if bi == end.block && li == end.line { clamp_boundary(&line.text, end.byte) } else { line.text.len() };
                if b1 <= b0 { continue; }
                let Some((x0, x1)) = line_x_span(line, b0, b1) else { continue };
                let raw = Rect::new(origin.0 + bx + x0, origin.1 + by + line.top, x1 - x0, line.height);
                if let Some(vis) = intersect(raw, clip) {
                    quads.push(Quad::solid(vis.x * scale, vis.y * scale, vis.w * scale, vis.h * scale, colour, SELECTION_ALPHA));
                }
            }
        }
        quads
    }
}

pub(super) fn scale_lines(lines: &[TextLine], scale: f32) -> Vec<TextLine> {
    lines.iter().map(|l| scale_line(l, scale)).collect()
}

pub(super) fn scale_line(line: &TextLine, scale: f32) -> TextLine {
    TextLine {
        top: line.top / scale,
        height: line.height / scale,
        text: line.text.clone(),
        glyphs: line.glyphs.iter().map(|g| GlyphSpan { x: g.x / scale, w: g.w / scale, start: g.start, end: g.end }).collect(),
        after: line.after.clone(),
    }
}

/// The text position at a point: the nearest gap between letters, or with
/// `letter`, the start of the letter under it.
fn hit_pos(blocks: BlockSlice<'_>, origin: (f32, f32), lx: f32, ly: f32, letter: bool) -> Option<TextPos> {
    let (sx, sy) = (lx - origin.0, ly - origin.1);
    let mut best: Option<(f32, usize, usize, f32)> = None;
    for bi in 0..blocks.len() {
        let Some((bx, by, lines, _)) = blocks.get(bi) else { continue };
        for (li, line) in lines.iter().enumerate() {
            let (top, bot) = (by + line.top, by + line.top + line.height);
            let dist = if sy < top { top - sy } else if sy > bot { sy - bot } else { 0.0 };
            if best.is_none_or(|(bd, ..)| dist < bd) {
                best = Some((dist, bi, li, bx));
                if dist == 0.0 { break; }
            }
        }
        if best.is_some_and(|(d, ..)| d == 0.0) { break; }
    }
    let (_, bi, li, bx) = best?;
    let (_, _, lines, _) = blocks.get(bi)?;
    let byte = line_hit_byte(lines.get(li)?, sx - bx, letter);
    Some(TextPos { block: bi, line: li, byte })
}

fn line_hit_byte(line: &TextLine, rx: f32, letter: bool) -> usize {
    if line.glyphs.is_empty() { return 0; }
    if rx <= line.glyphs[0].x { return clamp_boundary(&line.text, line.glyphs[0].start); }
    let half = if letter { 1.0 } else { 0.5 };
    for g in &line.glyphs {
        if rx < g.x + g.w * half { return clamp_boundary(&line.text, g.start); }
        if rx <= g.x + g.w { return clamp_boundary(&line.text, g.end); }
    }
    line.text.len()
}

fn line_x_span(line: &TextLine, b0: usize, b1: usize) -> Option<(f32, f32)> {
    let (mut x0, mut x1) = (f32::INFINITY, f32::NEG_INFINITY);
    for g in &line.glyphs {
        if g.end > b0 && g.start < b1 {
            x0 = x0.min(g.x);
            x1 = x1.max(g.x + g.w);
        }
    }
    (x0.is_finite() && x1 > x0).then_some((x0, x1))
}

fn word_bounds(blocks: BlockSlice<'_>, pos: TextPos) -> (TextPos, TextPos) {
    let Some((_, _, lines, _)) = blocks.get(pos.block) else { return (pos, pos) };
    let Some(line) = lines.get(pos.line) else { return (pos, pos) };
    let text = line.text.as_str();
    if text.is_empty() { return (pos, pos); }
    let mut idx = clamp_boundary(text, pos.byte);
    if idx >= text.len() { idx = prev_char_boundary(text, text.len()); }
    let ch = text[idx..].chars().next().unwrap_or(' ');
    let cls = char_class(ch);
    let mut start = idx;
    while start > 0 {
        let p = prev_char_boundary(text, start);
        if text[p..start].chars().next().is_some_and(|c| char_class(c) == cls) { start = p; } else { break; }
    }
    let mut end = idx + ch.len_utf8();
    while end < text.len() {
        let Some(c) = text[end..].chars().next() else { break };
        if char_class(c) == cls { end += c.len_utf8(); } else { break; }
    }
    (TextPos { byte: start, ..pos }, TextPos { byte: end, ..pos })
}

fn paragraph_bounds(blocks: BlockSlice<'_>, pos: TextPos) -> (TextPos, TextPos) {
    let Some((_, _, lines, _)) = blocks.get(pos.block) else { return (pos, pos) };
    if lines.is_empty() { return (pos, pos); }
    let last = lines.len() - 1;
    (TextPos { block: pos.block, line: 0, byte: 0 }, TextPos { block: pos.block, line: last, byte: lines[last].text.len() })
}

#[derive(PartialEq, Eq)]
enum CharClass { Word, Space, Punct }

fn char_class(c: char) -> CharClass {
    if c.is_alphanumeric() || c == '_' || c == '\'' || c == '’' { CharClass::Word }
    else if c.is_whitespace() { CharClass::Space }
    else { CharClass::Punct }
}

pub(super) fn clamp_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) { idx -= 1; }
    idx
}

fn prev_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.saturating_sub(1).min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) { idx -= 1; }
    idx
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let (x0, y0, x1, y1) = (a.x.max(b.x), a.y.max(b.y), a.right().min(b.right()), a.bottom().min(b.bottom()));
    (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

#[cfg(test)]
#[path = "text_select_tests.rs"]
mod tests;
