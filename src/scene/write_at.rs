//! A double-click on a word in a thought's own text opens writing (Ctrl+E)
//! there, with that word selected (plan 9.3d, Dec 10 2026).
//!
//! Reading shows a cleaned-up text and writing the raw file, so the click
//! is mapped from one to the other. The notes' pieces after what's drawn
//! above the body (`notes_head`: the cut title, a review note) and before
//! the numbered sources are the body's blocks, in order, split as the
//! renderer splits them (`block_ranges` follows `delve_render::text`'s
//! `blocks_of`). In the clicked block, the word and how many times it was
//! drawn before the click; in the raw block, that same occurrence among
//! the words reading would show: outside link targets, fences, list
//! numbers, HTML tags and entities, with `_`s round a word dropped. A link
//! that shows the other page's title (`[id.md](id.md)`) stands for that
//! title's words, and selects the whole link. When the blocks don't line
//! up, the count runs over the whole body. When the word isn't found, or
//! is drawn and written a different number of times there, writing opens
//! at its paragraph's start, or at the top; never on another word. A press
//! on a link, or on notes drawn for another page, opens nothing. A
//! double-click in the empty notes below the thought's own text, off
//! anything drawn (above or below its sources), opens writing with the
//! cursor at the end of the text.

use std::ops::Range;
use std::time::Instant;

use super::*;

/// Where writing opens for a double-clicked word, as a byte range of the
/// raw body (empty: the cursor there, nothing selected).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Spot {
    /// The word itself.
    Word(Range<usize>),
    /// A whole link whose shown words aren't in the raw text.
    Link(Range<usize>),
    /// The start of the block the word was in.
    Paragraph(usize),
    /// The top of the text.
    Top,
}

impl Spot {
    pub(super) fn range(&self) -> Range<usize> {
        match self {
            Spot::Word(r) | Spot::Link(r) => r.clone(),
            Spot::Paragraph(at) => *at..*at,
            Spot::Top => 0..0,
        }
    }
}

impl Scene {
    /// Called when a press in the reading pane has just selected: if it was
    /// a double-click on a word of a thought's own text, writing opens with
    /// that word selected, and the press is used up. True if it opened.
    pub(super) fn write_at_double_click(&mut self, lx: f32, ly: f32, now: Instant) -> bool {
        let doubled = self.notes.as_ref().is_some_and(|n| n.select.clicks() == 2 && n.select.has_selection());
        if !doubled || self.thought().kind != Kind::Thought {
            return false;
        }
        if self.write_below_text(lx, ly, now) {
            return true;
        }
        let Some(body) = self.body_pieces() else { return false };
        let (x0, top) = (self.body_column().0, self.text_top());
        let Some(notes) = self.notes.as_ref() else { return false };
        let Some((start, end)) = notes.select.ordered() else { return false };
        if start.block != end.block || start.line != end.line || !body.contains(&start.block) {
            return false;
        }
        let piece = &notes.pieces[start.block];
        // A file chip's clicks open its file, never writing.
        if piece.chip.is_some() {
            return false;
        }
        // On the piece itself (a press in a gap selects the nearest line).
        if !Rect::new(x0 + piece.x, top + piece.y, piece.shown.w, piece.shown.h).contains(lx, ly) {
            return false;
        }
        // A link's own clicks follow it; a web link or one to this page
        // leaves the page here, so its second press isn't a word's.
        let (px, py) = (lx - x0 - piece.x, ly - top - piece.y);
        if piece.links.iter().map(|(_, r, _)| r).chain(piece.urls.iter().map(|(_, r, _)| r)).any(|r| r.contains(px, py)) {
            return false;
        }
        let Some(line) = piece.lines.get(start.line) else { return false };
        if !line.text.get(start.byte..end.byte).is_some_and(|w| w.chars().any(char::is_alphanumeric)) {
            return false;
        }
        let at = piece.lines[..start.line].iter().map(|l| l.text.len() + l.after.len()).sum::<usize>() + start.byte;
        let clicked = at..at + (end.byte - start.byte);
        let shown: Vec<String> = notes.pieces[body.clone()].iter().map(|p| joined(&p.lines)).collect();
        let block = start.block - body.start;
        self.start_edit();
        let Some(raw) = self.edit.as_ref().map(|e| e.text()) else { return false };
        let range = spot(&self.graph, &raw, &shown, block, clicked).range();
        self.edit_with(|e, t| e.select_bytes(t, range));
        // The word stays where it was clicked (the raw text runs longer
        // than reading's, so the same scroll would put it elsewhere), kept
        // in view.
        let s = self.notes_scale();
        if let Some((_, y, line)) = self.edit.as_ref().and_then(|e| e.cursor_at()) {
            let base = self.text_top() + self.notes_scroll;
            self.notes_scroll = (y + line / 2.0) / s - (ly - base);
            self.scroll_notes(0.0);
            self.edit_follow();
        }
        self.hand_clicks_to_editor(lx, ly, now);
        true
    }

