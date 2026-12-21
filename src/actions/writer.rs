//! Live mutation methods and deterministic `keymap.toml` serializer/writer
//! for [`ActionRegistry`].

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use crate::config;

use super::keymap::{self, KeySpec, BANK_NAMES};
use super::{ActionKind, ActionRegistry, ActionScope, BarConfig, BindingConflict, CoreAction};

impl ActionRegistry {
    /// Rebinds `action_id` to `key` in its current scope.
    ///
    /// Enforces fixed global/map navigation primitive rails. If another action
    /// in the same scope already holds `key`, records a [`BindingConflict`]
    /// without clobbering either action's active binding and returns the
    /// recorded conflict(s) so callers can offer Swap/Dismiss.
    pub fn set_binding(&mut self, action_id: &str, key: &str) -> Result<Vec<BindingConflict>, String> {
        let &idx = self
            .by_id
            .get(action_id)
            .ok_or_else(|| format!("unknown action '{action_id}'"))?;
        let spec = KeySpec::parse(key.trim()).map_err(|e| format!("binding for '{action_id}': {e}"))?;
        let scope = self.actions[idx].scope;
        validate_scope_primitive(action_id, scope, spec)?;

        if let Some(occupant) = self.reverse.get(&(scope, spec)) {
            if occupant != action_id {
                let conflict = BindingConflict {
                    scope,
                    key: spec.canonical(),
                    kept_action: occupant.clone(),
                    dropped_action: action_id.to_string(),
                };
                self.conflicts.retain(|c| c.dropped_action != action_id);
                self.conflicts.push(conflict.clone());
                return Ok(vec![conflict]);
            }
            // Already bound to this exact chord: clear any stale conflict on this action.
            self.conflicts.retain(|c| c.dropped_action != action_id);
            return Ok(Vec::new());
        }

        if let Some(old_spec) = self.specs.remove(action_id) {
            self.reverse.remove(&(scope, old_spec));
        }
        self.actions[idx].active_key = Some(spec.canonical());
        self.specs.insert(action_id.to_string(), spec);
        self.reverse.insert((scope, spec), action_id.to_string());
        self.conflicts
            .retain(|c| c.dropped_action != action_id && c.kept_action != action_id);
        Ok(Vec::new())
    }

    /// Atomically exchanges the active chords of two actions in the same scope,
    /// respecting protected-action reachability rails and clearing conflicts
    /// involving either action.
    pub fn swap_bindings(&mut self, action_a: &str, action_b: &str) -> Result<(), String> {
        let &idx_a = self
            .by_id
            .get(action_a)
            .ok_or_else(|| format!("unknown action '{action_a}'"))?;
        let &idx_b = self
            .by_id
            .get(action_b)
            .ok_or_else(|| format!("unknown action '{action_b}'"))?;
        if idx_a == idx_b {
            return Ok(());
        }
        let scope_a = self.actions[idx_a].scope;
        let scope_b = self.actions[idx_b].scope;
        if scope_a != scope_b {
            return Err(format!(
                "cannot swap '{action_a}' ({}) with '{action_b}' ({}): different scopes",
                scope_a.as_str(),
                scope_b.as_str()
            ));
        }

        let spec_a = self.specs.get(action_a).copied();
        let spec_b = self.specs.get(action_b).copied();

        if is_protected(action_a) && spec_b.is_none() {
            return Err(format!("cannot unbind '{action_a}' (must stay reachable from the keyboard)"));
        }
        if is_protected(action_b) && spec_a.is_none() {
            return Err(format!("cannot unbind '{action_b}' (must stay reachable from the keyboard)"));
        }

        if let Some(sa) = spec_a {
            self.reverse.remove(&(scope_a, sa));
            self.specs.remove(action_a);
        }
        if let Some(sb) = spec_b {
            self.reverse.remove(&(scope_b, sb));
            self.specs.remove(action_b);
        }

        match spec_b {
            Some(sb) => {
                self.actions[idx_a].active_key = Some(sb.canonical());
                self.specs.insert(action_a.to_string(), sb);
                self.reverse.insert((scope_a, sb), action_a.to_string());
            }
            None => {
                self.actions[idx_a].active_key = None;
            }
        }
        match spec_a {
            Some(sa) => {
                self.actions[idx_b].active_key = Some(sa.canonical());
                self.specs.insert(action_b.to_string(), sa);
                self.reverse.insert((scope_b, sa), action_b.to_string());
            }
            None => {
                self.actions[idx_b].active_key = None;
            }
        }

        self.conflicts.retain(|c| {
            c.kept_action != action_a
                && c.dropped_action != action_a
                && c.kept_action != action_b
                && c.dropped_action != action_b
        });
        Ok(())
    }

