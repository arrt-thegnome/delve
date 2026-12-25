//! Drawing the chat (moved out of `chat.rs` in split 1d): model names on
//! screen (the chip that opens the picker, the Expand and `?` boxes' model
//! row) and the pane itself, its head, transcript and one-line box.

use super::{short_model, spoken, Block, Picking, INPUT_LOOK, LOOK_CHAT, LOOK_WHO};
use crate::gpu::{Gpu, Quad};
use crate::models::{ModelId, Who};
use crate::plex::Rect;
use crate::scene::pane_select::wrap_all;
use crate::scene::text_input::{InputHit, InputStyle, TextInput};
use crate::scene::text_select::{plain_block, BlockSlice, TextBlock};
use crate::scene::{Button, Scene};

impl Scene {
    // ---- model names on screen ----

    /// A model's name that shows its full name when pointed at.
    pub(in crate::scene) fn model_tip(&mut self, r: Rect, full: &str) {
        let (x, y) = self.pointer;
        if r.contains(x, y) {
            self.tip = Some((r, full.to_string()));
        }
        self.model_tips.push(r);
    }

    /// A model's name as a chip that opens the picker: its short name and
    /// a ▾, at `room`'s top left and at most its width (a configured
    /// model's long name is cut with "…", keeping its tag and ▾). Returns
    /// where it is.
    fn model_chip(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, model: &ModelId, room: Rect, button: Button) -> Rect {
        let (x, y, max_w) = (room.x, room.y, room.w);
        let t = self.theme.clone();
        // Paid or free in a word, and a paid one in the guard's edge too.
        let paid = self.model_paid(model);
        let tail = format!(" · {}  ▼", crate::scene::health_draw::cost_word(paid));
        let name = short_model(&model.name()).to_uppercase();
        let s = self.scale;
        let name_room = ((max_w - 18.0) * s - self.text.measure(&tail, self.px(LOOK_WHO))).max(0.0);
        let (name, _) = self.text.fit(&name, self.px(LOOK_WHO), name_room);
        let shown = self.text(gpu, &format!("{name}{tail}"), LOOK_WHO);
        let r = Rect::new(x, y, shown.w + 18.0, 24.0);
        quads.extend(self.look().model_chip(&self.ctx(), r, paid));
        self.put(quads, &shown, x + 9.0, y + (24.0 - shown.h) / 2.0, t.ink_bright, 1.0);
        self.button(r, button);
        // A configured backend by its label first ("Astra · astra/gpt-6.3").
        let full = match model.backend {
            crate::models::Backend::Custom => format!("{} · {}", self.backend_label(model), model.name()),
            _ => model.name(),
        };
        self.model_tip(r, &format!("{full} · click for the list · Ctrl+M next"));
        r
    }

    /// The Expand and `?` boxes' model line: MODEL, the chip, the key.
    pub(in crate::scene) fn box_model_row(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, x: f32, y: f32, w: f32, picking: Picking) {
        let t = self.theme.clone();
        let tag = self.text(gpu, "MODEL", LOOK_WHO);
        self.put(quads, &tag, x, y + (24.0 - tag.h) / 2.0, t.ink2, 1.0);
        let model = self.picked(picking);
        let chip = self.model_chip(gpu, quads, &model, Rect::new(x + tag.w + 10.0, y, (w - tag.w - 10.0).max(60.0), 24.0), Button::BoxModel);
        self.box_chip = Some(chip);
        let hint = format!("Ctrl+M next model · {}", self.backend_on(&model));
        let (shown, _) = self.fitted(gpu, &hint, LOOK_WHO, (x + w - chip.right() - 14.0).max(0.0));
        self.put(quads, &shown, chip.right() + 14.0, y + (24.0 - shown.h) / 2.0, t.dim, 1.0);
    }

    // ---- drawing the pane ----

    /// The box's height in logical pixels: its text's size as drawn, and
    /// the room round it (36 at 100%).
    pub(in crate::scene) fn chat_input_h(&self) -> f32 {
        (self.logical_size(INPUT_LOOK) + 21.0).round()
    }

