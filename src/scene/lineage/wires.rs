//! The wire and legend kit (moved out of `lineage.rs` in split 1d): boxes,
//! wires and their routes, start marks and arrowheads, the ground mark,
//! and the key. The timeline's lineage layer calls these too.

use super::*;

impl Scene {
    /// A box with an edge: solid or dashed.
    pub(in crate::scene) fn panel_box(&self, quads: &mut Vec<Quad>, b: Rect, fill: Rgb, edge: Rgb, dashed: bool) {
        let s = self.scale;
        self.solid(quads, b, fill, 1.0);
        quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 1.0 * s, if dashed { 4.0 * s } else { 0.0 }, edge, 1.0));
    }

    /// A step's wire from `from` (the earlier page) to `to`, drawn as its
    /// words say: weight, zigzag, agent's route, pushed or pulled mark.
    pub(super) fn wire(&self, quads: &mut Vec<Quad>, from: [f32; 2], to: [f32; 2], step: &Step) {
        self.wire_route(quads, &zigged(&[from, to], step), step, false);
        self.wire_start(quads, from, [1.0, 0.0], step);
    }

    /// A step's route through `points` (logical, the zigzag's teeth in
    /// already), drawn as its words say: weight, agent's hollow route, FALSE
    /// dashed; with `dash_unsaid`, an unsaid how-known dashed too (the
    /// timeline's layer, step 6.8a).
    pub(in crate::scene) fn wire_route(&self, quads: &mut Vec<Quad>, points: &[[f32; 2]], step: &Step, dash_unsaid: bool) {
        self.wire_route_lit(quads, points, step, dash_unsaid, None);
    }

    /// `wire_route`, lit or dimmed (the timeline layer's selection, 6.8b):
    /// lit, a focus halo under it with a casing in the die between (the
    /// line reads on the die); dimmed, drawn in the dim role (its
    /// shape the same). None draws as `wire_route`.
    pub(in crate::scene) fn wire_route_lit(&self, quads: &mut Vec<Quad>, points: &[[f32; 2]], step: &Step, dash_unsaid: bool, lit: Option<bool>) {
        let t = &self.theme;
        let s = self.scale;
        let w = weight(step);
        let points: Vec<[f32; 2]> = points.iter().map(|p| [p[0] * s, p[1] * s]).collect();
        let agent = step.by_agent && step.label != Label::None;
        if lit == Some(true) {
            // The halo, then a casing in the die so the line itself reads
            // on the die (3:1), not on the halo.
            let core = if agent { w + 3.5 } else { w };
            quads.extend(polyline(&points, Stroke::new((core + 8.0) * s), t.focus, 0.45));
            quads.extend(polyline(&points, Stroke::new((core + 2.0) * s), t.die, 1.0));
        }
        let (line, agent_ink) = if lit == Some(false) { (t.dim, t.dim) } else { (t.trace_documented, t.agent) };
        if agent {
            quads.extend(polyline(&points, Stroke::new((w + 3.5) * s).hollow(1.6 * s), agent_ink, 1.0));
        } else if step.label == Label::False {
            quads.extend(polyline(&points, Stroke::new(w * s).dashed(6.0 * s, 4.0 * s), line, 1.0));
        } else if dash_unsaid && step.known.is_none() {
            quads.extend(polyline(&points, Stroke::new(w * s).dashed(4.0 * s, 4.0 * s), line, 1.0));
        } else {
            quads.extend(polyline(&points, Stroke::new(w * s), line, 1.0));
        }
    }

    /// A step's start mark at `from`, pointing along `dir` (a unit step,
    /// right or left, up or down): PUSHED a filled triangle, PULLED a ring.
    pub(in crate::scene) fn wire_start(&self, quads: &mut Vec<Quad>, from: [f32; 2], dir: [f32; 2], step: &Step) {
        self.wire_start_dim(quads, from, dir, step, false);
    }

    /// `wire_start`, in the dim role while `dim` (6.8b's dimmed lines).
    pub(in crate::scene) fn wire_start_dim(&self, quads: &mut Vec<Quad>, from: [f32; 2], dir: [f32; 2], step: &Step, dim: bool) {
        let t = &self.theme;
        let s = self.scale;
        match step.push {
            Some(delve::graph::Push::Pushed) => self.triangle_to(quads, [from[0] + dir[0] * 3.0, from[1] + dir[1] * 3.0], dir, 14.0, 7.0, if dim { t.dim } else { t.hot }),
            Some(delve::graph::Push::Pulled) => {
                let (cx, cy) = (from[0] + dir[0] * 9.0, from[1] + dir[1] * 9.0);
                quads.push(Quad::circle(cx * s, cy * s, 11.0 * s, t.die, 1.0));
                quads.push(Quad::ring(cx * s, cy * s, 11.0 * s, 2.0 * s, if dim { t.dim } else { t.ink2 }, 1.0));
            }
            None => {}
        }
    }

    /// A filled triangle, its base at `base`, pointing along `dir` (right
    /// or left, up or down), `len` long, `half` wide each side (drawn as
    /// thin columns or rows).
    pub(in crate::scene) fn triangle_to(&self, quads: &mut Vec<Quad>, base: [f32; 2], dir: [f32; 2], len: f32, half: f32, colour: Rgb) {
        let s = self.scale;
        let step = 0.5 / s.max(1.0);
        let across = dir[0].abs() >= dir[1].abs();
        let sign = if across { dir[0].signum() } else { dir[1].signum() };
        let mut dx = 0.0;
        while dx < len {
            let h = half * (1.0 - dx / len);
            // Each thin slice starts `dx` along: rightward and downward
            // slices grow from it, leftward and upward ones end at it.
            let at = if sign >= 0.0 { dx } else { -dx - step - 0.25 };
            if across {
                quads.push(Quad::solid((base[0] + at) * s, (base[1] - h) * s, (step + 0.25) * s, 2.0 * h * s, colour, 1.0));
            } else {
                quads.push(Quad::solid((base[0] - h) * s, (base[1] + at) * s, 2.0 * h * s, (step + 0.25) * s, colour, 1.0));
            }
            dx += step;
        }
    }

    /// The ground mark: the line stops here.
    pub(in crate::scene) fn ground(&self, quads: &mut Vec<Quad>, x: f32, y: f32, colour: Rgb) {
        let s = self.scale;
        let line = |quads: &mut Vec<Quad>, a: [f32; 2], b: [f32; 2]| quads.push(segment_quad([a[0] * s, a[1] * s], [b[0] * s, b[1] * s], 1.7 * s, colour));
        line(quads, [x + 7.0, y - 7.0], [x + 7.0, y]);
        line(quads, [x, y], [x + 14.0, y]);
        line(quads, [x + 2.5, y + 3.5], [x + 11.5, y + 3.5]);
        line(quads, [x + 4.6, y + 7.0], [x + 9.4, y + 7.0]);
    }

    /// The key's items flowed into rows inside `w` from `x0`, its top at
    /// `y`: each item's place and the box round them (the lineage view's,
    /// and the timeline layer's, step 6.8a).
    pub(in crate::scene) fn legend_flow(&mut self, items: &[LegendItem], x0: f32, y: f32, w: f32) -> (Vec<(Rect, LegendItem)>, Rect) {
        let item_h = 20.0;
        let left = x0 + PAD + 10.0;
        let mut x = left;
        let mut row_y = y + 6.0;
        let mut out = Vec::new();
        for &item in items {
            let words_w = if item == LegendItem::Key { self.measure(item.words(), LOOK_HEAD) } else { self.measure(item.words(), LOOK_NOTE) };
            let iw = item.mark_w() + if item.mark_w() > 0.0 { 8.0 } else { 0.0 } + words_w;
            if x + iw > x0 + w - PAD - 10.0 && x > left {
                x = left;
                row_y += item_h + 4.0;
            }
            out.push((Rect::new(x, row_y, iw, item_h), item));
            x += iw + 18.0;
        }
        (out, Rect::new(x0 + PAD, y, w - 2.0 * PAD, row_y + item_h + 6.0 - y))
    }

    /// The key drawn: its box, then each item's mark and words.
    pub(in crate::scene) fn legend_draw(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, items: &[(Rect, LegendItem)], b: Rect) {
        let t = self.theme.clone();
        self.panel_box(quads, b, t.die, t.rule, false);
        for &(rect, item) in items {
            self.legend_item(gpu, quads, rect, item);
        }
    }

    pub(super) fn legend_item(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, r: Rect, item: LegendItem) {
        let t = self.theme.clone();
        let cy = r.y + r.h / 2.0;
        let mark = item.mark_w();
        let doc = Step { label: Label::Documented, ..Step::default() };
        match item {
            LegendItem::Key => {}
            LegendItem::Known(k) => {
                let known = [delve::graph::Known::OwnWords, delve::graph::Known::Exposure, delve::graph::Known::Inference][k.min(2)];
                self.wire(quads, [r.x, cy], [r.x + mark, cy], &Step { known: Some(known), ..doc.clone() });
            }
            LegendItem::Disputed => {
                let s = self.scale;
                let pts: Vec<[f32; 2]> = crate::gpu::zigzag([r.x, cy], [r.x + mark, cy], 6.0, 3).into_iter().map(|p| [p[0] * s, p[1] * s]).collect();
                quads.extend(polyline(&pts, Stroke::new(2.0 * s), t.trace_documented, 1.0));
            }
            // (Narrower than a zigzag needs: the route alone.)
            LegendItem::Agent => self.wire(quads, [r.x, cy], [r.x + mark, cy], &Step { by_agent: true, label: Label::Disputed, known: Some(delve::graph::Known::Exposure), ..Step::default() }),
            LegendItem::Pushed => self.wire(quads, [r.x, cy], [r.x + mark, cy], &Step { push: Some(delve::graph::Push::Pushed), known: Some(delve::graph::Known::Exposure), ..doc.clone() }),
            LegendItem::Pulled => self.wire(quads, [r.x, cy], [r.x + mark, cy], &Step { push: Some(delve::graph::Push::Pulled), known: Some(delve::graph::Known::Exposure), ..doc.clone() }),
            LegendItem::Stops => self.ground(quads, r.x + 2.0, cy - 1.0, t.dim),
            LegendItem::Unsaid => self.wire_route(quads, &[[r.x, cy], [r.x + mark, cy]], &Step { label: Label::Documented, ..Step::default() }, true),
        }
        let (look, colour) = match item {
            LegendItem::Key => (LOOK_HEAD, t.ink),
            LegendItem::Pushed => (LOOK_NOTE, t.hot),
            _ => (LOOK_NOTE, t.ink2),
        };
        let shown = self.text(gpu, item.words(), look);
        let x = r.x + if mark > 0.0 { mark + 8.0 } else { 0.0 };
        self.put(quads, &shown, x, cy - shown.h / 2.0, colour, 1.0);
    }
}
