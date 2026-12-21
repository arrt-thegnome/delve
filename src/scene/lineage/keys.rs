//! Opening, keys and scrolling in the lineage view (moved out of
//! `lineage.rs` in split 1d): L's refusal, toggle and close, ← → and
//! Enter, the wheel, `shot_lineage`, what a point or click hits, and the
//! top bar's and Just changed's lines.

use super::*;

impl Scene {
    /// Why L can't open the view on the centre (None: it can).
    pub fn lineage_refusal(&self) -> Option<&'static str> {
        let key = (self.focus.clone(), self.graph.links.len(), self.graph.stamp);
        if let Some((k, answer)) = self.cover_marks.lineage_refused.borrow().as_ref() {
            if *k == key {
                return *answer;
            }
        }
        let influence = Influence::of(&self.graph);
        let answer = data::refusal(&self.graph, &influence, &self.focus);
        *self.cover_marks.lineage_refused.borrow_mut() = Some((key, answer));
        answer
    }

    /// L: the map and the lineage view swap. On a page with no influence
    /// link (and no cluster) it says why and stays on the map.
    pub fn toggle_lineage(&mut self, now: Instant) {
        if self.lineage_view().is_some() {
            return self.close_lineage(now);
        }
        let influence = Influence::of(&self.graph);
        let Some(lineage) = Lineage::build(&self.graph, &influence, &self.focus) else {
            self.say(data::NO_LINKS.into(), true);
            return;
        };
        let note = lineage.shared_note(&self.graph, &influence);
        let strands = lineage.strands().len();
        let plural = if strands == 1 { "" } else { "s" };
        let said = if lineage.hub {
            format!("Lineage: the whole cluster, {strands} strand{plural}, oldest left · L: the map")
        } else if lineage.links.is_empty() {
            format!("Lineage: a root, {} · L: the map", data::stop_words(&self.graph, &lineage.centre))
        } else {
            format!("Lineage: {strands} strand{plural} back to the roots, oldest left · L: the map")
        };
        self.cover = Some(Cover::Lineage(View { data: lineage, note, chosen: None, scroll: 0.0, scroll_x: 0.0, scroll_max: 0.0, scroll_x_max: 0.0, follow: false, clickable: Vec::new() }));
        // Scrolled to the right end where the strands are wider than the
        // view: the page it opened on is on the right; MORE LEFT says the rest.
        let r = self.lineage_rect();
        let plan = self.lineage_plan();
        if let Some(view) = self.lineage_view_mut() {
            view.scroll_x_max = (plan.w - r.w).max(0.0);
            view.scroll_x = view.scroll_x_max;
            view.scroll_max = (plan.h - r.h).max(0.0);
        }
        self.cover_marks.swapped = Some(now);
        self.menu = None;
        self.say(said, false);
    }

    /// Whether the pointer (logical) is on something a click acts on in
    /// the open view: a page or a line's words, as last drawn.
    pub(in crate::scene) fn lineage_pointing(&self, x: f32, y: f32) -> Option<bool> {
        let view = self.lineage_view()?;
        Some(self.lineage_rect().contains(x, y) && view.clickable.iter().any(|c| c.contains(x, y)))
    }

    /// After a reload: the open view built again from the new links,
    /// keeping its chosen page and scroll. It closes (back on the map)
    /// when its page is gone or has no influence link left.
    pub(in crate::scene) fn lineage_reload(&mut self) {
        let Some(old) = self.take_lineage() else { return };
        let influence = Influence::of(&self.graph);
        let Some(data) = Lineage::build(&self.graph, &influence, &old.data.centre) else {
            self.say("Lineage closed: its page is gone or has no influence link now".into(), false);
            return;
        };
        let note = data.shared_note(&self.graph, &influence);
        let chosen = old.chosen.filter(|id| self.graph.get(id).is_some());
        self.cover = Some(Cover::Lineage(View { data, note, chosen, ..old }));
    }

    /// Back to the map, on the same centre.
    fn close_lineage(&mut self, now: Instant) {
        self.cover = None;
        self.cover_marks.swapped = Some(now);
        self.say("Back on the map · L: its lineage".into(), false);
    }

    /// Makes `id` the centre and swaps back to the map.
    fn lineage_centre(&mut self, id: &str, now: Instant) {
        self.cover = None;
        self.cover_marks.swapped = Some(now);
        if id != self.focus {
            self.go(id, now, true);
        }
        let title = self.graph.get(id).map(|t| data::short(&t.title).to_string()).unwrap_or_default();
        self.say(format!("{title} is the centre · L: its lineage"), false);
    }

    /// The view's keys while it's open. True: the key was the view's.
    /// The window gives the view every key once the anywhere keys (quit,
    /// style, LINE, palette, text sizes) have had theirs; Ctrl and Alt
    /// keys here do nothing (false), so none reaches the hidden map.
    pub fn lineage_key(&mut self, key: &Key, ctrl: bool, _shift: bool, alt: bool, now: Instant) -> bool {
        if self.lineage_view().is_none() || ctrl || alt {
            return false;
        }
        let page = (self.lineage_rect().h * 0.8).max(SCROLL_STEP);
        match key {
            Key::Character(c) if c.eq_ignore_ascii_case("l") => self.close_lineage(now),
            Key::Named(NamedKey::Escape | NamedKey::Backspace) => self.close_lineage(now),
            Key::Named(NamedKey::Enter) => match self.lineage_view().and_then(|v| v.chosen.clone()) {
                Some(id) => self.lineage_centre(&id, now),
                None => self.say("← → choose a page first; Enter makes it the centre".into(), false),
            },
            Key::Named(NamedKey::ArrowRight) => self.lineage_step(1),
            Key::Named(NamedKey::ArrowLeft) => self.lineage_step(-1),
            Key::Named(NamedKey::ArrowDown) => self.lineage_scroll(SCROLL_STEP),
            Key::Named(NamedKey::ArrowUp) => self.lineage_scroll(-SCROLL_STEP),
            k if matches!(k, Key::Named(NamedKey::PageDown)) || crate::scene::caps::is_space(k) => self.lineage_scroll(page),
            Key::Named(NamedKey::PageUp) => self.lineage_scroll(-page),
            Key::Named(NamedKey::Home) => self.lineage_scroll(-f32::MAX),
            Key::Named(NamedKey::End) => self.lineage_scroll(f32::MAX),
            _ => {}
        }
        true
    }

    /// ← →: the next or the earlier page, in date order (round).
    fn lineage_step(&mut self, by: isize) {
        let Some(view) = self.lineage_view_mut() else { return };
        let pages = &view.data.pages;
        if pages.is_empty() {
            return;
        }
        let n = pages.len() as isize;
        let at = view.chosen.as_ref().and_then(|c| pages.iter().position(|p| p == c));
        let next = match at {
            None if by > 0 => 0,
            None => n - 1,
            Some(i) => (i as isize + by).rem_euclid(n),
        } as usize;
        let id = pages[next].clone();
        let root = view.data.roots.contains(&id);
        view.chosen = Some(id.clone());
        view.follow = true;
        // A root with its own reason (step 6.9) says it whole here: its
        // cell may end it in "…".
        let reason = self.graph.get(&id).filter(|t| root && !t.stops.is_empty()).map(|t| format!(" · the line stops: {}", t.stops)).unwrap_or_default();
        let title = self.graph.get(&id).map(|t| t.title.clone()).unwrap_or(id);
        self.say(format!("Chosen: {title}{reason} · Enter makes it the centre"), false);
    }

    /// Scrolls the view by `by` logical pixels (down is positive).
    pub fn lineage_scroll(&mut self, by: f32) {
        if let Some(view) = self.lineage_view_mut() {
            view.scroll = (view.scroll + by).clamp(0.0, view.scroll_max.max(0.0));
        }
    }

    /// Scrolls the view sideways (Shift and the wheel).
    pub fn lineage_scroll_x(&mut self, by: f32) {
        if let Some(view) = self.lineage_view_mut() {
            view.scroll_x = (view.scroll_x + by).clamp(0.0, view.scroll_x_max.max(0.0));
        }
    }

    /// `shot --lineage WHAT`: the view open on the centre and settled (no
    /// swap mid-fade): `open`, `end` (scrolled to the last strand) or
    /// `chosen:ID` (that page chosen and scrolled into view).
    pub fn shot_lineage(&mut self, what: &str, now: Instant) -> Result<(), String> {
        if let Some(why) = self.lineage_refusal() {
            return Err(format!("--lineage: {why} on {}", self.focus));
        }
        self.toggle_lineage(now);
        self.cover_marks.swapped = None;
        match what.split_once(':') {
            None if what == "open" => {}
            None if what == "end" => {
                let r = self.lineage_rect();
                let plan = self.lineage_plan();
                if let Some(view) = self.lineage_view_mut() {
                    view.scroll_max = (plan.h - r.h).max(0.0);
                    view.scroll = view.scroll_max;
                }
            }
            Some(("chosen", id)) => {
                let view = self.lineage_view_mut().ok_or("--lineage: the view didn't open")?;
                if !view.data.pages.iter().any(|p| p == id) {
                    return Err(format!("--lineage chosen:{id}: not a page in this view"));
                }
                view.chosen = Some(id.to_string());
                view.follow = true;
            }
            _ => return Err(format!("--lineage takes open, end or chosen:ID, not '{what}'")),
        }
        Ok(())
    }

    /// Under 800 px wide the view is the line list.
    pub fn lineage_as_list(&self) -> bool {
        self.lineage_view().is_some() && self.lineage_rect().w < LIST_BELOW
    }

    /// The view's place: the map's and the side panel's, from under the
    /// top bar to the machine panel (or the narrow board).
    pub(in crate::scene) fn lineage_rect(&self) -> Rect {
        let (w, _) = self.layout.size;
        let y = self.layout.top.bottom();
        let floor = if self.layout.side.is_some() { self.layout.panel.y } else { self.layout.board.y.min(self.layout.panel.y) };
        Rect::new(0.0, y, w, (floor - y).max(0.0))
    }

    /// Where each page's cell is, as laid out now (window coordinates,
    /// logical pixels).
    #[cfg(test)]
    pub fn lineage_cells(&mut self) -> Vec<(String, Rect)> {
        let plan = self.lineage_plan();
        let (ox, oy) = self.lineage_origin();
        let mut out: Vec<(String, Rect)> = plan.cells.iter().map(|c| (c.id.clone(), Rect::new(c.rect.x + ox, c.rect.y + oy, c.rect.w, c.rect.h))).collect();
        out.extend(plan.items.iter().map(|i| (i.id.clone(), Rect::new(i.rect.x + ox, i.rect.y + oy, i.rect.w, i.rect.h))));
        out
    }

    /// Where content (0, 0) is in the window now.
    pub(super) fn lineage_origin(&self) -> (f32, f32) {
        let r = self.lineage_rect();
        let (sx, sy) = self.lineage_view().map_or((0.0, 0.0), |v| (v.scroll_x, v.scroll));
        (r.x - sx, r.y - sy)
    }

    /// What's under (x, y) (window, logical).
    fn lineage_hit(&mut self, x: f32, y: f32) -> Option<Hit> {
        let r = self.lineage_rect();
        if !r.contains(x, y) {
            return None;
        }
        let plan = self.lineage_plan();
        let (ox, oy) = self.lineage_origin();
        let (cx, cy) = (x - ox, y - oy);
        if let Some(p) = plan.plates.iter().find(|p| p.rect.contains(cx, cy)) {
            return Some(Hit::Line(p.from.clone(), p.to.clone()));
        }
        if let Some(c) = plan.cells.iter().find(|c| c.rect.contains(cx, cy)) {
            return Some(Hit::Page(c.id.clone()));
        }
        for item in &plan.items {
            if let Some(l) = item.lines.iter().find(|l| l.rect.contains(cx, cy)) {
                return Some(Hit::Line(l.from.clone(), l.to.clone()));
            }
            if item.rect.contains(cx, cy) {
                return Some(Hit::Page(item.id.clone()));
            }
        }
        None
    }

    /// A click while the view is open (window coordinates, logical): a
    /// page becomes the centre, on the map; a line's words are read whole
    /// in Just changed. Nothing under the view is clicked.
    pub(in crate::scene) fn lineage_click(&mut self, x: f32, y: f32, now: Instant) {
        match self.lineage_hit(x, y) {
            Some(Hit::Page(id)) => self.lineage_centre(&id, now),
            Some(Hit::Line(from, to)) => {
                let sentence = self.lineage_sentence(&from, &to);
                self.say(sentence, false);
            }
            None => {}
        }
    }

    /// A line whole, as Just changed reads it.
    pub(super) fn lineage_sentence(&self, from: &str, to: &str) -> String {
        let Some(view) = self.lineage_view() else { return String::new() };
        let step = view.data.links.iter().find(|(a, b, _)| a == from && b == to).map(|(_, _, s)| s.clone()).unwrap_or_default();
        let name = |id: &str| self.graph.get(id).map(|t| format!("{} ({})", data::short(&t.title), t.dates)).unwrap_or_else(|| id.to_string());
        format!("Line: {} → {}: {}", name(from), name(to), step.sentence())
    }

    /// Just changed while the view is open: the newest message (or how to
    /// read the view), then the how-known and carrier counts.
    pub(in crate::scene) fn lineage_screen_lines(&mut self, width: f32, lines: usize) -> Option<Vec<crate::scene::panel::ScreenLine>> {
        let view = self.lineage_view()?;
        let t = self.theme.clone();
        let counts = view.data.tally().known_line();
        let (first, colour) = match &self.said {
            Some(said) => (said.text.clone(), if said.error { t.alarm } else { t.new_ink }),
            None => ("Click a line's words to read it whole here; click a page, or Enter, to make it the centre on the map.".to_string(), t.ink2),
        };
        let s = self.scale;
        let look = self.px(crate::scene::panel::LOOK_SCREEN);
        let lines = lines.max(1);
        // A line the user clicked is read whole, the counts in what's left;
        // otherwise the counts whole where they fit (all but one line),
        // the message in what's left.
        // So is a root's own reason (step 6.9), said on opening or choosing it.
        let own_reason = |text: &str| view.data.roots.iter().filter_map(|r| self.graph.get(r)).any(|t| !t.stops.is_empty() && text.contains(t.stops.as_str()));
        let line_read = self.said.as_ref().is_some_and(|said| said.text.starts_with("Line: ") || own_reason(&said.text));
        let (message, counts) = if line_read {
            let message = self.text.wrap(&first, look, width * s, lines);
            let room = lines - message.len();
            let counts = if room > 0 { self.text.wrap(&counts, look, width * s, room) } else { Vec::new() };
            (message, counts)
        } else {
            let counts = self.text.wrap(&counts, look, width * s, lines.saturating_sub(1).max(1));
            let room = lines.saturating_sub(counts.len()).max(1);
            (self.text.wrap(&first, look, width * s, room), counts)
        };
        let mut out: Vec<crate::scene::panel::ScreenLine> = message.into_iter().map(|text| crate::scene::panel::ScreenLine { text, colour }).collect();
        out.extend(counts.into_iter().map(|text| crate::scene::panel::ScreenLine { text, colour: t.notes }));
        out.truncate(lines);
        Some(out)
    }

    /// The top bar's words while the view is open: what it shows, and
    /// the pushed, pulled and unsaid counts.
    pub(in crate::scene) fn lineage_top_words(&self) -> Option<(String, String, [usize; 3])> {
        let view = self.lineage_view()?;
        let d = &view.data;
        let title = self.graph.get(&d.centre).map(|t| t.title.clone()).unwrap_or_default();
        let strands = d.strands().len();
        let lines = d.links.len();
        let plural = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
        let rest = if d.hub {
            format!("the whole cluster · {} · {} · {}", plural(lines, "line", "lines"), plural(d.roots.len(), "root page", "root pages"), plural(strands, "strand", "strands"))
        } else if lines == 0 {
            format!("a root: {}", data::stop_words(&self.graph, &d.centre))
        } else {
            format!("{} back to {} · {}", plural(lines, "line", "lines"), plural(d.roots.len(), "root", "roots"), plural(strands, "strand", "strands"))
        };
        let rest = match d.backward_words() {
            Some(back) => format!("{rest} · {back}"),
            None => rest,
        };
        let shown = if d.hub { title } else { data::short(&title).to_string() };
        let tally = d.tally();
        Some((shown, rest, [tally.pushed, tally.pulled, tally.unsaid]))
    }
}
