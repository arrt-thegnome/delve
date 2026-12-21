//! A button on the bar shows what it will do, then a signal says it did
//! (the "C" half of the bar's decision).
//!
//! **Previews:** while the pointer rests on a button (after `PEEK_DELAY`,
//! so sweeping along the bar doesn't flicker the map), its effect shows
//! where it would happen: unlink's trace goes dashed like a blown fuse,
//! back lights the crumb (or card) you'd return to, up outlines the parent,
//! open lifts the selected card, label and for/against light the link's
//! trace, expand, ask and agent ring the centre in agent violet, archive
//! dims the centre a little, and notes, answer, settings, chat and write
//! light the notes' edge. It eases in over `PEEK_IN` and out over
//! `PEEK_OUT`, moves nothing, and never touches the map's own hover.
//!
//! **The pulse:** pressing a button (a click, or its key) sends a short
//! bright signal, in the agents' dash look, from the button up to the die's
//! bottom edge, then along it and up, at right angles like a bus, to the
//! thing the action changed (the selected card, the centre, or the notes'
//! edge). It's drawn under the cards and clipped to the die, takes
//! `PULSE` with a fast start and a soft landing, fades as it arrives, and
//! the target glows once (the arrival's came-from glow, fainter). An
//! action with no target, or one that zooms away (the zoom is its motion),
//! sends none: its cap's sink is the only sign. Nothing loops; with motion
//! off there's no pulse and a preview shows at once.

use super::*;
use crate::motion::{playing, smooth, soft_out};
use crate::looks::Trace;

/// The pointer rests this long on a button before its preview starts.
pub const PEEK_DELAY: Duration = Duration::from_millis(120);
/// The preview eases in over this…
pub const PEEK_IN: Duration = Duration::from_millis(120);
/// …and out over this.
pub const PEEK_OUT: Duration = Duration::from_millis(100);
/// The pulse's run, button to target.
pub const PULSE: Duration = Duration::from_millis(350);
/// The target's glow starts this far into the run (the soft landing has
/// all but arrived by then)…
const LAND_AT: f32 = 0.55;
/// …and fades over this.
pub const LAND: Duration = Duration::from_millis(300);
/// The dashes (the agents' pulses are 8 on, 52 off, 3 px).
const DASH: f32 = 8.0;
const DASH_GAP: f32 = 10.0;
const DASHES: usize = 3;
const DASH_W: f32 = 3.0;
/// Faint, by the user's ask (the ripple was turned down twice).
const PULSE_ALPHA: f32 = 0.75;
const LAND_ALPHA: f32 = 0.5;
const PEEK_ALPHA: f32 = 0.85;
/// How far above the die's bottom edge the pulse runs along it.
const LANE: f32 = 9.0;
/// How far beside the preview's plate the pulse climbs past it.
const SIDE_GAP: f32 = 10.0;

/// The whole of a pulse, run and glow.
pub fn pulse_length() -> Duration {
    PULSE.mul_f32(LAND_AT) + LAND
}

/// The preview's fade: one button at a time, waiting `PEEK_DELAY` before
/// it rises.
#[derive(Debug, Clone, Default)]
pub struct Peek {
    key: Option<String>,
    up: bool,
    from: f32,
    since: Option<Instant>,
}

impl Peek {
    /// The pointer rests on button `want` now (None: on none). A new
    /// button starts from nothing (the last one's preview cuts); with
    /// `motion` off it's there, or gone, at once.
    pub fn set(&mut self, want: Option<String>, now: Instant, motion: bool) {
        match want {
            Some(key) if self.up && self.key.as_ref() == Some(&key) => {}
            Some(key) => {
                self.from = if self.key.as_ref() == Some(&key) { self.level(now) } else { 0.0 };
                self.key = Some(key);
                self.up = true;
                self.since = Some(now);
            }
            None if self.up => {
                self.from = self.level(now);
                self.up = false;
                self.since = Some(now);
            }
            None => {}
        }
        if !motion {
            self.since = None;
            self.from = if self.up { 1.0 } else { 0.0 };
        }
        if !self.up && self.level(now) <= 0.0 {
            self.key = None;
        }
    }

    /// How shown, 0 to 1 (linear).
    pub fn level(&self, now: Instant) -> f32 {
        let target = if self.up { 1.0 } else { 0.0 };
        let Some(since) = self.since else { return target };
        let d = now.saturating_duration_since(since);
        if self.up {
            let d = d.saturating_sub(PEEK_DELAY).as_secs_f32() / PEEK_IN.as_secs_f32();
            (self.from + d).min(1.0)
        } else {
            (self.from - d.as_secs_f32() / PEEK_OUT.as_secs_f32()).max(0.0)
        }
    }

    /// The button shown and how much, eased, while it shows.
    pub fn now(&self, now: Instant) -> Option<(&str, f32)> {
        let level = self.level(now);
        (level > 0.0).then_some(())?;
        self.key.as_deref().map(|k| (k, smooth(level)))
    }

    /// The button the pointer rests on, as last set.
    pub fn wanted(&self) -> Option<&str> {
        self.key.as_deref().filter(|_| self.up)
    }

    /// True while it waits or fades (frames keep coming).
    pub fn busy(&self, now: Instant) -> bool {
        let level = self.level(now);
        self.since.is_some() && if self.up { level < 1.0 } else { level > 0.0 }
    }

    pub fn clear(&mut self) {
        *self = Peek::default();
    }

