//! A plate's chip legs and their count boxes, drawn (where they go is
//! `scene/legs.rs`).

use super::*;

impl Scene {
    /// A plate's chip legs and their count boxes (`legs.rs`): copper for
    /// its children, magenta for its jumps; each count a bold number in a
    /// box edged in its legs' colour, on the die's ground. `right`: the
    /// jump legs on the plate's right edge.
    pub(super) fn legs_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, p: Rect, mini: Mini, right: bool, alpha: f32) {
        let t = self.theme.clone();
        let s = self.scale;
        let legs = crate::scene::legs::legs(p, mini.children, mini.jumps, right);
        let snap = |r: Rect| ((r.x * s).round(), (r.y * s).round(), (r.w * s).round().max(1.0), (r.h * s).round().max(1.0));
        let groups = [(legs.children, legs.children_count, t.bus_children), (legs.jumps, legs.jumps_count, t.bus_jumps)];
        for (rects, count, colour) in groups {
            // At the plate's fade (outside the lens, a lens change), like its words.
            for r in rects {
                let (x, y, w, h) = snap(r);
                quads.push(Quad::solid(x, y, w, h, colour, alpha));
            }
            if let Some(b) = count {
                let shown = self.text(gpu, &b.words, LOOK_KEY.bold());
                let w = shown.w + 8.0;
                let x = if b.right { b.x - w } else { b.x };
                let (bx, by, bw, bh) = snap(Rect::new(x, b.y, w, crate::scene::legs::BOX_H));
                quads.push(Quad::solid(bx, by, bw, bh, t.die, alpha));
                quads.push(Quad::outline(bx, by, bw, bh, 0.01, crate::looks::px(1.0, s), 0.0, colour, alpha));
                self.put(quads, &shown, x + 4.0, b.y + (crate::scene::legs::BOX_H - shown.h) / 2.0, t.ink, alpha);
            }
        }
    }
}
