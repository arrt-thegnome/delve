//! Declarative `$XDG_CONFIG_HOME/delve/layout.toml` (and optional theme `[layout]`)
//! loader, validator, serializer, and atomic writer.
//!
//! Missing `layout.toml` returns [`LayoutConfig::default()`], which matches
//! Delve's historical hardcoded layout constants bit-for-bit.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::config;

/// Default docked side pane width in logical pixels (matches `plex::SIDE_W`).
pub const DEFAULT_SIDE_PANE_WIDTH: u16 = 400;
/// Minimum allowed `side_pane_width` in logical pixels.
pub const MIN_SIDE_PANE_WIDTH: u16 = 360;
/// Maximum allowed `side_pane_width` in logical pixels.
pub const MAX_SIDE_PANE_WIDTH: u16 = 560;

/// Default bus fold threshold (matches `graph::LONG_BUS`).
pub const DEFAULT_BUS_FOLD_THRESHOLD: usize = 9;
/// Minimum allowed `bus_fold_threshold`.
pub const MIN_BUS_FOLD_THRESHOLD: usize = 4;
/// Maximum allowed `bus_fold_threshold`.
pub const MAX_BUS_FOLD_THRESHOLD: usize = 100;

/// Where the side pane sits relative to the map die.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SidePlacement {
    #[default]
    Right,
    Left,
    Window,
    Hidden,
}

impl SidePlacement {
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "right" => Some(Self::Right),
            "left" => Some(Self::Left),
            "window" => Some(Self::Window),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Left => "left",
            Self::Window => "window",
            Self::Hidden => "hidden",
        }
    }
}

/// How the "What's running" board is shown in the side panel (or narrow bottom).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BoardMode {
    #[default]
    Docked,
    Folded,
    Hidden,
}

impl BoardMode {
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "docked" => Some(Self::Docked),
            "folded" => Some(Self::Folded),
            "hidden" => Some(Self::Hidden),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Docked => "docked",
            Self::Folded => "folded",
            Self::Hidden => "hidden",
        }
    }
}

/// Card/cell density scaling on the map die.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CardDensity {
    Compact,
    #[default]
    Normal,
    Roomy,
}

impl CardDensity {
    pub fn parse(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "compact" => Some(Self::Compact),
            "normal" => Some(Self::Normal),
            "roomy" => Some(Self::Roomy),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Normal => "normal",
            Self::Roomy => "roomy",
        }
    }
}

/// Declarative layout configuration from `layout.toml` or a theme's `[layout]` table.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LayoutConfig {
    pub side_placement: SidePlacement,
    pub side_pane_width: u16,
    pub show_key_bar: bool,
    pub show_top_bar: bool,
    pub board_mode: BoardMode,
    pub card_density: CardDensity,
    pub bus_fold_threshold: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reduced_motion: Option<bool>,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            side_placement: SidePlacement::Right,
            side_pane_width: DEFAULT_SIDE_PANE_WIDTH,
            show_key_bar: true,
            show_top_bar: true,
            board_mode: BoardMode::Docked,
            card_density: CardDensity::Normal,
            bus_fold_threshold: DEFAULT_BUS_FOLD_THRESHOLD,
            reduced_motion: None,
        }
    }
}

/// Serializable report returned by `delve layout --json`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LayoutReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout_path: Option<PathBuf>,
    pub exists: bool,
    pub layout: LayoutConfig,
}

impl LayoutConfig {
    /// Parses `layout.toml` text into a validated [`LayoutConfig`].
    pub fn parse(text: &str) -> Result<Self, String> {
        let table: toml::Table = text.parse().map_err(|e| format!("invalid TOML: {e}"))?;
        Self::parse_table(&table)
    }

