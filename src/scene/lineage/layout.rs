//! The lineage view's layout (moved out of `lineage.rs` in split 1d):
//! measuring and wrapping, the line's words flowed into the gaps, the
//! plan of cells and plates, the list under 800 px, and the plate lines
//! the timeline shares.

use super::*;

impl Scene {
    // ---- layout ----

    pub(in crate::scene) fn line_h(&self, look: Look) -> f32 {
        (self.logical_size(look) * 1.3).ceil()
    }

    pub(super) fn measure(&mut self, text: &str, look: Look) -> f32 {
        let px = self.px(look);
        self.text.measure(text, px) / self.scale
    }

    fn wrap_to(&mut self, text: &str, look: Look, w: f32, most: usize) -> Vec<String> {
        let px = self.px(look);
        let s = self.scale;
        self.text.wrap(text, px, w * s, most)
    }

    /// Pieces flowed into lines no wider than `w`: a line breaks only
    /// between pieces, and a piece wider than a line wraps at its spaces.
    /// No word is cut.
    fn flow(&mut self, lines: &[Vec<Piece>], w: f32) -> Vec<Vec<Piece>> {
        let dot = self.measure(" · ", LOOK_SMALL);
        let mut out = Vec::new();
        for line in lines {
            let mut current: Vec<Piece> = Vec::new();
            let mut used = 0.0;
            for piece in line {
                let pw = self.measure(&piece.text, LOOK_SMALL);
                let need = if current.is_empty() { pw } else { used + dot + pw };
                if need <= w {
                    used = need;
                    current.push(piece.clone());
                    continue;
                }
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
                if pw <= w {
                    used = pw;
                    current.push(piece.clone());
                    continue;
                }
                // Too wide alone: at its spaces (a word wider than the
                // plate stands alone on its line).
                let mut part = String::new();
                for word in piece.text.split(' ') {
                    let longer = if part.is_empty() { word.to_string() } else { format!("{part} {word}") };
                    if part.is_empty() || self.measure(&longer, LOOK_SMALL) <= w {
                        part = longer;
                    } else {
                        out.push(vec![Piece { text: std::mem::take(&mut part), ink: piece.ink }]);
                        part = word.to_string();
                    }
                }
                used = self.measure(&part, LOOK_SMALL);
                current.push(Piece { text: part, ink: piece.ink });
            }
            if !current.is_empty() {
                out.push(current);
            }
        }
        out
    }

    /// A page's kind and role words: "POSITION · ROOT".
    fn kind_words(&self, id: &str, view: &View, role: bool) -> (String, String, bool) {
        let Some(t) = self.graph.get(id) else { return (String::new(), String::new(), false) };
        let kind = crate::scene::draw::kind_of(t).0.to_uppercase();
        let d = &view.data;
        let has_parents = d.links.iter().any(|(_, to, _)| to == id);
        let has_children = d.links.iter().any(|(from, _, _)| from == id);
        let role_word = if !role {
            ""
        } else if !has_parents {
            "ROOT"
        } else if !has_children && id == d.centre {
            "THIS PAGE"
        } else if !has_children {
            "ACTION"
        } else {
            ""
        };
        let kind = if role_word.is_empty() { kind } else { format!("{kind} · {role_word}") };
        (kind, t.dates.clone(), t.proposed)
    }

