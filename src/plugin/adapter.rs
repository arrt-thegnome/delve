//! Read-only JSON adapter feeds (`json_file` snapshots and argv `command` adapters).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::plugin::{
    is_local_mode, parse_abs_or_tilde_path, parse_argv, parse_timeout_ms, run_argv, valid_id, DEFAULT_TIMEOUT_MS,
};

/// How an adapter fetches its read-only JSON payload.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AdapterKind {
    JsonFile {
        path: PathBuf,
    },
    Command {
        argv: Vec<String>,
        timeout_ms: u64,
        requires_network: bool,
    },
}

/// One `[[adapters]]` entry in `plugin.toml`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AdapterSpec {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub kind: AdapterKind,
}

/// Fetches and parses the JSON payload for `spec`, reading `DELVE_LOCAL` from the environment.
pub fn fetch_adapter(spec: &AdapterSpec) -> Result<Value, String> {
    fetch_adapter_with_local(spec, is_local_mode())
}

/// Fetches and parses the JSON payload for `spec` with an explicit `local_mode` flag.
pub fn fetch_adapter_with_local(spec: &AdapterSpec, local_mode: bool) -> Result<Value, String> {
    match &spec.kind {
        AdapterKind::JsonFile { path } => {
            let text = fs::read_to_string(path)
                .map_err(|e| format!("adapter '{}': can't read {}: {e}", spec.id, path.display()))?;
            serde_json::from_str(&text)
                .map_err(|e| format!("adapter '{}': invalid JSON in {}: {e}", spec.id, path.display()))
        }
        AdapterKind::Command {
            argv,
            timeout_ms,
            requires_network,
        } => {
            if *requires_network && local_mode {
                return Err(format!("adapter '{}': refused under DELVE_LOCAL (requires_network = true)", spec.id));
            }
            let out = run_argv(argv, None, Duration::from_millis(*timeout_ms))?;
            if !out.success {
                let detail = out.stderr.trim();
                let code = out.exit_code.map_or_else(|| "signal".to_string(), |c| c.to_string());
                return Err(if detail.is_empty() {
                    format!("adapter '{}' command '{}' failed (exit {code})", spec.id, argv[0])
                } else {
                    format!("adapter '{}' command '{}' failed (exit {code}): {detail}", spec.id, argv[0])
                });
            }
            serde_json::from_str(&out.stdout)
                .map_err(|e| format!("adapter '{}': command stdout is not valid JSON: {e}", spec.id))
        }
    }
}

/// Parses one `[[adapters]]` (or `[adapters.<id>]`) entry from `plugin.toml`.
pub(crate) fn parse_adapter(value: &toml::Value, key_id: Option<&str>, home: &Path) -> Result<AdapterSpec, String> {
    let table = value.as_table().ok_or_else(|| "adapter entry must be a table".to_string())?;
    let mut id: Option<String> = key_id.map(str::to_string);
    let mut label: Option<String> = None;
    let mut explicit_type: Option<String> = None;
    let mut path: Option<PathBuf> = None;
    let mut argv: Option<Vec<String>> = None;
    let mut timeout_ms: Option<u64> = None;
    let mut requires_network: Option<bool> = None;

    for (key, val) in table {
        match key.as_str() {
            "id" => {
                let s = val.as_str().ok_or_else(|| "'adapters.id' must be a string".to_string())?;
                if let Some(existing) = &id {
                    if existing != s {
                        return Err(format!("adapter id '{s}' conflicts with table key '{existing}'"));
                    }
                }
                id = Some(s.to_string());
            }
            "label" => {
                let s = val.as_str().ok_or_else(|| "'adapters.label' must be a string".to_string())?.trim();
                if s.is_empty() {
                    return Err("'adapters.label' cannot be empty".into());
                }
                label = Some(s.to_string());
            }
            "type" => {
                let s = val.as_str().ok_or_else(|| "'adapters.type' must be a string".to_string())?.trim();
                explicit_type = Some(s.to_string());
            }
            "path" | "json_file" => {
                if path.is_some() {
                    return Err("adapter cannot specify both 'path' and 'json_file'".into());
                }
                path = Some(parse_abs_or_tilde_path(&format!("adapters.{key}"), val, home)?);
            }
            "command" | "argv" => {
                if argv.is_some() {
                    return Err("adapter cannot specify both 'command' and 'argv'".into());
                }
                argv = Some(parse_argv(&format!("adapters.{key}"), val)?);
            }
            "timeout_ms" => {
                timeout_ms = Some(parse_timeout_ms("adapters.timeout_ms", val)?);
            }
            "requires_network" => {
                requires_network = Some(val.as_bool().ok_or_else(|| "'adapters.requires_network' must be a boolean".to_string())?);
            }
            other => return Err(format!("unknown key '{other}' in adapter definition")),
        }
    }

    let id = id.ok_or_else(|| "adapter is missing required 'id'".to_string())?;
    if !valid_id(&id) {
        return Err(format!("adapter id '{id}' is not valid (use only a-z, 0-9, _ and -)"));
    }
    let label = label.ok_or_else(|| format!("adapter '{id}' is missing required 'label'"))?;

    let kind_name = match explicit_type.as_deref() {
        Some(t) => t,
        None => match (&path, &argv) {
            (Some(_), None) => "json_file",
            (None, Some(_)) => "command",
            (Some(_), Some(_)) => return Err(format!("adapter '{id}' cannot set both 'path'/'json_file' and 'command'/'argv'")),
            (None, None) => return Err(format!("adapter '{id}' must define either a 'json_file' path or a 'command' argv")),
        },
    };

    let kind = match kind_name {
        "json_file" => {
            if argv.is_some() || timeout_ms.is_some() || requires_network.is_some() {
                return Err(format!("json_file adapter '{id}' cannot set command, timeout_ms, or requires_network"));
            }
            let path = path.ok_or_else(|| format!("json_file adapter '{id}' is missing required 'path'"))?;
            AdapterKind::JsonFile { path }
        }
        "command" => {
            if path.is_some() {
                return Err(format!("command adapter '{id}' cannot set 'path' or 'json_file'"));
            }
            let argv = argv.ok_or_else(|| format!("command adapter '{id}' is missing required 'argv' or 'command'"))?;
            AdapterKind::Command {
                argv,
                timeout_ms: timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS),
                requires_network: requires_network.unwrap_or(false),
            }
        }
        other => return Err(format!("unknown adapter type '{other}' (expected 'json_file' or 'command')")),
    };

    Ok(AdapterSpec { id, label, kind })
}
