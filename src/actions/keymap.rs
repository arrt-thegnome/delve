//! Key chord parsing (`KeySpec`) and `$XDG_CONFIG_HOME/delve/keymap.toml` validation.

use std::collections::BTreeMap;
use std::fmt;

use crate::plugin::valid_id;

use super::{ActionScope, BarConfig, CoreAction};

/// Allowed map bottom-bar bank names in `[bar.banks]`.
pub const BANK_NAMES: &[&str] = &["page", "move", "ai", "open", "view"];

/// A headless key identifier (independent of `winit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeyCodeSpec {
    /// Lowercase ASCII letter, digit, or punctuation character.
    Char(char),
    Enter,
    Escape,
    Delete,
    Tab,
    Backspace,
    Home,
    End,
    Space,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    /// Function key `F1`..=`F12`.
    F(u8),
}

impl KeyCodeSpec {
    /// Canonical display token matching Delve's keycap faces.
    pub fn canonical(self) -> String {
        match self {
            KeyCodeSpec::Char(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase().to_string(),
            KeyCodeSpec::Char(c) => c.to_string(),
            KeyCodeSpec::Enter => "Enter".into(),
            KeyCodeSpec::Escape => "Esc".into(),
            KeyCodeSpec::Delete => "Del".into(),
            KeyCodeSpec::Tab => "Tab".into(),
            KeyCodeSpec::Backspace => "Backspace".into(),
            KeyCodeSpec::Home => "Home".into(),
            KeyCodeSpec::End => "End".into(),
            KeyCodeSpec::Space => "Space".into(),
            KeyCodeSpec::PageUp => "Page Up".into(),
            KeyCodeSpec::PageDown => "Page Down".into(),
            KeyCodeSpec::ArrowUp => "↑".into(),
            KeyCodeSpec::ArrowDown => "↓".into(),
            KeyCodeSpec::ArrowLeft => "←".into(),
            KeyCodeSpec::ArrowRight => "→".into(),
            KeyCodeSpec::F(n) => format!("F{n}"),
        }
    }
}

/// A parsed keyboard chord (`Ctrl`, `Shift`, `Alt` + key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeySpec {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: KeyCodeSpec,
}

impl KeySpec {
    /// Parses a chord string like `"Ctrl+Shift+O"`, `"F6"`, `"?"`, `"Ctrl+↑"`.
    pub fn parse(raw: &str) -> Result<KeySpec, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err("empty key chord".into());
        }
        let (mut ctrl, mut shift, mut alt) = (false, false, false);
        let mut rest = trimmed;
        loop {
            if let Some(after) = strip_prefix_ci(rest, "Ctrl+") {
                if ctrl {
                    return Err(format!("duplicate Ctrl modifier in '{raw}'"));
                }
                if after.is_empty() {
                    return Err(format!("missing key after modifier in '{raw}'"));
                }
                ctrl = true;
                rest = after;
            } else if let Some(after) = strip_prefix_ci(rest, "Shift+") {
                if shift {
                    return Err(format!("duplicate Shift modifier in '{raw}'"));
                }
                if after.is_empty() {
                    return Err(format!("missing key after modifier in '{raw}'"));
                }
                shift = true;
                rest = after;
            } else if let Some(after) = strip_prefix_ci(rest, "Alt+") {
                if alt {
                    return Err(format!("duplicate Alt modifier in '{raw}'"));
                }
                if after.is_empty() {
                    return Err(format!("missing key after modifier in '{raw}'"));
                }
                alt = true;
                rest = after;
            } else {
                break;
            }
        }
        let key = parse_key_code(rest).ok_or_else(|| format!("invalid key chord '{raw}'"))?;
        Ok(KeySpec { ctrl, shift, alt, key })
    }

    /// Canonical string representation matching Delve's keycap labels.
    pub fn canonical(&self) -> String {
        let mut out = String::new();
        if self.ctrl {
            out.push_str("Ctrl+");
        }
        if self.shift {
            out.push_str("Shift+");
        }
        if self.alt {
            out.push_str("Alt+");
        }
        out.push_str(&self.key.canonical());
        out
    }

    /// True for unmodified navigation primitives (`Enter`, `Esc`, `↑`, `↓`, `←`, `→`).
    pub const fn is_fixed_navigation_primitive(&self) -> bool {
        !self.ctrl
            && !self.shift
            && !self.alt
            && matches!(
                self.key,
                KeyCodeSpec::Enter
                    | KeyCodeSpec::Escape
                    | KeyCodeSpec::ArrowUp
                    | KeyCodeSpec::ArrowDown
                    | KeyCodeSpec::ArrowLeft
                    | KeyCodeSpec::ArrowRight
            )
    }

    /// True for keys that cannot be bound in `global` scope (unmodified or Shift-only
    /// navigation/typing primitives; global bindings must use `Ctrl`, `Alt`, or `F1`..`F12`).
    pub const fn is_fixed_global_primitive(&self) -> bool {
        !self.ctrl && !self.alt && !matches!(self.key, KeyCodeSpec::F(_))
    }
}

