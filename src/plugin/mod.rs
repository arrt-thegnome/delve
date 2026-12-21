//! Plugin manifests (`plugin.toml`), 3-tier discovery, safe-ID outbound
//! actions, hooks (`state_file` + argv `command`), and read-only JSON adapters.
//!
//! Executable plugin manifests are loaded strictly from the user's config
//! directory (`$XDG_CONFIG_HOME/delve/plugins/<name>/plugin.toml`), never from
//! a library repository folder. Every subprocess runs an explicit argv array
//! (never `sh -c`) with a bounded timeout, `DELVE_READ_ONLY=1` defense-in-depth,
//! and a `DELVE_LOCAL` check whenever `requires_network = true`.

pub mod action;
pub mod adapter;
pub mod hook;
pub mod manifest;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::{self, Config};

pub use action::{ActionSpec, ALLOWED_URL_SCHEMES};
pub use adapter::{fetch_adapter, fetch_adapter_with_local, AdapterKind, AdapterSpec};
pub use hook::{run_hook, run_hook_with_local, HookKind, HookOutcome, HookSpec};
pub use manifest::{
    parse_manifest, DiscoveryReport, LoadedPlugin, ModelBackendSpec, PaneSpec, PluginError, PluginManifest, PluginTier,
};

/// Default subprocess timeout (10 seconds).
pub const DEFAULT_TIMEOUT_MS: u64 = 10_000;
/// Maximum allowed subprocess timeout (5 minutes).
pub const MAX_TIMEOUT_MS: u64 = 300_000;
/// Cap on captured stdout/stderr per subprocess (4 MiB).
const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// True when `id` is a safe identifier: non-empty ASCII `[a-z0-9_-]+`.
pub fn valid_id(id: &str) -> bool {
    config::valid_library_slug(id)
}

/// True when `DELVE_LOCAL` is set and non-empty (blocks network-requiring hooks/adapters/actions).
pub fn is_local_mode() -> bool {
    std::env::var_os("DELVE_LOCAL").is_some_and(|v| !v.is_empty())
}

/// Output captured from a bounded argv subprocess.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CommandOutput {
    pub exit_code: Option<i32>,
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Discovers all plugins under `$XDG_CONFIG_HOME/delve/plugins/` applying `[plugins]`
/// overrides from `config`.
pub fn discover(config: &Config) -> DiscoveryReport {
    discover_in(&config::plugins_dir(), &config.plugins)
}

/// Discovers all plugins under `plugins_dir`, applying `overrides` (`slug -> enabled`).
/// Missing `plugins_dir` yields an empty report with no errors.
pub fn discover_in(plugins_dir: &Path, overrides: &BTreeMap<String, bool>) -> DiscoveryReport {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    discover_in_with_home(plugins_dir, overrides, &home)
}

/// Same as [`discover_in`] with an explicit `home` directory for `~/` expansion.
pub fn discover_in_with_home(plugins_dir: &Path, overrides: &BTreeMap<String, bool>, home: &Path) -> DiscoveryReport {
    let mut report = DiscoveryReport {
        plugins_dir: plugins_dir.to_path_buf(),
        plugins: Vec::new(),
        errors: Vec::new(),
    };
    let entries = match fs::read_dir(plugins_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return report,
        Err(err) => {
            report.errors.push(PluginError {
                plugin: String::new(),
                path: plugins_dir.to_path_buf(),
                message: format!("can't read plugins folder: {err}"),
            });
            return report;
        }
    };

    let mut dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        dirs.push((name, path));
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));

    for (folder_name, dir) in dirs {
        let manifest_path = dir.join("plugin.toml");
        if !valid_id(&folder_name) {
            report.errors.push(PluginError {
                plugin: folder_name.clone(),
                path: manifest_path,
                message: format!("plugin folder '{folder_name}' is not a valid ID (use only a-z, 0-9, _ and -)"),
            });
            continue;
        }
        let text = match fs::read_to_string(&manifest_path) {
            Ok(text) => text,
            Err(err) => {
                report.errors.push(PluginError {
                    plugin: folder_name,
                    path: manifest_path,
                    message: format!("can't read plugin.toml: {err}"),
                });
                continue;
            }
        };
        let manifest = match parse_manifest(&text, home) {
            Ok(m) => m,
            Err(message) => {
                report.errors.push(PluginError {
                    plugin: folder_name,
                    path: manifest_path,
                    message,
                });
                continue;
            }
        };
        if manifest.id != folder_name {
            report.errors.push(PluginError {
                plugin: folder_name.clone(),
                path: manifest_path,
                message: format!("plugin id '{}' must match folder name '{folder_name}'", manifest.id),
            });
            continue;
        }
        let schema_path = match manifest.schema.as_deref() {
            Some(rel) => match manifest::resolve_relative_schema(&dir, rel) {
                Ok(path) => Some(path),
                Err(message) => {
                    report.errors.push(PluginError {
                        plugin: folder_name,
                        path: manifest_path,
                        message,
                    });
                    continue;
                }
            },
            None => None,
        };
        let enabled = overrides.get(&manifest.id).copied().unwrap_or(manifest.enabled);
        report.plugins.push(LoadedPlugin {
            manifest,
            dir,
            manifest_path,
            enabled,
            schema_path,
        });
    }
    report
}

