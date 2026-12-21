//! Export Starter Station Pack (`Alt+E`): declarative zero-Rust `plugin.toml`
//! pack exporter bundling `theme.toml` + `layout.toml` + `keymap.toml` via
//! `delve::studio_pack::export_pack`.

use std::fmt::Write as _;

use delve::plugin;
use delve::studio_pack::{
    export_pack, render_pack_manifest, PackExportResult, PackExportSpec, BUILT_IN_THEME_NAMES,
};

use super::draw::{
    DrawCtx, CHIP_GAP, CHIP_H, CHIP_PAD, LOOK_BTN, LOOK_HINT, LOOK_NAME, LOOK_SECTION, LOOK_TOML,
    LOOK_VALUE, ROW_GAP,
};
use super::StudioHit;
use crate::gpu::Gpu;
use crate::plex::Rect;
use crate::scene::Scene;

/// Which Export Pack text input currently holds IME focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportField {
    Slug,
    Name,
    Desc,
}

/// Live draft state for the Export Starter Station Pack panel (`Alt+E`).
#[derive(Debug, Clone)]
pub struct ExportDraft {
    pub slug: String,
    pub name: String,
    pub description: String,
    pub include_theme: bool,
    pub include_layout: bool,
    pub include_keymap: bool,
    pub editing: Option<ExportField>,
    pub err: Option<String>,
    pub last_written: Option<String>,
}

impl ExportDraft {
    pub fn for_theme(theme_name: &str) -> Self {
        let candidate: String = theme_name
            .trim()
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' })
            .collect();
        let slug = if candidate.is_empty()
            || !plugin::valid_id(&candidate)
            || BUILT_IN_THEME_NAMES.contains(&candidate.as_str())
        {
            "my-station".to_string()
        } else {
            candidate
        };
        Self {
            slug,
            name: "My Starter Station".to_string(),
            description: "Declarative theme, layout, and keymap pack".to_string(),
            include_theme: true,
            include_layout: true,
            include_keymap: true,
            editing: None,
            err: None,
            last_written: None,
        }
    }

    pub fn preview_manifest(&self) -> String {
        let mut out = render_pack_manifest(self.slug.trim(), self.name.trim(), self.description.trim());
        let mut parts = Vec::new();
        if self.include_theme { parts.push("theme.toml"); }
        if self.include_layout { parts.push("layout.toml"); }
        if self.include_keymap { parts.push("keymap.toml"); }
        let _ = writeln!(out, "# bundles: {}", if parts.is_empty() { "plugin.toml only".into() } else { parts.join(", ") });
        let _ = writeln!(out, "# zero executable hooks; LOCAL & Ctrl+R preserved");
        out
    }

    pub fn active_buf_mut(&mut self) -> Option<&mut String> {
        match self.editing? {
            ExportField::Slug => Some(&mut self.slug),
            ExportField::Name => Some(&mut self.name),
            ExportField::Desc => Some(&mut self.description),
        }
    }
}

impl Scene {
    /// `Alt+E` / Export header button: toggles the Export Starter Station Pack panel.
    pub fn studio_toggle_export(&mut self) {
        if let Some(p) = self.studio.as_mut() {
            p.show_export = !p.show_export;
            p.editing_colour = None;
            p.editing_name = false;
            p.controls.editing_filter = false;
            p.controls.recording_action = None;
            p.export.editing = None;
            p.row = 0;
            p.scroll = 0.0;
            p.toml_scroll = 0.0;
            p.follow = false;
        }
    }

    pub(super) fn studio_focus_export(&mut self, field: ExportField) {
        if let Some(p) = self.studio.as_mut() {
            p.editing_colour = None;
            p.editing_name = false;
            p.controls.editing_filter = false;
            p.controls.recording_action = None;
            p.export.editing = Some(field);
            p.export.err = None;
            p.row = match field {
                ExportField::Slug => 0,
                ExportField::Name => 1,
                ExportField::Desc => 2,
            };
            p.follow = true;
        }
    }

    pub(super) fn studio_toggle_export_include(&mut self, part: &str) {
        if let Some(p) = self.studio.as_mut() {
            match part {
                "theme" => p.export.include_theme = !p.export.include_theme,
                "layout" => p.export.include_layout = !p.export.include_layout,
                "keymap" => p.export.include_keymap = !p.export.include_keymap,
                _ => {}
            }
            p.export.err = None;
        }
    }