    /// Which of the notes' pieces are the thought's own text: after the head
    /// (`notes_head`), before "## Sources" and its list. None when the notes
    /// were drawn for another page (the press came before the next frame
    /// redrew them): those map nothing.
    pub(super) fn body_pieces(&mut self) -> Option<Range<usize>> {
        let cut = self.page_title_cut().unwrap_or_else(|| self.title_cut());
        let head = block_ranges(&self.notes_head(cut)).len();
        let sources = self.thought().sources.len();
        let notes = self.notes.as_ref()?;
        if notes.key.0 != self.thought().id {
            return None;
        }
        let tail = notes.sources.map(|first| first.saturating_sub(1)).unwrap_or_else(|| notes.pieces.len().saturating_sub(if sources > 0 { sources + 1 } else { 0 }));
        Some(head..tail.max(head))
    }

    /// A double-click in the empty notes below the thought's own text, off
    /// anything drawn (Dec 12 2026): writing opens with the cursor at the
    /// end of the text, as a text editor's does. Under the last paragraph
    /// and under the sources alike; on a source it only selects. True if it
    /// opened.
    fn write_below_text(&mut self, lx: f32, ly: f32, now: Instant) -> bool {
        let Some(body) = self.body_pieces() else { return false };
        let top = self.text_top();
        let Some(notes) = self.notes.as_ref() else { return false };
        let bottom = |pieces: &[NotePiece]| pieces.iter().map(|p| p.y + p.shown.h).fold(0.0, f32::max);
        let body_bottom = top + bottom(&notes.pieces[..body.end]);
        // The sources, from their heading to the last row as its hover
        // lights it (3 px past its text, `centre.rs`): numbers and the gaps
        // between rows are the source's, not empty space.
        let after = &notes.pieces[body.end.min(notes.pieces.len())..];
        let in_sources = after.first().is_some_and(|first| ly >= top + first.y && ly <= top + bottom(after) + 3.0);
        if ly <= body_bottom || in_sources {
            return false;
        }
        self.start_edit();
        let Some(raw) = self.edit.as_ref().map(|e| e.text()) else { return false };
        let end = raw.trim_end().len();
        self.edit_with(|e, t| e.select_bytes(t, end..end));
        self.edit_follow();
        self.hand_clicks_to_editor(lx, ly, now);
        true
    }

    /// The editor's clicks go on from the double-click that opened it: a
    /// third is its own, and the second's release is used up.
    fn hand_clicks_to_editor(&mut self, lx: f32, ly: f32, now: Instant) {
        let mouse = &mut self.edit_mouse;
        (mouse.last_click_at, mouse.last_click_pos, mouse.click_count) = (Some(now), (lx, ly), 2);
        (mouse.handoff, mouse.held) = (true, true);
    }

    /// `delve shot --edit-word WORD[:N]`: double-clicks the `n`th (from 0)
    /// drawn whole word `word` in the notes, as a mouse would.
    #[cfg(feature = "shot-harness")]
    pub fn shot_edit_word(&mut self, gpu: &Gpu, word: &str, n: usize, now: Instant) -> Result<(), String> {
        self.frame(gpu, now);
        self.page_frame(gpu, now);
        // Scrolled into view first, a third of the way down, as a reader would.
        self.on_notes_window(|scene| {
            let area = scene.notes_glass_below_props();
            if let Some((_, y)) = scene.word_point(word, n).map(|(x, y)| (x / scene.scale, y / scene.scale)) {
                if y < area.y + 24.0 || y > area.bottom() - 24.0 {
                    scene.scroll_notes(y - (area.y + area.h / 3.0));
                }
            }
        });
        self.frame(gpu, now);
        self.page_frame(gpu, now);
        let found = self.on_notes_window(|scene| {
            let (x, y) = scene.word_point(word, n)?;
            for at in [now, now + std::time::Duration::from_millis(120)] {
                let _ = scene.edit_mouse_down(x, y, at) || scene.text_mouse_down(x, y, at);
                let _ = scene.edit_mouse_up() || scene.text_mouse_up();
            }
            Some(())
        });
        found.ok_or(format!("--edit-word: \"{word}\" #{n} isn't drawn in the notes"))?;
        if self.edit.is_none() {
            return Err(format!("--edit-word: a double-click on \"{word}\" didn't open writing (only a thought's own text does)"));
        }
        Ok(())
    }

