//! Opening and closing the timeline, reloading it, its keys, selecting
//! and stepping rows and Meanwhile's top pages, scrolling, and the
//! `--timeline` shot states.

use super::*;

impl Scene {
    /// The parent the centre came in through: the trail's.
    fn came_in(&self) -> Option<String> {
        let n = self.path.len();
        (n >= 2 && self.path[n - 1] == self.focus).then(|| self.path[n - 2].clone())
    }

    /// Why T can't open a timeline on the centre (None: it can).
    pub fn timeline_refusal(&self) -> Option<&'static str> {
        data::refusal(&self.graph, &self.focus, self.came_in().as_deref())
    }

    /// T: the map and the timeline swap, once (`motion::SWAP`; a cut with
    /// motion off). Where there'd be no rows it says why and stays on the
    /// map.
    pub fn toggle_timeline(&mut self, now: Instant) {
        if self.timeline_view().is_some() {
            return self.close_timeline(now);
        }
        let built = data::whose(&self.graph, &self.focus, self.came_in().as_deref()).and_then(|(q, sel)| Timeline::build(&self.graph, &q, data::now_year()).map(|t| (t, sel)));
        let Some((data, selected)) = built else {
            self.say(data::NO_ROWS.into(), true);
            return;
        };
        self.swap_begin(now);
        let n = data.rows.len();
        let undated = data.count(Group::NoDate);
        let title = self.graph.get(&data.question).map(|t| t.title.clone()).unwrap_or_else(|| data.question.clone());
        let whose = if selected.is_some() { "Timeline of its question, " } else { "Timeline of " };
        let said = format!("{whose}{title}: {n} page{} · {undated} undated · T: the map", if n == 1 { "" } else { "s" });
        self.cover = Some(Cover::Timeline(View::new(&self.graph, data, selected)));
        self.menu = None;
        self.say(said, false);
    }

    /// Back to the map, on the same centre: the swap plays back.
    pub(super) fn close_timeline(&mut self, now: Instant) {
        self.swap_begin(now);
        self.cover = None;
        self.say("Back on the map · T: its timeline".into(), false);
    }

    /// Makes `id` the centre and goes back to the map: the swap plays
    /// toward its map (the page slides to the centre plate), not the
    /// map's zoom as well.
    pub(super) fn timeline_centre(&mut self, id: &str, now: Instant) {
        self.swap_begin(now);
        self.cover = None;
        if id != self.focus {
            self.go(id, now, true);
            if self.cover_marks.timeline_swap.as_ref().is_some_and(|s| s.start == now) {
                self.zoom = None;
            }
        }
        let title = self.graph.get(id).map(|t| t.title.clone()).unwrap_or_default();
        self.say(format!("{title} is the centre · T: its timeline"), false);
    }

    /// After a reload: the view built again, keeping its selection. It
    /// closes (back on the map) when its question is gone or has no pages.
    pub(in crate::scene) fn timeline_reload(&mut self) {
        let Some(old) = self.take_timeline() else { return };
        let Some(mut data) = Timeline::build(&self.graph, &old.data.question, data::now_year()) else {
            self.say("Timeline closed: its question is gone or has no pages now".into(), false);
            return;
        };
        // The layer again from the new library; on still where it was on
        // and has lines.
        let layer = Layer::build(&self.graph, &delve::lineage::Influence::of(&self.graph), &data);
        let lines = old.lines && layer.is_some();
        // Meanwhile again from the new library (from the question's own
        // rows, as when it opened); the strip stays open on the same top
        // page where it still is one.
        let mw = Meanwhile::build(&self.graph, &data);
        if let Some(layer) = layer.as_ref().filter(|_| lines) {
            data.add_layer(layer);
        }
        let was = old.mw_page().map(|p| p.id.clone());
        let selected = old.selected.clone().filter(|id| data.rows.iter().any(|r| r.id == *id));
        let top: Vec<String> = mw.top(TOP_OPEN).iter().map(|p| p.id.clone()).collect();
        let strip_open = old.strip_open && !top.is_empty();
        let mw_at = was.and_then(|id| top.iter().position(|t| *t == id)).unwrap_or(0);
        self.cover = Some(Cover::Timeline(View { data, selected, mw, strip_open, mw_at, layer, lines, lines_at: None, ..old }));
    }

    /// The view's keys while it's open. True: the key was the view's.
    /// The window gives the view every key once the anywhere keys (quit,
    /// style, LINE, palette, text sizes) have had theirs; Ctrl and Alt
    /// keys here do nothing (false), so none reaches the hidden map.
    pub fn timeline_key(&mut self, key: &Key, ctrl: bool, _shift: bool, alt: bool, now: Instant) -> bool {
        if self.timeline_view().is_none() || ctrl || alt {
            return false;
        }
        let strip_open = self.timeline_strip_open();
        let on_last = self.timeline_view().is_some_and(|v| v.selected.is_some() && v.selected.as_ref() == v.data.rows.last().map(|r| &r.id));
        match key {
            Key::Character(c) if c.eq_ignore_ascii_case("t") => self.close_timeline(now),
            Key::Character(c) if c.eq_ignore_ascii_case("l") => self.toggle_lines(now),
            Key::Character(c) if matches!(c.as_str(), "-" | "=" | "+") => self.say(data::NO_LEVELS.into(), false),
            Key::Named(NamedKey::Backspace) => self.close_timeline(now),
            Key::Named(NamedKey::Escape) => {
                // The open strip or a row: the question (closing the strip).
                if strip_open || self.timeline_view().is_some_and(|v| v.selected.is_some()) {
                    self.timeline_select(None);
                } else {
                    self.close_timeline(now);
                }
            }
            Key::Named(NamedKey::Enter) => {
                let (selected, question) = self.timeline_view().map(|v| (v.mw_page().map(|p| p.id.clone()).or(v.selected.clone()), v.data.question.clone())).unwrap_or_default();
                self.timeline_centre(&selected.unwrap_or(question), now);
            }
            // Meanwhile open: the arrows walk its top pages; ← ↑ from the
            // first go back to the last row.
            Key::Named(NamedKey::ArrowRight | NamedKey::ArrowDown) if strip_open => self.mw_step(1),
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowUp) if strip_open => self.mw_step(-1),
            // ↓ (or →) from the last row opens it.
            Key::Named(NamedKey::ArrowRight | NamedKey::ArrowDown) if on_last => self.open_strip(),
            Key::Named(NamedKey::ArrowRight | NamedKey::ArrowDown) => self.timeline_step(1),
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowUp) => self.timeline_step(-1),
            k if matches!(k, Key::Named(NamedKey::PageDown)) || crate::scene::caps::is_space(k) => {
                let fit = self.timeline_layout().fit.max(1) as isize;
                self.timeline_step(fit);
            }
            Key::Named(NamedKey::PageUp) => {
                let fit = self.timeline_layout().fit.max(1) as isize;
                self.timeline_step(-fit);
            }
            Key::Named(NamedKey::Home) => {
                let first = self.timeline_view().and_then(|v| v.data.rows.first()).map(|r| r.id.clone());
                if first.is_some() {
                    self.timeline_select(first);
                }
            }
            Key::Named(NamedKey::End) => self.timeline_step(isize::MAX / 2),
            _ => {}
        }
        true
    }

    /// Selects a row (None: the question), scrolled into view, and says so.
    pub(super) fn timeline_select(&mut self, id: Option<String>) {
        let Some(view) = self.timeline_view_mut() else { return };
        view.selected = id.clone();
        view.follow = true;
        // A row or the question: Meanwhile closes.
        view.strip_open = false;
        let said = match id {
            Some(id) => {
                let title = self.graph.get(&id).map(|t| t.title.clone()).unwrap_or(id);
                format!("Selected: {title} · Enter makes it the centre")
            }
            None => "The question · Enter makes it the centre, Esc or T: the map".into(),
        };
        self.say(said, false);
    }

    /// Opens Meanwhile on its first top page (↓ from the last row, or a
    /// click on the closed strip). With none, it says so and stays shut.
    pub(super) fn open_strip(&mut self) {
        let Some(view) = self.timeline_view_mut() else { return };
        if view.mw.pages.is_empty() {
            self.say("Meanwhile has no other pages from these years".into(), false);
            return;
        }
        view.strip_open = true;
        view.mw_at = 0;
        // The last row stays selected underneath, in view.
        view.follow = true;
        let n = view.mw.pages.len();
        let title = view.mw_page().map(|p| p.title.clone()).unwrap_or_default();
        self.say(format!("Meanwhile: {n} other page{} from these years · Selected: {title} · Enter makes it the centre", if n == 1 { "" } else { "s" }), false);
    }

    /// ← → ↑ ↓ on the open strip: its next or earlier top page; ← ↑ from
    /// the first selects the last row and closes it; the last stays put.
    fn mw_step(&mut self, by: isize) {
        // Only the top pages the strip draws (a short window draws fewer
        // than `TOP_OPEN`; 6.7a review).
        let drawn = self.timeline_layout().strip.top.len();
        let Some(view) = self.timeline_view_mut() else { return };
        let n = drawn.max(1) as isize;
        let next = view.mw_at as isize + by;
        if next < 0 {
            let last = view.data.rows.last().map(|r| r.id.clone());
            return self.timeline_select(last);
        }
        view.mw_at = next.min(n - 1).max(0) as usize;
        let title = view.mw_page().map(|p| p.title.clone()).unwrap_or_default();
        self.say(format!("Selected: {title} · Enter makes it the centre"), false);
    }

    /// ← → ↑ ↓: the next or the earlier row, in drawn order; before the
    /// first is the question. The ends stay put.
    fn timeline_step(&mut self, by: isize) {
        let Some(view) = self.timeline_view() else { return };
        let rows = &view.data.rows;
        let at = view.selected.as_ref().and_then(|s| rows.iter().position(|r| r.id == *s)).map_or(-1, |i| i as isize);
        let next = (at.saturating_add(by)).clamp(-1, rows.len() as isize - 1);
        let id = (next >= 0).then(|| rows[next as usize].id.clone());
        self.timeline_select(id);
    }

    /// The wheel: `rows` rows down (negative up).
    /// A touchpad's small steps add up (`View::wheel`) and move a row only
    /// once they make a whole one. The selection moves with the rows, so
    /// it stays in view.
    pub fn timeline_scroll(&mut self, rows: f32) {
        let pointer = self.pointer;
        let Some(view) = self.timeline_view_mut() else { return };
        // Over Meanwhile: nothing there scrolls, and the rows stay put.
        if view.strip_rect.contains(pointer.0, pointer.1) {
            return;
        }
        // Over the small window's line list (6.8b): it scrolls, a notch a
        // step (kept in range when it's laid out).
        if view.list_rect.contains(pointer.0, pointer.1) {
            view.list_scroll = (view.list_scroll + rows * LIST_STEP).max(0.0);
            self.timeline_layout();
            return;
        }
        view.wheel += rows;
        // (A hair of slack, so ten steps of 0.1 make the whole row.)
        let step = (view.wheel + view.wheel.signum() * 1e-4).trunc();
        view.wheel -= step;
        if step == 0.0 {
            return;
        }
        view.first = (view.first as isize + step as isize).max(0) as usize;
        view.follow = false;
        let plan = self.timeline_layout();
        let Some(view) = self.timeline_view_mut() else { return };
        let at = view.selected.as_ref().and_then(|s| view.data.rows.iter().position(|r| r.id == *s));
        if let Some(i) = at.filter(|_| plan.fit > 0) {
            let last = (plan.first + plan.fit).saturating_sub(1);
            let kept = i.clamp(plan.first, last);
            if kept != i {
                view.selected = Some(view.data.rows[kept].id.clone());
            }
        }
    }

    /// `shot --timeline WHAT`: the view open on the centre: `open`, `end`
    /// (the last row selected) or `selected:ID`.
    pub fn shot_timeline(&mut self, what: &str, now: Instant) -> Result<(), String> {
        if let Some(why) = self.timeline_refusal() {
            return Err(format!("--timeline: {why} on {}", self.focus));
        }
        // The swap at half time (step 6.7b), pinned: map to timeline
        // (`swap`), or back (`swap-back`).
        let pin = |scene: &mut Scene, from: Vec<(String, Rect)>| {
            scene.cover_marks.timeline_swap = Some(crate::scene::cover::TimelineSwap { start: now, from, pinned: Some(0.5) });
        };
        if what == "swap" {
            let from = self.map_rects();
            self.toggle_timeline(now);
            pin(self, from);
            return Ok(());
        }
        self.toggle_timeline(now);
        // The lineage layer on (step 6.8a), landed: `lines`, `lines-end`,
        // `lines-selected:ID`.
        let what = match what.strip_prefix("lines") {
            Some(rest) => {
                if self.timeline_lines_refusal().is_some() {
                    return Err(format!("--timeline {what}: {} on {}", data::NO_LINKS_HERE, self.focus));
                }
                self.toggle_lines(now);
                if let Some(v) = self.timeline_view_mut() {
                    v.lines_at = None;
                }
                match rest.strip_prefix('-') {
                    Some(r) => r,
                    None if rest.is_empty() => "open",
                    None => return Err(format!("--timeline takes lines, lines-end or lines-selected:ID, not '{what}'")),
                }
            }
            None => what,
        };
        if what == "swap-back" {
            let from = self.timeline_titles();
            self.close_timeline(now);
            pin(self, from);
            return Ok(());
        }
        match what.split_once(':') {
            None if what == "open" => {}
            None if what == "end" => self.timeline_step(isize::MAX / 2),
            // Meanwhile open, as ↓ from the last row.
            None if what == "meanwhile" => {
                self.timeline_step(isize::MAX / 2);
                self.open_strip();
            }
            Some(("selected", id)) => {
                let ok = self.timeline_view().is_some_and(|v| v.data.rows.iter().any(|r| r.id == id));
                if !ok {
                    return Err(format!("--timeline selected:{id}: not a row of this timeline"));
                }
                self.timeline_select(Some(id.to_string()));
            }
            _ => return Err(format!("--timeline takes open, end, meanwhile, swap, swap-back, selected:ID or lines (lines-end, lines-selected:ID), not '{what}'")),
        }
        Ok(())
    }
}