    /// The view laid out at its size now.
    pub(super) fn lineage_plan(&mut self) -> Plan {
        let Some(view) = self.lineage_view().cloned() else { return Plan::default() };
        let r = self.lineage_rect();
        if self.lineage_as_list() {
            return self.list_plan(&view, r);
        }
        let w = r.w;
        let wide = w >= WIDE_FROM;
        let mut plan = Plan { w, ..Plan::default() };
        // The key, its items flowed into rows.
        let legend_items = [LegendItem::Key, LegendItem::Known(0), LegendItem::Known(1), LegendItem::Known(2), LegendItem::Disputed, LegendItem::Agent, LegendItem::Pushed, LegendItem::Pulled, LegendItem::Stops];
        (plan.legend, plan.legend_box) = self.legend_flow(&legend_items, 0.0, PAD, w);
        let mut y = plan.legend_box.bottom() + 8.0;
        // A hub's note: whether its roots are shared.
        if let Some(note) = view.note.clone() {
            let (head, rest) = note.split_once(". ").map(|(a, b)| (format!("{a}."), b.to_string())).unwrap_or((String::new(), note.clone()));
            let head_w = self.measure(&head, LOOK_HEAD) + 8.0;
            let lines = self.wrap_to(&rest, LOOK_NOTE, w - 2.0 * PAD - 20.0 - head_w, 3);
            let h = lines.len() as f32 * self.line_h(LOOK_NOTE) + 10.0;
            plan.notes.push((Rect::new(PAD, y, w - 2.0 * PAD, h), lines, head));
            y += h + 10.0;
        }
        y += 4.0;
        // Columns: the page on the right, each step back one column left.
        let trees = &view.data.trees;
        let deepest = trees.iter().map(Node::depth).max().unwrap_or(0);
        let cols = deepest as f32 + 1.0;
        // The gap holds the widest step's two lines whole where it can.
        let mut widest: f32 = 0.0;
        for (_, _, step) in &view.data.links {
            for line in step_pieces(step) {
                let words: Vec<&str> = line.iter().map(|p| p.text.as_str()).collect();
                widest = widest.max(self.measure(&words.join(" · "), LOOK_SMALL));
            }
        }
        let want = widest + 2.0 * PLATE_PAD_X + 22.0;
        let mut gap = want.clamp(GAP_LEAST, if wide { GAP_WIDE } else { GAP });
        let most = if wide { CELL_MOST_WIDE } else { CELL_MOST };
        let room = |gap: f32| (w - 40.0 - deepest as f32 * gap) / cols;
        if room(gap) < CELL_LEAST {
            gap = ((w - 40.0 - cols * CELL_LEAST) / deepest.max(1) as f32).clamp(GAP_LEAST, gap);
        }
        let cell_w = room(gap).clamp(CELL_LEAST, most);
        let total_w = 24.0 + cols * cell_w + deepest as f32 * gap + 16.0;
        let right = if total_w < w { ((w + total_w) / 2.0 - 16.0 - cell_w).floor() } else { total_w - 16.0 - cell_w };
        let col_x = |d: usize| right - d as f32 * (cell_w + gap);
        plan.w = total_w.max(w);
        // Every plate's words, flowed to the gap, to size the rows.
        let plate_w = gap - 20.0;
        let mut flowed: BTreeMap<(String, String), Vec<Vec<Piece>>> = BTreeMap::new();
        for (from, to, step) in &view.data.links {
            let lines = self.flow(&step_pieces(step), plate_w - 2.0 * PLATE_PAD_X);
            flowed.insert((from.clone(), to.clone()), lines);
        }
        let small_h = self.line_h(LOOK_SMALL);
        let title_look = if wide { LOOK_TITLE_WIDE } else { LOOK_TITLE };
        let title_h = self.line_h(title_look);
        let plate_most = flowed.values().map(|l| l.len()).max().unwrap_or(0) as f32 * small_h + 2.0 * PLATE_PAD_Y;
        // A one-row cell holds two kind lines (where AGENT'S needs its
        // own), two title lines and a root's stop words whole.
        let stop_w = cell_w - 2.0 * CELL_PAD_X - 18.0;
        let general = format!("LINE STOPS: {}", data::stop_words(&self.graph, ""));
        let stop_lines = self.wrap_to(&general, LOOK_SMALL, stop_w, 4).len().max(2);
        let mut cell_least = 2.0 * CELL_PAD_Y + 2.0 * small_h + 2.0 + 2.0 * title_h + 2.0 + stop_lines as f32 * small_h;
        // A root with its own reason (step 6.9) keeps its title whole (up
        // to 4 lines) above the reason (up to 4): the rows grow for the
        // tallest. Roots without one size the rows as before.
        for root in &view.data.roots {
            let Some(page) = self.graph.get(root).filter(|t| !t.stops.is_empty()).cloned() else { continue };
            let reason = self.wrap_to(&format!("LINE STOPS: {}", page.stops), LOOK_SMALL, stop_w, 4).len();
            let title = self.wrap_to(&page.title, title_look, cell_w - 2.0 * CELL_PAD_X, 4).len().max(2);
            cell_least = cell_least.max(2.0 * CELL_PAD_Y + 2.0 * small_h + 4.0 + title as f32 * title_h + 2.0 + reason as f32 * small_h);
        }
        let row_h = (cell_least.max(plate_most + 20.0) + ROW_GAP).ceil();
        let heads = trees.len() > 1;
        for (i, tree) in trees.iter().enumerate() {
            if heads {
                let n = tree.rows();
                let back = count_links(tree);
                let head = format!("ACTION {} OF {}", i + 1, trees.len());
                let rest = format!(" · {} back · oldest on the left · {} strand{}", if back == 1 { "1 line".to_string() } else { format!("{back} lines") }, n, if n == 1 { "" } else { "s" });
                // Over the action's cell, moved left where it would run
                // past the view's right edge (whole, never cut).
                let head_w = self.measure(&head, LOOK_HEAD) + self.measure(&rest, LOOK_SMALL);
                let hx = col_x(0).min(plan.w - PAD - head_w).max(PAD);
                plan.heads.push((hx, y, head, rest));
                y += HEAD_H;
            }
            self.lay(&view, tree, 0, y, row_h, cell_w, gap, &col_x, &flowed, &mut plan, title_look);
            y += tree.rows() as f32 * row_h + 18.0;
        }
        plan.h = y + PAD;
        plan
    }

