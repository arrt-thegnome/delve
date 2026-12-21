//! Drawing the collapsible left rail (`Outline` and `Pages` tabs) for
//! `Cover::Pdf` (step 10.2d-2). All colours come from `Theme` (or
//! `pdf_pane::PAPER` / `PAPER_INK`); minimum readable font size is 12 px.

use std::collections::HashMap;

use super::rail::{active_outline_index, outline_ranges, RailHits, RAIL_HEAD_H, THUMB_W};
use super::RailTab;
use crate::gpu::{Gpu, Picture, Quad};
use crate::plex::Rect;
use crate::scene::health_draw::clip_to;
use crate::scene::pdf_pane;
use crate::scene::Scene;
use crate::text::Look;
use crate::theme::Theme;

const LOOK_TAB: Look = Look::read(12.5);
const LOOK_TAB_ON: Look = Look::read(12.5).bold();
const LOOK_ROW: Look = Look::read(13.0);
const LOOK_ROW_ON: Look = Look::read(13.0).bold();
const LOOK_META: Look = Look::data(12.0);

const PAD_X: f32 = 10.0;
const INDENT_STEP: f32 = 12.0;
const ROW_PAD_Y: f32 = 7.0;
const ROW_GAP: f32 = 4.0;
const THUMB_PAD_Y: f32 = 8.0;
const THUMB_GAP: f32 = 12.0;
const THUMB_FOOT_H: f32 = 24.0;

struct OutlineRow {
    idx: usize,
    title: String,
    depth: usize,
    page: Option<usize>,
    page_str: Option<String>,
    hl: usize,
}

struct ThumbEntry {
    page: usize,
    height: f32,
    picture: Option<Picture>,
    label: String,
    highlights: usize,
    needs: bool,
    active: bool,
}

impl Scene {
    /// Draws the collapsible left rail inside `rail`, updates `View::rail_hits`
    /// for clicks and hover, and asks the worker for visible thumbnails when on
    /// the `Pages` tab.
    pub(super) fn pdf_rail_quads(&mut self, gpu: &Gpu, rail: Rect, top_page: usize, spread: bool) -> Vec<Quad> {
        let mut quads = Vec::new();
        let t = self.theme.clone();
        let s = self.scale;
        let line = s.max(1.0).round();

        // Rail ground and 1 px right divider separating rail from reading desk.
        self.solid(&mut quads, rail, t.bench, 1.0);
        self.solid(&mut quads, Rect::new(rail.right() - 1.0, rail.y, 1.0, rail.h), t.cell_edge, 1.0);

        let total_pages = self.pdf_pane_ref().map_or(0, |p| p.page_count());
        let tab = self.pdf_rail_tab().unwrap_or(RailTab::Outline);
        let mut hits = RailHits::default();

        // Top tab bar: `Outline` | `Pages (N)`.
        let head = Rect::new(rail.x, rail.y, (rail.w - 1.0).max(0.0), RAIL_HEAD_H.min(rail.h));
        let half = head.w / 2.0;
        let tab_ol = Rect::new(head.x, head.y, half, head.h);
        let tab_pg = Rect::new(head.x + half, head.y, head.w - half, head.h);
        hits.tab_outline = Some(tab_ol);
        hits.tab_pages = Some(tab_pg);

        self.draw_rail_tab(&mut quads, gpu, tab_ol, "Outline", tab == RailTab::Outline, &t);
        let pages_label = format!("Pages ({total_pages})");
        self.draw_rail_tab(&mut quads, gpu, tab_pg, &pages_label, tab == RailTab::Pages, &t);
        self.solid(&mut quads, Rect::new(head.x, head.bottom() - 1.0, head.w, 1.0), t.cell_edge, 1.0);

        // Scrollable body below header.
        let body = Rect::new(rail.x, head.bottom(), (rail.w - 1.0).max(0.0), (rail.h - head.h).max(0.0));
        hits.body_rect = Some(body);

        let mut scroll = self.pdf_rail_scroll();
        match tab {
            RailTab::Outline => {
                self.pdf_clear_thumb_asks();
                let drawn = self.draw_rail_outline(gpu, body, &mut scroll, top_page, &t, &mut hits);
                quads.extend(drawn.into_iter().map(|q| clip_to(q, body, s)));
            }
            RailTab::Pages => {
                let drawn = self.draw_rail_pages(gpu, body, &mut scroll, top_page, spread, &t, line, &mut hits);
                quads.extend(drawn.into_iter().map(|q| clip_to(q, body, s)));
            }
        }

        if let Some(view) = self.pdf_cover_view_mut() {
            view.rail_scroll = scroll;
            view.rail_hits = hits;
        }
        quads
    }

