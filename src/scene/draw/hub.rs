//! The hub (the page in the middle of the die), the buses' name tags, the
//! legend, the hidden-pages line, and the full name of a cut cell.

use super::*;

impl Scene {
    /// A bus's name tag: "CHILDREN 12", "FOR 3", and rows when it scrolls.
    pub(super) fn badge_quads(&mut self, gpu: &Gpu, g: &GroupLayout, b: &Branch) -> Vec<Quad> {
        let mut quads = Vec::new();
        if b.count == 0 {
            return quads;
        }
        let t = self.theme.clone();
        // A bus with agent pages folded (`fold.rs`): it counts the pages
        // shown, and says what's folded ("CHILDREN 9 · +14 FROM AGENTS").
        let folded = if matches!(b.bus, Bus::Children | Bus::Jumps | Bus::Beside | Bus::Plain) { self.fold.count(g.group) } else { 0 };
        let pages = b.count.saturating_sub(usize::from(folded > 0));
        let mut word = format!("{} {pages}", bus_word(b.bus));
        if g.scrollable() && matches!(b.bus, Bus::Children | Bus::Parents | Bus::Jumps | Bus::Beside) {
            // Which of them are drawn: "JUMPS 1 OF 2", "CHILDREN 7–12 OF 40"
            // (pages only: numbered past the fold cell, which isn't one).
            let fold_at = self.list(g.group).iter().position(|n| n.id == crate::scene::fold::FOLD_ID);
            let numbers: Vec<usize> = g.cells.iter().map(|(i, _)| *i).filter(|i| Some(*i) != fold_at).map(|i| i - usize::from(fold_at.is_some_and(|f| f < i)) + 1).collect();
            if let (Some(first), Some(last)) = (numbers.iter().min(), numbers.iter().max()) {
                let span = if first == last { format!("{first}") } else { format!("{first}–{last}") };
                word = format!("{} {span} OF {pages}", bus_word(b.bus));
            }
        }
        // A row of nothing but the fold (every page of the user has a stance):
        // it says only what's folded, never "CHILDREN 0".
        if folded > 0 && pages == 0 {
            word = format!("{} · +{folded} FROM AGENTS", bus_word(b.bus));
        }
        // At a debrief page stop, each badge counts the run's links on its
        // bus in words ("JUMPS 1 · 1 THIS RUN", "FOR 8 · 8 THIS RUN"; `connects.rs`).
        word.push_str(&self.badge_run_words(g.group, b.bus));
        let more = g.scrollable() && matches!(b.bus, Bus::Children | Bus::Parents | Bus::Jumps | Bus::Beside) && !self.layout.compact;
        let with = |note: &str| format!("{word}{note}{}", if more { " · SCROLL FOR MORE" } else { "" });
        let [bx, by] = b.badge;
        // Kept on the die.
        let d = self.layout.die;
        let place = |w: f32| if b.badge_left { bx - w } else { bx }.clamp(d.x + 6.0, (d.right() - w - 6.0).max(d.x + 6.0));
        // What's folded, where the longer badge covers no card (not on the
        // compact die, as SCROLL FOR MORE: no room); the cell says it anyway.
        let tag_face = self.label_face(LOOK_TAG);
        let plain = self.label(&with(""));
        let mut shown = self.text(gpu, &plain, tag_face);
        let mut said = plain;
        if folded > 0 && pages > 0 && !self.layout.compact {
            let noted_words = self.label(&with(&format!(" · +{folded} FROM AGENTS")));
            let noted = self.text(gpu, &noted_words, tag_face);
            let r = Rect::new(place(noted.w) - 3.0, by - noted.h - 1.0, noted.w + 16.0, noted.h + 2.0);
            let covers = self.layout.groups.iter().flat_map(|g| g.cells.iter()).any(|(_, c)| r.x < c.right() && c.x < r.right() && r.y < c.bottom() && c.y < r.bottom());
            if !covers {
                shown = noted;
                said = noted_words;
            }
        }
        // A hot bus (more than 9 children) says so on its first children
        // badge, in words beside it: "▲ RUNS HOT · 36", its swatch the
        // warm trunk's colour. Beside the badge where it covers no card,
        // else in the badge's own words.
        let first_children = g.group == Group::Children && g.branches.iter().find(|x| x.count > 0).is_some_and(|x| std::ptr::eq(x, b));
        let hot = self.runs_hot().filter(|_| first_children);
        let hot_tag = hot.map(|n| self.text(gpu, &self.label(&format!("▲ RUNS HOT · {n}")), tag_face));
        let mut tag_at = None;
        if let (Some(n), Some(tag)) = (hot, hot_tag.as_ref()) {
            let x0 = place(shown.w) + 10.0;
            let cells: Vec<Rect> = self.layout.groups.iter().flat_map(|g| g.cells.iter().map(|(_, c)| *c)).collect();
            // The hidden sides' words share this line at the right.
            let wall = self.hidden_left(gpu).map_or(d.right() - 4.0, |x| x - 8.0);
            let clear = |r: Rect| r.x >= d.x + 4.0 && r.right() <= wall && !cells.iter().any(|c| r.x < c.right() && c.x < r.right() && r.y < c.bottom() && c.y < r.bottom());
            let right = Rect::new(x0 + shown.w + 8.0, by - tag.h - 1.0, tag.w + 16.0, tag.h + 2.0);
            let left = Rect::new(x0 - 13.0 - 8.0 - (tag.w + 16.0), by - tag.h - 1.0, tag.w + 16.0, tag.h + 2.0);
            tag_at = [right, left].into_iter().find(|r| clear(*r));
            if tag_at.is_none() {
                shown = self.text(gpu, &format!("{said}{}", self.label(&format!(" · RUNS HOT {n}"))), tag_face);
            }
        }
        let x = place(shown.w);
        let y = by - shown.h;
        // The words in ink, the bus's metal as a swatch before them.
        let x = x + 10.0;
        let swatch = if g.group == Group::Children && hot.is_some() { self.children_trunk(self.frame_now) } else { metal(&t, b.bus) };
        quads.extend(self.look().badge(&self.ctx(), Rect::new(x - 13.0, y - 1.0, shown.w + 16.0, shown.h + 2.0), Rect::new(x - 10.0, y + shown.h / 2.0 - 3.0, 6.0, 6.0), swatch));
        self.put(&mut quads, &shown, x, y, t.ink2, 1.0);
        if let (Some(r), Some(tag)) = (tag_at, hot_tag) {
            let tx = r.x + 13.0;
            quads.extend(self.look().badge(&self.ctx(), r, Rect::new(tx - 10.0, r.y + 1.0 + tag.h / 2.0 - 3.0, 6.0, 6.0), self.children_trunk(self.frame_now)));
            self.put(&mut quads, &tag, tx, r.y + 1.0, t.ink2, 1.0);
        }
        quads
    }
}

