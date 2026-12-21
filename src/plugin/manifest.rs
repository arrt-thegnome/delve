//! `plugin.toml` manifest parser and 3-tier registry metadata types.

use std::path::{Component, Path, PathBuf};

use crate::plugin::action::{parse_action, ActionSpec};
use crate::plugin::adapter::{parse_adapter, AdapterSpec};
use crate::plugin::hook::{parse_hook, HookSpec};
use crate::plugin::{parse_argv, valid_id};

/// Three-tier plugin classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginTier {
    /// Toggleable built-in optional plugin (`tier = "builtin"` or `builtin = true`).
    Builtin,
    /// User-installed community or personal plugin (`tier = "community"`).
    #[default]
    Community,
    /// Studio-built declarative pack (schema/dashboard pack; `tier = "pack"`).
    Pack,
}

impl PluginTier {
    pub fn parse(word: &str) -> Option<PluginTier> {
        match word.trim().to_ascii_lowercase().as_str() {
            "builtin" => Some(PluginTier::Builtin),
            "community" => Some(PluginTier::Community),
            "pack" => Some(PluginTier::Pack),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            PluginTier::Builtin => "builtin",
            PluginTier::Community => "community",
            PluginTier::Pack => "pack",
        }
    }
}

/// Declarative model backend metadata parsed in 8.5c and executed in 8.5d.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ModelBackendSpec {
    pub id: String,
    pub label: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub argv: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paid: Option<bool>,
    pub requires_network: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
}

/// Declarative side-pane / cover metadata for a plugin.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PaneSpec {
    pub id: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adapter: Option<String>,
}

/// Parsed contents of one `plugin.toml` manifest.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PluginManifest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema_version: Option<u32>,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub tier: PluginTier,
    pub builtin: bool,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ActionSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hooks: Vec<HookSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub adapters: Vec<AdapterSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<ModelBackendSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panes: Vec<PaneSpec>,
}

/// A valid plugin loaded from `$XDG_CONFIG_HOME/delve/plugins/<id>/plugin.toml`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LoadedPlugin {
    pub manifest: PluginManifest,
    pub dir: PathBuf,
    pub manifest_path: PathBuf,
    /// Effective enabled state after applying `[plugins]` overrides from `config.toml`.
    pub enabled: bool,
    /// Resolved path to the plugin's bundled `schema.toml` when declared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema_path: Option<PathBuf>,
}

/// A validation or I/O problem discovered while reading a plugin folder.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PluginError {
    pub plugin: String,
    pub path: PathBuf,
    pub message: String,
}

/// Result of scanning the user's plugins directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct DiscoveryReport {
    pub plugins_dir: PathBuf,
    pub plugins: Vec<LoadedPlugin>,
    pub errors: Vec<PluginError>,
}

