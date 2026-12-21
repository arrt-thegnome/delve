//! Config- and plugin-driven model backend registry (`[models.<id>]` in
//! `config.toml` merged with enabled `[[models]]` in `plugin.toml`).
//!
//! Secret safety: this module only ever stores environment variable *names*
//! (`api_key_env`) and reports a boolean `api_key_set` in listings — it never
//! accepts raw `api_key` values and never serializes or prints secret values.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::Path;
use std::time::Duration;

use crate::config::{self, Config};
use crate::models::{self, Backend, Mode, ModelId};
use crate::plugin::{self, LoadedPlugin, ModelBackendSpec};

/// Built-in backend IDs that config and plugin model definitions may not shadow.
pub const BUILTIN_IDS: [&str; 4] = ["claude", "codex", "gemini", "grok"];

/// Default endpoint for `kind = "ollama"` when `endpoint` is omitted.
pub const DEFAULT_OLLAMA_ENDPOINT: &str = "http://127.0.0.1:11434";

/// Default timeout for custom model calls (matches `models::CHAT_LIMIT`).
pub const DEFAULT_TIMEOUT_SECS: u64 = 300;

/// Upper bound on configurable `timeout_secs` (10 minutes).
pub const MAX_TIMEOUT_SECS: u64 = 600;

/// True when `id` is one of the 4 built-in CLI backend IDs.
pub fn is_builtin_id(id: &str) -> bool {
    BUILTIN_IDS.iter().any(|b| b.eq_ignore_ascii_case(id))
}

/// True when `name` is a valid POSIX environment variable name (`[A-Za-z_][A-Za-z0-9_]*`).
pub fn valid_env_var_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && (bytes[0].is_ascii_alphabetic() || bytes[0] == b'_')
        && bytes[1..].iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
}

/// Validates an HTTP(S) endpoint URL and returns whether its host is loopback
/// (`127.0.0.1`, `localhost`, `[::1]`, or any loopback IP address).
pub fn validate_endpoint(endpoint: &str) -> Result<bool, String> {
    let trimmed = endpoint.trim();
    if trimmed.is_empty() {
        return Err("endpoint cannot be empty".into());
    }
    if trimmed.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control()) {
        return Err("endpoint cannot contain whitespace or control characters".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    let rest = if lower.starts_with("http://") {
        &trimmed["http://".len()..]
    } else if lower.starts_with("https://") {
        &trimmed["https://".len()..]
    } else {
        return Err("endpoint must start with http:// or https://".into());
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() {
        return Err("endpoint is missing a host".into());
    }
    if authority.contains('@') {
        return Err("endpoint cannot contain embedded credentials; use api_key_env".into());
    }
    let (host, port_opt) = if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = after_open.split_once(']') else {
            return Err("endpoint has an unclosed IPv6 bracket".into());
        };
        let port = if tail.is_empty() {
            None
        } else if let Some(p) = tail.strip_prefix(':') {
            Some(p)
        } else {
            return Err("endpoint has invalid characters after IPv6 host".into());
        };
        (ipv6, port)
    } else if let Some((h, p)) = authority.split_once(':') {
        (h, Some(p))
    } else {
        (authority, None)
    };
    if host.is_empty() {
        return Err("endpoint is missing a host".into());
    }
    if let Some(port_str) = port_opt {
        let port: u16 = port_str.parse().map_err(|_| "endpoint has an invalid port".to_string())?;
        if port == 0 {
            return Err("endpoint port cannot be 0".into());
        }
    }
    Ok(host_is_loopback(host))
}

fn host_is_loopback(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Transport kind for a config- or plugin-defined model backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CustomBackendKind {
    OpenAi,
    Ollama,
    Cli,
}

impl CustomBackendKind {
    pub fn parse(raw: &str) -> Option<CustomBackendKind> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "openai" => Some(CustomBackendKind::OpenAi),
            "ollama" => Some(CustomBackendKind::Ollama),
            "cli" => Some(CustomBackendKind::Cli),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            CustomBackendKind::OpenAi => "openai",
            CustomBackendKind::Ollama => "ollama",
            CustomBackendKind::Cli => "cli",
        }
    }
}

