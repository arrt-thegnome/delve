//! The lineage layer's switch (L, its refusal, its wires) and the swap
//! between the map and the timeline (6.7b): its progress, the sliding
//! pages and their quads.

use super::*;

impl Scene {
    // ---- the lineage layer (step 6.8a) ----

    /// Whether the lineage layer is on.
    pub fn timeline_lines_on(&self) -> bool {
        self.timeline_view().is_some_and(|v| v.lines)
    }

    /// Why L does nothing on this timeline (None: it turns the layer on
    /// and off).
    pub(in crate::scene) fn timeline_lines_refusal(&self) -> Option<&'static str> {
        self.timeline_view().filter(|v| v.layer.is_none()).map(|_| data::NO_LINKS_HERE)
    }

    /// L on the timeline: the lineage layer on (its LINEAGE rows added, the
    /// axis worked out with them, the lines faded in once with motion on)
    /// or off (a cut). Where no row has an influence link it says why.
    pub(super) fn toggle_lines(&mut self, now: Instant) {
        if let Some(why) = self.timeline_lines_refusal() {
            return self.say(why.into(), false);
        }
        let live = self.transitions_on();
        let Some(view) = self.timeline_view_mut() else { return };
        let Some(layer) = view.layer.take() else { return };
        view.lines = !view.lines;
        let said = if view.lines {
            view.data.add_layer(&layer);
            view.lines_at = live.then_some(now);
            view.list_scroll = 0.0;
            let links = layer.count_words(&view.data, "influence link");
            let rows = layer.rows_words();
            format!("Lineage lines on: {links} · {rows} · L takes them off")
        } else {
            view.data.drop_layer();
            view.lines_at = None;
            // A LINEAGE row selected: the question instead.
            if view.selected.as_ref().is_some_and(|s| !view.data.rows.iter().any(|r| r.id == *s)) {
                view.selected = None;
            }
            "Lineage lines off · L draws them".to_string()
        };
        view.layer = Some(layer);
        view.follow = true;
        self.say(said, false);
    }

    /// The layer's lines as laid out now, and the roots whose marks carry
    /// the stop sign (none while it's off).
    #[cfg(test)]
    pub fn timeline_wires(&mut self) -> (Vec<Wire>, Vec<String>) {
        let plan = self.timeline_layout();
        (plan.wires, plan.grounds.into_iter().map(|(id, _)| id).collect())
    }

    // ---- the swap (step 6.7b) ----

    /// How far the swap has come, eased (0 to 1; None: nothing plays, or
    /// motion is off). A shot's pinned frame plays whatever the motion.
    fn swap_progress(&self, now: Instant) -> Option<f32> {
        let swap = self.cover_marks.timeline_swap.as_ref()?;
        let t = match swap.pinned {
            Some(t) => t,
            None if self.transitions_on() => crate::motion::playing(swap.start, now, crate::motion::SWAP)?,
            None => return None,
        };
        Some(crate::motion::soft_out(t))
    }

    /// Each page the view in front draws now: the timeline's titles, or
    /// the map's cells (none under the lineage view).
    fn swap_targets(&mut self) -> Vec<(String, Rect)> {
        if self.timeline_view().is_some() {
            self.timeline_titles()
        } else if self.cover_hides_chat() {
            Vec::new()
        } else {
            self.map_rects()
        }
    }

    /// The pages sliding now (none when nothing plays): each page on both
    /// views, from where it left to where the view in front draws it.
    pub fn swap_slides(&mut self, now: Instant) -> Vec<Slide> {
        let Some(e) = self.swap_progress(now) else { return Vec::new() };
        let from = self.cover_marks.timeline_swap.as_ref().map(|s| s.from.clone()).unwrap_or_default();
        let mut out: Vec<Slide> = Vec::new();
        for (id, to) in self.swap_targets() {
            if out.iter().any(|s| s.id == id) {
                continue;
            }
            let Some(from) = from.iter().find(|(f, _)| *f == id).map(|(_, r)| *r) else { continue };
            if from == to {
                continue;
            }
            // Moved, not grown (the mock-up's translate): it has the size
            // it lands at all the way, so slides side by side never overlap.
            let at = Rect::new(lerp(from.x, to.x, e), lerp(from.y, to.y, e), to.w, to.h);
            out.push(Slide { id, from, to, at });
        }
        out
    }

    /// The rest of the view fading in while the swap plays (None: done).
    pub fn swap_fade_in(&self, now: Instant) -> Option<f32> {
        self.swap_progress(now)
    }

    /// Starts the swap, before the view changes: each page leaves from
    /// where it's drawn now (mid-swap, from where it is). A cut with
    /// motion off. Keys never wait for it.
    pub(super) fn swap_begin(&mut self, now: Instant) {
        if !self.transitions_on() {
            self.cover_marks.timeline_swap = None;
            return;
        }
        let mut from = self.swap_targets();
        for s in self.swap_slides(now) {
            match from.iter_mut().find(|(id, _)| *id == s.id) {
                Some(f) => f.1 = s.at,
                None => from.push((s.id, s.at)),
            }
        }
        self.cover_marks.timeline_swap = Some(crate::scene::cover::TimelineSwap { start: now, from, pinned: None });
    }

    /// The sliding pages drawn: a cell's plate, fading as it nears the
    /// timeline's row (and growing in toward the map), with the page's
    /// title, over a patch of the die where it lands on the map (so its
    /// cell, fading in under it, doesn't show twice).
    pub(in crate::scene) fn slide_quads(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        let slides = self.swap_slides(now);
        let Some(e) = self.swap_progress(now) else { return Vec::new() };
        let t = self.theme.clone();
        let s = self.scale;
        let to_map = self.timeline_view().is_none();
        // How much like a map cell it looks now: 1 on the map.
        let m = if to_map { e } else { 1.0 - e };
        let mut quads = Vec::new();
        let look = if self.timeline_rect().w >= WIDE_FROM { LOOK_ROW_WIDE } else { LOOK_ROW };
        // Every patch first, so none covers another page's slide.
        if to_map {
            for slide in &slides {
                self.solid(&mut quads, slide.to, t.die, 1.0);
            }
        }
        for slide in slides {
            let r = slide.at;
            self.solid(&mut quads, r, t.cell, m);
            quads.push(Quad::outline(r.x * s, r.y * s, r.w * s, r.h * s, 0.0, 1.0 * s, 0.0, t.cell_edge, m));
            let title = self.graph.get(&slide.id).map(|p| p.title.clone()).unwrap_or_default();
            let pad = lerp(44.0, 8.0, m);
            let (shown, _) = self.fitted(gpu, &title, look, (r.w - pad - 6.0).max(0.0));
            let y = lerp(r.y + (r.h - shown.h) / 2.0, r.y + 8.0, m);
            self.put(&mut quads, &shown, r.x + pad, y, t.ink, 1.0);
        }
        quads
    }
}
