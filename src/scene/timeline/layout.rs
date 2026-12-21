//! The timeline's layout: measuring, the plates' bodies, the small
//! window's list, the plan (rows, axis, strip, plates), where a mark
//! starts, and the lineage layer's lines routed.

use super::*;

impl Scene {
    // ---- layout ----

    pub(super) fn tl_measure(&mut self, text: &str, look: Look) -> f32 {
        let px = self.px(look);
        self.text.measure(text, px) / self.scale
    }

    pub(super) fn tl_line_h(&self, look: Look) -> f32 {
        (self.logical_size(look) * 1.3).ceil()
    }

    /// Each dated row's plates (6.8b), `pw` wide, by its page: a root's
    /// stop plate, then a plate per drawn line in, oldest parent first
    /// (the order its lines meet its mark), each its earlier page's date
    /// and name, then its four words flowed to fit.
    fn tl_plate_bodies(&mut self, pw: f32) -> BTreeMap<String, Vec<PlateBody>> {
        let Some(view) = self.timeline_view() else { return BTreeMap::new() };
        let Some(layer) = view.layer.as_ref() else { return BTreeMap::new() };
        let rows = &view.data.rows;
        let index = |id: &str| rows.iter().position(|r| r.id == id).unwrap_or(usize::MAX);
        let start = |id: &str| rows.iter().find(|r| r.id == id).and_then(|r| r.span).map_or(f64::INFINITY, |s| s.from);
        let drawn: Vec<(String, String, delve::lineage::Step)> = layer.drawn(&view.data).cloned().collect();
        let mut want: Vec<(String, Option<LinkRef>)> = Vec::new();
        for row in rows.iter().filter(|r| r.mark().is_some()) {
            if layer.roots.contains(&row.id) {
                want.push((row.id.clone(), None));
            }
            let mut ins: Vec<&(String, String, delve::lineage::Step)> = drawn.iter().filter(|(_, b, _)| *b == row.id).collect();
            ins.sort_by(|p, q| start(&p.0).total_cmp(&start(&q.0)).then(index(&p.0).cmp(&index(&q.0))));
            for (a, _, step) in ins {
                let head = rows.iter().find(|r| r.id == *a).map(|r| format!("{} · {}", r.when_text.trim(), delve::lineage::short(&r.title))).unwrap_or_default();
                want.push((row.id.clone(), Some((a.clone(), head, step.clone()))));
            }
        }
        let small_h = self.tl_line_h(crate::scene::lineage::LOOK_SMALL);
        let pad = (crate::scene::lineage::PLATE_PAD_X, crate::scene::lineage::PLATE_PAD_Y);
        let mut out: BTreeMap<String, Vec<PlateBody>> = BTreeMap::new();
        for (row, line) in want {
            // (A root's own reason, step 6.9, or the general sentence.)
            let reason = delve::lineage::stop_words(&self.graph, &row).to_string();
            let body = match line {
                Some((from, head, step)) => {
                    let lines = self.plate_lines(&step, pw - 2.0 * pad.0);
                    let h = 2.0 * pad.1 + small_h * (1 + lines.len()) as f32;
                    PlateBody { from: Some(from), head, lines, stop: Vec::new(), step: Some(step), h }
                }
                None => {
                    let px = self.px(crate::scene::lineage::LOOK_SMALL);
                    let stop = self.text.wrap(&reason, px, (pw - 2.0 * pad.0) * self.scale, 3);
                    let h = 2.0 * pad.1 + small_h * (1 + stop.len()) as f32;
                    PlateBody { from: None, head: STOP_PLATE.to_string(), lines: Vec::new(), stop, step: None, h }
                }
            };
            out.entry(row).or_default().push(body);
        }
        out
    }

    /// The small window's line list (6.8b), `w` wide: the lineage view's
    /// list of the layer's pages, oldest first, with their lines in.
    fn tl_line_list(&mut self, w: f32) -> Option<crate::scene::lineage::LineList> {
        let view = self.timeline_view()?;
        let layer = view.layer.as_ref()?;
        let pages = layer.list(&self.graph);
        let tally = layer.tally(&view.data);
        let undated = layer.undated(&view.data);
        let note = (undated > 0).then(|| format!("{}; the list has them all.", layer.count_words(&view.data, "line drawn")));
        Some(self.line_list(w, LIST_HEAD, &tally, note, pages))
    }

