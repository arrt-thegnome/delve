//! chart: numbers as a picture, two kinds. A `line` is a plot box with
//! thin axes and labelled ticks (an optional log y scale); on its cue the
//! line draws itself left to right through the sheet's points, straight
//! segments, and one optional bend gets a coral mark and label on its own
//! cue. `bars` are 1 to 4 horizontal bars on one scale, each growing from 0
//! to its value on its own cue; one may be coral, and a bar may move once
//! more to a new value while its words cross-fade.
//!
//! The pattern never invents, fits or smooths a value: what it draws is
//! the sheet's numbers. Motion is one-shot: every move happens once, on
//! its cue, and holds.

mod bars;
mod line;

use std::collections::BTreeMap;

use super::kit::{fin, Ctx};
use super::loops::{Bbox, SHORTS_RIGHT};
use super::{cue_ref, need};
use crate::fonts::{Face, Fonts};
use crate::json::Obj;
use crate::lengths::Length;
use crate::sheet::{Assets, Cue, CueAt, Sheet};

pub use bars::Bars;
pub use line::Line;

/// The plot area, (x, y, w, h) in px.
pub type Plot = (f32, f32, f32, f32);

/// A row's height in its box, times the size (ascent 0.8, descent 0.25).
const ROW: f32 = 1.05;
const ASCENT: f32 = 0.8;
/// Rows of a wrapped label apart, times the size.
const LINE_HEIGHT: f32 = 1.22;
/// The kit's strip band starts this far above `layout.foot_y` (`kit::strip`),
/// and the source line's band runs on below it.
const STRIP_ABOVE_FOOT: f32 = 98.0;

#[derive(Debug, Clone)]
pub enum Kind {
    Line(Box<Line>),
    Bars(Bars),
}

#[derive(Debug, Clone)]
pub struct Chart {
    plot: Option<Plot>,
    appear: CueAt,
    appear_for: Length,
    size: f32,
    face: Face,
    kind: Kind,
}

/// One label laid out: what it is in words (for the check), its words,
/// its rows (left x, baseline) and the box it inks.
#[derive(Debug, Clone)]
pub struct Label {
    pub what: String,
    pub text: String,
    pub size: f32,
    pub rows: Vec<(String, f32, f32)>,
    pub bbox: Bbox,
    /// Bar k's value words, before and after its `to`: they share a spot on
    /// purpose (they cross-fade there), so the check doesn't call that pair
    /// over each other. None for every other label.
    pub words_of_bar: Option<usize>,
}

/// Where a one-row label hangs from its anchor x.
#[derive(Debug, Clone, Copy)]
pub enum Anchor {
    Left,
    Centre,
    Right,
}

impl Label {
    /// One row, its box's top at `top`.
    #[allow(clippy::too_many_arguments, reason = "a label's words, face, size and place")]
    pub fn one(fonts: &mut Fonts, what: String, text: &str, face: Face, size: f32, x: f32, top: f32, anchor: Anchor) -> Label {
        let w = fonts.measure(text, face, size);
        let left = match anchor {
            Anchor::Left => x,
            Anchor::Centre => x - w / 2.0,
            Anchor::Right => x - w,
        };
        let base = top + ASCENT * size;
        Label { what, text: text.into(), size, rows: vec![(text.into(), left, base)], bbox: (left, top, left + w, top + ROW * size), words_of_bar: None }
    }

    /// Rows wrapped to `rows`, left-aligned at `left`, the box's top at `top`.
    pub fn block(what: String, text: &str, size: f32, rows: Vec<(String, f32)>, left: f32, top: f32) -> Label {
        let w = rows.iter().map(|r| r.1).fold(0.0, f32::max);
        let n = rows.len().max(1) as f32;
        let laid = rows.into_iter().enumerate().map(|(i, (r, _))| (r, left, top + ASCENT * size + i as f32 * LINE_HEIGHT * size)).collect();
        Label { what, text: text.into(), size, rows: laid, bbox: (left, top, left + w, top + (n - 1.0) * LINE_HEIGHT * size + ROW * size), words_of_bar: None }
    }

    /// A wrapped block's (width, height) before it's placed.
    pub fn block_size(rows: &[(String, f32)], size: f32) -> (f32, f32) {
        let w = rows.iter().map(|r| r.1).fold(0.0, f32::max);
        (w, (rows.len().max(1) as f32 - 1.0) * LINE_HEIGHT * size + ROW * size)
    }

    pub fn draw(&self, cx: &mut Ctx, face: Face, colour: &str, a: f32) {
        if a <= 0.0 {
            return;
        }
        let col = cx.col(colour, a);
        for (row, x, y) in &self.rows {
            cx.c.text(cx.fonts, row, face, self.size, *x, *y, col);
        }
    }
}

fn overlap(a: Bbox, b: Bbox) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