    fn draw_rail_tab(&mut self, quads: &mut Vec<Quad>, gpu: &Gpu, r: Rect, label: &str, active: bool, t: &Theme) {
        let look = if active { LOOK_TAB_ON } else { LOOK_TAB };
        let colour = if active { t.ink_bright } else { t.ink2 };
        let (shown, _) = self.fitted(gpu, label, look, (r.w - 12.0).max(20.0));
        self.put(quads, &shown, r.x + (r.w - shown.w) / 2.0, r.y + (r.h - shown.h) / 2.0, colour, 1.0);
        if active {
            self.solid(quads, Rect::new(r.x + 8.0, r.bottom() - 3.0, (r.w - 16.0).max(0.0), 2.0), t.focus, 1.0);
        }
    }

    /// Outline tab: indented bookmark rows with right-aligned page labels and
    /// `N hl` badges, or a calm empty state with a clickable "Show Pages" button.
    /// Measures one row height up front, clamps `scroll` before drawing, and
    /// only shapes/rasterizes rows visible inside `body`.
    fn draw_rail_outline(&mut self, gpu: &Gpu, body: Rect, scroll: &mut f32, top_page: usize, t: &Theme, hits: &mut RailHits) -> Vec<Quad> {
        let mut out = Vec::new();
        let (count, total_pages) = match self.pdf_pane_ref() {
            Some(pane) => (pane.outline().len(), pane.page_count()),
            None => return out,
        };

        if count == 0 {
            *scroll = 0.0;
            let msg = self.text(gpu, "No outline in this PDF", LOOK_ROW);
            let mx = body.x + (body.w - msg.w) / 2.0;
            let my = body.y + 32.0;
            self.put(&mut out, &msg, mx, my, t.ink2, 1.0);
            if total_pages > 0 {
                let btn_label = self.text(gpu, "Show Pages", LOOK_TAB_ON);
                let bw = (btn_label.w + 24.0).min(body.w - 24.0);
                let bh = 30.0;
                let btn = Rect::new(body.x + (body.w - bw) / 2.0, my + msg.h + 14.0, bw, bh);
                self.solid(&mut out, btn, t.raised, 1.0);
                let s = self.scale;
                let line = s.max(1.0).round();
                out.push(Quad::outline((btn.x * s).round(), (btn.y * s).round(), (btn.w * s).round(), (btn.h * s).round(), 0.01, line, 0.0, t.focus, 1.0));
                self.put(&mut out, &btn_label, btn.x + (btn.w - btn_label.w) / 2.0, btn.y + (btn.h - btn_label.h) / 2.0, t.ink_bright, 1.0);
                hits.show_pages_btn = Some(btn);
            }
            hits.content_h = 100.0;
            return out;
        }

        let row_h = (self.text(gpu, "Ag", LOOK_ROW).h + 2.0 * ROW_PAD_Y).max(30.0);
        let step = row_h + ROW_GAP;
        hits.content_h = 8.0 + (count as f32) * step + 8.0;
        *scroll = scroll.clamp(0.0, hits.max_scroll());

        let first = ((*scroll - 8.0) / step).floor().max(0.0) as usize;
        let last = (((*scroll + body.h - 8.0) / step).ceil().max(0.0) as usize).min(count);
        let (active, visible): (Option<usize>, Vec<OutlineRow>) = match self.pdf_pane_ref() {
            Some(pane) => {
                let items = pane.outline();
                let active = active_outline_index(items, top_page);
                let ranges = outline_ranges(items, total_pages);
                let rows = (first..last)
                    .map(|idx| {
                        let it = &items[idx];
                        let page_str = it.page.map(|p| pane.page_label(p).map_or_else(|| format!("p. {p}"), |l| format!("p. {l}")));
                        let hl = ranges[idx].map_or(0, |(a, b)| pane.marks_count_range(a, b));
                        OutlineRow { idx, title: it.title.clone(), depth: it.depth, page: it.page, page_str, hl }
                    })
                    .collect();
                (active, rows)
            }
            None => return out,
        };

        let card_x = body.x + 6.0;
        let card_w = (body.w - 12.0).max(40.0);
        for row in visible {
            let is_active = active == Some(row.idx);
            let indent = (row.depth.min(3) as f32) * INDENT_STEP;
            let look = if is_active { LOOK_ROW_ON } else { LOOK_ROW };
            let title_x = card_x + PAD_X + indent;
            let ry = body.y + 8.0 + (row.idx as f32) * step - *scroll;
            let row_rect = Rect::new(card_x, ry, card_w, row_h);
            if ry + row_h <= body.y || ry >= body.bottom() {
                continue;
            }

            // Measure right-side metadata (`p. 11` and optional `3 hl`) for visible rows only.
            let page_shown = row.page_str.as_ref().map(|p| self.text(gpu, p, LOOK_META));
            let hl_shown = (row.hl > 0).then(|| {
                let s = format!("{} hl", row.hl);
                self.text(gpu, &s, LOOK_META)
            });
            let page_w = page_shown.as_ref().map_or(0.0, |pt| pt.w);
            let hl_w = hl_shown.as_ref().map_or(0.0, |ht| ht.w + 10.0);
            let right_w = page_w + if hl_w > 0.0 { hl_w + 6.0 } else { 0.0 };
            let title_max_w = (card_x + card_w - PAD_X - title_x - if right_w > 0.0 { right_w + 8.0 } else { 0.0 }).max(48.0);
            let (title_shown, _) = self.fitted(gpu, &row.title, look, title_max_w);

            if is_active {
                self.solid(&mut out, row_rect, t.raised, 1.0);
                self.solid(&mut out, Rect::new(row_rect.x, row_rect.y, 3.0, row_rect.h), t.focus, 1.0);
            }
            let ty = ry + (row_h - title_shown.h) / 2.0;
            self.put(&mut out, &title_shown, title_x, ty, if is_active { t.ink_bright } else { t.ink }, 1.0);

            // Draw right-aligned page label and highlight badge.
            let mut rx = card_x + card_w - PAD_X;
            if let Some(pt) = page_shown {
                rx -= pt.w;
                let col = if is_active { t.ink } else { t.ink2 };
                self.put(&mut out, &pt, rx, ry + (row_h - pt.h) / 2.0, col, 1.0);
                rx -= 6.0;
            }
            if let Some(ht) = hl_shown {
                let bw = ht.w + 10.0;
                let bh = (ht.h + 4.0).max(18.0);
                rx -= bw;
                let badge = Rect::new(rx, ry + (row_h - bh) / 2.0, bw, bh);
                self.draw_hl_badge(&mut out, badge, &ht, t);
            }
            if let Some(page) = row.page {
                if let Some(clipped) = intersect(row_rect, body) {
                    hits.items.push((clipped, page));
                }
            }
        }
        out
    }

