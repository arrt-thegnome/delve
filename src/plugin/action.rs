//! Safe-ID outbound companion-app actions (`url` templates and argv `command` arrays).

use std::collections::BTreeMap;
use std::time::Duration;

use crate::plugin::{parse_argv, parse_timeout_ms, run_argv, valid_id, CommandOutput, DEFAULT_TIMEOUT_MS};

/// URL schemes allowed for outbound `url` actions.
pub const ALLOWED_URL_SCHEMES: &[&str] = &["http", "https", "delve"];

/// An outbound plugin action: either a `url` template or an argv `command` array.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ActionSpec {
    pub id: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
    pub requires_network: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

impl ActionSpec {
    /// Expands a `url` action template against `vars`, enforcing strict `[a-z0-9_-]+`
    /// on every substituted value and checking the URL scheme allowlist.
    pub fn resolve_url(&self, vars: &BTreeMap<String, String>) -> Result<String, String> {
        let template = self
            .url
            .as_deref()
            .ok_or_else(|| format!("action '{}' is not a url action", self.id))?;
        validate_url_template(template)?;
        let expanded = expand_template(template, vars)?;
        validate_url_scheme(&expanded)?;
        if expanded.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(format!("expanded URL for action '{}' contains whitespace or control characters", self.id));
        }
        Ok(expanded)
    }

    /// Expands an argv `command` action against `vars`, enforcing strict `[a-z0-9_-]+`
    /// on every substituted value and rejecting templated executable names.
    pub fn resolve_command(&self, vars: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
        let argv = self
            .command
            .as_deref()
            .ok_or_else(|| format!("action '{}' is not a command action", self.id))?;
        if argv.is_empty() {
            return Err(format!("action '{}' has an empty command argv", self.id));
        }
        let prog = &argv[0];
        if prog.trim().is_empty() || prog.contains('{') || prog.contains('}') || prog.chars().any(|c| c.is_control()) {
            return Err(format!("action '{}' executable '{}' must be a literal non-empty program name", self.id, prog));
        }
        let mut out = Vec::with_capacity(argv.len());
        out.push(prog.clone());
        for arg in &argv[1..] {
            out.push(expand_template(arg, vars)?);
        }
        Ok(out)
    }

    /// Resolves and runs a `command` action directly (never via a shell), honoring
    /// `DELVE_LOCAL` when `requires_network = true` and enforcing its bounded timeout.
    pub fn run_command_with_local(&self, vars: &BTreeMap<String, String>, local_mode: bool) -> Result<CommandOutput, String> {
        if self.requires_network && local_mode {
            return Err(format!("action '{}': refused under DELVE_LOCAL (requires_network = true)", self.id));
        }
        let argv = self.resolve_command(vars)?;
        let timeout = Duration::from_millis(self.timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS));
        run_argv(&argv, None, timeout)
    }
}

/// Validates that `url` uses an allowlisted `<scheme>://...` with no whitespace/control chars.
pub fn validate_url_scheme(url: &str) -> Result<(), String> {
    if url.is_empty() || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("URL cannot be empty or contain whitespace/control characters".into());
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(format!("URL '{url}' must include an allowlisted scheme followed by '://'"));
    };
    let lower = scheme.to_ascii_lowercase();
    if !ALLOWED_URL_SCHEMES.contains(&lower.as_str()) {
        return Err(format!(
            "URL scheme '{scheme}' is not allowed (allowed: {})",
            ALLOWED_URL_SCHEMES.join(", ")
        ));
    }
    if rest.is_empty() {
        return Err(format!("URL '{url}' is missing a host or target after '://'"));
    }
    Ok(())
}

/// Validates a URL template (scheme allowlist + well-formed `{param}` placeholders).
pub(crate) fn validate_url_template(template: &str) -> Result<(), String> {
    validate_url_scheme(template)?;
    if let Some((scheme, _)) = template.split_once("://") {
        if scheme.contains('{') || scheme.contains('}') {
            return Err("URL scheme cannot contain template placeholders".into());
        }
    }
    validate_template_syntax(template)
}

