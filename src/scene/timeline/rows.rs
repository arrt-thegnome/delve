//! Drawing the view: its ground, the question, the axis, the groups and
//! their rows with the lineage layer, a line's or a root's plate, and
//! the small window's list items. The strip and marks are
//! `strip_marks.rs`, the side pane `side.rs`.

use super::*;

impl Scene {
    // ---- drawing ----

    /// The view, in the map's place: its ground, the question, the axis,
    /// the groups and their rows, clipped to the view.
    pub(in crate::scene) fn timeline_quads(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        let r = self.timeline_rect();
        let plan = self.timeline_layout();
        // The swap (step 6.7b): the pages sliding in are drawn by
        // `slide_quads`, over the rest fading in.
        let sliding: Vec<String> = self.swap_slides(now).into_iter().map(|s| s.id).collect();
        let fade = self.swap_fade_in(now);
        // The view taken out while it's drawn and put back after, so a
        // frame copies no rows (6.8a); nothing below asks for it.
        let Some(view) = self.take_timeline() else { return Vec::new() };
        let lines_fade = view.lines_fade(now);
        let t = self.theme.clone();
        let s = self.scale;
        let mut quads = Vec::new();
        // The ground: the die's, with its grid, and a frame inside.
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
        let frame = r.inset(8.0);
        quads.push(Quad::outline(frame.x * s, frame.y * s, frame.w * s, frame.h * s, 0.0, 1.0 * s, 0.0, t.frame, 1.0));
        let mut content = Vec::new();
        // The question, lit when it's selected, and its counts.
        let title = self.graph.get(&view.data.question).map(|q| q.title.clone()).unwrap_or_default();
        let qlook = if plan.small { LOOK_Q_SMALL } else { LOOK_Q };
        // (Lit once it has landed: while it slides, `slide_quads` has it.)
        let q_sel = view.selected.is_none() && !view.strip_open && !sliding.contains(&view.data.question);
        let (qshown, _) = self.fitted(gpu, &title, qlook, r.w - 44.0);
        let qr = plan.question;
        if q_sel {
            self.solid(&mut content, Rect::new(qr.x - 4.0, qr.y, qshown.w + 8.0, qr.h), t.selected, 1.0);
        }
        if !sliding.contains(&view.data.question) {
            self.put(&mut content, &qshown, qr.x, qr.y + 2.0, if q_sel { t.selected_ink } else { t.ink }, 1.0);
        }
        let counts = view.data.counts_words();
        let room = r.right() - 24.0 - (qr.x + qshown.w + 18.0);
        if !plan.small && room > 80.0 {
            let (shown, _) = self.fitted(gpu, &counts, LOOK_WORDS, room);
            self.put(&mut content, &shown, qr.x + qshown.w + 18.0, qr.y + (qr.h - shown.h) / 2.0, t.ink2, 1.0);
        }
        // The NO STANCE band, under everything on it.
        if let Some((a, b)) = plan.band {
            self.solid(&mut content, Rect::new(r.x + 12.0, a, r.w - 24.0, b - a), t.die_fill, 1.0);
        }
        // Ticks: their years over the axis, a rule down the plot. (Not
        // where the small window's line list takes the rows' place, 6.8b.)
        let list_only = plan.list.is_some() && plan.heads.is_empty();
        let cut_boxes = if list_only { Vec::new() } else { self.timeline_cut_quads(gpu, &mut content, &plan) };
        let mut tick_words: Vec<(f32, f32)> = Vec::new();
        for tick in plan.axis.ticks.clone().into_iter().filter(|_| !list_only) {
            self.solid(&mut content, Rect::new(tick.x, plan.plot_top, 1.0, plan.plot_bot - plan.plot_top), t.rule, 1.0);
            let shown = self.text(gpu, &data::year_words(tick.year), LOOK_WORDS);
            let (a, b) = (tick.x - shown.w / 2.0, tick.x + shown.w / 2.0);
            let clear = cut_boxes.iter().all(|c| b < c.x - 4.0 || a > c.right() + 4.0) && tick_words.iter().all(|(p, q)| b < p - 8.0 || a > q + 8.0) && a >= plan.x0 - 30.0;
            if clear {
                self.put(&mut content, &shown, a, plan.tick_y, t.ink2, 1.0);
                tick_words.push((a, b));
            }
        }
        // The line under FOR: a heavy rule at the NO STANCE band's top.
        if let Some((a, _)) = plan.band {
            self.solid(&mut content, Rect::new(plan.x0 - 8.0, a - 1.5, plan.x1 - plan.x0 + 16.0, 3.0), t.frame, 1.0);
        }
        // The lineage layer (6.8a): its key, its lines and the roots' stop
        // signs, over the ground and under the rows' marks and words; one
        // fade in when L turns it on with motion on.
        if plan.lines {
            let mut layer = Vec::new();
            if !plan.legend.is_empty() {
                self.legend_draw(gpu, &mut layer, &plan.legend, plan.legend_box);
            }
            // A selected row's lines lit over the dimmed rest (6.8b).
            for w in plan.wires.iter().filter(|w| w.lit != Some(true)).chain(plan.wires.iter().filter(|w| w.lit == Some(true))) {
                self.wire_route_lit(&mut layer, &w.points, &w.step, true, w.lit);
            }
            for (w, from, dir) in start_marks(&plan.wires) {
                self.wire_start_dim(&mut layer, from, dir, &w.step, w.lit == Some(false));
            }
            for (_, at) in &plan.grounds {
                self.ground(&mut layer, at[0], at[1], t.dim);
            }
            if let Some(e) = lines_fade {
                crate::scene::draw::dim(&mut layer, e);
            }
            content.extend(layer);
        }
        // Group headings.
        for (g, top, count, shown) in plan.heads.clone() {
            let name = if shown < count { format!("{} {count} · {shown} SHOWN", g.word()) } else { format!("{} {count}", g.word()) };
            let name = self.label(&name);
            let head = self.text(gpu, &name, LOOK_HEAD);
            let hy = top + (plan.gh - head.h) / 2.0;
            self.put(&mut content, &head, plan.left, hy, t.ink, 1.0);
            let (rest, _) = self.fitted(gpu, &format!(" · {}", g.place()), LOOK_WORDS, (r.right() - 24.0 - plan.left - head.w).max(0.0));
            self.put(&mut content, &rest, plan.left + head.w, hy, t.dim, 1.0);
        }
        // The rows.
        let row_look = if plan.wide { LOOK_ROW_WIDE } else { LOOK_ROW };
        for at in &plan.rows {
            let row = &view.data.rows[at.index];
            // While Meanwhile holds the selection, no row is lit (the last
            // row waits underneath, for ← ↑).
            let sel = !view.strip_open && view.selected.as_deref() == Some(row.id.as_str());
            let cy = at.cy();
            if sel {
                self.solid(&mut content, at.title, t.selected, 1.0);
                // (The whole row, its plates too: 6.8b.)
                let b = Rect::new(plan.x0 - 8.0, at.rect.y + 1.0, plan.x1 - plan.x0 + 16.0, at.rect.h - 2.0);
                content.push(Quad::outline(b.x * s, b.y * s, b.w * s, b.h * s, 0.0, 1.5 * s, 0.0, t.focus, 1.0));
            }
            // The link's build, as the map's trace says it, and the title
            // (while it slides in, `slide_quads` draws it).
            if !sliding.contains(&row.id) {
                self.tl_glyph(&mut content, row, at.title.x + 4.0, cy, if sel { t.selected_ink } else { t.bus_children });
                let tx = at.title.x + 44.0;
                let (shown, _) = self.fitted(gpu, &row.title, row_look, at.title.right() - tx - 4.0);
                self.put(&mut content, &shown, tx, cy - shown.h / 2.0, if sel { t.selected_ink } else { t.ink }, 1.0);
            }
            // The mark and its words.
            let pieces = self.tl_pieces(row, plan.small);
            // Each piece as it's drawn, plus a little: pieces drawn one by
            // one round up.
            let words_w: f32 = pieces.iter().map(|p| self.tl_measure(&p.text, LOOK_WORDS)).sum::<f32>() + 8.0;
            let mark_h = if plan.wide { 12.0 } else { 10.0 };
            // With the lineage layer on (6.8a), the words sit on a patch of
            // the row's ground, so the lines pass under them, and a root's
            // words keep clear of its stop sign.
            let lines_on = plan.lines;
            let stop_room = if lines_on && plan.grounds.iter().any(|(id, _)| *id == row.id) { 24.0 } else { 0.0 };
            let patch_ink = if row.group == Group::NoStance { t.die_fill } else { t.die };
            let patch = |scene: &Self, content: &mut Vec<Quad>, x: f32, w: f32| {
                if lines_on {
                    scene.solid(content, Rect::new(x - 3.0, cy - 9.0, w.min(words_w) + 6.0, 18.0), patch_ink, 1.0);
                }
            };
            match row.mark() {
                Some(mark) => {
                    let (a, b) = self.tl_mark(&mut content, &plan.axis, mark, cy, mark_h, row.agent_page);
                    let right_room = r.right() - 12.0 - (b + 10.0);
                    let left_room = a - 10.0 - stop_room - plan.x0;
                    if words_w <= right_room || right_room >= left_room {
                        patch(self, &mut content, b + 10.0, right_room);
                        self.tl_words(gpu, &mut content, &pieces, b + 10.0, cy, right_room);
                    } else {
                        let w = words_w.min(left_room);
                        patch(self, &mut content, a - 10.0 - stop_room - w, w);
                        self.tl_words(gpu, &mut content, &pieces, a - 10.0 - stop_room - w, cy, w);
                    }
                }
                None => {
                    patch(self, &mut content, plan.x0, plan.x1 - plan.x0);
                    self.tl_words(gpu, &mut content, &pieces, plan.x0, cy, plan.x1 - plan.x0);
                }
            }
        }
        // The layer's plates (6.8b), over the lines that pass under them;
        // a selected row's lines' plates edged in focus.
        let lit_by = view.selected.as_deref().filter(|_| !view.strip_open && plan.lines);
        for p in &plan.plates {
            let lit = lit_by.is_some_and(|id| p.row == id || p.body.from.as_deref() == Some(id));
            self.tl_plate_quads(gpu, &mut content, p, lit);
        }
        // ROWS 1–13 OF 24 · ↓ FOR MORE.
        if let Some(words) = more_words(&plan) {
            let shown = self.text(gpu, &self.label(&words), LOOK_HEAD);
            self.put(&mut content, &shown, plan.left, plan.plot_bot + 6.0, t.ink, 1.0);
        }
        // The small window's line list (6.8b), clipped to its area and
        // scrolled; MORE BELOW while it runs past.
        let mut list_quads = Vec::new();
        if let Some((area, list)) = plan.list.as_ref() {
            let mut lq = Vec::new();
            self.solid(&mut lq, *area, t.die, 1.0);
            let chosen = view.selected.as_deref().filter(|_| !view.strip_open);
            self.line_list_quads(gpu, &mut lq, list, area.x, area.y - view.list_scroll, chosen);
            if view.list_scroll < list.h() - area.h - 1.0 {
                let words = self.label("MORE BELOW · THE WHEEL");
                let shown = self.text(gpu, &words, LOOK_HEAD);
                let b = Rect::new(area.right() - shown.w - 24.0, area.bottom() - shown.h - 10.0, shown.w + 16.0, shown.h + 6.0);
                self.panel_box(&mut lq, b, t.die, t.rule, false);
                self.put(&mut lq, &shown, b.x + 8.0, b.y + 3.0, t.ink, 1.0);
            }
            // (Added after the view's own clip below: a quad keeps one clip.)
            let s = self.scale;
            list_quads.extend(lq.into_iter().map(|q| q.clipped(area.x * s, area.y * s, area.w * s, area.h * s)));
        }
        // Meanwhile, over the rows' bottom edge and the frame.
        self.timeline_strip_quads(gpu, &mut content, &plan, &view);
        // Drawn: the view back in the map's place.
        self.cover = Some(Cover::Timeline(view));
        // The swap: the rest (axis, headings, marks, Meanwhile) fades in
        // under the sliding titles.
        if let Some(e) = fade {
            crate::scene::draw::dim(&mut content, e);
            content.extend(self.slide_quads(gpu, now));
        }
        let clip = [r.x * s, r.y * s, r.w * s, r.h * s];
        quads.extend(content.into_iter().map(|q| q.clipped(clip[0], clip[1], clip[2], clip[3])));
        quads.extend(list_quads);
        let clickable: Vec<Rect> = plan.rows.iter().map(|a| a.rect).chain(std::iter::once(plan.question)).chain(plan.strip.top.iter().map(|(_, r)| *r)).chain(self.tl_list_items(&plan)).collect();
        if let Some(v) = self.timeline_view_mut() {
            v.clickable = clickable;
        }
        quads
    }

