//! Drawing a run card in the chat's transcript (step 10.1d): its head
//! (the kind, who proposed it, how many runs are going), the page or the
//! question, what the run does, its model and likely cost, and the key
//! row ("starts it ^Y"). One pass both measures and draws, so the height
//! the transcript lays out is the height drawn.

use super::card::{Go, Line, Tone, IGNORE, NO_CORE};
use super::{LOOK_CHAT, LOOK_WHO};
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::scene::pane_select::wrap_all;
use crate::scene::Scene;
use crate::text::Look;
use crate::theme::Rgb;

/// The card's padding: sides, top, bottom.
const PAD: (f32, f32, f32) = (10.0, 8.0, 9.0);
/// The page's title on a card: reading text, bold.
const LOOK_TITLE: Look = LOOK_CHAT.bold();

impl Scene {
    /// The card at `card` in the chat, at (x, y) and `w` wide: its height.
    /// With `out`, it's drawn there too; without, only measured.
    pub(super) fn card_lay(&mut self, gpu: &Gpu, card: usize, x: f32, y: f32, w: f32, mut out: Option<&mut Vec<Quad>>) -> f32 {
        let t = self.theme.clone();
        let running = self.board.agents.running();
        let Some(lines) = self.chat.as_ref().and_then(|p| p.cards.list.get(card)).map(|c| c.lines(running)) else { return 0.0 };
        let (edge, head_colour) = match lines.tone {
            Tone::Live => (t.lamp_done, t.lamp_done),
            Tone::Wait => (t.guard, t.guard),
            Tone::Done => (t.bus_beside, t.bus_beside),
            Tone::Old => (t.rule, t.ink2),
        };
        let inner = (w - PAD.0 * 2.0).max(20.0);
        let (lx, mut ly) = (x + PAD.0, y + PAD.1);
        let who_h = self.text(gpu, "Ag", LOOK_WHO).h + 4.0;
        let chat_h = self.text(gpu, "Ag", LOOK_CHAT).h + 3.0;
        // The head, and its side words at the right where both fit (else
        // under it).
        let head = self.text(gpu, &lines.head, LOOK_WHO);
        let side = self.text(gpu, &lines.side, LOOK_WHO);
        if let Some(q) = out.as_deref_mut() {
            let (shown, _) = self.fitted(gpu, &lines.head, LOOK_WHO, inner);
            self.card_put(q, &shown, lx, ly, head_colour);
        }
        if head.w + 12.0 + side.w <= inner {
            if let Some(q) = out.as_deref_mut() {
                self.card_put(q, &side, lx + inner - side.w, ly, t.ink2);
            }
        } else {
            ly += who_h;
            if let Some(q) = out.as_deref_mut() {
                let (shown, _) = self.fitted(gpu, &lines.side, LOOK_WHO, inner);
                self.card_put(q, &shown, lx, ly, t.ink2);
            }
        }
        ly += who_h + 2.0;
        let old = lines.tone == Tone::Old;
        for line in &lines.lines {
            match line {
                Line::Title(title) => {
                    let (look, colour, most) = if old { (LOOK_CHAT, t.ink2, 1) } else { (LOOK_TITLE, t.ink_bright, 2) };
                    ly += self.card_text(gpu, out.as_deref_mut(), title, look, colour, (lx, ly, inner), chat_h, most);
                }
                Line::Question(q) => {
                    let (colour, most) = if old { (t.ink2, 1) } else { (t.notes, 4) };
                    ly += self.card_text(gpu, out.as_deref_mut(), q, LOOK_CHAT, colour, (lx, ly, inner), chat_h, most);
                }
                Line::Under(words) => ly += self.card_text(gpu, out.as_deref_mut(), words, LOOK_WHO, t.ink2, (lx, ly, inner), who_h, 3) + 2.0,
                Line::On(tag, cost) => ly += self.card_on(gpu, out.as_deref_mut(), tag, cost, (lx, ly, inner), who_h),
            }
        }
        if let Some(go) = lines.go {
            ly += 4.0;
            let cap = self.text(gpu, "starts it  ^Y", LOOK_WHO);
            let cap_r = Rect::new(lx, ly, cap.w + 16.0, cap.h + 8.0);
            let (words, dim) = match go {
                Go::Starts => (IGNORE, false),
                Go::NoCore => (NO_CORE, true),
            };
            let room = (inner - cap_r.w - 10.0).max(0.0);
            let h = if let Some(q) = out.as_deref_mut() {
                q.push(self.card_fill(cap_r, t.kbd_ctrl));
                q.extend(self.look().edge(&self.ctx(), cap_r, 2.0, 1.0, t.kbd_edge, 1.0));
                self.card_put(q, &cap, cap_r.x + 8.0, cap_r.y + 4.0, if dim { t.dim } else { t.ink2 });
                self.card_text(gpu, Some(q), words, LOOK_WHO, if dim { t.guard } else { t.ink2 }, (cap_r.right() + 10.0, ly + 4.0, room), who_h, 2)
            } else {
                self.card_text(gpu, None, words, LOOK_WHO, t.ink2, (cap_r.right() + 10.0, ly + 4.0, room), who_h, 2)
            };
            ly += (cap_r.h).max(h + 4.0);
        }
        let h = ly + PAD.2 - y;
        if let Some(q) = out {
            q.extend(self.look().edge(&self.ctx(), Rect::new(x, y, w, h), 0.0, 1.5, edge, 1.0));
        }
        h
    }

