//! Drawing the Files pane (`files_pane.rs`), built like HEALTH's Strays
//! (`health_draw.rs`): a head (FILES, the count and the size, ESC: CLOSE),
//! one line on what the folder is, the rows under UNLINKED and USED, MORE
//! BELOW over the list's foot while rows are cut, and the keys at the
//! foot. In the notes' place, or as a box over the map with no side panel.
//!
//! A row: the file's type mark (the chip's letter in a shape per type:
//! an image's box is wide, a video's wider and rounder, audio a circle, a
//! PDF and anything else the chip's box; dashed while nothing names it),
//! the name, a tag at the right (UNLINKED, or TYPE · SIZE), and a second
//! line (`kept.rs`: for an unlinked file its type and size, for a used one
//! its first page's title, "· +N" for more, for a web page's kept copy
//! "Copy of SITE/PATH"). A file with highlights alone is kept too, so it
//! lists with the used ones, its second line "N highlights · no page names
//! it" (10.2e-2b-2). The chosen row is lit as HEALTH's.

use super::super::file_chips::{kind_of, size_words};
use super::super::health_draw::clip_to;
use super::super::text_input::{InputHit, InputStyle};
use super::super::*;
use super::Row;

const LOOK_HEAD: Look = Look::data(13.0).bold();
const LOOK_SUB: Look = Look::data(13.0);
const LOOK_GROUP: Look = Look::data(13.0).bold();
pub(super) const LOOK_HINT: Look = Look::data(12.0);
/// A row's name is reading text: it grows with the reading size, and so
/// does the row (`grow`).
const LOOK_NAME: Look = Look::read(14.0).for_reading();
const LOOK_TAG: Look = Look::data(13.0);
const LOOK_UNLINKED: Look = Look::data(13.0).bold();
const LOOK_SECOND: Look = Look::data(13.0);
const LOOK_MARK: Look = Look::data(13.0).bold();
pub(super) const LOOK_FOOT: Look = Look::read(13.0);

/// F2's box: today's rename box's text (`find.rs`).
const LOOK_BOX: Look = Look::read(17.0);

/// A group's heading, and a row, at reading size 100% (logical px).
pub(super) const GROUP_H: f32 = 32.0;
pub(super) const ROW_H: f32 = 48.0;
/// The type mark's column, and the gap after it.
const MARK_W: f32 = 28.0;
const MARK_GAP: f32 = 10.0;
/// A marked row's edge (Space), left of the chosen row's.
const MARKED_W: f32 = 4.0;
/// The preview drops out where the rows would get fewer lines than this
/// under it (the brief's "about 4", with a heading and MORE BELOW taking
/// a line each: so 1440x700 keeps its rows, 1440x900 its preview), but for
/// a library with a kept copy (`files_share`).
pub(super) const PREVIEW_ROWS: f32 = 6.0;
pub(super) const MORE: &str = "MORE BELOW · WHEEL";

/// The type in a word, as the mock-up's tags: IMAGE, VIDEO, AUDIO, or the
/// extension for anything else (a PDF's is PDF).
pub(super) fn kind_words(letter: char, ext: String) -> String {
    match letter {
        'I' => "IMAGE".to_string(),
        'V' => "VIDEO".to_string(),
        'A' => "AUDIO".to_string(),
        _ => ext,
    }
}

/// What the pane says with nothing in `files/`.
pub const EMPTY: &str = "No files in files/ yet. Paste one while writing, or use delve files add.";
/// The line under the head.
pub const WHAT: &str = "Files in this library's files/ folder. Not in git: they sync apart.";

/// One part of the list, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    /// UNLINKED (true) or USED, with its count.
    Group(bool, usize),
    Row(usize),
    Empty,
}

