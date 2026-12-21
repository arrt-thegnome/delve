//! Drawing `SidePane::Rules` (Truth rules / `<dir>/README.md`) inside
//! `layout.notes` or as a narrow floating modal box (`health_box_rect()`).

use super::super::health_draw::clip_to;
use super::super::scrollbar::scrollbar_quads;
use super::super::*;
use super::{RulesCache, RulesHit};

const LOOK_EYEBROW: Look = Look::data(12.0);
const LOOK_TITLE: Look = Look::read(17.0).bold();
const LOOK_PILL: Look = Look::data(12.0);
const LOOK_BANNER: Look = Look::data(12.0);
const LOOK_FOOT: Look = Look::data(12.0);

const EMPTY_MSG: &str = "No README.md in this library yet.";
const BANNER_DETACHED: &str = "Detached from the map. Agents still read README.md before every run; your Home page stays yours.";
const BANNER_LEGACY: &str = "Showing README.md (currently also this library's Home page).";

/// Linear-light WCAG contrast ratio of `fg` over `tint` blended at `alpha` over `bg`.
pub(crate) fn blended_contrast(fg: Rgb, tint: Rgb, alpha: f32, bg: Rgb) -> f32 {
    let to_lin = |u: u8| -> f32 {
        let c = u as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let lum = |[r, g, b]: [f32; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let fg_l = [to_lin(fg[0]), to_lin(fg[1]), to_lin(fg[2])];
    let t_l = [to_lin(tint[0]), to_lin(tint[1]), to_lin(tint[2])];
    let bg_l = [to_lin(bg[0]), to_lin(bg[1]), to_lin(bg[2])];
    let out = [0, 1, 2].map(|i| t_l[i] * alpha + bg_l[i] * (1.0 - alpha));
    let (l1, l2) = (lum(fg_l), lum(out));
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

/// Active Back pill text ink: `t.bus_parents` when its linear-light contrast
/// over the tinted `t.kbd` surface meets >= 4.5:1, else `t.ink`.
pub(crate) fn active_back_ink(t: &Theme) -> (f32, Rgb) {
    let a = if t.palette == crate::theme::Palette::Dark { 0.05 } else { 0.06 };
    let ink = if blended_contrast(t.bus_parents, t.bus_parents, a, t.kbd) >= 4.5 { t.bus_parents } else { t.ink };
    (a, ink)
}

impl Scene {
    /// Truth rules in the side panel's notes place.
    pub(in crate::scene) fn rules_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let r = self.layout.notes;
        let mut quads = self.look().pane(&self.ctx(), r);
        self.note_links.clear();
        self.source_rows.clear();
        quads.extend(self.rules_page(gpu, r));
        quads
    }

    /// Truth rules as a floating box over the map when `layout.side.is_none()`.
    pub(in crate::scene) fn rules_box_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        if self.docs.rules.is_none() || self.layout.side.is_some() {
            return Vec::new();
        }
        let r = self.health_box_rect();
        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let mut quads = self.look().modal(&self.ctx(), r, veil);
        quads.extend(self.rules_page(gpu, r));
        quads
    }

    /// Draws the Truth rules header, action strip, banner, scrollable README
    /// body, scrollbar, and footer inside `r`.
    fn rules_page(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let mut quads = Vec::new();
        if self.docs.rules.is_none() {
            return quads;
        }
        let t = self.theme.clone();
        let s = self.scale;
        let dark = t.palette == crate::theme::Palette::Dark;
        let round = |v: f32| (v * s).round();
        let pad = if r.w >= 600.0 { 24.0 } else { 15.0 };
        let x = r.x + pad;
        let w = (r.w - pad * 2.0).max(60.0);

        // 1. Header: eyebrow + bold title.
        let mut y = r.y + 12.0;
        let (eyebrow, _) = self.fitted(gpu, "LIBRARY RULES · README.md", LOOK_EYEBROW, w);
        self.put(&mut quads, &eyebrow, x, y, t.ink2, 1.0);
        y += eyebrow.h + 4.0;
        let (title, _) = self.fitted(gpu, "Truth rules", LOOK_TITLE, w);
        self.put(&mut quads, &title, x, y, t.ink_bright, 1.0);
        y += title.h + 10.0;
        self.solid(&mut quads, Rect::new(r.x, y, r.w, 1.0), t.rule, 1.0);
        y += 8.0;

        // 2. Action strip: active Back pill + Open in editor pill (wrapping if narrow).
        let back_label = if self.graph.is_home(&self.focus) { "← Back to Home note" } else { "← Back to page" };
        let open_label = "Open in editor (^Alt+O)";
        let (back_txt, _) = self.fitted(gpu, back_label, LOOK_PILL, (w - 16.0).max(40.0));
        let (open_txt, _) = self.fitted(gpu, open_label, LOOK_PILL, (w - 16.0).max(40.0));
        let pill_h = (back_txt.h.max(open_txt.h) + 8.0).max(24.0);
        let back_w = (back_txt.w + 16.0).min(w);
        let open_w = (open_txt.w + 16.0).min(w);
        let gap = 6.0;
        let back_r = Rect::new(x, y, back_w, pill_h);
        let open_r = if back_w + gap + open_w <= w {
            Rect::new(x + back_w + gap, y, open_w, pill_h)
        } else {
            Rect::new(x, y + pill_h + gap, open_w, pill_h)
        };
        let hovered = self.docs.rules.as_ref().and_then(|p| p.hovered);
        let back_hov = hovered == Some(RulesHit::Back);
        let open_hov = hovered == Some(RulesHit::Open);
        let rad = round(5.0);
        let one = round(1.0).max(1.0);

        // Active Back pill: opaque t.kbd base + subtle bus_parents tint & border,
        // guaranteeing linear-light contrast >= 4.5:1 across all 4 built-in themes.
        let (back_fill_a, back_ink) = active_back_ink(&t);
        let back_edge_a = if back_hov { 0.85 } else if dark { 0.55 } else { 0.52 };
        quads.push(Quad::rounded(round(back_r.x), round(back_r.y), round(back_r.w), round(back_r.h), rad, t.kbd, 1.0));
        quads.push(Quad::rounded(round(back_r.x), round(back_r.y), round(back_r.w), round(back_r.h), rad, t.bus_parents, back_fill_a));
        quads.push(Quad::outline(round(back_r.x), round(back_r.y), round(back_r.w), round(back_r.h), rad, one, 0.0, t.bus_parents, back_edge_a));
        self.put(&mut quads, &back_txt, back_r.x + 8.0, back_r.y + (back_r.h - back_txt.h) * 0.5, back_ink, 1.0);

        // Open in editor pill: quiet kbd surface.
        let open_edge = if open_hov { t.focus } else { t.kbd_edge };
        let open_ink = if open_hov { t.ink_bright } else { t.ink2 };
        quads.push(Quad::rounded(round(open_r.x), round(open_r.y), round(open_r.w), round(open_r.h), rad, t.kbd, 1.0));
        quads.push(Quad::outline(round(open_r.x), round(open_r.y), round(open_r.w), round(open_r.h), rad, one, 0.0, open_edge, 1.0));
        self.put(&mut quads, &open_txt, open_r.x + 8.0, open_r.y + (open_r.h - open_txt.h) * 0.5, open_ink, 1.0);

        y = open_r.bottom() + 8.0;
        self.solid(&mut quads, Rect::new(r.x, y, r.w, 1.0), t.rule, 1.0);
        y += 10.0;

        // 3. Quiet info banner.
        let banner_text = if self.graph.has_synthetic_root() { BANNER_LEGACY } else { BANNER_DETACHED };
        let banner_pad_x = 10.0;
        let banner_pad_y = 7.0;
        let banner_inner_w = (w - banner_pad_x * 2.0).max(40.0);
        let banner_lines = self.text.wrap(banner_text, self.px(LOOK_BANNER), banner_inner_w * s, 4);
        let banner_shown: Vec<Shown> = banner_lines.iter().map(|l| self.text(gpu, l, LOOK_BANNER)).collect();
        let line_h = self.text(gpu, "Ag", LOOK_BANNER).h + 2.0;
        let banner_h = banner_pad_y * 2.0 + (banner_shown.len().max(1) as f32) * line_h - 2.0;
        let banner_r = Rect::new(x, y, w, banner_h);
        quads.push(Quad::rounded(round(banner_r.x), round(banner_r.y), round(banner_r.w), round(banner_r.h), round(6.0), t.cell, 1.0));
        quads.push(Quad::outline(round(banner_r.x), round(banner_r.y), round(banner_r.w), round(banner_r.h), round(6.0), one, 0.0, t.rule, 1.0));
        let mut by = banner_r.y + banner_pad_y;
        for shown in &banner_shown {
            self.put(&mut quads, shown, banner_r.x + banner_pad_x, by, t.ink2, 1.0);
            by += line_h;
        }
        y = banner_r.bottom() + 10.0;

        // 5. Footer geometry (reserved at bottom so body viewport stays clear).
        let foot_h = self.text(gpu, "Esc back · README.md", LOOK_FOOT).h + 14.0;
        let foot_y = (r.bottom() - foot_h).max(y + 24.0);
        let body_area = Rect::new(r.x, y, r.w, (foot_y - y).max(0.0));
        let body_w = (w - 10.0).clamp(60.0, NOTES_MAX_W);

        // 4. Scrollable Markdown body of `<dir>/README.md`.
        self.ensure_rules_cache(gpu, body_w, &t);
        let (scroll, scroll_max, missing, body_height) = {
            let pane = self.docs.rules.as_mut().expect("rules_pane open");
            let cache = pane.cache.as_ref().expect("just cached");
            pane.scroll_max = (cache.height + 12.0 - body_area.h).max(0.0);
            if pane.scroll_to_end {
                pane.scroll = pane.scroll_max;
                pane.scroll_to_end = false;
            }
            pane.scroll = pane.scroll.clamp(0.0, pane.scroll_max);
            (pane.scroll, pane.scroll_max, cache.missing, cache.height)
        };

        let mut body_quads = Vec::new();
        let mut links = Vec::new();
        if missing {
            let empty_lines = self.text.wrap(EMPTY_MSG, self.px(LOOK_BANNER), body_w * s, 3);
            let mut ey = body_area.y + 4.0;
            for line in &empty_lines {
                let shown = self.text(gpu, line, LOOK_BANNER);
                self.put(&mut body_quads, &shown, x, ey, t.ink2, 1.0);
                ey += shown.h + 2.0;
            }
        } else {
            let pieces_len = self.docs.rules.as_ref().and_then(|p| p.cache.as_ref()).map_or(0, |c| c.pieces.len());
            let top = body_area.y + 2.0 - scroll;
            for at in 0..pieces_len {
                let (py, ph) = {
                    let p = &self.docs.rules.as_ref().expect("open").cache.as_ref().expect("cached").pieces[at];
                    (top + p.y, p.shown.h)
                };
                if py + ph > body_area.y && py < body_area.bottom() {
                    let parts = {
                        let p = &self.docs.rules.as_ref().expect("open").cache.as_ref().expect("cached").pieces[at];
                        Self::piece_parts(p)
                    };
                    self.draw_piece_parts(&mut body_quads, parts, x, py, body_area, &mut links);
                }
            }
        }
        quads.extend(body_quads.into_iter().map(|q| clip_to(q, body_area, s)));

        if scroll_max > 0.5 {
            let bar_glass = Rect::new(body_area.x, body_area.y, body_area.w - 2.0, body_area.h);
            let content_h = (body_height + 12.0).max(body_area.h + scroll_max);
            quads.extend(
                scrollbar_quads(bar_glass, content_h, scroll, s, &t, true)
                    .into_iter()
                    .map(|q| clip_to(q, body_area, s)),
            );
        }

        // Draw footer.
        self.solid(&mut quads, Rect::new(r.x, foot_y, r.w, 1.0), t.rule, 1.0);
        let (foot_txt, _) = self.fitted(gpu, "Esc back · README.md", LOOK_FOOT, w);
        self.put(&mut quads, &foot_txt, x, foot_y + (foot_h - foot_txt.h) * 0.5, t.ink2, 1.0);

        if let Some(pane) = self.docs.rules.as_mut() {
            pane.back_rect = Some(back_r);
            pane.open_rect = Some(open_r);
            pane.links = links;
        }
        quads
    }

    fn ensure_rules_cache(&mut self, gpu: &Gpu, body_w: f32, t: &Theme) {
        let width_px = (body_w * self.scale) as u32;
        if self.docs.rules.as_ref().and_then(|p| p.cache.as_ref()).is_some_and(|c| c.width_px == width_px) {
            return;
        }
        let raw = std::fs::read_to_string(self.dir.join("README.md")).ok();
        let trimmed = raw.as_deref().map(str::trim).unwrap_or("");
        let missing = trimmed.is_empty();
        let (pieces, height) = if missing {
            (Vec::new(), 0.0)
        } else {
            let (marked, targets) = wiki::marked(&self.graph, trimmed);
            let pieces = self.note_pieces(gpu, &marked, body_w, NOTES_SIZE, &Theme { fg: t.notes, ..t.clone() }, &targets);
            let height = pieces.last().map(|p| p.y + p.shown.h).unwrap_or(0.0);
            (pieces, height)
        };
        if let Some(pane) = self.docs.rules.as_mut() {
            pane.cache = Some(RulesCache { width_px, pieces, height, missing });
        }
    }
}
