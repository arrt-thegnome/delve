//! Drawing the reader: the head line (the title, and `p. LABEL · N of M`
//! for the page at the top of the view), a rule, and the column of pages
//! clipped under it: each page white paper in a 1 px frame, its pixels
//! once they land, until then "p. LABEL" small in the middle of the paper
//! at the same rect, so nothing moves when they do. In the notes' place,
//! or a box over the map in a window with no side panel.

use std::collections::HashMap;

use super::super::health_draw::clip_to;
use super::super::*;
use super::column::{HEAD_H, MARGIN};
use super::Pane;

const LOOK_TITLE: Look = Look::read(15.0).bold();
const LOOK_PLACE: Look = Look::data(13.0);
const LOOK_LABEL: Look = Look::data(13.0);
/// The paper a page is drawn on, and the label's ink on it (a PDF's page
/// is white whatever the theme; its ink is the mock-up's paper ink 2).
pub const PAPER: Rgb = [0xff, 0xff, 0xff];
pub const PAPER_INK: Rgb = [0x4a, 0x4f, 0x68];

impl Scene {
    /// The reader in the notes' place.
    pub(in crate::scene) fn pdf_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let r = self.layout.notes;
        let mut quads = self.look().pane(&self.ctx(), r);
        self.note_links.clear();
        self.source_rows.clear();
        quads.extend(self.pdf_page(gpu, r));
        quads
    }

    /// The reader as a box over the map, in a window with no side panel.
    pub(in crate::scene) fn pdf_box_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        if self.layout.side.is_some() || !self.pdf_open() {
            return Vec::new();
        }
        let r = self.health_box_rect();
        let veil = (self.size.0, (self.layout.panel.y * self.scale).round());
        let mut quads = self.look().modal(&self.ctx(), r, veil);
        quads.extend(self.pdf_page(gpu, r));
        quads
    }

    /// The head line and the column in `r`; asks the worker for the pages
    /// in view and one each side, at the width they draw at now.
    fn pdf_page(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        let mut quads = Vec::new();
        self.pdf_fit_width();
        let (Some(col), Some((tops, view_h))) = (self.pdf_column(), self.pdf_geometry()) else { return quads };
        let t = self.theme.clone();
        let s = self.scale;
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return quads };
        let top = pane.top_page(&tops);
        // (With the count of the top page's highlights not found.)
        let (title, place, going) = (pane.title().to_string(), format!("{}{}", pane.place_words(top), pane.missing_words(top)), pane.goto.is_some());
        let read = match Pane::scroll_max(&tops) {
            most if most > 0.5 => (pane.scroll / most).clamp(0.0, 1.0),
            _ => 1.0,
        };
        // The head line: the title at the left, where it is at the right
        // (or G's box, in the right half).
        let (x, hw) = (r.x + MARGIN, (r.w - 2.0 * MARGIN).max(40.0));
        let place = self.text(gpu, &place, LOOK_PLACE);
        let right = if going { hw / 2.0 } else { place.w };
        let (title, _) = self.fitted(gpu, &title, LOOK_TITLE, (hw - right - 16.0).max(40.0));
        let y = r.y + (HEAD_H - title.h) / 2.0;
        self.put(&mut quads, &title, x, y, t.ink, 1.0);
        if going {
            quads.extend(self.pdf_goto_quads(gpu, Rect::new(x + hw / 2.0, r.y + 7.0, hw / 2.0, HEAD_H - 16.0)));
        } else {
            self.put(&mut quads, &place, x + hw - place.w, y + (title.h - place.h) / 2.0, t.ink2, 1.0);
        }
        // The read progress along the band's foot: filled as far down the
        // book as the view is, the rest in the edge colour.
        let (fill, rest) = progress_colours(&t);
        self.solid(&mut quads, Rect::new(r.x, r.y + HEAD_H - 2.0, r.w, 2.0), rest, 1.0);
        if read * r.w * s >= 0.5 {
            self.solid(&mut quads, Rect::new(r.x, r.y + HEAD_H - 2.0, r.w * read, 2.0), fill, 1.0);
        }
        if let Some(bar) = self.pdf_find_bar_rect() {
            quads.extend(self.pdf_find_bar_quads(gpu, bar));
        }
        quads.extend(self.pdf_column_quads(gpu, col, &tops, view_h));
        quads
    }

    /// The scrolling pages in `col` (1-page or 2-page spread), highlights,
    /// selection, clipped to `col`, and the worker request for pages in view
    /// plus one row each side. Shared by the side pane and `Cover::Pdf`.
    pub(in crate::scene) fn pdf_column_quads(&mut self, gpu: &Gpu, col: Rect, tops: &[f32], view_h: f32) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let most = gpu.max_side();
        let spread = self.pdf_spread_active();
        let fit = self.pdf_fit_w(col, spread);
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return Vec::new() };
        let w = pane.pages_w(fit);
        let Some(view) = pane.in_view(tops, w, view_h) else { return Vec::new() };
        let pad = if spread { 2 } else { 1 };
        let near = (view.0.saturating_sub(pad).max(1), (view.1 + pad).min(tops.len()));
        let widths: HashMap<usize, u32> = (near.0..=near.1).map(|p| (p, pane.device_w(p, w, s, most))).collect();
        let order = (view.0..=view.1).chain((near.0..view.0).chain(view.1 + 1..=near.1));
        let want: Vec<(usize, u32)> = order.map(|p| (p, widths[&p])).filter(|(p, dw)| !pane.failed.contains_key(p) && pane.cache.pages.get(p).is_none_or(|k| k.width != *dw)).collect();
        let pages: Vec<([f32; 4], Result<Picture, String>)> = (view.0..=view.1)
            .filter_map(|page| {
                let (_, pr) = self.pdf_page_box(page)?;
                let rect = [(pr.x * s).round(), (pr.y * s).round(), (pr.w * s).round(), (pr.h * s).round()];
                Some((rect, pane.cache.pages.get(&page).map(|k| k.picture.clone()).ok_or_else(|| Self::pdf_paper_words(pane, page))))
            })
            .collect();
        let mut drawn = Vec::new();
        let line = s.max(1.0).round();
        for ([px, py, pw, ph], shows) in pages {
            drawn.push(Quad::outline(px - line, py - line, pw + 2.0 * line, ph + 2.0 * line, 0.01, line, 0.0, t.cell_edge, 1.0));
            match shows {
                Ok(picture) => drawn.push(Quad::picture(px, py, pw, ph, &picture, crate::theme::NO_TINT, 1.0)),
                Err(words) => {
                    drawn.push(Quad::solid(px, py, pw, ph, PAPER, 1.0));
                    let shown = self.text(gpu, &words, LOOK_LABEL);
                    self.put(&mut drawn, &shown, (px + pw / 2.0) / s - shown.w / 2.0, (py + ph / 2.0) / s - shown.h / 2.0, PAPER_INK, 1.0);
                }
            }
        }
        drawn.extend(self.pdf_highlight_quads(s, view));
        drawn.extend(self.pdf_find_match_quads(s, view));
        drawn.extend(self.pdf_selection_quads(s));
        let pages_clip = self.pdf_pages_clip(col);
        let mut quads: Vec<Quad> = drawn.into_iter().map(|q| clip_to(q, pages_clip, s)).collect();
        quads.extend(self.pdf_strip_quads(gpu, col));
        if let Some(pane) = self.pdf_pane.pane.as_mut() {
            pane.near = near;
            pane.widths = widths;
        }
        self.pdf_ask(want);
        quads
    }

    /// The words on a page not landed yet: "p. LABEL", or its number;
    /// "· didn't draw" after one PDFium couldn't draw.
    fn pdf_paper_words(pane: &Pane, page: usize) -> String {
        let page_words = match pane.label(page) {
            Some(label) => format!("p. {label}"),
            None => page.to_string(),
        };
        if pane.failed.contains_key(&page) { format!("{page_words} · didn't draw") } else { page_words }
    }
}