    /// Where the `n`th (from 0) drawn whole word `word` is in the notes, in
    /// physical pixels of the window they're in: its first letter, on the
    /// middle of its line.
    #[cfg(any(test, feature = "shot-harness"))]
    pub(super) fn word_point(&self, word: &str, n: usize) -> Option<(f32, f32)> {
        let notes = self.notes.as_ref()?;
        let (x0, top, s) = (self.body_column().0, self.text_top(), self.scale);
        let lines = notes.pieces.iter().flat_map(|p| p.lines.iter().map(move |l| (p, l)));
        let mut hits = lines.flat_map(|(p, l)| words(&l.text).into_iter().filter(|(w, _)| w == word).map(move |(_, r)| (p, l, r.start)));
        let (p, line, at) = hits.nth(n)?;
        let g = line.glyphs.iter().find(|g| g.start >= at)?;
        let x = x0 + p.x + g.x + g.w.min(4.0) / 2.0 + 0.5;
        let y = top + p.y + line.top + line.height / 2.0;
        Some((x * s, y * s))
    }
}

/// A piece's lines as one text, joined as a copy joins them.
fn joined(lines: &[crate::text::TextLine]) -> String {
    lines.iter().enumerate().map(|(i, l)| if i + 1 < lines.len() { format!("{}{}", l.text, l.after) } else { l.text.clone() }).collect()
}

/// Where a double-click on `shown[block][clicked]` opens in `raw`: `shown`
/// is the body's drawn blocks' text, `raw` the body as writing has it.
pub(super) fn spot(graph: &Graph, raw: &str, shown: &[String], block: usize, clicked: Range<usize>) -> Spot {
    let Some(text) = shown.get(block) else { return Spot::Top };
    let Some(word) = text.get(clicked.clone()).map(normal) else { return Spot::Top };
    let before = |t: &str, upto: usize| words(t).into_iter().filter(|(w, r)| *w == word && r.end <= upto).count();
    let blocks = block_ranges(raw);
    let lined_up = blocks.len() == shown.len();
    let (within, nth, drawn) = if lined_up {
        (blocks[block].clone(), before(text, clicked.start), before(text, text.len()))
    } else {
        let all = |upto: usize| shown[..upto].iter().map(|t| before(t, t.len())).sum::<usize>();
        (0..raw.len(), all(block) + before(text, clicked.start), all(shown.len()))
    };
    let written: Vec<RawWord> = raw_words(graph, raw, within).into_iter().filter(|w| w.word == word).collect();
    // Only when the word is drawn and written the same number of times is
    // the nth one the same word (review of 9.3d: `<it?>` is drawn but read
    // here as a tag, so a count would land on the next `it`).
    let counted = if written.len() == drawn { written } else { Vec::new() };
    match counted.into_iter().nth(nth) {
        Some(RawWord { at, link: true, .. }) => Spot::Link(at),
        Some(RawWord { at, .. }) => Spot::Word(at),
        None if lined_up => Spot::Paragraph(blocks[block].start),
        None => Spot::Top,
    }
}

/// A word as compared: `’` read as `'`.
fn normal(word: &str) -> String {
    word.replace('’', "'")
}

/// A letter of a word, as a double-click in reading and writing reads one
/// (`text_select::char_class`).
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\'' || c == '’'
}

/// The words of `text`, compared form and byte range, with `_`s at either
/// end dropped (`_word_` is italic).
fn words(text: &str) -> Vec<(String, Range<usize>)> {
    let mut out = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        match (start, is_word(c)) {
            (None, true) => start = Some(at),
            (Some(from), false) => {
                start = None;
                let run = &text[from..at];
                let lead = run.len() - run.trim_start_matches('_').len();
                let core = run.trim_matches('_');
                if !core.is_empty() {
                    out.push((normal(core), from + lead..from + lead + core.len()));
                }
            }
            _ => {}
        }
    }
    out
}

