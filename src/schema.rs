//! Typed declarative `<library>/schema.toml` parser and `delve scan` validator.
//!
//! Libraries without `schema.toml` behave 100% identically to core Delve.
//! A `schema.toml` may declare custom page kinds with typed frontmatter fields
//! (`text`, `number`, `date`, `enum`, `bool`, `url`, optional `required` and
//! `safe_id`), custom link words with kind/source/date constraints, and optional
//! `packs = ["<plugin-id>", ...]` resolving bundled `schema.toml` files from
//! enabled user plugins. It can never redefine or weaken core built-in kinds or
//! truth-rule link words.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::graph::{Graph, Label, Thought, What};
use crate::plugin::{valid_id, LoadedPlugin};

/// Core built-in page kinds that `schema.toml` cannot redefine.
pub const CORE_KINDS: &[&str] = &["claim", "question", "hunch", "position", "work", "group", "person", "thing", "none"];

/// Core built-in link words that `schema.toml` cannot redefine.
pub const CORE_LINK_WORDS: &[&str] = &[
    "for",
    "against",
    "influence",
    "funds",
    "steers",
    "served",
    "authored",
    "taught",
    "worked-with",
    "related",
    "crux",
    "as",
    "own-words",
    "exposure",
    "inference",
    "pushed",
    "pulled",
    "via",
    "when",
    "documented",
    "disputed",
    "false",
    "agent",
];

/// Supported value types for a declared frontmatter field.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldType {
    Text,
    Number,
    Date,
    Enum { values: Vec<String> },
    Bool,
    Url,
}

/// One typed frontmatter field in `[kinds.<name>.fields.<field>]`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FieldSpec {
    #[serde(flatten)]
    pub field_type: FieldType,
    pub required: bool,
    pub safe_id: bool,
}

/// One custom page kind declared in `[kinds.<name>]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct KindSpec {
    pub takes_label: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, FieldSpec>,
}

/// One custom link word declared in `[links.<word>]`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct LinkSpec {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub from_kinds: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to_kinds: Vec<String>,
    pub require_source: bool,
    pub allow_when: bool,
}

/// Resolved declarative schema for a library (including any merged plugin packs).
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Schema {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packs: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kinds: BTreeMap<String, KindSpec>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<String, LinkSpec>,
}

impl Schema {
    /// Set of all custom link words declared by this schema.
    pub fn custom_link_words(&self) -> BTreeSet<String> {
        self.links.keys().cloned().collect()
    }

    /// True when any of `custom_words` is declared with `allow_when = true`.
    pub fn allows_when_for(&self, custom_words: &[String]) -> bool {
        custom_words
            .iter()
            .any(|w| self.links.get(w).is_some_and(|spec| spec.allow_when))
    }
}

/// Parses a `schema.toml` document.
pub fn parse(text: &str) -> Result<Schema, String> {
    parse_inner(text, true)
}

fn parse_inner(text: &str, allow_packs: bool) -> Result<Schema, String> {
    let table: toml::Table = text.parse().map_err(|e| format!("invalid TOML: {e}"))?;
    let mut schema = Schema::default();

    for (key, value) in &table {
        match key.as_str() {
            "name" => {
                let s = value.as_str().ok_or_else(|| "'name' must be a string".to_string())?.trim();
                if !s.is_empty() {
                    schema.name = Some(s.to_string());
                }
            }
            "version" => {
                let s = value.as_str().ok_or_else(|| "'version' must be a string".to_string())?.trim();
                if !s.is_empty() {
                    schema.version = Some(s.to_string());
                }
            }
            "packs" => {
                if !allow_packs {
                    return Err("plugin schema packs cannot recursively declare 'packs'".into());
                }
                let arr = value.as_array().ok_or_else(|| "'packs' must be an array of plugin IDs".to_string())?;
                for item in arr {
                    let id = item.as_str().ok_or_else(|| "'packs' entries must be strings".to_string())?.trim();
                    if !valid_id(id) {
                        return Err(format!("pack id '{id}' is not valid (use only a-z, 0-9, _ and -)"));
                    }
                    if !schema.packs.iter().any(|p| p == id) {
                        schema.packs.push(id.to_string());
                    }
                }
            }
            "kinds" => schema.kinds = parse_kinds(value)?,
            "links" => schema.links = parse_links(value)?,
            other => return Err(format!("unknown key '{other}' in schema.toml")),
        }
    }
    Ok(schema)
}