/// True when `page` has no specialized kind (legacy `Kind::Root` or plain
/// `Thing` without a question or `long: true`), so Home draws the gold Home
/// port badge instead of a typed kind badge.
pub(super) fn is_plain_home_page(page: &Thought) -> bool {
    page.kind == Kind::Root || (page.kind == Kind::Thought && page.what == What::Thing && page.question.is_none() && !page.long)
}

/// Gold-tinted rounded port badge + house icon for a plain Home page.
pub(super) fn home_port_badge_quads(look: &dyn crate::looks::Look, c: &crate::looks::Ctx, r: Rect, selected: bool) -> Vec<Quad> {
    let s = c.s;
    let (x, y, w, h) = c.round(r);
    let side = r.w.min(r.h);
    let rad = (side * 0.27 * s).clamp(3.0 * s, 9.0 * s);
    let dark = c.t.palette == crate::theme::Palette::Dark;
    let base = if selected { c.t.raised } else { c.t.cell };
    let (border, border_a) = if selected { (c.t.focus, 0.90) } else { (c.t.bus_parents, if dark { 0.48 } else { 0.44 }) };
    let mut q = vec![
        Quad::rounded(x, y, w, h, rad, base, 1.0),
        Quad::rounded(x, y, w, h, rad, c.t.bus_parents, if dark { 0.05 } else { 0.06 }),
        Quad::outline(x, y, w, h, rad, (1.0 * s).round().max(1.0), 0.0, border, border_a),
    ];
    let pad = (side * 0.18).max(2.0);
    q.extend(look.home_icon(c, r.inset(pad), c.t.bus_parents));
    q
}