/// Where a model backend definition came from.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BackendSource {
    Builtin,
    Config,
    Plugin { id: String },
}

/// A validated config- or plugin-defined model backend ready to run Chat.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CustomBackend {
    pub id: String,
    pub label: String,
    pub kind: CustomBackendKind,
    pub source: BackendSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub argv: Vec<String>,
    pub paid: bool,
    pub requires_network: bool,
    pub timeout_secs: u64,
}

impl CustomBackend {
    /// Validates and builds a [`CustomBackend`] from a parsed [`ModelBackendSpec`].
    pub fn from_spec(spec: &ModelBackendSpec, source: BackendSource) -> Result<CustomBackend, String> {
        if !plugin::valid_id(&spec.id) {
            return Err(format!("model backend id '{}' is not valid (use only a-z, 0-9, _ and -)", spec.id));
        }
        if is_builtin_id(&spec.id) {
            return Err(format!("model backend id '{}' is reserved for a built-in backend", spec.id));
        }
        let kind = CustomBackendKind::parse(&spec.kind)
            .ok_or_else(|| format!("model backend '{}' has unknown kind '{}' (expected openai, ollama, or cli)", spec.id, spec.kind))?;

        if let Some(env_name) = &spec.api_key_env {
            if !valid_env_var_name(env_name) {
                return Err(format!(
                    "model backend '{}' has invalid api_key_env (must match [A-Za-z_][A-Za-z0-9_]*, not a raw API key)",
                    spec.id
                ));
            }
        }
        if let Some(m) = &spec.model {
            if m.is_empty() || m.contains(char::is_whitespace) {
                return Err(format!("model backend '{}' has invalid default model '{m}'", spec.id));
            }
        }
        let timeout_secs = match spec.timeout_secs {
            Some(0) => return Err(format!("model backend '{}' timeout_secs must be at least 1", spec.id)),
            Some(t) if t > MAX_TIMEOUT_SECS => return Err(format!("model backend '{}' timeout_secs cannot exceed {MAX_TIMEOUT_SECS}", spec.id)),
            Some(t) => t,
            None => DEFAULT_TIMEOUT_SECS,
        };

        let (endpoint, argv, is_loopback) = match kind {
            CustomBackendKind::OpenAi => {
                if !spec.argv.is_empty() {
                    return Err(format!("model backend '{}' (openai) cannot define argv", spec.id));
                }
                let ep = spec
                    .endpoint
                    .as_deref()
                    .ok_or_else(|| format!("model backend '{}' (openai) requires 'endpoint'", spec.id))?;
                let loopback = validate_endpoint(ep)?;
                (Some(ep.trim().to_string()), Vec::new(), loopback)
            }
            CustomBackendKind::Ollama => {
                if !spec.argv.is_empty() {
                    return Err(format!("model backend '{}' (ollama) cannot define argv", spec.id));
                }
                let ep = spec.endpoint.as_deref().unwrap_or(DEFAULT_OLLAMA_ENDPOINT);
                let loopback = validate_endpoint(ep)?;
                (Some(ep.trim().to_string()), Vec::new(), loopback)
            }
            CustomBackendKind::Cli => {
                if spec.endpoint.is_some() {
                    return Err(format!("model backend '{}' (cli) cannot define endpoint", spec.id));
                }
                if spec.argv.is_empty() {
                    return Err(format!("model backend '{}' (cli) requires non-empty 'argv'", spec.id));
                }
                (None, spec.argv.clone(), true)
            }
        };

        let paid = spec.paid.unwrap_or(match kind {
            CustomBackendKind::Cli => spec.requires_network,
            CustomBackendKind::OpenAi | CustomBackendKind::Ollama => !is_loopback,
        });

        Ok(CustomBackend {
            id: spec.id.clone(),
            label: if spec.label.trim().is_empty() { spec.id.clone() } else { spec.label.clone() },
            kind,
            source,
            endpoint,
            model: spec.model.clone(),
            api_key_env: spec.api_key_env.clone(),
            argv,
            paid,
            requires_network: spec.requires_network,
            timeout_secs,
        })
    }