fn parse_kinds(value: &toml::Value) -> Result<BTreeMap<String, KindSpec>, String> {
    let table = value.as_table().ok_or_else(|| "'kinds' must be a table".to_string())?;
    let mut out = BTreeMap::new();
    for (raw_name, val) in table {
        let name = raw_name.trim().to_ascii_lowercase();
        if CORE_KINDS.contains(&name.as_str()) {
            return Err(format!("schema.toml cannot redefine built-in kind '{name}'"));
        }
        if !valid_id(&name) {
            return Err(format!("custom kind '{raw_name}' is not valid (use only a-z, 0-9, _ and -)"));
        }
        let kt = val.as_table().ok_or_else(|| format!("'kinds.{name}' must be a table"))?;
        let mut spec = KindSpec::default();
        for (k, v) in kt {
            match k.as_str() {
                "takes_label" => {
                    spec.takes_label = v.as_bool().ok_or_else(|| format!("'kinds.{name}.takes_label' must be a boolean"))?;
                }
                "fields" => spec.fields = parse_fields(&name, v)?,
                other => return Err(format!("unknown key '{other}' in 'kinds.{name}'")),
            }
        }
        out.insert(name, spec);
    }
    Ok(out)
}

fn parse_fields(kind_name: &str, value: &toml::Value) -> Result<BTreeMap<String, FieldSpec>, String> {
    let table = value.as_table().ok_or_else(|| format!("'kinds.{kind_name}.fields' must be a table"))?;
    let mut out = BTreeMap::new();
    for (field_name, val) in table {
        if !valid_id(field_name) {
            return Err(format!("field name '{field_name}' on kind '{kind_name}' must use only a-z, 0-9, _ and -"));
        }
        if crate::graph::CORE_FRONTMATTER_KEYS.contains(&field_name.to_ascii_lowercase().as_str()) {
            return Err(format!(
                "field name '{field_name}' on kind '{kind_name}' is reserved by Delve's core frontmatter"
            ));
        }
        let ft = val
            .as_table()
            .ok_or_else(|| format!("'kinds.{kind_name}.fields.{field_name}' must be a table"))?;
        let mut type_word: Option<String> = None;
        let mut enum_values: Option<Vec<String>> = None;
        let mut required = false;
        let mut safe_id = false;

        for (k, v) in ft {
            match k.as_str() {
                "type" | "field_type" => {
                    if type_word.is_some() {
                        return Err(format!("field '{kind_name}.{field_name}' sets both 'type' and 'field_type'"));
                    }
                    let s = v
                        .as_str()
                        .ok_or_else(|| format!("'kinds.{kind_name}.fields.{field_name}.{k}' must be a string"))?
                        .trim()
                        .to_ascii_lowercase();
                    type_word = Some(s);
                }
                "values" => {
                    let arr = v
                        .as_array()
                        .ok_or_else(|| format!("'kinds.{kind_name}.fields.{field_name}.values' must be an array of strings"))?;
                    let mut vals = Vec::with_capacity(arr.len());
                    for item in arr {
                        let s = item
                            .as_str()
                            .ok_or_else(|| format!("'kinds.{kind_name}.fields.{field_name}.values' entries must be strings"))?
                            .trim();
                        if s.is_empty() {
                            return Err(format!("'kinds.{kind_name}.fields.{field_name}.values' cannot contain empty strings"));
                        }
                        vals.push(s.to_string());
                    }
                    if vals.is_empty() {
                        return Err(format!("'kinds.{kind_name}.fields.{field_name}.values' cannot be empty"));
                    }
                    enum_values = Some(vals);
                }
                "required" => {
                    required = v
                        .as_bool()
                        .ok_or_else(|| format!("'kinds.{kind_name}.fields.{field_name}.required' must be a boolean"))?;
                }
                "safe_id" => {
                    safe_id = v
                        .as_bool()
                        .ok_or_else(|| format!("'kinds.{kind_name}.fields.{field_name}.safe_id' must be a boolean"))?;
                }
                other => return Err(format!("unknown key '{other}' in 'kinds.{kind_name}.fields.{field_name}'")),
            }
        }

        let word = type_word.ok_or_else(|| format!("field '{kind_name}.{field_name}' is missing required 'type'"))?;
        let field_type = match word.as_str() {
            "text" => {
                if enum_values.is_some() {
                    return Err(format!("'values' is only allowed on enum fields ('{kind_name}.{field_name}')"));
                }
                FieldType::Text
            }
            "number" => {
                if enum_values.is_some() {
                    return Err(format!("'values' is only allowed on enum fields ('{kind_name}.{field_name}')"));
                }
                FieldType::Number
            }
            "date" => {
                if enum_values.is_some() {
                    return Err(format!("'values' is only allowed on enum fields ('{kind_name}.{field_name}')"));
                }
                FieldType::Date
            }
            "enum" => {
                let values = enum_values.ok_or_else(|| format!("enum field '{kind_name}.{field_name}' requires non-empty 'values'"))?;
                FieldType::Enum { values }
            }
            "bool" => {
                if enum_values.is_some() {
                    return Err(format!("'values' is only allowed on enum fields ('{kind_name}.{field_name}')"));
                }
                FieldType::Bool
            }
            "url" => {
                if enum_values.is_some() {
                    return Err(format!("'values' is only allowed on enum fields ('{kind_name}.{field_name}')"));
                }
                FieldType::Url
            }
            other => {
                return Err(format!(
                    "unknown field type '{other}' on '{kind_name}.{field_name}' (expected text, number, date, enum, bool, or url)"
                ));
            }
        };

        out.insert(field_name.clone(), FieldSpec { field_type, required, safe_id });
    }
    Ok(out)
}