/// One word reading would draw from the raw text: as compared, where it is
/// (or the whole link it stands for).
struct RawWord {
    word: String,
    at: Range<usize>,
    link: bool,
}

/// The words reading draws from `raw[within]`, in order.
fn raw_words(graph: &Graph, raw: &str, within: Range<usize>) -> Vec<RawWord> {
    let mut hidden = vec![false; raw.len()];
    let mut hide = |r: Range<usize>| hidden[r.start.min(raw.len())..r.end.min(raw.len())].iter_mut().for_each(|h| *h = true);
    // Links that show the other page's title, which isn't in the raw text.
    let mentions = wiki::mentions(raw);
    let titled: Vec<(Range<usize>, String)> = wiki::page_links(raw)
        .into_iter()
        .filter(|p| !mentions.iter().any(|m| m.range.start < p.range.end && p.range.start < m.range.end))
        .filter_map(|p| {
            let (words, _) = wiki::page_link_words(graph, &p);
            (words != p.text).then_some((p.range, words))
        })
        .collect();
    let mut offset = 0;
    let mut fenced = false;
    for line in raw.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let fence = line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~");
        if fence {
            fenced = !fenced;
            hide(start..offset);
            continue;
        }
        if fenced {
            continue;
        }
        // A numbered item's number is drawn as its marker, apart.
        let lead = line.len() - line.trim_start().len();
        let digits = line[lead..].chars().take_while(char::is_ascii_digit).count();
        if digits > 0 && line[lead + digits..].starts_with(". ") {
            hide(start..start + lead + digits + 1);
        }
        for r in hidden_in_line(line) {
            hide(start + r.start..start + r.end);
        }
    }
    let mut out = Vec::new();
    let mut at = within.start;
    while at < within.end.min(raw.len()) {
        if let Some((link, title)) = titled.iter().find(|(r, _)| r.start == at) {
            out.extend(words(title).into_iter().map(|(word, _)| RawWord { word, at: link.clone(), link: true }));
            at = link.end;
            continue;
        }
        // A run of shown text up to the next hidden byte or titled link.
        let mut end = at;
        while end < within.end.min(raw.len()) && !hidden[end] && !titled.iter().any(|(r, _)| r.start == end) {
            end += 1;
        }
        if end == at {
            at += 1;
            continue;
        }
        let end = (end..=raw.len()).find(|e| raw.is_char_boundary(*e)).unwrap_or(raw.len());
        let at0 = (0..=at).rev().find(|a| raw.is_char_boundary(*a)).unwrap_or(0);
        out.extend(words(&raw[at0..end]).into_iter().map(|(word, r)| RawWord { word, at: at0 + r.start..at0 + r.end, link: false }));
        at = end;
    }
    out
}

/// What reading doesn't draw on one line outside code fences, by byte
/// range: a link's `(target)`, HTML tags, and entities (`&amp;`); not
/// inside `inline code`, which is drawn as written.
fn hidden_in_line(line: &str) -> Vec<Range<usize>> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut code = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'`' => code = !code,
            b']' if !code && bytes.get(i + 1) == Some(&b'(') => {
                if let Some(close) = line[i + 1..].find(')') {
                    out.push(i + 1..i + 2 + close);
                    i += 2 + close;
                    continue;
                }
            }
            b'<' if !code && bytes.get(i + 1).is_some_and(|b| b.is_ascii_alphabetic() || *b == b'/' || *b == b'!') => {
                if let Some(close) = line[i..].find('>') {
                    if !line[i..i + close].contains(':') {
                        out.push(i..i + close + 1);
                        i += close + 1;
                        continue;
                    }
                }
            }
            b'&' if !code => {
                let name = line[i + 1..].bytes().take_while(|b| b.is_ascii_alphanumeric() || *b == b'#').count();
                if name > 0 && bytes.get(i + 1 + name) == Some(&b';') {
                    out.push(i..i + name + 2);
                    i += name + 2;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

// How the raw text splits into the drawn pieces' blocks.
#[path = "write_at_blocks.rs"]
mod blocks;
pub(super) use blocks::block_ranges;

#[cfg(test)]
#[path = "write_at_map_tests.rs"]
mod tests;
