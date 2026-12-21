//! Drawing the docked in-PDF `Ctrl+F` find bar and match highlights on pages (10.2c-4).

use super::super::text_input::{InputHit, InputStyle};
use super::super::Scene;
use super::column::HEAD_H;
use super::draw::PAPER;
use super::mark_pick::strip_ground;
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::text::Look;
use crate::theme::{contrast, marked, Rgb, Theme, HIGHLIGHT_ALPHA};

/// Docked find bar height in logical px (shifts `pdf_column()` down).
pub(super) const FIND_BAR_H: f32 = 38.0;
/// Multiplied tint opacity for inactive find matches.
pub(super) const FIND_ALPHA: f32 = 0.22;
/// Multiplied tint opacity for the active find match.
pub(super) const FIND_ACTIVE_ALPHA: f32 = 0.34;

const LOOK_BOX: Look = Look::data(13.0);
const LOOK_BADGE: Look = Look::data(12.0);
const PRINT: Rgb = [0, 0, 0];

/// Contrast-checked badge colour for `"No matches"` on `t.bench`: `t.alarm` if
/// >= 4.5:1 on `t.bench`, else `t.fg_bright`.
pub(super) fn find_miss_color(t: &Theme) -> Rgb {
    if contrast(t.alarm, t.bench) >= 4.5 { t.alarm } else { t.fg_bright }
}

/// Multiplied tint colour for find matches on white paper: first of
/// `[t.accent_bright, t.focus, t.link, t.highlight]` that keeps black print
/// >= 4.5:1 under `FIND_ACTIVE_ALPHA` both alone and over a saved highlight.
pub(super) fn find_match_tint(t: &Theme) -> Rgb {
    let ok = |tint: Rgb| {
        let on_paper = marked(tint, FIND_ACTIVE_ALPHA, PAPER);
        let on_print = marked(tint, FIND_ACTIVE_ALPHA, PRINT);
        let hl_paper = marked(t.highlight, HIGHLIGHT_ALPHA, PAPER);
        let hl_print = marked(t.highlight, HIGHLIGHT_ALPHA, PRINT);
        let both_paper = marked(tint, FIND_ACTIVE_ALPHA, hl_paper);
        let both_print = marked(tint, FIND_ACTIVE_ALPHA, hl_print);
        contrast(on_print, on_paper) >= 4.5 && contrast(both_print, both_paper) >= 4.5
    };
    [t.accent_bright, t.focus, t.link, t.highlight].into_iter().find(|&c| ok(c)).unwrap_or(t.highlight)
}

/// Active match outline (and inactive match underline) colour: first of
/// `[t.accent_bright, t.focus, t.link, t.highlight_edge]` with >= 3:1 contrast
/// against both `PAPER` and the multiplied active tint.
pub(super) fn find_active_outline(t: &Theme) -> Rgb {
    let active_tinted = marked(find_match_tint(t), FIND_ACTIVE_ALPHA, PAPER);
    [t.accent_bright, t.focus, t.link, t.highlight_edge]
        .into_iter()
        .find(|&c| contrast(c, PAPER) >= 3.0 && contrast(c, active_tinted) >= 3.0)
        .unwrap_or(t.highlight_edge)
}