    /// Parses a TOML table (top-level `layout.toml` or a theme's `[layout]` table).
    pub fn parse_table(table: &toml::Table) -> Result<Self, String> {
        let mut cfg = Self::default();
        for (key, value) in table {
            match key.as_str() {
                "side_placement" => {
                    let s = value.as_str().ok_or_else(|| "'side_placement' must be a string (right, left, window, hidden)".to_string())?;
                    cfg.side_placement = SidePlacement::parse(s)
                        .ok_or_else(|| format!("unknown side_placement '{s}' (expected right, left, window, or hidden)"))?;
                }
                "side_pane_width" => {
                    let raw = value
                        .as_integer()
                        .ok_or_else(|| format!("'side_pane_width' must be an integer in {MIN_SIDE_PANE_WIDTH}..={MAX_SIDE_PANE_WIDTH}"))?;
                    if raw < i64::from(MIN_SIDE_PANE_WIDTH) || raw > i64::from(MAX_SIDE_PANE_WIDTH) {
                        return Err(format!(
                            "'side_pane_width' {raw} is out of range (expected {MIN_SIDE_PANE_WIDTH}..={MAX_SIDE_PANE_WIDTH})"
                        ));
                    }
                    cfg.side_pane_width = raw as u16;
                }
                "show_key_bar" => {
                    cfg.show_key_bar = value.as_bool().ok_or_else(|| "'show_key_bar' must be true or false".to_string())?;
                }
                "show_top_bar" => {
                    cfg.show_top_bar = value.as_bool().ok_or_else(|| "'show_top_bar' must be true or false".to_string())?;
                }
                "board_mode" => {
                    let s = value.as_str().ok_or_else(|| "'board_mode' must be a string (docked, folded, hidden)".to_string())?;
                    cfg.board_mode = BoardMode::parse(s)
                        .ok_or_else(|| format!("unknown board_mode '{s}' (expected docked, folded, or hidden)"))?;
                }
                "card_density" => {
                    let s = value.as_str().ok_or_else(|| "'card_density' must be a string (compact, normal, roomy)".to_string())?;
                    cfg.card_density = CardDensity::parse(s)
                        .ok_or_else(|| format!("unknown card_density '{s}' (expected compact, normal, or roomy)"))?;
                }
                "bus_fold_threshold" => {
                    let raw = value
                        .as_integer()
                        .ok_or_else(|| format!("'bus_fold_threshold' must be an integer in {MIN_BUS_FOLD_THRESHOLD}..={MAX_BUS_FOLD_THRESHOLD}"))?;
                    if raw < MIN_BUS_FOLD_THRESHOLD as i64 || raw > MAX_BUS_FOLD_THRESHOLD as i64 {
                        return Err(format!(
                            "'bus_fold_threshold' {raw} is out of range (expected {MIN_BUS_FOLD_THRESHOLD}..={MAX_BUS_FOLD_THRESHOLD})"
                        ));
                    }
                    cfg.bus_fold_threshold = raw as usize;
                }
                "reduced_motion" => {
                    cfg.reduced_motion = Some(value.as_bool().ok_or_else(|| "'reduced_motion' must be true or false".to_string())?);
                }
                other => return Err(format!("unknown layout key '{other}'")),
            }
        }
        Ok(cfg)
    }

    /// Loads `layout.toml` from `path`. Missing file returns `Ok(LayoutConfig::default())`.
    pub fn load_from(path: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(format!("can't read {}: {err}", path.display())),
        };
        Self::parse(&text).map_err(|err| format!("{}: {err}", path.display()))
    }

    /// Loads `$XDG_CONFIG_HOME/delve/layout.toml` (missing file = defaults).
    pub fn load() -> Result<Self, String> {
        Self::load_from(&config::layout_file())
    }

    /// Loads `$XDG_CONFIG_HOME/delve/layout.toml`, falling back to defaults on error.
    pub fn load_or_default() -> (Self, Option<String>) {
        let path = config::layout_file();
        match Self::load_from(&path) {
            Ok(cfg) => (cfg, None),
            Err(err) => (Self::default(), Some(err)),
        }
    }

    /// Deterministic TOML serialization that round-trips cleanly through [`Self::parse`].
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "side_placement = {}", config::toml_quote(self.side_placement.as_str()));
        let _ = writeln!(out, "side_pane_width = {}", self.side_pane_width);
        let _ = writeln!(out, "show_key_bar = {}", self.show_key_bar);
        let _ = writeln!(out, "show_top_bar = {}", self.show_top_bar);
        let _ = writeln!(out, "board_mode = {}", config::toml_quote(self.board_mode.as_str()));
        let _ = writeln!(out, "card_density = {}", config::toml_quote(self.card_density.as_str()));
        let _ = writeln!(out, "bus_fold_threshold = {}", self.bus_fold_threshold);
        if let Some(rm) = self.reduced_motion {
            let _ = writeln!(out, "reduced_motion = {rm}");
        }
        out
    }

    /// Atomically writes `self.to_toml()` to `path` via a sibling temp file + rename.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        config::write_atomic(path, &self.to_toml())
    }

    /// Builds a serializable report for `delve layout --json`.
    pub fn report(&self, path: Option<PathBuf>) -> LayoutReport {
        let exists = path.as_deref().is_some_and(Path::is_file);
        LayoutReport { layout_path: path, exists, layout: self.clone() }
    }
}

#[cfg(test)]
mod tests;
