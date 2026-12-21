//! tear (S2): a sheet of newsprint drawn as code (its print is bars, not
//! letters: no fake text). It tears in two, the halves pull apart, fit back
//! by their edges, then the lines of print light one by one across the
//! tear: Wegener's test. The tear's shape and the bars' widths are seeded
//! (the web kit's mulberry32), the same every render and as on the web.

use std::collections::BTreeMap;

use super::kit::{clamp01, ease, fin, Ctx, Mulberry};
use super::need;
use crate::canvas::{circle, polyline, Pen};
use crate::json::Obj;
use crate::lengths::Length;
use crate::sheet::Cue;

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Debug, Clone)]
pub struct Tear {
    sheet: Rect,
    row_top: f32,
    row_step: f32,
    pub row_every: Length,
    tear: Vec<(f32, f32)>,
    rows: Vec<Vec<(f32, f32)>>,
}

pub(super) fn rect(o: &Obj, key: &str) -> Result<(f32, f32, f32, f32), String> {
    let r = o.obj(key, "a box: { \"x\", \"y\", \"w\", \"h\" } in px")?;
    r.known(&["x", "y", "w", "h"])?;
    Ok((r.num("x", "px")? as f32, r.num("y", "px")? as f32, r.plus("w", "px")? as f32, r.plus("h", "px")? as f32))
}