    /// One tree's cells and plates from `top` (content coordinates).
    #[allow(clippy::too_many_arguments)]
    fn lay(&mut self, view: &View, node: &Node, depth: usize, top: f32, row_h: f32, cell_w: f32, gap: f32, col_x: &dyn Fn(usize) -> f32, flowed: &BTreeMap<(String, String), Vec<Vec<Piece>>>, plan: &mut Plan, title_look: Look) {
        let rows = node.rows();
        let h = rows as f32 * row_h - ROW_GAP;
        let (kind, date, agent) = self.kind_words(&node.id, view, node.end != Some(End::Repeat) && node.end != Some(End::SeenRoot));
        let repeat = node.end.filter(|e| *e != End::Root);
        let root = node.end == Some(End::Root);
        let inner = cell_w - 2.0 * CELL_PAD_X;
        let small_h = self.line_h(LOOK_SMALL);
        let title_h = self.line_h(title_look);
        let stop = match node.end {
            Some(End::Root) => {
                let reason = format!("LINE STOPS: {}", data::stop_words(&self.graph, &node.id));
                self.wrap_to(&reason, LOOK_SMALL, inner - 18.0, 4)
            }
            Some(e) => self.wrap_to(&format!("↑ {}", e.words()), LOOK_SMALL, inner, 3),
            None => Vec::new(),
        };
        // The kind whole on a line of its own, AGENT'S and the date on
        // the next, when the kind, AGENT'S and the date don't fit on one.
        let agent_w = if agent { self.measure("AGENT'S", LOOK_SMALL) + 8.0 } else { 0.0 };
        let kind_two = self.measure(&kind, LOOK_SMALL) + agent_w + self.measure(&date, LOOK_SMALL.bold()) + 16.0 > inner;
        let kind_lines = if kind_two { 2.0 } else { 1.0 };
        let room = h - 2.0 * CELL_PAD_Y - kind_lines * small_h - 4.0 - stop.len() as f32 * small_h;
        let most = ((room / title_h).floor() as usize).clamp(1, 8);
        let title = self.graph.get(&node.id).map(|t| t.title.clone()).unwrap_or_else(|| node.id.clone());
        let title = self.wrap_to(&title, title_look, inner, most);
        let rect = Rect::new(col_x(depth), top, cell_w, h);
        plan.cells.push(Cell { id: node.id.clone(), rect, kind, date, agent, kind_two, centre: depth == 0 && node.id == view.data.centre, repeat, root, title, stop });
        let mut r = top;
        for kid in &node.kids {
            let kr = kid.rows();
            let ph = kr as f32 * row_h - ROW_GAP;
            self.lay(view, kid, depth + 1, r, row_h, cell_w, gap, col_x, flowed, plan, title_look);
            let lines = flowed.get(&(kid.id.clone(), node.id.clone())).cloned().unwrap_or_default();
            let bh = lines.len() as f32 * small_h + 2.0 * PLATE_PAD_Y;
            let wy = (r + ph - 6.0).min((r + bh + 10.0).max(r + ph / 2.0 + bh / 2.0 + 6.0));
            let left = col_x(depth + 1) + cell_w;
            let plate = Rect::new(left + 10.0, wy - 6.0 - bh, gap - 20.0, bh);
            plan.plates.push(Plate { from: kid.id.clone(), to: node.id.clone(), rect: plate, lines, step: kid.step.clone().unwrap_or_default(), wire: (left, col_x(depth), wy) });
            r += kr as f32 * row_h;
        }
    }

