//! Headless Action Registry (`core.*`, `plugin.*`, `workflow.*`) and
//! `$XDG_CONFIG_HOME/delve/keymap.toml` / `[bar]` config seam.
//!
//! Both keyboard shortcuts and UI keycaps read from one shared [`ActionRegistry`]
//! so rebound hotkeys stay in sync across dispatch, drawn caps, lamps, previews,
//! pulses, and `delve actions`.

pub mod core;
pub mod keymap;
pub mod writer;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::config;
use crate::plugin::{self, ActionSpec, DiscoveryReport};

pub use self::core::CoreAction;
pub use self::keymap::{KeyCodeSpec, KeySpec, BANK_NAMES};

/// Which dispatch scope an action belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionScope {
    Global,
    Map,
}

impl ActionScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            ActionScope::Global => "global",
            ActionScope::Map => "map",
        }
    }
}

/// Which namespace owns an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionKind {
    Core,
    Plugin,
    Workflow,
}

impl ActionKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            ActionKind::Core => "core",
            ActionKind::Plugin => "plugin",
            ActionKind::Workflow => "workflow",
        }
    }
}

/// One registered action in the registry.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ActionDef {
    pub id: String,
    pub kind: ActionKind,
    pub scope: ActionScope,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_key: Option<String>,
    pub active_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bank: Option<String>,
}

/// A same-scope duplicate chord conflict (the first binding is kept; the second is dropped).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct BindingConflict {
    pub scope: ActionScope,
    pub key: String,
    pub kept_action: String,
    pub dropped_action: String,
}

/// `[bar]` customization from `keymap.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct BarConfig {
    pub hidden: bool,
    pub hide: Vec<String>,
    pub banks: BTreeMap<String, Vec<String>>,
}

/// A registered `plugin.<plugin>.<action>` entry bound to its owning plugin manifest spec.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RegisteredPluginAction {
    pub plugin_id: String,
    pub spec: ActionSpec,
}

/// Serializable summary returned by `delve actions --json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ActionReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keymap_path: Option<PathBuf>,
    pub actions: Vec<ActionDef>,
    pub bar: BarConfig,
    pub conflicts: Vec<BindingConflict>,
    pub warnings: Vec<String>,
}

/// Shared Action Registry mapping scopes + chords <-> action IDs plus `[bar]` config.
#[derive(Debug, Clone)]
pub struct ActionRegistry {
    keymap_path: Option<PathBuf>,
    actions: Vec<ActionDef>,
    by_id: HashMap<String, usize>,
    specs: HashMap<String, KeySpec>,
    reverse: HashMap<(ActionScope, KeySpec), String>,
    plugin_actions: BTreeMap<String, RegisteredPluginAction>,
    bar: BarConfig,
    conflicts: Vec<BindingConflict>,
    warnings: Vec<String>,
}

impl ActionRegistry {
    /// Pure built-in defaults (no `keymap.toml`, no plugins).
    pub fn default_only() -> Self {
        let empty = DiscoveryReport { plugins_dir: PathBuf::new(), plugins: Vec::new(), errors: Vec::new() };
        Self::build(None, keymap::ParsedKeymap::default(), &empty)
    }

    /// Loads `keymap.toml` and enabled user plugins from the standard XDG config paths.
    pub fn load() -> Result<Self, String> {
        let cfg = config::load();
        let plugins = plugin::discover(&cfg);
        Self::load_from(&config::keymap_file(), &plugins)
    }

    /// Loads `keymap.toml` + enabled plugins, falling back to defaults + enabled plugins on error.
    pub fn load_or_default() -> (Self, Option<String>) {
        let cfg = config::load();
        let plugins = plugin::discover(&cfg);
        let path = config::keymap_file();
        match Self::load_from(&path, &plugins) {
            Ok(reg) => (reg, None),
            Err(err) => (Self::build(Some(path), keymap::ParsedKeymap::default(), &plugins), Some(err)),
        }
    }