/// Parses `plugin.toml` text, expanding `~/` in hook/adapter paths against `home`.
pub fn parse_manifest(text: &str, home: &Path) -> Result<PluginManifest, String> {
    let table: toml::Table = text.parse().map_err(|e| format!("invalid TOML: {e}"))?;
    let mut schema_version: Option<u32> = None;
    let mut id: Option<String> = None;
    let mut name: Option<String> = None;
    let mut version = String::new();
    let mut description = String::new();
    let mut tier: Option<PluginTier> = None;
    let mut builtin: Option<bool> = None;
    let mut enabled = true;
    let mut schema: Option<String> = None;
    let mut actions = Vec::new();
    let mut hooks = Vec::new();
    let mut adapters = Vec::new();
    let mut models = Vec::new();
    let mut panes = Vec::new();

    for (key, value) in &table {
        match key.as_str() {
            "schema_version" => {
                let raw = value
                    .as_integer()
                    .ok_or_else(|| "'schema_version' must be a positive integer".to_string())?;
                if raw != 1 {
                    return Err(format!("unsupported plugin.toml schema_version '{raw}' (expected 1)"));
                }
                schema_version = Some(raw as u32);
            }
            "id" => {
                let s = value.as_str().ok_or_else(|| "'id' must be a string".to_string())?.trim();
                if !valid_id(s) {
                    return Err(format!("plugin id '{s}' is not valid (use only a-z, 0-9, _ and -)"));
                }
                id = Some(s.to_string());
            }
            "name" => {
                let s = value.as_str().ok_or_else(|| "'name' must be a string".to_string())?.trim();
                if s.is_empty() {
                    return Err("'name' cannot be empty".into());
                }
                name = Some(s.to_string());
            }
            "version" => {
                let s = value.as_str().ok_or_else(|| "'version' must be a string".to_string())?.trim();
                version = s.to_string();
            }
            "description" => {
                let s = value.as_str().ok_or_else(|| "'description' must be a string".to_string())?.trim();
                description = s.to_string();
            }
            "tier" => {
                let s = value.as_str().ok_or_else(|| "'tier' must be a string".to_string())?;
                tier = Some(PluginTier::parse(s).ok_or_else(|| format!("unknown tier '{s}' (expected builtin, community, or pack)"))?);
            }
            "builtin" => {
                builtin = Some(value.as_bool().ok_or_else(|| "'builtin' must be a boolean".to_string())?);
            }
            "enabled" => {
                enabled = value.as_bool().ok_or_else(|| "'enabled' must be a boolean".to_string())?;
            }
            "schema" => {
                let s = value.as_str().ok_or_else(|| "'schema' must be a relative file path string".to_string())?.trim();
                validate_relative_schema(s)?;
                schema = Some(s.to_string());
            }
            "actions" => actions = parse_list_or_map("actions", value, parse_action)?,
            "hooks" => {
                let arr = value.as_array().ok_or_else(|| "'hooks' must be an array of tables ([[hooks]])".to_string())?;
                for item in arr {
                    hooks.push(parse_hook(item, home)?);
                }
            }
            "adapters" => adapters = parse_list_or_map("adapters", value, |v, k| parse_adapter(v, k, home))?,
            "models" => models = parse_list_or_map("models", value, parse_model_backend)?,
            "panes" => panes = parse_list_or_map("panes", value, parse_pane)?,
            other => return Err(format!("unknown key '{other}' in plugin.toml")),
        }
    }

    let id = id.ok_or_else(|| "plugin.toml is missing required 'id'".to_string())?;
    let name = name.ok_or_else(|| format!("plugin '{id}' is missing required 'name'"))?;
    let (tier, builtin) = resolve_tier(tier, builtin)?;

    Ok(PluginManifest {
        schema_version,
        id,
        name,
        version,
        description,
        tier,
        builtin,
        enabled,
        schema,
        actions,
        hooks,
        adapters,
        models,
        panes,
    })
}

fn resolve_tier(tier: Option<PluginTier>, builtin: Option<bool>) -> Result<(PluginTier, bool), String> {
    match (tier, builtin) {
        (None, None) => Ok((PluginTier::Community, false)),
        (None, Some(true)) => Ok((PluginTier::Builtin, true)),
        (None, Some(false)) => Ok((PluginTier::Community, false)),
        (Some(PluginTier::Builtin), None | Some(true)) => Ok((PluginTier::Builtin, true)),
        (Some(PluginTier::Builtin), Some(false)) => Err("tier = 'builtin' conflicts with builtin = false".into()),
        (Some(other), Some(true)) => Err(format!("builtin = true conflicts with tier = '{}'", other.word())),
        (Some(other), None | Some(false)) => Ok((other, false)),
    }
}

fn parse_list_or_map<T, F>(section: &str, value: &toml::Value, mut parse_one: F) -> Result<Vec<T>, String>
where
    F: FnMut(&toml::Value, Option<&str>) -> Result<T, String>,
{
    if let Some(arr) = value.as_array() {
        let mut out = Vec::with_capacity(arr.len());
        for item in arr {
            out.push(parse_one(item, None)?);
        }
        return Ok(out);
    }
    if let Some(table) = value.as_table() {
        let mut out = Vec::with_capacity(table.len());
        for (k, v) in table {
            out.push(parse_one(v, Some(k))?);
        }
        return Ok(out);
    }
    Err(format!("'{section}' must be an array of tables or a keyed table"))
}

