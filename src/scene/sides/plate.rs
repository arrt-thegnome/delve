//! The Sides view's same-standard plate: each side counted the same way,
//! its tallies growing out from the middle, and the CHECK line. Compact
//! leaves out the page labels row; the list also sources read, the
//! tallies, the head's words and CHECK (the mock-up's 800 px rules).

use super::compact::Size;
use super::layout::PLATE_ROW;
use super::*;

/// A plate row: its name and each side's words in their inks.
type PlateRow = (&'static str, Vec<(String, Rgb)>, Vec<(String, Rgb)>, Option<((usize, usize), (usize, usize))>);

impl Scene {
    /// The same-standard plate: its head, five rows (For | name | Against,
    /// the tallies growing out from the middle), and CHECK.
    pub(super) fn sd_plate(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, plan: &Plan, view: &View) {
        let t = self.theme.clone();
        let p = plan.plate;
        self.panel_box(quads, p, t.board, t.seal, false);
        let size = self.sides_size().unwrap_or(Size::Large);
        let list = size == Size::List;
        let (look, bold, row_h) = if list { (list::LOOK_SMALL, list::LOOK_SMALL.bold(), list::PLATE_ROW) } else { (LOOK_DATA, LOOK_DATA_BOLD, PLATE_ROW) };
        let (x, w) = if list { (p.x + 8.0, p.w - 16.0) } else { (p.x + 12.0, p.w - 24.0) };
        let lh = self.sd_line_h(LOOK_DATA);
        let mut y = p.y + if list { 4.0 } else { 8.0 };
        let head = self.text(gpu, &self.heading_label("SAME STANDARD"), bold);
        self.put(quads, &head, x, y, t.ink, 1.0);
        if !list {
            let (rest, _) = self.fitted(gpu, "each side counted the same way; the cards show each link's label, this plate the pages' own", LOOK_DATA, (w - head.w - 24.0).max(0.0));
            self.put(quads, &rest, x + w - rest.w, y, t.ink2, 1.0);
        }
        y += if list { list::PLATE_HEAD } else { 22.0 };
        let mid = p.x + p.w / 2.0;
        let name_w = match size {
            Size::Large => 190.0,
            Size::Compact => 150.0,
            Size::List => 116.0,
        };
        let shown = |name: &str| match size {
            Size::Large => true,
            Size::Compact => name != "page labels",
            Size::List => name != "page labels" && name != "sources read",
        };
        for (name, f, a, tally) in plate_rows(&t, &view.data).into_iter().filter(|r| shown(r.0)) {
            self.solid(quads, Rect::new(x, y, w, 1.0), t.rule, 1.0);
            let cy = y + row_h / 2.0;
            let n = self.text(gpu, name, look);
            self.put(quads, &n, mid - n.w / 2.0, cy - n.h / 2.0, t.ink2, 1.0);
            // Each side's tally next to the name's column, growing outward,
            // and its words outside it.
            let apart = if list { 8.0 } else { 14.0 };
            let room = mid - name_w / 2.0 - apart - x;
            let (f_at, a_at) = (mid - name_w / 2.0 - apart, mid + name_w / 2.0 + apart);
            let ((tf, ta), counted) = tally.filter(|_| !list).map_or((((0, 0), (0, 0)), false), |t| (t, true));
            let width = |scene: &mut Scene, p: &[(String, Rgb)]| p.iter().map(|(w, _)| scene.sd_measure(w, look)).sum::<f32>();
            let (fw, aw) = (width(self, &f), width(self, &a));
            let tfw = if counted { self.sd_tally(quads, tf, f_at, cy, room - fw - 10.0, true) } else { 0.0 };
            let taw = if counted { self.sd_tally(quads, ta, a_at, cy, room - aw - 10.0, false) } else { 0.0 };
            let gap = |w: f32| if w > 0.0 { w + 10.0 } else { 0.0 };
            self.sd_pieces(gpu, quads, &f, (f_at - gap(tfw), cy), room - gap(tfw), true, look);
            self.sd_pieces(gpu, quads, &a, (a_at + gap(taw), cy), room - gap(taw), false, look);
            y += row_h;
        }
        if list {
            return;
        }
        y += 8.0;
        let check = &view.data.plate.check;
        let pass = view.data.plate.passes();
        let ink = if pass { t.ink2 } else { t.label_disputed };
        let word = self.text(gpu, &self.heading_label("CHECK"), LOOK_DATA_BOLD);
        let b = Rect::new(x, y, word.w + 8.0, lh + 2.0);
        quads.push(Quad::outline(b.x * self.scale, b.y * self.scale, b.w * self.scale, b.h * self.scale, 0.0, self.scale, 0.0, ink, 1.0));
        self.put(quads, &word, b.x + 4.0, b.y + (b.h - word.h) / 2.0, ink, 1.0);
        let (line, _) = self.fitted(gpu, check, LOOK_DATA, (w - b.w - 10.0).max(0.0));
        self.put(quads, &line, b.right() + 8.0, b.y + (b.h - line.h) / 2.0, ink, 1.0);
    }

    /// Pieces of words in their inks, ending at `at` (`rightward` false:
    /// from it), within `room`. Their width.
    #[allow(clippy::too_many_arguments)]
    fn sd_pieces(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, pieces: &[(String, Rgb)], (at, cy): (f32, f32), room: f32, end_at: bool, look: Look) -> f32 {
        let widths: Vec<f32> = pieces.iter().map(|(p, _)| self.sd_measure(p, look)).collect();
        let whole = widths.iter().sum::<f32>() <= room;
        let w = widths.iter().sum::<f32>().min(room.max(0.0));
        let mut x = if end_at { at - w } else { at };
        let right = x + w;
        for ((p, ink), pw) in pieces.iter().zip(widths) {
            // Whole where they fit (placed by their measured widths), else
            // the last that runs out ends in "…".
            let shown = if whole { self.text(gpu, p, look) } else { self.fitted(gpu, p, look, (right - x).max(0.0)).0 };
            self.put(quads, &shown, x, cy - shown.h / 2.0, *ink, 1.0);
            x += if whole { pw } else { shown.w };
        }
        w
    }

    /// A tally of `(n, m)` squares, `n` filled, nearest the middle first,
    /// from `at` outward (left for For); none where they don't fit `room`.
    /// Its width.
    fn sd_tally(&self, quads: &mut Vec<Quad>, (n, m): (usize, usize), at: f32, cy: f32, room: f32, leftward: bool) -> f32 {
        let (side, gap) = (11.0, 3.0);
        if m == 0 || m as f32 * (side + gap) > room {
            return 0.0;
        }
        let t = &self.theme;
        let s = self.scale;
        for k in 0..m {
            let x = if leftward { at - side - k as f32 * (side + gap) } else { at + k as f32 * (side + gap) };
            let b = Rect::new(x, cy - side / 2.0, side, side);
            if k < n {
                self.solid(quads, b, t.ink, 1.0);
            } else {
                quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 1.5 * s, 0.0, t.ink2, 1.0));
            }
        }
        m as f32 * (side + gap) - gap
    }
}