    /// The chat in the notes' place: NAVIGATOR and the model's chip, the
    /// transcript (newest at the bottom, scrolled with the wheel), the
    /// still waiting line, and the one-line box.
    pub(in crate::scene) fn chat_quads(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = self.look().pane(&self.ctx(), r);
        self.note_links.hits.clear();
        self.source_rows.clear();
        let Some(model) = self.chat.as_ref().map(|p| p.chat.model.clone()) else { return quads };
        let pad = if r.w >= 600.0 { 28.0 } else { 16.0 };
        let (x, w) = (r.x + pad, (r.w - pad * 2.0).max(60.0));
        // The head: NAVIGATOR, the model's chip, Ctrl+J.
        let y = r.y + 10.0;
        let tag = self.text(gpu, "NAVIGATOR", LOOK_WHO);
        self.put(&mut quads, &tag, x, y + (24.0 - tag.h) / 2.0, t.ink2, 1.0);
        let chip = self.model_chip(gpu, &mut quads, &model, Rect::new(x + tag.w + 10.0, y, (w - tag.w - 10.0).max(60.0), 24.0), Button::ChatModel);
        self.chat_chip = Some(chip);
        // The box at the bottom, the keys above it. Its text is reading
        // text, like the answers (Nov 29 2026), and the box grows with it:
        // 36 at 100%.
        let input_look = INPUT_LOOK;
        let input_h = self.chat_input_h();
        let input_y = (r.bottom() - 10.0 - input_h).max(y + 34.0);
        let roomy = input_y - (y + 34.0) >= 70.0;
        let hint_y = input_y - 22.0;
        let area = Rect::new(x, y + 34.0, w, ((if roomy { hint_y - 6.0 } else { input_y - 6.0 }) - (y + 34.0)).max(0.0));
        let (lines, cut) = self.transcript_quads(gpu, area, &model);
        quads.extend(lines);
        // Top right: how to close, or that earlier lines are above (or,
        // with a debrief loaded, that it is).
        let loaded = self.chat_loaded();
        let right = self.text(gpu, if cut { "EARLIER ABOVE · WHEEL" } else if loaded { "DEBRIEF LOADED" } else { "Ctrl+J closes" }, LOOK_WHO);
        let mut after_chip = chip.right();
        // The chat's cost so far, after the chip (Settings' Cost on): "≈
        // $0.04 EST." and what isn't priced; the tooltip says it in full.
        if let Some(total) = self.chat_cost().filter(|_| self.cost_shown()) {
            let unknown = total.unpriced;
            let figure = total.words().to_uppercase();
            let priced = total.unpriced < total.calls;
            let tail = if priced && unknown > 0 { format!(" + {unknown} NOT PRICED") } else { String::new() };
            // In words where there's room; the figure alone (and its tip) where not.
            let full = if priced { format!("{figure} EST. AT LIST PRICE{tail}") } else { figure.clone() };
            let detail = format!(
                "This chat so far: {}, est. at list price (the backend's own figures, not money billed) · {} repl{}{}",
                total.words(),
                total.calls,
                if total.calls == 1 { "y" } else { "ies" },
                if unknown > 0 { format!(" · + {unknown} not priced (cost unknown)") } else { String::new() }
            );
            let s = self.scale;
            // The figure comes before "Ctrl+J closes": that goes first where
            // both don't fit (the chip says PAID or FREE now, Nov 29 2026).
            let figure_w = self.text.measure(&format!("{figure}{tail}"), self.px(LOOK_WHO)) / s;
            let with_right = x + w - after_chip - 12.0 - right.w - 16.0;
            let room = if with_right >= figure_w.max(40.0) { with_right } else { x + w - after_chip - 12.0 };
            let words = if self.text.measure(&full, self.px(LOOK_WHO)) / s <= room { full } else { format!("{figure}{tail}") };
            let (shown, _) = self.fitted(gpu, &words, LOOK_WHO, room.max(0.0));
            if room > 40.0 {
                let cx = after_chip + 12.0;
                self.put(&mut quads, &shown, cx, y + (24.0 - shown.h) / 2.0, t.ink2, 1.0);
                self.model_tip(Rect::new(cx - 2.0, y, shown.w + 4.0, 24.0), &detail);
                after_chip = cx + shown.w;
            }
        }
        if after_chip + 16.0 + right.w <= x + w {
            self.put(&mut quads, &right, x + w - right.w, y + (24.0 - right.h) / 2.0, if loaded && !cut { t.agent } else { t.dim }, 1.0);
        }
        // Without the keys (the debrief beside it has them), the box says how to get them.
        let keyed = self.chat_has_keys();
        if roomy {
            let keys = match (self.chat_waiting(), loaded, keyed) {
                (true, _, _) => "Esc stops the reply",
                (_, _, false) => "R in the debrief, or a click here, types here",
                (_, true, _) => "Enter asks · Shift+Enter as a / run · Esc debrief",
                _ => "Enter sends · Ctrl+M next model",
            };
            let (shown, _) = self.fitted(gpu, keys, LOOK_WHO, w);
            self.put(&mut quads, &shown, x, hint_y, t.dim, 1.0);
        }
        let b = Rect::new(x, input_y, w, input_h);
        quads.extend(self.look().input(&self.ctx(), b));
        let (look, empty, avail_w) = (input_look, if loaded { "Reply about the debrief" } else { "Ask about this page" }, (w - 28.0).max(4.0));
        let geom = InputHit { rect: b, clip: Rect::new(x + 12.0, input_y + 2.0, (w - 24.0).max(4.0), (input_h - 4.0).max(4.0)), text_x: x + 12.0, avail_w, look };
        let (phys, s) = (self.px(look), self.scale);
        let snap = self.chat.as_mut().map_or_else(TextInput::new, |p| { p.input_hit = Some(geom); p.input.sync_scroll(&mut self.text, phys, s, avail_w); p.input.clone() });
        let style = InputStyle { look, text_color: t.ink_bright, placeholder_color: t.dim, selection_color: t.text_selected, caret_color: t.accent_bright, caret_top: input_y + 8.0, caret_h: (input_h - 16.0).max(4.0), text_y: None, placeholder_gap: 6.0, show_caret: keyed };
        quads.extend(self.text_input_quads(gpu, &snap, &geom, empty, style));
        quads
    }

