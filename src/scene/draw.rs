//! Drawing the Silicon window: the die (cells, buses, traces, marks, the
//! hub, the trail's frames), the side panel (heading, notes, "This link",
//! the board) and the top bar; the machine panel is `panel.rs`.
//! Logical pixels in, physical quads out, as in the rest of the scene.
//! This file assembles the frame (`draw_main`, `side_quads`) and keeps the
//! looks and helpers several parts share; each part is drawn in `draw/`.

use super::*;
use super::modal::Depth;
use super::side_pane;
use crate::agents::{FileNow, RunMode};
use crate::gpu::on_camera;
use crate::plex::{Branch, Bus, GroupLayout, Station};
use crate::looks::{Mini, Outline, Plate, PlateState, Trace};

mod board;
mod board_rows;
mod hub;
mod map;
mod plate_legs;
mod reels;
mod stations;
mod tips;
mod top;
mod trail;
#[cfg(test)]
mod tests;

pub const LOOK_HUB_TITLE: Look = Look::display(23.0).bold();
pub const LOOK_HUB_WORDS: Look = Look::data(12.5);
const LOOK_HUB_COMPACT: Look = Look::display(17.0).bold();
/// The tooltip: at most this many lines, this far apart.
pub(super) const TIP_LINES: usize = 4;
/// Said (and the bar's hint) while a page window too short for What's
/// running's cards keeps it folded.
pub(super) const BOARD_SQUEEZED: &str = "Too short for What's running's cards · make the page window taller";
/// The hub's room around its title (both sides).
pub const HUB_PAD: f32 = 64.0;
/// The hub's title gets its width less this (16 px each side).
pub const HUB_ROOM: f32 = 32.0;

pub(super) const LOOK_PLATE: Look = Look::read(14.0);
pub(super) const LOOK_HEAD: Look = Look::display(19.0).bold();
const LOOK_KEY: Look = Look::data(12.0);
/// The scale bar's page name (its number is LOOK_KEY, dim).
const LOOK_BAR_NAME: Look = Look::data(13.0);
/// Whole sentences in the side panel: the reading face, not the mono.
pub(super) const LOOK_SAY: Look = Look::read(14.0);
/// One card on the side panel's board, and one with Keep all.
const CARD_H: f32 = 96.0;
const CARD_KEEP_H: f32 = 124.0;
const BOARD_HEAD: f32 = 30.0;

/// A cell's kind word (the library's `wording::kind_word`, shared with the
/// phone) and outline.
pub(super) fn kind_of(t: &Thought) -> (&'static str, Outline) {
    let outline = match (t.question, t.kind, t.what) {
        (Some(q), _, _) => Outline::Question { open: q == Question::Open },
        (None, Kind::Root | Kind::Topic, _) => Outline::Topic,
        (None, _, What::Hunch) => Outline::Hunch,
        (None, _, What::Position) => Outline::Position,
        (None, _, What::Work) => Outline::Work,
        _ if t.long => Outline::Long,
        _ => Outline::Plain,
    };
    (crate::wording::kind_word(t), outline)
}

/// The trace for a link, and the words that say the same, longest first
/// (the first that fits is drawn).
pub(super) fn trace_of(n: &Neighbour) -> (Trace, Vec<String>) {
    let plural = |k: usize| if k == 1 { "" } else { "S" };
    if n.label_by_agent && n.label != Label::None {
        let word = n.label.word();
        let short = if n.label == Label::Documented { "DOC." } else { word };
        return (Trace::Agent, vec![crate::wording::agent_says(n.label).to_uppercase(), format!("AGENT: {word}"), format!("AGENT: {short}")]);
    }
    match n.label {
        Label::Documented if n.sources > 0 => {
            let k = n.sources;
            (Trace::Documented(k), vec![format!("DOCUMENTED · {k} SOURCE{}", plural(k)), format!("DOCUMENTED · {k} SRC"), "DOCUMENTED".into(), format!("DOC. · {k} SRC"), "DOC.".into()])
        }
        Label::Documented => (Trace::Documented(0), vec!["DOCUMENTED".into()]),
        Label::Disputed => (Trace::Disputed, vec!["DISPUTED".into()]),
        Label::False => (Trace::False, vec!["FALSE".into()]),
        Label::None => (Trace::None, vec!["NO LABEL".into()]),
    }
}