impl Tear {
    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>) -> Result<Tear, String> {
        o.known(&["sheet", "rows", "row_top", "row_step", "seed", "row_every"])?;
        need(cues, "paper", false, "the sheet appearing")?;
        need(cues, "tear", true, "the tear running down")?;
        need(cues, "apart", true, "the halves pulling apart")?;
        need(cues, "fit", true, "the halves fitting back")?;
        need(cues, "print", false, "the first line of print lighting")?;
        let (x, y, w, h) = rect(o, "sheet")?;
        let sh = Rect { x, y, w, h };
        let n = o.plus("rows", "how many lines of print")?;
        if n.fract() != 0.0 || n > 60.0 {
            return Err(format!("{} is {n}; it should be a whole number up to 60", o.here("rows")));
        }
        let seed = o.plus_or("seed", 1912.0, "the seed for the tear and the bars")? as u32;
        // The same draws in the same order as tear.ts: the tear's 37 points, then each row's bars.
        let mut rnd = Mulberry::new(seed);
        let tear = (0..=36)
            .map(|i| {
                let y = sh.y as f64 - 12.0 + ((sh.h as f64 + 24.0) * i as f64) / 36.0;
                let x = sh.x as f64 + sh.w as f64 * 0.5 + (rnd.next() - 0.5) * 34.0 + (i as f64 * 0.7).sin() * 12.0;
                (x as f32, y as f32)
            })
            .collect();
        let rows = (0..n as usize)
            .map(|_| {
                let mut bars = Vec::new();
                let mut x = sh.x as f64 + 40.0;
                while x < (sh.x + sh.w) as f64 - 70.0 {
                    let w = 30.0 + rnd.next() * 90.0;
                    bars.push((x as f32, w.min((sh.x + sh.w) as f64 - 40.0 - x) as f32));
                    x += w + 16.0;
                }
                bars
            })
            .collect();
        Ok(Tear {
            sheet: sh,
            row_top: o.num("row_top", "px from the sheet's top to the first line of print")? as f32,
            row_step: o.plus("row_step", "px between lines of print")? as f32,
            row_every: Length::setting(o, "row_every", "the time between one line lighting and the next")?,
            tear,
            rows,
        })
    }

    fn tear_x(&self, y: f32) -> f32 {
        for w in self.tear.windows(2) {
            let ((x0, y0), (x1, y1)) = (w[0], w[1]);
            if y <= y1 {
                return x0 + ((x1 - x0) * (y - y0)) / (y1 - y0);
            }
        }
        self.tear.last().map_or(0.0, |p| p.0)
    }

    fn piece(&self, left: bool) -> Option<tiny_skia::Path> {
        let (sh, pad) = (self.sheet, 30.0);
        let edge = if left { sh.x - pad } else { sh.x + sh.w + pad };
        let mut pts = vec![(edge, sh.y - pad)];
        pts.extend(self.tear.iter().copied());
        pts.push((edge, sh.y + sh.h + pad));
        polyline(&pts, true)
    }

    fn lit(&self, cx: &Ctx, r: usize) -> f32 {
        fin(cx.t, cx.at("print") + r as f64 * self.row_every.secs, 0.2) as f32
    }

    fn paper(&self, cx: &mut Ctx) {
        let sh = self.sheet;
        let ink2 = cx.col("ink2", 1.0);
        cx.c.fill_rect(sh.x, sh.y, sh.w, sh.h, ink2);
        // The masthead and headline: thick bars.
        let ash = cx.col("ash", 0.75);
        cx.c.fill_rect(sh.x + 40.0, sh.y + 40.0, sh.w - 80.0, 34.0, ash);
        let graphite = cx.col("graphite", 0.9);
        cx.c.fill_rect(sh.x + 40.0, sh.y + 104.0, sh.w * 0.62, 22.0, graphite);
        cx.c.fill_rect(sh.x + 40.0, sh.y + 138.0, sh.w * 0.4, 22.0, graphite);
        for (r, bars) in self.rows.iter().enumerate() {
            let lit = self.lit(cx, r);
            let y = sh.y + self.row_top + r as f32 * self.row_step;
            let c = if lit > 0.0 { cx.col("bone", 0.35 + 0.6 * lit) } else { graphite };
            for &(x, w) in bars {
                cx.c.fill_rect(x, y, w, 14.0, c);
            }
        }
    }

    pub fn draw(&self, cx: &mut Ctx) {
        let t = cx.t;
        let up = fin(t, cx.at("paper"), 0.5) as f32;
        if up <= 0.0 {
            return;
        }
        let torn = clamp01((t - cx.at("tear")) / cx.dur("tear").max(1e-6));
        let apart = (ease::in_out_cubic(clamp01((t - cx.at("apart")) / cx.dur("apart").max(1e-6))) * (1.0 - ease::in_out_cubic(clamp01((t - cx.at("fit")) / cx.dur("fit").max(1e-6))))) as f32;
        let sh = self.sheet;
        let (mx, my) = (sh.x + sh.w / 2.0, sh.y + sh.h / 2.0);
        for left in [true, false] {
            let s = if left { -1.0 } else { 1.0 };
            let Some(piece) = self.piece(left) else { continue };
            cx.c.save();
            cx.c.alpha(up);
            cx.c.translate(mx + s * 80.0 * apart, my - s * 14.0 * apart);
            cx.c.rotate(s * 0.05 * apart);
            cx.c.translate(-mx, -my);
            cx.c.save();
            cx.c.clip(&piece);
            self.paper(cx);
            cx.c.restore();
            // The sheet's edge.
            cx.c.save();
            cx.c.clip(&piece);
            let edge = cx.col("bone", 0.55);
            cx.c.stroke_rect(sh.x, sh.y, sh.w, sh.h, edge, &Pen::new(2.0));
            cx.c.restore();
            cx.c.restore();
        }
        // The tear running down the sheet (gone once the halves part).
        if torn > 0.0 {
            let n = 2usize.max((self.tear.len() as f64 * torn).ceil() as usize).min(self.tear.len());
            if let Some(p) = polyline(&self.tear[..n], false) {
                let c = cx.col("bone", 0.75 * (1.0 - apart));
                cx.c.stroke(&p, c, &Pen::new(2.0));
            }
        }
        // A coral mark where each lit line of print crosses the tear.
        for r in 0..self.rows.len() {
            let lit = self.lit(cx, r);
            if lit <= 0.0 {
                continue;
            }
            let y = sh.y + self.row_top + r as f32 * self.row_step + 7.0;
            if let Some(p) = circle(self.tear_x(y), y, 8.0) {
                let c = cx.col("coral", lit);
                cx.c.fill(&p, c);
            }
        }
    }
}