fn parse_links(value: &toml::Value) -> Result<BTreeMap<String, LinkSpec>, String> {
    let table = value.as_table().ok_or_else(|| "'links' must be a table".to_string())?;
    let mut out = BTreeMap::new();
    for (raw_word, val) in table {
        let word = raw_word.trim().to_ascii_lowercase();
        if CORE_LINK_WORDS.contains(&word.as_str()) {
            return Err(format!("schema.toml cannot redefine built-in link word '{word}'"));
        }
        if !valid_id(&word) {
            return Err(format!("custom link word '{raw_word}' is not valid (use only a-z, 0-9, _ and -)"));
        }
        let lt = val.as_table().ok_or_else(|| format!("'links.{word}' must be a table"))?;
        let mut spec = LinkSpec::default();
        for (k, v) in lt {
            match k.as_str() {
                "from_kinds" => spec.from_kinds = parse_kind_list(&format!("links.{word}.from_kinds"), v)?,
                "to_kinds" => spec.to_kinds = parse_kind_list(&format!("links.{word}.to_kinds"), v)?,
                "require_source" => {
                    spec.require_source = v.as_bool().ok_or_else(|| format!("'links.{word}.require_source' must be a boolean"))?;
                }
                "allow_when" => {
                    spec.allow_when = v.as_bool().ok_or_else(|| format!("'links.{word}.allow_when' must be a boolean"))?;
                }
                other => return Err(format!("unknown key '{other}' in 'links.{word}'")),
            }
        }
        out.insert(word, spec);
    }
    Ok(out)
}

