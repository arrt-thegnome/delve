//! Living Garden on the map (10.12a): Early Growth drawn behind the map in
//! the Living Garden style (the Style row, Ctrl+Shift+S).
//!
//! Each frame the map and its controls are drawn first (`draw_main`); the
//! garden is then planned from what they drew (`garden_ground`: the
//! traces, every line, the cards, words, tabs and controls on the die) and
//! put in behind them. Each card carries what its page has grown
//! (`delve::growth`, read from the page as it is now), so a write shows on
//! the next frame. It keeps no Scene state (only a cache of the last
//! plan, reused while the ground is the same), adds no click targets and
//! asks for no frames: an idle map keeps its garden still. It waits while the
//! map zooms or swaps, and at a debrief page stop (the run's links lit).
//!
//! `copper_trial` (shot harness only, `delve shot --garden-copper`) draws
//! the Copper Herbarium trial on the same anchors instead, for that shot
//! alone: nothing is kept, and the live garden is unchanged.

use delve::growth::Growth;

use super::*;
use crate::garden::{self, Art, Card, Ground, Plan, Wired};
use crate::looks::Style;

#[cfg(test)]
#[path = "garden_tests.rs"]
mod tests;

/// How far in from the die's edge art may grow: inside the trail's frames.
const EDGE: f32 = 22.0;

#[cfg(any(test, feature = "shot-harness"))]
thread_local! {
    static COPPER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The Copper Herbarium trial on or off, for this thread's shots (never
/// kept, never in the settings).
#[cfg(any(test, feature = "shot-harness"))]
pub fn copper_trial(on: bool) {
    COPPER.with(|c| c.set(on));
}

fn art() -> Art {
    #[cfg(any(test, feature = "shot-harness"))]
    if COPPER.with(|c| c.get()) {
        return Art::Copper;
    }
    Art::Early
}

thread_local! {
    /// The last ground and art planned, and their plan: a plan is a pure
    /// function of them, so a frame on the same ground (hover, glide, idle)
    /// reuses it instead of planning again. A cache, not state: dropping
    /// it changes nothing drawn.
    static LAST: std::cell::RefCell<Option<(Ground, Art, Plan)>> = const { std::cell::RefCell::new(None) };
}

/// Whether `p` lies on the segment `a`-`b` (within 1.5 px).
fn near_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> bool {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let k = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - k * dx).hypot(p[1] - a[1] - k * dy) <= 1.5
}

/// The part of `q`'s box that shows: words cut at a pane's foot are drawn
/// whole and clipped, and the hidden lines cover nothing.
fn shown(q: &Quad) -> [f32; 4] {
    let [x, y, w, h] = q.rect;
    let Some([cx, cy, cw, ch]) = q.clip else { return q.rect };
    let (left, top) = (x.max(cx), y.max(cy));
    [left, top, ((x + w).min(cx + cw) - left).max(0.0), ((y + h).min(cy + ch) - top).max(0.0)]
}

/// The plan for `ground` and `art`, from the last one when they match.
fn planned(ground: Ground, art: Art) -> Plan {
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if let Some((g, a, plan)) = last.as_ref() {
            if *a == art && *g == ground {
                return plan.clone();
            }
        }
        let plan = garden::plan(&ground, art);
        *last = Some((ground, art, plan.clone()));
        plan
    })
}

/// The last plan, if it was made for this map and what its pages have
/// grown, wherever a nudge has the cards drawn now: the layout's own parts
/// of the ground (traces, cards) don't move with one.
fn resting(ground: &Ground, art: Art) -> Option<Plan> {
    LAST.with(|last| last.borrow().as_ref().filter(|(g, a, _)| *a == art && g.bounds == ground.bounds && g.traces == ground.traces && g.cards == ground.cards).map(|(_, _, plan)| plan.clone()))
}