    /// True if `api_key_env` is configured and non-empty in the current process environment.
    /// Returns `None` when no `api_key_env` is configured.
    pub fn api_key_set(&self) -> Option<bool> {
        self.api_key_env.as_deref().map(|var| std::env::var_os(var).is_some_and(|v| !v.is_empty()))
    }

    /// Reads the secret value from `api_key_env` for live request execution only.
    /// Never include the returned string in logs, errors, or argv.
    pub(crate) fn resolve_api_key(&self) -> Result<Option<String>, String> {
        let Some(var) = self.api_key_env.as_deref() else {
            return Ok(None);
        };
        let val = std::env::var(var)
            .ok()
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("environment variable '{var}' is not set (required by backend '{}')", self.id))?;
        if val.contains('\r') || val.contains('\n') || val.contains('\0') {
            return Err(format!("environment variable '{var}' contains invalid control characters"));
        }
        Ok(Some(val))
    }

    /// Normalized `/v1/chat/completions` URL for OpenAI-compatible and Ollama backends.
    pub fn chat_completions_url(&self) -> Option<String> {
        let ep = self.endpoint.as_deref()?.trim_end_matches('/');
        if ep.ends_with("/chat/completions") {
            Some(ep.to_string())
        } else if ep.ends_with("/v1") {
            Some(format!("{ep}/chat/completions"))
        } else {
            Some(format!("{ep}/v1/chat/completions"))
        }
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_secs(self.timeout_secs)
    }

    /// True when this backend's endpoint uses `https://`.
    pub fn is_https(&self) -> bool {
        self.endpoint
            .as_deref()
            .is_some_and(|e| e.to_ascii_lowercase().starts_with("https://"))
    }
}

/// Public read-only summary of one backend (built-in or custom) for `delve models`
/// and `GET /api/v1/models`. Never contains secret values.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub source: BackendSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_set: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub argv: Vec<String>,
    pub modes: Vec<String>,
    pub paid: bool,
    pub requires_network: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
    pub ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// Serialized payload for `delve models --json` and `GET /api/v1/models`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ModelsReport {
    pub local_mode: bool,
    pub models: Vec<ModelInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

/// Merged registry of config- and plugin-defined custom model backends.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct ModelRegistry {
    pub backends: BTreeMap<String, CustomBackend>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

impl ModelRegistry {
    /// Loads the default registry from `config.toml` and enabled user plugins.
    pub fn load() -> ModelRegistry {
        let cfg = config::load();
        let report = plugin::discover(&cfg);
        ModelRegistry::from_config_and_plugins(&cfg, &report.plugins)
    }

    /// Merges `[models.<id>]` from `config` with `[[models]]` from enabled `plugins`.
    /// Disabled plugins are skipped, and `config` always wins on duplicate IDs.
    pub fn from_config_and_plugins(config: &Config, plugins: &[LoadedPlugin]) -> ModelRegistry {
        let mut reg = ModelRegistry::default();
        for p in plugins.iter().filter(|p| p.enabled) {
            for spec in &p.manifest.models {
                match CustomBackend::from_spec(spec, BackendSource::Plugin { id: p.manifest.id.clone() }) {
                    Ok(backend) => {
                        reg.backends.entry(backend.id.clone()).or_insert(backend);
                    }
                    Err(err) => reg.errors.push(format!("plugin '{}': {err}", p.manifest.id)),
                }
            }
        }
        for spec in config.models.values() {
            match CustomBackend::from_spec(spec, BackendSource::Config) {
                Ok(backend) => {
                    reg.backends.insert(backend.id.clone(), backend);
                }
                Err(err) => reg.errors.push(format!("config.toml: {err}")),
            }
        }
        reg
    }

    pub fn get(&self, id: &str) -> Option<&CustomBackend> {
        self.backends.get(id)
    }

    /// True when calling `model` requires network access (built-ins always require network).
    pub fn requires_network(&self, model: &ModelId) -> bool {
        match model.backend {
            Backend::Custom => self.get(model.backend_word()).is_none_or(|b| b.requires_network),
            _ => true,
        }
    }

    /// Lists all built-in + custom backends using the current process's `DELVE_LOCAL`.
    pub fn list(&self) -> Vec<ModelInfo> {
        self.list_with_local(plugin::is_local_mode())
    }