fn metal(t: &Theme, bus: Bus) -> Rgb {
    match bus {
        Bus::Parents => t.bus_parents,
        Bus::Beside => t.bus_beside,
        Bus::Jumps => t.bus_jumps,
        Bus::Children | Bus::For | Bus::Against | Bus::Plain => t.bus_children,
    }
}

pub(super) fn group_metal(t: &Theme, group: Group) -> Rgb {
    match group {
        Group::Parents => t.bus_parents,
        Group::Siblings => t.bus_beside,
        Group::Jumps => t.bus_jumps,
        Group::Children => t.bus_children,
    }
}

pub(super) fn bus_word(bus: Bus) -> &'static str {
    match bus {
        Bus::Parents => "PARENTS",
        Bus::Beside => "BESIDE IT",
        Bus::Jumps => "JUMPS",
        Bus::Children | Bus::Plain => "CHILDREN",
        Bus::For => "FOR",
        Bus::Against => "AGAINST",
    }
}

pub(super) fn label_ink(t: &Theme, label: Label) -> Rgb {
    match label {
        Label::Documented => t.label_documented,
        Label::Disputed => t.label_disputed,
        Label::False => t.label_false,
        Label::None => t.dim,
    }
}

/// The part of `way` (a card's port to the hub) nearest the hub, `k` of
/// its length: a lit link drawing out from the page.
fn from_hub(way: &[[f32; 2]], k: f32) -> Vec<[f32; 2]> {
    let back: Vec<[f32; 2]> = way.iter().rev().copied().collect();
    if k >= 1.0 || back.len() < 2 {
        return back;
    }
    let len = |a: [f32; 2], b: [f32; 2]| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    let total: f32 = back.windows(2).map(|w| len(w[0], w[1])).sum();
    let mut left = total * k.max(0.0);
    let mut out = vec![back[0]];
    for w in back.windows(2) {
        let l = len(w[0], w[1]);
        if l >= left {
            let e = if l > 0.0 { left / l } else { 0.0 };
            out.push([lerp(w[0][0], w[1][0], e), lerp(w[0][1], w[1][1], e)]);
            return out;
        }
        left -= l;
        out.push(w[1]);
    }
    out
}

/// Quads at `k` of their strength (a dimmed card stays readable).
pub(super) fn dim(quads: &mut [Quad], k: f32) {
    for q in quads {
        q.tint[3] *= k;
    }
}

fn state_lamp(t: &Theme, state: &State) -> (Rgb, &'static str) {
    match state {
        State::Running => (t.lamp_running, "RUNNING"),
        State::Done => (t.lamp_done, "DONE"),
        State::Failed(_) => (t.alarm, "FAILED"),
        State::Stopped => (t.lamp_off, "STOPPED"),
    }
}

impl Scene {
    /// The side panel's board height for what's on it now.
    pub(super) fn board_height(&self) -> f32 {
        let cards: f32 = self.board.agents.cards.iter().take(agents::AT_ONCE).map(|c| if self.keepable(&c.id) { CARD_KEEP_H } else { CARD_H } + 8.0).sum();
        // Done (the run log), sync, and review or notes unsaved.
        BOARD_HEAD + cards.max(48.0) + 3.0 * plex::BOARD_ROW + 12.0
    }

    /// True when the run's card has its button row: KEEP ALL or PUT BACK
    /// ALL (or both) to offer.
    pub(super) fn keepable(&self, run: &str) -> bool {
        self.keep_all_shown(run) || self.put_back_shown(run)
    }

    /// The run's record, when its card is an Expand's or an Ask's, finished.
    fn finished_record(&self, run: &str) -> Option<&agents::Record> {
        let finished = self.board.agents.cards.iter().any(|c| c.id == run && c.state != State::Running && c.mode != RunMode::Free);
        finished.then(|| self.board.records.get(run)).flatten()
    }