impl fmt::Display for KeySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

impl serde::Serialize for KeySpec {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.canonical())
    }
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &s[prefix.len()..])
}

fn parse_key_code(token: &str) -> Option<KeyCodeSpec> {
    let lower = token.to_ascii_lowercase();
    match lower.as_str() {
        "enter" | "return" => Some(KeyCodeSpec::Enter),
        "esc" | "escape" => Some(KeyCodeSpec::Escape),
        "del" | "delete" => Some(KeyCodeSpec::Delete),
        "tab" => Some(KeyCodeSpec::Tab),
        "backspace" | "bksp" => Some(KeyCodeSpec::Backspace),
        "home" => Some(KeyCodeSpec::Home),
        "end" => Some(KeyCodeSpec::End),
        "space" => Some(KeyCodeSpec::Space),
        "page up" | "pageup" => Some(KeyCodeSpec::PageUp),
        "page down" | "pagedown" => Some(KeyCodeSpec::PageDown),
        "↑" | "up" | "arrowup" => Some(KeyCodeSpec::ArrowUp),
        "↓" | "down" | "arrowdown" => Some(KeyCodeSpec::ArrowDown),
        "←" | "left" | "arrowleft" => Some(KeyCodeSpec::ArrowLeft),
        "→" | "right" | "arrowright" => Some(KeyCodeSpec::ArrowRight),
        _ => {
            if let Some(num) = lower.strip_prefix('f') {
                if let Ok(n) = num.parse::<u8>() {
                    if (1..=12).contains(&n) {
                        return Some(KeyCodeSpec::F(n));
                    }
                }
            }
            if token.chars().count() == 1 {
                let c = token.chars().next()?;
                if c.is_ascii_alphanumeric() || c.is_ascii_punctuation() {
                    return Some(KeyCodeSpec::Char(c.to_ascii_lowercase()));
                }
            }
            None
        }
    }
}

/// US-keyboard layout fallbacks for shifted punctuation and keypad keys.
pub(crate) fn layout_fallbacks(pressed: KeySpec) -> Vec<KeySpec> {
    let mut out = Vec::new();
    let KeyCodeSpec::Char(c) = pressed.key else {
        return out;
    };
    if c.is_ascii_alphabetic() {
        return out;
    }
    if pressed.ctrl && !pressed.alt {
        match (c, pressed.shift) {
            ('+', true) => out.push(KeySpec { key: KeyCodeSpec::Char('='), ..pressed }),
            ('_', true) => out.push(KeySpec { key: KeyCodeSpec::Char('-'), ..pressed }),
            ('+', false) => out.push(KeySpec { key: KeyCodeSpec::Char('='), ..pressed }),
            (')', _) | ('0', true) => out.push(KeySpec { shift: false, key: KeyCodeSpec::Char('0'), ..pressed }),
            (':', _) => out.push(KeySpec { shift: false, key: KeyCodeSpec::Char(';'), ..pressed }),
            ('?', _) => out.push(KeySpec { shift: false, key: KeyCodeSpec::Char('/'), ..pressed }),
            _ => {}
        }
    }
    if !pressed.ctrl && !pressed.alt && c == '+' {
        out.push(KeySpec { shift: false, key: KeyCodeSpec::Char('='), ..pressed });
    }
    if pressed.shift {
        out.push(KeySpec { shift: false, ..pressed });
    }
    out
}

