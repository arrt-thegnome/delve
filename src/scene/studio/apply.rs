//! Studio live Theme, Layout & Controls mutation, snapshot Reset (`Alt+R`),
//! and atomic Save (`Ctrl+S`).

use delve::layout::{LayoutConfig, MAX_SIDE_PANE_WIDTH, MIN_SIDE_PANE_WIDTH};

use super::{draft_theme_for, format_hex, snapshot_for, ExportField, StudioHit};
use crate::scene::Scene;
use crate::settings::{ConnectorsSetting, SIZES};
use crate::themes;

const STUDIO_BUS_FOLD_MIN: usize = 4;
const STUDIO_BUS_FOLD_MAX: usize = 24;

impl Scene {
    /// Sets one colour role in the live theme and the draft file, and
    /// measures the theme again. (The draft holds `text_selected` from the
    /// start, `draft_theme_for`, so the saved file loads as drawn.)
    pub(super) fn studio_set_colour(&mut self, role: &str, rgb: crate::theme::Rgb) {
        let Some(p) = self.studio.as_mut() else { return };
        p.draft_theme.colours.insert(role.to_string(), rgb);
        if let Some(slot) = self.theme.role_mut(role) {
            *slot = rgb;
            self.theme = self.theme.clone().finish();
        }
        let failures = themes::contrast(&self.theme);
        if let Some(p) = self.studio.as_mut() {
            p.contrast_failures = failures;
        }
    }

    pub(super) fn invalidate_theme_preview(&mut self) {
        self.notes = None;
        self.preview.cache = None;
        self.fill = None;
    }