    /// Shots: shown in full.
    pub fn pretend(&mut self, key: &str) {
        *self = Peek { key: Some(key.to_string()), up: true, from: 1.0, since: None };
    }
}

/// Where a pulse lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    /// The selected card (or the centre, when it's selected).
    Selected,
    /// The centre.
    Hub,
    /// The notes' edge (what opens in their place).
    Panel,
    /// The side panel's notes place, where a pane opens (debrief,
    /// settings, Studio, chat). The notes' place too, outside page mode.
    Place,
}

/// The keys whose pane opens in the side panel's notes place (in page
/// mode not where the text is).
fn opens_in_place(key: &str) -> bool {
    matches!(
        key,
        "core.toggle_debrief" | "Ctrl+Shift+A" | "core.toggle_settings" | "Ctrl+," | "core.toggle_studio" | "Ctrl+Shift+D" | "core.toggle_chat" | "Ctrl+J"
    )
}

/// A press's signal: where its button was, when, and where it lands
/// (None: no signal; the cap's sink is the only sign).
#[derive(Debug, Clone)]
pub struct Pulse {
    pub start: Instant,
    pub button: Rect,
    pub aim: Option<Aim>,
}

/// What a preview shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Preview {
    /// A card's trace, dashed and about to break (unlink).
    Break(Selection),
    /// A card's trace lit (label, for/against).
    Trace(Selection),
    /// A card lifted, like the pointer's hover (open).
    Glow(Rect),
    /// An outline round a card, a crumb or a control (back, up).
    Outline(Rect),
    /// A faint agent-violet ring round the centre (expand, ask, agent).
    Ring,
    /// The centre dimmed a little (archive).
    HubDim,
    /// The notes' edge lit (notes, answer, settings, chat, write). (Not
    /// in page mode, whose PAGE line shows no previews.)
    Panel,
}

/// Points `a` to `b` of the way along a polyline (by length).
fn sub_path(route: &[[f32; 2]], a: f32, b: f32) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    let mut walked = 0.0;
    for pair in route.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        let len = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        if len <= 0.0 {
            continue;
        }
        let (s0, s1) = (walked, walked + len);
        let (lo, hi) = (a.max(s0), b.min(s1));
        if lo < hi {
            let at = |d: f32| [p[0] + (q[0] - p[0]) * (d - s0) / len, p[1] + (q[1] - p[1]) * (d - s0) / len];
            if out.is_empty() {
                out.push(at(lo));
            }
            out.push(at(hi));
        }
        walked = s1;
    }
    out
}

fn length(route: &[[f32; 2]]) -> f32 {
    route.windows(2).map(|p| ((p[1][0] - p[0][0]).powi(2) + (p[1][1] - p[0][1]).powi(2)).sqrt()).sum()
}

/// The parts of an axis-aligned polyline inside `r`.
fn clip(points: &[[f32; 2]], r: Rect) -> Vec<[[f32; 2]; 2]> {
    let mut out = Vec::new();
    for pair in points.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        let (x0, x1) = (p[0].min(q[0]).max(r.x), p[0].max(q[0]).min(r.right()));
        let (y0, y1) = (p[1].min(q[1]).max(r.y), p[1].max(q[1]).min(r.bottom()));
        if x0 > x1 || y0 > y1 || (x0 == x1 && y0 == y1) {
            continue;
        }
        // Keep the direction it runs in.
        let a = [if p[0] <= q[0] { x0 } else { x1 }, if p[1] <= q[1] { y0 } else { y1 }];
        let b = [if p[0] <= q[0] { x1 } else { x0 }, if p[1] <= q[1] { y1 } else { y0 }];
        out.push([a, b]);
    }
    out
}

fn faded(mut quads: Vec<Quad>, k: f32) -> Vec<Quad> {
    for q in &mut quads {
        q.tint[3] *= k;
    }
    quads
}

impl Scene {
    /// Resolves a bottom-bar cap label (or action ID) to its action ID when bound to one.
    fn resolve_preview_target(&self, key: &str) -> String {
        if key.starts_with("core.") || key.starts_with("plugin.") || key.starts_with("workflow.") {
            return key.to_string();
        }
        if let Some(placed) = self.caps.iter().find(|c| c.id.bar == caps::Bar::Bottom && c.id.label == key) {
            if let Some(action) = &placed.action {
                return action.clone();
            }
        }
        if let Some(b) = self.bar_groups().iter().flat_map(|g| g.buttons()).find(|b| b.keys.iter().any(|k| k == key)) {
            if let Some(action) = &b.action {
                return action.clone();
            }
        }
        key.to_string()
    }

    /// The pointer is on bar button `on` now: its preview waits, then
    /// shows (only a lit button with something to show).
    pub(super) fn peek_point(&mut self, on: Option<&caps::CapId>, now: Instant) {
        let want = on
            .filter(|id| id.bar == caps::Bar::Bottom && !self.button_dim(&id.label))
            .map(|id| id.label.clone())
            .filter(|label| self.preview_of(label).is_some());
        let live = self.hover_motion_on();
        self.peek.set(want, now, live);
    }

    /// After a key that wasn't a bar press: the button under a resting
    /// pointer may have turned dim or lit, so its preview follows.
    pub fn repeek(&mut self, now: Instant) {
        let on = self.cap_pointer.clone();
        self.peek_point(on.as_ref(), now);
    }

