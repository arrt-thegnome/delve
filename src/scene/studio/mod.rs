//! Visual Theme, Layout & Controls Studio (`Ctrl+Shift+D`): Direction A Side
//! Pane Studio + Direction C Command Studio Sheet (`Alt+P`), live Theme / Layout
//! / Controls tabs, IME-safe inputs, press-to-record hotkeys, conflict Swap /
//! Dismiss, `[bar.banks]` editing, snapshot reset (`Alt+R`), atomic save
//! (`Ctrl+S`), and declarative Starter Station Pack export (`Alt+E`).

mod apply;
mod controls;
mod controls_draw;
mod draw;
mod export;
mod input;
mod sheet;
mod tabs;

use std::path::PathBuf;
use std::time::Instant;

use delve::actions::{ActionRegistry, ActionScope};
use delve::layout::{BoardMode, CardDensity, LayoutConfig, SidePlacement};

pub use self::controls::ControlsState;
pub use self::export::{ExportDraft, ExportField};
use self::tabs::{
    draft_theme_for, format_hex, has_invalid_hex_chars, parse_hex_rgb, quick_swatches, role_rgb,
};
use super::Scene;
use crate::looks::{Connectors, Style};
use crate::plex::Rect;
use crate::settings::ConnectorsSetting;
use crate::theme::{Palette, Rgb, Theme};
use crate::themes::{self, ThemeFile};

/// The 8 primary colour roles editable in Studio (remaining roles stay
/// preserved via `based-on` or the loaded user `ThemeFile`).
pub(super) const COLOUR_ROLES: [&str; 8] = [
    "die", "cell", "hub", "hub_edge", "ink", "link", "selected", "agent",
];

const WHEEL_STEP: f32 = 48.0;

/// Which Studio tab is active (`Alt+1`–`Alt+3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioTab {
    Theme,
    Layout,
    Controls,
}

/// Exact pre-open snapshot restored by `Alt+R`.
#[derive(Debug, Clone)]
pub struct StudioSnapshot {
    pub theme: Theme,
    pub theme_name: &'static str,
    pub palette: Palette,
    pub style: Style,
    pub connectors: ConnectorsSetting,
    pub ui_size: u16,
    pub reading_size: u16,
    pub layout_cfg: LayoutConfig,
    pub actions: ActionRegistry,
}