    /// Unbinds `action_id`, refusing protected actions (`core.guide`, `core.toggle_settings`, `core.toggle_studio`, `core.command_palette`).
    pub fn unbind(&mut self, action_id: &str) -> Result<(), String> {
        let &idx = self
            .by_id
            .get(action_id)
            .ok_or_else(|| format!("unknown action '{action_id}'"))?;
        if is_protected(action_id) {
            return Err(format!("cannot unbind '{action_id}' (must stay reachable from the keyboard)"));
        }
        let scope = self.actions[idx].scope;
        if let Some(old_spec) = self.specs.remove(action_id) {
            self.reverse.remove(&(scope, old_spec));
        }
        self.actions[idx].active_key = None;
        self.conflicts
            .retain(|c| c.dropped_action != action_id && c.kept_action != action_id);
        Ok(())
    }

    /// Dismisses a recorded binding conflict between `kept_action` and `dropped_action`.
    pub fn dismiss_conflict(&mut self, kept_action: &str, dropped_action: &str) {
        self.conflicts
            .retain(|c| !(c.kept_action == kept_action && c.dropped_action == dropped_action));
    }

    /// Sets `[bar] hidden` (hides map key banks while keeping hotkeys active).
    pub fn set_bar_hidden(&mut self, hidden: bool) {
        self.bar.hidden = hidden;
    }

    /// Shows or hides one action ID on the bottom bar (`[bar] hide = [...]`).
    pub fn set_bar_action_hidden(&mut self, action_id: &str, hidden: bool) -> Result<(), String> {
        if !self.by_id.contains_key(action_id) {
            return Err(format!("unknown action '{action_id}'"));
        }
        if hidden {
            if !self.bar.hide.iter().any(|id| id == action_id) {
                self.bar.hide.push(action_id.to_string());
            }
        } else {
            self.bar.hide.retain(|id| id != action_id);
        }
        Ok(())
    }

    /// Toggles whether `action_id` is hidden on the bottom bar; returns the new hidden state.
    pub fn toggle_bar_hide(&mut self, action_id: &str) -> Result<bool, String> {
        if !self.by_id.contains_key(action_id) {
            return Err(format!("unknown action '{action_id}'"));
        }
        let now_hidden = !self.bar.hide.iter().any(|id| id == action_id);
        self.set_bar_action_hidden(action_id, now_hidden)?;
        Ok(now_hidden)
    }

    /// Replaces the action order for one map bottom-bar bank (`page`, `move`, `ai`, `open`, `view`).
    pub fn reorder_bar_bank(&mut self, bank: &str, action_ids: Vec<String>) -> Result<(), String> {
        if !BANK_NAMES.contains(&bank) {
            return Err(format!(
                "unknown [bar.banks] bank '{bank}' (expected one of: {})",
                BANK_NAMES.join(", ")
            ));
        }
        for id in &action_ids {
            keymap::validate_action_id(id)?;
        }
        self.bar.banks.insert(bank.to_string(), action_ids);
        Ok(())
    }