/// Validates and parses an argv array from TOML (strictly rejects shell strings).
pub(crate) fn parse_argv(key: &str, value: &toml::Value) -> Result<Vec<String>, String> {
    if value.is_str() {
        return Err(format!("'{key}' must be an argv array of strings, never a shell string"));
    }
    let arr = value.as_array().ok_or_else(|| format!("'{key}' must be an argv array of strings"))?;
    if arr.is_empty() {
        return Err(format!("'{key}' cannot be an empty argv array"));
    }
    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let s = item.as_str().ok_or_else(|| format!("'{key}[{idx}]' must be a string"))?;
        if idx == 0 {
            if s.trim().is_empty() {
                return Err(format!("'{key}[0]' executable cannot be empty"));
            }
            if s.contains('\0') || s.contains('\n') || s.contains('\r') {
                return Err(format!("'{key}[0]' executable contains control characters"));
            }
        }
        out.push(s.to_string());
    }
    Ok(out)
}

/// Parses an optional `timeout_ms` field (`1..=MAX_TIMEOUT_MS`).
pub(crate) fn parse_timeout_ms(key: &str, value: &toml::Value) -> Result<u64, String> {
    let raw = value.as_integer().ok_or_else(|| format!("'{key}' must be a positive integer (milliseconds)"))?;
    if raw <= 0 || raw as u64 > MAX_TIMEOUT_MS {
        return Err(format!("'{key}' must be between 1 and {MAX_TIMEOUT_MS} ms"));
    }
    Ok(raw as u64)
}

/// Parses an absolute or `~/` path string, expanding `~/` against `home`.
pub(crate) fn parse_abs_or_tilde_path(key: &str, value: &toml::Value, home: &Path) -> Result<PathBuf, String> {
    let s = value.as_str().ok_or_else(|| format!("'{key}' must be a string path"))?;
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(format!("'{key}' cannot be empty"));
    }
    if trimmed == "~" || trimmed.starts_with("~/") {
        if home.as_os_str().is_empty() || !home.is_absolute() {
            return Err(format!("'{key}' uses '~', but HOME is not set"));
        }
        return Ok(config::expand_tilde(trimmed, home));
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err(format!("'{key}' must be an absolute path or start with '~/', got '{trimmed}'"));
    }
    Ok(path)
}

/// Executes an explicit argv command directly (never via a shell) with optional stdin
/// bytes, bounded output capture, `DELVE_READ_ONLY=1` defense-in-depth, and timeout.
pub(crate) fn run_argv(argv: &[String], stdin_bytes: Option<&[u8]>, timeout: Duration) -> Result<CommandOutput, String> {
    let Some((prog, args)) = argv.split_first() else {
        return Err("command argv cannot be empty".into());
    };
    if prog.trim().is_empty() {
        return Err("command executable cannot be empty".into());
    }

    let mut cmd = Command::new(prog);
    cmd.args(args)
        .env("DELVE_READ_ONLY", "1")
        .stdin(if stdin_bytes.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| format!("can't run '{prog}': {e}"))?;

    let stdin_handle = if let Some(bytes) = stdin_bytes {
        let owned = bytes.to_vec();
        let mut child_stdin = child.stdin.take();
        Some(thread::spawn(move || {
            if let Some(mut pipe) = child_stdin.take() {
                let _ = pipe.write_all(&owned);
            }
        }))
    } else {
        None
    };

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let stdout_handle = thread::spawn(move || read_capped(stdout_pipe));
    let stderr_handle = thread::spawn(move || read_capped(stderr_pipe));

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Some(h) = stdin_handle {
                        let _ = h.join();
                    }
                    let _ = stdout_handle.join();
                    let _ = stderr_handle.join();
                    return Err(format!("command '{prog}' timed out after {} ms", timeout.as_millis()));
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("failed waiting on '{prog}': {err}"));
            }
        }
    };

    if let Some(h) = stdin_handle {
        let _ = h.join();
    }
    let stdout_bytes = stdout_handle.join().unwrap_or_default();
    let stderr_bytes = stderr_handle.join().unwrap_or_default();

    Ok(CommandOutput {
        exit_code: status.code(),
        success: status.success(),
        stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
        stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
    })
}

fn read_capped<R: Read>(pipe: Option<R>) -> Vec<u8> {
    let Some(pipe) = pipe else {
        return Vec::new();
    };
    let mut buf = Vec::new();
    let _ = pipe.take((MAX_OUTPUT_BYTES as u64) + 1).read_to_end(&mut buf);
    if buf.len() > MAX_OUTPUT_BYTES {
        buf.truncate(MAX_OUTPUT_BYTES);
    }
    buf
}

#[cfg(test)]
mod tests;
