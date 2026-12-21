//! Drawing the open model list (moved out of `chat.rs` in split 1d).

use super::{short_model, Picking, LOOK_PICK, LOOK_WHO};
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::scene::{Button, Scene};

impl Scene {
    /// The open picker: every model, the ones that can't be picked greyed
    /// with why in a few words, under (or over) its chip.
    pub(in crate::scene) fn picker_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let Some(picker) = self.picker.as_ref() else { return Vec::new() };
        let (picking, chosen) = (picker.picking, picker.chosen);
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
        let (sw, sh) = (window.w, window.h);
        let w = 560.0f32.min(sw - 24.0);
        let x = anchor.x.min(window.x + sw - w - 12.0).max(window.x + 12.0);
        let row_h = 30.0;
        let h = 34.0 + offers.len() as f32 * row_h + 8.0;
        let y = if anchor.bottom() + 4.0 + h <= sh - 8.0 { anchor.bottom() + 4.0 } else { (anchor.y - 4.0 - h).max(8.0) };
        let (look, c) = (self.look(), self.ctx());
        let mut quads = look.menu(&c, Rect::new(x, y, w, h));
        let what = match picking {
            Picking::Chat => "THE CHAT",
            Picking::Expand => "EXPAND",
            Picking::Ask => "ASK",
            Picking::Garden => "THE GARDENER",
        };
        let (head, _) = self.fitted(gpu, &format!("MODEL FOR {what} · ↑↓ ENTER · ESC"), LOOK_WHO, w - 32.0);
        self.put(&mut quads, &head, x + 16.0, y + 10.0, t.ink2, 1.0);
        for (i, offer) in offers.iter().enumerate() {
            let ry = y + 34.0 + i as f32 * row_h;
            let row = Rect::new(x + 6.0, ry, w - 12.0, row_h - 2.0);
            if i == chosen {
                quads.extend(look.row_lit(&c, row));
            }
            let on = offer.model == now;
            let name = format!("{} · {}", offer.model.backend.label(), short_model(&offer.model.name()));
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
            self.put(&mut quads, &name_shown, x + 18.0, ry + (row_h - 2.0 - name_shown.h) / 2.0, colour, 1.0);
            // Paid or free, in a word and an edge (never colour alone).
            let cost = self.cost_tag(gpu, &mut quads, offer.model.paid(), x + 18.0 + name_shown.w + 10.0, ry + (row_h - 2.0) / 2.0, LOOK_WHO);
            if !right.is_empty() {
                let (shown, _) = self.fitted(gpu, &right, LOOK_WHO, (x + w - 18.0 - cost.right() - 16.0).max(0.0));
                self.put(&mut quads, &shown, x + w - 18.0 - shown.w, ry + (row_h - 2.0 - shown.h) / 2.0, right_colour, 1.0);
            }
            self.button(row, Button::Pick(i));
        }
        quads
    }
}