impl Scene {
    /// The pane in the notes' place.
    pub(in crate::scene) fn files_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let r = self.layout.notes;
        let mut quads = self.look().pane(&self.ctx(), r);
        self.note_links.clear();
        self.source_rows.clear();
        quads.extend(self.files_page(gpu, r));
        quads
    }

    /// The pane as a box over the map, in a window with no side panel.
    pub(in crate::scene) fn files_box_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        if self.files_pane.is_none() || self.layout.side.is_some() {
            return Vec::new();
        }
        let r = self.health_box_rect();
        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let mut quads = self.look().modal(&self.ctx(), r, veil);
        quads.extend(self.files_page(gpu, r));
        quads
    }

    /// How much rows grow with the reading size (1 at 100% and below).
    pub(super) fn files_grow(&self) -> f32 {
        (self.logical_size(LOOK_NAME) / LOOK_NAME.size).max(1.0)
    }

    fn files_blocks(rows: &[Row]) -> Vec<Block> {
        if rows.is_empty() {
            return vec![Block::Empty];
        }
        let unlinked = rows.iter().take_while(|r| r.unlinked()).count();
        let mut out = Vec::new();
        for (head, range) in [(true, 0..unlinked), (false, unlinked..rows.len())] {
            if !range.is_empty() {
                out.push(Block::Group(head, range.len()));
                out.extend(range.map(Block::Row));
            }
        }
        out
    }

    /// The page: head, line, list, foot, in `r`.
    fn files_page(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let mut quads = Vec::new();
        let Some(pane) = self.files_pane.as_ref() else { return quads };
        let (rows, chosen, count, total) = (pane.rows.clone(), pane.chosen, pane.rows.len(), pane.total());
        let (marks, renaming, attaching) = (pane.marks.clone(), pane.renaming.is_some(), pane.attaching.is_some());
        let t = self.theme.clone();
        let s = self.scale;
        let (look, c) = (self.look(), self.ctx());
        let pad = if r.w >= 600.0 { 28.0 } else { 16.0 };
        let (x, w) = (r.x + pad, (r.w - pad * 2.0).max(60.0));
        // The head: FILES · N · SIZE (· N MARKED), and how to close at the right.
        let y = r.y + 12.0;
        let marked = if marks.is_empty() { String::new() } else { format!(" · {} MARKED", marks.len()) };
        let (head, _) = self.fitted(gpu, &format!("FILES · {count} · {}{marked}", size_words(total)), LOOK_HEAD, w);
        self.put(&mut quads, &head, x, y, t.ink, 1.0);
        let close = self.text(gpu, "ESC: CLOSE", LOOK_HINT);
        if head.w + 16.0 + close.w <= w {
            self.put(&mut quads, &close, x + w - close.w, y + (head.h - close.h) / 2.0, t.ink2, 1.0);
        }
        let mut top = y + head.h + 8.0;
        self.solid(&mut quads, Rect::new(x, top, w, 1.0), t.rule, 1.0);
        top += 8.0;
        // The foot, from the bottom up: the pane's keys in words.
        // (The long hints where there's room for them and the rows: the
        // mock-up's short line in a narrow or short pane.)
        let keys = match (renaming, attaching, w >= 420.0 && r.h >= 600.0) {
            (true, _, _) => "Enter renames it and every line naming it · Esc keeps the name · dictation types here too",
            (_, true, _) => "Enter attaches it · Esc leaves it · ↑↓ choose a page · dictation types here too",
            // Keys only: the guide says what each does, and every line
            // here is a row the list doesn't get.
            (false, false, true) => "↑↓ choose · Tab next page · Enter open · A attach · O folder · F2 rename · Space mark · Del trash · Ctrl+N add · Ctrl+Z undo · Esc close",
            (false, false, false) => "↑↓ choose · A attach · Enter open · Del to the trash · Esc close",
        };
        // None while the bar shows the pane's bank whole: the same keys, and
        // every line here is a row the list doesn't get. (The bar draws
        // first; where it dropped keys to fit, the foot stays.)
        let tag = self.files_hints().0;
        let all = self.bar_groups().into_iter().find(|g| g.tag == tag).map(|g| g.items.len());
        let banked = all.is_some() && self.bar_shown.iter().any(|g| g.tag == tag && Some(g.items.len()) == all);
        let mut foot: Vec<String> = if banked { Vec::new() } else { self.text.wrap(keys, self.px(LOOK_FOOT), w * s, 4) };
        let line_h = self.text(gpu, "Ag", LOOK_FOOT).h + 1.0;
        let foot_y = r.bottom() - 10.0 - line_h * foot.len() as f32;
        let g = self.files_grow();
        // What this is, in a line (two where it's narrow), then the chosen
        // file's preview: each where the rows keep their room under it.
        let what: Vec<Shown> = self.text.wrap(WHAT, self.px(LOOK_SUB), w * s, 2).iter().map(|l| self.text(gpu, l, LOOK_SUB)).collect();
        let share = self.files_share(gpu, &rows, w, foot_y - 8.0 - (top + 4.0), what.iter().map(|l| l.h + 2.0).sum(), &mut foot);
        for line in what.iter().filter(|_| share.what) {
            self.put(&mut quads, line, x, top, t.ink2, 1.0);
            top += line.h + 2.0;
        }
        if let (Some(row), Some((h, pad))) = (rows.get(chosen), share.preview) {
            quads.extend(self.files_preview_quads(gpu, row, Rect::new(x, top + 2.0, w, h), pad));
            top += h + 2.0;
        }
        let list = Rect::new(r.x, top + 4.0, r.w, (foot_y - 8.0 - (top + 4.0)).max(0.0));
        let more_h = if share.more_beside { 0.0 } else { self.text(gpu, MORE, LOOK_HINT).h + 6.0 };
        // Lay the list out, scroll the chosen row into view, then draw it.
        let blocks = Self::files_blocks(&rows);
        // A lone unlinked file puts both headings above the second row.
        let row_h = (ROW_H * g).round();
        let compact = share.preview.is_some() && rows.iter().take_while(|r| r.unlinked()).count() == 1
            && list.h - more_h < 2.0 * (GROUP_H + row_h);
        let (row_h, group_h) = if compact { (row_h - 4.0, 20.0) } else { (row_h, GROUP_H) };
        let heights: Vec<f32> = blocks.iter().map(|b| if matches!(b, Block::Row(_)) { row_h } else { group_h }).collect();
        let full: f32 = heights.iter().sum::<f32>();
        let chosen_at = blocks.iter().position(|b| *b == Block::Row(chosen));
        let Some(pane) = self.files_pane.as_mut() else { return quads };
        pane.scroll_max = (full - list.h).max(0.0);
        if pane.follow {
            if let Some(at) = chosen_at {
                let row_top: f32 = heights[..at].iter().sum();
                let row_bottom = row_top + heights[at];
                // A group's first row brings its heading into view too.
                let lead = if at > 0 && matches!(blocks[at - 1], Block::Group(..)) { heights[at - 1] } else { 0.0 };
                let room = if row_bottom < full - 0.5 { list.h - more_h } else { list.h };
                if row_bottom <= room {
                    pane.scroll = 0.0;
                } else if row_top - lead < pane.scroll {
                    pane.scroll = row_top - lead;
                } else if row_bottom > pane.scroll + room {
                    pane.scroll = row_bottom - room;
                }
            }
            pane.follow = false;
        }
        pane.scroll = pane.scroll.clamp(0.0, pane.scroll_max);
        let (scroll, more) = (pane.scroll, pane.scroll < pane.scroll_max - 0.5);
        let shown = Rect::new(list.x, list.y, list.w, (list.h - if more { more_h } else { 0.0 }).max(0.0));
        let mut drawn = Vec::new();
        let mut hits = Vec::new();
        let mut by = list.y - scroll;
        for (block, h) in blocks.iter().zip(&heights) {
            if by + h >= list.y - 40.0 && by <= list.bottom() + 40.0 {
                match *block {
                    Block::Empty => {
                        let mut ly = by + 6.0;
                        for line in self.text.wrap(EMPTY, self.px(LOOK_SUB), w * s, 3) {
                            let words = self.text(gpu, &line, LOOK_SUB);
                            self.put(&mut drawn, &words, x, ly, t.ink2, 1.0);
                            ly += words.h + 2.0;
                        }
                    }
                    Block::Group(unlinked, n) => {
                        let (name, why) = if unlinked { (format!("UNLINKED {n}"), "no page names them") } else { (format!("USED {n}"), "by name") };
                        let name = self.text(gpu, &name, LOOK_GROUP);
                        let gy = by + if compact { (group_h - name.h) / 2.0 } else { GROUP_H - name.h - 6.0 };
                        self.put(&mut drawn, &name, x, gy, t.ink2, 1.0);
                        let room = w - name.w - 16.0;
                        if room >= 40.0 {
                            let (why, _) = self.fitted(gpu, why, LOOK_HINT, room);
                            self.put(&mut drawn, &why, x + w - why.w, gy + (name.h - why.h) / 2.0, t.ink2, 1.0);
                        }
                    }
                    Block::Row(i) => {
                        let Some(row) = rows.get(i) else {
                            by += h;
                            continue;
                        };
                        let rect = Rect::new(x - 6.0, by, w + 12.0, *h);
                        let lit = i == chosen;
                        if lit {
                            drawn.extend(look.row_lit(&c, rect));
                            drawn.extend(look.setting_row(&c, Rect::new(x - 6.0, by + 2.0, 3.0, h - 4.0)));
                        }
                        // Marked (Space): a solid edge left of the chosen
                        // row's, and "marked" on its second line.
                        let marked = marks.contains(&row.name);
                        if marked {
                            self.solid(&mut drawn, Rect::new(x - 6.0 - MARKED_W - 2.0, by + 2.0, MARKED_W, h - 4.0), t.ink_bright, 1.0);
                        }
                        let boxed = lit && renaming;
                        drawn.extend(self.files_row_quads(gpu, row, Rect::new(x, by, w, *h), lit, marked, boxed));
                        if boxed {
                            drawn.extend(self.files_box_quads_on(gpu, Rect::new(x + MARK_W + MARK_GAP - 6.0, by, w - MARK_W - MARK_GAP + 12.0, *h)));
                        }
                        if rect.y >= list.y - 0.5 && rect.bottom() <= shown.bottom() + 0.5 {
                            hits.push((rect, i));
                        }
                    }
                }
            }
            by += h;
        }
        quads.extend(drawn.into_iter().map(|q| clip_to(q, shown, s)));
        if let Some(pane) = self.files_pane.as_mut() {
            pane.hits = hits;
        }
        // More below: a thin rule and the words, as HEALTH says it.
        if more {
            quads.push(Quad::solid((list.x * s).round(), (list.bottom() * s).round(), (list.w * s).round(), crate::silicon::px(1.0, s), t.rule, 1.0));
            let words = self.text(gpu, share.more_words(), LOOK_HINT);
            let (mx, my) = (x + w - words.w, if share.more_beside { foot_y + (line_h - words.h) / 2.0 } else { list.bottom() - words.h - 2.0 });
            self.solid(&mut quads, Rect::new(mx - 4.0, my - 2.0, words.w + 8.0, words.h + 4.0), t.bench, 1.0);
            self.put(&mut quads, &words, mx, my, t.ink2, 1.0);
        }
        // The foot.
        self.solid(&mut quads, Rect::new(x, foot_y - 6.0, w, 1.0), t.rule, 1.0);
        let mut ly = foot_y;
        for line in &foot {
            let words = self.text(gpu, line, LOOK_FOOT);
            self.put(&mut quads, &words, x, ly, t.ink2, 1.0);
            ly += line_h;
        }
        quads.extend(self.files_attach_quads(gpu, Rect::new(x, top + 4.0, w, (foot_y - top - 12.0).max(0.0))));
        quads
    }

    /// One row in `r`: the type mark, the name and its tag on the first
    /// line, the second line under them ("marked · " first while it's
    /// marked). Under F2's box (`boxed`), the mark alone.
    fn files_row_quads(&mut self, gpu: &Gpu, row: &Row, r: Rect, lit: bool, marked: bool, boxed: bool) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let (letter, ext) = kind_of(&row.name);
        let kind = kind_words(letter, ext);
        let unlinked = row.unlinked();
        let size = size_words(row.size);
        // (Dashed while nothing names it, highlights or not.)
        self.files_mark(gpu, &mut quads, letter, row.unnamed(), Rect::new(r.x, r.y, MARK_W, r.h), 1.0);
        if boxed {
            return quads;
        }
        let wx = r.x + MARK_W + MARK_GAP;
        let room = (r.right() - wx).max(0.0);
        let (tag, tag_ink) = if unlinked { (self.text(gpu, "UNLINKED", LOOK_UNLINKED), t.ink) } else { (self.text(gpu, &format!("{kind} · {size}"), LOOK_TAG), t.ink2) };
        let second = self.files_second_words(gpu, row, marked, LOOK_SECOND, room);
        let (name, _) = self.fitted(gpu, &row.name, LOOK_NAME, (room - tag.w - 12.0).max(0.0));
        let (second, _) = self.fitted(gpu, &second, LOOK_SECOND, room);
        let words_h = name.h + 2.0 + second.h;
        let top = r.y + (r.h - words_h) / 2.0;
        self.put(&mut quads, &name, wx, top, if lit { t.ink_bright } else { t.ink }, 1.0);
        self.put(&mut quads, &tag, r.right() - tag.w, top + (name.h - tag.h) / 2.0, tag_ink, 1.0);
        self.put(&mut quads, &second, wx, top + name.h + 2.0, t.ink2, 1.0);
        quads
    }

    /// A file's type mark, centred in `col`: the chip's letter in a shape
    /// per type (the mock-up's), its edge dashed while nothing names it;
    /// `k` times the row's size (the preview's is larger).
    pub(super) fn files_mark(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, letter: char, dashed: bool, col: Rect, k: f32) {
        let t = self.theme.clone();
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        // (w, h, corner radius) in logical px.
        let (w, h, radius) = match letter {
            'I' => (26.0, 22.0, 2.0),
            'V' => (28.0, 20.0, 5.0),
            'A' => (24.0, 24.0, 12.0),
            _ => (22.0, 26.0, 2.0),
        };
        let (w, h, radius) = (w * k, h * k, radius * k);
        let b = Rect::new(col.x + (col.w - w) / 2.0, col.y + (col.h - h) / 2.0, w, h);
        let dash = if dashed { round(4.0 * k) } else { 0.0 };
        quads.push(Quad::outline(round(b.x), round(b.y), round(b.w), round(b.h), round(radius), round(2.0 * k.sqrt()), dash, t.ink2, 1.0));
        let shown = self.text(gpu, &letter.to_string(), Look { size: LOOK_MARK.size * k, ..LOOK_MARK });
        self.put(quads, &shown, b.x + (b.w - shown.w) / 2.0, b.y + (b.h - shown.h) / 2.0, t.ink, 1.0);
    }

    /// F2's box over the chosen row's words, `r`: today's rename box's
    /// look (`find.rs`: its text, caret and selection colours) on the lit
    /// row, edged in the caret's colour. The name scrolls to the caret.
    fn files_box_quads_on(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        let mut quads = Vec::new();
        let bh = (r.h - 8.0).clamp(28.0, 40.0);
        let b = Rect::new(r.x, r.y + (r.h - bh) / 2.0, r.w, bh);
        quads.push(Quad::rounded(round(b.x), round(b.y), round(b.w), round(b.h), round(4.0), t.bench, 1.0));
        quads.push(Quad::outline(round(b.x), round(b.y), round(b.w), round(b.h), round(4.0), round(1.0).max(1.0), 0.0, t.accent_bright, 1.0));
        let text_h = self.text(gpu, "Ag", LOOK_BOX).h;
        let ty = b.y + (b.h - text_h) / 2.0;
        let avail_w = (b.w - 16.0).max(20.0);
        let geom = InputHit { rect: b, clip: Rect::new(b.x + 8.0, b.y + 2.0, avail_w, b.h - 4.0), text_x: b.x + 8.0, avail_w, look: LOOK_BOX };
        let phys = self.px(LOOK_BOX);
        let Some(r) = self.files_pane.as_mut().and_then(|p| p.renaming.as_mut()) else { return quads };
        r.hit = Some(geom);
        r.input.sync_scroll(&mut self.text, phys, s, avail_w);
        let snap = r.input.clone();
        let style = InputStyle { look: LOOK_BOX, text_color: t.fg_bright, placeholder_color: t.muted, selection_color: t.text_selected, caret_color: t.accent_bright, caret_top: ty + 1.0, caret_h: (text_h - 2.0).max(12.0), text_y: Some(ty), placeholder_gap: 6.0, show_caret: true };
        quads.extend(self.text_input_quads(gpu, &snap, &geom, "Type the new name", style));
        quads
    }
}