impl Scene {
    /// What is on the die, from `drawn` (the map and its controls, as just
    /// drawn, physical px) and the layout: where art may go, the traces it
    /// grows from, every line, and every filled box (cards, badges, words,
    /// icons, tabs, controls). Outlines (frames, rings) and glows aren't
    /// boxes: the selection's ring sits round its card, which is one.
    pub(super) fn garden_ground(&self, drawn: &[Quad]) -> Ground {
        let s = self.scale;
        let die = self.layout.die;
        let logical = |r: [f32; 4]| Rect::new(r[0] / s, r[1] / s, r[2] / s, r[3] / s);
        let mut traces = Vec::new();
        // Anchor to the painted curve, never to an off-curve control point.
        let route = |points: &[[f32; 2]]| crate::looks::default::route_points(points, self.theme.shape.connectors);
        let mut blocks = vec![self.layout.hub];
        for g in &self.layout.groups {
            for b in &g.branches {
                traces.extend(b.paths.iter().map(|path| route(path)));
            }
            for st in &g.stations {
                traces.push(route(&[st.pin, st.port]));
                blocks.push(st.plate);
                blocks.push(st.mark);
            }
        }
        blocks.extend(self.layout.legend);
        blocks.extend(self.layout.preview);
        let mut lines: Vec<[[f32; 2]; 2]> = traces.iter().flat_map(|t| t.windows(2).map(|w| [w[0], w[1]])).collect();
        let on_trace = lines.len();
        for q in drawn.iter().filter(|q| q.camera == 0 && !q.ripple) {
            if let Some(seg) = q.segment {
                let r = logical(q.rect);
                let (from, to) = ([seg.from[0] / s, seg.from[1] / s], [seg.to[0] / s, seg.to[1] / s]);
                // A piece of a trace (a dash, a live agent's moving dash)
                // is already in `lines` as its trace: leaving it out keeps
                // the ground, and so the cached plan, still while it moves.
                let along = lines[..on_trace].iter().any(|[a, b]| near_segment(from, *a, *b) && near_segment(to, *a, *b));
                if r.overlaps(&die) && !along {
                    lines.push([from, to]);
                }
                continue;
            }
            let r = logical(shown(q));
            let outline = q.shape[1] > 0.0 || q.feather;
            // A single label can span most of a compact map. Only skip
            // background-sized fills, never text on account of its width.
            let background = q.picture.is_none() && r.w >= die.w * 0.5 && r.h >= die.h * 0.5;
            // The preview is a block already: leaving out the words in it
            // keeps the ground, and the plan, while the arrows change them.
            // (1 px over: its clips are rounded to whole pixels.)
            let previewed = self.layout.preview.is_some_and(|p| r.x >= p.x - 1.0 && r.y >= p.y - 1.0 && r.right() <= p.right() + 1.0 && r.bottom() <= p.bottom() + 1.0);
            let hidden = r.w <= 0.0 || r.h <= 0.0;
            if outline || hidden || !r.overlaps(&die) || background || previewed {
                continue;
            }
            blocks.push(r);
        }
        blocks.extend(self.buttons.iter().map(|(r, _)| *r).filter(|r| r.overlaps(&die)));
        Ground { bounds: die.inset(EDGE), traces, lines, blocks, cards: self.garden_cards() }
    }

    /// Each card on the die with what its page has grown now, the page
    /// you're on first. The "from agents" fold is a card but no page.
    fn garden_cards(&self) -> Vec<Card> {
        let card = |plate, wired, page: Option<&Thought>| {
            let g = page.map(Growth::of).unwrap_or_default();
            Card { plate, wired, seedling: g.seedling, roots: g.roots, leaves: g.leaves }
        };
        let mut out = vec![card(self.layout.hub, None, Some(self.thought()))];
        for g in &self.layout.groups {
            let list = self.list(g.group);
            out.extend(g.stations.iter().map(|st| {
                let page = list.get(st.index).and_then(|n| self.graph.get(&n.id));
                card(st.plate, Some(Wired { mark: st.mark, pin: st.pin, port: st.port }), page)
            }));
        }
        out
    }

    /// The garden for the map `drawn`, in Living Garden; None in any other
    /// style.
    pub(super) fn garden_plan(&self, drawn: &[Quad]) -> Option<Plan> {
        (self.settings.style == Style::LivingGarden).then(|| planned(self.garden_ground(drawn), art()))
    }

    /// The garden as it stands at `now`. While a side nudges, its cards are
    /// drawn up to 6 px from where they lie: the plan made at rest is kept
    /// (unless a page has grown since), and each plant goes with its card.
    pub(super) fn garden_now(&self, drawn: &[Quad], now: Instant) -> Option<Plan> {
        if self.settings.style != Style::LivingGarden {
            return None;
        }
        let stations = self.layout.groups.iter().flat_map(|g| g.stations.iter().map(move |st| (g.group, st)));
        // (In `garden_cards`' order: the page you're on first, always still.)
        let shifts: Vec<f32> = std::iter::once(0.0).chain(stations.map(|(group, st)| self.nudge_shift(group, st.facing, now))).collect();
        if shifts.iter().all(|s| *s == 0.0) {
            return self.garden_plan(drawn);
        }
        let ground = self.garden_ground(drawn);
        let mut plan = resting(&ground, art()).unwrap_or_else(|| planned(ground, art()));
        for p in &mut plan.plants {
            let shift = shifts[p.card];
            p.anchor[1] += shift;
            p.marks.iter_mut().flat_map(|m| &mut m.points).for_each(|at| at[1] += shift);
        }
        Some(plan)
    }

    /// Whether the garden shows now: not while the map zooms or swaps, nor
    /// at a debrief page stop (the run's links lit).
    pub(super) fn garden_shown(&self, now: Instant) -> bool {
        self.settings.style == Style::LivingGarden && self.zoom.is_none() && self.swap_fade(now).is_none() && self.swap_fade_in(now).is_none() && self.run_lit(now).is_none()
    }

    /// Puts the garden into `quads` at `at` (behind the map), planned from
    /// what was drawn after it.
    pub(super) fn garden_in(&self, quads: &mut Vec<Quad>, at: usize, now: Instant) {
        if !self.garden_shown(now) || at > quads.len() {
            return;
        }
        let Some(plan) = self.garden_now(&quads[at..], now) else { return };
        let drawn = plan.quads(&self.ctx());
        quads.splice(at..at, drawn);
    }
}
