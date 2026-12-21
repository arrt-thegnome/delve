//! ridge (S4): a mid-ocean ridge from above. The coral crest draws on and
//! the floor moves away from it (a pair of arrows, once). Each field
//! reversal leaves a stripe that rides outward on both sides at once; then
//! coral arcs join each stripe edge to its mirror image. A diagram: real
//! anomalies are noisy wiggles on a ship's track, not clean bands.

use std::collections::BTreeMap;

use tiny_skia::{LineCap, LineJoin};

use super::kit::{clamp01, ease, fin, Ctx};
use super::tear::rect;
use super::{cue_ref, need};
use crate::canvas::{polyline, Pen};
use crate::fonts::Face;
use crate::json::Obj;
use crate::lengths::Length;
use crate::sheet::{Cue, CueAt};

#[derive(Debug, Clone)]
pub struct Ridge {
    plot: (f32, f32, f32, f32),
    appear: CueAt,
    pub appear_for: Length,
    reversals: Vec<f64>,
    pub crest_label: String,
}

impl Ridge {
    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>) -> Result<Ridge, String> {
        o.known(&["plot", "appear", "appear_for", "reversals", "crest_label"])?;
        need(cues, "centre", false, "the crest drawing on")?;
        need(cues, "spread", true, "the floor spreading")?;
        need(cues, "mirror", false, "the mirror arcs")?;
        let mut reversals = Vec::new();
        for (i, v) in o.arr("reversals", "when each field reversal happens, as fractions 0..1 of the spread")?.iter().enumerate() {
            let f = v.as_f64().filter(|f| (0.0..=1.0).contains(f)).ok_or_else(|| format!("{}[{i}] should be a fraction from 0 to 1 of the spread", o.here("reversals")))?;
            if reversals.last().is_some_and(|last| f <= *last) {
                return Err(format!("{}[{i}] is {f}: reversals run in order", o.here("reversals")));
            }
            reversals.push(f);
        }
        Ok(Ridge {
            plot: rect(o, "plot")?,
            appear: cue_ref(o, "appear", cues, "when the diagram fades in")?,
            appear_for: Length::setting_or(o, "appear_for", 0.6, "how long the diagram's fade takes")?,
            reversals,
            crest_label: o.opt_str("crest_label", "the crest's label")?.unwrap_or_else(|| "RIDGE".into()),
        })
    }

    /// When each field reversal happens, as fractions 0..1 of the spread
    /// (the step sound's ticks land on them).
    pub fn reversals(&self) -> &[f64] {
        &self.reversals
    }

    pub fn draw(&self, cx: &mut Ctx) {
        let t = cx.t;
        let (dx, dy, dw, dh) = self.plot;
        let mid = cx.w() / 2.0;
        let up = fin(t, cx.shot.time(&self.appear), self.appear_for.secs) as f32;
        let (spread, spread_for) = (cx.at("spread"), cx.dur("spread").max(1e-6));
        let v = (dw as f64 / 2.0 - 24.0) / spread_for; // px a second
        let el = (t - spread).clamp(0.0, spread_for);
        let s = el * v; // how far the new floor reaches from the crest
        // The stripe edges born so far, by their distance from the crest (newest nearest).
        let edges: Vec<f64> = self.reversals.iter().map(|f| (el - f * spread_for) * v).filter(|d| *d > 0.0).collect();

        cx.c.save();
        cx.c.set_alpha(up);
        let ink2 = cx.col("ink2", 1.0);
        cx.c.fill_rect(dx, dy, dw, dh, ink2);
        let frame = cx.col("bone", 0.4);
        cx.c.stroke_rect(dx, dy, dw, dh, frame, &Pen::new(2.0));
        // The new floor: bands between edges, the newest (at the crest) in
        // today's field (bone), each one outward one flip older.
        if s > 0.0 {
            let mut marks = vec![0.0];
            marks.extend(edges.iter().rev().copied());
            marks.push(s);
            for (i, w) in marks.windows(2).enumerate() {
                let (a, b) = (w[0] as f32, w[1] as f32);
                let c = if i % 2 == 0 { cx.col("bone", 0.78) } else { cx.col("graphite", 0.5) };
                for dir in [-1.0f32, 1.0] {
                    let (x0, x1) = (mid + dir * a, mid + dir * b);
                    cx.c.fill_rect(x0.min(x1), dy + 1.0, (x1 - x0).abs(), dh - 2.0, c);
                }
            }
        }
        // The crest.
        let cr = ease::in_out_quad(clamp01((t - cx.at("centre")) / 0.6)) as f32;
        let mut caps = Pen::new(3.0);
        if cr > 0.0 {
            let coral = cx.col("coral", 1.0);
            cx.c.line((mid, dy), (mid, dy + dh * cr), coral, &Pen::new(6.0));
            // The floor moving away from the crest: a pair of arrows, once.
            let ar = fin(t, cx.at("centre") + 0.5, 0.4) as f32;
            if ar > 0.0 {
                cx.c.set_alpha(up * ar);
                let c = cx.col("coral", 0.95);
                let pen = Pen { width: 4.0, cap: LineCap::Round, join: LineJoin::Miter, dash: None };
                for dir in [-1.0f32, 1.0] {
                    let y = dy + dh + 46.0;
                    let (x0, x1) = (mid + dir * 80.0, mid + dir * (170.0 + 20.0 * ar));
                    // One path, as on the web, so the strokes don't double where they meet.
                    let mut pb = tiny_skia::PathBuilder::new();
                    pb.move_to(x0, y);
                    pb.line_to(x1, y);
                    pb.move_to(x1, y);
                    pb.line_to(x1 - dir * 16.0, y - 12.0);
                    pb.move_to(x1, y);
                    pb.line_to(x1 - dir * 16.0, y + 12.0);
                    if let Some(p) = pb.finish() {
                        cx.c.stroke(&p, c, &pen);
                    }
                }
                cx.c.set_alpha(up);
                // (On the web the round caps stay set for the arcs below.)
                caps.cap = LineCap::Round;
            }
        }
        // The mirror: a coral arc over the diagram from each stripe edge to its twin.
        let mi = ease::in_out_cubic(clamp01((t - cx.at("mirror")) / 0.7));
        if mi > 0.0 {
            let c = cx.col("coral", 0.9);
            for d in &edges {
                let d = *d as f32;
                let h = 26.0 + d * 0.12;
                let n = 32;
                let pts: Vec<(f32, f32)> = (0..=((n as f64 * mi).ceil() as usize))
                    .map(|i| {
                        let u = (i as f32 / n as f32).min(1.0);
                        (mid - d + 2.0 * d * u, dy - 10.0 - h * (std::f32::consts::PI * u).sin())
                    })
                    .collect();
                if let Some(p) = polyline(&pts, false) {
                    cx.c.stroke(&p, c, &caps);
                }
            }
        }
        cx.c.restore();

        // The crest's label.
        let la = fin(t, cx.at("centre") + 0.3, 0.4) as f32;
        if la > 0.0 {
            cx.c.save();
            cx.c.alpha(la);
            let small = cx.sheet.layout.small;
            let coral = cx.col("coral", 1.0);
            cx.c.text_centered(cx.fonts, &self.crest_label, Face::MonoMedium, small, mid, dy + dh + 58.0, coral);
            cx.c.restore();
        }
    }
}