    /// Loads from an explicit `keymap_path` (missing file = defaults) and `plugins`.
    pub fn load_from(keymap_path: &Path, plugins: &DiscoveryReport) -> Result<Self, String> {
        let parsed = match fs::read_to_string(keymap_path) {
            Ok(text) => keymap::parse_keymap(&text).map_err(|e| format!("{}: {e}", keymap_path.display()))?,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => keymap::ParsedKeymap::default(),
            Err(err) => return Err(format!("can't read {}: {err}", keymap_path.display())),
        };
        Ok(Self::build(Some(keymap_path.to_path_buf()), parsed, plugins))
    }

    /// Builds a registry directly from `keymap.toml` text and discovered `plugins`.
    pub fn from_keymap_str(toml_text: &str, plugins: &DiscoveryReport) -> Result<Self, String> {
        let parsed = keymap::parse_keymap(toml_text)?;
        Ok(Self::build(None, parsed, plugins))
    }

    fn build(keymap_path: Option<PathBuf>, parsed: keymap::ParsedKeymap, plugins: &DiscoveryReport) -> Self {
        let mut actions = Vec::new();
        let mut by_id = HashMap::new();
        let mut specs = HashMap::new();
        let mut plugin_actions = BTreeMap::new();
        let mut disabled_plugin_actions = HashMap::new();
        let mut warnings = Vec::new();

        // 1. Register all built-in CoreActions.
        for core in CoreAction::ALL {
            let id = core.id().to_string();
            let parsed_default = core.default_key().map(|k| KeySpec::parse(k).expect("built-in default key is valid"));
            let canonical = parsed_default.as_ref().map(KeySpec::canonical);
            let idx = actions.len();
            actions.push(ActionDef {
                id: id.clone(),
                kind: ActionKind::Core,
                scope: core.scope(),
                label: core.label().to_string(),
                default_key: canonical.clone(),
                active_key: canonical,
                bank: core.default_bank().map(str::to_string),
            });
            by_id.insert(id.clone(), idx);
            if let Some(spec) = parsed_default {
                specs.insert(id, spec);
            }
        }

        // 2. Register [[actions]] from enabled plugins (track disabled for clear warnings).
        for loaded in &plugins.plugins {
            for act in &loaded.manifest.actions {
                let full_id = format!("plugin.{}.{}", loaded.manifest.id, act.id);
                if !loaded.enabled {
                    disabled_plugin_actions.insert(full_id, loaded.manifest.id.clone());
                    continue;
                }
                if by_id.contains_key(&full_id) {
                    continue;
                }
                let idx = actions.len();
                actions.push(ActionDef {
                    id: full_id.clone(),
                    kind: ActionKind::Plugin,
                    scope: ActionScope::Map,
                    label: act.label.clone(),
                    default_key: None,
                    active_key: None,
                    bank: None,
                });
                by_id.insert(full_id.clone(), idx);
                plugin_actions.insert(
                    full_id,
                    RegisteredPluginAction { plugin_id: loaded.manifest.id.clone(), spec: act.clone() },
                );
            }
        }

        // 3. Apply keymap.toml overrides.
        let mut overridden = HashSet::new();
        for ov in parsed.overrides {
            if let Some(&idx) = by_id.get(&ov.action_id) {
                actions[idx].scope = ov.scope;
                match ov.key {
                    Some(spec) => {
                        actions[idx].active_key = Some(spec.canonical());
                        specs.insert(ov.action_id.clone(), spec);
                    }
                    None => {
                        actions[idx].active_key = None;
                        specs.remove(&ov.action_id);
                    }
                }
                overridden.insert(ov.action_id);
            } else if ov.action_id.starts_with("workflow.") {
                let wf_name = ov.action_id.strip_prefix("workflow.").unwrap_or(&ov.action_id);
                warnings.push(format!("keymap.toml: workflow '{}' is not installed yet", ov.action_id));
                let idx = actions.len();
                let active_key = ov.key.map(|s| s.canonical());
                actions.push(ActionDef {
                    id: ov.action_id.clone(),
                    kind: ActionKind::Workflow,
                    scope: ov.scope,
                    label: wf_name.to_string(),
                    default_key: None,
                    active_key,
                    bank: None,
                });
                by_id.insert(ov.action_id.clone(), idx);
                if let Some(spec) = ov.key {
                    specs.insert(ov.action_id.clone(), spec);
                }
                overridden.insert(ov.action_id);
            } else if let Some(plug) = disabled_plugin_actions.get(&ov.action_id) {
                warnings.push(format!(
                    "keymap.toml: plugin action '{}' belongs to disabled plugin '{plug}'",
                    ov.action_id
                ));
            } else {
                warnings.push(format!("keymap.toml: unknown plugin action '{}'", ov.action_id));
            }
        }

        // 4. Warn on unknown/disabled plugin.* or workflow.* IDs referenced in [bar].
        let mut bar_refs = Vec::new();
        for id in &parsed.bar.hide {
            bar_refs.push(id.clone());
        }
        for ids in parsed.bar.banks.values() {
            for id in ids {
                bar_refs.push(id.clone());
            }
        }
        let mut warned_bar = HashSet::new();
        for id in bar_refs {
            if by_id.contains_key(&id) || !warned_bar.insert(id.clone()) {
                continue;
            }
            if id.starts_with("workflow.") {
                let wf_name = id.strip_prefix("workflow.").unwrap_or(&id);
                warnings.push(format!("keymap.toml: workflow '{id}' in [bar] is not installed yet"));
                let idx = actions.len();
                actions.push(ActionDef {
                    id: id.clone(),
                    kind: ActionKind::Workflow,
                    scope: ActionScope::Map,
                    label: wf_name.to_string(),
                    default_key: None,
                    active_key: None,
                    bank: None,
                });
                by_id.insert(id, idx);
            } else if let Some(plug) = disabled_plugin_actions.get(&id) {
                warnings.push(format!("keymap.toml: [bar] plugin action '{id}' belongs to disabled plugin '{plug}'"));
            } else if id.starts_with("plugin.") {
                warnings.push(format!("keymap.toml: [bar] unknown plugin action '{id}'"));
            }
        }

        // 5. Build reverse lookup table without clobbering the first binding on conflict.
        // Index unchanged defaults first, then user overrides in deterministic action order.
        // Dropped actions have their active_key and spec cleared so UI caps and CLI never
        // display or match a dropped chord.
        let mut reverse: HashMap<(ActionScope, KeySpec), String> = HashMap::new();
        let mut conflicts = Vec::new();
        let mut dropped_indices = Vec::new();
        for pass_overridden in [false, true] {
            for (idx, act) in actions.iter().enumerate() {
                if overridden.contains(&act.id) != pass_overridden {
                    continue;
                }
                let Some(&spec) = specs.get(&act.id) else { continue };
                let key = (act.scope, spec);
                if let Some(existing) = reverse.get(&key) {
                    conflicts.push(BindingConflict {
                        scope: act.scope,
                        key: spec.canonical(),
                        kept_action: existing.clone(),
                        dropped_action: act.id.clone(),
                    });
                    dropped_indices.push(idx);
                } else {
                    reverse.insert(key, act.id.clone());
                }
            }
        }
        for idx in dropped_indices {
            let id = actions[idx].id.clone();
            actions[idx].active_key = None;
            specs.remove(&id);
        }

        // 6. Safety rail: protected actions (`core.guide`, `core.toggle_settings`,
        // `core.toggle_studio`, `core.command_palette`) must always remain reachable even
        // if a user override collided and was dropped (or if restoring one protected
        // action evicted another from its default chord). Loop until fixpoint (distinct
        // defaults: F1, Ctrl+,, Ctrl+Shift+D, Ctrl+P).
        loop {
            let mut restored = false;
            for protected in [
                CoreAction::Guide,
                CoreAction::ToggleSettings,
                CoreAction::ToggleStudio,
                CoreAction::CommandPalette,
            ] {
                let id = protected.id();
                let Some(&idx) = by_id.get(id) else { continue };
                if actions[idx].active_key.is_some() {
                    continue;
                }
                let default_scope = protected.scope();
                let default_spec = KeySpec::parse(protected.default_key().expect("protected core action has a default key"))
                    .expect("built-in default key is valid");
                let key = (default_scope, default_spec);
                if let Some(occupant_id) = reverse.remove(&key) {
                    if let Some(&occ_idx) = by_id.get(&occupant_id) {
                        actions[occ_idx].active_key = None;
                    }
                    specs.remove(&occupant_id);
                    conflicts.push(BindingConflict {
                        scope: default_scope,
                        key: default_spec.canonical(),
                        kept_action: id.to_string(),
                        dropped_action: occupant_id,
                    });
                }
                actions[idx].scope = default_scope;
                actions[idx].active_key = Some(default_spec.canonical());
                specs.insert(id.to_string(), default_spec);
                reverse.insert(key, id.to_string());
                restored = true;
            }
            if !restored {
                break;
            }
        }

        ActionRegistry {
            keymap_path,
            actions,
            by_id,
            specs,
            reverse,
            plugin_actions,
            bar: parsed.bar,
            conflicts,
            warnings,
        }
    }

