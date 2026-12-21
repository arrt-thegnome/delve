//! Attention: the one-shot motions that answer what the user did
//! (`motion.rs`), which motions the settings let play, and the die's
//! source ticks.

use super::*;

impl Scene {
    // ---- attention (`motion.rs`): one-shot motions ----

    /// True while a one-shot motion plays (or is about to): every frame.
    pub(super) fn attention_busy(&self, now: Instant) -> bool {
        use crate::motion::{pending, ARRIVE, CAME_FROM, DRAW_IN, FOLD_LIGHT, GLIDE, HOT_WARM, LENS_FADE, NUDGE, RELABEL};
        if !self.live() {
            return false;
        }
        let transitions = self.transitions_on()
            && (self.arrived.as_ref().is_some_and(|(start, _)| pending(*start, now, ARRIVE.max(CAME_FROM)))
                || self.nudges.values().any(|start| pending(*start, now, NUDGE))
                || self.cover_busy(now));
        let hover = self.hover_motion_on()
            && (self.hover_lit.busy(now)
                || self.via_lit.busy(now)
                || self.source_lit.busy(now)
                || self.source_keyed.busy(now)
                || self.glide.is_some_and(|(_, start)| pending(start, now, GLIDE))
                || self.find_lit.busy(now)
                || self.lens_change.as_ref().is_some_and(|(_, start)| pending(*start, now, LENS_FADE))
                || self.preview_busy(now)
                || self.cap_hover.busy(now)
                || self.peek_busy(now)
                || self.line_slid.is_some_and(|start| pending(start, now, line::SLIDE)));
        let signals = self.signals_traces_on()
            && (self.fold.lit.iter().flatten().any(|start| pending(*start, now, FOLD_LIGHT))
                || self.drawing_in.values().any(|start| pending(*start, now, DRAW_IN))
                || self.connects_busy(now)
                || self.relabels.values().any(|(_, start)| pending(*start, now, RELABEL))
                || self.pulse_busy(now)
                || (self.runs_hot().is_some() && self.arrived.as_ref().is_some_and(|(start, _)| pending(*start, now, HOT_WARM))));
        transitions || hover || signals || self.ripple_busy(now)
    }

    /// Each frame: Ctrl+K open with words in it fades the rest of the die
    /// back; closed (or emptied), it comes back.
    pub(super) fn note_find(&mut self, now: Instant) {
        let query = self.find.as_ref().filter(|f| f.mode == Mode::Go && !f.query().trim().is_empty()).map(|f| f.query().to_string());
        if query.is_some() || self.find_lit.wanted().is_some() {
            let live = self.hover_motion_on();
            self.find_lit.set(query, now, live);
        }
    }

    /// Each frame: a side that shows more than fits for the first time on
    /// this page nudges once (after the zoom has landed).
    pub(super) fn note_overflow(&mut self, now: Instant) {
        if !self.transitions_on() || self.zooming(now) {
            return;
        }
        // Starts once the came-from glow ends (it's drawn where the card sits
        // still); pending till then, so frames keep coming to play it.
        let at = self.arrived.as_ref().map_or(now, |(start, _)| (*start + crate::motion::CAME_FROM).max(now));
        let more: Vec<Group> = self.layout.groups.iter().filter(|g| has_more(g)).map(|g| g.group).collect();
        for group in more {
            if self.nudged.insert(group) {
                self.nudges.insert(group, at);
            }
        }
    }

    /// How far down (up is negative) a nudge has the cards of `group` at
    /// `now`: the way scrolling for more would move them. 0 at rest.
    pub(super) fn nudge_shift(&self, group: Group, facing: plex::Facing, now: Instant) -> f32 {
        let start = self.nudges.get(&group).filter(|_| self.transitions_on());
        let push = start.and_then(|start| crate::motion::playing(*start, now, crate::motion::NUDGE)).map_or(0.0, crate::motion::nudge);
        if facing == plex::Facing::Above { push } else { -push }
    }

    /// Master gate: the desktop allows animations and Delve's own Animations
    /// setting is on.
    pub(super) fn motion_on(&self) -> bool {
        self.motion && self.settings.animations && self.layout_cfg.reduced_motion != Some(true)
    }

    /// The one-shot motions play: motion on, in the window (or in a shot
    /// that asks for one). Off, what's lit is lit at once and the rest cuts.
    pub(super) fn live(&self) -> bool {
        self.motion_on() && self.ambient
    }

    /// Page transitions (zoom, view swaps, arrival ring, trail slide, nudge).
    pub(super) fn transitions_on(&self) -> bool {
        self.live() && self.settings.transitions
    }

    /// Page zoom (also runs in `--from` shots where `ambient` is false).
    pub(super) fn zoom_on(&self) -> bool {
        self.motion_on() && self.settings.transitions
    }

    /// Selection glide, hover/source/bar-preview/preview-pane/Find/lens fades, cap lifts, switch slide.
    pub(super) fn hover_motion_on(&self) -> bool {
        self.live() && self.settings.hover_motion
    }

    /// Key cap tap sink (runs in caps tests where `ambient` is false).
    pub(super) fn tap_sink_on(&self) -> bool {
        self.motion_on() && self.settings.hover_motion
    }

