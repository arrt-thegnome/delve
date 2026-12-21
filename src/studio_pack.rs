//! Declarative Starter Station Pack exporter (`plugin.toml` + `theme.toml` +
//! `layout.toml` + `keymap.toml`).
//!
//! Exported packs are strictly declarative (`tier = "pack"`, `schema_version = 1`,
//! zero executable `[[actions]]`/`[[hooks]]`/`[[adapters]]`/`[[models]]`) and
//! preserve `LOCAL` and human review-queue (`Ctrl+R`) guardrails.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::actions::keymap;
use crate::config;
use crate::layout::LayoutConfig;
use crate::plugin::{self, manifest};

/// Built-in theme names that a pack slug or bundled theme may never overwrite.
pub const BUILT_IN_THEME_NAMES: &[&str] = &[
    "obsidian-dark",
    "obsidian-light",
    "silicon-rig-dark",
    "silicon-rig-light",
];

/// Input specification for exporting a declarative Starter Station Pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackExportSpec {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub theme_toml: Option<String>,
    pub layout_toml: Option<String>,
    pub keymap_toml: Option<String>,
}

/// Summary returned by [`export_pack`] after atomically writing pack files.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PackExportResult {
    pub pack_dir: PathBuf,
    pub files: Vec<PathBuf>,
    pub total_bytes: usize,
}

/// Validates and atomically writes a declarative Starter Station Pack into
/// `dest_root/<slug>/`.
pub fn export_pack(dest_root: &Path, spec: &PackExportSpec) -> Result<PackExportResult, String> {
    let slug = spec.slug.trim();
    if !plugin::valid_id(slug) {
        return Err(format!("invalid pack slug '{slug}' (use only a-z, 0-9, _ and -)"));
    }
    if is_built_in_theme_name(slug) {
        return Err(format!("pack slug '{slug}' collides with a built-in theme name"));
    }
    let name = spec.name.trim();
    if name.is_empty() {
        return Err("pack name cannot be empty".into());
    }

    if let Some(theme_text) = spec.theme_toml.as_deref() {
        validate_theme_toml(theme_text)?;
    }
    if let Some(layout_text) = spec.layout_toml.as_deref() {
        LayoutConfig::parse(layout_text).map_err(|e| format!("invalid layout.toml: {e}"))?;
    }
    if let Some(keymap_text) = spec.keymap_toml.as_deref() {
        keymap::parse_keymap(keymap_text).map_err(|e| format!("invalid keymap.toml: {e}"))?;
    }

    let manifest_toml = render_pack_manifest(slug, name, spec.description.trim());
    // Self-check that the generated manifest parses cleanly with zero executable sections.
    let parsed = manifest::parse_manifest(&manifest_toml, Path::new("/"))
        .map_err(|e| format!("generated plugin.toml failed validation: {e}"))?;
    debug_assert!(
        parsed.actions.is_empty()
            && parsed.hooks.is_empty()
            && parsed.adapters.is_empty()
            && parsed.models.is_empty()
    );

    let pack_dir = dest_root.join(slug);
    let mut files = Vec::new();
    let mut total_bytes = 0usize;

    let mut write_part = |filename: &str, content: &str| -> Result<(), String> {
        let dest = pack_dir.join(filename);
        config::write_atomic(&dest, content)?;
        total_bytes += content.len();
        files.push(dest);
        Ok(())
    };

    write_part("plugin.toml", &manifest_toml)?;
    if let Some(theme_text) = spec.theme_toml.as_deref() {
        write_part("theme.toml", theme_text)?;
    }
    if let Some(layout_text) = spec.layout_toml.as_deref() {
        write_part("layout.toml", layout_text)?;
    }
    if let Some(keymap_text) = spec.keymap_toml.as_deref() {
        write_part("keymap.toml", keymap_text)?;
    }

    Ok(PackExportResult { pack_dir, files, total_bytes })
}

fn is_built_in_theme_name(name: &str) -> bool {
    BUILT_IN_THEME_NAMES.contains(&name)
}

fn validate_theme_toml(text: &str) -> Result<(), String> {
    let table: toml::Table = text.parse().map_err(|e| format!("invalid theme.toml: {e}"))?;
    if let Some(name) = table.get("name").and_then(|v| v.as_str()) {
        if is_built_in_theme_name(name) {
            return Err(format!("cannot export pack theme with built-in name '{name}'"));
        }
    }
    Ok(())
}

/// Renders the deterministic declarative `plugin.toml` manifest for a pack.
pub fn render_pack_manifest(slug: &str, name: &str, description: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "schema_version = 1");
    let _ = writeln!(out, "id = {}", config::toml_quote(slug));
    let _ = writeln!(out, "name = {}", config::toml_quote(name));
    let _ = writeln!(out, "version = \"0.1.0\"");
    if !description.is_empty() {
        let _ = writeln!(out, "description = {}", config::toml_quote(description));
    }
    let _ = writeln!(out, "tier = \"pack\"");
    out
}