    /// Resolves a live keyboard press in `scope` to its bound action ID, handling US
    /// shifted-punctuation layout variants without overriding explicit exact bindings,
    /// and secondary default aliases (e.g. `Ctrl+O` -> `core.open_find`) when the
    /// action still uses its default binding and no action claims that chord.
    pub fn resolve(&self, scope: ActionScope, pressed: &KeySpec) -> Option<&str> {
        if let Some(id) = self.reverse.get(&(scope, *pressed)) {
            return Some(id.as_str());
        }
        for alt in keymap::layout_fallbacks(*pressed) {
            if let Some(id) = self.reverse.get(&(scope, alt)) {
                return Some(id.as_str());
            }
        }
        for core in CoreAction::ALL {
            if core.scope() != scope {
                continue;
            }
            for &alias in core.default_aliases() {
                let alias_spec = KeySpec::parse(alias).expect("built-in default alias is valid");
                if alias_spec != *pressed {
                    continue;
                }
                let Some(act) = self.action(core.id()) else { continue };
                if act.scope != core.scope() || act.active_key.as_deref() != act.default_key.as_deref() {
                    continue;
                }
                if self.reverse.contains_key(&(ActionScope::Global, alias_spec))
                    || self.reverse.contains_key(&(ActionScope::Map, alias_spec))
                {
                    continue;
                }
                return Some(core.id());
            }
        }
        None
    }