    /// True when the bar's button for `target` (action ID or key label) is dim now (or isn't there).
    fn button_dim(&self, target: &str) -> bool {
        !self
            .bar_groups()
            .iter()
            .flat_map(|g| g.buttons().cloned().collect::<Vec<_>>())
            .any(|b| !b.dim && (b.action.as_deref() == Some(target) || b.keys.iter().any(|k| k == target)))
    }

    /// What resting on the map's button for `target` (action ID or active key label) previews now.
    pub(crate) fn preview_of(&self, target: &str) -> Option<Preview> {
        if self.mode_hints().is_some() || self.zoom.is_some() {
            return None;
        }
        let resolved = self.resolve_preview_target(target);
        let sel = self.selection;
        let cell = |sel: Selection| match sel {
            Selection::Cell(g, i) => self.layout.group(g).and_then(|g| g.station(i)).copied(),
            Selection::Center => None,
        };
        let plate_of = |id: &str| self.layout.groups.iter().find_map(|g| g.stations.iter().find(|st| self.list(g.group).get(st.index).is_some_and(|n| n.id == id)).map(|st| st.plate));
        let crumb_of = |at: usize| self.crumbs.iter().find(|(a, _)| *a == at).map(|(_, r)| *r);
        let linked = |sel: Selection| matches!(sel, Selection::Cell(g, _) if g != Group::Siblings) && cell(sel).is_some();
        match resolved.as_str() {
            "core.delete" | "Del" if sel == Selection::Center => Some(Preview::HubDim),
            "core.delete" | "Del" | "core.label" | "Ctrl+L" if !linked(sel) => None,
            "core.delete" | "Del" => Some(Preview::Break(sel)),
            "core.label" | "Ctrl+L" => Some(Preview::Trace(sel)),
            "core.stance" | "Ctrl+;" => matches!(sel, Selection::Cell(Group::Children, _)).then_some(Preview::Trace(sel)).filter(|_| cell(sel).is_some()),
            "Enter" => cell(sel).map(|st| Preview::Glow(st.plate)),
            "core.back" | "Backspace" => {
                let back = self.history.iter().rev().find(|id| **id != self.focus && self.graph.get(id).is_some())?;
                let at = self.path.iter().position(|id| id == back);
                at.and_then(crumb_of).or_else(|| plate_of(back)).or_else(|| self.button_rect(&Button::Out)).map(Preview::Outline)
            }
            "core.level_up" | "-" => {
                let d = self.depth().filter(|d| *d > 0)?;
                let parent = self.path.get(d - 1)?;
                plate_of(parent).or_else(|| crumb_of(d - 1)).or_else(|| self.button_rect(&Button::Up)).map(Preview::Outline)
            }
            "core.expand" | "Ctrl+Shift+E" | "core.ask" | "?" | "core.agent" | "/" => Some(Preview::Ring),
            "core.notes" | "Tab" | "core.toggle_debrief" | "Ctrl+Shift+A" | "core.toggle_settings" | "Ctrl+," | "core.toggle_studio" | "Ctrl+Shift+D" | "core.toggle_chat" | "Ctrl+J" | "core.write" | "Ctrl+E" => Some(Preview::Panel),
            _ => None,
        }
    }

    fn button_rect(&self, b: &Button) -> Option<Rect> {
        self.buttons.iter().find(|(_, x)| x == b).map(|(r, _)| *r)
    }

    /// The bar's button (drawn last frame, lit) that this key presses: its action ID (or key label) and rect.
    pub fn bar_press_of(&self, key: &winit::keyboard::Key, ctrl: bool, shift: bool, alt: bool) -> Option<(String, Rect)> {
        if self.studio_controls_active() || self.studio_is_recording() {
            return None;
        }
        self.caps
            .iter()
            .find(|c| c.id.bar == caps::Bar::Bottom && !c.dim && c.chord.as_ref().is_some_and(|ch| ch.is(key, ctrl, shift, alt)))
            .map(|c| (c.action.clone().unwrap_or_else(|| c.id.label.clone()), c.rect))
    }

    /// The bar's button (drawn last frame, lit) for a named `action_id` (including unbound buttons).
    pub fn bar_press_of_action(&self, action_id: &str) -> Option<(String, Rect)> {
        if self.studio_controls_active() || self.studio_is_recording() {
            return None;
        }
        self.caps
            .iter()
            .find(|c| c.id.bar == caps::Bar::Bottom && !c.dim && c.action.as_deref() == Some(action_id))
            .map(|c| (action_id.to_string(), c.rect))
    }

    /// A bar button was pressed (`map`: one of the map's groups) and its
    /// action/key has run: its signal starts, aimed at what it changed. One at a
    /// time; none with motion off.
    pub fn start_pulse(&mut self, target: &str, button: Rect, map: bool, now: Instant) {
        if !self.signals_traces_on() {
            self.pulse = None;
            return;
        }
        let is_panel = matches!(
            target,
            "core.notes"
                | "Tab"
                | "core.toggle_debrief"
                | "Ctrl+Shift+A"
                | "core.toggle_settings"
                | "Ctrl+,"
                | "core.toggle_studio"
                | "Ctrl+Shift+D"
                | "core.toggle_chat"
                | "Ctrl+J"
                | "core.write"
                | "Ctrl+E"
        );
        let aim = if !map || self.zooming(now) || self.mode_hints().is_some_and(|_| !is_panel) {
            None
        } else {
            match target {
                "core.label" | "Ctrl+L" | "core.stance" | "Ctrl+;" | "core.hold" | "Ctrl+C" | "core.accept" | "Ctrl+Enter" => Some(Aim::Selected),
                "core.delete" | "Del" | "core.question" | "Ctrl+/" | "core.put_back" | "Ctrl+Backspace" | "core.drop_held" | "Ctrl+V" | "Esc" => Some(Aim::Hub),
                key if opens_in_place(key) => Some(Aim::Place),
                _ if is_panel => Some(Aim::Panel),
                _ => None,
            }
        };
        self.peek.clear();
        self.pulse = Some(Pulse { start: now, button, aim });
    }