impl Chart {
    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>, assets: &mut Assets) -> Result<Chart, String> {
        let kind = o.str("kind", "\"line\" or \"bars\"")?;
        const SHARED: [&str; 6] = ["kind", "box", "appear", "appear_for", "size", "face"];
        let own: &[&str] = match kind.as_str() {
            "line" => &["x", "y", "points", "draw", "bend"],
            "bars" => &["max", "bars", "grow_for", "gap", "thickness", "labels"],
            other => return Err(format!("{} is \"{other}\"; a chart is \"line\" or \"bars\"", o.here("kind"))),
        };
        o.known(&[&SHARED[..], own].concat())?;
        let plot = match o.opt_obj("box")? {
            None => None,
            Some(b) => {
                b.known(&["x", "y", "w", "h"])?;
                let side = |key: &str, what: &str| -> Result<f32, String> {
                    let v = b.plus(key, what)?;
                    if v <= 0.0 {
                        return Err(format!("{} is 0; a plot box has room (above 0)", b.here(key)));
                    }
                    Ok(v as f32)
                };
                Some((b.num("x", "the box's left, px")? as f32, b.num("y", "the box's top, px")? as f32, side("w", "its width, px")?, side("h", "its height, px")?))
            }
        };
        let appear = if o.has("appear") {
            cue_ref(o, "appear", cues, "the axes or the bars' labels appearing")?
        } else {
            need(cues, "chart", false, "the axes or the bars' labels appearing")?;
            CueAt { cue: "chart".into(), after: 0.0 }
        };
        let face_name = o.opt_str("face", "a face")?.unwrap_or_else(|| "mono".into());
        let face = Face::parse(&face_name).ok_or_else(|| format!("{} is \"{face_name}\"; the faces are {}", o.here("face"), Face::ALL.map(Face::name).join(", ")))?;
        let kind = match kind.as_str() {
            "line" => Kind::Line(Box::new(Line::parse(o, cues, assets)?)),
            _ => Kind::Bars(Bars::parse(o, cues)?),
        };
        Ok(Chart {
            plot,
            appear,
            appear_for: Length::setting_or(o, "appear_for", 0.5, "how long the axes or labels take to fade in")?,
            size: o.plus_or("size", 40.0, "the labels' size, px")? as f32,
            face,
            kind,
        })
    }

    /// The plot area on `sheet`'s frame: the sheet's box, or from the margin
    /// to a margin short of Shorts' right 140 px, y 420 to 1250.
    pub fn plot(&self, sheet: &Sheet) -> Plot {
        let m = sheet.layout.margin;
        self.plot.unwrap_or((m, 420.0, sheet.width as f32 - SHORTS_RIGHT - 2.0 * m, 830.0))
    }

    pub fn line(&self) -> Option<&Line> {
        match &self.kind {
            Kind::Line(l) => Some(l),
            Kind::Bars(_) => None,
        }
    }

    pub fn bars(&self) -> Option<&Bars> {
        match &self.kind {
            Kind::Bars(b) => Some(b),
            Kind::Line(_) => None,
        }
    }

    /// The sizes its settings set, checked against the smallest type at load.
    pub fn type_sizes(&self) -> Vec<(&'static str, f32)> {
        vec![("size", self.size)]
    }

    /// Its moves' lengths, for the check.
    pub fn lengths(&self) -> Vec<&Length> {
        let own = match &self.kind {
            Kind::Line(l) => l.lengths(),
            Kind::Bars(b) => b.lengths(),
        };
        std::iter::once(&self.appear_for).chain(own).collect()
    }

    /// Every string it draws, with its face.
    pub fn strings(&self) -> Vec<(String, Face)> {
        let words = match &self.kind {
            Kind::Line(l) => l.strings(),
            Kind::Bars(b) => b.strings(),
        };
        words.into_iter().map(|w| (w, self.face)).collect()
    }

    /// Every label, laid out on `sheet`'s frame (a bar's value labels where
    /// they come to rest).
    pub fn labels(&self, fonts: &mut Fonts, sheet: &Sheet) -> Vec<Label> {
        let plot = self.plot(sheet);
        match &self.kind {
            Kind::Line(l) => l.labels(fonts, plot, self.size, self.face),
            Kind::Bars(b) => b.labels(fonts, plot, self.size, self.face),
        }
    }

    /// What `delve explainer check` names: a label off the frame, past
    /// Shorts' right edge, in the frame's bottom quarter (Shorts' captions),
    /// in the band the kit's strip and source line darken (from
    /// `foot_y` − 98 down), or two labels over each other. Each in words.
    pub fn layout_problems(&self, fonts: &mut Fonts, sheet: &Sheet) -> Vec<String> {
        let (w, h) = (sheet.width as f32, sheet.height as f32);
        let band = sheet.layout.foot_y - STRIP_ABOVE_FOOT;
        let labels = self.labels(fonts, sheet);
        let p = self.plot(sheet);
        let mut parts: Vec<(String, Bbox)> = labels.iter().map(|l| (l.what.clone(), l.bbox)).collect();
        parts.push(("the plot box (settings.box)".into(), (p.0, p.1, p.0 + p.2, p.1 + p.3)));
        let mut out = Vec::new();
        for (name, b) in &parts {
            if b.0 < 0.0 || b.1 < 0.0 || b.2 > w || b.3 > h {
                out.push(format!("{name} runs off the frame; move it or make it smaller"));
            }
            if b.2 > w - SHORTS_RIGHT + 0.5 {
                out.push(format!("{name} runs past Shorts' right edge ({SHORTS_RIGHT} px); move it left or make it smaller"));
            }
            if b.3 > h * 0.75 {
                out.push(format!("{name} is in the frame's bottom quarter, under Shorts' captions; move it up"));
            } else if b.3 > band {
                out.push(format!("{name} reaches into the strip and source band (below y {band:.0}), where they'd be dimmed and written over; move it up"));
            }
        }
        for (i, a) in labels.iter().enumerate() {
            for b in &labels[i + 1..] {
                let one_bars_words = a.words_of_bar.is_some() && a.words_of_bar == b.words_of_bar;
                if !one_bars_words && overlap(a.bbox, b.bbox) {
                    out.push(format!("{} and {} are over each other; move one", a.what, b.what));
                }
            }
        }
        out
    }

    pub fn draw(&self, cx: &mut Ctx) {
        let plot = self.plot(cx.sheet);
        let a = fin(cx.t, cx.shot.time(&self.appear), self.appear_for.secs) as f32;
        match &self.kind {
            Kind::Line(l) => l.draw(cx, plot, a, self.size, self.face),
            Kind::Bars(b) => b.draw(cx, plot, a, self.size, self.face),
        }
    }
}