/// Find bar and find match contrast checks appended to `pdf_pane::draw::contrasts`.
#[cfg(test)]
pub(super) fn contrasts(t: &Theme) -> Vec<(String, f32, f32)> {
    let sg = strip_ground(t);
    let tint = find_match_tint(t);
    let outline = find_active_outline(t);
    let miss = find_miss_color(t);
    let on_paper = marked(tint, FIND_ACTIVE_ALPHA, PAPER);
    let on_print = marked(tint, FIND_ACTIVE_ALPHA, PRINT);
    let hl_paper = marked(t.highlight, HIGHLIGHT_ALPHA, PAPER);
    let hl_print = marked(t.highlight, HIGHLIGHT_ALPHA, PRINT);
    let both_paper = marked(tint, FIND_ACTIVE_ALPHA, hl_paper);
    let both_print = marked(tint, FIND_ACTIVE_ALPHA, hl_print);
    vec![
        ("words: find bar input text".into(), contrast(t.fg_bright, t.bench), 4.5),
        ("words: find bar placeholder".into(), contrast(t.muted, t.bench), 4.5),
        ("words: find bar hit count badge".into(), contrast(t.ink, t.bench), 4.5),
        ("words: find bar searching badge".into(), contrast(t.ink2, t.bench), 4.5),
        ("words: find bar no matches badge".into(), contrast(miss, t.bench), 4.5),
        ("mark: find bar input border on strip ground".into(), contrast(t.accent_bright, sg), 3.0),
        ("mark: find bar bottom rule on strip ground".into(), contrast(t.cell_edge, sg), 3.0),
        ("words: black text under find match tint".into(), contrast(on_print, on_paper), 4.5),
        ("words: black text under find match tint over highlight".into(), contrast(both_print, both_paper), 4.5),
        ("mark: active find match outline on white paper".into(), contrast(outline, PAPER), 3.0),
        ("mark: active find match outline over active tint".into(), contrast(outline, on_paper), 3.0),
    ]
}

impl Scene {
    /// Height reserved above `pdf_column()` while the in-PDF find bar is open.
    pub(super) fn pdf_find_bar_height(&self) -> f32 {
        if self.pdf_finding() { FIND_BAR_H } else { 0.0 }
    }

    /// The docked find bar's bounding rectangle in logical px across the PDF
    /// column (to the right of the left rail in `Cover::Pdf`).
    pub(crate) fn pdf_find_bar_rect(&self) -> Option<Rect> {
        if !self.pdf_finding() {
            return None;
        }
        let r = self.pdf_rect()?;
        let head = if self.cover_has_pdf() { 2.0 } else { HEAD_H };
        Some(Rect::new(r.x, r.y + head, r.w, FIND_BAR_H))
    }