/// The plate's five rows: pages, page labels, links labelled (tallied),
/// sources read (tallied), weak reads.
fn plate_rows(t: &Theme, data: &Sides) -> Vec<PlateRow> {
    let (f, a) = (&data.plate.for_, &data.plate.against);
    let plain = |s: String| vec![(s, t.ink)];
    let pages = |n: usize| format!("{n} page{}", if n == 1 { "" } else { "s" });
    let labels = |c: &delve::sides::SideCount| {
        let parts = [(c.documented, "documented", t.label_documented), (c.disputed, "disputed", t.label_disputed), (c.false_, "false", t.label_false), (c.unlabelled, "none", t.dim)];
        let mut out: Vec<(String, Rgb)> = Vec::new();
        for (n, w, ink) in parts.into_iter().filter(|(n, _, _)| *n > 0) {
            if !out.is_empty() {
                out.push((" · ".into(), t.dim));
            }
            out.push((format!("{n} {w}"), ink));
        }
        if c.agent_labels > 0 {
            out.push((format!(" ({} an agent's)", c.agent_labels), t.agent));
        }
        if out.is_empty() { plain("none".into()) } else { out }
    };
    let links = |c: &delve::sides::SideCount| {
        let mut out = plain(format!("{} of {}", c.labelled, c.links));
        if c.agent_links > 0 {
            out.push((format!(" ({} an agent's)", c.agent_links), t.agent));
        }
        out
    };
    let weak = |c: &delve::sides::SideCount| if c.weak.is_empty() { plain("none".into()) } else { plain(c.weak.iter().map(|w| w.title.as_str()).collect::<Vec<_>>().join(", ")) };
    vec![
        ("pages", plain(pages(f.pages)), plain(pages(a.pages)), None),
        ("page labels", labels(f), labels(a), None),
        ("links labelled", links(f), links(a), Some(((f.labelled, f.links), (a.labelled, a.links)))),
        ("sources read", plain(format!("{} of {}", f.read, f.sources)), plain(format!("{} of {}", a.read, a.sources)), Some(((f.read, f.sources), (a.read, a.sources)))),
        ("weak reads", weak(f), weak(a), None),
    ]
}