    /// The card offers KEEP ALL while anything the run made or set still
    /// waits for the user (a page it made still from an agent, or an agent's
    /// label it set still unconfirmed), whether or not its files stand as
    /// it left them (Dec 1 2026: K on an Ask's question page confirmed the
    /// links in its claims' files, and the button went with 5 labels
    /// still waiting).
    pub(super) fn keep_all_shown(&self, run: &str) -> bool {
        self.finished_record(run).is_some_and(|r| r.waiting() > 0 || r.pages.iter().any(|p| self.graph.get(p).is_some_and(|t| t.proposed)))
    }

    /// The card offers PUT BACK ALL while a file the run wrote stands as it
    /// left it.
    pub(super) fn put_back_shown(&self, run: &str) -> bool {
        self.finished_record(run).is_some_and(|r| r.files.iter().any(|f| matches!(f.now, FileNow::Stands)))
    }

    /// True when the heading (or the hub) cuts the centre's title, so the
    /// notes show it in full.
    pub(super) fn title_cut(&mut self) -> bool {
        let Some(head) = self.layout.head else { return self.hub_cut_now() };
        let title = self.thought().title.clone();
        let s = self.scale;
        let look = self.titled(LOOK_HEAD);
        let lines = self.text.wrap(&title, self.px(look), (head.w - 40.0) * s, plex::HEAD_LINES);
        lines.last().is_some_and(|l| l.ends_with('…'))
    }

    /// The page's title set at `base` as the look sets it (in the hub and
    /// the heading). As set, since Oscilloscope's larger titles went with
    /// it (Nov 30 2026).
    pub(super) fn titled(&self, base: Look) -> Look {
        base
    }

    /// How many lines `title` takes wrapped in `room` (logical px), up to
    /// `most` (the last one cut with "…" past that).
    pub(super) fn title_lines(&mut self, title: &str, look: Look, room: f32, most: usize) -> usize {
        let s = self.scale;
        self.text.wrap(title, self.px(look), room * s, most).len()
    }

    /// The hub cuts its title with "…" now (a compact die's one line, or a
    /// full one past `HUB_LINES` or with no room to grow).
    pub(super) fn hub_cut_now(&mut self) -> bool {
        let title = self.thought().title.clone();
        let s = self.scale;
        let look = self.titled(if self.layout.compact { LOOK_HUB_COMPACT } else { LOOK_HUB_TITLE });
        let room = self.layout.hub.w - HUB_ROOM - self.hub_mark_room();
        let lines = self.text.wrap(&title, self.px(look), room * s, self.layout.hub_lines.max(1));
        lines.last().is_some_and(|l| l.ends_with('…'))
    }

    /// The room the look keeps at the hub's left for its mark (the
    /// full-size hub only; a compact one has none).
    pub(super) fn hub_mark_room(&self) -> f32 {
        if self.layout.compact { 0.0 } else { self.look().hub_mark_room() }
    }

    /// The centre's whole title is on screen outside the hub: in the side
    /// panel's heading, or at the top of the notes (shown there when the
    /// heading or hub cuts it), unless the chat, an answer or the settings
    /// have their place.
    pub(super) fn title_elsewhere(&mut self) -> bool {
        let notes_shown = !self.side_pane_hides_notes();
        notes_shown || (self.layout.head.is_some() && !self.title_cut())
    }

    /// True when an agent is working on a page that's on the die now.
    pub(super) fn pulsing(&self) -> bool {
        self.board.agents.cards.iter().any(|c| c.state == State::Running && self.on_die(&c.focus))
    }

    pub(super) fn on_die(&self, id: &str) -> bool {
        id == self.focus || Group::ALL.iter().any(|g| self.list(*g).iter().any(|n| n.id == id))
    }

    pub(super) fn mini(&mut self, id: &str) -> Mini {
        if let Some(m) = self.minis.get(id) {
            return *m;
        }
        let n = self.graph.neighbours(id);
        let root = self.graph.get(id).is_some_and(|t| t.kind == Kind::Root);
        let m = Mini { parents: n.parents.len(), children: n.children.len(), jumps: n.jumps.len(), siblings: n.siblings.len(), root };
        if self.minis.len() > 4000 {
            self.minis.clear();
        }
        self.minis.insert(id.to_string(), m);
        m
    }