/// Validates `{param}` template syntax: balanced braces and valid `[a-z0-9_-]+` parameter names.
pub(crate) fn validate_template_syntax(template: &str) -> Result<(), String> {
    let mut chars = template.char_indices().peekable();
    while let Some((_, ch)) = chars.next() {
        match ch {
            '{' => {
                let mut name = String::new();
                let mut closed = false;
                for (_, inner) in chars.by_ref() {
                    if inner == '}' {
                        closed = true;
                        break;
                    }
                    if inner == '{' {
                        return Err(format!("nested '{{' in template '{template}'"));
                    }
                    name.push(inner);
                }
                if !closed {
                    return Err(format!("unclosed '{{' in template '{template}'"));
                }
                if !valid_id(&name) {
                    return Err(format!("template parameter '{{{name}}}' must use only a-z, 0-9, _ and -"));
                }
            }
            '}' => return Err(format!("unmatched '}}' in template '{template}'")),
            _ => {}
        }
    }
    Ok(())
}

/// Expands `{param}` placeholders in `template` using `vars`, rejecting missing
/// parameters and any value that fails strict `[a-z0-9_-]+` validation.
pub(crate) fn expand_template(template: &str, vars: &BTreeMap<String, String>) -> Result<String, String> {
    validate_template_syntax(template)?;
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars();
    while let Some(ch) = chars.next() {
        if ch == '{' {
            let mut name = String::new();
            for inner in chars.by_ref() {
                if inner == '}' {
                    break;
                }
                name.push(inner);
            }
            let Some(val) = vars.get(&name) else {
                return Err(format!("missing template parameter '{name}'"));
            };
            if !valid_id(val) {
                return Err(format!("parameter '{name}' value '{val}' is not a safe ID ([a-z0-9_-]+)"));
            }
            out.push_str(val);
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

/// Parses one `[[actions]]` (or `[actions.<id>]`) entry from `plugin.toml`.
pub(crate) fn parse_action(value: &toml::Value, key_id: Option<&str>) -> Result<ActionSpec, String> {
    let table = value.as_table().ok_or_else(|| "action entry must be a table".to_string())?;
    let mut id: Option<String> = key_id.map(str::to_string);
    let mut label: Option<String> = None;
    let mut scope: Option<String> = None;
    let mut url: Option<String> = None;
    let mut command: Option<Vec<String>> = None;
    let mut requires_network = false;
    let mut timeout_ms: Option<u64> = None;

    for (key, val) in table {
        match key.as_str() {
            "id" => {
                let s = val.as_str().ok_or_else(|| "'actions.id' must be a string".to_string())?;
                if let Some(existing) = &id {
                    if existing != s {
                        return Err(format!("action id '{s}' conflicts with table key '{existing}'"));
                    }
                }
                id = Some(s.to_string());
            }
            "label" => {
                let s = val.as_str().ok_or_else(|| "'actions.label' must be a string".to_string())?.trim();
                if s.is_empty() {
                    return Err("'actions.label' cannot be empty".into());
                }
                label = Some(s.to_string());
            }
            "scope" => {
                let s = val.as_str().ok_or_else(|| "'actions.scope' must be a string".to_string())?.trim();
                if s.is_empty() {
                    return Err("'actions.scope' cannot be empty".into());
                }
                scope = Some(s.to_string());
            }
            "url" => {
                let s = val.as_str().ok_or_else(|| "'actions.url' must be a string".to_string())?;
                validate_url_template(s)?;
                url = Some(s.to_string());
            }
            "command" | "argv" => {
                if command.is_some() {
                    return Err("action cannot specify both 'command' and 'argv'".into());
                }
                let argv = parse_argv(&format!("actions.{key}"), val)?;
                if argv[0].contains('{') || argv[0].contains('}') {
                    return Err("action executable argv[0] cannot contain template placeholders".into());
                }
                for arg in &argv[1..] {
                    validate_template_syntax(arg)?;
                }
                command = Some(argv);
            }
            "requires_network" => {
                requires_network = val.as_bool().ok_or_else(|| "'actions.requires_network' must be a boolean".to_string())?;
            }
            "timeout_ms" => {
                timeout_ms = Some(parse_timeout_ms("actions.timeout_ms", val)?);
            }
            other => return Err(format!("unknown key '{other}' in action definition")),
        }
    }

    let id = id.ok_or_else(|| "action is missing required 'id'".to_string())?;
    if !valid_id(&id) {
        return Err(format!("action id '{id}' is not valid (use only a-z, 0-9, _ and -)"));
    }
    let label = label.ok_or_else(|| format!("action '{id}' is missing required 'label'"))?;
    match (&url, &command) {
        (Some(_), Some(_)) => return Err(format!("action '{id}' cannot set both 'url' and 'command'")),
        (None, None) => return Err(format!("action '{id}' must set either 'url' or 'command'")),
        _ => {}
    }
    Ok(ActionSpec {
        id,
        label,
        scope,
        url,
        command,
        requires_network,
        timeout_ms,
    })
}