    /// The small window's list.
    fn list_plan(&mut self, view: &View, r: Rect) -> Plan {
        let head = if view.data.hub { "THE WHOLE CLUSTER · OLDEST FIRST" } else { "LINES BACK TO THE ROOTS · OLDEST FIRST" };
        self.line_list(r.w, head, &view.data.tally(), view.note.clone(), view.data.list()).0
    }

    /// The line list, `w` wide (content coordinates from 0, 0): its head,
    /// the push counts in words, a note, then each page oldest first with
    /// its lines in and where they stop. The lineage view's small window,
    /// and the timeline layer's (6.8b).
    pub(in crate::scene) fn line_list(&mut self, w: f32, head: &str, tally: &delve::lineage::Tally, note: Option<String>, pages: Vec<delve::lineage::ListPage>) -> LineList {
        let mut plan = Plan { w, ..Plan::default() };
        let mut y = PAD;
        plan.heads.push((PAD, y, head.to_string(), String::new()));
        y += HEAD_H;
        let inner = w - 2.0 * PAD - 18.0;
        // The top bar has no room for the push counts this narrow: they
        // lead the list, in words.
        let counts = format!("Pushed {} · pulled {} · push/pull unsaid {}.", tally.pushed, tally.pulled, tally.unsaid);
        let lines = self.wrap_to(&counts, LOOK_NOTE, inner, 3);
        let h = lines.len() as f32 * self.line_h(LOOK_NOTE) + 10.0;
        plan.notes.push((Rect::new(PAD, y, w - 2.0 * PAD, h), lines, String::new()));
        y += h + 8.0;
        if let Some(note) = note {
            let lines = self.wrap_to(&note, LOOK_NOTE, inner, 6);
            let h = lines.len() as f32 * self.line_h(LOOK_NOTE) + 10.0;
            plan.notes.push((Rect::new(PAD, y, w - 2.0 * PAD, h), lines, String::new()));
            y += h + 8.0;
        }
        let small_h = self.line_h(LOOK_SMALL);
        let item_h = self.line_h(LOOK_ITEM);
        let line_h = self.line_h(LOOK_NOTE);
        for page in pages {
            let Some(t) = self.graph.get(&page.id).cloned() else { continue };
            let top = y;
            let mut iy = y + 6.0;
            let kind = format!("{} · {}", crate::scene::draw::kind_of(&t).0.to_uppercase(), t.dates);
            iy += small_h + 2.0;
            let title = self.wrap_to(&t.title, LOOK_ITEM, inner, 4);
            iy += title.len() as f32 * item_h + 4.0;
            // The stop box (`item_quads`) holds the item's width less 64 px
            // (inner less 46); 4 px more keeps the words off its edge.
            let stop = if page.lines.is_empty() { self.wrap_to(&format!("The line stops here: {}", data::stop_words(&self.graph, &page.id)), LOOK_SMALL, inner - 50.0, 3) } else { Vec::new() };
            if !stop.is_empty() {
                iy += stop.len() as f32 * small_h + 10.0;
            }
            let mut lines = Vec::new();
            for (from, step) in &page.lines {
                let name = self.graph.get(from).map(|f| format!("from {} ({})", data::short(&f.title), f.dates)).unwrap_or_default();
                let head = self.wrap_to(&name, LOOK_NOTE, inner - 24.0, 1).into_iter().next().unwrap_or_default();
                let words = self.flow(&step_pieces(step), inner - 24.0);
                let h = line_h + words.len() as f32 * small_h + 8.0;
                lines.push(ItemLine { rect: Rect::new(PAD + 18.0, iy, inner - 8.0, h), from: from.clone(), to: page.id.clone(), head, words, step: step.clone() });
                iy += h + 4.0;
            }
            let h = iy - top + 4.0;
            plan.items.push(Item { id: page.id.clone(), rect: Rect::new(PAD, top, w - 2.0 * PAD, h), kind, agent: t.proposed, title, stop, lines });
            y += h + 6.0;
        }
        plan.h = y + PAD;
        LineList(plan)
    }