/// Interactive targets registered during Studio rendering for pointer clicks.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum StudioHit {
    Tab(StudioTab),
    ToggleExpanded,
    ToggleToml,
    ToggleExport,
    Reset,
    Save,
    Preset(String),
    FocusName,
    FocusColour(&'static str),
    PickSwatch(&'static str, Rgb),
    Connectors(Connectors),
    ConnectorWidth(i32),
    CornerRadius(i32),
    DotGrid(bool),
    Effect(&'static str, i32),
    SidePlacement(SidePlacement),
    SideWidth(i32),
    ShowKeyBar(bool),
    ShowTopBar(bool),
    BoardMode(BoardMode),
    CardDensity(CardDensity),
    BusFold(i32),
    UiSize(i32),
    ReadingSize(i32),
    ReducedMotion(Option<bool>),
    FocusFilter,
    ClearFilter,
    FilterScope(Option<ActionScope>),
    RecordKey(String),
    CancelRecord,
    UnbindAction(String),
    SwapConflict(String, String),
    DismissConflict(String, String),
    BarToggleHidden,
    BarBank(&'static str),
    BarMove(&'static str, usize, i32),
    BarToggleHide(String),
    ResetDefaults,
    FocusExportSlug,
    FocusExportName,
    FocusExportDesc,
    ExportInclude(&'static str),
    ConfirmExport,
}

/// Live Studio state held on `Scene::studio` (`Option<StudioPane>`).
#[derive(Debug, Clone)]
pub struct StudioPane {
    pub tab: StudioTab,
    pub expanded: bool,
    pub show_toml: bool,
    pub show_export: bool,
    pub dirty: bool,
    pub theme_dirty: bool,
    pub layout_dirty: bool,
    pub controls_dirty: bool,
    pub snapshot: StudioSnapshot,
    pub draft_theme: ThemeFile,
    pub draft_layout: LayoutConfig,
    pub controls: ControlsState,
    pub export: ExportDraft,
    pub editing_colour: Option<String>,
    pub editing_name: bool,
    pub hex_buf: String,
    pub hex_err: Option<String>,
    pub name_err: Option<String>,
    pub contrast_failures: Vec<String>,
    pub row: usize,
    pub scroll: f32,
    pub scroll_max: f32,
    pub toml_scroll: f32,
    pub toml_scroll_max: f32,
    pub follow: bool,
    pub themes_dir_override: Option<PathBuf>,
    pub layout_file_override: Option<PathBuf>,
    pub keymap_file_override: Option<PathBuf>,
    pub pack_dir_override: Option<PathBuf>,
    pub(super) hex_replace: bool,
    pub(super) hits: Vec<(Rect, StudioHit)>,
    pub(super) toml_rect: Option<Rect>,
}

impl StudioPane {
    pub(super) fn choose(&mut self, row: usize, max_rows: usize) {
        self.row = if max_rows == 0 { 0 } else { row.min(max_rows - 1) };
        self.follow = true;
    }

    pub(super) fn fit_scroll(&mut self, tops: &[f32], heights: &[f32], total: f32, room: f32) {
        self.scroll_max = (total - room).max(0.0);
        if std::mem::take(&mut self.follow) {
            if self.row + 1 == tops.len() && tops.get(self.row).is_some_and(|&top| top >= self.scroll_max) {
                self.scroll = self.scroll_max;
            } else if let (Some(&top), Some(&h)) = (tops.get(self.row), heights.get(self.row)) {
                if top + h > self.scroll + room {
                    self.scroll = top + h - room;
                }
                if top < self.scroll {
                    self.scroll = top;
                }
            }
        }
        self.scroll = self.scroll.clamp(0.0, self.scroll_max);
    }

    pub fn wants_ime(&self) -> bool {
        self.editing_colour.is_some()
            || self.editing_name
            || self.controls.editing_filter
            || (self.show_export && self.export.editing.is_some())
    }
}

pub(super) fn snapshot_for(scene: &Scene) -> StudioSnapshot {
    StudioSnapshot {
        theme: scene.theme.clone(),
        theme_name: scene.settings.theme,
        palette: scene.palette,
        style: scene.settings.style,
        connectors: scene.settings.connectors,
        ui_size: scene.settings.ui_size,
        reading_size: scene.settings.reading_size,
        layout_cfg: scene.layout_cfg.clone(),
        actions: scene.actions.clone(),
    }
}

impl Scene {
    pub fn studio_open(&self) -> bool {
        self.studio.is_some()
    }

    pub fn studio_controls_active(&self) -> bool {
        self.studio
            .as_ref()
            .is_some_and(|p| p.tab == StudioTab::Controls && !p.show_export)
    }

    /// `Ctrl+Shift+D`: opens or closes Side Pane Studio.
    pub fn toggle_studio(&mut self) -> bool {
        if self.studio.is_some() {
            self.close_studio();
            return true;
        }
        self.open_studio()
    }

    /// Opens Studio in the side pane (closing Settings/Health/Player, saving any open
    /// note edit, and leaving an open Debrief/Guide/Chat cleanly underneath).
    pub fn open_studio(&mut self) -> bool {
        if self.modal_refuses_panes() || !self.end_edit() {
            return false;
        }
        self.close_properties_under_pane();
        self.close_settings();
        self.close_health();
        self.close_files();
        self.close_doc_panes();
        self.modal_close(super::Modal::RunLog);
        self.player_gives_way();
        self.keys_to_map();
        let draft_theme = draft_theme_for(self);
        let export = ExportDraft::for_theme(&draft_theme.name);
        let pane = StudioPane {
            tab: StudioTab::Theme,
            expanded: false,
            show_toml: false,
            show_export: false,
            dirty: false,
            theme_dirty: false,
            layout_dirty: false,
            controls_dirty: false,
            snapshot: snapshot_for(self),
            draft_theme,
            draft_layout: self.layout_cfg.clone(),
            controls: ControlsState::default(),
            export,
            editing_colour: None,
            editing_name: false,
            hex_buf: String::new(),
            hex_err: None,
            name_err: None,
            contrast_failures: themes::contrast(&self.theme),
            row: 0,
            scroll: 0.0,
            scroll_max: 0.0,
            toml_scroll: 0.0,
            toml_scroll_max: 0.0,
            follow: false,
            themes_dir_override: None,
            layout_file_override: None,
            keymap_file_override: None,
            pack_dir_override: None,
            hex_replace: false,
            hits: Vec::new(),
            toml_rect: None,
        };
        self.studio = Some(pane);
        self.ripples.clear();
        self.relayout();
        self.say("Opened Studio · Theme, Layout & Controls · Alt+P expands".into(), false);
        true
    }

    /// `Esc` or `Ctrl+Shift+D`: closes Studio and restores the underlying pane/layout.
    pub fn close_studio(&mut self) {
        if self.studio.take().is_some() {
            self.notes = None;
            self.relayout();
        }
    }

    /// Re-syncs an open Studio pane when an external theme/style change (`Ctrl+Shift+T`,
    /// `Ctrl+Shift+S`, or `poll_themes`) replaces `self.theme` via `apply_style()`.
    pub(in crate::scene) fn studio_sync_from_theme(&mut self) {
        if self.studio.is_none() {
            return;
        }
        let draft = draft_theme_for(self);
        let failures = themes::contrast(&self.theme);
        let max_row = self.studio_row_count().saturating_sub(1);
        if let Some(p) = self.studio.as_mut() {
            p.draft_theme = draft;
            p.contrast_failures = failures;
            p.editing_colour = None;
            p.editing_name = false;
            p.hex_err = None;
            p.name_err = None;
            p.hex_replace = false;
            p.theme_dirty = false;
            p.dirty = p.layout_dirty || p.controls_dirty;
            p.row = p.row.min(max_row);
        }
    }

    pub fn studio_set_tab(&mut self, tab: StudioTab) {
        if let Some(p) = self.studio.as_mut() {
            if p.tab != tab || p.show_export {
                p.tab = tab;
                p.show_export = false;
                p.row = 0;
                p.scroll = 0.0;
                p.toml_scroll = 0.0;
                p.follow = false;
                p.editing_colour = None;
                p.editing_name = false;
                p.controls.editing_filter = false;
                p.controls.recording_action = None;
                p.export.editing = None;
                p.hex_err = None;
            }
        }
    }

    pub fn studio_toggle_toml(&mut self) {
        if let Some(p) = self.studio.as_mut() {
            p.show_toml = !p.show_toml;
            if p.show_toml {
                p.scroll = 0.0;
            }
        }
    }

    pub fn studio_focus_colour(&mut self, role: &str) {
        let cur = format_hex(role_rgb(&self.theme, role));
        if let Some(p) = self.studio.as_mut() {
            p.editing_colour = Some(role.to_string());
            p.editing_name = false;
            p.controls.editing_filter = false;
            p.controls.recording_action = None;
            p.export.editing = None;
            p.hex_buf = cur;
            p.hex_err = None;
            p.hex_replace = true;
            if let Some(idx) = COLOUR_ROLES.iter().position(|r| *r == role) {
                p.row = 2 + idx;
                p.follow = true;
            }
        }
    }

    pub fn studio_focus_name(&mut self) {
        if let Some(p) = self.studio.as_mut() {
            p.editing_colour = None;
            p.editing_name = true;
            p.controls.editing_filter = false;
            p.controls.recording_action = None;
            p.export.editing = None;
            p.hex_err = None;
            p.name_err = None;
            p.row = 1;
            p.follow = true;
        }
    }

    pub fn studio_wants_ime(&self) -> bool {
        self.studio.as_ref().is_some_and(StudioPane::wants_ime)
    }

    pub(super) fn studio_row_count(&self) -> usize {
        let Some(p) = self.studio.as_ref() else { return 0 };
        if p.show_export {
            return self.export_row_count();
        }
        match p.tab {
            StudioTab::Theme => if self.theme.look == Style::SiliconRig { 16 } else { 14 },
            StudioTab::Layout => 10,
            StudioTab::Controls => self.controls_row_count(),
        }
    }

    pub(super) fn studio_click(&mut self, x: f32, y: f32, _now: Instant) -> bool {
        let expanded = self.studio_is_expanded();
        let rect = self.studio_rect();
        if !rect.contains(x, y) {
            if expanded {
                self.studio_set_expanded(false);
                return true;
            }
            return false;
        }
        let hit = self
            .studio
            .as_ref()
            .and_then(|p| p.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|(_, h)| h.clone()));
        match hit {
            Some(h) => self.studio_apply_hit(h),
            None => {
                if let Some(p) = self.studio.as_mut() {
                    p.editing_colour = None;
                    p.editing_name = false;
                    p.controls.editing_filter = false;
                    p.controls.recording_action = None;
                    p.export.editing = None;
                    p.hex_err = None;
                    p.hex_replace = false;
                }
            }
        }
        true
    }

    pub(super) fn studio_pointing(&self, x: f32, y: f32) -> Option<bool> {
        if self.studio_is_expanded() {
            if !self.studio_scrim_covers(x, y) {
                return None;
            }
            return Some(self.studio.as_ref().is_some_and(|p| p.hits.iter().any(|(r, _)| r.contains(x, y))));
        }
        if !self.layout.notes.contains(x, y) {
            return None;
        }
        Some(self.studio.as_ref().is_some_and(|p| p.hits.iter().any(|(r, _)| r.contains(x, y))))
    }

    pub(super) fn studio_scroll(&mut self, by: f32) {
        if let Some(p) = self.studio.as_mut() {
            p.scroll = (p.scroll + by).clamp(0.0, p.scroll_max);
            p.follow = false;
        }
    }

    pub(super) fn studio_wheel_at(&mut self, x: f32, y: f32, lines: f32) {
        let over_toml = self
            .studio
            .as_ref()
            .and_then(|p| p.toml_rect)
            .is_some_and(|r| r.contains(x, y));
        if over_toml {
            if let Some(p) = self.studio.as_mut() {
                p.toml_scroll = (p.toml_scroll + lines * WHEEL_STEP).clamp(0.0, p.toml_scroll_max);
            }
            return;
        }
        self.studio_scroll(lines * WHEEL_STEP);
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod controls_tests;