    /// True when the bar shows the map's groups (not a mode's).
    pub fn bar_is_map(&self) -> bool {
        // (Page mode's list keys are the map's: its banks stay.)
        self.mode_hints().is_none_or(|(tag, _)| tag == "PAGE")
    }

    /// Where the pulse lands now: the target's rect.
    fn aim_rect(&self, aim: Aim) -> Rect {
        match aim {
            Aim::Panel => self.text_area(),
            Aim::Place => self.layout.notes,
            Aim::Hub => self.layout.hub,
            Aim::Selected => match self.selection {
                Selection::Cell(g, i) => self.layout.group(g).and_then(|g| g.station(i)).map(|st| st.plate).unwrap_or(self.layout.hub),
                Selection::Center => self.layout.hub,
            },
        }
    }

    /// The die's room for the map (the machine panel is under it).
    pub(super) fn map_room(&self) -> Rect {
        self.layout.die
    }

    /// The pulse's route, from the button's top to the target's edge: up to
    /// the die's bottom edge, along it, then up (or, to the notes beside a
    /// wide die, along to its right edge and up beside it).
    pub(super) fn pulse_route(&self, p: &Pulse) -> Option<Vec<[f32; 2]>> {
        let aim = p.aim?;
        let b = p.button;
        let bx = b.x + b.w / 2.0;
        let room = self.map_room();
        let lane = room.bottom() - LANE;
        let target = self.aim_rect(aim);
        Some(match aim {
            // The notes are in the page window: no route across the map to
            // the main window's edge; the glow lands on them there.
            Aim::Panel | Aim::Place if self.layout.pane_out => return None,
            Aim::Panel | Aim::Place if self.layout.side.is_none() => vec![[bx, b.y], [bx, self.layout.board.y]],
            // A key under the side panel: straight up out of the panel,
            // toward the notes above it.
            Aim::Panel | Aim::Place if bx >= room.right() => vec![[bx, b.y], [bx, self.layout.panel.y]],
            Aim::Panel | Aim::Place => {
                let x = room.right() - 6.0;
                let y = target.y + target.h / 2.0;
                vec![[bx, b.y], [bx, lane], [x, lane], [x, y], [room.right(), y]]
            }
            // Round the plate only when it's drawn (not with the centre
            // selected, when there's just the hint line).
            _ => route_past(&[[bx, b.y], [bx, lane]], lane, target, self.layout.preview.filter(|_| self.preview_page().is_some())),
        })
    }
}

/// The route's climb from the lane to `target`'s bottom edge, after
/// `start` (the button up to the lane). The preview's plate under the
/// selected cell would hide the last climb, so the route goes up beside it
/// instead, then across in the gap between it and the cell (Nov 27 2026,
/// after looking at the shots).
fn route_past(start: &[[f32; 2]], lane: f32, target: Rect, preview: Option<Rect>) -> Vec<[f32; 2]> {
    let tx = target.x + target.w / 2.0;
    let mut route = start.to_vec();
    let under = preview.filter(|pr| tx > pr.x - 1.0 && tx < pr.right() + 1.0 && pr.y >= target.bottom() && pr.y < lane);
    match under {
        Some(pr) => {
            let side = if tx - pr.x <= pr.right() - tx { pr.x - SIDE_GAP } else { pr.right() + SIDE_GAP };
            // Just above the plate: the layout keeps 28 px clear there
            // (a row of cards may sit between the cell and the plate).
            let gap = pr.y - ((pr.y - target.bottom()) / 2.0).min(14.0);
            route.extend([[side, lane], [side, gap], [tx, gap], [tx, target.bottom()]]);
        }
        None => route.extend([[tx, lane], [tx, target.bottom()]]),
    }
    route
}

impl Scene {
    /// The pulse's dashes now, as pieces of the route with their strength.
    fn pulse_dashes(&self, now: Instant) -> Vec<(Vec<[f32; 2]>, f32)> {
        let Some(p) = self.pulse.as_ref().filter(|_| self.signals_traces_on()) else { return Vec::new() };
        let Some(t) = playing(p.start, now, PULSE) else { return Vec::new() };
        let Some(route) = self.pulse_route(p) else { return Vec::new() };
        let total = length(&route);
        let head = soft_out(t) * total;
        // It fades as it lands.
        let fade = 1.0 - smooth((t - 0.45) / 0.55);
        (0..DASHES)
            .filter_map(|i| {
                let end = head - i as f32 * (DASH + DASH_GAP);
                let start = (end - DASH).max(0.0);
                (end > 0.0).then(|| (sub_path(&route, start, end), PULSE_ALPHA * fade * (1.0 - i as f32 / DASHES as f32)))
            })
            .collect()
    }

    /// The pulse inside `region` (the map's room, or the bar's own), under
    /// whatever is drawn after it.
    pub(super) fn pulse_quads(&self, region: Rect) -> Vec<Quad> {
        let (look, c) = (self.look(), self.ctx());
        // The focus amber: the white bus signal vanishes on the light die.
        let colour = self.theme.focus;
        let mut quads = Vec::new();
        for (piece, alpha) in self.pulse_dashes(self.frame_now) {
            for [a, b] in clip(&piece, region) {
                quads.extend(faded(look.bus(&c, &[a, b], DASH_W, colour), alpha));
            }
        }
        quads
    }