    /// Lays the view out, scrolling the selected row into view (and
    /// keeping the scroll in range).
    pub(super) fn timeline_layout(&mut self) -> Plan {
        let r = self.timeline_rect();
        // The lineage layer's key (step 6.8a), under the question, while
        // it's on: the rows start below it.
        // (Under 800 wide it would take every row's room: no key there;
        // 6.8b's small-window list says the lines in words.)
        let (legend, legend_box) = if self.timeline_lines_on() && r.w >= SMALL_BELOW {
            let unsaid = self.timeline_view().and_then(|v| v.layer.as_ref()).is_some_and(|l| l.links.iter().any(|(_, _, s)| s.known.is_none()));
            use crate::scene::lineage::LegendItem as K;
            let mut items = vec![K::Key, K::Known(0), K::Known(1), K::Known(2), K::Disputed, K::Agent, K::Pushed, K::Pulled, K::Stops];
            if unsaid {
                items.insert(4, K::Unsaid);
            }
            self.legend_flow(&items, r.x + 6.0, r.y + 40.0, r.w - 12.0)
        } else {
            (Vec::new(), Rect::default())
        };
        let small = r.w < SMALL_BELOW;
        let wide = r.w >= WIDE_FROM;
        // The layer's words (6.8b): plates under the rows, or under 800
        // wide the lineage view's line list.
        let lines_on = self.timeline_lines_on();
        let pw = if wide { PLATE_W_WIDE } else { PLATE_W };
        let mut bodies = if lines_on && !small { self.tl_plate_bodies(pw) } else { BTreeMap::new() };
        // Each row's words' width, as `timeline_quads` measures them (where
        // the plates are: whether the words sit left of the mark).
        let words_w: Vec<f32> = if bodies.is_empty() {
            Vec::new()
        } else {
            let pieces: Vec<Vec<Piece>> = self.timeline_view().map(|v| v.data.rows.iter().map(|row| self.tl_pieces(row, small)).collect()).unwrap_or_default();
            pieces.iter().map(|p| p.iter().map(|p| self.tl_measure(&p.text, LOOK_WORDS)).sum::<f32>() + 8.0).collect()
        };
        let list = if lines_on && small { self.tl_line_list(r.w - 12.0) } else { None };
        let Some(view) = self.timeline_view() else { return Plan::default() };
        let n = view.data.rows.len();
        let left = r.x + 18.0;
        let title_w = (r.w * 0.27).clamp(if small { 170.0 } else { 260.0 }, 560.0).min(r.w * 0.45);
        let x0 = left + title_w + 18.0;
        let x1 = (r.right() - if small { 20.0 } else { 40.0 }).max(x0 + 40.0);
        let axis = Axis::build(&view.data.stretches(), x0, x1, if small { 46.0 } else { 74.0 });
        let gh = if small { 22.0 } else { 26.0 };
        let y_top = if legend.is_empty() { r.y + 46.0 } else { legend_box.bottom() + 12.0 };
        let tick_y = y_top;
        let plot_top = y_top + 24.0;
        // Meanwhile at the bottom; the rows end above it (the mock-up's
        // `plotBot = dh - mwH - 34`).
        let strip = strip_plan(&view.mw, view.strip_open, r, small, wide, left, x1, &axis);
        let mut plot_bot = (strip.rect.y - 34.0).max(plot_top + gh);
        // A heading per group, LINEAGE only while it has rows.
        let heads_n = Group::ALL.iter().filter(|g| **g != Group::Lineage || view.data.count(Group::Lineage) > 0).count();
        let row_least = if small { 24.0 } else { 26.0 };
        // The small window's list (6.8b): under the rows where the window
        // holds both (two rows and the list's least), else in their place.
        let mut rows_hidden = false;
        let list = list.map(|list| {
            let total = plot_bot - plot_top;
            let top = if total - heads_n as f32 * gh >= 2.0 * row_least + LIST_LEAST + 34.0 {
                let top = strip.rect.y - 4.0 - (total * 0.5).max(LIST_LEAST);
                plot_bot = top - 34.0;
                top
            } else {
                rows_hidden = true;
                tick_y - 6.0
            };
            (Rect::new(r.x + 6.0, top, r.w - 12.0, (strip.rect.y - 4.0 - top).max(0.0)), list)
        });
        let room = (plot_bot - plot_top - heads_n as f32 * gh).max(0.0);
        let rh = (room / n.max(1) as f32).floor().clamp(row_least, if wide { 44.0 } else { 32.0 });
        let at = view.selected.as_ref().and_then(|s| view.data.rows.iter().position(|r| r.id == *s));
        // Each row with its plates (6.8b). Where a row and its plates are
        // taller than the room, the plates go at this size (their words
        // stay in the side pane).
        // A tall stack wraps into columns (left of the mark as far as they
        // fit, then right of the lines leaving it), so no row takes more
        // than half the room where it can.
        // Beside the row's line (mock-up C: each line ends in its plate, left
        // of the mark) where the stack clears the title column and the
        // row's words; else under the line.
        let mut cols: Vec<Vec<f32>> = vec![Vec::new(); n];
        let mut beside: Vec<bool> = vec![false; n];
        let mut heights: Vec<f32> = vec![rh; n];
        for (i, row) in view.data.rows.iter().enumerate() {
            let (Some(b), Some(mark)) = (bodies.get(&row.id), row.mark()) else { continue };
            let (xs, _, before) = Self::tl_mark_start(&axis, mark, wide);
            let mark_left = xs - before;
            // The row's words left of its mark (as `timeline_quads` puts
            // them): the plates end short of the words, not the mark. (26
            // px short of the mark: a root's stop sign sits 6 to 20 px
            // left of it.)
            let (a, bx) = mark_ends(&axis, mark, wide);
            let stop_room = if view.layer.as_ref().is_some_and(|l| l.roots.contains(&row.id)) { 24.0 } else { 0.0 };
            let right_room = r.right() - 12.0 - (bx + 10.0);
            let left_room = a - 10.0 - stop_room - x0;
            let words_left = !(words_w[i] <= right_room || right_room >= left_room);
            let right_edge = if words_left { a - 10.0 - stop_room - words_w[i].min(left_room) - 12.0 } else { mark_left - 26.0 };
            let slots = plate_slots(right_edge, xs + 2.0 + plan_lanes(view.layer.as_ref(), &row.id) as f32 * LANE + 10.0, left, x1, pw);
            let most = slots.len().clamp(1, b.len());
            let columns = |c: usize| {
                let mut xs: Vec<f32> = slots.iter().copied().take(c).collect();
                xs.sort_by(f32::total_cmp);
                if xs.is_empty() {
                    xs.push(left);
                }
                xs
            };
            let by = |c: usize| columns(c).iter().all(|x| *x >= left + title_w + 8.0 && *x + pw <= right_edge + 0.5);
            let h = |c: usize| if by(c) { rh.max(stack_h(b, c) - 2.0) } else { rh + stack_h(b, c) };
            let c = (1..=most).find(|&c| h(c) <= room / 2.0).or_else(|| (1..=most).find(|&c| h(c) <= room)).unwrap_or(most);
            cols[i] = columns(c);
            beside[i] = by(c);
            heights[i] = h(c);
        }
        if heights.iter().any(|h| *h > room) {
            bodies.clear();
            heights.iter_mut().for_each(|h| *h = rh);
        }
        let (first, fit) = if rows_hidden {
            (0, 0)
        } else if bodies.is_empty() {
            // As many as fit above the strip: none, when the open strip leaves
            // a short window no room (they never run under it).
            let fit = ((room / rh).floor() as usize).min(n);
            // The selected row in view (with the next one, where there is one).
            let mut first = view.first.min(n.saturating_sub(fit));
            if view.follow {
                if let Some(i) = at {
                    if i < first {
                        first = i.saturating_sub(1);
                    } else if i >= first + fit {
                        first = (i + 2).saturating_sub(fit).min(n - fit);
                    }
                } else {
                    first = 0;
                }
            }
            (first, fit)
        } else {
            rows_in_room(&heights, room, view.first, at.filter(|_| view.follow), view.follow)
        };
        let counts: Vec<(Group, usize)> = Group::ALL.iter().map(|g| (*g, view.data.count(*g))).collect();
        let groups: Vec<Group> = view.data.rows.iter().map(|r| r.group).collect();
        let ids: Vec<String> = view.data.rows.iter().map(|r| r.id.clone()).collect();
        let marks: Vec<Option<Mark>> = view.data.rows.iter().map(|r| r.mark()).collect();
        let selected = view.selected.clone();
        let q = view.data.question.clone();
        let lines = view.lines;
        if let Some(v) = self.timeline_view_mut() {
            v.first = first;
            // The list follows the selection too, where it has the page.
            if let Some((area, list)) = list.as_ref() {
                if v.follow {
                    if let Some(item) = selected.as_deref().and_then(|id| list.item(id)) {
                        if item.y < v.list_scroll {
                            v.list_scroll = (item.y - 8.0).max(0.0);
                        } else if item.bottom() > v.list_scroll + area.h {
                            v.list_scroll = item.bottom() - area.h + 8.0;
                        }
                    }
                }
                v.list_scroll = v.list_scroll.clamp(0.0, (list.h() - area.h).max(0.0));
                v.list_rect = *area;
            } else {
                v.list_rect = Rect::default();
            }
            v.follow = false;
            v.strip_rect = strip.rect;
            // A window made shorter keeps the selection on a drawn page.
            if v.strip_open {
                v.mw_at = v.mw_at.min(strip.top.len().saturating_sub(1));
            }
        }
        let mut plan = Plan { axis, x0, x1, left, tick_y, plot_top, plot_bot, gh, first, fit, total: n, small, wide, title_w, strip, legend, legend_box, lines, list, ..Plan::default() };
        let mut y = plot_top;
        for (g, count) in counts.into_iter().filter(|_| !rows_hidden) {
            // LINEAGE's heading only while the layer has rows there.
            if g == Group::Lineage && count == 0 {
                continue;
            }
            let top = y;
            y += gh;
            let mut shown = 0;
            for (i, _) in groups.iter().enumerate().filter(|(i, gi)| **gi == g && *i >= first && *i < first + fit) {
                plan.rows.push(RowAt { index: i, rect: Rect::new(left - 4.0, y, x1 + 8.0 - (left - 4.0), heights[i]), title: Rect::new(left, y + 2.0, title_w, rh - 4.0), line_h: rh });
                // The row's plates, stacked under its line, left of its mark
                // (where the title column is empty below the title), oldest
                // first, column by column from the left.
                if let Some(b) = bodies.get(&ids[i]).filter(|_| marks[i].is_some()) {
                    let per = b.len().div_ceil(cols[i].len().max(1));
                    for (column, px) in b.chunks(per).zip(cols[i].iter().copied()) {
                        let mut py = if beside[i] { y + 2.0 } else { y + rh + 2.0 };
                        for body in column {
                            plan.plates.push(PlateAt { row: ids[i].clone(), rect: Rect::new(px, py, pw, body.h), body: body.clone(), beside: beside[i] });
                            py += body.h + PLATE_GAP;
                        }
                    }
                }
                y += heights[i];
                shown += 1;
            }
            if g == Group::NoStance {
                plan.band = Some((top, y));
            }
            plan.heads.push((g, top, count, shown));
        }
        let title = self.graph.get(&q).map(|t| t.title.clone()).unwrap_or_default();
        let qlook = if small { LOOK_Q_SMALL } else { LOOK_Q };
        let qw = self.tl_measure(&title, qlook).min(r.w - 40.0);
        plan.question = Rect::new(r.x + 18.0, r.y + 10.0, qw + 8.0, self.tl_line_h(qlook) + 4.0);
        (plan.wires, plan.grounds) = self.tl_wire_plan(&plan);
        plan
    }

