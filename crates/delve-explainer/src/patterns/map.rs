//! The globe (the web kit's `_map.ts`): two continents' coasts and their
//! continental edges (a map asset: Natural Earth for consilience) on an
//! orthographic globe. One continent turns onto the other about a rotation
//! pole; `k` 0..1 is how far it has turned. A diagram: today's coasts.
//!
//! map-fit (S1) slides them together and draws the edge on; map-links (S3)
//! draws lines across the join, each with its label row.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::rc::Rc;

use serde_json::Value;
use tiny_skia::{Path, PathBuilder};

use super::kit::{clamp01, ease, fin, fin_with, Ctx};
use super::{cue_name, need};
use crate::canvas::Pen;
use crate::fonts::Face;
use crate::json::{pair, Obj};
use crate::lengths::Length;
use crate::sheet::{Assets, Cue};

type V3 = [f64; 3];
const D: f64 = PI / 180.0;

fn vec3(lon: f64, lat: f64) -> V3 {
    [(lat * D).cos() * (lon * D).cos(), (lat * D).cos() * (lon * D).sin(), (lat * D).sin()]
}

/// The map asset: the rotation (pole, degrees) and each side's land rings
/// and edge lines as unit vectors. `turned` is the side that turns.
#[derive(Debug)]
pub struct MapData {
    pole: V3,
    angle: f64,
    land: [Vec<Vec<V3>>; 2],
    edge: [Vec<Vec<V3>>; 2],
}

const SIDES: [&str; 2] = ["sa", "af"];

impl MapData {
    fn parse(v: &Value, name: &str) -> Result<MapData, String> {
        let o = Obj::new(v, &format!("asset \"{name}\""))?;
        let (plon, plat) = pair(o.req("pole", "the rotation pole, [lon, lat]")?, &o.here("pole"), "the rotation pole, [lon, lat]")?;
        let angle = o.num("angle", "degrees the first side turns")?;
        let rings = |key: &str| -> Result<[Vec<Vec<V3>>; 2], String> {
            let group = o.obj(key, "the two sides, sa and af, each a list of rings of [lon, lat]")?;
            let mut out: [Vec<Vec<V3>>; 2] = [Vec::new(), Vec::new()];
            for (si, side) in SIDES.iter().enumerate() {
                for (ri, ring) in group.arr(side, "rings of [lon, lat]")?.iter().enumerate() {
                    let pts = ring.as_array().ok_or_else(|| format!("{}[{ri}] should be a list of [lon, lat]", group.here(side)))?;
                    let mut r = Vec::with_capacity(pts.len());
                    for (pi, p) in pts.iter().enumerate() {
                        let (lon, lat) = pair(p, &format!("{}[{ri}][{pi}]", group.here(side)), "[lon, lat]")?;
                        r.push(vec3(lon, lat));
                    }
                    out[si].push(r);
                }
            }
            Ok(out)
        };
        Ok(MapData { pole: vec3(plon, plat), angle, land: rings("land")?, edge: rings("edge")? })
    }

    /// v turned by `a` radians about the pole (Rodrigues).
    fn rot(&self, v: V3, a: f64) -> V3 {
        let [kx, ky, kz] = self.pole;
        let (c, s) = (a.cos(), a.sin());
        let d = v[0] * kx + v[1] * ky + v[2] * kz;
        [
            v[0] * c + (ky * v[2] - kz * v[1]) * s + kx * d * (1.0 - c),
            v[1] * c + (kz * v[0] - kx * v[2]) * s + ky * d * (1.0 - c),
            v[2] * c + (kx * v[1] - ky * v[0]) * s + kz * d * (1.0 - c),
        ]
    }
}

fn load_map(o: &Obj, assets: &mut Assets) -> Result<Rc<MapData>, String> {
    let name = o.str("map", "the map asset's name")?;
    let v = assets.json(&name)?;
    MapData::parse(&v, &name).map(Rc::new)
}

/// Where the camera looks: the view's centre (lon, lat), the globe's radius
/// and its centre's height on screen, px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    lon: f64,
    lat: f64,
    r: f64,
    cy: f64,
}

impl View {
    fn parse(o: &Obj, key: &str) -> Result<View, String> {
        let v = o.obj(key, "a view: { \"lon\", \"lat\", \"r\", \"cy\" }")?;
        v.known(&["lon", "lat", "r", "cy"])?;
        Ok(View { lon: v.num("lon", "the view's centre longitude")?, lat: v.num("lat", "the view's centre latitude")?, r: v.plus("r", "the globe's radius, px")?, cy: v.num("cy", "the globe centre's height, px")? })
    }
    fn lerp(a: View, b: View, k: f64) -> View {
        let l = |x: f64, y: f64| x + (y - x) * k;
        View { lon: l(a.lon, b.lon), lat: l(a.lat, b.lat), r: l(a.r, b.r), cy: l(a.cy, b.cy) }
    }
}

struct Globe<'a> {
    map: &'a MapData,
    view: View,
    cx: f64,
}

