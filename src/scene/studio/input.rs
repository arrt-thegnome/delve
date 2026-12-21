//! Studio keyboard and IME input routing (`studio_key`, `studio_ime`).

use delve::layout::{BoardMode, CardDensity, SidePlacement};
use winit::keyboard::{Key, NamedKey};

use super::{
    has_invalid_hex_chars, parse_hex_rgb, quick_swatches, role_rgb, ExportField, StudioHit,
    StudioTab, COLOUR_ROLES,
};
use crate::looks::{Connectors, Style};
use crate::scene::side_pane::PanePress;
use crate::scene::Scene;
use crate::themes;

const PAGE_STEP: f32 = 200.0;

impl Scene {
    /// Routes `Ime::Commit` into Studio's focused hex, theme-name, Controls
    /// filter, or Export Pack text input.
    pub fn studio_ime(&mut self, text: &str, add: fn(&mut String, &str)) -> bool {
        let Some(p) = self.studio.as_mut() else { return false };
        if p.editing_colour.is_some() {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return true;
            }
            if p.hex_replace || (trimmed.starts_with('#') && trimmed.len() >= 7) {
                p.hex_buf.clear();
                p.hex_replace = false;
            }
            add(&mut p.hex_buf, trimmed);
            self.apply_hex_buffer(false);
            return true;
        }
        if p.editing_name {
            let clean: String = text.trim().chars().filter(|c| !c.is_control()).collect();
            if !clean.is_empty() {
                add(&mut p.draft_theme.name, &clean);
                p.draft_theme.name = p.draft_theme.name.replace(' ', "-").to_ascii_lowercase();
                p.name_err = None;
                p.dirty = true;
                p.theme_dirty = true;
            }
            return true;
        }
        if p.controls.editing_filter {
            let clean: String = text.chars().filter(|c| !c.is_control()).collect();
            if !clean.is_empty() {
                add(&mut p.controls.filter_buf, &clean);
                p.row = 0;
                p.scroll = 0.0;
                p.follow = false;
            }
            return true;
        }
        if p.show_export && p.export.editing.is_some() {
            let clean: String = text.chars().filter(|c| !c.is_control()).collect();
            if !clean.is_empty() {
                if let Some(buf) = p.export.active_buf_mut() {
                    add(buf, &clean);
                }
                p.export.err = None;
            }
            return true;
        }
        false
    }

    pub(super) fn apply_hex_buffer(&mut self, commit: bool) {
        let Some((role, buf)) = self.studio.as_ref().and_then(|p| {
            p.editing_colour.clone().map(|r| (r, p.hex_buf.trim().to_string()))
        }) else {
            return;
        };
        if let Some(rgb) = parse_hex_rgb(&buf) {
            self.studio_set_colour(&role, rgb);
            if let Some(p) = self.studio.as_mut() {
                p.hex_err = None;
                p.dirty = true;
                p.theme_dirty = true;
                if commit {
                    p.editing_colour = None;
                    p.hex_replace = false;
                }
            }
            self.invalidate_theme_preview();
        } else if commit || has_invalid_hex_chars(&buf) {
            if let Some(p) = self.studio.as_mut() {
                p.hex_err = Some("Invalid hex: use #rrggbb".into());
            }
        } else if let Some(p) = self.studio.as_mut() {
            p.hex_err = None;
        }
    }

    /// `KeyAt::OverBoxes`: intercepts every key while Studio is open so nothing leaks
    /// to underlying Debrief/Notes/Map handlers.
    pub fn studio_key(&mut self, press: &PanePress) {
        let PanePress { key, text, ctrl, shift, alt, paste, add, .. } = *press;
        if self.studio_record_key(key, ctrl, shift, alt) {
            return;
        }
        if alt && !ctrl {
            if let Key::Character(c) = key {
                match c.as_str() {
                    "1" => return self.studio_set_tab(StudioTab::Theme),
                    "2" => return self.studio_set_tab(StudioTab::Layout),
                    "3" => return self.studio_set_tab(StudioTab::Controls),
                    "p" | "P" => return self.studio_toggle_expanded(),
                    "e" | "E" => return self.studio_toggle_export(),
                    "t" | "T" => return self.studio_toggle_toml(),
                    "r" | "R" => return self.studio_reset(),
                    _ => {}
                }
            }
        }
        if ctrl && !alt && !shift {
            if let Key::Character(c) = key {
                if c.eq_ignore_ascii_case("s") {
                    let _ = self.studio_save();
                    return;
                }
            }
        }
        if self.studio_wants_ime() {
            self.studio_text_key(key, text, ctrl, alt, paste, add);
            return;
        }
        let max_rows = self.studio_row_count();
        match key {
            Key::Named(NamedKey::Escape) => {
                if self.studio.as_ref().is_some_and(|p| p.show_export) {
                    self.studio_toggle_export();
                } else {
                    self.close_studio();
                }
            }
            Key::Named(NamedKey::ArrowUp) => {
                if let Some(p) = self.studio.as_mut() {
                    p.choose(p.row.saturating_sub(1), max_rows);
                }
            }
            Key::Named(NamedKey::ArrowDown) => {
                if let Some(p) = self.studio.as_mut() {
                    p.choose(p.row + 1, max_rows);
                }
            }
            Key::Named(NamedKey::PageUp) => self.studio_scroll(-PAGE_STEP),
            Key::Named(NamedKey::PageDown) => self.studio_scroll(PAGE_STEP),
            Key::Named(NamedKey::ArrowLeft) => self.studio_step_row(-1),
            Key::Named(NamedKey::ArrowRight) => self.studio_step_row(1),
            Key::Named(NamedKey::Enter) => self.studio_activate_row(),
            _ => {}
        }
    }

    fn studio_text_key(
        &mut self,
        key: &Key,
        text: Option<&str>,
        ctrl: bool,
        alt: bool,
        paste: &dyn Fn() -> Option<String>,
        add: fn(&mut String, &str),
    ) {
        let Some((ed_col, ed_name, ed_filter, ed_export)) = self.studio.as_ref().map(|p| {
            (
                p.editing_colour.is_some(),
                p.editing_name,
                p.controls.editing_filter,
                p.show_export && p.export.editing.is_some(),
            )
        }) else {
            return;
        };
        match key {
            Key::Named(NamedKey::Escape) => {
                if let Some(p) = self.studio.as_mut() {
                    p.editing_colour = None;
                    p.editing_name = false;
                    p.controls.editing_filter = false;
                    p.export.editing = None;
                    p.hex_err = None;
                    p.name_err = None;
                    p.hex_replace = false;
                }
            }
            Key::Named(NamedKey::Enter) => {
                if ed_col {
                    self.apply_hex_buffer(true);
                } else if ed_name {
                    if let Some(p) = self.studio.as_mut() {
                        if !themes::valid_theme_name(&p.draft_theme.name) {
                            p.name_err = Some("Use lowercase letters, digits, dashes".into());
                        } else if themes::is_built_in_name(&p.draft_theme.name) {
                            p.name_err = Some("Built-in themes can't be overwritten".into());
                        } else {
                            p.name_err = None;
                            p.editing_name = false;
                        }
                    }
                } else if ed_filter {
                    if let Some(p) = self.studio.as_mut() {
                        p.controls.editing_filter = false;
                    }
                } else if ed_export {
                    if let Some(p) = self.studio.as_mut() {
                        p.export.editing = None;
                    }
                }
            }
            Key::Named(NamedKey::Backspace) => {
                if ed_col {
                    if let Some(p) = self.studio.as_mut() {
                        p.hex_replace = false;
                        p.hex_buf.pop();
                    }
                    self.apply_hex_buffer(false);
                } else if ed_name {
                    if let Some(p) = self.studio.as_mut() {
                        p.draft_theme.name.pop();
                        p.name_err = None;
                        p.dirty = true;
                        p.theme_dirty = true;
                    }
                } else if ed_filter {
                    if let Some(p) = self.studio.as_mut() {
                        p.controls.filter_buf.pop();
                        p.row = 0;
                        p.scroll = 0.0;
                    }
                } else if ed_export {
                    if let Some(p) = self.studio.as_mut() {
                        if let Some(buf) = p.export.active_buf_mut() {
                            buf.pop();
                        }
                        p.export.err = None;
                    }
                }
            }
            Key::Character(c) if ctrl && !alt && c.eq_ignore_ascii_case("v") => {
                if let Some(clip) = paste() {
                    self.studio_ime(&clip, add);
                }
            }
            _ if !ctrl && !alt => {
                if let Some(s) = text.filter(|s| !s.is_empty() && !s.chars().all(char::is_control)) {
                    self.studio_ime(s, add);
                } else if let Key::Character(c) = key {
                    if !c.is_empty() && !c.chars().all(char::is_control) {
                        self.studio_ime(c.as_str(), add);
                    }
                }
            }
            _ => {}
        }
    }

    fn studio_activate_row(&mut self) {
        let Some((tab, row, show_export)) = self.studio.as_ref().map(|p| (p.tab, p.row, p.show_export)) else {
            return;
        };
        if show_export {
            match row {
                0 => self.studio_focus_export(ExportField::Slug),
                1 => self.studio_focus_export(ExportField::Name),
                2 => self.studio_focus_export(ExportField::Desc),
                4 => {
                    let _ = self.studio_export_pack();
                }
                _ => {}
            }
            return;
        }
        match (tab, row) {
            (StudioTab::Theme, 1) => self.studio_focus_name(),
            (StudioTab::Theme, 2..=9) => self.studio_focus_colour(COLOUR_ROLES[row - 2]),
            (StudioTab::Theme | StudioTab::Layout, _) => self.studio_step_row(1),
            (StudioTab::Controls, 0) => self.studio_focus_filter(),
            (StudioTab::Controls, r) => {
                let ids = self.controls_filtered_ids();
                if r >= 1 && r <= ids.len() {
                    self.studio_start_record(ids[r - 1].clone());
                } else if r + 1 == self.controls_row_count() {
                    self.studio_reset_defaults();
                }
            }
        }
    }

    fn studio_step_row(&mut self, by: i32) {
        let Some((tab, row, show_export)) = self.studio.as_ref().map(|p| (p.tab, p.row, p.show_export)) else {
            return;
        };
        if show_export {
            return;
        }
        match tab {
            StudioTab::Theme => match row {
                0 => {
                    let names: Vec<String> = self.themes.drawable().into_iter().map(str::to_string).collect();
                    if !names.is_empty() {
                        let cur = names.iter().position(|n| n == self.theme.name).unwrap_or(0);
                        let next = (cur as i32 + by).rem_euclid(names.len() as i32) as usize;
                        self.studio_apply_hit(StudioHit::Preset(names[next].clone()));
                    }
                }
                2..=9 => {
                    let role = COLOUR_ROLES[row - 2];
                    let swatches = quick_swatches(&self.themes, role);
                    if !swatches.is_empty() {
                        let at = swatches.iter().position(|c| *c == role_rgb(&self.theme, role)).unwrap_or(0);
                        let next = (at as i32 + by).rem_euclid(swatches.len() as i32) as usize;
                        self.studio_apply_hit(StudioHit::PickSwatch(role, swatches[next]));
                    }
                }
                10 => {
                    let next = match self.theme.shape.connectors {
                        Connectors::Curved => Connectors::Orthogonal,
                        Connectors::Orthogonal => Connectors::Curved,
                    };
                    self.studio_apply_hit(StudioHit::Connectors(next));
                }
                11 => self.studio_apply_hit(StudioHit::ConnectorWidth(by)),
                12 => self.studio_apply_hit(StudioHit::CornerRadius(by)),
                13 => self.studio_apply_hit(StudioHit::DotGrid(!self.theme.shape.dot_grid)),
                14 if self.theme.look == Style::SiliconRig => self.studio_apply_hit(StudioHit::Effect("screen_bloom", by)),
                15 if self.theme.look == Style::SiliconRig => self.studio_apply_hit(StudioHit::Effect("window_glow", by)),
                _ => {}
            },
            StudioTab::Layout => match row {
                0 => {
                    const ALL: [SidePlacement; 4] = [SidePlacement::Right, SidePlacement::Left, SidePlacement::Window, SidePlacement::Hidden];
                    let cur = ALL.iter().position(|v| *v == self.layout_cfg.side_placement).unwrap_or(0);
                    self.studio_apply_hit(StudioHit::SidePlacement(ALL[(cur as i32 + by).rem_euclid(4) as usize]));
                }
                1 => self.studio_apply_hit(StudioHit::SideWidth(by)),
                2 => self.studio_apply_hit(StudioHit::ShowKeyBar(!self.layout_cfg.show_key_bar)),
                3 => self.studio_apply_hit(StudioHit::ShowTopBar(!self.layout_cfg.show_top_bar)),
                4 => {
                    const ALL: [BoardMode; 3] = [BoardMode::Docked, BoardMode::Folded, BoardMode::Hidden];
                    let cur = ALL.iter().position(|v| *v == self.layout_cfg.board_mode).unwrap_or(0);
                    self.studio_apply_hit(StudioHit::BoardMode(ALL[(cur as i32 + by).rem_euclid(3) as usize]));
                }
                5 => {
                    const ALL: [CardDensity; 3] = [CardDensity::Compact, CardDensity::Normal, CardDensity::Roomy];
                    let cur = ALL.iter().position(|v| *v == self.layout_cfg.card_density).unwrap_or(1);
                    self.studio_apply_hit(StudioHit::CardDensity(ALL[(cur as i32 + by).rem_euclid(3) as usize]));
                }
                6 => self.studio_apply_hit(StudioHit::BusFold(by)),
                7 => self.studio_apply_hit(StudioHit::UiSize(by)),
                8 => self.studio_apply_hit(StudioHit::ReadingSize(by)),
                9 => {
                    const ALL: [Option<bool>; 3] = [None, Some(true), Some(false)];
                    let cur = ALL.iter().position(|v| *v == self.layout_cfg.reduced_motion).unwrap_or(0);
                    self.studio_apply_hit(StudioHit::ReducedMotion(ALL[(cur as i32 + by).rem_euclid(3) as usize]));
                }
                _ => {}
            },
            StudioTab::Controls => {}
        }
    }
}