impl Scene {
    /// Quiet `TOP OF LIBRARY` ceiling hairline centered above a parentless Home hub.
    fn home_ceiling_quads(&mut self, gpu: &Gpu, hub: Rect) -> Vec<Quad> {
        let d = self.layout.die;
        let top_floor = d.y + 8.0;
        if hub.y - top_floor < 24.0 {
            return Vec::new();
        }
        let t = self.theme.clone();
        let s = self.scale;
        let label = self.text(gpu, "TOP OF LIBRARY", LOOK_TAG);
        let dot_d = 5.0;
        let dot_gap = 5.0;
        let badge_w = dot_d + dot_gap + label.w;
        let max_w = (self.layout.inner.w - 16.0).max(badge_w);
        let rule_w = (hub.w * 0.84).min(370.0).max(badge_w + 32.0).min(max_w);
        let cx = hub.mid().0;
        let cy = (hub.y - 16.0).max(top_floor + label.h * 0.5 + 2.0);
        let mut quads = Vec::new();
        let badge_x = cx - badge_w * 0.5;
        let line_y = cy;
        let line_gap = 10.0;
        let left_x0 = cx - rule_w * 0.5;
        let left_w = (badge_x - line_gap - left_x0).max(0.0);
        let right_x0 = badge_x + badge_w + line_gap;
        let right_w = (cx + rule_w * 0.5 - right_x0).max(0.0);
        if left_w >= 8.0 {
            self.solid(&mut quads, Rect::new(left_x0, line_y, left_w, 1.0), t.rule, 0.85);
        }
        if right_w >= 8.0 {
            self.solid(&mut quads, Rect::new(right_x0, line_y, right_w, 1.0), t.rule, 0.85);
        }
        quads.push(Quad::circle((badge_x + dot_d * 0.5) * s, cy * s, (dot_d * s).round().max(4.0), t.bus_parents, 0.85));
        self.put(&mut quads, &label, badge_x + dot_d + dot_gap, cy - label.h * 0.5, t.ink2, 1.0);
        quads
    }