impl Globe<'_> {
    /// The screen point of v, or None on the far side.
    fn project(&self, v: V3) -> Option<(f32, f32)> {
        let (l0, p0) = (self.view.lon * D, self.view.lat * D);
        let x1 = v[0] * (-l0).cos() - v[1] * (-l0).sin();
        let y1 = v[0] * (-l0).sin() + v[1] * (-l0).cos();
        let z1 = v[2];
        let x2 = x1 * p0.cos() + z1 * p0.sin();
        let z2 = -x1 * p0.sin() + z1 * p0.cos();
        if x2 < 0.0 {
            return None;
        }
        Some(((self.cx + self.view.r * y1) as f32, (self.view.cy - self.view.r * z2) as f32))
    }

    fn at(&self, side: usize, lon: f64, lat: f64, k: f64) -> Option<(f32, f32)> {
        let v = vec3(lon, lat);
        self.project(if side == 0 { self.map.rot(v, k * self.map.angle * D) } else { v })
    }

    /// A ring as Canvas2D would trace it: the pen lifts over the far side;
    /// `frac` of its points (drawing on).
    fn path(&self, ring: &[V3], a: f64, close: bool, frac: f64) -> Option<Path> {
        let mut pb = PathBuilder::new();
        let n = 2usize.max((ring.len() as f64 * frac).ceil() as usize).min(ring.len());
        let mut pen = false;
        for v in &ring[..n] {
            let v = if a != 0.0 { self.map.rot(*v, a) } else { *v };
            match self.project(v) {
                None => pen = false,
                Some((x, y)) => {
                    if pen {
                        pb.line_to(x, y);
                    } else {
                        pb.move_to(x, y);
                    }
                    pen = true;
                }
            }
        }
        if close {
            pb.close();
        }
        pb.finish()
    }

    /// The sea disc, both coasts, and the edge drawn on by `edge` (0..1).
    fn draw(&self, cx: &mut Ctx, k: f64, alpha: f32, edge: f64, edge_a: f32) {
        let ang = k * self.map.angle * D;
        cx.c.save();
        cx.c.set_alpha(alpha);
        let disc = (self.cx as f32, self.view.cy as f32, self.view.r as f32);
        if let Some(p) = crate::canvas::circle(disc.0, disc.1, disc.2) {
            let ink2 = cx.col("ink2", 1.0);
            cx.c.fill(&p, ink2);
            let rim = cx.col("bone", 0.14);
            cx.c.stroke(&p, rim, &Pen::round(1.5));
        }
        if edge > 0.0 {
            let coral = cx.col("coral", 0.95 * edge_a);
            for side in 0..2 {
                for line in &self.map.edge[side] {
                    if let Some(p) = self.path(line, if side == 0 { ang } else { 0.0 }, false, edge) {
                        cx.c.stroke(&p, coral, &Pen::round(4.0));
                    }
                }
            }
        }
        let (land, coast) = (cx.col("graphite", 0.45), cx.col("bone", 0.85));
        for side in 0..2 {
            for ring in &self.map.land[side] {
                if let Some(p) = self.path(ring, if side == 0 { ang } else { 0.0 }, true, 1.0) {
                    cx.c.fill(&p, land);
                    cx.c.stroke(&p, coast, &Pen::round(2.0));
                }
            }
        }
        cx.c.restore();
    }
}

#[derive(Debug, Clone)]
pub struct Fit {
    map: Rc<MapData>,
    pub appear: Length,
    from: View,
    to: View,
}

impl Fit {
    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>, assets: &mut Assets) -> Result<Fit, String> {
        o.known(&["map", "appear", "from", "to"])?;
        need(cues, "slide", true, "the slide")?;
        need(cues, "edge", true, "the edge drawing on")?;
        Ok(Fit { map: load_map(o, assets)?, appear: Length::setting_or(o, "appear", 0.8, "how long the globe takes to fade in")?, from: View::parse(o, "from")?, to: View::parse(o, "to")? })
    }

    pub fn draw(&self, cx: &mut Ctx) {
        let t = cx.t;
        let k = ease::in_out_cubic(clamp01((t - cx.at("slide")) / cx.dur("slide").max(1e-6)));
        let g = Globe { map: &self.map, view: View::lerp(self.from, self.to, k), cx: cx.w() as f64 / 2.0 };
        let up = fin_with(t, cx.at("start"), self.appear.secs, ease::out_quad) as f32;
        let edge = ease::in_out_quad(clamp01((t - cx.at("edge")) / cx.dur("edge").max(1e-6)));
        g.draw(cx, k, up, edge, 1.0);
    }
}

#[derive(Debug, Clone)]
struct Link {
    cue: String,
    name: String,
    rest: String,
    sa: (f64, f64),
    af: (f64, f64),
}

#[derive(Debug, Clone)]
pub struct Links {
    map: Rc<MapData>,
    view: View,
    edge_alpha: f32,
    pub draw: Length,
    rows_y: f32,
    rows_step: f32,
    rows_size: f32,
    links: Vec<Link>,
}