    /// Pages tab: scrollable vertical column of page thumbnails with active
    /// focus rings, page labels, and `N hl` badges.
    #[allow(clippy::too_many_arguments)]
    fn draw_rail_pages(&mut self, gpu: &Gpu, body: Rect, scroll: &mut f32, top_page: usize, spread: bool, t: &Theme, line: f32, hits: &mut RailHits) -> Vec<Quad> {
        let mut out = Vec::new();
        let s = self.scale;
        let thumb_dw = ((THUMB_W * s).round().clamp(16.0, 512.0)) as u32;

        let entries: Vec<ThumbEntry> = match self.pdf_pane_ref() {
            Some(pane) => (1..=pane.page_count())
                .map(|page| {
                    let (pw, ph) = pane.page_size(page);
                    let height = (THUMB_W * ph / pw.max(1.0)).clamp(40.0, 260.0);
                    let picture = pane.thumb_picture(page);
                    let label = pane.page_label(page).map_or_else(|| format!("p. {page}"), |l| format!("p. {l}"));
                    let highlights = pane.marks_count_on(page);
                    let needs = !pane.thumb_failed(page) && !pane.thumb_has_width(page, thumb_dw);
                    let active = page == top_page || (spread && page == top_page + 1);
                    ThumbEntry { page, height, picture, label, highlights, needs, active }
                })
                .collect(),
            None => return out,
        };
        let total = entries.len();
        if total == 0 {
            *scroll = 0.0;
            return out;
        }

        let total_h: f32 = entries.iter().map(|e| THUMB_PAD_Y + e.height + THUMB_FOOT_H + THUMB_GAP).sum();
        hits.content_h = 10.0 + total_h + 8.0;
        *scroll = scroll.clamp(0.0, hits.max_scroll());

        let mut y = 10.0;
        let mut first_vis: Option<usize> = None;
        let mut last_vis: usize = 1;
        let card_x = body.x + 12.0;
        let card_w = (body.w - 24.0).max(THUMB_W);

        for entry in &entries {
            let card_h = THUMB_PAD_Y + entry.height + THUMB_FOOT_H;
            let cy = body.y + y - *scroll;
            let card = Rect::new(card_x, cy, card_w, card_h);
            if cy + card_h > body.y && cy < body.bottom() {
                if first_vis.is_none() {
                    first_vis = Some(entry.page);
                }
                last_vis = entry.page;

                if entry.active {
                    self.solid(&mut out, card, t.raised, 1.0);
                }
                let tx = card.x + (card.w - THUMB_W) / 2.0;
                let ty = card.y + THUMB_PAD_Y;
                let (px, py, pw, ph) = ((tx * s).round(), (ty * s).round(), (THUMB_W * s).round(), (entry.height * s).round());

                let (border_w, border_col) = if entry.active { (2.0 * line, t.focus) } else { (line, t.cell_edge) };
                out.push(Quad::outline(px - border_w, py - border_w, pw + 2.0 * border_w, ph + 2.0 * border_w, 0.01, border_w, 0.0, border_col, 1.0));
                match &entry.picture {
                    Some(picture) => out.push(Quad::picture(px, py, pw, ph, picture, crate::theme::NO_TINT, 1.0)),
                    None => {
                        out.push(Quad::solid(px, py, pw, ph, pdf_pane::PAPER, 1.0));
                        let placeholder = self.text(gpu, &entry.label, LOOK_META);
                        self.put(&mut out, &placeholder, tx + (THUMB_W - placeholder.w) / 2.0, ty + (entry.height - placeholder.h) / 2.0, pdf_pane::PAPER_INK, 1.0);
                    }
                }

                // Footer row under thumbnail: page label left, optional `N hl` badge right.
                let foot_y = ty + entry.height + 5.0;
                let hl_shown = (entry.highlights > 0).then(|| {
                    let hs = format!("{} hl", entry.highlights);
                    self.text(gpu, &hs, LOOK_META)
                });
                let badge_w = hl_shown.as_ref().map_or(0.0, |ht| ht.w + 10.0 + 6.0);
                let (lbl, _) = self.fitted(gpu, &entry.label, LOOK_META, (THUMB_W - badge_w).max(24.0));
                self.put(&mut out, &lbl, tx, foot_y, if entry.active { t.ink_bright } else { t.ink2 }, 1.0);
                if let Some(ht) = hl_shown {
                    let bw = ht.w + 10.0;
                    let bh = (ht.h + 4.0).max(18.0);
                    let badge = Rect::new(tx + THUMB_W - bw, foot_y - 2.0, bw, bh);
                    self.draw_hl_badge(&mut out, badge, &ht, t);
                }
                if let Some(clipped) = intersect(card, body) {
                    hits.items.push((clipped, entry.page));
                }
            }
            y += card_h + THUMB_GAP;
        }

        // Request visible thumbnails first, then 2 above and 2 below.
        let vis = (first_vis.unwrap_or(1), last_vis.max(first_vis.unwrap_or(1)));
        let near = (vis.0.saturating_sub(2).max(1), (vis.1 + 2).min(total));
        let widths: HashMap<usize, u32> = (near.0..=near.1).map(|p| (p, thumb_dw)).collect();
        let order = (vis.0..=vis.1).chain((near.0..vis.0).chain(vis.1 + 1..=near.1));
        let want: Vec<(usize, u32)> = order.filter(|p| entries[*p - 1].needs).map(|p| (p, thumb_dw)).collect();
        self.pdf_ask_thumbs(want, near, widths);
        out
    }