fn parse_kind_list(key: &str, value: &toml::Value) -> Result<Vec<String>, String> {
    let arr = value.as_array().ok_or_else(|| format!("'{key}' must be an array of kind names"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let s = item
            .as_str()
            .ok_or_else(|| format!("'{key}' entries must be strings"))?
            .trim()
            .to_ascii_lowercase();
        if !valid_id(&s) {
            return Err(format!("'{key}' contains invalid kind name '{s}'"));
        }
        out.push(s);
    }
    Ok(out)
}

/// Loads `<dir>/schema.toml` if present and resolves any declared `packs` against
/// `plugins` (enabled plugins from `$XDG_CONFIG_HOME/delve/plugins/`).
/// Returns `Ok(None)` when `<dir>/schema.toml` does not exist.
pub fn load_for_library(dir: &Path, plugins: &[LoadedPlugin]) -> Result<Option<Schema>, String> {
    let path = dir.join("schema.toml");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("can't read {}: {err}", path.display())),
    };
    let local = parse(&text)?;
    if local.packs.is_empty() {
        return Ok(Some(local));
    }

    let mut merged = Schema {
        name: local.name,
        version: local.version,
        packs: local.packs.clone(),
        kinds: BTreeMap::new(),
        links: BTreeMap::new(),
    };
    for pack_id in &local.packs {
        let Some(plugin) = plugins.iter().find(|p| p.manifest.id == *pack_id) else {
            return Err(format!("schema.toml references pack '{pack_id}', which is not installed"));
        };
        if !plugin.enabled {
            return Err(format!("schema.toml references pack '{pack_id}', which is disabled"));
        }
        let Some(pack_schema_path) = &plugin.schema_path else {
            return Err(format!("schema.toml references pack '{pack_id}', which declares no schema file"));
        };
        let pack_text = fs::read_to_string(pack_schema_path)
            .map_err(|e| format!("can't read pack '{pack_id}' schema {}: {e}", pack_schema_path.display()))?;
        let pack_schema = parse_inner(&pack_text, false).map_err(|e| format!("pack '{pack_id}' schema: {e}"))?;
        for (k, v) in pack_schema.kinds {
            merged.kinds.insert(k, v);
        }
        for (k, v) in pack_schema.links {
            merged.links.insert(k, v);
        }
    }
    for (k, v) in local.kinds {
        merged.kinds.insert(k, v);
    }
    for (k, v) in local.links {
        merged.links.insert(k, v);
    }
    Ok(Some(merged))
}

/// Validates every custom-kind page and custom link in `graph` against `schema`.
pub fn validate(schema: &Schema, graph: &Graph) -> Vec<String> {
    let mut problems = Vec::new();

    for thought in graph.thoughts.values() {
        let Some(kind_name) = thought.custom_kind.as_deref() else {
            continue;
        };
        let Some(kind_spec) = schema.kinds.get(kind_name) else {
            continue;
        };
        let page = page_label(thought);

        if !kind_spec.takes_label && thought.label != Label::None {
            problems.push(format!("{page} is kind '{kind_name}', which takes no label"));
        }

        for (field_name, field_spec) in &kind_spec.fields {
            let values: Vec<&str> = thought
                .extra_fields
                .get(field_name)
                .into_iter()
                .flatten()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            if values.is_empty() {
                if field_spec.required {
                    problems.push(format!("{page}: missing required field '{field_name}' for kind '{kind_name}'"));
                }
                continue;
            }
            for val in values {
                if let Err(why) = check_field_value(field_name, val, field_spec) {
                    problems.push(format!("{page}: {why}"));
                }
            }
        }
    }

    for link in &graph.links {
        for word in &link.custom_words {
            let Some(link_spec) = schema.links.get(word) else {
                continue;
            };
            if !link_spec.from_kinds.is_empty() {
                if let Some(from_t) = graph.thoughts.get(&link.from) {
                    let from_kind = thought_kind_name(from_t);
                    if !link_spec.from_kinds.iter().any(|k| k == from_kind) {
                        problems.push(format!(
                            "'{}' {word} '{}', but '{}' has kind '{from_kind}' (expected {})",
                            link.from,
                            link.to,
                            link.from,
                            link_spec.from_kinds.join(" or ")
                        ));
                    }
                }
            }
            if !link_spec.to_kinds.is_empty() {
                if let Some(to_t) = graph.thoughts.get(&link.to) {
                    let to_kind = thought_kind_name(to_t);
                    if !link_spec.to_kinds.iter().any(|k| k == to_kind) {
                        problems.push(format!(
                            "'{}' {word} '{}', but '{}' has kind '{to_kind}' (expected {})",
                            link.from,
                            link.to,
                            link.to,
                            link_spec.to_kinds.join(" or ")
                        ));
                    }
                }
            }
            if link_spec.require_source && link.cites.is_empty() {
                problems.push(format!("'{}' {word} '{}': '{word}' requires a source number", link.from, link.to));
            }
            if let Some(when) = &link.when {
                if !link_spec.allow_when && !link.tie() && !link.served && link.contact.is_none() {
                    problems.push(format!("'{}' {word} '{}': '{word}' does not allow 'when'", link.from, link.to));
                } else if link_spec.allow_when && !valid_date(when) {
                    problems.push(format!("'{}' {word} '{}': unreadable 'when' date '{when}'", link.from, link.to));
                }
            }
        }
    }

    problems
}

