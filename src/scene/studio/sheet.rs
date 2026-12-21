//! Direction C Command Studio Sheet (`Alt+P`): floating 2-column workbench
//! pairing the active Studio tab (left ~58%) with a live side-by-side TOML
//! Inspector and Contrast/Conflict status panel (right ~42%, collapsing cleanly
//! to a single column below 800 px wide).

use super::draw::{clip_to, DrawCtx, LOOK_HINT, LOOK_SECTION, LOOK_TOML, ROW_GAP};
use super::StudioTab;
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::scene::Scene;

const TWO_COL_MIN_W: f32 = 800.0;
const SHEET_MAX_W: f32 = 1320.0;

impl Scene {
    /// True when Studio is open and expanded into the floating Command Studio Sheet.
    pub fn studio_is_expanded(&self) -> bool {
        self.studio.as_ref().is_some_and(|p| p.expanded) && !self.layout.pane_out
    }

    /// Logical y where the expanded Command Studio Sheet's dim scrim ends
    /// (top of the bottom keybar panel, or window height if no panel).
    pub(in crate::scene) fn studio_scrim_floor(&self) -> f32 {
        if self.layout.panel.h > 0.0 {
            self.layout.panel.y
        } else {
            self.size.1 / self.scale
        }
    }

    /// True when `(x, y)` (logical) lies inside the expanded Command Studio
    /// Sheet's dim scrim (`0..studio_scrim_floor()`).
    pub(in crate::scene) fn studio_scrim_covers(&self, _x: f32, y: f32) -> bool {
        self.studio_is_expanded() && y < self.studio_scrim_floor()
    }

    /// `Alt+P` / header `Expand`/`Pin` toggle between Side Pane A and Command Sheet C.
    pub fn studio_toggle_expanded(&mut self) {
        let Some(expanded) = self.studio.as_mut().map(|p| {
            p.expanded = !p.expanded;
            p.toml_scroll = 0.0;
            p.toml_rect = None;
            p.expanded
        }) else {
            return;
        };
        let msg = if expanded {
            "Expanded Command Studio · Alt+P pins back"
        } else {
            "Pinned Studio to side pane"
        };
        self.say(msg.into(), false);
    }

    pub(super) fn studio_set_expanded(&mut self, expanded: bool) {
        let changed = self.studio.as_mut().is_some_and(|p| {
            let diff = p.expanded != expanded;
            p.expanded = expanded;
            if !expanded {
                p.toml_rect = None;
            }
            diff
        });
        if changed {
            let msg = if expanded {
                "Expanded Command Studio · Alt+P pins back"
            } else {
                "Pinned Studio to side pane"
            };
            self.say(msg.into(), false);
        }
    }

    /// Active bounding rect of Studio: docked `layout.notes` (Direction A) or
    /// centered floating Command Studio Sheet (Direction C).
    pub fn studio_rect(&self) -> Rect {
        if !self.studio_is_expanded() {
            return self.layout.notes;
        }
        let win_w = self.size.0 / self.scale;
        let win_h = self.size.1 / self.scale;
        let top = self.layout.top.bottom();
        let floor = if self.layout.panel.h > 0.0 { self.layout.panel.y } else { win_h };
        let avail_h = (floor - top).max(0.0);
        let w = (win_w - 48.0).min(SHEET_MAX_W).max(320.0_f32.min(win_w));
        let h = (avail_h - 32.0).max(200.0_f32.min(avail_h)).min(avail_h);
        let x = ((win_w - w) * 0.5).max(0.0).round();
        let y = (top + ((avail_h - h) * 0.5).max(0.0)).round();
        Rect::new(x, y, w, h)
    }

    /// Renders Direction C Command Studio Sheet (scrim + elevated card + 2-column
    /// Form/TOML layout) in `draw_main` right before `modal_quads(Depth::Lists)`.
    pub(in crate::scene) fn studio_sheet_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        if !self.studio_is_expanded() {
            return Vec::new();
        }
        let (t, s) = (self.theme.clone(), self.scale);
        let r = self.studio_rect();
        let (look, c) = (self.look(), self.ctx());
        let win_w = self.size.0;
        let floor_px = if self.layout.panel.h > 0.0 { (self.layout.panel.y * s).round() } else { self.size.1 };
        let mut quads = look.modal(&c, r, (win_w, floor_px));

        let Some((tab, show_toml, show_export, dirty, failures)) = self.studio.as_ref().map(|p| {
            (p.tab, p.show_toml, p.show_export, p.dirty, p.contrast_failures.clone())
        }) else {
            return quads;
        };
        let two_col = r.w >= TWO_COL_MIN_W;
        let pad = if r.w >= 540.0 { 18.0 } else { 12.0 };
        let (x, w) = (r.x + pad, (r.w - pad * 2.0).max(80.0));
        let mut chrome = DrawCtx {
            t: t.clone(), c, look, s, x, w,
            quads: Vec::new(), hits: Vec::new(), tops: Vec::new(), heights: Vec::new(),
        };
        let header_bottom = self.draw_studio_chrome(&mut chrome, gpu, r, (tab, show_toml, show_export, dirty, true, two_col));
        quads.extend(chrome.quads.into_iter().map(|q| clip_to(q, r, s)));
        let mut all_hits = chrome.hits;