/// The pane's words and marks in `t`: (what, ratio, needed). Words 4.5:1
/// on the grounds the pane sits on (the bench, the terminal's glass, the
/// box over the map's) and on the chosen row's; the chosen row's edge and
/// its type mark 3:1.
#[cfg(test)]
pub(crate) fn contrasts(t: &crate::theme::Theme) -> Vec<(String, f32, f32)> {
    use crate::theme::contrast;
    let mut out = Vec::new();
    let boxed = super::super::pdf_pane::box_ground(t);
    for (ground, gname) in [(t.bench, "bench"), (t.screen, "screen"), (boxed, "the box over the map"), (t.raised, "the chosen row")] {
        for (what, fg) in [("title", t.ink), ("ESC: CLOSE, the line, headings", t.ink2), ("name", t.ink), ("chosen name", t.ink_bright), ("tag", t.ink2), ("UNLINKED", t.ink), ("second line", t.ink2), ("letter", t.ink)] {
            out.push((format!("words: {what} on {gname}"), contrast(fg, ground), 4.5));
        }
        out.push((format!("mark: type mark on {gname}"), contrast(t.ink2, ground), 3.0));
        // 10.2b-3: the marked edge (Space), and the preview's words.
        out.push((format!("mark: the marked edge on {gname}"), contrast(t.ink_bright, ground), 3.0));
        out.push((format!("words: preview name on {gname}"), contrast(t.ink, ground), 4.5));
        out.push((format!("words: preview facts on {gname}"), contrast(t.ink2, ground), 4.5));
    }
    out.push(("mark: the chosen row's edge".into(), contrast(t.focus, t.raised), 3.0));
    out.push(("words: chosen attachment page".into(), contrast(super::attach::chosen_ink(t), t.raised), 4.5));
    // F2's box: the name on its ground, its edge on the lit row.
    out.push(("words: the F2 box's name".into(), contrast(t.fg_bright, t.bench), 4.5));
    out.push(("mark: the F2 box's edge".into(), contrast(t.accent_bright, t.raised), 3.0));
    out
}