    /// Resets all keybindings, bar overrides, conflicts, and warnings to built-in defaults
    /// (retaining discovered plugin actions as unbound).
    pub fn reset_to_defaults(&mut self) {
        self.actions.retain(|a| a.kind != ActionKind::Workflow);
        self.by_id.clear();
        self.specs.clear();
        self.reverse.clear();
        self.bar = BarConfig::default();
        self.conflicts.clear();
        self.warnings.clear();

        for (idx, act) in self.actions.iter_mut().enumerate() {
            self.by_id.insert(act.id.clone(), idx);
            match act.kind {
                ActionKind::Core => {
                    if let Some(core) = CoreAction::from_id(&act.id) {
                        act.scope = core.scope();
                        if let Some(default_key) = core.default_key() {
                            let spec = KeySpec::parse(default_key).expect("built-in default key is valid");
                            let canonical = spec.canonical();
                            act.active_key = Some(canonical);
                            self.specs.insert(act.id.clone(), spec);
                            self.reverse.insert((act.scope, spec), act.id.clone());
                        } else {
                            act.active_key = None;
                        }
                    }
                }
                ActionKind::Plugin => {
                    act.scope = ActionScope::Map;
                    act.active_key = None;
                }
                ActionKind::Workflow => {}
            }
        }
    }

    /// Serializes only non-default overrides cleanly into `keymap.toml` syntax,
    /// round-tripping through [`ActionRegistry::from_keymap_str`].
    pub fn to_toml(&self) -> String {
        let mut global_keys: BTreeMap<&str, &str> = BTreeMap::new();
        let mut map_keys: BTreeMap<&str, &str> = BTreeMap::new();

        for act in &self.actions {
            let is_override = match act.kind {
                ActionKind::Core => act.active_key != act.default_key,
                ActionKind::Plugin | ActionKind::Workflow => act.active_key.is_some(),
            };
            if !is_override {
                continue;
            }
            let val = act.active_key.as_deref().unwrap_or("");
            match act.scope {
                ActionScope::Global => {
                    global_keys.insert(act.id.as_str(), val);
                }
                ActionScope::Map => {
                    map_keys.insert(act.id.as_str(), val);
                }
            }
        }

        let mut out = String::new();
        if !global_keys.is_empty() {
            out.push_str("[keys.global]\n");
            for (id, chord) in &global_keys {
                let _ = writeln!(out, "{} = {}", config::toml_quote(id), config::toml_quote(chord));
            }
        }
        if !map_keys.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str("[keys.map]\n");
            for (id, chord) in &map_keys {
                let _ = writeln!(out, "{} = {}", config::toml_quote(id), config::toml_quote(chord));
            }
        }
        if self.bar.hidden || !self.bar.hide.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str("[bar]\n");
            if self.bar.hidden {
                out.push_str("hidden = true\n");
            }
            if !self.bar.hide.is_empty() {
                let items: Vec<String> = self.bar.hide.iter().map(|s| config::toml_quote(s)).collect();
                let _ = writeln!(out, "hide = [{}]", items.join(", "));
            }
        }
        if !self.bar.banks.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str("[bar.banks]\n");
            for (bank, ids) in &self.bar.banks {
                let items: Vec<String> = ids.iter().map(|s| config::toml_quote(s)).collect();
                let _ = writeln!(out, "{bank} = [{}]", items.join(", "));
            }
        }
        if out.is_empty() {
            out.push_str("# Delve keymap overrides\n");
        }
        out
    }

    /// Atomically writes `self.to_toml()` to `path` via a sibling temp file + rename.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        config::write_atomic(path, &self.to_toml())
    }
}

fn is_protected(action_id: &str) -> bool {
    CoreAction::from_id(action_id).is_some_and(CoreAction::unbind_protected)
}

fn validate_scope_primitive(action_id: &str, scope: ActionScope, spec: KeySpec) -> Result<(), String> {
    match scope {
        ActionScope::Global if spec.is_fixed_global_primitive() => Err(format!(
            "cannot bind fixed navigation/typing key '{}' to '{action_id}' in global scope (use Ctrl, Alt, or a function key)",
            spec.canonical()
        )),
        ActionScope::Map if spec.is_fixed_navigation_primitive() => Err(format!(
            "cannot bind fixed navigation primitive '{}' to '{action_id}' in map scope",
            spec.canonical()
        )),
        _ => Ok(()),
    }
}