pub(crate) fn parse_model_backend(value: &toml::Value, key_id: Option<&str>) -> Result<ModelBackendSpec, String> {
    use crate::models::registry::{
        is_builtin_id, valid_env_var_name, validate_endpoint, CustomBackendKind, DEFAULT_OLLAMA_ENDPOINT,
        MAX_TIMEOUT_SECS,
    };

    let table = value.as_table().ok_or_else(|| "model backend entry must be a table".to_string())?;
    let mut id: Option<String> = key_id.map(str::to_string);
    let mut label: Option<String> = None;
    let mut kind: Option<String> = None;
    let mut endpoint: Option<String> = None;
    let mut model: Option<String> = None;
    let mut api_key_env: Option<String> = None;
    let mut argv: Vec<String> = Vec::new();
    let mut paid: Option<bool> = None;
    let mut requires_network: Option<bool> = None;
    let mut timeout_secs: Option<u64> = None;

    for (key, val) in table {
        match key.as_str() {
            "id" => {
                let s = val.as_str().ok_or_else(|| "'models.id' must be a string".to_string())?;
                if let Some(existing) = &id {
                    if existing != s {
                        return Err(format!("model id '{s}' conflicts with table key '{existing}'"));
                    }
                }
                id = Some(s.to_string());
            }
            "label" => {
                let s = val.as_str().ok_or_else(|| "'models.label' must be a string".to_string())?.trim();
                if s.is_empty() {
                    return Err("'models.label' cannot be empty".into());
                }
                label = Some(s.to_string());
            }
            "kind" | "type" => {
                let s = val.as_str().ok_or_else(|| format!("'models.{key}' must be a string"))?.trim();
                if s.is_empty() {
                    return Err(format!("'models.{key}' cannot be empty"));
                }
                kind = Some(s.to_ascii_lowercase());
            }
            "endpoint" => {
                let s = val.as_str().ok_or_else(|| "'models.endpoint' must be a string".to_string())?.trim();
                if s.is_empty() {
                    return Err("'models.endpoint' cannot be empty".into());
                }
                endpoint = Some(s.to_string());
            }
            "model" => {
                let s = val.as_str().ok_or_else(|| "'models.model' must be a string".to_string())?.trim();
                if s.is_empty() {
                    return Err("'models.model' cannot be empty".into());
                }
                if s.contains(char::is_whitespace) {
                    return Err(format!("'models.model' cannot contain whitespace: '{s}'"));
                }
                model = Some(s.to_string());
            }
            "api_key" | "api-key" => {
                return Err(
                    "raw 'api_key' is not allowed in config.toml or plugin.toml; use 'api_key_env = \"ENV_VAR_NAME\"' instead"
                        .into(),
                );
            }
            "api_key_env" => {
                let s = val.as_str().ok_or_else(|| "'models.api_key_env' must be a string".to_string())?.trim();
                if !valid_env_var_name(s) {
                    return Err(
                        "'models.api_key_env' must be a valid environment variable name (use [A-Za-z_][A-Za-z0-9_]*), not a raw API key"
                            .into(),
                    );
                }
                api_key_env = Some(s.to_string());
            }
            "argv" | "command" => argv = parse_argv(&format!("models.{key}"), val)?,
            "paid" => {
                paid = Some(val.as_bool().ok_or_else(|| "'models.paid' must be a boolean".to_string())?);
            }
            "requires_network" => {
                requires_network =
                    Some(val.as_bool().ok_or_else(|| "'models.requires_network' must be a boolean".to_string())?);
            }
            "timeout_secs" => {
                let raw = val
                    .as_integer()
                    .ok_or_else(|| "'models.timeout_secs' must be a positive integer (seconds)".to_string())?;
                if raw <= 0 || raw as u64 > MAX_TIMEOUT_SECS {
                    return Err(format!("'models.timeout_secs' must be between 1 and {MAX_TIMEOUT_SECS} seconds"));
                }
                timeout_secs = Some(raw as u64);
            }
            other => return Err(format!("unknown key '{other}' in model backend definition")),
        }
    }

    let id = id.ok_or_else(|| "model backend is missing required 'id'".to_string())?;
    if !valid_id(&id) {
        return Err(format!("model backend id '{id}' is not valid (use only a-z, 0-9, _ and -)"));
    }
    if is_builtin_id(&id) {
        return Err(format!("model backend id '{id}' is reserved for a built-in backend"));
    }
    let label = label.unwrap_or_else(|| id.clone());
    let kind_str = kind.ok_or_else(|| format!("model backend '{id}' is missing required 'kind'"))?;
    let parsed_kind = CustomBackendKind::parse(&kind_str).ok_or_else(|| {
        format!("model backend '{id}' has unknown kind '{kind_str}' (expected openai, ollama, or cli)")
    })?;

    let is_loopback = match parsed_kind {
        CustomBackendKind::OpenAi => {
            if !argv.is_empty() {
                return Err(format!("model backend '{id}' (openai) cannot define 'argv'"));
            }
            let ep = endpoint
                .as_deref()
                .ok_or_else(|| format!("model backend '{id}' (openai) requires 'endpoint'"))?;
            validate_endpoint(ep)?
        }
        CustomBackendKind::Ollama => {
            if !argv.is_empty() {
                return Err(format!("model backend '{id}' (ollama) cannot define 'argv'"));
            }
            let ep = endpoint.get_or_insert_with(|| DEFAULT_OLLAMA_ENDPOINT.to_string());
            validate_endpoint(ep)?
        }
        CustomBackendKind::Cli => {
            if endpoint.is_some() {
                return Err(format!("model backend '{id}' (cli) cannot define 'endpoint'"));
            }
            if argv.is_empty() {
                return Err(format!("model backend '{id}' (cli) requires non-empty 'argv'"));
            }
            true
        }
    };

    let requires_network = requires_network.unwrap_or(match parsed_kind {
        CustomBackendKind::Cli => false,
        CustomBackendKind::OpenAi | CustomBackendKind::Ollama => !is_loopback,
    });

    Ok(ModelBackendSpec {
        id,
        label,
        kind: parsed_kind.word().to_string(),
        endpoint,
        model,
        api_key_env,
        argv,
        paid,
        requires_network,
        timeout_secs,
    })
}