    /// The transcript in `area`: each turn under who said it, Delve's own
    /// lines with a bar before them, then the reply streaming in and the
    /// still waiting line. With nothing said yet, what the chat does. Also
    /// whether earlier lines are scrolled out of sight above.
    fn transcript_quads(&mut self, gpu: &Gpu, area: Rect, model: &ModelId) -> (Vec<Quad>, bool) {
        let t = self.theme.clone();
        let s = self.scale;
        let mut quads = Vec::new();
        if area.h < 24.0 {
            return (quads, false);
        }
        let Some(pane) = self.chat.as_ref() else { return (quads, false) };
        // Each run card goes after the turns before it (step 10.1d).
        let card_block = |i: usize| Block { who: None, text: String::new(), colour: t.ink2, note: false, markdown: false, card: Some(i) };
        let mut blocks: Vec<Block> = Vec::new();
        for (n, turn) in pane.chat.turns.iter().enumerate() {
            blocks.extend(pane.cards.list.iter().enumerate().filter(|(_, c)| c.after == n).map(|(i, _)| card_block(i)));
            blocks.push(match &turn.who {
                Who::User => Block { who: Some(("YOU".into(), t.ink2)), text: turn.text.clone(), colour: t.ink_bright, note: false, markdown: false, card: None },
                Who::Model(id) => Block { who: Some((short_model(&id.name()).to_uppercase(), t.agent)), text: turn.text.clone(), colour: t.notes, note: false, markdown: true, card: None },
                // Delve's question check: its head, then its line.
                Who::Note => match turn.text.strip_prefix(super::check::HEAD).and_then(|rest| rest.strip_prefix('\n')) {
                    Some(line) => Block { who: Some((super::check::HEAD.into(), t.lamp_done)), text: line.to_string(), colour: t.ink2, note: true, markdown: false, card: None },
                    None => Block { who: None, text: turn.text.clone(), colour: t.ink2, note: true, markdown: false, card: None },
                },
            });
        }
        let turns = pane.chat.turns.len();
        blocks.extend(pane.cards.list.iter().enumerate().filter(|(_, c)| c.after >= turns).map(|(i, _)| card_block(i)));
        let waiting = pane.pending.as_ref().map(|p| p.step.clone());
        let streamed = pane.streamed();
        let empty = blocks.is_empty() && waiting.is_none();
        if !streamed.is_empty() {
            blocks.push(Block { who: Some((short_model(&model.name()).to_uppercase(), t.agent)), text: streamed, colour: t.notes, note: false, markdown: true, card: None });
        }
        if empty {
            blocks.push(Block { who: None, text: "Ask about the page you're on: what's under it, where its pages disagree, what's missing. Say \"take me to …\" and the map moves.".into(), colour: t.ink, note: false, markdown: false, card: None });
            let on = self.backend_on(model);
            blocks.push(Block { who: None, text: format!("The Navigator reads the library and writes nothing. Each message is one call to {} {on}.", model.name()), colour: t.ink2, note: false, markdown: false, card: None });
        }
        let width = area.w - 14.0;
        let line_h = self.text(gpu, "Ag", LOOK_CHAT).h + 3.0;
        let theme_key = { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); format!("{t:?}").hash(&mut h); h.finish() };
        let (mut laid, mut used) = (Vec::new(), std::collections::HashSet::new());
        for block in blocks {
            if let Some(card) = block.card {
                let h = self.card_lay(gpu, card, area.x, 0.0, width, None);
                laid.push((block, Vec::new(), h));
                continue;
            }
            let head = if block.who.is_some() { 20.0 } else { 0.0 };
            if block.markdown {
                let key = (block.text.clone(), (width * s) as u32, theme_key);
                if !self.chat.as_ref().expect("open").drawn.contains_key(&key) {
                    let (marked, targets) = crate::wiki::marked(&self.graph, &block.text);
                    let pieces = self.note_pieces(gpu, &marked, width, LOOK_CHAT.size, &crate::theme::Theme { fg: t.notes, ..t.clone() }, &targets);
                    let h = pieces.last().map(|p| p.y + p.shown.h).unwrap_or(0.0);
                    self.chat.as_mut().expect("open").drawn.insert(key.clone(), (pieces, h));
                }
                let h = self.chat.as_ref().expect("open").drawn[&key].1;
                used.insert(key);
                laid.push((block, Vec::new(), head + h.max(line_h)));
                continue;
            }
            let indent = if block.note { 12.0 } else { 0.0 };
            let chat_look = self.px(LOOK_CHAT);
            let pane = self.chat.as_mut().expect("open");
            let lines = wrap_all(&mut self.text, &mut pane.wraps, &block.text, chat_look, (width - indent) * s);
            let h = head + lines.len().max(1) as f32 * line_h;
            laid.push((block, lines, h));
        }
        // A streaming reply draws a new text each poll: keep only what's shown.
        self.chat.as_mut().expect("open").drawn.retain(|k, _| used.contains(k));
        let gap = 14.0;
        let wait_h = if waiting.is_some() { line_h + 6.0 } else { 0.0 };
        let total: f32 = laid.iter().map(|(_, _, h)| h + gap).sum::<f32>() + wait_h;
        let pane = self.chat.as_mut().expect("open");
        // The intro reads from its start: anchored at the top, its end cut
        // (whole lines) if the pane is short. A chat sits on its newest line.
        pane.scroll_max = if empty { 0.0 } else { (total - area.h).max(0.0) };
        pane.scroll = pane.scroll.clamp(0.0, pane.scroll_max);
        let scroll = pane.scroll;
        let top = if total <= area.h || empty { area.y } else { area.bottom() - total + scroll };
        let clip = |q: Quad| q.clipped((area.x * s).round(), (area.y * s).round(), (area.w * s).round(), (area.h * s).round());
        let (mut y, mut one, mut links, mut sel_blocks) = (top, Vec::new(), Vec::new(), Vec::new());
        let (chat_phys, size_key) = (self.px(LOOK_CHAT), (self.px(LOOK_CHAT).size * 10.0) as u32);
        for (block, lines, h) in &laid {
            let ly = y + if block.who.is_some() { 20.0 } else { 0.0 };
            if block.card.is_some() {
                // (A card's words aren't selectable text.)
            } else if block.markdown {
                let key = (block.text.clone(), (width * s) as u32, theme_key);
                if let Some((ps, _)) = self.chat.as_ref().and_then(|p| p.drawn.get(&key)) {
                    sel_blocks.extend(ps.iter().map(|p| TextBlock { x: area.x + p.x, y: ly + p.y, lines: p.lines.clone(), join_single: false }));
                }
            } else if let Some(pane) = self.chat.as_mut() {
                let indent = if block.note { 12.0 } else { 0.0 };
                sel_blocks.extend(plain_block(lines, area.x + indent, ly, line_h, s, size_key, &mut pane.line_geom, |l| self.text.line_spans(l, chat_phys)));
            }
            y += h + gap;
        }
        if let Some(pane) = self.chat.as_mut() {
            pane.transcript_blocks = sel_blocks;
            pane.transcript_sel.origin = (0.0, 0.0);
            pane.transcript_sel.clip = area;
            one.extend(pane.transcript_sel.select.selection_quads(BlockSlice::Blocks(&pane.transcript_blocks), (0.0, 0.0), area, s, t.text_selected));
        }
        y = top;
        // Where the live card is, for Ctrl+Y's scroll-first rule.
        let live = self.chat.as_ref().and_then(|p| p.cards.live());
        let mut seen = None;
        #[cfg(test)]
        if let Some(pane) = self.chat.as_mut() {
            pane.cards.drawn.clear();
        }
        for (block, lines, h) in &laid {
            if let Some(card) = block.card {
                if Some(card) == live {
                    seen = Some(super::card::Seen { card, offset: y - top, h: *h, total, area_h: area.h });
                }
                if y + h >= area.y && y <= area.bottom() {
                    self.card_lay(gpu, card, area.x, y, width, Some(&mut one));
                }
                y += h + gap;
                continue;
            }
            if y + h >= area.y && y <= area.bottom() {
                let mut ly = y;
                if let Some((who, colour)) = &block.who {
                    // Delve's check line: the bar runs by its head too.
                    let indent = if block.note { 12.0 } else { 0.0 };
                    if block.note {
                        self.solid(&mut one, Rect::new(area.x, ly + 2.0, 3.0, 18.0), t.rule, 1.0);
                    }
                    if ly >= area.y - 1.0 {
                        let shown = self.text(gpu, who, LOOK_WHO);
                        self.put(&mut one, &shown, area.x + indent, ly + 2.0, *colour, 1.0);
                    }
                    ly += 20.0;
                }
                if block.markdown {
                    let key = (block.text.clone(), (width * s) as u32, theme_key);
                    // Drawn like the notes: the pieces carry their own
                    // colours; cut at the pane's edges by the clip.
                    for pi in 0..self.chat.as_ref().and_then(|p| p.drawn.get(&key)).map_or(0, |(ps, _)| ps.len()) {
                        let (parts, py) = {
                            let p = &self.chat.as_ref().expect("open").drawn[&key].0[pi];
                            (Self::piece_parts(p), ly + p.y)
                        };
                        self.draw_piece_parts(&mut one, parts, area.x, py, area, &mut links);
                    }
                    y += h + gap;
                    continue;
                }
                let indent = if block.note { 12.0 } else { 0.0 };
                if block.note {
                    self.solid(&mut one, Rect::new(area.x, ly + 2.0, 3.0, lines.len().max(1) as f32 * line_h - 4.0), t.rule, 1.0);
                }
                for (line, _) in lines {
                    // Whole lines only: none half cut at the edges.
                    if ly >= area.y - 1.0 && ly + line_h <= area.bottom() + 3.0 && !line.is_empty() {
                        let shown = self.text(gpu, line, LOOK_CHAT);
                        self.put(&mut one, &shown, area.x + indent, ly, block.colour, 1.0);
                    }
                    ly += line_h;
                }
            }
            y += h + gap;
        }
        // Still, in words: who's reading, and its last step. No spinner.
        if let Some(step) = waiting {
            let words = match step {
                Some(step) => format!("{} is reading… {step}", spoken(model)),
                None => format!("{} is reading…", spoken(model)),
            };
            let stop = self.text(gpu, "× STOP", LOOK_WHO);
            let (shown, _) = self.fitted(gpu, &words, LOOK_CHAT, area.w - stop.w - 24.0);
            self.put(&mut one, &shown, area.x, y, t.ink2, 1.0);
            let b = Rect::new(area.right() - stop.w - 10.0, y - 2.0, stop.w + 10.0, 22.0);
            self.put(&mut one, &stop, b.x + 5.0, y + (shown.h - stop.h) / 2.0, t.ink2, 1.0);
            if b.y >= area.y && b.bottom() <= area.bottom() + 4.0 {
                self.button(b, Button::ChatStop);
            }
        }
        if let Some(pane) = self.chat.as_mut() {
            pane.cards.seen = seen;
        }
        quads.extend(one.into_iter().map(clip));
        // `[[Name]]` links in a reply go to the page on a click, as in the notes.
        self.note_links.hits = links;
        (quads, top < area.y - 1.0)
    }
}