    /// Words wrapped to `w` at (x, y), at most `most` lines (the last
    /// ends in "…" when cut): their height.
    #[allow(clippy::too_many_arguments)]
    fn card_text(&mut self, gpu: &Gpu, out: Option<&mut Vec<Quad>>, words: &str, look: Look, colour: Rgb, (x, y, w): (f32, f32, f32), line_h: f32, most: usize) -> f32 {
        if w < 8.0 {
            return 0.0;
        }
        let phys = self.px(look);
        let s = self.scale;
        let Some(pane) = self.chat.as_mut() else { return 0.0 };
        let lines = wrap_all(&mut self.text, &mut pane.wraps, words, phys, w * s);
        let shown = lines.len().min(most).max(1);
        if let Some(q) = out {
            for (i, (line, _)) in lines.iter().take(shown).enumerate() {
                // The last kept line takes the rest, cut with "…".
                let text = if i + 1 == shown && lines.len() > shown { lines[i..].iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>().join(" ") } else { line.clone() };
                let (fit, _) = self.fitted(gpu, &text, look, w);
                self.card_put(q, &fit, x, y + i as f32 * line_h, colour);
            }
        }
        shown as f32 * line_h
    }

    /// "ON [OPUS 5.5 · PAID] · likely about $0.62, …": the run's model in
    /// a tag, its likely cost after it (under it where there's no room).
    fn card_on(&mut self, gpu: &Gpu, mut out: Option<&mut Vec<Quad>>, tag: &str, cost: &str, (x, y, w): (f32, f32, f32), line_h: f32) -> f32 {
        let t = self.theme.clone();
        let on = self.text(gpu, "ON", LOOK_WHO);
        let words = self.text(gpu, tag, LOOK_WHO);
        let tag_r = Rect::new(x + on.w + 8.0, y - 2.0, words.w + 10.0, words.h + 4.0);
        let paid = tag.ends_with("PAID");
        if let Some(q) = out.as_deref_mut() {
            self.card_put(q, &on, x, y, t.ink2);
            q.extend(self.look().edge(&self.ctx(), tag_r, 2.0, 1.0, if paid { t.guard } else { t.rule }, 1.0));
            self.card_put(q, &words, tag_r.x + 5.0, y, t.ink_bright);
        }
        let after = format!("· {cost}");
        let room = x + w - tag_r.right() - 8.0;
        let full = self.text(gpu, &after, LOOK_WHO);
        if full.w <= room {
            if let Some(q) = out {
                self.card_put(q, &full, tag_r.right() + 8.0, y, t.ink2);
            }
            return tag_r.h.max(line_h) + 2.0;
        }
        let first = tag_r.h.max(line_h) + 2.0;
        first + self.card_text(gpu, out, cost, LOOK_WHO, t.ink2, (x, y + first, w), line_h, 2) + 2.0
    }

    /// A card's words, put; tests note what and where.
    fn card_put(&mut self, quads: &mut Vec<Quad>, shown: &crate::scene::Shown, x: f32, y: f32, colour: Rgb) {
        self.put(quads, shown, x, y, colour, 1.0);
        #[cfg(test)]
        if let Some(pane) = self.chat.as_mut() {
            pane.cards.drawn.push((shown.words.clone(), Rect::new(x, y, shown.w, shown.h)));
        }
    }

    fn card_fill(&self, r: Rect, colour: Rgb) -> Quad {
        let s = self.scale;
        Quad::solid(r.x * s, r.y * s, r.w * s, r.h * s, colour, 1.0)
    }
}