fn check_field_value(name: &str, val: &str, spec: &FieldSpec) -> Result<(), String> {
    match &spec.field_type {
        FieldType::Text => {}
        FieldType::Number => {
            if !val.parse::<f64>().is_ok_and(f64::is_finite) {
                return Err(format!("field '{name}' value '{val}' is not a valid number"));
            }
        }
        FieldType::Date => {
            if !valid_date(val) {
                return Err(format!("field '{name}' value '{val}' is not a readable date"));
            }
        }
        FieldType::Enum { values } => {
            if !values.iter().any(|allowed| allowed == val) {
                return Err(format!("field '{name}' value '{val}' is not one of [{}]", values.join(", ")));
            }
        }
        FieldType::Bool => {
            if !matches!(val.to_ascii_lowercase().as_str(), "true" | "false") {
                return Err(format!("field '{name}' value '{val}' is not true or false"));
            }
        }
        FieldType::Url => {
            if !valid_http_url(val) {
                return Err(format!("field '{name}' value '{val}' is not a valid http(s) URL"));
            }
        }
    }
    if spec.safe_id && !valid_id(val) {
        return Err(format!("field '{name}' value '{val}' is not a safe ID ([a-z0-9_-]+)"));
    }
    Ok(())
}

/// True when `val` is either a Delve `dates::parse` date/span or an ISO `YYYY-MM-DD` date.
pub fn valid_date(val: &str) -> bool {
    let s = val.trim();
    if s.is_empty() {
        return false;
    }
    if crate::dates::parse(s).is_some() {
        return true;
    }
    parse_iso_ymd(s)
}

fn parse_iso_ymd(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let Ok(year) = s[0..4].parse::<u32>() else { return false };
    let Ok(month) = s[5..7].parse::<u32>() else { return false };
    let Ok(day) = s[8..10].parse::<u32>() else { return false };
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day <= max_day
}

/// True when `val` is an `http://` or `https://` URL with a non-empty host and no whitespace.
pub fn valid_http_url(val: &str) -> bool {
    let s = val.trim();
    if s.is_empty() || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")) else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && !host.starts_with('.')
}

/// The effective kind word of `thought` for custom link `from_kinds`/`to_kinds` checks.
pub fn thought_kind_name(thought: &Thought) -> &str {
    if let Some(custom) = thought.custom_kind.as_deref() {
        custom
    } else {
        match thought.what {
            What::Thing => "thing",
            other => other.word(),
        }
    }
}

fn page_label(thought: &Thought) -> String {
    let folder = thought
        .path
        .as_ref()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "pages".to_string());
    format!("{folder}/{}.md", thought.id)
}

#[cfg(test)]
mod tests;