impl Links {
    /// The labels' size, px (checked against the smallest type at load).
    pub fn type_size(&self) -> f32 {
        self.rows_size
    }

    pub fn parse(o: &Obj, cues: &BTreeMap<String, Cue>, assets: &mut Assets) -> Result<Links, String> {
        o.known(&["map", "view", "edge_alpha", "draw", "rows", "links"])?;
        let rows = o.obj("rows", "the label rows: { \"y\", \"step\", \"size\" }")?;
        rows.known(&["y", "step", "size"])?;
        let mut links = Vec::new();
        for (i, lv) in o.arr("links", "the lines across the join")?.iter().enumerate() {
            let lp = format!("{}[{i}]", o.here("links"));
            let l = Obj::new(lv, &lp)?;
            l.known(&["cue", "name", "rest", "sa", "af"])?;
            let rest = l.str("rest", "the label (after the name, if any)")?;
            let name = l.opt_str("name", "the italic name it starts with")?.unwrap_or_default();
            if name.is_empty() && rest.matches('↔').count() != 1 {
                return Err(format!("{lp}: a label with no name is two places joined by one ↔"));
            }
            links.push(Link {
                cue: cue_name(&l, "cue", cues, "the cue its line lands on")?,
                name,
                rest,
                sa: pair(l.req("sa", "[lon, lat] on the turned side")?, &l.here("sa"), "[lon, lat]")?,
                af: pair(l.req("af", "[lon, lat] on the other side")?, &l.here("af"), "[lon, lat]")?,
            });
        }
        let size = rows.plus("size", "px")? as f32;
        Ok(Links {
            map: load_map(o, assets)?,
            view: View::parse(o, "view")?,
            edge_alpha: o.plus_or("edge_alpha", 0.35, "how strong the edge shows, 0 to 1")? as f32,
            draw: Length::setting_or(o, "draw", 0.6, "how long each line takes to draw, ending on its cue")?,
            rows_y: rows.num("y", "the first row's baseline, px")? as f32,
            rows_step: rows.num("step", "px between rows")? as f32,
            rows_size: size,
            links,
        })
    }

    /// A label's runs: the italic name and the rest, or two places either
    /// side of a ↔ from the maths face.
    fn parts(l: &Link) -> Vec<(String, Face)> {
        if !l.name.is_empty() {
            return vec![(l.name.clone(), Face::SerifItalic), (l.rest.clone(), Face::Serif)];
        }
        let (a, b) = l.rest.split_once('↔').unwrap_or((&l.rest, ""));
        vec![(a.to_string(), Face::Serif), ("↔".into(), Face::Math), (b.to_string(), Face::Serif)]
    }

    pub fn strings(&self) -> Vec<(String, Face)> {
        self.links.iter().flat_map(Self::parts).collect()
    }

    pub fn draw(&self, cx: &mut Ctx) {
        let t = cx.t;
        let g = Globe { map: &self.map, view: self.view, cx: cx.w() as f64 / 2.0 };
        g.draw(cx, 1.0, 1.0, 1.0, self.edge_alpha);
        for l in &self.links {
            let at = cx.at(&l.cue);
            let p = ease::in_out_cubic(clamp01((t - (at - self.draw.secs)) / self.draw.secs.max(1e-6)));
            if p <= 0.0 {
                continue;
            }
            let (Some(a), Some(b)) = (g.at(0, l.sa.0, l.sa.1, 1.0), g.at(1, l.af.0, l.af.1, 1.0)) else { continue };
            let tip = (a.0 + (b.0 - a.0) * p as f32, a.1 + (b.1 - a.1) * p as f32);
            let bone = cx.col("bone", 0.95);
            cx.c.line(a, tip, bone, &Pen { width: 4.0, cap: tiny_skia::LineCap::Round, join: tiny_skia::LineJoin::Miter, dash: None });
            let coral = cx.col("coral", 1.0);
            cx.c.disc(a.0, a.1, 9.0, coral);
            cx.c.disc(tip.0, tip.1, 12.0, coral);
        }
        for (k, l) in self.links.iter().enumerate() {
            let a = fin(t, cx.at(&l.cue) - 0.1, 0.4) as f32;
            if a <= 0.0 {
                continue;
            }
            let parts = Self::parts(l);
            let size = self.rows_size;
            let width: f32 = parts.iter().map(|(s, f)| cx.fonts.measure(s, *f, size)).sum();
            let mut x = cx.w() / 2.0 - width / 2.0;
            let y = self.rows_y + k as f32 * self.rows_step + (1.0 - a) * 14.0;
            cx.c.save();
            cx.c.alpha(a);
            let bone = cx.col("bone", 1.0);
            for (s, f) in parts {
                x += cx.c.text(cx.fonts, &s, f, size, x, y, bone);
            }
            cx.c.restore();
        }
    }
}
