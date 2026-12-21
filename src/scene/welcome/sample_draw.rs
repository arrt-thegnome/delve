//! Sample library picker drawing inside `Choice::Sample` (step 10.9c):
//! two selectable tabs (`Digital gardens` default + `Cybernetics`),
//! preview card with styled chips, and destination path note.
#![allow(clippy::too_many_arguments)]

use delve::sample::SampleKind;

use super::draw::Lay;
use super::*;
use crate::theme::contrast;

const GARDENS_CHIPS: [(&str, bool); 6] = [
    ("Digital gardens", true),
    ("The garden and the stream", false),
    ("PERSON · Vannevar Bush", false),
    ("PERSON · Niklas Luhmann", false),
    ("WORK · As We May Think (1945)", false),
    ("OPEN QUESTION · Do note graphs beat streams for synthesis?", false),
];

const CYBERNETICS_CHIPS: [(&str, bool); 6] = [
    ("Cybernetics", true),
    ("Macy conferences", false),
    ("PERSON · Norbert Wiener", false),
    ("PERSON · Claude Shannon", false),
    ("GROUP · Josiah Macy Jr. Foundation", false),
    ("OPEN QUESTION · Did cybernetics unify its disciplines?", false),
];

fn sample_chips(kind: SampleKind) -> &'static [(&'static str, bool)] {
    match kind {
        SampleKind::DigitalGardens => &GARDENS_CHIPS,
        SampleKind::Cybernetics => &CYBERNETICS_CHIPS,
    }
}

/// Picks `accent` on `ground` when it meets WCAG AA text contrast (>= 4.5:1),
/// falling back to `fallback` so tab tags stay readable on every theme.
fn tag_ink(accent: Rgb, ground: Rgb, fallback: Rgb) -> Rgb {
    if contrast(accent, ground) >= 4.5 { accent } else { fallback }
}

impl Scene {
    /// Minimum font size used for any readable Sample Picker text (logical pixels).
    pub(crate) const SAMPLE_PICKER_MIN_FONT_PX: f32 = 12.0;

    /// Every text and mark contrast pair drawn by the Sample Picker UI.
    #[cfg(test)]
    pub(crate) fn sample_picker_contrasts(t: &crate::theme::Theme) -> Vec<(String, f32, f32)> {
        let active_tag = tag_ink(t.focus, t.raised, t.ink);
        vec![
            ("sample tab title on cell".into(), contrast(t.ink, t.cell), 4.5),
            ("sample tab title on raised".into(), contrast(t.ink, t.raised), 4.5),
            ("sample tab active tag on raised".into(), contrast(active_tag, t.raised), 4.5),
            ("sample tab inactive tag on cell".into(), contrast(t.ink2, t.cell), 4.5),
            ("sample tab desc on cell".into(), contrast(t.ink2, t.cell), 4.5),
            ("sample tab desc on raised".into(), contrast(t.ink2, t.raised), 4.5),
            ("sample preview label on die".into(), contrast(t.ink2, t.die), 4.5),
            ("sample hub chip text on hub".into(), contrast(t.ink, t.hub), 4.5),
            ("sample chip text on cell".into(), contrast(t.ink, t.cell), 4.5),
            ("sample destination note on bench2".into(), contrast(t.ink2, t.bench2), 4.5),
            ("sample destination path on bench2".into(), contrast(t.ink, t.bench2), 4.5),
        ]
    }

    /// Draws the sample library picker inside `Choice::Sample`'s box:
    /// two selectable tabs, preview chips (unless folded on tiny/narrow windows),
    /// and the destination path note. Returns total height.
    pub(super) fn wel_sample_picker(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &mut Welcome, lay: Lay, at: Rect) -> f32 {
        let mut y = at.y;
        let gap = lay.r(0.6);
        y += self.wel_sample_tabs(gpu, quads, welcome, lay, Rect::new(at.x, y, at.w, 0.0)) + gap;
        if lay.extras && !lay.narrow {
            let ph = self.wel_sample_preview(gpu, quads, welcome.sample_kind, lay, Rect::new(at.x, y, at.w, 0.0));
            #[cfg(test)]
            {
                welcome.sample_preview_rect = Some(Rect::new(at.x, y, at.w, ph));
            }
            y += ph + gap;
        }
        let dh = self.wel_sample_dest_note(gpu, quads, welcome, lay, Rect::new(at.x, y, at.w, 0.0));
        #[cfg(test)]
        {
            welcome.sample_dest_rect = Some(Rect::new(at.x, y, at.w, dh));
        }
        y += dh;
        y - at.y
    }

