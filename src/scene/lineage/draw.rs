//! Drawing the lineage view (moved out of `lineage.rs` in split 1d): the
//! view in the map's place, and its cells, plates, list items and inked
//! pieces. The wires and the key are `wires.rs`.

use super::*;

impl Scene {
    // ---- drawing ----

    /// The view, in the map's place: its ground, then the plan, clipped
    /// to the view and scrolled. Fades in once on opening.
    pub(in crate::scene) fn lineage_quads(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        let r = self.lineage_rect();
        let mut plan = self.lineage_plan();
        let t = self.theme.clone();
        let s = self.scale;
        // Scroll limits, and the chosen page into view.
        if let Some(view) = self.lineage_view_mut() {
            view.scroll_max = (plan.h - r.h).max(0.0);
            view.scroll_x_max = (plan.w - r.w).max(0.0);
            if view.follow {
                view.follow = false;
                let chosen = view.chosen.clone();
                let found = plan.cells.iter().map(|c| (&c.id, c.rect)).chain(plan.items.iter().map(|i| (&i.id, i.rect))).find(|(id, _)| Some(*id) == chosen.as_ref()).map(|(_, rect)| rect);
                if let Some(c) = found {
                    if c.y < view.scroll {
                        view.scroll = (c.y - 8.0).max(0.0);
                    } else if c.bottom() > view.scroll + r.h {
                        view.scroll = (c.bottom() - r.h + 8.0).min(view.scroll_max);
                    }
                    if c.x < view.scroll_x {
                        view.scroll_x = (c.x - 8.0).max(0.0);
                    } else if c.right() > view.scroll_x + r.w {
                        view.scroll_x = (c.right() - r.w + 8.0).min(view.scroll_x_max);
                    }
                }
            }
            view.scroll = view.scroll.clamp(0.0, view.scroll_max);
            view.scroll_x = view.scroll_x.clamp(0.0, view.scroll_x_max);
        }
        let (ox, oy) = self.lineage_origin();
        // What a click lands on, for the pointer (`lineage_pointing`).
        let clickable: Vec<Rect> = plan
            .plates
            .iter()
            .map(|p| p.rect)
            .chain(plan.cells.iter().map(|c| c.rect))
            .chain(plan.items.iter().flat_map(|i| i.lines.iter().map(|l| l.rect).chain(std::iter::once(i.rect))))
            .map(|c| Rect::new(c.x + ox, c.y + oy, c.w, c.h))
            .filter(|c| c.overlaps(&r))
            .collect();
        if let Some(view) = self.lineage_view_mut() {
            view.clickable = clickable;
        }
        // The swap: a fade and a short settle, once (a cut with motion off).
        let settle = match self.cover_marks.swapped.filter(|_| self.transitions_on()) {
            Some(start) => crate::motion::playing(start, now, crate::motion::SWAP).map(crate::motion::soft_out),
            None => None,
        };
        let oy = oy + settle.map_or(0.0, |e| (1.0 - e) * crate::motion::SWAP_FROM);
        let mut quads = Vec::new();
        // The ground: the die's, with its grid.
        self.solid(&mut quads, r, t.die, 1.0);
        let mut gx = r.x + 28.0;
        while gx < r.right() {
            self.solid(&mut quads, Rect::new(gx, r.y, 1.0, r.h), t.die_fill, 1.0);
            gx += 28.0;
        }
        let mut gy = r.y + 28.0;
        while gy < r.bottom() {
            self.solid(&mut quads, Rect::new(r.x, gy, r.w, 1.0), t.die_fill, 1.0);
            gy += 28.0;
        }
        let mut content = Vec::new();
        let at = |rect: Rect| Rect::new(rect.x + ox, rect.y + oy, rect.w, rect.h);
        // The key.
        if !plan.legend.is_empty() {
            let b = at(plan.legend_box);
            self.panel_box(&mut content, b, t.die, t.rule, false);
            for (rect, item) in plan.legend.clone() {
                let rect = at(rect);
                self.legend_item(gpu, &mut content, rect, item);
            }
        }
        self.plan_words_quads(gpu, &mut content, &plan, ox, oy);
        // The wires first, under the plates and cells.
        for plate in plan.plates.clone() {
            let (x0, x1, wy) = plate.wire;
            self.wire(&mut content, [x0 + ox, wy + oy], [x1 + ox, wy + oy], &plate.step);
        }
        let chosen = self.lineage_view().and_then(|v| v.chosen.clone());
        for cell in std::mem::take(&mut plan.cells) {
            let sel = chosen.as_deref() == Some(cell.id.as_str());
            self.cell_quads(gpu, &mut content, &cell, at(cell.rect), sel);
        }
        for plate in std::mem::take(&mut plan.plates) {
            self.plate_quads(gpu, &mut content, &plate.lines, at(plate.rect), &plate.step);
        }
        for item in std::mem::take(&mut plan.items) {
            let sel = chosen.as_deref() == Some(item.id.as_str());
            self.item_quads(gpu, &mut content, &item, ox, oy, sel);
        }
        if let Some(e) = settle {
            crate::scene::draw::dim(&mut content, e);
        }
        let clip = [r.x * s, r.y * s, r.w * s, r.h * s];
        quads.extend(content.into_iter().map(|q| q.clipped(clip[0], clip[1], clip[2], clip[3])));
        // MORE BELOW when the rows run past the view.
        if self.lineage_view().is_some_and(|v| v.scroll < v.scroll_max - 1.0) {
            let words = self.label("MORE BELOW · ↓ OR THE WHEEL");
            let shown = self.text(gpu, &words, LOOK_HEAD);
            let b = Rect::new(r.right() - shown.w - 30.0, r.bottom() - shown.h - 14.0, shown.w + 16.0, shown.h + 6.0);
            self.panel_box(&mut quads, b, t.die, t.rule, false);
            self.put(&mut quads, &shown, b.x + 8.0, b.y + 3.0, t.ink, 1.0);
        }
        // MORE LEFT / MORE RIGHT when the strands are wider than the view
        // (bottom left, clear of MORE BELOW).
        let sideways = self.lineage_view().map(|v| (v.scroll_x > 1.0, v.scroll_x < v.scroll_x_max - 1.0));
        if let Some((left, right)) = sideways.filter(|(l, r)| *l || *r) {
            let words = match (left, right) {
                (true, true) => "MORE LEFT AND RIGHT · SHIFT+WHEEL",
                (true, false) => "MORE LEFT · SHIFT+WHEEL",
                _ => "MORE RIGHT · SHIFT+WHEEL",
            };
            let words = self.label(words);
            let shown = self.text(gpu, &words, LOOK_HEAD);
            let b = Rect::new(r.x + 14.0, r.bottom() - shown.h - 14.0, shown.w + 16.0, shown.h + 6.0);
            self.panel_box(&mut quads, b, t.die, t.rule, false);
            self.put(&mut quads, &shown, b.x + 8.0, b.y + 3.0, t.ink, 1.0);
        }
        quads
    }