    /// Active canonical key string for `action_id`, or `None` if unbound/unknown.
    pub fn key_for(&self, action_id: &str) -> Option<&str> {
        let &idx = self.by_id.get(action_id)?;
        self.actions[idx].active_key.as_deref()
    }

    /// Active parsed [`KeySpec`] for `action_id`, or `None` if unbound/unknown.
    pub fn key_spec_for(&self, action_id: &str) -> Option<&KeySpec> {
        self.specs.get(action_id)
    }

    /// Metadata for one registered action.
    pub fn action(&self, action_id: &str) -> Option<&ActionDef> {
        let &idx = self.by_id.get(action_id)?;
        self.actions.get(idx)
    }

    /// Registered plugin action spec for `plugin.<plugin>.<action>`.
    pub fn plugin_action(&self, action_id: &str) -> Option<&RegisteredPluginAction> {
        self.plugin_actions.get(action_id)
    }

    /// Recorded same-scope duplicate chord conflicts.
    pub fn conflicts(&self) -> &[BindingConflict] {
        &self.conflicts
    }

    /// Non-fatal warnings (unknown/disabled `plugin.*` or `workflow.*` IDs).
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// `[bar]` customization config.
    pub fn bar(&self) -> &BarConfig {
        &self.bar
    }

    /// All registered actions (core + enabled plugins + referenced workflows).
    pub fn all_actions(&self) -> &[ActionDef] {
        &self.actions
    }

    /// Full serializable report for `delve actions --json`.
    pub fn report(&self) -> ActionReport {
        ActionReport {
            keymap_path: self.keymap_path.clone(),
            actions: self.actions.clone(),
            bar: self.bar.clone(),
            conflicts: self.conflicts.clone(),
            warnings: self.warnings.clone(),
        }
    }
}

#[cfg(test)]
mod tests;