    /// Over the map and the panels: the target's one glow as the pulse
    /// lands, and the button's preview.
    pub(super) fn signal_quads(&self) -> Vec<Quad> {
        let mut quads = Vec::new();
        if self.zoom.is_some() {
            return quads;
        }
        let t = &self.theme;
        let s = self.scale;
        let now = self.frame_now;
        let (look, c) = (self.look(), self.ctx());
        let edge = |r: Rect, width: f32, colour: Rgb, alpha: f32| look.edge(&c, r, 0.01, width, colour, alpha);
        if let Some((p, aim)) = self.pulse.as_ref().filter(|_| self.signals_traces_on()).and_then(|p| p.aim.map(|a| (p, a))) {
            if let Some(q) = playing(p.start + PULSE.mul_f32(LAND_AT), now, LAND) {
                let a = LAND_ALPHA * (1.0 - smooth(q));
                let r = self.aim_rect(aim);
                let r = if matches!(aim, Aim::Panel | Aim::Place) { r.inset(1.0) } else { r };
                // In the window the target is in (the notes may be in the
                // page window).
                if self.here(r) {
                    quads.extend(edge(r.inset(-3.0), 2.0, t.focus, a));
                    quads.extend(edge(r.inset(-7.0), 1.0, t.focus, 0.4 * a));
                }
            }
        }
        let Some((key, k)) = self.peek.now(now) else { return quads };
        // The page window shows only a preview on the notes.
        if self.drawing_page() && self.preview_of(key) != Some(Preview::Panel) {
            return quads;
        }
        // Checked again each frame: the selection may have moved under a
        // resting pointer, and a dim button previews nothing.
        if self.button_dim(key) {
            return quads;
        }
        let Some(preview) = self.preview_of(key) else { return quads };
        let k = k * PEEK_ALPHA;
        let lift = |m: Rgb, k: f32| crate::motion::breathe(m, t.ink_bright, k * crate::motion::lift_top(m, t.ink_bright, crate::motion::HOVER_RATIO));
        let station = |sel: Selection| match sel {
            Selection::Cell(g, i) => self.layout.group(g).and_then(|g| g.station(i)).copied().map(|st| (g, st)),
            Selection::Center => None,
        };
        match preview {
            Preview::Break(sel) => {
                if let Some((g, st)) = station(sel) {
                    // The trace as it is goes under die colour; a blown fuse shows over it.
                    quads.extend(faded(look.bus(&c, &[st.port, st.pin], 7.0, t.die), k));
                    let metal = draw::group_metal(t, g);
                    quads.extend(faded(look.trace(&c, st.port, st.pin, Trace::False, metal), k));
                }
            }
            Preview::Trace(sel) => {
                if let Some((g, st)) = station(sel) {
                    let colour = lift(draw::group_metal(t, g), 1.0);
                    quads.extend(faded(look.halo(&c, &[st.port, st.pin], 3.0, colour, 1.0), k));
                    quads.extend(faded(look.bus(&c, &[st.port, st.pin], 4.0, colour), k));
                }
            }
            Preview::Glow(r) => quads.extend(edge(r, 3.0, lift(t.cell_edge, 1.0), k)),
            Preview::Outline(r) => quads.extend(edge(r.inset(-3.0), 2.0, t.focus, k)),
            Preview::Ring => quads.extend(edge(self.layout.hub.inset(-6.0), 2.0, t.agent, 0.6 * k)),
            Preview::HubDim => {
                let r = self.layout.hub;
                quads.push(Quad::solid((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round(), t.die, 0.3 * k));
            }
            Preview::Panel if self.here(self.text_area()) => quads.extend(edge(self.text_area().inset(1.0), 2.0, t.focus, k)),
            Preview::Panel => {}
        }
        quads
    }

    /// Each frame: a pulse whose glow has ended goes.
    pub(super) fn note_pulse(&mut self, now: Instant) {
        if self.pulse.as_ref().is_some_and(|p| !crate::motion::pending(p.start, now, pulse_length())) {
            self.pulse = None;
        }
    }

    /// True while a bar button's hover preview waits or fades.
    pub(super) fn peek_busy(&self, now: Instant) -> bool {
        self.peek.busy(now)
    }

    /// True while a bar button's signal pulse runs or glows.
    pub(super) fn pulse_busy(&self, now: Instant) -> bool {
        self.pulse.as_ref().is_some_and(|p| crate::motion::pending(p.start, now, pulse_length()))
    }

    /// Where the pulse running now lands (tests): None, no pulse; Some(None),
    /// no signal (the cap's sink is the only sign).
    #[cfg(test)]
    pub fn pulse_aim(&self) -> Option<Option<Aim>> {
        self.pulse.as_ref().map(|p| p.aim)
    }

    /// Shots: the pointer's button (`--pointer cap:LABEL`) previewing in full.
    pub fn shot_peek(&mut self) -> Result<(), String> {
        let key = self.cap_pointer.as_ref().map(|c| c.label.clone()).ok_or("--motion peek needs --pointer cap:LABEL")?;
        // Back needs somewhere to go: as if you came down from the parent
        // (in memory; a shot can't take --from with --motion). Always the
        // parent: the shot's own go from Home left Home in the history, and
        // a small window doesn't draw Home to outline.
        if key == "Backspace" {
            if let Some(parent) = self.depth().filter(|d| *d > 0).and_then(|d| self.path.get(d - 1)).cloned() {
                self.history = vec![parent];
            }
        }
        if self.preview_of(&key).is_none() {
            return Err(format!("--motion peek: {key} previews nothing here"));
        }
        self.peek.pretend(&key);
        Ok(())
    }

    /// Shots: the pointer's button pressed `ago`: its pulse (nothing runs).
    pub fn shot_press(&mut self, ago: Instant) -> Result<(), String> {
        let c = self.cap_pointer.as_ref().and_then(|id| self.caps.iter().find(|c| &c.id == id)).cloned().ok_or("--motion press needs --pointer cap:LABEL")?;
        let map = self.bar_is_map();
        self.start_pulse(&c.id.label, c.rect, map, ago);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::caps::{test_scene, Bar};
    use delve_render::shared_gpu::test_gpu as gpu;

    /// The preview waits out the delay, eases in, and eases out once the
    /// pointer leaves; at rest it takes no frames.
    #[test]
    fn a_preview_waits_then_shows_then_goes() {
        let t0 = Instant::now();
        let mut p = Peek::default();
        p.set(Some("Del".into()), t0, true);
        assert!(p.busy(t0));
        assert_eq!(p.now(t0 + PEEK_DELAY - Duration::from_millis(10)), None, "not yet: sweeping along the bar shows nothing");
        let mid = p.now(t0 + PEEK_DELAY + PEEK_IN / 2).map(|(_, k)| k).unwrap();
        assert!((0.2..0.8).contains(&mid), "{mid}");
        let up = t0 + PEEK_DELAY + PEEK_IN;
        assert_eq!(p.now(up), Some(("Del", 1.0)));
        assert!(!p.busy(up), "shown and still: no frames");
        p.set(None, up, true);
        assert!(p.busy(up));
        assert!(p.now(up + PEEK_OUT / 2).is_some());
        assert_eq!(p.now(up + PEEK_OUT), None);
        assert!(!p.busy(up + PEEK_OUT));
        // Motion off: at once, no wait.
        let mut p = Peek::default();
        p.set(Some("Del".into()), t0, false);
        assert_eq!(p.now(t0), Some(("Del", 1.0)));
        assert!(!p.busy(t0));
        p.set(None, t0, false);
        assert_eq!(p.now(t0), None);
    }

    /// A back-peek shot is back to the parent, whatever is in the history
    /// (a shot's own go from Home leaves Home there, which a small window
    /// doesn't draw).
    #[test]
    fn a_back_peek_shot_goes_back_to_the_parent_whatever_the_history() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("peek-back", 2560.0, 1400.0);
        scene.set_deck_expanded(true);
        let now = Instant::now() + Duration::from_secs(1);
        scene.frame(&gpu, now);
        let (x, y) = scene.cap_centre(Bar::Bottom, "Backspace").unwrap();
        scene.point_at(x, y);
        scene.history = vec!["jump".into()];
        scene.shot_peek().unwrap();
        assert_eq!(scene.history, ["topic"]);
        drop(dir);
    }

    /// Pointing at a button previews its own effect; a dim one previews
    /// nothing; leaving takes it away.
    #[test]
    fn pointing_at_a_button_previews_it() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("peek", 2560.0, 1400.0);
        scene.set_deck_expanded(true);
        scene.ambient = true;
        scene.motion = true;
        scene.settings.idle_pulse = false;
        let child = Selection::Cell(Group::Children, 0);
        scene.selection = child;
        // (After the test scene's zoom has landed.)
        let now = Instant::now() + Duration::from_secs(1);
        scene.frame(&gpu, now);
        let (x, y) = scene.cap_centre(Bar::Bottom, "Del").unwrap();
        scene.point_at(x, y);
        assert_eq!(scene.peek.wanted(), Some("Del"));
        assert_eq!(scene.preview_of("Del"), Some(Preview::Break(child)));
        // The map's own hover is untouched.
        assert_eq!(scene.hover, None);
        // Ctrl+/ on a card is dim: no preview.
        let (x, y) = scene.cap_centre(Bar::Bottom, "Ctrl+/").unwrap();
        scene.point_at(x, y);
        assert_eq!(scene.peek.wanted(), None);
        // Each button's own effect.
        assert_eq!(scene.preview_of("Ctrl+L"), Some(Preview::Trace(child)));
        assert!(matches!(scene.preview_of("Enter"), Some(Preview::Glow(_))));
        assert_eq!(scene.preview_of("?"), Some(Preview::Ring));
        assert_eq!(scene.preview_of("Tab"), Some(Preview::Panel));
        assert_eq!(scene.preview_of("Ctrl+N"), None, "add has no target on the map");
        // Back lights the crumb (Topic, on the trail) it would return to.
        let crumb = scene.crumbs.iter().find(|(at, _)| scene.path[*at] == "topic").map(|(_, r)| *r).expect("Topic's crumb");
        assert_eq!(scene.preview_of("Backspace"), Some(Preview::Outline(crumb)));
        scene.selection = Selection::Center;
        assert_eq!(scene.preview_of("Del"), Some(Preview::HubDim));
        // Away from the bar: it goes.
        scene.point_at(5.0, 5.0);
        assert_eq!(scene.peek.wanted(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Page mode: the keys whose pane opens in the side panel (chat,
    /// settings, Studio, debrief) send their pulse to the side panel's
    /// notes place; Tab and Ctrl+E to the text in the middle column.
    #[test]
    fn in_page_mode_a_panes_key_aims_at_the_side_panel() {
        let (mut scene, _dir) = test_scene("page-aim", 2560.0, 1400.0);
        scene.ambient = true;
        scene.motion = true;
        scene.focused = true;
        assert!(scene.open_page_mode(), "{:?}", scene.said_text());
        let (_, text) = scene.page_columns().expect("page mode's columns");
        let place = scene.layout.notes;
        assert!(!overlaps(text, place), "two places: {text:?}, {place:?}");
        let now = Instant::now() + std::time::Duration::from_secs(5);
        let button = Rect::new(1200.0, 1360.0, 60.0, 30.0);
        for (key, want) in [("Ctrl+J", place), ("Ctrl+,", place), ("Ctrl+Shift+D", place), ("Ctrl+Shift+A", place), ("Tab", text), ("Ctrl+E", text)] {
            scene.start_pulse(key, button, true, now);
            let aim = scene.pulse.as_ref().and_then(|p| p.aim).unwrap_or_else(|| panic!("{key} pulses"));
            let r = scene.aim_rect(aim);
            assert!(overlaps(r, want), "{key} aims at {r:?}, not {want:?}");
        }
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
    }

    /// The pointer rests on Del while the selection moves to a centre that
    /// can't be archived: unlink's preview goes and archive's never shows.
    #[test]
    fn a_button_turned_dim_under_the_pointer_previews_nothing() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = test_scene("peek-dim", 2560.0, 1400.0);
        scene.set_deck_expanded(true);
        scene.ambient = true;
        scene.motion = true;
        scene.settings.idle_pulse = false;
        let now = Instant::now() + Duration::from_secs(1);
        // The Library: not a thought file, so its centre can't be archived.
        scene.go("library", now, true);
        let child = Selection::Cell(Group::Children, 0);
        scene.selection = child;
        let now = now + Duration::from_secs(1);
        scene.frame(&gpu, now);
        let (x, y) = scene.cap_centre(Bar::Bottom, "Del").unwrap();
        scene.point_at(x, y);
        assert_eq!(scene.peek.wanted(), Some("Del"));
        // The arrows take the selection to the centre (no bar press).
        scene.selection = Selection::Center;
        assert!(scene.button_dim("Del"), "archive is dim at the Library");
        assert_eq!(scene.preview_of("Del"), Some(Preview::HubDim), "what it would show if lit");
        // Even fully shown, a dim button draws nothing.
        scene.peek.pretend("Del");
        scene.frame_now = now;
        assert!(scene.signal_quads().is_empty());
        // And the next key takes it away.
        scene.repeek(now);
        assert_eq!(scene.peek.wanted(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A press starts one pulse whose route runs up from the button and
    /// ends at the target's edge; frames come while it runs, none after.
    #[test]
    fn a_press_sends_one_pulse_to_its_target() {
        let Some(gpu) = gpu() else { return };
        for (w, h) in [(2560.0, 1400.0), (1100.0, 900.0)] {
            let (mut scene, dir) = test_scene("pulse", w, h);
            scene.set_deck_expanded(true);
            scene.ambient = true;
            scene.motion = true;
            scene.focused = true;
            scene.settings.idle_pulse = false;
            scene.arrived = None;
            let child = Selection::Cell(Group::Children, 0);
            scene.selection = child;
            // (Once the selection's glide to the child has played.)
            scene.frame(&gpu, Instant::now() + Duration::from_secs(4));
            let now = Instant::now() + Duration::from_secs(5);
            scene.frame(&gpu, now);
            assert_eq!(scene.next_frame(now), None, "{w}: at rest, no frames");
            let (key, rect) = scene.caps.iter().find(|c| c.id.label == "Ctrl+L").map(|c| (c.id.label.clone(), c.rect)).unwrap();
            scene.start_pulse(&key, rect, true, now);
            let p = scene.pulse.clone().expect("a pulse");
            assert_eq!(p.aim, Some(Aim::Selected));
            let route = scene.pulse_route(&p).unwrap();
            let plate = scene.layout.group(Group::Children).and_then(|g| g.station(0)).unwrap().plate;
            assert_eq!(route[0], [rect.x + rect.w / 2.0, rect.y], "{w}: from the button's top");
            assert_eq!(*route.last().unwrap(), [plate.x + plate.w / 2.0, plate.bottom()], "{w}: to the card's edge");
            // Right angles only, like a bus.
            for pair in route.windows(2) {
                assert!(pair[0][0] == pair[1][0] || pair[0][1] == pair[1][1], "{w}: {pair:?}");
            }
            assert!(scene.next_frame(now + PULSE / 2).is_some(), "{w}: frames while it runs");
            scene.frame(&gpu, now + PULSE / 2);
            assert!(!scene.pulse_dashes(now + PULSE / 2).is_empty());
            // A second press replaces it: one at a time.
            scene.start_pulse("Esc", rect, true, now + PULSE / 2);
            assert_eq!(scene.pulse.as_ref().map(|p| p.aim), Some(Some(Aim::Hub)));
            let over = now + PULSE / 2 + pulse_length();
            scene.frame(&gpu, over);
            assert!(scene.pulse.is_none());
            assert_eq!(scene.next_frame(over), None, "{w}: none after");
            // To the notes: a panel's edge.
            scene.start_pulse("Tab", rect, true, over);
            let p = scene.pulse.clone().unwrap();
            let end = *scene.pulse_route(&p).unwrap().last().unwrap();
            let notes = scene.layout.notes;
            assert!((end[0] - notes.x).abs() < 0.5 || (end[1] - notes.bottom()).abs() < 0.5, "{w}: at the notes' edge: {end:?} {notes:?}");
            // An action that zooms sends no signal.
            scene.go("kid", over, true);
            scene.start_pulse("Enter", rect, true, over);
            assert_eq!(scene.pulse.as_ref().map(|p| p.aim), Some(None));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// With motion off there's no pulse, and a preview just shows. On a
    /// fake clock (an hour from the real one, so nothing reads the real
    /// one unseen): a loaded machine can't make it late.
    #[test]
    fn motion_off_no_pulse() {
        let Some(gpu) = gpu() else { return };
        let now = Instant::now() + Duration::from_secs(3600);
        crate::clock::fake(now);
        let (mut scene, dir) = test_scene("still", 2560.0, 1400.0);
        scene.set_deck_expanded(true);
        scene.motion = false;
        scene.selection = Selection::Cell(Group::Children, 0);
        scene.frame(&gpu, now);
        let rect = scene.caps.iter().find(|c| c.id.label == "Ctrl+L").map(|c| c.rect).unwrap();
        scene.start_pulse("Ctrl+L", rect, true, now);
        assert!(scene.pulse.is_none());
        let (x, y) = scene.cap_centre(Bar::Bottom, "Del").unwrap();
        scene.point_at(x, y);
        assert_eq!(scene.peek.now(now).map(|(_, k)| k), Some(1.0), "shown at once");
        assert_eq!(scene.next_frame(now), None);
        // Much later (a slow machine): still shown, still no frames.
        let later = now + Duration::from_secs(30);
        crate::clock::fake(later);
        scene.point_at(x, y);
        assert_eq!(scene.peek.now(later).map(|(_, k)| k), Some(1.0));
        assert_eq!(scene.next_frame(later), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_pulse_climbs_beside_the_preview_not_under_it() {
        // No piece of a route passes through the preview's plate.
        let crosses = |route: &[[f32; 2]], pr: Rect| {
            route.windows(2).any(|w| {
                let ([ax, ay], [bx, by]) = (w[0], w[1]);
                let (x0, x1, y0, y1) = (ax.min(bx), ax.max(bx), ay.min(by), ay.max(by));
                x1 > pr.x && x0 < pr.right() && y1 > pr.y && y0 < pr.bottom()
            })
        };
        let pr = Rect::new(400.0, 500.0, 600.0, 300.0);
        let target = Rect::new(500.0, 350.0, 100.0, 120.0);
        let route = route_past(&[[200.0, 1000.0], [200.0, 950.0]], 950.0, target, Some(pr));
        assert!(!crosses(&route, pr), "{route:?}");
        assert_eq!(*route.last().unwrap(), [550.0, 470.0], "ends at the cell's bottom edge");
        // No plate in the way: the plain route.
        let plain = route_past(&[[200.0, 1000.0], [200.0, 950.0]], 950.0, target, None);
        assert_eq!(plain.len(), 4);
        // Real layouts, with rows of cards under the selected one (split
        // children with a no-stance row, several plain rows): the run beside
        // the plate and the crossing miss every card and the plate.
        let mut stanced = crate::plex::Counts { parents: 1, jumps: 2, children: 6, siblings: 4, ..Default::default() };
        stanced.for_ = 2;
        stanced.against = 2;
        let many = crate::plex::Counts { parents: 1, jumps: 2, children: 14, siblings: 3, ..Default::default() };
        let mut checked = 0;
        for (w, h) in [(2560.0, 1400.0), (1920.0, 1080.0), (2560.0, 1600.0)] {
            for c in [stanced, many] {
                let l = crate::plex::layout(w, h, c, 400.0, [0; 4], 220.0, false);
                let Some(pr) = l.preview else { continue };
                let lane = pr.bottom() + 20.0;
                let Some(kids) = l.group(Group::Children) else { continue };
                for s in &kids.stations {
                    let target = s.area();
                    let tx = target.x + target.w / 2.0;
                    let route = route_past(&[[tx, lane + 30.0], [tx, lane]], lane, target, Some(pr));
                    assert!(!crosses(&route, pr), "{w}x{h} {c:?} kid {}: {route:?}", s.index);
                    // Everything but the last climb into the card.
                    let early = &route[..route.len() - 1];
                    for g in &l.groups {
                        for o in &g.stations {
                            if g.group == Group::Children && o.index == s.index {
                                continue;
                            }
                            assert!(!crosses(early, o.area()), "{w}x{h} {c:?} kid {}: through {:?} {}: {route:?}", s.index, g.group, o.index);
                        }
                    }
                    checked += 1;
                }
            }
        }
        assert!(checked > 0, "some layout had a preview");
    }

    #[test]
    fn routes_clip_and_cut() {
        let route = [[0.0, 100.0], [0.0, 0.0], [50.0, 0.0]];
        assert_eq!(length(&route), 150.0);
        assert_eq!(sub_path(&route, 90.0, 110.0), vec![[0.0, 10.0], [0.0, 0.0], [10.0, 0.0]]);
        let r = Rect::new(-10.0, -10.0, 40.0, 60.0);
        assert_eq!(clip(&route, r), vec![[[0.0, 50.0], [0.0, 0.0]], [[0.0, 0.0], [30.0, 0.0]]]);
    }
}
