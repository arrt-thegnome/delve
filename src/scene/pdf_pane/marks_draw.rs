//! The reader's highlights on the page (10.2e-2b-2): each one found on a
//! page in view, a tint over each line its characters touch (`rows`) in
//! the theme's `highlight` at `HIGHLIGHT_ALPHA`, multiplied into the page
//! (`Quad::multiply`) so its print stays black, and a 2 px line along the
//! line's foot in `highlight_edge`, placed through the page's own mapping
//! as the selection is (`select.rs`). `draw.rs` draws them after the
//! pages' pictures and before the selection, clipped to the column.
//! Overlapping highlights each draw, so their tints stack. And what the
//! reader says of the ones not found: the head line's count while their
//! page is at the top, and Just changed once a page while the PDF is open.

use super::super::Scene;
use super::draw::PAPER;
use super::glyphs::rows;
use super::Pane;
use crate::gpu::Quad;
use crate::theme::{contrast, marked, Rgb, Theme, HIGHLIGHT_ALPHA};

/// Outline colour for a selected highlight on white paper: the first of
/// `focus`, `accent_bright`, `link`, `highlight_edge` with at least 3:1
/// contrast against both `PAPER` and the multiplied highlight tint.
pub(super) fn selected_outline(t: &Theme) -> Rgb {
    let tinted = marked(t.highlight, HIGHLIGHT_ALPHA, PAPER);
    [t.focus, t.accent_bright, t.link, t.highlight_edge].into_iter().find(|&c| contrast(c, PAPER) >= 3.0 && contrast(c, tinted) >= 3.0).unwrap_or(t.highlight_edge)
}

/// How many characters of a quote Just changed shows.
const QUOTE_SHOWN: usize = 40;

impl Pane {
    /// What the head line adds for page `page`'s highlights not found:
    /// " · 1 highlight not found", " · N highlights not found", or nothing.
    pub(in crate::scene) fn missing_words(&self, page: usize) -> String {
        self.missing_words_spread(page, false)
    }

    /// What the head line or cover top bar adds for `page` (and `page + 1`
    /// when `spread` is active) highlights not found.
    pub(in crate::scene) fn missing_words_spread(&self, page: usize, spread: bool) -> String {
        let mut count = self.marks.missing(page).len();
        if spread && page < self.sizes.len() {
            count += self.marks.missing(page + 1).len();
        }
        match count {
            0 => String::new(),
            1 => " · 1 highlight not found".into(),
            n => format!(" · {n} highlights not found"),
        }
    }

    /// Just changed's one line for pages `pages`' highlights not found:
    /// the count, and the first's place as saved, quote and line in the
    /// file; with more than one page, how many, and the first named as
    /// "first on". None: every one was found.
    pub(super) fn missing_line(&self, pages: &[usize]) -> Option<String> {
        let page = *pages.iter().find(|p| !self.marks.missing(**p).is_empty())?;
        let (line, quote) = self.marks.missing(page).first()?;
        let place = self.marks.saved_place(*line).unwrap_or_else(|| delve::highlights::place(page, self.label(page)));
        let n: usize = pages.iter().map(|p| self.marks.missing(*p).len()).sum();
        let count = if n == 1 { "1 highlight".to_string() } else { format!("{n} highlights") };
        let on = match pages.iter().filter(|p| !self.marks.missing(**p).is_empty()).count() {
            1 => format!("on {place}"),
            m => format!("on {m} pages, first on {place}"),
        };
        let head: String = quote.chars().take(QUOTE_SHOWN).collect();
        let more = if quote.chars().count() > QUOTE_SHOWN { "…" } else { "" };
        let file = format!("{}/{}.md", delve::highlights::FOLDER, self.name);
        Some(format!("{count} not found {on}: \"{}{more}\" ({file} line {line})", head.trim_end()))
    }
}

