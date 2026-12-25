//! Picking models (moved out of `chat.rs` in split 1d): what each picker
//! offers, the model in use, picking one (the chat's is a swap), Ctrl+M,
//! and the open list's keys and clicks.

use std::time::Instant;

use super::{custom_why, offered_with, why_not, spoken, Offer, Picker, Picking};
use crate::models::{self, Backend, ModelId};
use crate::navigator;
use crate::scene::{Button, Mode, Scene};

impl Scene {
    // ---- models: the pickers and the swap key ----

    /// Every model `picking` lists, and why each that can't be picked can't.
    pub fn offers(&self, picking: Picking) -> Vec<Offer> {
        let mode = picking.mode();
        offered_with(mode, &self.sign_ins.registry).into_iter().map(|model| Offer { why: self.model_why(&model, mode), model }).collect()
    }

    /// Why `model` can't be picked for `mode`, or None: a built-in's lock
    /// and sign-in (`why_not`), or a configured backend's own reasons
    /// (`custom_why`, with the registry and `DELVE_LOCAL` read when the
    /// window opened).
    pub fn model_why(&self, model: &ModelId, mode: models::Mode) -> Option<String> {
        match model.backend {
            Backend::Custom => custom_why(model, mode, &self.sign_ins.registry, self.sign_ins.local_mode),
            backend => why_not(backend, mode, self.sign_ins.got.get(&backend)),
        }
    }

    /// Whether a call on `model` costs money: a configured backend's
    /// `paid` from the registry read when the window opened (never
    /// `ModelId::paid`, which reads the config each time).
    pub fn model_paid(&self, model: &ModelId) -> bool {
        models::paid_for_model(model, &self.sign_ins.registry)
    }

    /// The backend's name for people: "Claude", or a configured backend's
    /// label ("Astra").
    pub fn backend_label(&self, model: &ModelId) -> String {
        match model.backend {
            Backend::Custom => self.sign_ins.registry.get(model.backend_word()).map_or_else(|| model.backend_word().to_string(), |b| b.label.clone()),
            backend => backend.label().to_string(),
        }
    }

    /// "on your Claude login", or "on Astra" for a configured backend (no
    /// login: its key, if any, is the user's own variable).
    pub fn backend_on(&self, model: &ModelId) -> String {
        match model.backend {
            Backend::Custom => format!("on {}", self.backend_label(model)),
            backend => format!("on your {} login", backend.label()),
        }
    }

    /// The model `picking` uses now.
    pub fn picked(&self, picking: Picking) -> ModelId {
        match picking {
            Picking::Chat => self.chat.as_ref().map(|p| p.chat.model.clone()).unwrap_or_else(navigator::default_model),
            Picking::Expand => self.expand_model.clone(),
            Picking::Ask => self.ask_model.clone(),
            Picking::Garden => self.gardener_model.clone(),
        }
    }

    /// Sets `picking`'s model, if it can be picked; says why not otherwise.
    /// The chat's is a swap: a line in the chat, and the next message goes
    /// to the new model with the whole chat. True when it changed.
    pub fn pick_model(&mut self, picking: Picking, model: ModelId) -> bool {
        if let Some(why) = self.model_why(&model, picking.mode()) {
            self.say(format!("{} can't be picked: {why}", model.name()), true);
            return false;
        }
        if !offered_with(picking.mode(), &self.sign_ins.registry).contains(&model) {
            self.say(format!("{} isn't offered for {}", model.name(), picking.mode().name()), true);
            return false;
        }
        if self.picked(picking) == model {
            return false;
        }
        match picking {
            Picking::Chat => {
                let Some(pane) = self.chat.as_mut() else { return false };
                if pane.pending.is_some() {
                    let who = spoken(&pane.chat.model);
                    self.say(format!("{who} is still answering; wait, or Esc stops it, then switch"), true);
                    return false;
                }
                pane.chat.swap(model);
                pane.scroll = 0.0;
            }
            Picking::Expand => self.expand_model = model,
            Picking::Ask => self.ask_model = model,
            Picking::Garden => self.gardener_model = model,
        }
        true
    }

