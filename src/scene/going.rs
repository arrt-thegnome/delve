//! The camera and going: the zoom from one focus to the next and the view
//! it draws, moving the focus (`go`), what's under a point on the die, and
//! the keyboard's steps.

use super::*;

/// How far a full lift takes a dot toward the blue: 0.4 on the dark die
/// (the mock had 0.55; lowered when the user asked for subtler colour); on the
/// pale die a darker dot shows less, so more (tuned by eye, Nov 26 2026).
const RIPPLE_GAIN_DARK: f32 = 0.4;
const RIPPLE_GAIN_LIGHT: f32 = 0.9;

impl Scene {
    /// Where the zoom is, 0 to 1 (1: none going on).
    pub(super) fn zoom_progress(&self, now: Instant) -> f32 {
        match &self.zoom {
            Some(z) if self.zoom_on() => (now.duration_since(z.start).as_secs_f32() / ZOOM.as_secs_f32()).min(1.0),
            _ => 1.0,
        }
    }

    /// The camera for the die's drawing now: zooming in, the new die grows
    /// out of the picked cell; zooming out, the old die shrinks into its
    /// cell on the new one. None when there's no zoom.
    pub(super) fn zoom_camera(&self, now: Instant) -> Option<Camera> {
        let z = self.zoom.as_ref()?;
        let p = self.zoom_progress(now);
        if p >= 1.0 {
            return None;
        }
        let e = ease(p);
        let full = self.layout.inner;
        let (from, to) = if z.out { (full, z.cell) } else { (z.cell, full) };
        let at = Rect::new(lerp(from.x, to.x, e), lerp(from.y, to.y, e), lerp(from.w, to.w, e), lerp(from.h, to.h, e));
        let s = self.scale;
        let camera = fit_camera(full, at);
        // The camera works in physical pixels.
        Some(Camera { scale: camera.scale, offset: [camera.offset[0] * s, camera.offset[1] * s] })
    }

    /// The view to draw a frame with: the clock for pulses (wrapped every
    /// hour, a whole number of the pulse's patterns, so it never jumps),
    /// and the zoom's camera in slot 1.
    pub fn view(&self, now: Instant) -> View {
        // A shot's set clock (--at) moves the dashes too.
        let time = self.clock.unwrap_or_else(|| now.duration_since(self.started).as_secs_f32() % 3600.0);
        let mut view = View { time: if self.agent_pulses_on() { time } else { 0.0 }, ..View::default() };
        if let Some(camera) = self.zoom_camera(now) {
            view.cameras[0] = camera;
        }
        if self.ripple_on(now) {
            let s = self.scale;
            let d = self.layout.die;
            let (step, off, side) = crate::silicon::fill_grid(s);
            let grid = [(d.x * s).round(), (d.y * s).round(), step as f32, off as f32, side as f32];
            // Toward the aluminium blue, the mock's signal blue (both
            // palettes); further on the pale die, where it shows less.
            let gain = if self.theme.palette == crate::theme::Palette::Light { RIPPLE_GAIN_LIGHT } else { RIPPLE_GAIN_DARK };
            view.ripple = self.ripples.view(now, self.settings.ripple, self.settings.strength, s, (self.theme.bus_beside, gain), grid);
        }
        view
    }

    /// Makes `id` the focused thought, zooming into its cell when it's on
    /// the die (or out of this one, into its cell there, when it isn't).
    pub fn go(&mut self, id: &str, now: Instant, remember: bool) {
        self.go_zooming(id, now, remember, false);
    }

    /// Navigates to the library's Home page (`graph.home_id()`).
    pub fn go_home(&mut self, now: Instant, remember: bool) {
        let home = self.graph.home_id().to_string();
        self.go(&home, now, remember);
    }

    /// `out`: zoom out when the old centre is a cell on the new die (going
    /// back); otherwise in, when the new centre is a cell on this one.
    pub(super) fn go_zooming(&mut self, id: &str, now: Instant, remember: bool, out: bool) {
        self.go_zooming_via(id, now, remember, out, None);
    }