/// A single validated binding override from `[keys]`, `[keys.global]`, or `[keys.map]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyOverride {
    pub action_id: String,
    pub scope: ActionScope,
    /// `None` means explicitly unbound (`""` or `"none"`).
    pub key: Option<KeySpec>,
}

/// Validated representation of a `keymap.toml` file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ParsedKeymap {
    pub overrides: Vec<KeyOverride>,
    pub bar: BarConfig,
}

/// Validates an action ID's namespace and syntax (`core.*`, `plugin.<p>.<a>`, `workflow.<w>`).
pub(crate) fn validate_action_id(id: &str) -> Result<(), String> {
    if let Some(rest) = id.strip_prefix("core.") {
        if CoreAction::from_id(id).is_some() {
            return Ok(());
        }
        return Err(format!("unknown core action '{id}' (no core action named '{rest}')"));
    }
    if let Some(rest) = id.strip_prefix("plugin.") {
        let mut parts = rest.split('.');
        let (Some(plugin_id), Some(action_id), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!("invalid plugin action id '{id}' (expected 'plugin.<plugin>.<action>')"));
        };
        if !valid_id(plugin_id) || !valid_id(action_id) {
            return Err(format!("invalid plugin action id '{id}' (segments must match [a-z0-9_-]+)"));
        }
        return Ok(());
    }
    if let Some(wf_id) = id.strip_prefix("workflow.") {
        if !valid_id(wf_id) {
            return Err(format!("invalid workflow action id '{id}' (workflow id must match [a-z0-9_-]+)"));
        }
        return Ok(());
    }
    Err(format!("unknown action id '{id}' (expected 'core.*', 'plugin.<plugin>.<action>', or 'workflow.<id>')"))
}

/// Parses and validates `keymap.toml` text.
pub(crate) fn parse_keymap(text: &str) -> Result<ParsedKeymap, String> {
    let table: toml::Table = text.parse().map_err(|e| format!("invalid TOML: {e}"))?;
    let mut parsed = ParsedKeymap::default();

    for (section, value) in &table {
        match section.as_str() {
            "keys" => parse_keys_section(value, &mut parsed.overrides)?,
            "bar" => parsed.bar = parse_bar_section(value)?,
            other => return Err(format!("unknown keymap section '{other}' (expected 'keys' or 'bar')")),
        }
    }

    Ok(parsed)
}

fn parse_keys_section(value: &toml::Value, out: &mut Vec<KeyOverride>) -> Result<(), String> {
    let table = value.as_table().ok_or_else(|| "'keys' must be a table".to_string())?;
    for (key, val) in table {
        match key.as_str() {
            "global" => {
                let sub = val.as_table().ok_or_else(|| "'keys.global' must be a table".to_string())?;
                for (action_id, chord_val) in sub {
                    out.push(parse_binding(action_id, chord_val, Some(ActionScope::Global))?);
                }
            }
            "map" => {
                let sub = val.as_table().ok_or_else(|| "'keys.map' must be a table".to_string())?;
                for (action_id, chord_val) in sub {
                    out.push(parse_binding(action_id, chord_val, Some(ActionScope::Map))?);
                }
            }
            other if val.is_table() => {
                return Err(format!("unknown [keys] subsection '{other}' (expected 'global' or 'map')"));
            }
            action_id => {
                out.push(parse_binding(action_id, val, None)?);
            }
        }
    }
    Ok(())
}