    /// Two selectable sample tabs: side-by-side on desktop, stacked vertically
    /// when `lay.narrow` (< 600 px). Records hit rects in `welcome.hits.sample_tabs`.
    fn wel_sample_tabs(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &mut Welcome, lay: Lay, at: Rect) -> f32 {
        let tab_gap = 8.0f32;
        let stacked = lay.narrow || at.w < 420.0;
        let tab_w = if stacked { at.w } else { ((at.w - tab_gap) / 2.0).floor() };

        let h0 = self.wel_sample_tab_height(SampleKind::DigitalGardens, lay, tab_w);
        let h1 = self.wel_sample_tab_height(SampleKind::Cybernetics, lay, tab_w);
        let row_h = if stacked { 0.0 } else { h0.max(h1) };

        let mut y = at.y;
        for (i, kind) in SampleKind::ALL.into_iter().enumerate() {
            let (tx, ty, th) = if stacked {
                let h = if i == 0 { h0 } else { h1 };
                let r = (at.x, y, h);
                y += h + tab_gap;
                r
            } else {
                (at.x + i as f32 * (tab_w + tab_gap), at.y, row_h)
            };
            let rect = Rect::new(tx, ty, tab_w, th);
            let selected = welcome.sample_kind == kind;
            self.wel_draw_sample_tab(gpu, quads, kind, selected, lay, rect);
            welcome.hits.sample_tabs[kind.index()] = Some(rect);
        }

        if stacked { (y - tab_gap) - at.y } else { row_h }
    }

    fn wel_sample_tab_height(&mut self, kind: SampleKind, lay: Lay, w: f32) -> f32 {
        let (pv, ph) = (8.0f32, 10.0f32);
        let title_look = Look::read((0.92 * lay.rem).max(Self::SAMPLE_PICKER_MIN_FONT_PX)).bold();
        let desc_look = Look::read((0.82 * lay.rem).max(Self::SAMPLE_PICKER_MIN_FONT_PX));
        let inner = (w - 2.0 * ph).max(80.0);
        let desc_lines = self.wel_wrap(kind.description(), desc_look, inner, inner);
        2.0 * pv + self.wel_lh(title_look) + 3.0 + desc_lines.len().max(1) as f32 * self.wel_lh(desc_look)
    }

    fn wel_draw_sample_tab(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, kind: SampleKind, selected: bool, lay: Lay, r: Rect) {
        let t = self.theme.clone();
        let (pv, ph) = (8.0f32, 10.0f32);
        let title_look = Look::read((0.92 * lay.rem).max(Self::SAMPLE_PICKER_MIN_FONT_PX)).bold();
        let tag_look = Look::data((0.8 * lay.rem).max(Self::SAMPLE_PICKER_MIN_FONT_PX)).bold();
        let desc_look = Look::read((0.82 * lay.rem).max(Self::SAMPLE_PICKER_MIN_FONT_PX));

        quads.push(self.wel_fill(r, 6.0, if selected { t.raised } else { t.cell }, 1.0));
        if selected {
            quads.push(self.wel_edge(Rect::new(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0), 8.0, 2.0, 0.0, t.focus, 0.16));
            quads.push(self.wel_edge(r, 6.0, 2.0, 0.0, t.focus, 1.0));
        } else {
            quads.push(self.wel_edge(r, 6.0, 1.0, 0.0, t.rule, 1.0));
        }

        let x = r.x + ph;
        let inner = (r.w - 2.0 * ph).max(80.0);
        let mut y = r.y + pv;
        let title_lh = self.wel_lh(title_look);
        self.wel_line(gpu, quads, kind.title(), title_look, x, y, t.ink);

        let tag_w = self.wel_width(kind.tag(), tag_look);
        let tag_color = if selected { tag_ink(t.focus, t.raised, t.ink) } else { t.ink2 };
        let tag_y = y + ((title_lh - self.wel_lh(tag_look)) / 2.0).round();
        self.wel_line(gpu, quads, kind.tag(), tag_look, r.right() - ph - tag_w, tag_y, tag_color);

        y += title_lh + 3.0;
        for line in self.wel_wrap(kind.description(), desc_look, inner, inner) {
            y += self.wel_line(gpu, quads, &line, desc_look, x, y, t.ink2);
        }
    }