    /// Bar signals, trace draw-in, relabel, review fill, fold/hot glow, guide draw-in.
    pub(super) fn signals_traces_on(&self) -> bool {
        self.live() && self.settings.signals_traces
    }

    /// Rolling digit drums and status/header line rolls.
    pub(super) fn rolling_counters_on(&self) -> bool {
        self.live() && self.settings.rolling_counters
    }

    /// The source ticks (vias) on the die: their card, which tick, where,
    /// the source number it stands for, and whether that is one of the
    /// centre's sources (the link was written on the centre) or the other
    /// page's.
    pub(super) fn vias(&self) -> Vec<Via> {
        let mut out = Vec::new();
        for g in self.layout.groups.iter().filter(|g| g.group != Group::Siblings) {
            let list = self.list(g.group);
            for st in &g.stations {
                let Some(n) = list.get(st.index) else { continue };
                let crate::silicon::Trace::Documented(k) = draw::trace_of(n).0 else { continue };
                // As `silicon::trace` places them: up to 4, evenly along it.
                let k = k.min(4);
                for i in 0..k {
                    let p = crate::gpu::along(st.port, st.pin, (i as f32 + 1.0) / (k as f32 + 1.0), 0.0);
                    out.push((Selection::Cell(g.group, st.index), i, p, n.cites.get(i).copied(), n.cites_here));
                }
            }
        }
        out
    }

    /// The tick under a point (not while zooming).
    pub(super) fn via_at(&self, x: f32, y: f32, now: Instant) -> Option<(Selection, usize)> {
        if self.zoom_camera(now).is_some() {
            return None;
        }
        // Ticks sit 4 to 5 px apart: the nearest one within reach wins.
        let far = |v: &Via| (v.2[0] - x).powi(2) + (v.2[1] - y).powi(2);
        self.vias().into_iter().filter(|v| (v.2[0] - x).abs() <= 6.0 && (v.2[1] - y).abs() <= 6.0).min_by(|a, b| far(a).total_cmp(&far(b))).map(|v| (v.0, v.1))
    }

    /// The centre's source line lit now, and how much: its tick pointed at
    /// on the map, or the line itself pointed at.
    pub(super) fn lit_source(&self, now: Instant) -> Option<(usize, f32)> {
        if let Some((&(selection, tick), level)) = self.via_lit.now(now) {
            if let Some((.., Some(number), true)) = self.vias().into_iter().find(|v| v.0 == selection && v.1 == tick) {
                return Some((number, level));
            }
        }
        self.source_lit.now(now).or_else(|| self.source_keyed.now(now)).map(|(n, level)| (*n, level))
    }

    /// Scrolls the notes so source `number`'s line is in view.
    pub(super) fn show_source(&mut self, number: usize) {
        if self.edit.is_some() || number == 0 {
            return;
        }
        let Some(notes) = &self.notes else { return };
        let Some(piece) = notes.sources.and_then(|first| notes.pieces.get(first + number - 1)) else { return };
        let (y, h) = (self.text_top() + piece.y, piece.shown.h);
        // Whole on the look's glass, below docked Properties / Home strip.
        let area = self.notes_glass_below_props();
        if y < area.y + 8.0 {
            self.scroll_notes(y - area.y - 8.0);
        } else if y + h > area.bottom() - 8.0 {
            self.scroll_notes(y + h - area.bottom() + 8.0);
        }
    }

    /// Where the selection's frame is: the hub's ring, or the card's plate.
    pub(super) fn selection_rect(&self) -> Option<Rect> {
        match self.selection {
            Selection::Center => Some(self.layout.hub.inset(-5.0)),
            Selection::Cell(group, index) => self.layout.group(group)?.station(index).map(|st| st.plate),
        }
    }

    /// The selection's frame while it glides (None once it's landed).
    pub(super) fn glide_rect(&self, now: Instant) -> Option<Rect> {
        if !self.hover_motion_on() {
            return None;
        }
        let (from, start) = self.glide?;
        let t = crate::motion::playing(start, now, crate::motion::GLIDE)?;
        let to = self.selection_rect()?;
        let [x, y, w, h] = crate::motion::between([from.x, from.y, from.w, from.h], [to.x, to.y, to.w, to.h], crate::motion::soft_out(t));
        Some(Rect::new(x, y, w, h))
    }

    /// Each frame: a selection that moved on the same page glides from
    /// where its frame was drawn last frame.
    pub(super) fn note_selection(&mut self, now: Instant) {
        let Some(rect) = self.selection_rect() else {
            self.drawn_selection = None;
            return;
        };
        if let Some((focus, selection, old)) = &self.drawn_selection {
            if *focus == self.focus && *selection != self.selection && self.hover_motion_on() && !self.zooming(now) {
                self.glide = Some((*old, now));
            }
        }
        if self.glide.is_some_and(|(_, start)| !crate::motion::pending(start, now, crate::motion::GLIDE)) {
            self.glide = None;
        }
        let drawn = self.glide_rect(now).unwrap_or(rect);
        self.drawn_selection = Some((self.focus.clone(), self.selection, drawn));
    }

    /// Whether the die has any buses (to breathe).
    pub(super) fn has_buses(&self) -> bool {
        self.layout.groups.iter().any(|g| g.branches.iter().any(|b| !b.paths.is_empty()))
    }
}