        let body = Rect::new(r.x, header_bottom + 3.0, r.w, (r.bottom() - 8.0 - (header_bottom + 3.0)).max(0.0));
        if body.h < 8.0 {
            if let Some(p) = self.studio.as_mut() {
                p.hits = all_hits;
                p.toml_rect = None;
                p.scroll_max = 0.0;
                p.scroll = 0.0;
            }
            return quads;
        }

        if !two_col {
            if let Some(p) = self.studio.as_mut() {
                p.toml_rect = None;
                p.toml_scroll_max = 0.0;
                p.toml_scroll = 0.0;
            }
            let (col_quads, col_hits) = self.draw_studio_form_column(gpu, r, body, pad, true);
            quads.extend(col_quads);
            all_hits.extend(col_hits);
            if let Some(p) = self.studio.as_mut() {
                all_hits.retain(|(hr, _)| r.contains(hr.x + hr.w * 0.5, hr.y + hr.h * 0.5));
                p.hits = all_hits;
            }
            return quads;
        }

        // 2-column Command Studio Sheet: left ~58% form, right ~42% status + live TOML.
        let left_w = (body.w * 0.58).round();
        let left_body = Rect::new(body.x, body.y, left_w, body.h);
        let right_body = Rect::new(body.x + left_w + 1.0, body.y, (body.w - left_w - 1.0).max(80.0), body.h);

        let (left_quads, left_hits) = self.draw_studio_form_column(gpu, r, left_body, pad, false);
        quads.extend(left_quads);
        all_hits.extend(left_hits);

        // Vertical divider between left form and right live TOML inspector.
        quads.push(clip_to(
            Quad::solid((left_body.right() * s).round(), (body.y * s).round(), crate::silicon::px(1.0, s), (body.h * s).round(), t.rule, 1.0),
            r,
            s,
        ));

        let right_quads = self.draw_sheet_inspector(gpu, r, right_body, pad, &failures);
        quads.extend(right_quads);