    pub(super) fn button(&mut self, r: Rect, b: Button) {
        self.buttons.push((r, b));
    }

    /// Everything in the main window, for one frame (`frame`): with the
    /// page window open, all but the side panel's parts, which are its.
    pub(super) fn draw_main(&mut self, gpu: &Gpu, now: Instant) -> Vec<Quad> {
        let pane_out = self.layout.pane_out;
        // The shown look's tiles, put on the GPU once per look.
        self.load_textures(gpu);
        // Pictures decoded since, onto the GPU (`file_pictures.rs`).
        self.pictures.poll(gpu);
        // And the PDF reader's pages (`pdf_pane.rs`).
        self.pdf_poll(gpu);
        // HEALTH's paid question waits only while nothing is over it.
        self.health_settle();
        self.buttons.clear();
        self.caps.clear();
        self.crumbs.clear();
        self.note_pulse(now);
        self.web_bar_drawing();
        self.model_tips.clear();
        #[cfg(test)]
        {
            self.tip_shown = None;
            self.made.clear();
        }
        self.chat_chip = None;
        self.box_chip = None;
        self.frame_now = now;
        // Autoplay moves on (and the map with it) before anything is drawn.
        self.player_tick(now);
        // A box, the chat or writing took the keys from the notes: the map's after.
        self.settle_keys();
        self.reels.next_frame();
        if self.zoom.is_some() && self.zoom_progress(now) >= 1.0 {
            self.zoom = None;
        }
        self.note_selection(now);
        self.note_find(now);
        self.note_overflow(now);
        // Keep panel height synced when switching between the slim map bar and
        // any non-map mode (cover view, side pane, modal, or page mode).
        let want_panel_h = if self.layout_cfg.show_key_bar { self.panel_size().height() } else { 0.0 };
        if (self.layout.panel.h - want_panel_h).abs() > 0.5 {
            self.relayout();
        }
        // The ripple stops at once when it may not show (a panel took the
        // keys, a zoom began, motion went off), so nothing fades in later.
        if !self.ripple_on(now) {
            self.ripples.clear();
        }
        self.drawing_in.retain(|_, start| crate::motion::pending(*start, now, crate::motion::DRAW_IN));
        self.relabels.retain(|_, (_, start)| crate::motion::pending(*start, now, crate::motion::RELABEL));
        // A view in the map's place (`cover.rs`): lineage takes the side
        // panel's place too, the timeline's side pane shows its selected
        // page; the top bar, the machine panel (and the board, where the
        // view keeps it) stay round it.
        if let Some(drawn) = self.cover_quads(gpu, now) {
            let mut quads = drawn.quads;
            if self.active_map_view().is_some() && !self.layout.compact {
                let d = self.layout.die;
                quads.extend(self.map_view_switcher(gpu, d.y + 9.0, d.right() - 12.0, d.x + 12.0));
            }
            quads.extend(self.panel_quads(gpu));
            if drawn.board && !pane_out && self.layout.board.h > 0.0 {
                quads.extend(self.board_quads(gpu));
            }
            quads.extend(self.top_quads(gpu));
            quads.extend(self.signal_quads());
            if !self.modal_hides_tip() {
                quads.extend(self.tooltip_quads(gpu));
            }
            self.tip = None;
            self.tip_sel = None;
            // The right-click menu, over the view (`modal.rs`).
            quads.extend(self.modal_quads(gpu, Depth::OverCover));
            if self.layout.top.h > 0.0 {
                quads.extend(self.look().top_rule(&self.ctx(), self.layout.top));
            }
            self.caps_drawn(now);
            return quads;
        }
        // An open debrief's own screen: no map or page under it.
        if self.debrief_screen_on() {
            return self.debrief_screen_quads(gpu, now);
        }
        // Page mode in the map's place (`page_mode.rs`): no map under it.
        let mut quads = self.page_mode_quads(gpu).unwrap_or_default();
        let page_mode = !quads.is_empty();
        let mut map = if page_mode { Vec::new() } else { quads.extend(self.die_back(gpu)); self.map_quads(gpu) };
        // Living Garden's garden goes here, behind the map (`garden.rs`).
        let garden_at = quads.len();
        // Back from the lineage view: the map fades in once.
        if let Some(e) = self.swap_fade(now) {
            dim(&mut map, crate::motion::soft_out(e));
        }
        // Back from the timeline (step 6.7b): the map fades in once under
        // its pages sliding home from their rows.
        if let Some(e) = self.swap_fade_in(now) {
            dim(&mut map, e);
            map.extend(self.slide_quads(gpu, now));
        }
        let map = map;
        let zooming = self.zoom.is_some();
        match self.zoom.as_ref().map(|z| (z.out, z.map.clone())) {
            Some((true, old)) => {
                let mut old = old;
                on_camera(&mut old, 1);
                quads.extend(old);
            }
            Some((false, _)) => {
                let mut map = map.clone();
                on_camera(&mut map, 1);
                quads.extend(map);
            }
            None => quads.extend(map.clone()),
        }
        self.last_map = map;
        if !zooming && !page_mode {
            quads.extend(self.legend_quads(gpu));
            // The selected cell's preview, in the empty die under the map
            // (not while zooming: the die grows out of a cell alone).
            quads.extend(self.preview_quads(gpu));
            quads.extend(self.hidden_quads(gpu));
            quads.extend(self.trail_quads(gpu));
            // Planned from the map and its controls, just drawn.
            self.garden_in(&mut quads, garden_at, now);
        }
        // The machine panel along the bottom (`panel.rs`).
        quads.extend(self.panel_quads(gpu));
        // The player, or the settings, a debrief or the chat, while open,
        // takes the notes' place (`side_pane.rs`).
        quads.extend(self.side_pane_quads(gpu, now, side_pane::Window::Main));
        if !pane_out {
            quads.extend(self.side_quads(gpu));
        }
        quads.extend(self.top_quads(gpu));
        // A bar button's preview, and where its pulse lands (`signal.rs`).
        quads.extend(self.signal_quads());
        // The guide's step outline, over what it points at.
        if !zooming {
            quads.extend(self.guide_outline_quads(gpu, now));
        }
        if !zooming && !self.modal_hides_tip() {
            quads.extend(self.tooltip_quads(gpu));
        }
        // A tip from the map stays under an open box; a model's name in
        // the box (the review list) shows its own over it.
        self.tip = None;
        self.tip_sel = None;
        quads.extend(self.health_box_quads(gpu));
        quads.extend(self.files_box_quads(gpu));
        quads.extend(self.rules_box_quads(gpu));
        quads.extend(self.web_box_quads(gpu));
        quads.extend(self.pdf_box_quads(gpu));
        quads.extend(self.props_box_quads(gpu));
        // Find's box, then the run log (Ctrl+H), over the map like the
        // review list (`modal.rs`).
        quads.extend(self.modal_quads(gpu, Depth::Boxes));
        quads.extend(self.pick_quads(gpu));
        quads.extend(self.tooltip_quads(gpu));
        // Direction C Command Studio Sheet (Alt+P), under right-click menus/lists.
        quads.extend(self.studio_sheet_quads(gpu));
        // The model list, then the right-click menu, on top of everything.
        quads.extend(self.modal_quads(gpu, Depth::Lists));
        // A whole-pixel rule under the top bar.
        if self.layout.top.h > 0.0 {
            quads.extend(self.look().top_rule(&self.ctx(), self.layout.top));
        }
        // A cap the pointer was on that's gone from the bars settles.
        self.caps_drawn(now);
        quads
    }

    /// The side panel's heading (THE PAGE), This link and What's running.
    pub(super) fn side_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let mut quads = Vec::new();
        if let Some(head) = self.layout.head {
            quads.extend(self.head_quads(gpu, head));
        }
        // LIKE THIS, between the text and This link (`like_this.rs`).
        quads.extend(self.like_quads(gpu));
        if let Some(desk) = self.layout.desk.filter(|_| !self.guide_covers_desk()) {
            quads.extend(self.desk_quads(gpu, desk));
        }
        // (The player's side has no board: its frame takes the height.)
        if self.side_pane_board() != side_pane::Board::Gone && self.layout.board.h > 0.0 {
            quads.extend(self.board_quads(gpu));
        }
        quads
    }
}