/// The read progress line's fill (a mark colour) and its rest (the
/// edge colour).
pub(in crate::scene) fn progress_colours(t: &crate::theme::Theme) -> (Rgb, Rgb) {
    (t.accent_bright, t.cell_edge)
}

/// The ground a box over the map draws on in `t`'s look (`Look::modal`:
/// the bench, or the rig's terminal glass), for the reader's and the Files
/// pane's contrast checks, and the selection's underline (`select::marks`).
pub(crate) fn box_ground(t: &crate::theme::Theme) -> Rgb {
    match t.look {
        crate::looks::Style::Default | crate::looks::Style::LivingGarden => t.bench,
        crate::looks::Style::SiliconRig => t.rig.mat.term,
    }
}

/// The reader's words and marks in `t`: (what, ratio, needed). The head
/// line 4.5:1 on the grounds the pane sits on (the bench, the terminal's
/// glass, the box over the map's); the page labels 4.5:1 on the paper;
/// the page frame and the progress line 3:1 on the pane's grounds; G's
/// box's words 4.5:1 on its bench, its edge 3:1 on the pane's grounds;
/// the selection's underline 3:1 on the paper and the pane's grounds, and
/// black print 4.5:1 under its tint on the paper; the highlight's
/// (`Theme::highlight_checks`): its line 3:1 on the paper, black print
/// under one tint, two, and one or two with the selection's, and its tint
/// apart from the selection's. The tints multiply into the page
/// (`Quad::multiply`), so each mix is taken in linear light.
#[cfg(test)]
pub(crate) fn contrasts(t: &crate::theme::Theme) -> Vec<(String, f32, f32)> {
    use crate::theme::contrast;
    // A PDF's usual body text, the darkest a selection's tint must keep
    // readable.
    const PRINT: Rgb = [0, 0, 0];
    let (fill, rest) = progress_colours(t);
    let (tint, line) = super::select::marks(t);
    let a = super::super::text_select::SELECTION_ALPHA;
    // Multiplied into the page in linear light, as the GPU draws it.
    let marked = |under: Rgb| crate::theme::marked(tint, a, under);
    let mut out = vec![("words: a page's label on its paper".to_string(), contrast(PAPER_INK, PAPER), 4.5)];
    out.push(("mark: the selection's underline on white paper".into(), contrast(line, PAPER), 3.0));
    out.push(("words: black text under the selection's tint".into(), contrast(marked(PRINT), marked(PAPER)), 4.5));
    out.extend(t.highlight_checks());
    for (ground, gname) in [(t.bench, "bench"), (t.screen, "screen"), (box_ground(t), "the box over the map")] {
        out.push((format!("mark: the selection's underline on {gname}"), contrast(line, ground), 3.0));
    }
    for (ground, gname) in [(t.bench, "bench"), (t.screen, "screen"), (box_ground(t), "the box over the map")] {
        out.push((format!("words: title on {gname}"), contrast(t.ink, ground), 4.5));
        out.push((format!("words: p. LABEL · N of M on {gname}"), contrast(t.ink2, ground), 4.5));
        out.push((format!("mark: the page frame on {gname}"), contrast(t.cell_edge, ground), 3.0));
        out.push((format!("mark: the read progress on {gname}"), contrast(fill, ground), 3.0));
        out.push((format!("mark: the progress line's rest on {gname}"), contrast(rest, ground), 3.0));
        out.push((format!("mark: G's box's edge on {gname}"), contrast(t.accent_bright, ground), 3.0));
    }
    out.push(("words: G's box's Go to p.".into(), contrast(t.ink2, t.bench), 4.5));
    out.push(("words: G's box's text".into(), contrast(t.fg_bright, t.bench), 4.5));
    out.push(("words: G's box's hint".into(), contrast(t.muted, t.bench), 4.5));
    let outline = super::marks_draw::selected_outline(t);
    let hl_paper = crate::theme::marked(t.highlight, crate::theme::HIGHLIGHT_ALPHA, PAPER);
    out.push(("mark: selected highlight outline on white paper".into(), contrast(outline, PAPER), 3.0));
    out.push(("mark: selected highlight outline over highlight tint".into(), contrast(outline, hl_paper), 3.0));
    let sg = super::mark_pick::strip_ground(t);
    out.push(("words: highlight strip quote on strip ground".into(), contrast(t.ink, sg), 4.5));
    out.push(("words: highlight strip note and hint on strip ground".into(), contrast(t.ink2, sg), 4.5));
    out.push(("mark: highlight strip top rule on strip ground".into(), contrast(t.cell_edge, sg), 3.0));
    out.push(("mark: highlight note box edge on strip ground".into(), contrast(t.accent_bright, sg), 3.0));
    out.push(("words: highlight note box text".into(), contrast(t.fg_bright, t.bench), 4.5));
    out.push(("words: highlight note box placeholder".into(), contrast(t.muted, t.bench), 4.5));
    let sc = super::mark_extract::strip_claim_color(t);
    out.push(("words: highlight strip claim link on strip ground".into(), contrast(sc, sg), 4.5));
    let cd = super::mark_extract::claim_dot_color(t);
    out.push(("mark: extracted highlight claim dot on white paper".into(), contrast(cd, PAPER), 3.0));
    out.extend(super::find_draw::contrasts(t));
    out
}
