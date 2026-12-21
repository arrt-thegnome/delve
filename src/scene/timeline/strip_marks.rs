//! Drawing Meanwhile's strip, the axis's cuts, a row's link glyph and
//! its mark, and a row's words in their colours.

use super::*;

impl Scene {
    /// Meanwhile's strip (the mock-up's `.mw`): the band's ground under a
    /// rule, a focus edge while open; "MEANWHILE n" and its words; a lane
    /// per subject with a count chip per stretch (a dashed chip per cut);
    /// TOP BY LINKS, each page's title in the title column and its words
    /// at its start on the axis.
    pub(super) fn timeline_strip_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, plan: &Plan, view: &View) {
        let t = self.theme.clone();
        let s = self.scale;
        let st = &plan.strip;
        let r = st.rect;
        if r.h <= 0.0 {
            return;
        }
        self.solid(quads, r, t.die_fill, 1.0);
        self.solid(quads, Rect::new(r.x, r.y, r.w, 1.5), t.frame, 1.0);
        if st.open {
            quads.push(Quad::outline((r.x + 1.0) * s, (r.y + 1.5) * s, (r.w - 2.0) * s, (r.h - 2.5) * s, 0.0, 2.0 * s, 0.0, t.focus, 1.0));
        }
        // The header on the rule.
        let head = self.text(gpu, &self.label(&view.mw.head()), LOOK_HEAD);
        let hx = r.x + 14.0;
        let hy = if st.small { r.y + (MW_SMALL - head.h) / 2.0 } else { r.y + 8.0 };
        self.put(quads, &head, hx, hy, t.ink, 1.0);
        let words = if st.small { view.mw.small_words() } else { view.mw.words() };
        let wx = hx + head.w + 14.0;
        if r.right() - 14.0 - wx > 20.0 {
            let (shown, _) = self.fitted(gpu, &words, LOOK_WORDS, r.right() - 14.0 - wx);
            self.put(quads, &shown, wx, hy + (head.h - shown.h) / 2.0, t.ink2, 1.0);
        }
        // The lanes and their count chips.
        for (lane, y) in st.lanes.clone() {
            let name = self.label(&format!("{} {}", lane.name, lane.total));
            let (shown, _) = self.fitted(gpu, &name, LOOK_HEAD, plan.title_w);
            self.put(quads, &shown, plan.left, y + (st.lh - shown.h) / 2.0, t.ink2, 1.0);
            let counts = view.mw.counts(&lane, &st.buckets);
            for (b, c) in st.buckets.iter().zip(counts) {
                if c == 0 {
                    continue;
                }
                let chip = Rect::new(b.xa + 3.0, y + (st.lh - 20.0) / 2.0, (b.xb - b.xa - 6.0).max(8.0), 20.0);
                if b.cut {
                    self.solid(quads, chip, t.die, 1.0);
                    quads.push(Quad::outline(chip.x * s, chip.y * s, chip.w * s, chip.h * s, 0.0, 1.0 * s, 3.0 * s, t.frame, 1.0));
                } else {
                    self.solid(quads, chip, t.cell, 1.0);
                    quads.push(Quad::outline(chip.x * s, chip.y * s, chip.w * s, chip.h * s, 0.0, 1.0 * s, 0.0, t.frame, 1.0));
                }
                let n = self.text(gpu, &c.to_string(), LOOK_HEAD);
                self.put(quads, &n, chip.x + (chip.w - n.w) / 2.0, chip.y + (chip.h - n.h) / 2.0, t.ink, 1.0);
            }
        }
        // TOP BY LINKS.
        if let Some(y) = st.top_head {
            let h = self.text(gpu, &self.label("TOP BY LINKS"), LOOK_HEAD);
            self.put(quads, &h, plan.left, y, t.ink2, 1.0);
        }
        let top = view.mw.top(TOP_OPEN);
        for (k, (id, line)) in st.top.iter().enumerate() {
            let Some(p) = top.iter().find(|p| p.id == *id) else { continue };
            let sel = st.open && view.mw_at == k;
            let cy = line.y + line.h / 2.0;
            if sel {
                self.solid(quads, Rect::new(plan.left, line.y + 2.0, plan.title_w, line.h - 4.0), t.selected, 1.0);
                // To the words' end (they may run past the axis).
                let b = Rect::new(plan.x0 - 8.0, line.y + 1.0, r.right() - 6.0 - (plan.x0 - 8.0), line.h - 2.0);
                quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 1.5 * s, 0.0, t.focus, 1.0));
            }
            let (shown, _) = self.fitted(gpu, &p.title, LOOK_ROW, plan.title_w - 8.0);
            self.put(quads, &shown, plan.left + 4.0, cy - shown.h / 2.0, if sel { t.selected_ink } else { t.ink }, 1.0);
            // "◆ when · n LINKS · SUBJECT" at its start: the date as the
            // page wrote it, never recased by the look.
            let dot = Piece { text: " · ".into(), ink: t.dim };
            let links = format!("{} LINK{}", p.links, if p.links == 1 { "" } else { "S" });
            let pieces = [Piece { text: format!("◆ {}", p.when_text.trim()), ink: t.ink2 }, dot.clone(), Piece { text: self.label(&links), ink: t.ink2 }, dot, Piece { text: self.label(&p.subject_words()), ink: t.ink2 }];
            let ww: f32 = pieces.iter().map(|q| self.tl_measure(&q.text, LOOK_WORDS)).sum::<f32>() + 8.0;
            let end = r.right() - 12.0;
            let x = (plan.axis.x(p.start) - 6.0).min(end - ww).max(plan.x0);
            self.tl_words(gpu, quads, &pieces, x, cy, end - x);
        }
    }

    /// The cuts: a double zigzag at the axis's top, dashed lines down the
    /// plot, and the cut's years in words in a dashed box (short where two
    /// sit close or the window is small; a second line if still crowded).
    /// Returns the boxes, so tick years keep clear of them.
    pub(super) fn timeline_cut_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, plan: &Plan) -> Vec<Rect> {
        let t = self.theme.clone();
        let s = self.scale;
        let mut placed: Vec<Rect> = Vec::new();
        for b in plan.axis.breaks.clone() {
            let m = (b.xa + b.xb) / 2.0;
            let top = plan.plot_top;
            for dx in [-5.0, 5.0] {
                let x = m + dx;
                let pts = [[x - 4.0, top], [x + 4.0, top + 10.0], [x - 4.0, top + 20.0], [x + 4.0, top + 30.0]].map(|p| [p[0] * s, p[1] * s]);
                quads.extend(polyline(&pts, Stroke::new(2.0 * s), t.frame, 1.0));
                let line = [[x * s, (top + 30.0) * s], [x * s, plan.plot_bot * s]];
                quads.extend(polyline(&line, Stroke::new(1.5 * s).dashed(2.0 * s, 5.0 * s), t.frame, 1.0));
            }
            let years = b.to - b.from;
            let place = |w: f32| {
                let x = (m - w / 2.0).clamp(plan.x0, (plan.x1 - w).max(plan.x0));
                Rect::new(x, plan.tick_y - 3.0, w, 19.0)
            };
            let hits = |r: &Rect, placed: &[Rect]| placed.iter().any(|p| r.right() > p.x - 8.0 && r.x < p.right() + 8.0 && (r.y - p.y).abs() < 1.0);
            let mut words = data::cut_words(years, plan.small);
            let mut w = self.tl_measure(&self.label(&words), LOOK_HEAD) + 12.0;
            let mut rect = place(w);
            if hits(&rect, &placed) && !plan.small {
                words = data::cut_words(years, true);
                w = self.tl_measure(&self.label(&words), LOOK_HEAD) + 12.0;
                rect = place(w);
            }
            if hits(&rect, &placed) {
                rect.y += 21.0;
            }
            placed.push(rect);
            self.solid(quads, rect, t.die, 1.0);
            quads.push(Quad::outline(rect.x * s, rect.y * s, rect.w * s, rect.h * s, 0.0, 1.0 * s, 3.0 * s, t.frame, 1.0));
            let shown = self.text(gpu, &self.label(&words), LOOK_HEAD);
            self.put(quads, &shown, rect.x + 6.0, rect.y + (rect.h - shown.h) / 2.0, t.ink, 1.0);
        }
        placed
    }

    /// The link's build before a row's title, as the map's trace: solid
    /// with a via per source (documented), a zigzag (disputed), dashed
    /// (false), thin and dashed (no label), hollow violet (an agent's).
    pub(super) fn tl_glyph(&self, quads: &mut Vec<Quad>, row: &delve::timeline::Row, x: f32, y: f32, colour: Rgb) {
        self.trace_glyph(quads, row.label, row.label_by_agent, row.sources, x, y, colour);
    }

    /// A link's trace glyph, 34 px from (x, y) (logical, its middle): the
    /// timeline's rows and the sides' cards (7.6b-2) draw the same.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::scene) fn trace_glyph(&self, quads: &mut Vec<Quad>, label: Label, by_agent: bool, sources: usize, x: f32, y: f32, colour: Rgb) {
        let t = &self.theme;
        let s = self.scale;
        let (a, b) = ([x * s, y * s], [(x + 34.0) * s, y * s]);
        match label {
            _ if by_agent && label != Label::None => quads.extend(polyline(&[a, b], Stroke::new(6.0 * s).hollow(1.6 * s), t.agent, 1.0)),
            Label::Documented => {
                quads.extend(polyline(&[a, b], Stroke::new(3.0 * s), colour, 1.0));
                for k in 0..sources.clamp(1, 2) {
                    let cx = x + 12.0 + 10.0 * k as f32;
                    quads.push(Quad::circle(cx * s, y * s, 9.0 * s, t.die, 1.0));
                    quads.push(Quad::ring(cx * s, y * s, 9.0 * s, 2.0 * s, colour, 1.0));
                }
            }
            Label::Disputed => {
                let pts: Vec<[f32; 2]> = crate::gpu::zigzag([x, y], [x + 34.0, y], 4.0, 3).into_iter().map(|p| [p[0] * s, p[1] * s]).collect();
                quads.extend(polyline(&pts, Stroke::new(2.5 * s), colour, 1.0));
            }
            Label::False => quads.extend(polyline(&[a, b], Stroke::new(3.0 * s).dashed(6.0 * s, 4.0 * s), colour, 1.0)),
            Label::None => quads.extend(polyline(&[a, b], Stroke::new(2.0 * s).dashed(4.0 * s, 4.0 * s), t.dim, 1.0)),
        }
    }

    /// A row's mark on the axis; returns its left and right ends.
    pub(super) fn tl_mark(&self, quads: &mut Vec<Quad>, axis: &Axis, mark: Mark, y: f32, h: f32, agent: bool) -> (f32, f32) {
        let t = &self.theme;
        let s = self.scale;
        let fill = t.bus_children;
        match mark {
            Mark::Diamond { at, soft } => {
                let x = axis.x(at);
                let r = h * 0.75;
                if soft {
                    // "c.": a faint stretch either side.
                    self.solid(quads, Rect::new(x - 16.0, y - h / 2.0, 32.0, h), fill, 0.35);
                }
                // Filled in thin columns, then its edge.
                let step = 0.5 / s.max(1.0);
                let mut dx = -r;
                while dx < r {
                    let hh = r - dx.abs();
                    quads.push(Quad::solid((x + dx) * s, (y - hh) * s, (step + 0.25) * s, 2.0 * hh * s, fill, 1.0));
                    dx += step;
                }
                let edge = [[x, y - r], [x + r, y], [x, y + r], [x - r, y], [x, y - r]].map(|p| [p[0] * s, p[1] * s]);
                quads.extend(polyline(&edge, Stroke::new(if agent { 2.0 } else { 1.0 } * s), if agent { t.agent } else { t.die }, 1.0));
                (x - r, x + r)
            }
            Mark::Bar { from, to, soft_from, soft_to, open } => {
                let (mut a, mut b) = (axis.x(from), axis.x(to));
                if b - a < 8.0 {
                    let m = (a + b) / 2.0;
                    a = m - 4.0;
                    b = m + 4.0;
                }
                let soft = 16.0_f32.min((b - a) / 3.0);
                let core_a = if soft_from { a + soft } else { a };
                let core_b = if soft_to { b - soft } else { b };
                self.solid(quads, Rect::new(core_a, y - h / 2.0, (core_b - core_a).max(0.0), h), fill, 1.0);
                // "c.": the end fades out in steps, inside its outline.
                for (on, x_at, dir) in [(soft_from, core_a, -1.0), (soft_to, core_b, 1.0)] {
                    if on {
                        for k in 0..4 {
                            let w = soft / 4.0;
                            let x = if dir < 0.0 { x_at - w * (k + 1) as f32 } else { x_at + w * k as f32 };
                            self.solid(quads, Rect::new(x, y - h / 2.0, w, h), fill, 0.8 - 0.2 * k as f32);
                        }
                    }
                }
                if soft_from || soft_to {
                    quads.push(Quad::outline(a * s, (y - h / 2.0) * s, (b - a) * s, h * s, 0.0, 1.0 * s, 0.0, fill, 1.0));
                }
                if agent {
                    quads.push(Quad::outline((a - 1.0) * s, (y - h / 2.0 - 1.0) * s, (b - a + 2.0) * s, (h + 2.0) * s, 0.0, 2.0 * s, 0.0, t.agent, 1.0));
                }
                if open {
                    // Still going: three fading dashes past now.
                    for (i, alpha) in [0.75, 0.5, 0.3].into_iter().enumerate() {
                        self.solid(quads, Rect::new(b + 4.0 + i as f32 * 9.0, y - h / 4.0, 5.0, h / 2.0), fill, alpha);
                    }
                    b += 30.0;
                }
                (a, b)
            }
        }
    }

    /// A row's words in their colours: the date (or why it's undated), the
    /// kind, the label, AGENT'S. A small window keeps the date, the
    /// label's first word and AGENT'S.
    pub(super) fn tl_pieces(&self, row: &delve::timeline::Row, small: bool) -> Vec<Piece> {
        let t = &self.theme;
        let label_ink = if row.label_by_agent && row.label != Label::None { t.agent } else { crate::scene::draw::label_ink(t, row.label) };
        let words = row.words();
        let mut out = Vec::new();
        let push = |text: String, ink: Rgb, out: &mut Vec<Piece>| {
            if !out.is_empty() {
                out.push(Piece { text: " · ".into(), ink: t.dim });
            }
            out.push(Piece { text, ink });
        };
        let label = row.label_words();
        for (i, w) in words.into_iter().enumerate() {
            // The date (or why it's undated) as the page wrote it, never
            // recased by the look.
            if i == 0 {
                push(w, t.ink2, &mut out);
                continue;
            }
            let ink = if w == label {
                label_ink
            } else if w == "AGENT'S" {
                t.agent
            } else {
                t.ink2
            };
            if small && w == row.kind {
                continue;
            }
            let w = if small && w == label { label.split(',').next().unwrap_or(&label).to_string() } else { w };
            push(self.label(&w), ink, &mut out);
        }
        out
    }

    /// Words in pieces from `x`, cut with "…" at `room`.
    pub(super) fn tl_words(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, pieces: &[Piece], x: f32, cy: f32, room: f32) {
        let mut at = x;
        let end = x + room.max(0.0);
        for p in pieces {
            if at >= end - 4.0 {
                break;
            }
            let (shown, cut) = self.fitted(gpu, &p.text, LOOK_WORDS, end - at);
            self.put(quads, &shown, at, cy - shown.h / 2.0, p.ink, 1.0);
            // Advance by the measured width, as the room was measured.
            at += if cut { shown.w } else { self.tl_measure(&p.text, LOOK_WORDS) };
            if cut {
                break;
            }
        }
    }
}
