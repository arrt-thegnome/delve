//! The chosen file's preview (10.2b-3), at the Files pane's top (the
//! mock-up's `.pv`): its type mark drawn large (a picture shows itself
//! small instead, from the inline pictures' cache), its name, `TYPE ·
//! SIZE`, `Added DATE` (when it last changed, never after the clock a shot
//! pins) and who uses it. A PDF shows its mark until 10.2's reader gives
//! it a first page. A web page's kept copy says what it's a copy of. In a
//! short window it drops out, so the rows keep their room (`files_share`).

use std::time::{SystemTime, UNIX_EPOCH};

use super::super::file_chips::{kind_of, size_words};
use super::super::file_pictures::draws_as_picture;
use super::super::*;
use super::draw::kind_words;
use super::Row;

const LOOK_PV_NAME: Look = Look::read(14.0).bold();
const LOOK_PV_FACT: Look = Look::data(13.0);
/// The art's column: the large mark, or the picture at most this big.
const ART_W: f32 = 96.0;
const ART_H: f32 = 72.0;
/// The large mark is the row's mark this many times over.
const ART_MARK: f32 = 2.0;
const GAP: f32 = 14.0;
pub(super) const PAD: f32 = 12.0;
/// The name wraps to this many lines at most (then ends in "…").
const NAME_LINES: usize = 2;

/// (The web reader's keep strip says its day with them too.)
pub(in crate::scene) const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "Added Nov 27 2026": the day `modified` falls on here, never after the
/// clock (a shot's pinned day: its fixture's files were just written).
pub(super) fn added_words(modified: Option<SystemTime>) -> Option<String> {
    let secs = modified?.duration_since(UNIX_EPOCH).ok()?.as_secs().min(crate::clock::wall());
    let (y, m, d) = crate::clock::civil((secs as i64 + crate::clock::local_offset()).div_euclid(86_400));
    Some(format!("Added {} {d} {y}", MONTHS[(m as usize).clamp(1, 12) - 1]))
}

/// Who uses it, in words.
pub(super) fn used_words(row: &Row) -> String {
    let n = row.pages.len();
    match (n, row.highlights) {
        (0, Some(h)) => return format!("Not used by any page · kept by its {h} highlight{}", if h == 1 { "" } else { "s" }),
        (0, None) => return "Not used by any page".into(),
        _ => {}
    }
    let pages = if n == 1 { "1 page".to_string() } else { format!("{n} pages") };
    match (row.as_file, row.in_text) {
        (true, true) => format!("Used by {pages}, as a file and in the text"),
        (true, false) if n == 1 => format!("Used by {pages}, as its file"),
        (true, false) => format!("Used by {pages}, as their file"),
        (false, _) => format!("Used by {pages}, in the text"),
    }
}

/// The facts under the name, a line each: what and how big (and when it
/// came, on the same line: every line here is one the rows don't get),
/// then who uses it (a kept copy no page uses says what it's a copy of
/// instead: `files_copy_lines`).
fn facts(row: &Row) -> Vec<String> {
    let (letter, ext) = kind_of(&row.name);
    let mut first = format!("{} · {}", kind_words(letter, ext), size_words(row.size));
    if let Some(added) = added_words(row.modified) {
        first = format!("{first} · {added}");
    }
    let mut out = vec![first];
    if !row.pages.is_empty() || row.copies.is_empty() {
        out.push(used_words(row));
    }
    out
}

impl Scene {
    /// The facts as drawn in `text_w`, each wrapped to two lines where it's
    /// narrow.
    fn files_fact_lines(&mut self, row: &Row, text_w: f32) -> Vec<String> {
        let (look, max) = (self.px(LOOK_PV_FACT), text_w * self.scale);
        let mut out: Vec<String> = facts(row).iter().flat_map(|f| self.text.wrap(f, look, max, 2)).collect();
        out.extend(self.files_copy_lines(row, LOOK_PV_FACT, max));
        out
    }

    /// The preview's height in a pane `w` wide (its rule under it
    /// included): the tallest any of the pane's rows needs, so the list
    /// under it holds still whichever row is chosen. Found once per rows,
    /// width and reading size.
    pub(super) fn files_preview_h(&mut self, gpu: &Gpu, w: f32) -> f32 {
        let key = [w.to_bits(), self.scale.to_bits(), self.logical_size(LOOK_PV_FACT).to_bits()];
        let Some(pane) = self.files_pane.as_ref() else { return 0.0 };
        if let Some((at, h)) = pane.preview_h {
            if at == key {
                return h;
            }
        }
        let rows = pane.rows.clone();
        let h = rows.iter().map(|row| self.files_preview_own_h(gpu, row, w)).fold(0.0, f32::max);
        if let Some(pane) = self.files_pane.as_mut() {
            pane.preview_h = Some((key, h));
        }
        h
    }

    /// `row`'s preview at its own height.
    fn files_preview_own_h(&mut self, gpu: &Gpu, row: &Row, w: f32) -> f32 {
        let text_w = (w - ART_W - GAP).max(40.0);
        let name_lines = self.text.wrap(&row.name, self.px(LOOK_PV_NAME), text_w * self.scale, NAME_LINES).len().max(1) as f32;
        let name_h = self.text(gpu, "Ag", LOOK_PV_NAME).h + 2.0;
        let fact_h = self.text(gpu, "Ag", LOOK_PV_FACT).h + 3.0;
        let fact_lines = self.files_fact_lines(row, text_w).len();
        let words = name_lines * name_h + 4.0 + fact_lines as f32 * fact_h;
        let art = if draws_as_picture(&row.name) { ART_H } else { 26.0 * ART_MARK };
        PAD + words.max(art) + PAD + 1.0
    }

    /// The preview of `row` in `r` with `pad` above and below it (as
    /// `files_share` said), its rule at the foot.
    pub(super) fn files_preview_quads(&mut self, gpu: &Gpu, row: &Row, r: Rect, pad: f32) -> Vec<Quad> {
        let Rect { x, y, w, h } = r;
        let t = self.theme.clone();
        let mut quads = Vec::new();
        let (letter, _) = kind_of(&row.name);
        let art = Rect::new(x, y + pad, ART_W, h - pad * 2.0 - 1.0);
        // A picture shows itself (once decoded; a box of its size till
        // then); one that can't be read, and every other file, its mark.
        let shown = draws_as_picture(&row.name) && self.preview_picture(gpu, &mut quads, &row.name, art);
        if !shown {
            let col = Rect::new(art.x, art.y, art.w, (26.0 * ART_MARK).min(art.h));
            self.files_mark(gpu, &mut quads, letter, row.unnamed(), col, ART_MARK);
        }
        let tx = x + ART_W + GAP;
        let text_w = (w - ART_W - GAP).max(40.0);
        let mut ty = y + pad;
        // (Wrapped at spaces; a line too long ends in "…".)
        for line in self.text.wrap(&row.name, self.px(LOOK_PV_NAME), text_w * self.scale, NAME_LINES) {
            let words = self.text(gpu, &line, LOOK_PV_NAME);
            self.put(&mut quads, &words, tx, ty, t.ink, 1.0);
            ty += words.h + 2.0;
        }
        ty += 4.0;
        for line in self.files_fact_lines(row, text_w) {
            let words = self.text(gpu, &line, LOOK_PV_FACT);
            self.put(&mut quads, &words, tx, ty, t.ink2, 1.0);
            ty += words.h + 3.0;
        }
        self.solid(&mut quads, Rect::new(x, y + h - 1.0, w, 1.0), t.rule, 1.0);
        quads
    }
}