    /// Exports the current Studio Theme + Layout + Keymap as a declarative pack
    /// into `pack_dir_override` (tests) or `delve::config::plugins_dir()` (runtime).
    pub fn studio_export_pack(&mut self) -> Result<PackExportResult, String> {
        let Some((export, draft_theme, draft_layout, dest_root)) = self.studio.as_ref().map(|p| {
            (
                p.export.clone(),
                p.draft_theme.clone(),
                p.draft_layout.clone(),
                p.pack_dir_override.clone().unwrap_or_else(delve::config::plugins_dir),
            )
        }) else {
            return Err("Studio is not open".into());
        };
        let spec = PackExportSpec {
            slug: export.slug,
            name: export.name,
            description: export.description,
            theme_toml: export.include_theme.then(|| draft_theme.to_toml()),
            layout_toml: export.include_layout.then(|| draft_layout.to_toml()),
            keymap_toml: export.include_keymap.then(|| self.actions.to_toml()),
        };
        match export_pack(&dest_root, &spec) {
            Ok(res) => {
                let path_str = res.pack_dir.display().to_string();
                if let Some(p) = self.studio.as_mut() {
                    p.export.err = None;
                    p.export.editing = None;
                    p.export.last_written = Some(path_str.clone());
                }
                self.say(format!("Exported pack to {path_str}"), false);
                Ok(res)
            }
            Err(err) => {
                if let Some(p) = self.studio.as_mut() {
                    p.export.err = Some(err.clone());
                }
                self.say(format!("Pack export failed: {err}"), true);
                Err(err)
            }
        }
    }

    pub(super) fn export_row_count(&self) -> usize {
        5 // Slug, Name, Desc, Includes, Confirm Export
    }

    pub(super) fn draw_export_panel(&mut self, d: &mut DrawCtx, gpu: &Gpu, mut cy: f32, chosen: usize, show_inline_preview: bool) -> f32 {
        let Some(ex) = self.studio.as_ref().map(|p| p.export.clone()) else { return cy };
        let (head, _) = self.fitted(gpu, "EXPORT STARTER STATION PACK", LOOK_SECTION, d.w - 84.0);
        self.put(&mut d.quads, &head, d.x + 8.0, cy + (CHIP_H - head.h) * 0.5, d.t.ink_bright, 1.0);
        let cw = self.text(gpu, "Close", LOOK_BTN).w + CHIP_PAD;
        self.draw_chip(d, gpu, Rect::new(d.x + d.w - cw, cy, cw, CHIP_H), ("Close", LOOK_BTN, false), StudioHit::ToggleExport);
        cy += CHIP_H + 4.0;
        let (sub, _) = self.fitted(gpu, "Zero-Rust declarative pack · preserves LOCAL & Ctrl+R", LOOK_HINT, d.w - 12.0);
        self.put(&mut d.quads, &sub, d.x + 8.0, cy, d.t.ink2, 1.0);
        cy += sub.h + ROW_GAP;

        let fields = [
            ("Pack slug", &ex.slug, ExportField::Slug, StudioHit::FocusExportSlug, 0usize),
            ("Pack name", &ex.name, ExportField::Name, StudioHit::FocusExportName, 1usize),
            ("Description", &ex.description, ExportField::Desc, StudioHit::FocusExportDesc, 2usize),
        ];
        for (lbl, val, field, hit, idx) in fields {
            let end = self.draw_export_input(d, gpu, cy, (lbl, val), (chosen == idx, ex.editing == Some(field)), hit);
            cy = d.record_row(cy, end);
        }

        // Row 3: Include toggles.
        let inc_end = self.draw_export_includes(d, gpu, cy, chosen == 3, &ex);
        cy = d.record_row(cy, inc_end);

        if let Some(err) = ex.err.as_deref() {
            for line in self.text.wrap(err, self.px(LOOK_HINT), (d.w - 16.0) * d.s, 3) {
                let (et, _) = self.fitted(gpu, &line, LOOK_HINT, d.w - 16.0);
                self.put(&mut d.quads, &et, d.x + 8.0, cy, d.t.alarm, 1.0);
                cy += et.h + 2.0;
            }
            cy += 4.0;
        } else if let Some(path) = ex.last_written.as_deref() {
            let (ok, _) = self.fitted(gpu, &format!("Wrote {path}"), LOOK_HINT, d.w - 16.0);
            self.put(&mut d.quads, &ok, d.x + 8.0, cy, d.t.label_documented, 1.0);
            cy += ok.h + 6.0;
        }

        // Row 4: Confirm Export button.
        let bw = self.text(gpu, "Export Pack", LOOK_BTN).w + CHIP_PAD + 8.0;
        self.draw_chip(d, gpu, Rect::new(d.x + 8.0, cy, bw, CHIP_H), ("Export Pack", LOOK_BTN, true), StudioHit::ConfirmExport);
        self.draw_row_marker(d, cy, cy + CHIP_H, chosen == 4);
        cy = d.record_row(cy, cy + CHIP_H);

        if show_inline_preview {
            let preview = ex.preview_manifest();
            let head = self.text(gpu, "PLUGIN.TOML PREVIEW · declarative pack", LOOK_SECTION);
            let line_h = self.text(gpu, "Ag", LOOK_TOML).h + 2.0;
            let lines: Vec<&str> = preview.lines().collect();
            let br = Rect::new(d.x + 4.0, cy, d.w - 4.0, 12.0 + head.h + 4.0 + lines.len() as f32 * line_h);
            self.draw_pill(d, br, d.t.cell, d.t.focus);
            let mut ty = br.y + 6.0;
            self.put(&mut d.quads, &head, br.x + 8.0, ty, d.t.ink2, 1.0);
            ty += head.h + 4.0;
            for line in lines {
                let (shown, _) = self.fitted(gpu, line, LOOK_TOML, br.w - 16.0);
                self.put(&mut d.quads, &shown, br.x + 8.0, ty, d.t.ink, 1.0);
                ty += line_h;
            }
            cy = br.bottom() + ROW_GAP;
        }
        cy
    }