    /// Lists all built-in + custom backends with an explicit `local_mode` flag.
    pub fn list_with_local(&self, local_mode: bool) -> Vec<ModelInfo> {
        let mut out = Vec::with_capacity(Backend::ALL.len() + self.backends.len());
        for b in Backend::ALL {
            let installed = models::find(b).is_some();
            let chat_ok = models::locked(b, Mode::Chat);
            let research_ok = models::locked(b, Mode::Expand);
            let mut modes = Vec::new();
            if models::lockable(b, Mode::Chat) {
                modes.push("chat".to_string());
            }
            if models::lockable(b, Mode::Expand) {
                modes.push("expand".to_string());
                modes.push("ask".to_string());
            }
            let (ready, status) = if local_mode {
                (false, Some("blocked by DELVE_LOCAL".to_string()))
            } else if !installed {
                (false, Some(format!("not installed (`{}` not found)", b.program())))
            } else if !chat_ok && !research_ok {
                let why = models::refusal(b, Mode::Chat).unwrap_or_else(|| "not proved yet".into());
                (false, Some(why))
            } else {
                (true, Some("ready".to_string()))
            };
            out.push(ModelInfo {
                id: b.word().to_string(),
                label: b.label().to_string(),
                kind: "builtin".to_string(),
                source: BackendSource::Builtin,
                default_model: Some(b.default_model(Mode::Chat).to_string()),
                endpoint: None,
                api_key_env: None,
                api_key_set: None,
                argv: Vec::new(),
                modes,
                paid: true,
                requires_network: true,
                timeout_secs: Some(models::CHAT_LIMIT.as_secs()),
                ready,
                status,
            });
        }
        for b in self.backends.values() {
            let api_key_set = b.api_key_set();
            let (ready, status) = custom_readiness(b, api_key_set, local_mode);
            out.push(ModelInfo {
                id: b.id.clone(),
                label: b.label.clone(),
                kind: b.kind.word().to_string(),
                source: b.source.clone(),
                default_model: b.model.clone(),
                endpoint: b.endpoint.clone(),
                api_key_env: b.api_key_env.clone(),
                api_key_set,
                argv: b.argv.clone(),
                modes: vec!["chat".to_string()],
                paid: b.paid,
                requires_network: b.requires_network,
                timeout_secs: Some(b.timeout_secs),
                ready,
                status: Some(status),
            });
        }
        out
    }

    pub fn report(&self) -> ModelsReport {
        self.report_with_local(plugin::is_local_mode())
    }

    pub fn report_with_local(&self, local_mode: bool) -> ModelsReport {
        ModelsReport {
            local_mode,
            models: self.list_with_local(local_mode),
            errors: self.errors.clone(),
        }
    }
}

fn custom_readiness(b: &CustomBackend, api_key_set: Option<bool>, local_mode: bool) -> (bool, String) {
    if local_mode && b.requires_network {
        return (false, "blocked by DELVE_LOCAL".to_string());
    }
    if let (Some(var), Some(false)) = (&b.api_key_env, api_key_set) {
        return (false, format!("missing env var {var}"));
    }
    match b.kind {
        CustomBackendKind::OpenAi | CustomBackendKind::Ollama => {
            if b.is_https() && !executable_exists("curl") {
                return (false, "curl not found on PATH".to_string());
            }
            (true, "configured".to_string())
        }
        CustomBackendKind::Cli => {
            if let Some(prog) = b.argv.first() {
                if !executable_exists(prog) {
                    return (false, format!("executable '{prog}' not found"));
                }
            }
            (true, "configured".to_string())
        }
    }
}

/// True when `prog` points to an existing file or is found on `$PATH`.
pub(crate) fn executable_exists(prog: &str) -> bool {
    let p = Path::new(prog);
    if p.components().count() > 1 {
        return p.is_file();
    }
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(prog).is_file()))
        .unwrap_or(false)
}

/// Scrubs any secret value from `text` before emitting it in an error message.
pub(crate) fn scrub_secret(text: &str, secret: Option<&str>) -> String {
    match secret {
        Some(s) if !s.is_empty() => text.replace(s, "[REDACTED]"),
        _ => text.to_string(),
    }
}
