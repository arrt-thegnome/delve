//! Controls tab (`Alt+3`) state and live `ActionRegistry` mutations:
//! IME-safe filtering, press-to-record hotkey capture, conflict Swap/Dismiss,
//! protected-action rails, `[bar.banks]` live reorder + Hide/Show, and Reset.

use delve::actions::{ActionDef, ActionScope, CoreAction};
use winit::keyboard::{Key, NamedKey};

use crate::scene::caps;
use crate::scene::Scene;

/// Default action ordering for each map bottom-bar bank (matches `src/scene/bar.rs`).
pub(super) fn default_bank_actions(bank: &str) -> &'static [&'static str] {
    match bank {
        "page" => &[
            "core.delete", "core.rename", "core.add", "core.write", "core.label",
            "core.stance", "core.question", "core.hold", "core.drop_held",
        ],
        "move" => &["core.back", "core.level_up", "core.notes", "core.level_down", "core.open_find"],
        "ai" => &[
            "core.ask", "core.agent", "core.expand", "core.toggle_chat", "core.toggle_debrief",
            "core.toggle_runs", "core.open_review", "core.accept", "core.put_back",
        ],
        "open" => &["core.guide", "core.toggle_health", "core.toggle_settings", "core.toggle_files"],
        "view" => &[
            "core.toggle_timeline", "core.toggle_lineage", "core.toggle_sides",
            "core.toggle_pdf_cover", "core.toggle_like_this",
        ],
        _ => &[],
    }
}

/// Interactive state for the Controls tab held on `StudioPane`.
#[derive(Debug, Clone)]
pub struct ControlsState {
    pub filter_buf: String,
    pub editing_filter: bool,
    pub scope_filter: Option<ActionScope>,
    pub recording_action: Option<String>,
    pub err: Option<String>,
    pub selected_bank: &'static str,
}

impl Default for ControlsState {
    fn default() -> Self {
        Self {
            filter_buf: String::new(),
            editing_filter: false,
            scope_filter: None,
            recording_action: None,
            err: None,
            selected_bank: "page",
        }
    }
}

impl ControlsState {
    pub fn matches(&self, act: &ActionDef) -> bool {
        if let Some(scope) = self.scope_filter {
            if act.scope != scope {
                return false;
            }
        }
        let q = self.filter_buf.trim().to_ascii_lowercase();
        if q.is_empty() {
            return true;
        }
        let key_str = act.active_key.as_deref().unwrap_or("unbound");
        act.id.to_ascii_lowercase().contains(&q)
            || act.label.to_ascii_lowercase().contains(&q)
            || key_str.to_ascii_lowercase().contains(&q)
            || act.scope.as_str().contains(&q)
    }
}

fn is_bare_modifier(key: &Key) -> bool {
    matches!(
        key,
        Key::Named(
            NamedKey::Control
                | NamedKey::Shift
                | NamedKey::Alt
                | NamedKey::Meta
                | NamedKey::AltGraph
        )
    )
}

pub(super) fn is_protected_id(id: &str) -> bool {
    CoreAction::from_id(id).is_some_and(CoreAction::unbind_protected)
}

impl Scene {
    pub(super) fn controls_filtered_ids(&self) -> Vec<String> {
        let Some(c) = self.studio.as_ref().map(|p| &p.controls) else {
            return Vec::new();
        };
        self.actions
            .all_actions()
            .iter()
            .filter(|a| c.matches(a))
            .map(|a| a.id.clone())
            .collect()
    }

    pub(super) fn controls_bank_ids(&self, bank: &str) -> Vec<String> {
        if let Some(custom) = self.actions.bar().banks.get(bank) {
            custom.clone()
        } else {
            default_bank_actions(bank).iter().map(|s| (*s).to_string()).collect()
        }
    }

    pub(super) fn controls_row_count(&self) -> usize {
        let bank = self.studio.as_ref().map_or("page", |p| p.controls.selected_bank);
        1 + self.controls_filtered_ids().len() + 1 + self.controls_bank_ids(bank).len() + 1
    }

    pub(super) fn studio_focus_filter(&mut self) {
        if let Some(p) = self.studio.as_mut() {
            p.editing_colour = None;
            p.editing_name = false;
            p.export.editing = None;
            p.controls.recording_action = None;
            p.controls.editing_filter = true;
            p.row = 0;
            p.follow = true;
        }
    }

    pub(super) fn studio_start_record(&mut self, action_id: String) {
        if let Some(p) = self.studio.as_mut() {
            p.editing_colour = None;
            p.editing_name = false;
            p.controls.editing_filter = false;
            p.export.editing = None;
            p.controls.recording_action = Some(action_id);
            p.controls.err = None;
        }
    }