    fn draw_hl_badge(&mut self, out: &mut Vec<Quad>, r: Rect, label: &crate::scene::Shown, t: &Theme) {
        let s = self.scale;
        let line = s.max(1.0).round();
        self.solid(out, r, t.bench, 1.0);
        out.push(Quad::outline((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), 0.01, line, 0.0, t.focus, 1.0));
        self.put(out, label, r.x + (r.w - label.w) / 2.0, r.y + (r.h - label.h) / 2.0, t.ink, 1.0);
    }
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = a.right().min(b.right());
    let y1 = a.bottom().min(b.bottom());
    (x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// Contrast checks for the left rail across every theme (4.5:1 text, 3:1 marks).
#[cfg(test)]
pub(crate) fn contrasts(t: &Theme) -> Vec<(String, f32, f32)> {
    use crate::theme::contrast;
    vec![
        ("rail: active tab / title on bench".into(), contrast(t.ink_bright, t.bench), 4.5),
        ("rail: active row title on raised".into(), contrast(t.ink_bright, t.raised), 4.5),
        ("rail: active row page label on raised".into(), contrast(t.ink, t.raised), 4.5),
        ("rail: row title on bench".into(), contrast(t.ink, t.bench), 4.5),
        ("rail: inactive tab / page label on bench".into(), contrast(t.ink2, t.bench), 4.5),
        ("rail: badge text on bench".into(), contrast(t.ink, t.bench), 4.5),
        ("rail: divider / thumb frame on bench".into(), contrast(t.cell_edge, t.bench), 3.0),
        ("rail: active focus bar / ring / badge border on bench".into(), contrast(t.focus, t.bench), 3.0),
        ("rail: active focus bar / ring on raised".into(), contrast(t.focus, t.raised), 3.0),
    ]
}