    /// Draws the docked in-PDF find bar across `bar` (called by `pdf_page` and `pdf_cover_quads`).
    pub(in crate::scene) fn pdf_find_bar_quads(&mut self, gpu: &Gpu, bar: Rect) -> Vec<Quad> {
        let (query, searching, total, active) = match self.pdf_pane.pane.as_ref().and_then(|p| p.search.as_ref()) {
            Some(f) => (f.query.clone(), f.searching, f.hits.len(), f.active),
            None => return Vec::new(),
        };
        let t = self.theme.clone();
        let s = self.scale;
        let round = |v: f32| (v * s).round();
        let mut quads = Vec::new();
        // Strip ground + 1 px bottom rule.
        self.solid(&mut quads, bar, strip_ground(&t), 1.0);
        self.solid(&mut quads, Rect::new(bar.x, bar.bottom() - 1.0, bar.w, 1.0), t.cell_edge, 1.0);

        // Rounded 4 px input well inside the strip.
        let pad_x = 12.0_f32.min((bar.w * 0.04).max(6.0));
        let well = Rect::new(bar.x + pad_x, bar.y + 5.0, (bar.w - 2.0 * pad_x).max(40.0), (bar.h - 10.0).max(20.0));
        quads.push(Quad::rounded(round(well.x), round(well.y), round(well.w), round(well.h), round(4.0), t.bench, 1.0));
        quads.push(Quad::outline(round(well.x), round(well.y), round(well.w), round(well.h), round(4.0), round(1.0).max(1.0), 0.0, t.accent_bright, 1.0));

        // Right-aligned status badge inside the well.
        let badge_info = if searching {
            let label = if total > 0 { format!("Searching… ({total})") } else { "Searching…".into() };
            Some((label, t.ink2))
        } else if !query.is_empty() {
            if total > 0 {
                Some((format!("{} / {total}", active.unwrap_or(0) + 1), t.ink))
            } else {
                Some(("No matches".into(), find_miss_color(&t)))
            }
        } else {
            None
        };
        let mut right_reserved = 8.0;
        if let Some((badge_text, badge_color)) = badge_info {
            let max_badge = (well.w * 0.44).max(48.0);
            let (badge, _) = self.fitted(gpu, &badge_text, LOOK_BADGE, max_badge);
            let bx = well.right() - 8.0 - badge.w;
            self.put(&mut quads, &badge, bx, well.y + (well.h - badge.h) / 2.0, badge_color, 1.0);
            right_reserved = badge.w + 18.0;
        }

        // TextInput inside the well.
        let text_x = well.x + 8.0;
        let avail_w = (well.w - 8.0 - right_reserved).max(24.0);
        let text_h = self.text(gpu, "Ag", LOOK_BOX).h;
        let ty = well.y + (well.h - text_h) / 2.0;
        let geom = InputHit { rect: well, clip: Rect::new(text_x, well.y + 2.0, avail_w, (well.h - 4.0).max(4.0)), text_x, avail_w, look: LOOK_BOX };
        let placeholder = {
            let full = "Find in PDF · Enter next · Esc close";
            let mid = "Find in PDF · Esc close";
            if self.text(gpu, full, LOOK_BOX).w + 8.0 <= avail_w {
                full
            } else if self.text(gpu, mid, LOOK_BOX).w + 8.0 <= avail_w {
                mid
            } else {
                "Find in PDF"
            }
        };
        let phys = self.px(LOOK_BOX);
        let Some(find) = self.pdf_pane.pane.as_mut().and_then(|p| p.search.as_mut()) else { return quads };
        find.input.sync_scroll(&mut self.text, phys, s, avail_w);
        let snap = find.input.clone();
        let style = InputStyle {
            look: LOOK_BOX,
            text_color: t.fg_bright,
            placeholder_color: t.muted,
            selection_color: t.text_selected,
            caret_color: t.accent_bright,
            caret_top: ty + 1.0,
            caret_h: (text_h - 2.0).max(12.0),
            text_y: Some(ty),
            placeholder_gap: 6.0,
            show_caret: true,
        };
        quads.extend(self.text_input_quads(gpu, &snap, &geom, placeholder, style));
        quads
    }

    /// Multiplied match tints and active match outline on visible pages `from..=to`.
    pub(super) fn pdf_find_match_quads(&self, s: f32, (from, to): (usize, usize)) -> Vec<Quad> {
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return Vec::new() };
        let Some(find) = pane.search.as_ref() else { return Vec::new() };
        if find.hits.is_empty() {
            return Vec::new();
        }
        let tint = find_match_tint(&self.theme);
        let outline = find_active_outline(&self.theme);
        let u1 = (1.0 * s).round().max(1.0);
        let u2 = (2.0 * s).round().max(1.0);
        let mut inactive = Vec::new();
        let mut active_quads = Vec::new();
        for (idx, hit) in find.hits.iter().enumerate() {
            if hit.page < from || hit.page > to {
                continue;
            }
            let Some((_, r)) = self.pdf_page_box(hit.page) else { continue };
            let px = [(r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round()];
            let is_active = find.active == Some(idx);
            for &b in &hit.boxes {
                let [x, y, w, h] = pane.place(hit.page, px, b);
                if is_active {
                    active_quads.push(Quad::solid(x, y, w, h, tint, FIND_ACTIVE_ALPHA).multiply());
                    active_quads.push(Quad::outline(x, y, w, h, 0.01, u2, 0.0, outline, 1.0));
                } else {
                    inactive.push(Quad::solid(x, y, w, h, tint, FIND_ALPHA).multiply());
                    inactive.push(Quad::solid(x, y + h - u1, w, u1, outline, 1.0));
                }
            }
        }
        inactive.extend(active_quads);
        inactive
    }
}