    /// `via`, zooming out: the page on the new die to shrink into, and to
    /// select there (going up the chain more than one level, the page you
    /// came up from). Any move empties the way back down; the scale bar's
    /// moves put theirs back.
    pub(super) fn go_zooming_via(&mut self, id: &str, now: Instant, remember: bool, out: bool, via: Option<&str>) {
        if id == self.focus || !self.graph.thoughts.contains_key(id) {
            // There already: an open debrief may still have its stop to show.
            if id == self.focus && remember {
                self.debrief_here(now);
            }
            return;
        }
        // Moving away saves what's being written; if it can't be saved, stay.
        if !self.end_edit() {
            return;
        }
        self.nav.down.clear();
        if remember {
            self.history.push(self.focus.clone());
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
            self.nav.clear_forward();
        }
        let old = self.focus.clone();
        self.nav.record_visit(&old);
        let picked = self.cell_of(id);
        let map = std::mem::take(&mut self.last_map);
        self.armed = None;
        self.focus = id.to_string();
        // Visiting a page an agent made puts its "new" light out; the new
        // page's counters start fresh (they don't roll for the move).
        self.new_lights.visit(id);
        self.reels.forget_page();
        self.selection = Selection::Center;
        self.hover = None;
        self.scroll = [0; 4];
        self.notes_scroll = 0.0;
        // A new page's buses fold again; the page you came from stays out.
        self.fold_moved(via.unwrap_or(&old));
        self.relayout();
        if let Some(via) = via {
            // Lit, and scrolled into view before the zoom finds its cell.
            let _ = Group::ALL.iter().any(|g| self.select(*g, via));
        }
        let came_from = self.cell_of(via.unwrap_or(&old));
        self.zoom = match (out, picked, came_from) {
            (true, _, Some(cell)) | (false, None, Some(cell)) => Some(Zoom { start: now, out: true, cell, map }),
            (_, Some(cell), _) => Some(Zoom { start: now, out: false, cell, map: Vec::new() }),
            _ => None,
        };
        // What was lit belongs to the old page; the selection appears (no
        // glide); once the zoom lands, "you are here".
        self.hover_lit.clear();
        self.via_lit.clear();
        self.source_lit.clear();
        // Another page: the keys go back to the map, and nothing's outlined.
        self.source_keyed.clear();
        self.notes_keys = false;
        self.board_keys = false;
        self.notes_at = None;
        self.glide = None;
        self.drawn_selection = None;
        self.drawing_in.clear();
        self.relabels.clear();
        self.find_lit.clear();
        self.lens_change = None;
        self.nudged.clear();
        self.nudges.clear();
        let lands = if self.zoom.is_some() && self.zoom_on() { now + ZOOM } else { now };
        self.arrived = (self.transitions_on() || (self.signals_traces_on() && self.runs_hot().is_some())).then(|| (lands, Some(via.unwrap_or(&old).to_string())));
        self.sync_props_from_graph();
        // An open debrief shows this page's stop, or that it's a preview.
        self.debrief_follow(&old, now, remember);
    }

    /// Where `id` is drawn on the die now (its cell: plate and mark).
    pub(super) fn cell_of(&self, id: &str) -> Option<Rect> {
        self.layout.groups.iter().find_map(|g| {
            let list = self.list(g.group);
            g.cells.iter().find(|(i, _)| list.get(*i).is_some_and(|n| n.id == id)).map(|(_, r)| *r)
        })
    }

    /// What's under a point on the die, through the zoom's camera while it
    /// runs (zooming out, the old die is drawn: nothing on it is picked).
    pub(super) fn hit_die(&self, x: f32, y: f32, now: Instant) -> Option<Selection> {
        let Some(camera) = self.zoom_camera(now) else { return self.layout.hit(x, y) };
        if self.zoom.as_ref().is_some_and(|z| z.out) {
            return None;
        }
        let s = self.scale;
        let shown = |r: Rect| {
            let a = camera.apply([r.x * s, r.y * s]);
            let b = camera.apply([r.right() * s, r.bottom() * s]);
            Rect::new(a[0] / s, a[1] / s, (b[0] - a[0]) / s, (b[1] - a[1]) / s)
        };
        if shown(self.layout.hub).contains(x, y) {
            return Some(Selection::Center);
        }
        self.layout.groups.iter().find_map(|g| g.cells.iter().find(|(_, r)| shown(*r).contains(x, y)).map(|(i, _)| Selection::Cell(g.group, *i)))
    }

    pub fn selected_id(&self, selection: Selection) -> Option<String> {
        match selection {
            Selection::Center => Some(self.focus.clone()),
            // (The fold of agent pages is a cell, not a page.)
            Selection::Cell(group, index) => self.list(group).get(index).filter(|n| n.id != fold::FOLD_ID).map(|n| n.id.clone()),
        }
    }

    pub fn open_selected(&mut self, now: Instant) {
        // Enter on the fold of agent pages opens it.
        if let Selection::Cell(group, _) = self.selection {
            if self.fold_selected() {
                return self.unfold(group);
            }
        }
        if let Some(id) = self.selected_id(self.selection) {
            self.go(&id, now, true);
        }
    }

    pub fn step(&mut self, dir: Dir) {
        let from = self.selection_rect();
        let next = self.layout.step(self.selection, dir);
        if let Selection::Cell(group, index) = next {
            if let Some(g) = self.layout.group(group) {
                let at = Group::ALL.iter().position(|x| *x == group).unwrap_or(0);
                self.scroll[at] = plex::scroll_to(g, index);
                self.relayout();
            }
        }
        let moved = next != self.selection;
        self.selection = next;
        if moved {
            self.ripple_travel(from, crate::clock::now());
        }
    }

    /// Esc: the selection back to the centre, rippling there like an arrow.
    pub fn select_centre(&mut self) {
        let from = self.selection_rect();
        let moved = self.selection != Selection::Center;
        self.selection = Selection::Center;
        if moved {
            self.ripple_travel(from, crate::clock::now());
        }
    }

    /// The keyboard moved the selection: the ripple sweeps from where it
    /// was to where it is now, over the selection frame's glide, and the
    /// wake settles there. Same rules as the pointer's.
    fn ripple_travel(&mut self, from: Option<Rect>, now: Instant) {
        if !self.ripple_on(now) {
            return;
        }
        let (Some(from), Some(to)) = (from, self.selection_rect()) else { return };
        let mid = |r: Rect| [r.x + r.w / 2.0, r.y + r.h / 2.0];
        self.ripples.travel(mid(from), mid(to), now, crate::motion::GLIDE, self.settings.ripple);
    }
}
