//! Drawing one row of the debrief's left side, the bar with a part for
//! each stop, and the run map's dotted ground. Which rows there are, and
//! where, is `nav.rs`.

use super::nav::{Laid, Place};
use super::*;

/// The mark's side (a stop's number), and a row's room round its words.
pub(super) const MARK: f32 = 26.0;
pub(super) const PAD: f32 = 10.0;
/// The map's dots, this far apart.
const DOTS: f32 = 26.0;

/// The review's stop (none at its end), the row with the ring (Enter goes
/// there), and the page outside the run read in the stop's place, if one is.
#[derive(Clone)]
pub(super) struct Marked {
    pub at: Option<usize>,
    pub chosen: Option<Place>,
    pub preview: Option<String>,
}

impl Marked {
    /// The row is what the reader shows: the stop's, or the preview's.
    pub fn reads(&self, place: &Place) -> bool {
        match place {
            Place::Stop(n) => Some(*n) == self.at && self.preview.is_none(),
            Place::Outside(id) => self.preview.as_ref() == Some(id),
            Place::Head(_) => false,
        }
    }

    /// The row is the stop a preview left.
    pub fn paused(&self, place: &Place) -> bool {
        self.at.is_some_and(|at| *place == Place::Stop(at)) && self.preview.is_some()
    }
}

/// `k` of the way from one colour to another, as the theme files write them.
fn mix(from: Rgb, to: Rgb, k: f32) -> Rgb {
    std::array::from_fn(|i| (from[i] as f32 + (to[i] as f32 - from[i] as f32) * k).round() as u8)
}

/// The ground of the row being read, and of the decision bar: a dark (or
/// light) violet tint.
pub(super) fn here_fill(t: &Theme) -> Rgb {
    mix(t.bench, t.agent_bg, 0.5)
}

/// The text and mark contrasts a row draws, in `t`: (what, ratio, needed).
/// (The dots are only a ground: nothing is said by them.)
#[cfg(test)]
pub(super) fn contrasts(t: &Theme) -> Vec<(String, f32, f32)> {
    use crate::theme::contrast;
    let here = here_fill(t);
    let words = |what: &str, fg: Rgb, bg: Rgb| (format!("words: {what}"), contrast(fg, bg), 4.5);
    let mark = |what: &str, fg: Rgb, bg: Rgb| (format!("mark: {what}"), contrast(fg, bg), 3.0);
    vec![
        words("the row being read", t.ink_bright, here),
        words("its number", t.bench, t.agent),
        words("a decided number", t.bench, t.label_documented),
        words("what Doubt and Question do", t.ink, here),
        words("a button that acts", t.ink_bright, t.bench),
        mark("that button's edge", t.agent, t.bench),
        words("a row", t.ink, t.bench),
        words("what's under it", t.ink2, t.bench),
        words("a heading on the map", t.ink2, t.die),
        mark("its outline", t.agent, here),
        mark("its outline on the map", t.agent, t.die),
        mark("its outline in the order", t.agent, t.bench),
        mark("its number's ground", t.agent, here),
        mark("a number's ring", t.ink2, t.bench),
        mark("the ring on the row being read", t.focus, here),
        mark("the ring on a row, the header", t.focus, t.bench),
        mark("the ring on a link", t.focus, t.screen),
        mark("the ring on a narrow window's list button", t.focus, t.bench2),
    ]
}