    /// Where a row's mark starts (its start's x), its half height, and how
    /// far its left edge sits before that x (a diamond's point), as
    /// `tl_mark` draws it.
    fn tl_mark_start(axis: &Axis, mark: Mark, wide: bool) -> (f32, f32, f32) {
        let h = if wide { 12.0 } else { 10.0 };
        match mark {
            Mark::Diamond { at, .. } => (axis.x(at), h * 0.75, h * 0.75),
            Mark::Bar { from, to, .. } => {
                // (A bar under 8 px is drawn 8 wide round its middle.)
                let (a, b) = (axis.x(from), axis.x(to));
                (if b - a < 8.0 { (a + b) / 2.0 - 4.0 } else { a }, h / 2.0, 0.0)
            }
        }
    }

    /// The layer's lines routed (step 6.8a, mock-up C's `drawWire`): each
    /// leaves the earlier page's mark straight down (or up) in a lane of
    /// its own, then runs across to the later page's mark at a height of
    /// its own on that row, so lines into one page sit side by side. Only
    /// across the axis, never through the titles' column. A row scrolled
    /// out of view: the line runs to the plot's edge. The roots' stop
    /// signs sit left of their marks.
    fn tl_wire_plan(&self, plan: &Plan) -> (Vec<Wire>, Vec<(String, [f32; 2])>) {
        let Some(view) = self.timeline_view().filter(|v| v.lines) else { return (Vec::new(), Vec::new()) };
        let Some(layer) = view.layer.as_ref() else { return (Vec::new(), Vec::new()) };
        let rows = &view.data.rows;
        let index = |id: &str| rows.iter().position(|r| r.id == id);
        // A row's centre and room, shown or not (above the first shown: the
        // plot's top; below the last: its bottom).
        let place = |i: usize| -> (f32, f32, bool) {
            match plan.rows.iter().find(|a| a.index == i) {
                Some(a) => (a.cy(), a.line_h, true),
                None if i < plan.first => (plan.plot_top, 0.0, false),
                None => (plan.plot_bot, 0.0, false),
            }
        };
        let start_of = |i: usize| rows[i].span.map_or(f64::INFINITY, |s| s.from);
        let lit_by = view.selected.as_deref().filter(|_| !view.strip_open);
        let mut wires = Vec::new();
        for (a, b, step) in &layer.links {
            let (Some(ia), Some(ib)) = (index(a), index(b)) else { continue };
            let (Some(ma), Some(mb)) = (rows[ia].mark(), rows[ib].mark()) else { continue };
            // Its lane out of the earlier mark: by the later page's row.
            let mut outs: Vec<usize> = layer.links.iter().filter(|(x, _, _)| x == a).filter_map(|(_, y, _)| index(y)).collect();
            outs.sort();
            let lane = outs.iter().position(|&o| o == ib).unwrap_or(0) as f32;
            // Its height into the later mark: by the earlier page's start.
            let mut ins: Vec<usize> = layer.links.iter().filter(|(_, y, _)| y == b).filter_map(|(x, _, _)| index(x)).collect();
            ins.sort_by(|p, q| start_of(*p).total_cmp(&start_of(*q)).then(p.cmp(q)));
            let k = ins.iter().position(|&o| o == ia).unwrap_or(0) as f32;
            let (ya, _, shown_a) = place(ia);
            let (yb, hb, shown_b) = place(ib);
            // Neither row drawn: no line.
            if !shown_a && !shown_b {
                continue;
            }
            let (xa, half_a, _) = Self::tl_mark_start(&plan.axis, ma, plan.wide);
            let (xb, _, before_b) = Self::tl_mark_start(&plan.axis, mb, plan.wide);
            let gap = if ins.len() > 1 { ((hb - 8.0) / (ins.len() - 1) as f32).clamp(0.0, 6.0) } else { 0.0 };
            // Its plate beside the later row's line (6.8b): the line runs in
            // at the plate's middle, under it, and on up to the mark.
            // (Only a line that comes down left of its plate: one from the
            // right would turn back on itself.)
            let xs_lane = Self::tl_mark_start(&plan.axis, ma, plan.wide).0 + 2.0 + lane * LANE;
            let plate = plan.plates.iter().find(|p| p.beside && p.row == *b && p.body.from.as_deref() == Some(a.as_str()) && p.rect.x > xs_lane + 4.0);
            let ty = match plate.filter(|_| shown_b) {
                Some(p) => p.rect.y + p.rect.h / 2.0,
                None => yb + (k - (ins.len() as f32 - 1.0) / 2.0) * gap,
            };
            let xs = xa + 2.0 + lane * LANE;
            let down = ty >= ya;
            let y0 = if shown_a { ya + if down { half_a + 1.0 } else { -half_a - 1.0 } } else { ya };
            let tx = xb - before_b - 2.0;
            let mut points = vec![[xs, y0], [xs, ty]];
            // The later row out of view: the line runs off the plot's edge.
            if shown_b && (tx - xs).abs() > 1.0 {
                points.push([tx, ty]);
            }
            // From a plate below the mark's middle: up to the mark.
            if plate.is_some() && shown_b && (ty - yb).abs() > 3.0 {
                let last = *points.last().unwrap_or(&[tx, ty]);
                points.push([last[0], yb]);
            }
            let points = crate::scene::lineage::zigged(&points, step);
            // A selected row (6.8b): its lines lit, the rest dimmed.
            let lit = lit_by.map(|id| a == id || b == id);
            wires.push(Wire { from: a.clone(), to: b.clone(), points, style: crate::scene::lineage::wire_style(step), start_shown: shown_a, step: step.clone(), lit });
        }
        let grounds = layer
            .roots
            .iter()
            .filter_map(|id| {
                let i = index(id)?;
                let (y, _, shown) = place(i);
                let (x, _, before) = Self::tl_mark_start(&plan.axis, rows[i].mark()?, plan.wide);
                // (6 px before the mark's left edge; a root's words keep
                // 24 px clear of it, `timeline_quads`.)
                shown.then(|| (id.clone(), [x - before - 20.0, y]))
            })
            .collect();
        (wires, grounds)
    }
}