    fn cell_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, cell: &Cell, b: Rect, sel: bool) {
        let t = self.theme.clone();
        let s = self.scale;
        let (fill, edge, width, title_ink, small_ink) = if sel {
            (t.selected, t.selected, 2.0, t.selected_ink, t.selected_ink2)
        } else if cell.repeat.is_some() {
            (t.cell_out, t.cell_edge, 1.5, t.ink, t.ink2)
        } else if cell.centre {
            (t.hub, t.hub_edge, 2.0, t.ink, t.ink2)
        } else {
            (t.cell, if cell.agent { t.agent } else { t.cell_edge }, 1.5, t.ink, t.ink2)
        };
        if cell.centre && !sel {
            let ring = b.inset(-4.5);
            quads.push(Quad::outline(ring.x * s, ring.y * s, ring.w * s, ring.h * s, 0.0, 1.5 * s, 0.0, t.hub_ring, 1.0));
        }
        self.solid(quads, b, fill, 1.0);
        let dash = if cell.repeat.is_some() && !sel { 5.0 * s } else { 0.0 };
        quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, width * s, dash, edge, 1.0));
        let small_h = self.line_h(LOOK_SMALL);
        let mut y = b.y + CELL_PAD_Y;
        let x = b.x + CELL_PAD_X;
        let inner = b.w - 2.0 * CELL_PAD_X;
        // The kind line: kind and role, AGENT'S, and the date at the right.
        let date = self.text(gpu, &cell.date, LOOK_SMALL.bold());
        let date_x = b.right() - CELL_PAD_X - date.w;
        let agent_w = if cell.agent && !cell.kind_two { self.measure("AGENT'S", LOOK_SMALL) + 8.0 } else { 0.0 };
        let kind_room = if cell.kind_two { inner } else { inner - date.w - agent_w - 8.0 };
        let (kind, _) = self.fitted(gpu, &cell.kind, LOOK_SMALL, kind_room.max(20.0));
        self.put(quads, &kind, x, y, small_ink, 1.0);
        self.put(quads, &date, date_x, if cell.kind_two { y + small_h } else { y }, title_ink, 1.0);
        if cell.agent {
            let ag = self.text(gpu, "AGENT'S", LOOK_SMALL);
            let (ax, ay) = if cell.kind_two { (x, y + small_h) } else { (x + kind.w + 8.0, y) };
            self.put(quads, &ag, ax, ay, if sel { t.selected_agent } else { t.agent }, 1.0);
        }
        y += if cell.kind_two { 2.0 * small_h } else { small_h } + 2.0;
        let look = if self.lineage_rect().w >= WIDE_FROM { LOOK_TITLE_WIDE } else { LOOK_TITLE };
        let look = if cell.centre { look.bold() } else { look };
        let title_h = self.line_h(look);
        for line in &cell.title {
            let shown = self.text(gpu, line, look);
            self.put(quads, &shown, x, y, title_ink, 1.0);
            y += title_h;
        }
        y += 2.0;
        let stop_ink = if sel { t.selected_ink2 } else { t.dim };
        let indent = if cell.root { 18.0 } else { 0.0 };
        if cell.root && !cell.stop.is_empty() {
            self.ground(quads, x + 1.0, y + small_h / 2.0 - 1.0, stop_ink);
        }
        for line in &cell.stop {
            let shown = self.text(gpu, line, LOOK_SMALL);
            self.put(quads, &shown, x + indent, y, stop_ink, 1.0);
            y += small_h;
        }
        // A root: the ground mark at the strand's left end, too.
        if cell.root {
            let gy = b.y + 22.0;
            let s2 = self.scale;
            quads.push(segment_quad([(b.x - 15.0) * s2, gy * s2], [b.x * s2, gy * s2], 1.7 * s2, t.dim));
            self.ground(quads, b.x - 22.0, gy + 6.0, t.dim);
        }
    }

    pub(super) fn pieces_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, line: &[Piece], x: f32, y: f32) {
        let t = self.theme.clone();
        let mut x = x;
        for (i, piece) in line.iter().enumerate() {
            if i > 0 {
                let dot = self.text(gpu, " · ", LOOK_SMALL);
                self.put(quads, &dot, x, y, t.ink2, 1.0);
                x += dot.w;
            }
            let shown = self.text(gpu, &piece.text, LOOK_SMALL);
            self.put(quads, &shown, x, y, ink(&t, piece.ink), 1.0);
            x += shown.w;
        }
    }

    fn plate_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, lines: &[Vec<Piece>], b: Rect, step: &Step) {
        let t = self.theme.clone();
        let agent = step.by_agent && step.label != Label::None;
        self.panel_box(quads, b, if agent { t.agent_bg } else { t.die }, if agent { t.agent } else { t.rule }, false);
        let small_h = self.line_h(LOOK_SMALL);
        for (i, line) in lines.iter().enumerate() {
            self.pieces_quads(gpu, quads, line, b.x + PLATE_PAD_X, b.y + PLATE_PAD_Y + i as f32 * small_h);
        }
    }

    pub(super) fn item_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, item: &Item, ox: f32, oy: f32, sel: bool) {
        let t = self.theme.clone();
        let s = self.scale;
        let b = Rect::new(item.rect.x + ox, item.rect.y + oy, item.rect.w, item.rect.h);
        let (fill, title_ink, small_ink) = if sel { (t.selected, t.selected_ink, t.selected_ink2) } else { (t.cell, t.ink, t.ink2) };
        self.solid(quads, b, fill, 1.0);
        quads.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 1.0 * s, 0.0, if item.agent { t.agent } else { t.rule }, 1.0));
        let small_h = self.line_h(LOOK_SMALL);
        let item_h = self.line_h(LOOK_ITEM);
        let x = b.x + 9.0;
        let mut y = b.y + 6.0;
        let kind = self.text(gpu, &item.kind, LOOK_SMALL);
        self.put(quads, &kind, x, y, small_ink, 1.0);
        if item.agent {
            let ag = self.text(gpu, " · AGENT'S", LOOK_SMALL);
            self.put(quads, &ag, x + kind.w, y, if sel { t.selected_agent } else { t.agent }, 1.0);
        }
        y += small_h + 2.0;
        for line in &item.title {
            let shown = self.text(gpu, line, LOOK_ITEM);
            self.put(quads, &shown, x, y, title_ink, 1.0);
            y += item_h;
        }
        y += 4.0;
        if !item.stop.is_empty() {
            let h = item.stop.len() as f32 * small_h + 6.0;
            let box_ = Rect::new(x + 9.0, y, b.w - 36.0, h);
            self.solid(quads, box_, t.die, 1.0);
            quads.push(segment_quad([box_.x * s, box_.y * s], [box_.x * s, box_.bottom() * s], 3.0 * s, t.dim));
            self.ground(quads, box_.x + 8.0, y + small_h / 2.0 + 2.0, t.dim);
            for (i, line) in item.stop.iter().enumerate() {
                let shown = self.text(gpu, line, LOOK_SMALL);
                self.put(quads, &shown, box_.x + 28.0, y + 3.0 + i as f32 * small_h, t.dim, 1.0);
            }
        }
        let line_h = self.line_h(LOOK_NOTE);
        for line in &item.lines {
            let r = Rect::new(line.rect.x + ox, line.rect.y + oy, line.rect.w, line.rect.h);
            self.solid(quads, r, t.die, 1.0);
            let agent = line.step.by_agent && line.step.label != Label::None;
            let edge = if agent { t.agent } else { t.trace_documented };
            let stroke = if line.step.label == Label::Disputed { Stroke::new(3.0 * s).dashed(3.0 * s, 3.0 * s) } else { Stroke::new(3.0 * s) };
            quads.extend(polyline(&[[r.x * s + 1.5 * s, r.y * s], [r.x * s + 1.5 * s, r.bottom() * s]], stroke, edge, 1.0));
            let head = self.text(gpu, &line.head, LOOK_NOTE);
            self.put(quads, &head, r.x + 11.0, r.y + 4.0, t.ink, 1.0);
            for (i, words) in line.words.iter().enumerate() {
                self.pieces_quads(gpu, quads, words, r.x + 11.0, r.y + 4.0 + line_h + i as f32 * small_h);
            }
        }
    }
}