fn parse_binding(action_id: &str, value: &toml::Value, explicit_scope: Option<ActionScope>) -> Result<KeyOverride, String> {
    validate_action_id(action_id)?;
    let raw = value
        .as_str()
        .ok_or_else(|| format!("binding for '{action_id}' must be a string chord (or \"\" / \"none\" to unbind)"))?;
    let trimmed = raw.trim();

    let core = CoreAction::from_id(action_id);
    let target_scope = match (explicit_scope, core) {
        (Some(scope), Some(c)) if c.scope() != scope => {
            return Err(format!(
                "core action '{action_id}' belongs to '{}' scope and cannot be bound under [keys.{}]",
                c.scope().as_str(),
                scope.as_str()
            ));
        }
        (Some(scope), _) => scope,
        (None, Some(c)) => c.scope(),
        (None, None) => ActionScope::Map,
    };

    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        if core.is_some_and(CoreAction::unbind_protected) {
            return Err(format!("cannot unbind '{action_id}' (must stay reachable from the keyboard)"));
        }
        return Ok(KeyOverride { action_id: action_id.to_string(), scope: target_scope, key: None });
    }

    let spec = KeySpec::parse(trimmed).map_err(|e| format!("binding for '{action_id}': {e}"))?;

    match target_scope {
        ActionScope::Global if spec.is_fixed_global_primitive() => {
            return Err(format!(
                "cannot bind fixed navigation/typing key '{}' to '{action_id}' in global scope (use Ctrl, Alt, or a function key)",
                spec.canonical()
            ));
        }
        ActionScope::Map if spec.is_fixed_navigation_primitive() => {
            return Err(format!(
                "cannot bind fixed navigation primitive '{}' to '{action_id}' in map scope",
                spec.canonical()
            ));
        }
        _ => {}
    }

    Ok(KeyOverride { action_id: action_id.to_string(), scope: target_scope, key: Some(spec) })
}

fn parse_bar_section(value: &toml::Value) -> Result<BarConfig, String> {
    let table = value.as_table().ok_or_else(|| "'bar' must be a table".to_string())?;
    let mut cfg = BarConfig::default();

    for (key, val) in table {
        match key.as_str() {
            "hidden" => {
                cfg.hidden = val.as_bool().ok_or_else(|| "'bar.hidden' must be true or false".to_string())?;
            }
            "hide" => {
                cfg.hide = parse_action_id_list("bar.hide", val)?;
            }
            "banks" => {
                cfg.banks = parse_bar_banks(val)?;
            }
            other => return Err(format!("unknown [bar] key '{other}' (expected 'hidden', 'hide', or 'banks')")),
        }
    }

    Ok(cfg)
}

fn parse_bar_banks(value: &toml::Value) -> Result<BTreeMap<String, Vec<String>>, String> {
    let table = value.as_table().ok_or_else(|| "'bar.banks' must be a table".to_string())?;
    let mut banks = BTreeMap::new();
    for (bank, val) in table {
        if !BANK_NAMES.contains(&bank.as_str()) {
            return Err(format!(
                "unknown [bar.banks] bank '{bank}' (expected one of: {})",
                BANK_NAMES.join(", ")
            ));
        }
        let ids = parse_action_id_list(&format!("bar.banks.{bank}"), val)?;
        banks.insert(bank.clone(), ids);
    }
    Ok(banks)
}

fn parse_action_id_list(field: &str, value: &toml::Value) -> Result<Vec<String>, String> {
    let arr = value.as_array().ok_or_else(|| format!("'{field}' must be an array of action IDs"))?;
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let id = item
            .as_str()
            .ok_or_else(|| format!("'{field}[{idx}]' must be an action ID string"))?
            .trim();
        validate_action_id(id).map_err(|e| format!("'{field}[{idx}]': {e}"))?;
        out.push(id.to_string());
    }
    Ok(out)
}