    fn draw_export_input(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, text: (&str, &str), flags: (bool, bool), hit: StudioHit) -> f32 {
        let ((label_str, val), (lit, focused)) = (text, flags);
        let label = self.text(gpu, label_str, LOOK_NAME);
        let box_w = (d.w - label.w - 22.0).clamp(120.0, 280.0);
        let beside = label.w + 14.0 + box_w <= d.w - 8.0;
        self.put(&mut d.quads, &label, d.x + 8.0, if beside { y + (CHIP_H - label.h) * 0.5 } else { y }, if lit { d.t.ink_bright } else { d.t.ink }, 1.0);
        let (bx, cy) = if beside { (d.x + d.w - box_w, y) } else { (d.x + 8.0, y + label.h + 4.0) };
        let br = Rect::new(bx, cy, box_w, CHIP_H);
        self.draw_pill(d, br, d.t.cell, if focused { d.t.focus } else { d.t.rule });
        let shown = if focused { format!("{val}_") } else { val.to_string() };
        let (txt, _) = self.fitted(gpu, &shown, LOOK_VALUE, box_w - 10.0);
        self.put(&mut d.quads, &txt, br.x + 6.0, br.y + (br.h - txt.h) * 0.5, d.t.ink_bright, 1.0);
        d.hits.push((br, hit));
        let end = cy + CHIP_H;
        self.draw_row_marker(d, y, end, lit);
        end
    }

    fn draw_export_includes(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, lit: bool, ex: &ExportDraft) -> f32 {
        let label = self.text(gpu, "Bundle", LOOK_NAME);
        let items = [
            ("theme.toml", "theme", ex.include_theme),
            ("layout.toml", "layout", ex.include_layout),
            ("keymap.toml", "keymap", ex.include_keymap),
        ];
        let widths: Vec<f32> = items.iter().map(|(l, _, _)| self.text(gpu, l, LOOK_BTN).w + CHIP_PAD).collect();
        let total_w: f32 = widths.iter().sum::<f32>() + CHIP_GAP * 2.0;
        let beside = label.w + 14.0 + total_w <= d.w - 8.0;
        self.put(&mut d.quads, &label, d.x + 8.0, if beside { y + (CHIP_H - label.h) * 0.5 } else { y }, if lit { d.t.ink_bright } else { d.t.ink }, 1.0);
        let (mut cx, mut cy) = if beside { (d.x + d.w - total_w, y) } else { (d.x + 8.0, y + label.h + 4.0) };
        for ((lbl, key, on), cw) in items.into_iter().zip(widths) {
            if !beside && cx > d.x + 8.0 && cx + cw > d.x + d.w {
                cx = d.x + 8.0;
                cy += CHIP_H + 4.0;
            }
            self.draw_chip(d, gpu, Rect::new(cx, cy, cw, CHIP_H), (lbl, LOOK_BTN, on), StudioHit::ExportInclude(key));
            cx += cw + CHIP_GAP;
        }
        let end = cy + CHIP_H;
        self.draw_row_marker(d, y, end, lit);
        end
    }
}