    /// The line list drawn, its content origin at (`ox`, `oy`), `chosen`'s
    /// page lit.
    pub(in crate::scene) fn line_list_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, list: &LineList, ox: f32, oy: f32, chosen: Option<&str>) {
        self.plan_words_quads(gpu, quads, &list.0, ox, oy);
        for item in &list.0.items {
            self.item_quads(gpu, quads, item, ox, oy, chosen == Some(item.id.as_str()));
        }
    }

    /// A plan's notes and headings, its origin at (`ox`, `oy`).
    pub(super) fn plan_words_quads(&mut self, gpu: &Gpu, content: &mut Vec<Quad>, plan: &Plan, ox: f32, oy: f32) {
        let t = self.theme.clone();
        let at = |rect: Rect| Rect::new(rect.x + ox, rect.y + oy, rect.w, rect.h);
        for (rect, lines, head) in &plan.notes {
            let b = at(*rect);
            self.panel_box(content, b, t.die, t.rule, true);
            let mut x = b.x + 9.0;
            let lh = self.line_h(LOOK_NOTE);
            if !head.is_empty() {
                let shown = self.text(gpu, head, LOOK_HEAD);
                self.put(content, &shown, x, b.y + 5.0 + (lh - shown.h) / 2.0, t.ink, 1.0);
                x += shown.w + 8.0;
            }
            for (i, line) in lines.iter().enumerate() {
                let shown = self.text(gpu, line, LOOK_NOTE);
                self.put(content, &shown, x, b.y + 5.0 + i as f32 * lh, t.ink2, 1.0);
            }
        }
        for (x, y, head, rest) in &plan.heads {
            let shown = self.text(gpu, head, LOOK_HEAD);
            let p = at(Rect::new(*x, *y, 0.0, 0.0));
            self.put(content, &shown, p.x, p.y + 2.0, t.ink, 1.0);
            if !rest.is_empty() {
                let more = self.text(gpu, rest, LOOK_SMALL);
                self.put(content, &more, p.x + shown.w, p.y + 2.0, t.ink2, 1.0);
            }
        }
    }

    /// A step's words as plate lines, flowed to `w` (no word cut): the
    /// lineage view's plates, and the timeline layer's (6.8b).
    pub(in crate::scene) fn plate_lines(&mut self, step: &Step, w: f32) -> Vec<Vec<Piece>> {
        self.flow(&step_pieces(step), w)
    }

    /// One plate line drawn from (`x`, `y`), its pieces in their inks.
    pub(in crate::scene) fn plate_line_quads(&mut self, gpu: &Gpu, quads: &mut Vec<Quad>, line: &[Piece], x: f32, y: f32) {
        self.pieces_quads(gpu, quads, line, x, y);
    }
}