    /// Mini preview card showing the selected sample's key pages as wrapped chips.
    fn wel_sample_preview(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, kind: SampleKind, lay: Lay, at: Rect) -> f32 {
        let t = self.theme.clone();
        let (pv, ph) = (10.0f32, 12.0f32);
        let x = at.x + ph;
        let inner = (at.w - 2.0 * ph).max(100.0);
        let label_look = Look::data((0.8 * lay.rem).max(Self::SAMPLE_PICKER_MIN_FONT_PX));
        let chip_look = Look::read((0.82 * lay.rem).max(Self::SAMPLE_PICKER_MIN_FONT_PX));
        let hub_look = chip_look.bold();
        let (chip_pv, chip_ph, chip_gap) = (3.0f32, 8.0f32, 6.0f32);
        let chip_h = self.wel_lh(chip_look) + 2.0 * chip_pv;

        let mut cards = Vec::new();
        let mut y = at.y + pv;
        y += self.wel_line(gpu, &mut cards, "Preview · opens with the F1 hands-on first walk", label_look, x, y, t.ink2) + 7.0;

        let mut cx = x;
        for &(text, is_hub) in sample_chips(kind) {
            let look = if is_hub { hub_look } else { chip_look };
            let cw = (self.wel_width(text, look) + 2.0 * chip_ph).ceil().min(inner);
            if cx > x && cx + cw > x + inner {
                cx = x;
                y += chip_h + chip_gap;
            }
            let cr = Rect::new(cx, y, cw, chip_h);
            cards.push(self.wel_fill(cr, 5.0, if is_hub { t.hub } else { t.cell }, 1.0));
            cards.push(self.wel_edge(cr, 5.0, 1.0, 0.0, if is_hub { t.focus } else { t.cell_edge }, 1.0));
            self.wel_line(gpu, &mut cards, text, look, cx + chip_ph, y + chip_pv, t.ink);
            cx += cw + chip_gap;
        }
        y += chip_h + pv;

        let h = y - at.y;
        let frame = Rect::new(at.x, at.y, at.w, h);
        quads.push(self.wel_fill(frame, 6.0, t.die, 1.0));
        quads.push(self.wel_edge(frame, 6.0, 1.0, 0.0, t.rule, 1.0));
        quads.extend(cards);
        h
    }

    /// Destination note: `Copies to ~/.local/share/delve/sample-...` or
    /// `Already copied at ...` when already present on disk.
    fn wel_sample_dest_note(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, welcome: &Welcome, lay: Lay, at: Rect) -> f32 {
        let t = self.theme.clone();
        let body = Look::read((0.88 * lay.rem).max(Self::SAMPLE_PICKER_MIN_FONT_PX));
        let mono = Look::data((0.84 * lay.rem).max(Self::SAMPLE_PICKER_MIN_FONT_PX));
        let dest = welcome.sample_dir();
        let shown = welcome.tilde(&dest);
        let runs = if crate::graph::is_library(&dest) {
            vec![("Already copied at ".to_string(), body, t.ink2), (shown, mono, t.ink)]
        } else {
            vec![("Copies to ".to_string(), body, t.ink2), (shown, mono, t.ink)]
        };
        self.wel_flow(gpu, quads, &runs, at.x, at.y, at.w, body)
    }
}