    /// True while Controls press-to-record is waiting for the next key press.
    pub fn studio_is_recording(&self) -> bool {
        self.studio.as_ref().is_some_and(|p| p.controls.recording_action.is_some())
    }

    /// Captures the next non-modifier keypress when Controls press-to-record is active.
    pub fn studio_record_key(&mut self, key: &Key, ctrl: bool, shift: bool, alt: bool) -> bool {
        let Some(action_id) = self.studio.as_ref().and_then(|p| p.controls.recording_action.clone()) else {
            return false;
        };
        if is_bare_modifier(key) {
            return true;
        }
        if matches!(key, Key::Named(NamedKey::Escape)) && !ctrl && !shift && !alt {
            if let Some(p) = self.studio.as_mut() {
                p.controls.recording_action = None;
                p.controls.err = None;
            }
            return true;
        }
        let Some(spec) = caps::key_spec_from_winit(key, ctrl, shift, alt) else {
            if let Some(p) = self.studio.as_mut() {
                p.controls.recording_action = None;
                p.controls.err = Some("Key cannot be bound as a shortcut".into());
            }
            return true;
        };
        let chord = spec.canonical();
        match self.actions.set_binding(&action_id, &chord) {
            Ok(conflicts) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.recording_action = None;
                    p.controls.err = None;
                    p.controls_dirty = true;
                    p.dirty = true;
                }
                if conflicts.is_empty() {
                    self.say(format!("Bound {action_id} to {chord}"), false);
                } else {
                    self.say(format!("Conflict on {chord}: Swap or Dismiss in Controls"), true);
                }
            }
            Err(msg) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.recording_action = None;
                    p.controls.err = Some(msg.clone());
                }
                self.say(msg, true);
            }
        }
        true
    }

    pub(super) fn studio_unbind_action(&mut self, action_id: &str) {
        match self.actions.unbind(action_id) {
            Ok(()) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.recording_action = None;
                    p.controls.err = None;
                    p.controls_dirty = true;
                    p.dirty = true;
                }
                self.say(format!("Unbound {action_id}"), false);
            }
            Err(msg) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.recording_action = None;
                    p.controls.err = Some(msg.clone());
                }
                self.say(msg, true);
            }
        }
    }

    pub(super) fn studio_swap_conflict(&mut self, kept: &str, dropped: &str) {
        match self.actions.swap_bindings(kept, dropped) {
            Ok(()) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.err = None;
                    p.controls_dirty = true;
                    p.dirty = true;
                }
                self.say(format!("Swapped bindings: {kept} <-> {dropped}"), false);
            }
            Err(msg) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.err = Some(msg.clone());
                }
                self.say(msg, true);
            }
        }
    }

    pub(super) fn studio_dismiss_conflict(&mut self, kept: &str, dropped: &str) {
        self.actions.dismiss_conflict(kept, dropped);
        if let Some(p) = self.studio.as_mut() {
            p.controls.err = None;
        }
    }

    pub(super) fn studio_bar_toggle_hidden(&mut self) {
        let now_hidden = !self.actions.bar().hidden;
        self.actions.set_bar_hidden(now_hidden);
        if let Some(p) = self.studio.as_mut() {
            p.controls.err = None;
            p.controls_dirty = true;
            p.dirty = true;
        }
    }

    pub(super) fn studio_bar_toggle_hide(&mut self, action_id: &str) {
        match self.actions.toggle_bar_hide(action_id) {
            Ok(_) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.err = None;
                    p.controls_dirty = true;
                    p.dirty = true;
                }
            }
            Err(msg) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.err = Some(msg);
                }
            }
        }
    }

    pub(super) fn studio_bar_move(&mut self, bank: &str, idx: usize, delta: i32) {
        let mut ids = self.controls_bank_ids(bank);
        let target = idx as isize + delta as isize;
        if idx >= ids.len() || target < 0 || target as usize >= ids.len() {
            return;
        }
        ids.swap(idx, target as usize);
        match self.actions.reorder_bar_bank(bank, ids) {
            Ok(()) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.err = None;
                    p.controls_dirty = true;
                    p.dirty = true;
                }
            }
            Err(msg) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.err = Some(msg);
                }
            }
        }
    }

    pub(super) fn studio_reset_defaults(&mut self) {
        self.actions.reset_to_defaults();
        if let Some(p) = self.studio.as_mut() {
            p.controls.recording_action = None;
            p.controls.err = None;
            p.controls_dirty = true;
            p.dirty = true;
        }
        self.say("Controls reset to defaults (Ctrl+S saves)".into(), false);
    }
}
