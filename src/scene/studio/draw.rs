//! Studio renderer (`studio_quads`, shared form column, chrome header, and
//! widget primitives). Draws strictly inside `studio_rect()` using `Theme`
//! colour roles (zero bare RGB literals) with every visible text node >= 12 px
//! at 100% scale.

use super::tabs::{quick_swatches, ThemeTabArgs};
use super::{format_hex, role_rgb, StudioHit, StudioTab};
use crate::gpu::{Gpu, Quad};
use crate::looks::{Ctx, Look};
use crate::plex::Rect;
use crate::scene::Scene;
use crate::text::Look as TextLook;
use crate::theme::{Rgb, Theme};

const LOOK_HEAD: TextLook = TextLook::data(13.0).bold();
const LOOK_TAB: TextLook = TextLook::data(12.5).bold();
pub(super) const LOOK_BTN: TextLook = TextLook::data(12.0);
pub(super) const LOOK_SECTION: TextLook = TextLook::data(12.0).bold();
pub(super) const LOOK_NAME: TextLook = TextLook::read(14.0);
pub(super) const LOOK_VALUE: TextLook = TextLook::data(12.5);
pub(super) const LOOK_TOML: TextLook = TextLook::data(12.0);
pub(super) const LOOK_HINT: TextLook = TextLook::data(12.0);

pub(super) const CHIP_H: f32 = 22.0;
pub(super) const CHIP_PAD: f32 = 12.0;
pub(super) const CHIP_GAP: f32 = 5.0;
pub(super) const ROW_GAP: f32 = 8.0;
const SWATCH_SZ: f32 = 16.0;