    /// The page you're on: its kind, its name, the line of what it is.
    pub(super) fn hub_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let mut quads = Vec::new();
        let r = self.layout.hub;
        let page = self.thought().clone();
        let is_home = self.graph.is_home(&page.id);
        let (kind, outline) = kind_of(&page);
        // (While the selection's frame glides here, it carries the ring.)
        let selected = self.selection == Selection::Center && self.glide_rect(self.frame_now).is_none();
        let compact = self.layout.compact;
        if is_home && self.neighbours.parents.is_empty() && !compact {
            quads.extend(self.home_ceiling_quads(gpu, r));
        }
        // A guard ring round the hub; the focus ring when it's selected.
        if is_home {
            quads.extend(self.look().home_hub(&self.ctx(), r, outline, selected));
        } else {
            quads.extend(self.look().hub(&self.ctx(), r, outline, selected));
        }
        let hub_look = self.look();
        // The look's mark at the hub's left (Oscilloscope's kind figure);
        // the words start after it.
        let mark = self.hub_mark_room();
        if mark > 0.0 {
            let mini = self.mini(&self.focus.clone());
            let side = mark - 14.0;
            let badge_r = Rect::new(r.x + 16.0, r.y + if is_home { 17.0 } else { 14.0 }, side, side);
            if is_home && is_plain_home_page(&page) {
                quads.extend(home_port_badge_quads(hub_look, &self.ctx(), badge_r, false));
            } else {
                quads.extend(hub_look.hub_mark(&self.ctx(), badge_r, mini, kind, outline, page.proposed));
            }
        }
        let (r, room) = (Rect::new(r.x + mark, r.y, r.w - mark, r.h), r.w - HUB_ROOM - mark);
        let running = self.board.agents.cards.iter().filter(|c| c.state == State::Running && c.focus == self.focus).count();
        let ty = r.y + if compact { 9.0 } else if is_home { 15.0 } else { 14.0 };
        let (eyebrow_w, eyebrow_h) = if is_home {
            let home_word = self.text(gpu, "HOME", LOOK_TAG.bold());
            let icon_s = 11.0;
            let pad_x = 5.0;
            let gap = 4.0;
            let chip_w = pad_x + icon_s + gap + home_word.w + pad_x;
            let chip_h = (home_word.h + 3.0).max(16.0);
            let chip_r = Rect::new(r.x + 16.0, ty - 1.0, chip_w, chip_h);
            let (cx, cy, cw, ch) = self.ctx().round(chip_r);
            let rad = (4.0 * s).round();
            let dark = t.palette == crate::theme::Palette::Dark;
            quads.push(Quad::rounded(cx, cy, cw, ch, rad, t.bus_parents, if dark { 0.05 } else { 0.06 }));
            quads.push(Quad::outline(cx, cy, cw, ch, rad, (1.0 * s).round().max(1.0), 0.0, t.bus_parents, if dark { 0.48 } else { 0.44 }));
            quads.extend(hub_look.home_icon(&self.ctx(), Rect::new(chip_r.x + pad_x, chip_r.y + (chip_h - icon_s) * 0.5, icon_s, icon_s), t.bus_parents));
            self.put(&mut quads, &home_word, chip_r.x + pad_x + icon_s + gap, chip_r.y + (chip_h - home_word.h) * 0.5, t.bus_parents, 1.0);

            let mut suffix = String::new();
            if !is_plain_home_page(&page) {
                suffix.push_str(&format!("· {kind}"));
            }
            if page.proposed {
                if !suffix.is_empty() {
                    suffix.push(' ');
                }
                suffix.push_str(&format!("· {}", crate::wording::FROM_AN_AGENT.to_uppercase()));
            }
            if running > 0 {
                if !suffix.is_empty() {
                    suffix.push(' ');
                }
                suffix.push_str(&format!("· {running} AGENT{} WORKING HERE", if running == 1 { "" } else { "S" }));
            }
            let mut total_w = chip_w;
            if !suffix.is_empty() {
                let rem = (room - chip_w - 6.0).max(0.0);
                if rem >= 20.0 {
                    let (suf, _) = self.fitted(gpu, &suffix, LOOK_TAG, rem);
                    self.put(&mut quads, &suf, chip_r.right() + 6.0, chip_r.y + (chip_h - suf.h) * 0.5, if running > 0 { t.signal_agent } else { t.ink2 }, 1.0);
                    total_w += 6.0 + suf.w;
                }
            }
            (total_w, chip_h)
        } else {
            let mut kind_words = kind.to_string();
            if page.proposed {
                kind_words.push_str(&format!(" · {}", crate::wording::FROM_AN_AGENT.to_uppercase()));
            }
            if running > 0 {
                kind_words.push_str(&format!(" · {running} AGENT{} WORKING HERE", if running == 1 { "" } else { "S" }));
            }
            let kind_words = self.label(&kind_words);
            let (tag, _) = self.fitted(gpu, &kind_words, self.label_face(LOOK_TAG), room);
            self.put(&mut quads, &tag, r.x + 16.0, ty, if running > 0 { t.signal_agent } else { t.ink2 }, 1.0);
            (tag.w, tag.h)
        };
        let look = self.titled(if compact { LOOK_HUB_COMPACT } else { LOOK_HUB_TITLE });
        // Full size: as many lines as the layout grew the hub for (2 to 4).
        let lines = self.layout.hub_lines.max(1);
        let wrapped = self.text.wrap(&page.title, self.px(look), room * s, lines);
        let mut y = ty + eyebrow_h + if compact { 2.0 } else if is_home { 4.0 } else { 6.0 };
        let line_h = if compact { 22.0 } else { plex::HUB_LINE };
        for line in &wrapped {
            let shown = self.text(gpu, line, look);
            self.put(&mut quads, &shown, r.x + 16.0, y, t.ink_bright, 1.0);
            y += line_h;
        }
        // Still cut (a compact die's one line, or no room to grow): the
        // whole title in the tooltip while the hub is pointed at, or while
        // it's selected and the title isn't whole anywhere else on screen
        // (the heading, or the top of the notes).
        if wrapped.last().is_some_and(|l| l.ends_with('…')) {
            let hub = self.layout.hub;
            if self.hover_state.hub {
                self.tip = Some((hub, page.title.clone()));
            } else if self.selection == Selection::Center && !self.title_elsewhere() {
                self.tip_sel = Some((hub, page.title.clone()));
            }
        }
        // What it is, most important first, as far as it fits (the kind
        // is already on the line above the name).
        let said = ["TOPIC", "NOTE", "HUNCH", "◇ POSITION", "? OPEN QUESTION", "? ANSWERED", "FROM AN AGENT"];
        let parts: Vec<(String, Rgb)> = self.center_parts().into_iter().filter(|(w, _)| !said.contains(&w.as_str())).collect();
        let mut x = r.x + 16.0;
        // A short hub: the line goes beside the name instead of under it.
        let py = if r.h < 84.0 { ty } else { r.bottom() - if compact { 20.0 } else { 26.0 } };
        if r.h < 84.0 {
            x += eyebrow_w + 14.0;
        }
        for (word, colour) in parts {
            let shown = self.text(gpu, &word, LOOK_HUB_WORDS);
            if x + shown.w > r.right() - 16.0 {
                break;
            }
            // "3 for · 1 against" turns its digits when a stance changes.
            if word.contains(" for · ") && word.ends_with(" against") {
                self.reel(gpu, &mut quads, "page:hub-stance", &word, LOOK_HUB_WORDS, f32::INFINITY, x, py, colour, 1.0);
            } else {
                self.put(&mut quads, &shown, x, py, colour, 1.0);
            }
            x += shown.w + 12.0;
        }
        quads
    }

    /// The key: what each build of trace and each outline means.
    pub(super) fn legend_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let Some(r) = self.layout.legend else { return Vec::new() };
        let t = self.theme.clone();
        let (look, c) = (self.look(), self.ctx());
        let mut quads = look.legend(&c, r);
        // F1 opens the guide (its map key chapter explains the key).
        let words = self.heading_label("KEY · F1 GUIDE");
        let head = self.text(gpu, &words, self.label_face(LOOK_TAG));
        self.put(&mut quads, &head, r.x + 10.0, r.y + 8.0, self.label_colour(), 1.0);
        let mut y = r.y + 30.0;
        let key_face = self.label_face(LOOK_KEY);
        for (kind, word) in look.key_traces() {
            quads.extend(look.trace(&c, [r.x + 12.0, y], [r.x + 52.0, y], kind, t.bus_children));
            let shown = self.text(gpu, look.trace_word(kind).unwrap_or(word), key_face);
            self.put(&mut quads, &shown, r.x + 62.0, y - shown.h / 2.0, t.ink, 1.0);
            y += 19.0;
        }
        y += 6.0;
        // A look whose kinds are parts: each part beside its word, in two
        // columns (the mock-up's key: nine kinds in Silicon rig; eleven in Default).
        let parts = look.key_parts();
        if !parts.is_empty() {
            let col_w = (r.w - 12.0) / 2.0;
            let rows = parts.len().div_ceil(2);
            let (step, icon_s, y0) = if rows <= 4 {
                (24.0, 20.0, y + 4.0)
            } else {
                let top = y - 6.0;
                let avail = (r.bottom() - 10.0 - top).max(20.0);
                let step = (avail / rows as f32).min(22.0);
                let icon_s = (step - 2.0).floor().clamp(16.0, 20.0);
                (step, icon_s, top + step * 0.5)
            };
            for (i, (kind, outline, word)) in parts.iter().enumerate() {
                let (col, row) = (i / rows, i % rows);
                let x = r.x + 10.0 + col as f32 * col_w;
                let cy = y0 + row as f32 * step;
                quads.extend(look.kind_mark(&c, Rect::new(x, cy - icon_s * 0.5, icon_s, icon_s), Mini::default(), kind, *outline, false, false));
                let (shown, _) = self.fitted(gpu, word, key_face, col_w - icon_s - 12.0);
                self.put(&mut quads, &shown, x + icon_s + 6.0, cy - shown.h / 2.0, t.ink, 1.0);
            }
            return quads;
        }
        for (outline, word) in look.key_kinds() {
            let cell = Rect::new(r.x + 18.0, y - 6.0, 28.0, 12.0);
            quads.extend(look.key_sample(&c, cell, outline));
            let shown = self.text(gpu, word, key_face);
            self.put(&mut quads, &shown, r.x + 62.0, y - shown.h / 2.0, t.ink, 1.0);
            y += 19.0;
        }
        quads
    }

    /// The words for sides with no room: "JUMPS 1 · HIDDEN AT THIS SIZE".
    fn hidden_line(&self) -> String {
        let name = |g: Group| match g {
            Group::Parents => "PARENTS",
            Group::Jumps => "JUMPS",
            Group::Children => "CHILDREN",
            Group::Siblings => "BESIDE IT",
        };
        let words: Vec<String> = self.layout.hidden.iter().map(|(g, n)| format!("{} {n}", name(*g))).collect();
        self.label(&format!("{} · HIDDEN AT THIS SIZE", words.join(" · ")))
    }

    /// Where the hidden sides' words sit on the children's badge line (their
    /// left edge), so a hot bus's tag keeps clear of them. None: not there.
    fn hidden_left(&mut self, gpu: &Gpu) -> Option<f32> {
        if self.layout.hidden.is_empty() {
            return None;
        }
        self.layout.group(Group::Children)?.branches.iter().find(|b| b.count > 0)?;
        let inner = self.layout.inner;
        let room = inner.right() - self.layout.hub.mid().0 - 20.0;
        let line = self.hidden_line();
        let (shown, _) = self.fitted(gpu, &line, LOOK_TAG, room);
        Some(inner.right() - shown.w)
    }

    /// Sides with no room on this die: said, so nothing is silently gone.
    pub(super) fn hidden_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let t = self.theme.clone();
        let mut quads = Vec::new();
        if self.layout.hidden.is_empty() {
            return quads;
        }
        let line = self.hidden_line();
        let inner = self.layout.inner;
        // On the children's badge line, at the right (it's free there);
        // under the hub, centred on it, when there are no children.
        match self.layout.group(Group::Children).and_then(|g| g.branches.iter().find(|b| b.count > 0)).map(|b| b.badge[1]) {
            Some(y) => {
                let room = inner.right() - self.layout.hub.mid().0 - 20.0;
                let (shown, _) = self.fitted(gpu, &line, LOOK_TAG, room);
                self.put(&mut quads, &shown, inner.right() - shown.w, y - shown.h, t.ink2, 1.0);
            }
            None => {
                let (shown, _) = self.fitted(gpu, &line, LOOK_TAG, inner.w);
                let x = (self.layout.hub.mid().0 - shown.w / 2.0).clamp(inner.x, (inner.right() - shown.w).max(inner.x));
                self.put(&mut quads, &shown, x, self.layout.hub.bottom() + 20.0 - shown.h, t.ink2, 1.0);
            }
        }
        quads
    }

    /// A cell whose name is cut: its full name in the tooltip while it's
    /// pointed at, or while it's selected and the preview under the map
    /// (which shows the whole title) has no room. The pointer's wins.
    pub(super) fn cut_tip(&mut self, plate: Rect, title: &str, hovered: bool, selected: bool) {
        if hovered {
            self.tip = Some((plate, title.to_string()));
        } else if selected && self.layout.preview.is_none() {
            self.tip_sel = Some((plate, title.to_string()));
        }
    }
}