        if let Some(p) = self.studio.as_mut() {
            p.toml_rect = Some(right_body);
            all_hits.retain(|(hr, _)| r.contains(hr.x + hr.w * 0.5, hr.y + hr.h * 0.5));
            p.hits = all_hits;
        }
        quads
    }

    fn draw_sheet_inspector(
        &mut self,
        gpu: &Gpu,
        sheet: Rect,
        col: Rect,
        pad: f32,
        failures: &[String],
    ) -> Vec<Quad> {
        let (t, s) = (self.theme.clone(), self.scale);
        let (look, c) = (self.look(), self.ctx());
        let (x, w) = (col.x + pad * 0.75, (col.w - pad * 1.5).max(80.0));
        let mut d = DrawCtx {
            t: t.clone(), c, look, s, x, w,
            quads: Vec::new(), hits: Vec::new(), tops: Vec::new(), heights: Vec::new(),
        };

        // Top fixed status summary: Contrast + Conflict counts.
        let mut sy = col.y + 4.0;
        sy = self.draw_contrast_pill(&mut d, gpu, sy, failures) + 6.0;
        let conflicts = self.actions.conflicts();
        let conf_edge = if conflicts.is_empty() { t.label_documented } else { t.alarm };
        let conf_head = if conflicts.is_empty() {
            "KEYMAP CONFLICTS: 0 · clean".to_string()
        } else {
            let noun = if conflicts.len() == 1 { "CONFLICT" } else { "CONFLICTS" };
            format!("{} KEYMAP {noun} · {}", conflicts.len(), conflicts[0].key)
        };
        let (ch_txt, _) = self.fitted(gpu, &conf_head, LOOK_SECTION, w - 20.0);
        let cr = Rect::new(x + 4.0, sy, w - 4.0, ch_txt.h + 10.0);
        self.draw_pill(&mut d, cr, t.cell, conf_edge);
        self.put(&mut d.quads, &ch_txt, cr.x + 8.0, cr.y + 5.0, conf_edge, 1.0);
        sy = cr.bottom() + ROW_GAP;

        let mut quads: Vec<Quad> = std::mem::take(&mut d.quads)
            .into_iter()
            .map(|q| clip_to(q, sheet, s))
            .collect();

        // Scrollable live TOML inspector fills the rest of the right column.
        let (title, toml_text) = self.active_studio_toml();
        let box_rect = Rect::new(x + 4.0, sy, w - 4.0, (col.bottom() - sy).max(0.0));
        if box_rect.h < 28.0 {
            return quads;
        }
        let mut box_ctx = DrawCtx {
            t: t.clone(), c: self.ctx(), look, s, x: box_rect.x, w: box_rect.w,
            quads: Vec::new(), hits: Vec::new(), tops: Vec::new(), heights: Vec::new(),
        };
        self.draw_pill(&mut box_ctx, box_rect, t.cell, t.focus);
        let (head, _) = self.fitted(gpu, &format!("LIVE TOML · {title}"), LOOK_SECTION, box_rect.w - 16.0);
        self.put(&mut box_ctx.quads, &head, box_rect.x + 8.0, box_rect.y + 6.0, t.ink2, 1.0);
        quads.extend(box_ctx.quads.into_iter().map(|q| clip_to(q, sheet, s)));

        let text_top = box_rect.y + 6.0 + head.h + 5.0;
        let text_room = (box_rect.bottom() - 6.0 - text_top).max(0.0);
        let line_h = self.text(gpu, "Ag", LOOK_TOML).h + 2.0;
        let lines: Vec<&str> = toml_text.lines().collect();
        let total_h = lines.len() as f32 * line_h + 4.0;
        let footer_h = if total_h > text_room + 0.5 && text_room > 36.0 { 18.0 } else { 0.0 };
        let clip_rect = Rect::new(box_rect.x + 4.0, text_top, (box_rect.w - 8.0).max(0.0), (text_room - footer_h).max(0.0));
        let (scroll, scroll_max) = if let Some(p) = self.studio.as_mut() {
            p.toml_scroll_max = (total_h - clip_rect.h).max(0.0);
            p.toml_scroll = p.toml_scroll.clamp(0.0, p.toml_scroll_max);
            (p.toml_scroll, p.toml_scroll_max)
        } else {
            (0.0, 0.0)
        };
        let mut ty = clip_rect.y - scroll;
        for line in lines {
            if ty + line_h >= clip_rect.y && ty <= clip_rect.bottom() {
                let (shown, _) = self.fitted(gpu, line, LOOK_TOML, clip_rect.w - 8.0);
                let mut lq = Vec::new();
                self.put(&mut lq, &shown, clip_rect.x + 4.0, ty, t.ink, 1.0);
                quads.extend(lq.into_iter().map(|q| clip_to(q, clip_rect, s)));
            }
            ty += line_h;
        }
        if footer_h > 0.0 && scroll < scroll_max - 0.5 {
            let more = self.text(gpu, "MORE BELOW · WHEEL", LOOK_HINT);
            let mut mq = Vec::new();
            self.put(&mut mq, &more, box_rect.right() - more.w - 8.0, clip_rect.bottom() + 2.0, t.ink2, 1.0);
            quads.extend(mq.into_iter().map(|q| clip_to(q, sheet, s)));
        }
        quads
    }

    pub(super) fn active_studio_toml(&self) -> (String, String) {
        let Some(p) = self.studio.as_ref() else {
            return (String::new(), String::new());
        };
        if p.show_export {
            return ("plugin.toml".into(), p.export.preview_manifest());
        }
        match p.tab {
            StudioTab::Theme => (format!("{}.toml", p.draft_theme.name), p.draft_theme.to_toml()),
            StudioTab::Layout => ("layout.toml".into(), p.draft_layout.to_toml()),
            StudioTab::Controls => ("keymap.toml".into(), self.actions.to_toml()),
        }
    }

    /// `delve shot --studio <theme|layout|toml|controls|sheet|export[:conflict|:controls|:toml|:end]>`:
    /// opens Studio in the asked state for offscreen pictures.
    pub fn shot_studio(&mut self, what: &str) -> Result<(), String> {
        if !self.open_studio() {
            return Err("--studio: cannot open over a modal box or menu".into());
        }
        let mut parts = what.split(':');
        match parts.next().unwrap_or("") {
            "theme" => self.studio_set_tab(StudioTab::Theme),
            "layout" => self.studio_set_tab(StudioTab::Layout),
            "controls" => self.studio_set_tab(StudioTab::Controls),
            "toml" => {
                self.studio_set_tab(StudioTab::Theme);
                self.studio_toggle_toml();
            }
            "sheet" => {
                self.studio_set_tab(StudioTab::Theme);
                self.studio_set_expanded(true);
            }
            "export" => {
                self.studio_set_tab(StudioTab::Theme);
                self.studio_toggle_export();
            }
            other => {
                return Err(format!("--studio needs theme, layout, toml, controls, sheet, or export, not '{other}'"));
            }
        }
        for modifier in parts {
            match modifier {
                "" => {}
                "controls" => self.studio_set_tab(StudioTab::Controls),
                "layout" => self.studio_set_tab(StudioTab::Layout),
                "export" => self.studio_toggle_export(),
                "toml" => self.studio_toggle_toml(),
                "conflict" => {
                    self.studio_set_tab(StudioTab::Controls);
                    let _ = self.actions.set_binding("core.toggle_chat", "Ctrl+K");
                }
                "end" => {
                    let last = self.studio_row_count().saturating_sub(1);
                    if let Some(p) = self.studio.as_mut() {
                        p.choose(last, last + 1);
                    }
                }
                other => return Err(format!("--studio: unknown modifier ':{other}'")),
            }
        }
        Ok(())
    }
}