fn parse_pane(value: &toml::Value, key_id: Option<&str>) -> Result<PaneSpec, String> {
    let table = value.as_table().ok_or_else(|| "pane entry must be a table".to_string())?;
    let mut id: Option<String> = key_id.map(str::to_string);
    let mut title: Option<String> = None;
    let mut slot: Option<String> = None;
    let mut adapter: Option<String> = None;

    for (key, val) in table {
        match key.as_str() {
            "id" => {
                let s = val.as_str().ok_or_else(|| "'panes.id' must be a string".to_string())?;
                if let Some(existing) = &id {
                    if existing != s {
                        return Err(format!("pane id '{s}' conflicts with table key '{existing}'"));
                    }
                }
                id = Some(s.to_string());
            }
            "title" => {
                let s = val.as_str().ok_or_else(|| "'panes.title' must be a string".to_string())?.trim();
                if s.is_empty() {
                    return Err("'panes.title' cannot be empty".into());
                }
                title = Some(s.to_string());
            }
            "slot" => {
                let s = val.as_str().ok_or_else(|| "'panes.slot' must be a string".to_string())?.trim();
                if s.is_empty() {
                    return Err("'panes.slot' cannot be empty".into());
                }
                slot = Some(s.to_string());
            }
            "adapter" => {
                let s = val.as_str().ok_or_else(|| "'panes.adapter' must be a string".to_string())?.trim();
                if !valid_id(s) {
                    return Err(format!("pane adapter '{s}' is not a valid ID"));
                }
                adapter = Some(s.to_string());
            }
            other => return Err(format!("unknown key '{other}' in pane definition")),
        }
    }

    let id = id.ok_or_else(|| "pane is missing required 'id'".to_string())?;
    if !valid_id(&id) {
        return Err(format!("pane id '{id}' is not valid (use only a-z, 0-9, _ and -)"));
    }
    let title = title.ok_or_else(|| format!("pane '{id}' is missing required 'title'"))?;
    Ok(PaneSpec { id, title, slot, adapter })
}

fn validate_relative_schema(rel: &str) -> Result<(), String> {
    if rel.is_empty() {
        return Err("'schema' cannot be empty".into());
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return Err(format!("'schema' path '{rel}' must be relative to the plugin folder"));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir | Component::RootDir | Component::Prefix(_)) {
            return Err(format!("'schema' path '{rel}' cannot traverse outside the plugin folder"));
        }
    }
    Ok(())
}

/// Resolves a plugin's relative `schema` path and verifies it exists inside `plugin_dir`.
pub(crate) fn resolve_relative_schema(plugin_dir: &Path, rel: &str) -> Result<PathBuf, String> {
    validate_relative_schema(rel)?;
    let joined = plugin_dir.join(rel);
    if !joined.is_file() {
        return Err(format!("declared schema file '{}' does not exist", joined.display()));
    }
    let canon_dir = std::fs::canonicalize(plugin_dir).map_err(|e| format!("can't resolve plugin dir: {e}"))?;
    let canon_file = std::fs::canonicalize(&joined).map_err(|e| format!("can't resolve schema '{}': {e}", joined.display()))?;
    if !canon_file.starts_with(&canon_dir) {
        return Err(format!("declared schema '{}' escapes the plugin folder", rel));
    }
    Ok(canon_file)
}