impl Scene {
    /// One row: its mark (the stop's number, with a tick's green once it's
    /// decided), its name and what's said under it. The one being read is
    /// boxed and tinted; the one a preview left keeps the box alone.
    pub(super) fn nav_row(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, l: &Laid, b: Rect, marked: &Marked, done: bool) {
        let t = self.theme.clone();
        let s = self.scale;
        let map = self.page_mode.is_none();
        let (bx, by, bw, bh) = ((b.x * s).round(), (b.y * s).round(), (b.w * s).round(), (b.h * s).round());
        let stop = match &l.row.place {
            Place::Head(_) => {
                for words in &l.lines {
                    let (shown, _) = self.fitted(gpu, words, self.label_face(LOOK_TAG), b.w);
                    self.put(quads, &shown, b.x, b.y, t.ink2, 1.0);
                }
                return;
            }
            Place::Outside(_) => None,
            Place::Stop(n) => Some(*n),
        };
        let here = marked.reads(&l.row.place);
        let radius = 8.0 * s;
        let dash = if stop.is_none() { 5.0 * s } else { 0.0 };
        if here || marked.paused(&l.row.place) {
            quads.push(Quad::rounded(bx, by, bw, bh, radius, if here { here_fill(&t) } else { t.bench }, 1.0));
            quads.push(Quad::outline(bx, by, bw, bh, radius, silicon::px(1.5, s), dash, t.agent, 1.0));
        } else if map {
            quads.push(Quad::rounded(bx, by, bw, bh, radius, t.bench, 1.0));
            quads.push(Quad::outline(bx, by, bw, bh, radius, silicon::px(1.0, s), dash, t.cell_edge, 1.0));
        } else {
            self.solid(quads, Rect::new(b.x, b.bottom(), b.w, 1.0), t.rule, 1.0);
        }
        if marked.chosen.as_ref() == Some(&l.row.place) {
            // (Inside the box of the one being read, which keeps its own.)
            let off = if here || dash > 0.0 { (3.0 * s).round() } else { 0.0 };
            quads.push(Quad::outline(bx + off, by + off, bw - off * 2.0, bh - off * 2.0, radius - off, silicon::px(2.0, s), 0.0, t.focus, 1.0));
        }
        let (mx, my) = (b.x + PAD, b.y + PAD);
        if let Some(n) = stop {
            let (x, y, side) = ((mx * s).round(), (my * s).round(), (MARK * s).round());
            let fill = if here { Some(t.agent) } else { done.then_some(t.label_documented) };
            match fill {
                Some(fill) => quads.push(Quad::rounded(x, y, side, side, side / 2.0, fill, 1.0)),
                None => quads.push(Quad::outline(x, y, side, side, side / 2.0, silicon::px(1.5, s), 0.0, t.ink2, 1.0)),
            }
            let mark = if n == 0 { "A".to_string() } else { n.to_string() };
            let shown = self.text(gpu, &mark, self.label_face(LOOK_TAG));
            self.put(quads, &shown, mx + (MARK - shown.w) / 2.0, my + (MARK - shown.h) / 2.0, if fill.is_some() { t.bench } else { t.ink_bright }, 1.0);
        }
        let words_x = mx + MARK + 10.0;
        let mut y = my;
        for line in &l.lines {
            let shown = self.text(gpu, line, l.look);
            self.put(quads, &shown, words_x, y, if here { t.ink_bright } else { t.ink }, 1.0);
            y += self.line_h(l.look);
        }
        for detail in &l.detail {
            let (shown, _) = self.fitted(gpu, detail, self.label_face(LOOK_TAG), b.right() - PAD - words_x);
            self.put(quads, &shown, words_x, y + 3.0, if here { t.ink_bright } else { t.ink2 }, 1.0);
            y += self.line_h(self.label_face(LOOK_TAG));
        }
    }

    /// One part a stop: done, the one being read (thicker; none in a
    /// preview), and the rest. (The rows say each in words.)
    pub(super) fn nav_parts(&self, quads: &mut Vec<Quad>, (x, y, w): (f32, f32, f32), total: usize, reading: Option<usize>, handled: &[Option<Handled>]) {
        let t = &self.theme;
        let parts = total.saturating_sub(1).max(1) as f32;
        let gap = if parts > 30.0 { 1.0 } else { 4.0 };
        let part = (w - gap * (parts - 1.0)) / parts;
        for n in 1..total {
            let done = handled.get(n - 1).is_some_and(Option::is_some);
            let here = reading == Some(n);
            let ink = if here {
                t.agent
            } else if done {
                t.label_documented
            } else {
                t.dim
            };
            let h = if here { 5.0 } else { 3.0 };
            self.solid(quads, Rect::new(x + (n - 1) as f32 * (part + gap), y + (5.0 - h) / 2.0, part, h), ink, 1.0);
        }
    }

    /// The quiet dotted ground under the run's map and its reader, left
    /// out of `clear`, where there are words.
    pub(super) fn dots(&self, quads: &mut Vec<Quad>, r: Rect, clear: Rect) {
        let (t, s) = (&self.theme, self.scale);
        let side = (1.5 * s).round().max(1.0);
        let ink = mix(t.die, t.frame, 0.17);
        let mut y = r.y + DOTS / 2.0;
        while y < r.bottom() {
            let mut x = r.x + DOTS / 2.0;
            while x < r.right() {
                if !clear.contains(x, y) {
                    quads.push(Quad::solid((x * s).round(), (y * s).round(), side, side, ink, 1.0));
                }
                x += DOTS;
            }
            y += DOTS;
        }
    }
}