    pub(super) fn studio_apply_hit(&mut self, hit: StudioHit) {
        match hit {
            StudioHit::Tab(tab) => self.studio_set_tab(tab),
            StudioHit::ToggleExpanded => self.studio_toggle_expanded(),
            StudioHit::ToggleToml => self.studio_toggle_toml(),
            StudioHit::ToggleExport => self.studio_toggle_export(),
            StudioHit::Reset => self.studio_reset(),
            StudioHit::Save => {
                let _ = self.studio_save();
            }
            StudioHit::Preset(name) => self.studio_pick_preset(&name),
            StudioHit::FocusName => self.studio_focus_name(),
            StudioHit::FocusColour(role) => self.studio_focus_colour(role),
            StudioHit::PickSwatch(role, rgb) => {
                self.studio_set_colour(role, rgb);
                if let Some(p) = self.studio.as_mut() {
                    if p.editing_colour.as_deref() == Some(role) {
                        p.hex_buf = format_hex(rgb);
                        p.hex_err = None;
                        p.hex_replace = true;
                    }
                    p.dirty = true;
                    p.theme_dirty = true;
                }
                self.invalidate_theme_preview();
            }
            StudioHit::Connectors(c) => {
                self.theme.shape.connectors = c;
                self.settings.connectors = ConnectorsSetting::Theme;
                if let Some(p) = self.studio.as_mut() {
                    p.draft_theme.shape.connectors = Some(c);
                    p.dirty = true;
                    p.theme_dirty = true;
                }
                self.invalidate_theme_preview();
            }
            StudioHit::ConnectorWidth(by) => {
                let clamped = (((self.theme.shape.connector_width + by as f32 * 0.25) * 4.0).round() / 4.0).clamp(0.75, 4.0);
                self.theme.shape.connector_width = clamped;
                if let Some(p) = self.studio.as_mut() {
                    p.draft_theme.shape.connector_width = Some(clamped);
                    p.dirty = true;
                    p.theme_dirty = true;
                }
                self.invalidate_theme_preview();
            }
            StudioHit::CornerRadius(by) => {
                let clamped = (self.theme.shape.corner_radius + by as f32 * 2.0).round().clamp(0.0, 16.0);
                self.theme.shape.corner_radius = clamped;
                if let Some(p) = self.studio.as_mut() {
                    p.draft_theme.shape.corner_radius = Some(clamped);
                    p.dirty = true;
                    p.theme_dirty = true;
                }
                self.invalidate_theme_preview();
            }
            StudioHit::DotGrid(on) => {
                self.theme.shape.dot_grid = on;
                if let Some(p) = self.studio.as_mut() {
                    p.draft_theme.shape.dot_grid = Some(on);
                    p.dirty = true;
                    p.theme_dirty = true;
                }
                self.invalidate_theme_preview();
            }
            StudioHit::Effect(name, by) => {
                if let Some(slot) = self.theme.rig.fx.get_mut(name) {
                    *slot = (((*slot + by as f32 * 0.1) * 10.0).round() / 10.0).clamp(0.0, 1.0);
                    let val = *slot;
                    if let Some(p) = self.studio.as_mut() {
                        p.draft_theme.effects.insert(name.to_string(), val);
                        p.dirty = true;
                        p.theme_dirty = true;
                    }
                    self.invalidate_theme_preview();
                }
            }
            StudioHit::SidePlacement(v) => self.mutate_layout(|l| l.side_placement = v),
            StudioHit::SideWidth(by) => self.mutate_layout(|l| {
                l.side_pane_width = (l.side_pane_width as i32 + by * 20).clamp(i32::from(MIN_SIDE_PANE_WIDTH), i32::from(MAX_SIDE_PANE_WIDTH)) as u16;
            }),
            StudioHit::ShowKeyBar(on) => self.mutate_layout(|l| l.show_key_bar = on),
            StudioHit::ShowTopBar(on) => self.mutate_layout(|l| l.show_top_bar = on),
            StudioHit::BoardMode(v) => self.mutate_layout(|l| l.board_mode = v),
            StudioHit::CardDensity(v) => self.mutate_layout(|l| l.card_density = v),
            StudioHit::BusFold(by) => self.mutate_layout(|l| {
                l.bus_fold_threshold = (l.bus_fold_threshold as i32 + by).clamp(STUDIO_BUS_FOLD_MIN as i32, STUDIO_BUS_FOLD_MAX as i32) as usize;
            }),
            StudioHit::UiSize(by) => {
                let at = SIZES.iter().position(|&v| v == self.settings.ui_size).unwrap_or(2);
                self.settings.ui_size = SIZES[(at as i32 + by).clamp(0, SIZES.len() as i32 - 1) as usize];
                if let Some(p) = self.studio.as_mut() {
                    p.dirty = true;
                    p.layout_dirty = true;
                    p.follow = true;
                }
                self.forget_drawn();
                self.relayout();
            }
            StudioHit::ReadingSize(by) => {
                let at = SIZES.iter().position(|&v| v == self.settings.reading_size).unwrap_or(2);
                self.settings.reading_size = SIZES[(at as i32 + by).clamp(0, SIZES.len() as i32 - 1) as usize];
                if let Some(p) = self.studio.as_mut() {
                    p.dirty = true;
                    p.layout_dirty = true;
                    p.follow = true;
                }
                self.forget_drawn();
            }
            StudioHit::ReducedMotion(v) => self.mutate_layout(|l| l.reduced_motion = v),
            StudioHit::FocusFilter => self.studio_focus_filter(),
            StudioHit::ClearFilter => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.filter_buf.clear();
                    p.row = 0;
                    p.scroll = 0.0;
                }
            }
            StudioHit::FilterScope(scope) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.scope_filter = scope;
                    p.row = 0;
                    p.scroll = 0.0;
                }
            }
            StudioHit::RecordKey(id) => self.studio_start_record(id),
            StudioHit::CancelRecord => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.recording_action = None;
                    p.controls.err = None;
                }
            }
            StudioHit::UnbindAction(id) => self.studio_unbind_action(&id),
            StudioHit::SwapConflict(k, d) => self.studio_swap_conflict(&k, &d),
            StudioHit::DismissConflict(k, d) => self.studio_dismiss_conflict(&k, &d),
            StudioHit::BarToggleHidden => self.studio_bar_toggle_hidden(),
            StudioHit::BarBank(bank) => {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.selected_bank = bank;
                }
            }
            StudioHit::BarMove(bank, idx, delta) => self.studio_bar_move(bank, idx, delta),
            StudioHit::BarToggleHide(id) => self.studio_bar_toggle_hide(&id),
            StudioHit::ResetDefaults => self.studio_reset_defaults(),
            StudioHit::FocusExportSlug => self.studio_focus_export(ExportField::Slug),
            StudioHit::FocusExportName => self.studio_focus_export(ExportField::Name),
            StudioHit::FocusExportDesc => self.studio_focus_export(ExportField::Desc),
            StudioHit::ExportInclude(part) => self.studio_toggle_export_include(part),
            StudioHit::ConfirmExport => {
                let _ = self.studio_export_pack();
            }
        }
    }

    fn studio_pick_preset(&mut self, name: &str) {
        let Some(Ok(theme)) = self.themes.get(name).map(|e| e.theme.clone()) else { return };
        self.settings.theme = themes::intern(name);
        self.settings.style = self.settings.style.with_theme_of(theme.look);
        self.settings.connectors = ConnectorsSetting::Theme;
        self.palette = theme.palette;
        self.theme = theme;
        let fonts = self.theme.fonts;
        if self.look_shown != Some(self.theme.look) || self.fonts_shown != Some(fonts) {
            self.look_shown = Some(self.theme.look);
            self.fonts_shown = Some(fonts);
            self.text.set_faces(&fonts);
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
            p.row = p.row.min(max_row);
            p.dirty = true;
            p.theme_dirty = true;
        }
        self.forget_drawn();
        self.relayout();
    }

    fn mutate_layout(&mut self, f: impl FnOnce(&mut LayoutConfig)) {
        let mut cfg = self.layout_cfg.clone();
        f(&mut cfg);
        if let Some(p) = self.studio.as_mut() {
            p.draft_layout = cfg.clone();
            p.dirty = true;
            p.layout_dirty = true;
        }
        self.apply_layout_cfg(cfg);
    }

    /// `Alt+R`: restores the exact pre-open `StudioSnapshot` (`theme`, `layout_cfg`, `settings`, `actions`).
    pub fn studio_reset(&mut self) {
        let Some(snap) = self.studio.as_ref().map(|p| p.snapshot.clone()) else { return };
        self.theme = snap.theme.clone();
        self.palette = snap.palette;
        self.settings.theme = snap.theme_name;
        self.settings.style = snap.style;
        self.settings.connectors = snap.connectors;
        self.settings.ui_size = snap.ui_size;
        self.settings.reading_size = snap.reading_size;
        self.actions = snap.actions.clone();
        self.look_shown = Some(self.theme.look);
        self.fonts_shown = Some(self.theme.fonts);
        self.text.set_faces(&self.theme.fonts);
        self.apply_layout_cfg(snap.layout_cfg.clone());
        self.forget_drawn();
        let draft = draft_theme_for(self);
        let failures = themes::contrast(&self.theme);
        let max_row = self.studio_row_count().saturating_sub(1);
        if let Some(p) = self.studio.as_mut() {
            p.draft_theme = draft;
            p.draft_layout = snap.layout_cfg;
            p.contrast_failures = failures;
            p.row = p.row.min(max_row);
            p.dirty = false;
            p.theme_dirty = false;
            p.layout_dirty = false;
            p.controls_dirty = false;
            p.controls.recording_action = None;
            p.controls.err = None;
            p.editing_colour = None;
            p.editing_name = false;
            p.hex_err = None;
            p.name_err = None;
            p.hex_replace = false;
        }
        self.say("Studio edits reset".into(), false);
    }

    /// `Ctrl+S` or Save button: writes `<custom>.toml`, `layout.toml`, and/or
    /// `keymap.toml` atomically, reloads `self.themes`, and updates `Just changed`.
    pub fn studio_save(&mut self) -> Result<(), String> {
        let Some((theme_dirty, layout_dirty, controls_dirty, draft_theme, draft_layout, themes_dir, layout_path, keymap_path)) =
            self.studio.as_ref().map(|p| {
                (
                    p.theme_dirty,
                    p.layout_dirty,
                    p.controls_dirty,
                    p.draft_theme.clone(),
                    p.draft_layout.clone(),
                    p.themes_dir_override.clone().unwrap_or_else(themes::user_dir),
                    p.layout_file_override.clone().unwrap_or_else(delve::config::layout_file),
                    p.keymap_file_override.clone().unwrap_or_else(delve::config::keymap_file),
                )
            })
        else {
            return Ok(());
        };
        if !theme_dirty && !layout_dirty && !controls_dirty {
            self.say("Studio: nothing to save".into(), false);
            return Ok(());
        }
        let mut saved_parts = Vec::new();
        let mut persist_problems = Vec::new();
        if theme_dirty {
            if let Err(err) = themes::save_theme_file(&themes_dir, &draft_theme) {
                if let Some(p) = self.studio.as_mut() {
                    p.name_err = Some(err.clone());
                }
                self.say(format!("Studio save failed: {err}"), true);
                return Err(err);
            }
            self.themes = themes::Registry::with_dir(&themes_dir);
            let saved_name = draft_theme.name.clone();
            let reloaded = match self.themes.get(&saved_name).map(|e| e.theme.clone()) {
                Some(Ok(reloaded)) => reloaded,
                Some(Err(why)) => {
                    let msg = format!("saved {saved_name}.toml, but can't draw it: {why}");
                    if let Some(p) = self.studio.as_mut() {
                        p.name_err = Some(msg.clone());
                    }
                    self.say(format!("Studio save failed: {msg}"), true);
                    return Err(msg);
                }
                None => {
                    let msg = format!("saved {saved_name}.toml, but reload couldn't find it");
                    if let Some(p) = self.studio.as_mut() {
                        p.name_err = Some(msg.clone());
                    }
                    self.say(format!("Studio save failed: {msg}"), true);
                    return Err(msg);
                }
            };
            self.settings.theme = themes::intern(&saved_name);
            self.settings.style = self.settings.style.with_theme_of(reloaded.look);
            self.settings.connectors = ConnectorsSetting::Theme;
            let palette_changed = reloaded.palette != self.palette || self.studio.as_ref().is_some_and(|p| reloaded.palette != p.snapshot.palette);
            self.palette = reloaded.palette;
            self.theme = reloaded;
            if palette_changed {
                #[cfg(test)]
                let palette_file = self.settings_file.with_file_name("palette");
                #[cfg(not(test))]
                let palette_file = crate::theme::state_file();
                if let Err(err) = crate::theme::write_palette(&palette_file, self.palette) {
                    persist_problems.push(err);
                }
            }
            saved_parts.push(format!("{saved_name}.toml"));
        }
        if layout_dirty {
            if let Err(err) = draft_layout.save_to(&layout_path) {
                self.say(format!("Studio save failed: {err}"), true);
                return Err(err);
            }
            saved_parts.push("layout.toml".into());
        }
        if controls_dirty {
            if let Err(err) = self.actions.save_to(&keymap_path) {
                if let Some(p) = self.studio.as_mut() {
                    p.controls.err = Some(err.clone());
                }
                self.say(format!("Studio save failed: {err}"), true);
                return Err(err);
            }
            saved_parts.push("keymap.toml".into());
        }
        if theme_dirty || layout_dirty {
            if let Err(err) = self.save_settings() {
                persist_problems.push(err);
            }
        }
        if !persist_problems.is_empty() {
            let msg = format!("Studio saved {}, but {}", saved_parts.join(" + "), persist_problems.join("; "));
            self.say(msg.clone(), true);
            return Err(msg);
        }
        let snap = snapshot_for(self);
        let failures = themes::contrast(&self.theme);
        if let Some(p) = self.studio.as_mut() {
            p.snapshot = snap;
            p.contrast_failures = failures;
            p.dirty = false;
            p.theme_dirty = false;
            p.layout_dirty = false;
            p.controls_dirty = false;
            p.controls.err = None;
            p.name_err = None;
            p.hex_err = None;
            p.editing_colour = None;
            p.editing_name = false;
        }
        self.say(format!("Studio saved {}", saved_parts.join(" + ")), false);
        Ok(())
    }
}