impl Scene {
    /// Pages `from..=to`'s found highlights over their words, physical px:
    /// per highlight in file order, per line, a tint and its underline.
    pub(super) fn pdf_highlight_quads(&self, s: f32, (from, to): (usize, usize)) -> Vec<Quad> {
        let Some(pane) = self.pdf_pane.pane.as_ref() else { return Vec::new() };
        let (tint, edge, focus) = (self.theme.highlight, self.theme.highlight_edge, selected_outline(&self.theme));
        let claim_dot = super::mark_extract::claim_dot_color(&self.theme);
        let u = (2.0 * s).round().max(1.0);
        let dot = (4.0 * s).round().max(2.0);
        let gap = (3.0 * s).round().max(1.0);
        let mut quads = Vec::new();
        for page in from..=to {
            if pane.marks.found(page).is_empty() {
                continue;
            }
            let (Some((_, r)), Some(glyphs)) = (self.pdf_page_box(page), pane.chars.get(&page)) else { continue };
            let px = [(r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round()];
            let picked_line = pane.marks.picked.as_ref().filter(|p| p.page == page).map(|p| p.line);
            let mut picked_outlines = Vec::new();
            for (line, at) in pane.marks.found_with_lines(page) {
                let is_picked = picked_line == Some(line);
                let mark = pane.marks.by_line(line);
                let has_note = !is_picked && mark.and_then(|h| h.note()).is_some();
                let has_claim = !is_picked && mark.and_then(|h| h.claim()).is_some_and(|id| self.graph.get(id).is_some());
                for (ri, row) in rows(glyphs.get(at.clone()).unwrap_or_default()).into_iter().enumerate() {
                    let [x, y, w, h] = pane.place(page, px, row);
                    // Multiplied, as a marker: the print under it stays
                    // black under any number of tints (a plain tint over
                    // the page's picture greys it).
                    quads.push(Quad::solid(x, y, w, h, tint, HIGHLIGHT_ALPHA).multiply());
                    if is_picked {
                        picked_outlines.push(Quad::outline(x, y, w, h, 0.01, u, 0.0, focus, 1.0));
                    } else {
                        quads.push(Quad::solid(x, y + h - u, w, u, edge, 1.0));
                        if ri == 0 && (has_note || has_claim) {
                            let dx = (x + w + gap).min(px[0] + px[2] - dot).max(px[0]);
                            let dy = (y + (h - dot) / 2.0).clamp(px[1], (px[1] + px[3] - dot).max(px[1]));
                            match (has_note, has_claim) {
                                (true, true) if x + w + gap + 2.0 * dot + gap <= px[0] + px[2] => {
                                    quads.push(Quad::solid(dx, dy, dot, dot, edge, 1.0));
                                    quads.push(Quad::solid(dx + dot + gap, dy, dot, dot, claim_dot, 1.0));
                                }
                                (true, true) => {
                                    let top_y = (dy - dot * 0.6).max(px[1]);
                                    let bot_y = (top_y + dot + (1.0 * s).round().max(1.0)).min((px[1] + px[3] - dot).max(px[1]));
                                    quads.push(Quad::solid(dx, top_y, dot, dot, edge, 1.0));
                                    quads.push(Quad::solid(dx, bot_y, dot, dot, claim_dot, 1.0));
                                }
                                (true, false) => quads.push(Quad::solid(dx, dy, dot, dot, edge, 1.0)),
                                (false, true) => quads.push(Quad::solid(dx, dy, dot, dot, claim_dot, 1.0)),
                                (false, false) => {}
                            }
                        }
                    }
                }
            }
            quads.extend(picked_outlines);
        }
        quads
    }

    /// Just changed names each page's highlights not found once while
    /// the PDF is open, as that page's characters come (or the file is
    /// read again), after the reader's greeting (which would cover it):
    /// one line for every page not named yet, since a second `say` would
    /// cover the first (`pdf_receive` tells once a poll).
    pub(super) fn pdf_missing_tell(&mut self) {
        let Some(pane) = self.pdf_pane.pane.as_mut().filter(|p| !p.greet) else { return };
        let pages = pane.marks.untold();
        for page in &pages {
            pane.marks.told_page(*page);
        }
        if let Some(line) = pane.missing_line(&pages) {
            self.say(line, false);
        }
    }
}