    /// A plate (6.8b, mock-up C's `plateEl` and `stopPlate`): a line's,
    /// its earlier page's date and name, then its four words in their
    /// inks, on the die (an agent's on its violet ground, edged violet);
    /// a root's, dashed, the stop sign and "The line stops here", then
    /// why. Lit (a selected row's line): edged in focus.
    fn tl_plate_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, p: &PlateAt, lit: bool) {
        let t = self.theme.clone();
        let s = self.scale;
        let b = p.rect;
        let (px, py) = (crate::scene::lineage::PLATE_PAD_X, crate::scene::lineage::PLATE_PAD_Y);
        let small = crate::scene::lineage::LOOK_SMALL;
        let small_h = self.tl_line_h(small);
        let agent = p.body.step.as_ref().is_some_and(|st| st.by_agent && st.label != Label::None);
        let stop = p.body.from.is_none();
        let (fill, edge) = if agent { (t.agent_bg, t.agent) } else { (t.die, t.rule) };
        self.panel_box(quads, b, fill, edge, stop);
        if lit {
            quads.push(Quad::outline((b.x - 1.0) * s, (b.y - 1.0) * s, (b.w + 2.0) * s, (b.h + 2.0) * s, 0.0, 2.0 * s, 0.0, t.focus, 1.0));
        }
        let x = b.x + px;
        let mut y = b.y + py;
        if stop {
            self.ground(quads, x + 1.0, y + small_h / 2.0 - 1.0, t.dim);
            let head = self.text(gpu, &p.body.head, small);
            self.put(quads, &head, x + 20.0, y, t.ink2, 1.0);
            for line in &p.body.stop {
                y += small_h;
                let shown = self.text(gpu, line, small);
                self.put(quads, &shown, x, y, t.dim, 1.0);
            }
            return;
        }
        let (head, _) = self.fitted(gpu, &p.body.head, small.bold(), b.w - 2.0 * px);
        self.put(quads, &head, x, y, t.ink, 1.0);
        for line in &p.body.lines {
            y += small_h;
            self.plate_line_quads(gpu, quads, line, x, y);
        }
    }

    /// The small window's list items as drawn now (window coordinates),
    /// inside its area.
    fn tl_list_items(&self, plan: &Plan) -> Vec<Rect> {
        let (Some((area, list)), Some(view)) = (plan.list.as_ref(), self.timeline_view()) else { return Vec::new() };
        list.items().map(|(_, r)| Rect::new(r.x + area.x, r.y + area.y - view.list_scroll, r.w, r.h)).filter(|r| r.overlaps(area)).collect()
    }
}
