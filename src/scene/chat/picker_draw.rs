//! Drawing the open model list (moved out of `chat.rs` in split 1d).

use super::{short_model, Picking, LOOK_PICK, LOOK_WHO};
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::scene::{Button, Scene};

/// A row's height, and the list's room above and below its rows.
const ROW_H: f32 = 30.0;
const HEAD_H: f32 = 34.0;
const FOOT_H: f32 = 8.0;
/// The foot line saying configured backends didn't load, when some didn't.
const BROKEN_H: f32 = 24.0;

/// The first row drawn when `shown` of `count` rows fit: `top` as it was,
/// moved just enough to keep `chosen` in view.
pub(super) fn scrolled_top(top: usize, chosen: usize, shown: usize, count: usize) -> usize {
    let shown = shown.max(1);
    let top = if chosen < top { chosen } else if chosen >= top + shown { chosen + 1 - shown } else { top };
    top.min(count.saturating_sub(shown))
}

impl Scene {
    /// The open picker: every model, the ones that can't be picked greyed
    /// with why in a few words, under (or over) its chip. When the rows
    /// don't fit the window, it shows as many as fit, scrolled to keep the
    /// chosen one in view (↑ ↓), and draws nothing outside the window.
    pub(in crate::scene) fn picker_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let Some(picker) = self.picker.as_ref() else { return Vec::new() };
        let (picking, chosen, top) = (picker.picking, picker.chosen, picker.top);
        let anchor = match picking {
            Picking::Chat => self.chat_chip,
            _ => self.box_chip,
        };
        // (In the window its chip is in: the chat's may be the page window.)
        let Some(anchor) = anchor.filter(|a| self.here(*a)) else { return Vec::new() };
        let t = self.theme.clone();
        let offers = self.offers(picking);
        let now = self.picked(picking);
        let window = self.window_of(anchor);
        let sw = window.w;
        let w = 560.0f32.min(sw - 24.0);
        let x = anchor.x.min(window.x + sw - w - 12.0).max(window.x + 12.0);
        // Configured backends that didn't load (a plugin's broken
        // `[[models]]`): the chat's list says how many, in a foot line,
        // so one isn't missing with nothing said.
        let broken = if picking == Picking::Chat { self.sign_ins.registry.errors.len() } else { 0 };
        let foot_h = if broken > 0 { FOOT_H + BROKEN_H } else { FOOT_H };
        let full_h = HEAD_H + offers.len() as f32 * ROW_H + foot_h;
        // The detached page has its own coordinates and no main-window key bar.
        let main = !self.drawing_page();
        let ceiling = if main && self.layout.top.h > 0.0 { self.layout.top.bottom() } else { window.y };
        let floor = if main && self.layout.panel.h > 0.0 { self.layout.panel.y } else { window.bottom() };
        let below = floor - 8.0 - (anchor.bottom() + 4.0);
        let above = anchor.y - 4.0 - (ceiling + 8.0);
        // All of it under the chip, or over it, as before; else the side
        // with more room, with the rows that fit there.
        let room = if full_h <= below || full_h <= above { full_h } else { below.max(above) };
        let shown = (((room - HEAD_H - foot_h) / ROW_H).floor().max(1.0) as usize).min(offers.len());
        let top = scrolled_top(top, chosen, shown, offers.len());
        if let Some(p) = self.picker.as_mut() {
            p.top = top;
        }
        let h = HEAD_H + shown as f32 * ROW_H + foot_h;
        let y = if h <= below { anchor.bottom() + 4.0 } else { (anchor.y - 4.0 - h).max(ceiling + 8.0) };
        let (look, c) = (self.look(), self.ctx());
        let mut quads = look.menu(&c, Rect::new(x, y, w, h));
        let what = match picking {
            Picking::Chat => "THE CHAT",
            Picking::Expand => "EXPAND",
            Picking::Ask => "ASK",
            Picking::Garden => "THE GARDENER",
        };
        // Rows above or below the ones shown: the head says how many.
        let more = if shown < offers.len() { format!(" · {} OF {}", chosen + 1, offers.len()) } else { String::new() };
        let (head, _) = self.fitted(gpu, &format!("MODEL FOR {what} · ↑↓ ENTER · ESC{more}"), LOOK_WHO, w - 32.0);
        self.put(&mut quads, &head, x + 16.0, y + 10.0, t.ink2, 1.0);
        for (i, offer) in offers.iter().enumerate().skip(top).take(shown) {
            let ry = y + HEAD_H + (i - top) as f32 * ROW_H;
            let row = Rect::new(x + 6.0, ry, w - 12.0, ROW_H - 2.0);
            if i == chosen {
                quads.extend(look.row_lit(&c, row));
            }
            let on = offer.model == now;
            // A configured backend by its label ("Astra · gpt-6.3").
            let name = format!("{} · {}", self.backend_label(&offer.model), short_model(&offer.model.name()));
            let colour = match (&offer.why, on) {
                (Some(_), _) => t.dim,
                (None, true) => t.ink_bright,
                (None, false) => t.ink,
            };
            let (right, right_colour) = match (&offer.why, on) {
                (_, true) => ("ON".to_string(), t.agent),
                // The reason is read, so it's ink2, not dim: the greyed
                // name and the reason's words say it can't be picked.
                (Some(why), _) => (why.clone(), t.ink2),
                (None, false) => (String::new(), t.dim),
            };
            let (name_shown, _) = self.fitted(gpu, &name, LOOK_PICK, w * 0.36);
            self.put(&mut quads, &name_shown, x + 18.0, ry + (ROW_H - 2.0 - name_shown.h) / 2.0, colour, 1.0);
            // Paid or free, in a word and an edge (never colour alone).
            let paid = self.model_paid(&offer.model);
            let cost = self.cost_tag(gpu, &mut quads, paid, x + 18.0 + name_shown.w + 10.0, ry + (ROW_H - 2.0) / 2.0, LOOK_WHO);
            if !right.is_empty() {
                let (shown, _) = self.fitted(gpu, &right, LOOK_WHO, (x + w - 18.0 - cost.right() - 16.0).max(0.0));
                self.put(&mut quads, &shown, x + w - 18.0 - shown.w, ry + (ROW_H - 2.0 - shown.h) / 2.0, right_colour, 1.0);
            }
            self.button(row, Button::Pick(i));
        }
        if broken > 0 {
            let words = format!("{broken} configured backend{} didn't load · delve models says why", if broken == 1 { "" } else { "s" });
            let (line, _) = self.fitted(gpu, &words, LOOK_WHO, w - 32.0);
            self.put(&mut quads, &line, x + 16.0, y + h - FOOT_H - BROKEN_H + (BROKEN_H - line.h) / 2.0, t.ink2, 1.0);
        }
        quads
    }
}
