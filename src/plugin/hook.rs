//! Plugin hooks: atomic `state_file` JSON writes and bounded argv `command` hooks.
//!
//! Hooks are strictly observational: `run_hook` takes no mutable library handle
//! and command hooks inherit `DELVE_READ_ONLY=1`, so no hook can auto-confirm an
//! agent label or silently mutate library pages.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::Value;

use crate::plugin::{
    is_local_mode, parse_abs_or_tilde_path, parse_argv, parse_timeout_ms, run_argv, DEFAULT_TIMEOUT_MS,
};

static ATOMIC_SEQ: AtomicU64 = AtomicU64::new(0);

/// How a hook fires when its event occurs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HookKind {
    StateFile {
        path: PathBuf,
    },
    Command {
        argv: Vec<String>,
        timeout_ms: u64,
        requires_network: bool,
    },
}

/// One `[[hooks]]` entry in `plugin.toml`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct HookSpec {
    pub event: String,
    #[serde(flatten)]
    pub kind: HookKind,
}

/// Outcome of firing a single hook.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct HookOutcome {
    pub event: String,
    pub stdout: String,
}

/// Fires `spec` with `payload`, checking `DELVE_LOCAL` from the environment.
pub fn run_hook(spec: &HookSpec, payload: &Value) -> Result<HookOutcome, String> {
    run_hook_with_local(spec, payload, is_local_mode())
}

/// Fires `spec` with `payload` and an explicit `local_mode` flag.
pub fn run_hook_with_local(spec: &HookSpec, payload: &Value, local_mode: bool) -> Result<HookOutcome, String> {
    let bytes = serde_json::to_vec_pretty(payload).map_err(|e| format!("can't serialize hook event '{}': {e}", spec.event))?;
    match &spec.kind {
        HookKind::StateFile { path } => {
            write_atomic(path, &bytes)?;
            Ok(HookOutcome {
                event: spec.event.clone(),
                stdout: String::new(),
            })
        }
        HookKind::Command {
            argv,
            timeout_ms,
            requires_network,
        } => {
            if *requires_network && local_mode {
                return Err(format!("refused under DELVE_LOCAL: hook for '{}' requires network", spec.event));
            }
            let out = run_argv(argv, Some(&bytes), Duration::from_millis(*timeout_ms))?;
            if !out.success {
                let detail = out.stderr.trim();
                let code = out.exit_code.map_or_else(|| "signal".to_string(), |c| c.to_string());
                return Err(if detail.is_empty() {
                    format!("hook '{}' command '{}' failed (exit {code})", spec.event, argv[0])
                } else {
                    format!("hook '{}' command '{}' failed (exit {code}): {detail}", spec.event, argv[0])
                });
            }
            Ok(HookOutcome {
                event: spec.event.clone(),
                stdout: out.stdout,
            })
        }
    }
}

fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("state_file path '{}' has no parent directory", target.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("can't create {}: {e}", parent.display()))?;
    let seq = ATOMIC_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".delve-state-{}-{seq}.tmp", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("can't write {}: {err}", tmp.display()));
    }
    if let Err(err) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("can't move {} into {}: {err}", tmp.display(), target.display()));
    }
    Ok(())
}

fn valid_event_name(event: &str) -> bool {
    !event.is_empty()
        && event
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.'))
}

/// Parses one `[[hooks]]` entry from `plugin.toml`.
pub(crate) fn parse_hook(value: &toml::Value, home: &Path) -> Result<HookSpec, String> {
    let table = value.as_table().ok_or_else(|| "hook entry must be a table".to_string())?;
    let mut event: Option<String> = None;
    let mut explicit_type: Option<String> = None;
    let mut path: Option<PathBuf> = None;
    let mut argv: Option<Vec<String>> = None;
    let mut timeout_ms: Option<u64> = None;
    let mut requires_network: Option<bool> = None;

    for (key, val) in table {
        match key.as_str() {
            "event" => {
                let s = val.as_str().ok_or_else(|| "'hooks.event' must be a string".to_string())?.trim();
                if !valid_event_name(s) {
                    return Err(format!("hook event '{s}' is not valid (use only a-z, 0-9, _, - and .)"));
                }
                event = Some(s.to_string());
            }
            "type" => {
                let s = val.as_str().ok_or_else(|| "'hooks.type' must be a string".to_string())?.trim();
                explicit_type = Some(s.to_string());
            }
            "path" | "state_file" => {
                if path.is_some() {
                    return Err("hook cannot specify both 'path' and 'state_file'".into());
                }
                path = Some(parse_abs_or_tilde_path(&format!("hooks.{key}"), val, home)?);
            }
            "command" | "argv" => {
                if argv.is_some() {
                    return Err("hook cannot specify both 'command' and 'argv'".into());
                }
                argv = Some(parse_argv(&format!("hooks.{key}"), val)?);
            }
            "timeout_ms" => {
                timeout_ms = Some(parse_timeout_ms("hooks.timeout_ms", val)?);
            }
            "requires_network" => {
                requires_network = Some(val.as_bool().ok_or_else(|| "'hooks.requires_network' must be a boolean".to_string())?);
            }
            other => return Err(format!("unknown key '{other}' in hook definition")),
        }
    }

    let event = event.ok_or_else(|| "hook is missing required 'event'".to_string())?;
    let kind_name = match explicit_type.as_deref() {
        Some(t) => t,
        None => match (&path, &argv) {
            (Some(_), None) => "state_file",
            (None, Some(_)) => "command",
            (Some(_), Some(_)) => return Err(format!("hook '{event}' cannot set both 'path'/'state_file' and 'command'/'argv'")),
            (None, None) => return Err(format!("hook '{event}' must define either a 'state_file' path or a 'command' argv")),
        },
    };

    let kind = match kind_name {
        "state_file" => {
            if argv.is_some() || timeout_ms.is_some() || requires_network.is_some() {
                return Err(format!("state_file hook '{event}' cannot set command, timeout_ms, or requires_network"));
            }
            let path = path.ok_or_else(|| format!("state_file hook '{event}' is missing required 'path'"))?;
            HookKind::StateFile { path }
        }
        "command" => {
            if path.is_some() {
                return Err(format!("command hook '{event}' cannot set 'path' or 'state_file'"));
            }
            let argv = argv.ok_or_else(|| format!("command hook '{event}' is missing required 'argv' or 'command'"))?;
            HookKind::Command {
                argv,
                timeout_ms: timeout_ms.unwrap_or(DEFAULT_TIMEOUT_MS),
                requires_network: requires_network.unwrap_or(false),
            }
        }
        other => return Err(format!("unknown hook type '{other}' (expected 'state_file' or 'command')")),
    };

    Ok(HookSpec { event, kind })
}