pub(super) fn clip_to(q: Quad, r: Rect, s: f32) -> Quad {
    let (x, y, right, bottom) = ((r.x * s).round(), (r.y * s).round(), (r.right() * s).round(), (r.bottom() * s).round());
    let [cx, cy, cw, ch] = q.clip.unwrap_or([x, y, right - x, bottom - y]);
    let (x, y, right, bottom) = (x.max(cx), y.max(cy), right.min(cx + cw), bottom.min(cy + ch));
    q.clipped(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

pub(super) struct DrawCtx {
    pub t: Theme,
    pub c: Ctx,
    pub look: &'static dyn Look,
    pub s: f32,
    pub x: f32,
    pub w: f32,
    pub quads: Vec<Quad>,
    pub hits: Vec<(Rect, StudioHit)>,
    pub tops: Vec<f32>,
    pub heights: Vec<f32>,
}

impl DrawCtx {
    pub(super) fn record_row(&mut self, top: f32, end: f32) -> f32 {
        self.tops.push(top);
        self.heights.push(end - top);
        end + ROW_GAP
    }
}

pub(super) struct ColourRow<'a> {
    pub role: &'static str,
    pub lit: bool,
    pub focused: bool,
    pub buf: Option<&'a str>,
    pub err: Option<&'a str>,
}

impl Scene {
    /// Renders Direction A Side Pane Studio inside `self.layout.notes`.
    pub(in crate::scene) fn studio_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let (t, s, r) = (self.theme.clone(), self.scale, self.layout.notes);
        let (look, c) = (self.look(), self.ctx());
        let mut quads: Vec<Quad> = look.pane(&c, r).into_iter().map(|q| clip_to(q, r, s)).collect();
        self.note_links.clear();
        self.source_rows.clear();
        let Some((tab, show_toml, show_export, dirty)) = self
            .studio
            .as_ref()
            .map(|p| (p.tab, p.show_toml, p.show_export, p.dirty))
        else {
            return quads;
        };

        let pad = if r.w >= 540.0 { 20.0 } else { 12.0 };
        let (x, w) = (r.x + pad, (r.w - pad * 2.0).max(80.0));
        let mut d = DrawCtx { t, c, look, s, x, w, quads: Vec::new(), hits: Vec::new(), tops: Vec::new(), heights: Vec::new() };
        let y = self.draw_studio_chrome(&mut d, gpu, r, (tab, show_toml, show_export, dirty, false, false));
        quads.extend(std::mem::take(&mut d.quads).into_iter().map(|q| clip_to(q, r, s)));
        let mut all_hits = d.hits;

        let glass_bottom = look.notes_glass(r).bottom();
        let list_full = Rect::new(r.x, y + 3.0, r.w, (glass_bottom - 4.0 - (y + 3.0)).max(0.0));
        if list_full.h < 4.0 {
            if let Some(p) = self.studio.as_mut() {
                p.hits = all_hits;
                p.toml_rect = None;
                p.scroll_max = 0.0;
                p.scroll = 0.0;
            }
            return quads;
        }

        let (body_quads, body_hits) = self.draw_studio_form_column(gpu, r, list_full, pad, true);
        quads.extend(body_quads);
        all_hits.extend(body_hits);
        if let Some(p) = self.studio.as_mut() {
            p.hits = all_hits;
            p.toml_rect = None;
        }
        quads
    }

    /// Renders the scrollable active tab (or Export Pack panel) into `list_full`,
    /// clipped strictly inside `list_full` and `outer`.
    pub(super) fn draw_studio_form_column(
        &mut self,
        gpu: &Gpu,
        outer: Rect,
        list_full: Rect,
        pad: f32,
        allow_inline_toml: bool,
    ) -> (Vec<Quad>, Vec<(Rect, StudioHit)>) {
        let (t, s) = (self.theme.clone(), self.scale);
        let (look, c) = (self.look(), self.ctx());
        let Some(snap) = self.studio.as_ref().map(|p| {
            (
                p.tab, p.show_toml, p.show_export, p.row, p.editing_colour.clone(), p.editing_name,
                p.hex_buf.clone(), p.hex_err.clone(), p.name_err.clone(),
                p.contrast_failures.clone(), p.draft_theme.clone(), p.draft_layout.clone(),
            )
        }) else {
            return (Vec::new(), Vec::new());
        };
        let (tab, show_toml, show_export, chosen, ed_col, ed_name, hex_buf, hex_err, name_err, failures, draft_theme, draft_layout) = snap;

        let (x, w) = (list_full.x + pad, (list_full.w - pad * 2.0).max(80.0));
        let mut d = DrawCtx { t: t.clone(), c, look, s, x, w, quads: Vec::new(), hits: Vec::new(), tops: Vec::new(), heights: Vec::new() };
        let mut cy = 4.0_f32;
        if show_export {
            cy = self.draw_export_panel(&mut d, gpu, cy, chosen, allow_inline_toml);
        } else {
            if allow_inline_toml && show_toml {
                let toml = match tab {
                    StudioTab::Theme => draft_theme.to_toml(),
                    StudioTab::Layout => draft_layout.to_toml(),
                    StudioTab::Controls => self.actions.to_toml(),
                };
                cy = self.draw_toml_box(&mut d, gpu, cy, &toml) + ROW_GAP;
            }
            cy = match tab {
                StudioTab::Theme => self.draw_theme_tab(
                    &mut d,
                    gpu,
                    cy,
                    ThemeTabArgs {
                        chosen,
                        name: &draft_theme.name,
                        ed_name,
                        name_err: name_err.as_deref(),
                        failures: &failures,
                        ed_col: ed_col.as_deref(),
                        hex_buf: &hex_buf,
                        hex_err: hex_err.as_deref(),
                    },
                ),
                StudioTab::Layout => self.draw_layout_tab(&mut d, gpu, cy, chosen),
                StudioTab::Controls => self.draw_controls_tab(&mut d, gpu, cy, chosen),
            };
        }

        let total = (cy - ROW_GAP + 6.0).max(0.0);
        let footer_h = if total > list_full.h + 0.5 && list_full.h > 40.0 { 20.0 } else { 0.0 };
        let list = Rect::new(list_full.x, list_full.y, list_full.w, (list_full.h - footer_h).max(0.0));
        let Some(p) = self.studio.as_mut() else {
            return (Vec::new(), Vec::new());
        };
        p.fit_scroll(&d.tops, &d.heights, total, list.h);
        let (scroll, scroll_max) = (p.scroll, p.scroll_max);
        let dy = list.y - scroll;
        let dy_px = (dy * s).round();

        let mut quads = Vec::new();
        for mut q in d.quads {
            q.rect[1] += dy_px;
            if let Some(seg) = q.segment.as_mut() {
                seg.from[1] += dy_px;
                seg.to[1] += dy_px;
            }
            quads.push(clip_to(q, list, s));
        }

        if footer_h > 0.0 && scroll < scroll_max - 0.5 {
            let line_y = (list.bottom() * s).round();
            quads.push(clip_to(Quad::solid((list.x * s).round(), line_y, (list.w * s).round(), crate::silicon::px(1.0, s), t.rule, 1.0), outer, s));
            let more = self.text(gpu, "MORE BELOW · WHEEL", LOOK_HINT);
            let (mx, my) = (x + w - more.w, list.bottom() + (footer_h - more.h) * 0.5);
            let mut mq = Vec::new();
            self.put(&mut mq, &more, mx, my, t.ink2, 1.0);
            quads.extend(mq.into_iter().map(|q| clip_to(q, outer, s)));
        }

        for (hr, _) in &mut d.hits {
            hr.y += dy;
        }
        d.hits.retain(|(hr, _)| hr.y >= list.y - 0.5 && hr.bottom() <= list.bottom() + 0.5);
        (quads, d.hits)
    }

    pub(super) fn draw_studio_chrome(
        &mut self,
        d: &mut DrawCtx,
        gpu: &Gpu,
        r: Rect,
        state: (StudioTab, bool, bool, bool, bool, bool),
    ) -> f32 {
        let (tab, show_toml, show_export, dirty, expanded, two_col) = state;
        let (x, w, t) = (d.x, d.w, d.t.clone());
        let mut y = r.y + 8.0;
        let title_str = if expanded { "COMMAND STUDIO" } else { "STUDIO" };
        let head = self.text(gpu, title_str, LOOK_HEAD);
        self.put(&mut d.quads, &head, x, y + (CHIP_H - head.h) * 0.5, t.ink_bright, 1.0);
        let status_label = if dirty { "UNSAVED" } else { "SAVED" };
        let status_col = if dirty { t.alarm } else { t.label_documented };
        let st = self.text(gpu, status_label, LOOK_BTN);
        let sr = Rect::new(x + head.w + 8.0, y + 1.0, st.w + 10.0, CHIP_H - 2.0);
        self.draw_pill(d, sr, t.cell, status_col);
        self.put(&mut d.quads, &st, sr.x + 5.0, sr.y + (sr.h - st.h) * 0.5, status_col, 1.0);

        let wide = r.w >= 540.0;
        let mut btns: Vec<(&str, bool, StudioHit)> = Vec::with_capacity(5);
        btns.push((
            match (expanded, wide) {
                (true, true) => "Pin Alt+P",
                (true, false) => "Pin",
                (false, true) => "Expand Alt+P",
                (false, false) => "Expand",
            },
            expanded,
            StudioHit::ToggleExpanded,
        ));
        if !two_col {
            btns.push((if wide { "TOML Alt+T" } else { "TOML" }, show_toml, StudioHit::ToggleToml));
        }
        btns.push((if wide { "Export Alt+E" } else { "Export" }, show_export, StudioHit::ToggleExport));
        btns.push((if wide { "Reset Alt+R" } else { "Reset" }, false, StudioHit::Reset));
        btns.push((if wide { "Save Ctrl+S" } else { "Save" }, dirty, StudioHit::Save));

        let bws: Vec<f32> = btns.iter().map(|(l, _, _)| self.text(gpu, l, LOOK_BTN).w + CHIP_PAD).collect();
        let total_bw: f32 = bws.iter().sum::<f32>() + CHIP_GAP * bws.len().saturating_sub(1) as f32;
        let mut bx = if sr.right() + 8.0 + total_bw <= x + w {
            x + w - total_bw
        } else {
            y += CHIP_H + 5.0;
            x
        };
        for ((lbl, active, hit), bw) in btns.into_iter().zip(bws) {
            if bx > x && bx + bw > x + w {
                bx = x;
                y += CHIP_H + 4.0;
            }
            self.draw_chip(d, gpu, Rect::new(bx, y, bw, CHIP_H), (lbl, LOOK_BTN, active), hit);
            bx += bw + CHIP_GAP;
        }
        y += CHIP_H + 6.0;

        let compact = r.w < 380.0;
        let tabs = [
            (if compact { "Theme 1" } else { "Theme Alt+1" }, StudioTab::Theme),
            (if compact { "Layout 2" } else { "Layout Alt+2" }, StudioTab::Layout),
            (if compact { "Controls 3" } else { "Controls Alt+3" }, StudioTab::Controls),
        ];
        let mut tx = x;
        for (lbl, which) in tabs {
            let tw = self.text(gpu, lbl, LOOK_TAB).w + CHIP_PAD;
            if tx > x && tx + tw > x + w {
                tx = x;
                y += CHIP_H + 4.0;
            }
            let tr = Rect::new(tx, y, tw, CHIP_H);
            let active = !show_export && tab == which;
            self.draw_chip(d, gpu, tr, (lbl, LOOK_TAB, active), StudioHit::Tab(which));
            if active {
                self.solid(&mut d.quads, Rect::new(tr.x + 2.0, tr.bottom() - 2.0, tr.w - 4.0, 2.0), t.focus, 1.0);
            }
            tx += tw + CHIP_GAP;
        }
        y += CHIP_H + 6.0;
        self.solid(&mut d.quads, Rect::new(x, y, w, 1.0), t.rule, 1.0);
        y
    }

    pub(super) fn draw_pill(&self, d: &mut DrawCtx, r: Rect, fill: Rgb, edge: Rgb) {
        let (rx, ry, rw, rh) = d.c.round(r);
        let rad = (4.0 * d.s).min(rh * 0.5);
        d.quads.push(Quad::rounded(rx, ry, rw, rh, rad, fill, 1.0));
        d.quads.push(Quad::outline(rx, ry, rw, rh, rad, crate::silicon::px(1.0, d.s), 0.0, edge, 1.0));
    }

    pub(super) fn draw_chip(&mut self, d: &mut DrawCtx, gpu: &Gpu, r: Rect, style: (&str, TextLook, bool), hit: StudioHit) {
        let (label, face, active) = style;
        d.quads.extend(d.look.setting_chip(&d.c, r, active));
        let txt = self.text(gpu, label, face);
        let ink = if active { d.t.selected_ink } else { d.t.ink };
        self.put(&mut d.quads, &txt, r.x + (r.w - txt.w) * 0.5, r.y + (r.h - txt.h) * 0.5, ink, 1.0);
        d.hits.push((r, hit));
    }

    pub(super) fn draw_row_marker(&self, d: &mut DrawCtx, top: f32, bottom: f32, lit: bool) {
        if lit {
            d.quads.extend(d.look.setting_row(&d.c, Rect::new(d.x, top, 3.0, (bottom - top).max(16.0))));
        }
    }

    pub(super) fn draw_chip_row(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, head: (&str, bool), choices: (&[String], &str), make_hit: impl Fn(&str) -> StudioHit) -> f32 {
        let ((title, lit), (values, current)) = (head, choices);
        let name = self.text(gpu, title, LOOK_NAME);
        let widths: Vec<f32> = values.iter().map(|v| self.text(gpu, v, LOOK_VALUE).w + CHIP_PAD).collect();
        let chips_w = widths.iter().sum::<f32>() + CHIP_GAP * widths.len().saturating_sub(1) as f32;
        let beside = name.w + 14.0 + chips_w <= d.w - 8.0;
        self.put(&mut d.quads, &name, d.x + 8.0, if beside { y + (CHIP_H - name.h) * 0.5 } else { y }, if lit { d.t.ink_bright } else { d.t.ink }, 1.0);
        let (mut cx, mut cy) = if beside { (d.x + d.w - chips_w, y) } else { (d.x + 8.0, y + name.h + 4.0) };
        for (val, cw) in values.iter().zip(widths) {
            if !beside && cx > d.x + 8.0 && cx + cw > d.x + d.w {
                cx = d.x + 8.0;
                cy += CHIP_H + 4.0;
            }
            self.draw_chip(d, gpu, Rect::new(cx, cy, cw, CHIP_H), (val, LOOK_VALUE, val == current), make_hit(val));
            cx += cw + CHIP_GAP;
        }
        let end = cy + CHIP_H;
        self.draw_row_marker(d, y, end, lit);
        end
    }

    pub(super) fn draw_stepper_row(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, info: (&str, &str, bool), hits: (StudioHit, StudioHit)) -> f32 {
        let ((title, value, lit), (dec, inc)) = (info, hits);
        let name = self.text(gpu, title, LOOK_NAME);
        let val = self.text(gpu, value, LOOK_VALUE);
        let (btn_w, val_w) = (24.0, (val.w + 14.0).max(56.0));
        let ctrl_w = btn_w * 2.0 + val_w + CHIP_GAP * 2.0;
        let beside = name.w + 12.0 + ctrl_w <= d.w - 8.0;
        self.put(&mut d.quads, &name, d.x + 8.0, if beside { y + (CHIP_H - name.h) * 0.5 } else { y }, if lit { d.t.ink_bright } else { d.t.ink }, 1.0);
        let (cx, cy) = if beside { (d.x + d.w - ctrl_w, y) } else { (d.x + 8.0, y + name.h + 4.0) };
        self.draw_chip(d, gpu, Rect::new(cx, cy, btn_w, CHIP_H), ("-", LOOK_VALUE, false), dec);
        let vr = Rect::new(cx + btn_w + CHIP_GAP, cy, val_w, CHIP_H);
        self.draw_pill(d, vr, d.t.cell, d.t.rule);
        self.put(&mut d.quads, &val, vr.x + (vr.w - val.w) * 0.5, vr.y + (vr.h - val.h) * 0.5, d.t.ink_bright, 1.0);
        self.draw_chip(d, gpu, Rect::new(vr.right() + CHIP_GAP, cy, btn_w, CHIP_H), ("+", LOOK_VALUE, false), inc);
        let end = cy + CHIP_H;
        self.draw_row_marker(d, y, end, lit);
        end
    }

    pub(super) fn draw_name_row(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, flags: (bool, bool), val: (&str, Option<&str>)) -> f32 {
        let ((lit, focused), (name, err)) = (flags, val);
        let label = self.text(gpu, "Save as", LOOK_NAME);
        let box_w = (d.w - label.w - 22.0).clamp(110.0, 220.0);
        let beside = label.w + 14.0 + box_w <= d.w - 8.0;
        self.put(&mut d.quads, &label, d.x + 8.0, if beside { y + (CHIP_H - label.h) * 0.5 } else { y }, if lit { d.t.ink_bright } else { d.t.ink }, 1.0);
        let (bx, mut cy) = if beside { (d.x + d.w - box_w, y) } else { (d.x + 8.0, y + label.h + 4.0) };
        let br = Rect::new(bx, cy, box_w, CHIP_H);
        let edge = if err.is_some() { d.t.alarm } else if focused { d.t.focus } else { d.t.rule };
        self.draw_pill(d, br, d.t.cell, edge);
        let shown_text = if focused { format!("{name}_") } else { format!("{name}.toml") };
        let (txt, _) = self.fitted(gpu, &shown_text, LOOK_VALUE, box_w - 10.0);
        self.put(&mut d.quads, &txt, br.x + 6.0, br.y + (br.h - txt.h) * 0.5, d.t.ink_bright, 1.0);
        d.hits.push((br, StudioHit::FocusName));
        cy += CHIP_H;
        if let Some(msg) = err {
            let (e_txt, _) = self.fitted(gpu, msg, LOOK_HINT, d.w - 10.0);
            self.put(&mut d.quads, &e_txt, d.x + 8.0, cy + 3.0, d.t.alarm, 1.0);
            cy += e_txt.h + 4.0;
        }
        self.draw_row_marker(d, y, cy, lit);
        cy
    }

    pub(super) fn draw_contrast_pill(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, failures: &[String]) -> f32 {
        let edge = if failures.is_empty() { d.t.label_documented } else { d.t.alarm };
        let head_str = if failures.is_empty() {
            "CONTRAST PASS · >= 4.5:1 text / 3:1 marks".to_string()
        } else {
            format!("{} CONTRAST FAILURES", failures.len())
        };
        let (head, _) = self.fitted(gpu, &head_str, LOOK_SECTION, d.w - 20.0);
        let first_line = failures.first().map(|f| self.fitted(gpu, f, LOOK_HINT, d.w - 20.0).0);
        let br = Rect::new(d.x + 4.0, y, d.w - 4.0, 8.0 + head.h + first_line.as_ref().map_or(0.0, |l| l.h + 3.0));
        self.draw_pill(d, br, d.t.cell, edge);
        self.put(&mut d.quads, &head, br.x + 8.0, br.y + 4.0, edge, 1.0);
        if let Some(first) = first_line {
            self.put(&mut d.quads, &first, br.x + 8.0, br.y + 4.0 + head.h + 3.0, d.t.ink, 1.0);
        }
        br.bottom()
    }

    pub(super) fn draw_colour_row(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, st: ColourRow<'_>) -> f32 {
        let rgb = role_rgb(&self.theme, st.role);
        let hex_display = st.buf.map_or_else(|| format_hex(rgb), |b| format!("{b}_"));
        let swatches = quick_swatches(&self.themes, st.role);
        let (hex_w, controls_w) = (88.0, SWATCH_SZ + 6.0 + 88.0 + 6.0 + swatches.len() as f32 * (SWATCH_SZ + 4.0));
        let label = self.text(gpu, st.role, LOOK_NAME);
        let beside = label.w + 12.0 + controls_w <= d.w - 8.0;
        self.put(&mut d.quads, &label, d.x + 8.0, if beside { y + (CHIP_H - label.h) * 0.5 } else { y }, if st.lit { d.t.ink_bright } else { d.t.ink }, 1.0);
        let (mut cx, mut cy) = if beside { (d.x + d.w - controls_w, y) } else { (d.x + 8.0, y + label.h + 4.0) };

        self.draw_pill(d, Rect::new(cx, cy + (CHIP_H - SWATCH_SZ) * 0.5, SWATCH_SZ, SWATCH_SZ), rgb, d.t.rule);
        cx += SWATCH_SZ + 6.0;

        let hex_r = Rect::new(cx, cy, hex_w, CHIP_H);
        let edge = if st.err.is_some() { d.t.alarm } else if st.focused { d.t.focus } else { d.t.rule };
        self.draw_pill(d, hex_r, d.t.cell, edge);
        let (hex_txt, _) = self.fitted(gpu, &hex_display, LOOK_VALUE, hex_w - 8.0);
        self.put(&mut d.quads, &hex_txt, hex_r.x + 5.0, hex_r.y + (hex_r.h - hex_txt.h) * 0.5, d.t.ink_bright, 1.0);
        d.hits.push((hex_r, StudioHit::FocusColour(st.role)));
        cx += hex_w + 6.0;

        for col in swatches {
            if cx + SWATCH_SZ > d.x + d.w {
                break;
            }
            let pr = Rect::new(cx, cy + (CHIP_H - SWATCH_SZ) * 0.5, SWATCH_SZ, SWATCH_SZ);
            self.draw_pill(d, pr, col, if col == rgb { d.t.focus } else { d.t.rule });
            d.hits.push((pr, StudioHit::PickSwatch(st.role, col)));
            cx += SWATCH_SZ + 4.0;
        }
        cy += CHIP_H;
        if let Some(msg) = st.err {
            let (e_txt, _) = self.fitted(gpu, msg, LOOK_HINT, d.w - 10.0);
            self.put(&mut d.quads, &e_txt, d.x + 8.0, cy + 3.0, d.t.alarm, 1.0);
            cy += e_txt.h + 4.0;
        }
        self.draw_row_marker(d, y, cy, st.lit);
        cy
    }

    fn draw_toml_box(&mut self, d: &mut DrawCtx, gpu: &Gpu, y: f32, toml: &str) -> f32 {
        let head = self.text(gpu, "LIVE TOML · Alt+T hides", LOOK_SECTION);
        let line_h = self.text(gpu, "Ag", LOOK_TOML).h + 2.0;
        let lines: Vec<&str> = toml.lines().collect();
        let br = Rect::new(d.x + 4.0, y, d.w - 4.0, 12.0 + head.h + 4.0 + lines.len() as f32 * line_h);
        self.draw_pill(d, br, d.t.cell, d.t.focus);
        let mut ty = br.y + 6.0;
        self.put(&mut d.quads, &head, br.x + 8.0, ty, d.t.ink2, 1.0);
        ty += head.h + 4.0;
        for line in lines {
            let (shown, _) = self.fitted(gpu, line, LOOK_TOML, br.w - 16.0);
            self.put(&mut d.quads, &shown, br.x + 8.0, ty, d.t.ink, 1.0);
            ty += line_h;
        }
        br.bottom()
    }
}