    /// Ctrl+M: the next model that can be picked, round the list.
    pub fn next_model(&mut self, picking: Picking) {
        let offers = self.offers(picking);
        let now = self.picked(picking);
        let at = offers.iter().position(|o| o.model == now);
        let next = (1..=offers.len()).map(|k| at.map_or(k - 1, |a| (a + k) % offers.len())).map(|i| &offers[i]).find(|o| o.pickable() && o.model != now).map(|o| o.model.clone());
        match next {
            Some(model) => {
                self.pick_model(picking, model);
            }
            None => self.say(format!("{} is the only model that can be picked here now", now.name()), false),
        }
    }

    /// The box's model picking: the Expand box's or the `?` box's.
    pub fn box_picking(&self) -> Option<Picking> {
        match self.find.as_ref().map(|f| f.mode) {
            Some(Mode::Expand) => Some(Picking::Expand),
            Some(Mode::Ask) => Some(Picking::Ask),
            _ => None,
        }
    }

    /// Opens the short list under a model chip, on the model in use. The
    /// sign-in checks run again if they're older than a minute.
    pub fn open_picker(&mut self, picking: Picking) {
        self.health_unask();
        self.modal_close(crate::scene::Modal::Status);
        let now = self.picked(picking);
        let chosen = self.offers(picking).iter().position(|o| o.model == now).unwrap_or(0);
        self.picker = Some(Picker { picking, chosen, top: 0 });
        self.sign_ins.check(Instant::now());
    }

    /// The open list's keys (`modal_key`): it takes every key until it
    /// closes. Esc closes it, ↑ ↓ choose, Enter picks, Ctrl+M closes it
    /// and steps to the next model.
    pub(in crate::scene) fn picker_key(&mut self, key: &winit::keyboard::Key, ctrl: bool) {
        use winit::keyboard::{Key, NamedKey};
        match key {
            Key::Named(NamedKey::Escape) => self.picker = None,
            Key::Named(NamedKey::ArrowDown) => self.picker_step(true),
            Key::Named(NamedKey::ArrowUp) => self.picker_step(false),
            Key::Named(NamedKey::Enter) => self.picker_choose(None),
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("m") => {
                if let Some(picking) = self.picker.as_ref().map(|p| p.picking) {
                    self.picker = None;
                    self.next_model(picking);
                }
            }
            _ => {}
        }
    }

    /// A click while the list is open (`modal_click_first`, logical): a
    /// row picks, anywhere else closes it.
    pub(in crate::scene) fn picker_click(&mut self, x: f32, y: f32) {
        match self.button_at(x, y) {
            Some(Button::Pick(row)) => self.picker_choose(Some(row)),
            _ => self.picker = None,
        }
    }

    /// ↑ ↓ in the open list.
    pub fn picker_step(&mut self, down: bool) {
        let count = self.picker.as_ref().map(|p| self.offers(p.picking).len()).unwrap_or(0);
        if let Some(p) = self.picker.as_mut() {
            p.chosen = if down { (p.chosen + 1).min(count.saturating_sub(1)) } else { p.chosen.saturating_sub(1) };
        }
    }

    /// Enter or a click on a row: picks it (and closes the list), or says
    /// why it can't be picked (and keeps the list open).
    pub fn picker_choose(&mut self, row: Option<usize>) {
        let Some(picker) = self.picker.as_ref() else { return };
        let picking = picker.picking;
        let index = row.unwrap_or(picker.chosen);
        let Some(offer) = self.offers(picking).into_iter().nth(index) else { return };
        if let Some(p) = self.picker.as_mut() {
            p.chosen = index;
        }
        match &offer.why {
            Some(why) => self.say(format!("{} can't be picked: {why}", offer.model.name()), true),
            None => {
                self.picker = None;
                self.pick_model(picking, offer.model);
            }
        }
    }
}
