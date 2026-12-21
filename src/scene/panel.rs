//! The machine panel along the window's bottom, part of the whole-app
//! styles (`delve_render::looks`). It replaces the bottom bar and its strip:
//!
//! - **The screen**, on the left: Just changed, newest first, up to 4 lines
//!   (3 medium, 1 in the strip). The newest change, then "Ctrl+Z puts it
//!   back" (or "Saved to the library" once it can't be), then the changes
//!   before it (the undo list).
//! - **The banks**, beside it: the bar's five groups (`bar.rs`), PAGE, MOVE,
//!   AI (in agent violet), OPEN and VIEW on the map, or one bank named for
//!   any other mode. Each has its bus colour as a small tab.
//! - **The keys**: real caps, the word on top and the key under it. Plain
//!   keys and Ctrl keys are two key colours, with Ctrl keys grouped at the
//!   end of each bank and carrying a `^` prefix. Dim keys stay in place.
//!
//! **Height** (`plex::PanelSize`): 200 px from 1100 px tall, 120 px from
//! 720, a 50 px strip under that. **Width:** one row of keys when every
//! bank fits (the user's 2560 px screen), else two rows per bank (not in the
//! strip), else keys drop from the end of PAGE, then AI, then OPEN down to
//! guide, then VIEW, then remaining OPEN and MOVE, a bank always keeping its first.
//!
//! **The parts:** all the panel's drawing is in the four parts below, each
//! taking a rect and its state: `panel_ground`, `panel_screen` (with its
//! lines), `bank_tab` (a bank's well, tab and name), and `key_cap` (plain or
//! Ctrl; at rest, lifted, pressed or dim; with an optional lamp). Each puts
//! the words and asks the style's look (`looks::Look`) for the shapes and
//! the words' inks. The rest of this file only decides what goes where.

use super::bar::{drop_one, face, without_cap, without_files_cap, BarGroup, Btn, Item, Job};
use super::*;
use crate::looks;
use crate::plex::PanelSize;

const LOOK_WORD: Look = Look::data(12.5);
const LOOK_FACE: Look = Look::data(12.0);
const LOOK_NAME: Look = Look::data(12.0);
pub(super) const LOOK_SCREEN: Look = Look::data(13.0);
/// Inside the screen, each side.
const SCREEN_PAD: f32 = 10.0;

/// One panel height's measures (logical pixels).
#[derive(Debug, Clone, Copy)]
struct Measures {
    /// Panel edge to the screen, and to the last bank.
    margin: f32,
    /// From the panel's top to the bank names (none in the strip)…
    name_y: f32,
    /// …and to the keys' area, which runs down to `bottom` above the edge.
    keys_top: f32,
    bottom: f32,
    /// A key's height in one row, and in two.
    key_one: f32,
    key_two: f32,
    row_gap: f32,
    /// A key's least width, its inside padding, the gap between keys.
    key_min: f32,
    key_pad: f32,
    key_gap: f32,
    /// How far the key's top sits above its base (the side you see).
    depth: f32,
    /// Inside a bank's well, left and right; between two banks.
    bank_pad: f32,
    bank_gap: f32,
    /// The screen's lines.
    lines: usize,
    /// The screen's width: a share of the panel's, kept between two bounds.
    screen: (f32, f32, f32),
}

impl Measures {
    fn of(size: PanelSize) -> Measures {
        match size {
            PanelSize::Full => Measures {
                margin: 14.0,
                name_y: 12.0,
                keys_top: 38.0,
                bottom: 14.0,
                key_one: 88.0,
                key_two: 70.0,
                row_gap: 8.0,
                key_min: 62.0,
                key_pad: 8.0,
                key_gap: 5.0,
                depth: 4.0,
                bank_pad: 6.0,
                bank_gap: 10.0,
                lines: 4,
                screen: (0.14, 240.0, 380.0),
            },
            PanelSize::Medium => Measures {
                margin: 14.0,
                name_y: 6.0,
                keys_top: 24.0,
                bottom: 6.0,
                key_one: 60.0,
                key_two: 42.0,
                row_gap: 5.0,
                key_min: 56.0,
                key_pad: 7.0,
                key_gap: 5.0,
                depth: 3.0,
                bank_pad: 6.0,
                bank_gap: 10.0,
                lines: 3,
                screen: (0.15, 200.0, 340.0),
            },
            PanelSize::Strip => Measures {
                margin: 10.0,
                name_y: 0.0,
                keys_top: 6.0,
                bottom: 6.0,
                key_one: 38.0,
                key_two: 38.0,
                row_gap: 0.0,
                key_min: 44.0,
                key_pad: 6.0,
                key_gap: 5.0,
                depth: 2.0,
                bank_pad: 5.0,
                bank_gap: 8.0,
                lines: 1,
                screen: (0.26, 150.0, 340.0),
            },
        }
    }

    fn screen_w(&self, panel_w: f32) -> f32 {
        let (share, least, most) = self.screen;
        (panel_w * share).clamp(least, most)
    }
}

/// A key's colour: plain, or a Ctrl key at the end of a bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    Plain,
    Ctrl,
}

/// How a key is drawn now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyState {
    /// At rest; `lift` 0 to 1 under the pointer (eased).
    Up { lift: f32 },
    /// Clicked, or its key held: sunk.
    Pressed,
    /// The selection can't take it: no plate, in place.
    Dim,
}

/// A key's lamp: something is waiting behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lamp {
    /// An agent is running (the agent key).
    Running,
    /// Labels wait for review (the review key).
    Waiting,
    /// The player's: on (autoplay, sound, the shot list, an export
    /// running), done (the export), and held (autoplay paused: unlit).
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    On,
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    Done,
    #[cfg_attr(not(feature = "explainer"), allow(dead_code))]
    Held,
}

/// What a key cap shows.
#[derive(Debug, Clone)]
pub struct KeyCap {
    pub word: String,
    /// The key (two for an arrow pair), as shown ("^⇧E", "Bksp").
    pub faces: Vec<String>,
    pub kind: KeyKind,
    pub state: KeyState,
    pub lamp: Option<Lamp>,
}

/// A line on the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenLine {
    pub text: String,
    pub colour: Rgb,
}

/// A bank's column of keys (one, or two stacked).
#[derive(Debug, Clone)]
enum Col {
    Keys { items: Vec<Item>, w: f32 },
}

/// A bank laid out: its group, its columns and its width.
#[derive(Debug, Clone)]
struct Bank {
    group: BarGroup,
    cols: Vec<Col>,
    w: f32,
    /// In the strip, a mode's name beside its tab.
    name_w: f32,
}

/// A key's word as the look sets it (bold where it says; in the reading
/// face where `Look::key_words_read` says).
fn word_face(kw: looks::KeyWords, read: bool) -> Look {
    let face = if read { crate::text::Face::Read } else { LOOK_WORD.face };
    Look { bold: kw.bold, face, ..LOOK_WORD }
}

/// A key's key (`Ctrl+L`) as the look sets it.
fn face_face(kw: looks::KeyWords) -> Look {
    Look { bold: kw.bold, ..LOOK_FACE }
}

/// The bus colour of a bank's tab.
fn tab_colour(job: Job, t: &Theme) -> Rgb {
    match job {
        Job::Page => t.bus_parents,
        Job::Move => t.bus_jumps,
        Job::Ai => t.agent,
        Job::Open => t.bus_beside,
        Job::Mode => t.bus_children,
        // The mock-up's VIEW tab: the focus colour.
        Job::View => t.focus,
        Job::Step => t.bus_beside,
        Job::Play => t.bus_parents,
        Job::Sound => t.bus_children,
        Job::Share => t.bus_jumps,
    }
}

/// A readout's value, over what it is.
const LOOK_READOUT: Look = Look::data(16.0).bold();

impl Scene {
    // ---- the parts ----

    /// The panel's ground (the look's).
    pub(super) fn panel_ground(&self, r: Rect) -> Vec<Quad> {
        self.look().panel(&self.ctx(), r)
    }

    /// The screen: its glass (the look's), and its lines from the top (the
    /// newest first). Each line rolls in when it changes. Highlights its border
    /// with `t.focus` when hovered or when `Modal::Status` is open, and draws
    /// `cue` on its right edge when present without colliding with the lines.
    pub(super) fn panel_screen(&mut self, gpu: &Gpu, r: Rect, lines: &[ScreenLine], cue: Option<&str>, cue_w: f32) -> Vec<Quad> {
        let look = self.look();
        let mut quads = look.panel_screen(&self.ctx(), r, lines.len());
        let hovered = self.bar_hover == Some(Button::StatusScreen);
        let open = self.modal_is_open(Modal::Status);
        if hovered || open {
            let s = self.scale;
            let (x, y, w, h) = ((r.x * s).round(), (r.y * s).round(), (r.w * s).round(), (r.h * s).round());
            let rad = if self.theme.look == looks::Style::SiliconRig {
                2.0 * s
            } else {
                (self.theme.shape.corner_radius * 0.75 * s).min(w.min(h) * 0.5).max(0.01)
            };
            quads.push(Quad::outline(x, y, w, h, rad, crate::silicon::px(1.5, s), 0.0, self.theme.focus, 1.0));
        }
        let step = self.text(gpu, "Ag", LOOK_SCREEN).h + 3.0;
        let one_line = lines.len() == 1 && r.h < 2.0 * step;
        let mut y = if one_line { r.y + (r.h - step + 3.0) / 2.0 } else { r.y + (SCREEN_PAD - 2.0).min(r.h / 6.0) };
        let line_max = (r.w - 2.0 * SCREEN_PAD - cue_w).max(20.0);
        for (i, line) in lines.iter().enumerate() {
            if y + step - 3.0 > r.bottom() + 0.5 {
                break;
            }
            let ink = look.screen_ink(&self.theme, i, line.colour);
            let max_w = if i == 0 { line_max } else { (r.w - 2.0 * SCREEN_PAD).max(20.0) };
            self.reel(gpu, &mut quads, &format!("screen-{i}"), &line.text, LOOK_SCREEN, max_w, r.x + SCREEN_PAD, y, ink, 1.0);
            y += step;
        }
        if let Some(cue) = cue {
            let shown = self.text(gpu, cue, LOOK_NAME);
            let cue_base = if hovered || open {
                self.theme.focus
            } else if self.graph.problems.len() > 1 {
                self.theme.label_disputed
            } else {
                self.theme.ink2
            };
            let cue_ink = look.screen_ink(&self.theme, 0, cue_base);
            let cy = if one_line {
                r.y + (r.h - shown.h) / 2.0
            } else {
                r.y + (SCREEN_PAD - 2.0).min(r.h / 6.0) + (step - 3.0 - shown.h) / 2.0
            };
            self.put(&mut quads, &shown, r.right() - SCREEN_PAD - shown.w, cy, cue_ink, 1.0);
        }
        quads
    }

    /// A bank's well, and its tab in its bus colour: a small square with
    /// the name over the keys, or in the strip a bar down its left edge
    /// (with the name beside it only for a mode's one bank, `name_w` > 0).
    pub(super) fn bank_tab(&mut self, gpu: &Gpu, r: Rect, job: Job, name: &str, size: PanelSize, name_w: f32) -> Vec<Quad> {
        let look = self.look();
        let colour = tab_colour(job, &self.theme);
        let ink = look.bank_ink(&self.theme);
        // (Bank names stay in capitals, as engraved; italic where labels are.)
        let shown = self.text(gpu, name, self.label_face(LOOK_NAME));
        let mut quads;
        if size == PanelSize::Strip {
            quads = look.bank(&self.ctx(), r, Rect::new(r.x + 2.0, r.y + 4.0, 3.0, r.h - 8.0), colour, true);
            if name_w > 0.0 {
                self.put(&mut quads, &shown, r.x + 9.0, r.y + (r.h - shown.h) / 2.0, ink, 1.0);
            }
        } else {
            let cy = self.layout.panel.y + Measures::of(size).name_y + shown.h / 2.0;
            quads = look.bank(&self.ctx(), r, Rect::new(r.x + 8.0, cy - 4.0, 8.0, 8.0), colour, false);
            self.put(&mut quads, &shown, r.x + 21.0, cy - shown.h / 2.0, ink, 1.0);
        }
        quads
    }

    /// A key cap in `r` (the look draws it), with the word on its top and
    /// the key below. Pressed, the top sinks onto its base and the words
    /// go with it.
    pub(super) fn key_cap(&mut self, gpu: &Gpu, r: Rect, cap: &KeyCap, size: PanelSize) -> Vec<Quad> {
        let m = Measures::of(size);
        let look = self.look();
        let ctrl = cap.kind == KeyKind::Ctrl;
        let state = match cap.state {
            KeyState::Pressed => looks::KeyState::Pressed,
            KeyState::Dim => looks::KeyState::Dim,
            KeyState::Up { lift } if lift > 0.0 => looks::KeyState::Lifted(lift),
            KeyState::Up { .. } => looks::KeyState::Rest,
        };
        let lamp = cap.lamp.map(|lamp| match lamp {
            Lamp::Running => self.theme.lamp_running,
            Lamp::Waiting => self.theme.agent,
            Lamp::On => self.theme.lamp_running,
            Lamp::Done => self.theme.lamp_done,
            Lamp::Held => self.theme.lamp_off,
        });
        let mut quads = look.panel_key(&self.ctx(), looks::KeyCap { rect: r, depth: m.depth, ctrl, state, lamp });
        let top_h = r.h - m.depth;
        let sink = if cap.state == KeyState::Pressed { m.depth } else { 0.0 };
        let top = Rect::new(r.x, r.y + sink, r.w, top_h);
        let (word_ink, key_ink) = look.key_inks(&self.theme, ctrl, state);
        // From the cap's top to the word, and from the key to its bottom:
        // a short cap keeps them apart.
        let inset = if top_h < 48.0 { 3.0 } else { 6.0 };
        let kw = look.key_words();
        let word = self.text(gpu, &cap.word, word_face(kw, look.key_words_read()));
        // Centred (the look's choice), or from the cap's left; a lamp's
        // corner stays clear either way (`cell_w` keeps its room).
        let wx = if kw.centred { top.x + ((top.w - word.w) / 2.0).max(m.key_pad) } else { top.x + m.key_pad };
        self.put(&mut quads, &word, wx, top.y + inset, word_ink, 1.0);
        // An arrow pair's two keys each sit in their own half (at its start,
        // or centred in it), the half a click on them presses (`panel_key`).
        let n = cap.faces.len().max(1) as f32;
        for (i, f) in cap.faces.iter().enumerate() {
            let shown = self.text(gpu, f, face_face(kw));
            let half = top.w / n;
            let fx = if kw.centred { top.x + half * i as f32 + ((half - shown.w) / 2.0).max(m.key_pad) } else { top.x + half * i as f32 + m.key_pad };
            self.put(&mut quads, &shown, fx, top.bottom() - shown.h - inset + 1.0, key_ink, 1.0);
        }
        quads
    }

    // ---- what goes where ----

    /// The screen's lines: the newest first (a fresh message in its
    /// colour, wrapped over the lines it needs), then how to undo it (or
    /// that it's saved), then the changes before it, dimmer.
    pub(super) fn screen_lines(&mut self, width: f32, lines: usize) -> Vec<ScreenLine> {
        // The player says its own: autoplay, the export, the sound, the map
        // (`side_pane.rs`).
        if let Some(said) = self.side_pane_screen_lines(lines) {
            return said;
        }
        // A view in the map's place: the newest message, then its counts.
        if let Some(said) = self.cover_screen_lines(width, lines) {
            return said;
        }
        let t = self.theme.clone();
        let problems = self.graph.problems.len();
        let (newest, colour) = match (&self.said, &self.last_change) {
            (Some(said), _) => (said.text.trim_end_matches(" · Ctrl+Z undoes").to_string(), if said.error { t.alarm } else { t.new_ink }),
            (None, _) if problems > 0 => (format!("{problems} problem{}: {}", if problems == 1 { "" } else { "s" }, self.graph.problems[0]), t.label_disputed),
            (None, Some(last)) => (last.clone(), t.ink2),
            (None, None) => ("Nothing yet".into(), t.dim),
        };
        // A change (not a message): how to put it back, or that it's saved.
        let change = self.last_change.as_ref().filter(|last| **last == newest);
        let follow = change.map(|last| if self.undo.last().is_some_and(|c| c.what == *last) { "Ctrl+Z puts it back" } else { "Saved to the library" });
        let room = lines.saturating_sub(follow.is_some() as usize).max(1);
        let s = self.scale;
        let wrapped = self.text.wrap(&newest, self.px(LOOK_SCREEN), width * s, room);
        let mut out: Vec<ScreenLine> = wrapped.into_iter().map(|text| ScreenLine { text, colour }).collect();
        if let Some(follow) = follow {
            out.push(ScreenLine { text: follow.into(), colour: t.ink2 });
        }
        // The changes before it, newest first (the undo list).
        // (Without the newest itself, when it's the one Ctrl+Z puts back.)
        let top = usize::from(change.is_some() && self.undo.last().map(|c| &c.what) == change);
        let earlier: Vec<String> = self.undo.iter().rev().skip(top).map(|c| c.what.clone()).collect();
        for what in earlier {
            if out.len() >= lines {
                break;
            }
            out.push(ScreenLine { text: what, colour: t.dim });
        }
        out.truncate(lines.max(1));
        out
    }

    /// Shots (`--changed`): three made-up changes, the newest just made, so
    /// the screen shows all its lines. Nothing is written.
    pub fn shot_changed(&mut self) {
        let made = ["Linked \"Kid\" as a child of \"Claim\"", "Unlinked \"Jump\" from \"Claim\"", "Label set: DOCUMENTED on \"Qur'an: same God, no Trinity\""];
        for what in made {
            self.undo.push(write::Change::made_up(what));
        }
        let newest = made[made.len() - 1].to_string();
        self.say(format!("{newest} · Ctrl+Z undoes"), false);
        self.last_change = Some(newest);
    }

    /// Whether the bottom panel is expanded to the full multi-bank key deck.
    pub(crate) fn deck_expanded(&self) -> bool {
        self.cap_input.deck_expanded
    }

    /// Expand or collapse the bottom panel between the slim bar and full deck.
    pub(crate) fn set_deck_expanded(&mut self, expanded: bool) {
        self.cap_input.deck_expanded = expanded;
        self.relayout();
    }

    /// True when the bottom panel is in its default slim single-row bar:
    /// collapsed (`!deck_expanded`) outside Page mode (and without custom
    /// `[bar.banks]`). Keeping side panes and cover views at the same 50 px
    /// strip height avoids a jarring 150 px layout jump when opening Chat,
    /// Health, Timeline, or Lineage.
    pub(super) fn panel_is_slim(&self) -> bool {
        !self.deck_expanded() && !self.page_mode_on() && self.actions.bar().banks.is_empty()
    }

    /// True when the slim 5-action map bank replaces the full map banks.
    fn map_bar_is_slim(&self) -> bool {
        self.panel_is_slim() && self.mode_hints().is_none() && self.side_pane_mode_groups(None).is_none()
    }

    /// The panel's current size: `Strip` (50 px) while collapsed (except in
    /// Page mode), or window-height-scaled when expanded.
    pub(super) fn panel_size(&self) -> PanelSize {
        if self.panel_is_slim() { PanelSize::Strip } else { PanelSize::of(self.layout.size.1) }
    }

    /// A narrow window with the medium or full panel: two rows of keys
    /// need its whole width (at 1100 wide, every key fits only without the
    /// screen), so Just changed is one line on the board, beside sync, as
    /// before the panel. The strip keeps its one-line screen.
    pub(super) fn screen_on_board(&self) -> bool {
        self.layout.side.is_none()
            && self.layout.board.h >= 2.0 * plex::BOARD_ROW
            && self.panel_size() != PanelSize::Strip
    }

    /// Just changed as one line (the narrow board's): the newest, and how
    /// to put it back, or that it's saved.
    pub(super) fn changed_line(&mut self) -> ScreenLine {
        let lines = self.screen_lines(f32::MAX / 4.0, 2);
        let mut first = lines.first().cloned().unwrap_or(ScreenLine { text: "Nothing yet".into(), colour: self.theme.dim });
        if let Some(follow) = lines.get(1).filter(|l| l.text == "Ctrl+Z puts it back" || l.text == "Saved to the library") {
            first.text = format!("{} · {}", first.text, follow.text);
        }
        first.text = format!("{} · {}", self.heading_label("JUST CHANGED"), first.text);
        first
    }

    fn word_w(&mut self, gpu: &Gpu, words: &str, look: Look) -> f32 {
        if words.is_empty() { 0.0 } else { self.text(gpu, words, look).w }
    }

    /// A key's lamp, if it has one, and whether it's lit now.
    pub(crate) fn lamp_of(&self, b: &Btn) -> Option<Lamp> {
        if self.side_pane_is_open(SidePane::Player) {
            return b.keys.first().and_then(|k| self.player_lamp(k));
        }
        if let Some(action_id) = b.action.as_deref() {
            return match action_id {
                "core.agent" if self.board.agents.running() > 0 => Some(Lamp::Running),
                "core.open_review" if !self.review_rows_all().is_empty() => Some(Lamp::Waiting),
                _ => None,
            };
        }
        match b.keys.first().map(String::as_str) {
            Some("/") if self.board.agents.running() > 0 => Some(Lamp::Running),
            Some("Ctrl+R") if !self.review_rows_all().is_empty() => Some(Lamp::Waiting),
            _ => None,
        }
    }

    /// An item's width in a column.
    fn cell_w(&mut self, gpu: &Gpu, item: &Item, m: &Measures) -> f32 {
        match item {
            Item::Btn(b) => {
                let under = b.ctrl();
                let kw = self.look().key_words();
                let read = self.look().key_words_read();
                let word = self.word_w(gpu, &b.word, word_face(kw, read)).max(b.room.map(|r| self.word_w(gpu, r, word_face(kw, read))).unwrap_or(0.0));
                // The agent and review keys keep room for their lamp, lit or not.
                // (The player's auto, sound, shots and export keys too.)
                let has_lamp = if self.side_pane_is_open(SidePane::Player) {
                    b.keys.first().is_some_and(|k| ["A", "M", "S", "X"].contains(&k.as_str()))
                } else if let Some(action_id) = b.action.as_deref() {
                    matches!(action_id, "core.agent" | "core.open_review")
                } else {
                    b.keys.first().is_some_and(|k| ["/", "Ctrl+R"].contains(&k.as_str()))
                };
                let lamp = if has_lamp { 12.0 } else { 0.0 };
                // A pair's keys each take half the cap.
                let faces: f32 = b.keys.iter().map(|k| self.word_w(gpu, &face(k, under), face_face(kw)) + 2.0 * m.key_pad).fold(0.0, f32::max) * b.keys.len() as f32;
                ((word + lamp) + 2.0 * m.key_pad).max(faces)
            }
            Item::Words(w) => self.word_w(gpu, w, LOOK_WORD) + 2.0 * m.key_pad,
            // In the strip, the value alone.
            Item::Readout { big, small, .. } => self.word_w(gpu, big, LOOK_READOUT).max(if m.lines == 1 { 0.0 } else { self.word_w(gpu, small, LOOK_FACE) }) + 2.0 * m.key_pad,
        }
        .max(m.key_min)
    }

    /// A group as a bank: its plain items in columns of `rows`, then its Ctrl
    /// keys in columns of `rows`.
    fn plan_bank(&mut self, gpu: &Gpu, g: &BarGroup, rows: usize, size: PanelSize) -> Bank {
        let m = Measures::of(size);
        let slim = size == PanelSize::Strip && self.map_bar_is_slim();
        let split = if slim {
            g.items.len()
        } else {
            g.items.iter().position(|i| matches!(i, Item::Btn(b) if b.ctrl())).unwrap_or(g.items.len())
        };
        let mut cols = Vec::new();
        let (plain, ctrl) = g.items.split_at(split);
        for chunk in plain.chunks(rows.max(1)) {
            let w = chunk.iter().map(|i| self.cell_w(gpu, i, &m)).fold(0.0, f32::max);
            cols.push(Col::Keys { items: chunk.to_vec(), w });
        }
        for chunk in ctrl.chunks(rows.max(1)) {
            let w = chunk.iter().map(|i| self.cell_w(gpu, i, &m)).fold(0.0, f32::max);
            cols.push(Col::Keys { items: chunk.to_vec(), w });
        }
        let inner: f32 = cols.iter().map(|Col::Keys { w, .. }| *w).sum::<f32>() + m.key_gap * cols.len().saturating_sub(1) as f32;
        let name = self.word_w(gpu, &g.tag, self.label_face(LOOK_NAME));
        let (name_w, w) = if size == PanelSize::Strip {
            // Only a mode's bank (and VIEW, as the mock-up's strip) says
            // its name in the strip.
            let name_w = if matches!(g.job, Job::Mode | Job::View) { name + 8.0 } else { 0.0 };
            (name_w, 8.0 + name_w + inner + m.bank_pad)
        } else {
            (0.0, (inner + 2.0 * m.bank_pad).max(name + 33.0))
        };
        Bank { group: g.clone(), cols, w, name_w }
    }

    /// The banks for what has the keys now, fitted into `room`: one row,
    /// else two (not in the strip), else dropping keys as the bar did.
    /// Returns the rows and the banks (cut at the edge if even one key
    /// each doesn't fit).
    fn plan_banks(&mut self, gpu: &Gpu, room: f32, size: PanelSize) -> (usize, Vec<Bank>) {
        // OPEN's files cap (Ctrl+Shift+F, 10.2b-2) and VIEW's pdf cap (V, 10.2d-1)
        // each show only where every other key draws as it would without them
        // (as many rows, none dropped, as wide): they never take a bar from one
        // row to two or drop an older key. Tested one by one so pdf never blocks files.
        let full = if self.map_bar_is_slim() { self.slim_map_groups() } else { self.bar_groups() };
        let base = without_files_cap(&full);
        if base == full {
            let (rows, banks, _) = self.fit_banks(gpu, full, room, size);
            return (rows, banks);
        }
        let plain = self.fit_banks(gpu, base, room, size);
        let with_both = self.fit_banks(gpu, full.clone(), room, size);
        if with_both.0 == plain.0 && with_both.2.is_some() && with_both.2 == plain.2 {
            return (with_both.0, with_both.1);
        }
        let with_files = self.fit_banks(gpu, without_cap(&full, "core.toggle_pdf_cover"), room, size);
        if with_files.0 == plain.0 && with_files.2.is_some() && with_files.2 == plain.2 {
            return (with_files.0, with_files.1);
        }
        (plain.0, plain.1)
    }

    /// `plan_banks` for `groups`: the rows, the banks, and how much wider
    /// each key column grew (None: keys were dropped to fit).
    fn fit_banks(&mut self, gpu: &Gpu, mut groups: Vec<BarGroup>, room: f32, size: PanelSize) -> (usize, Vec<Bank>, Option<f32>) {
        let m = Measures::of(size);
        let width = |banks: &[Bank]| banks.iter().map(|b| b.w).sum::<f32>() + m.bank_gap * banks.len().saturating_sub(1) as f32;
        let most = if size == PanelSize::Strip { 1 } else { 2 };
        for rows in 1..=most {
            let mut banks: Vec<Bank> = groups.iter().map(|g| self.plan_bank(gpu, g, rows, size)).collect();
            let spare = room - width(&banks);
            if spare >= 0.0 {
                // Room to spare (the user's wide screen): wider keys, a little.
                let cols = banks.iter().map(|b| b.cols.len()).sum::<usize>().max(1);
                let extra = (spare / cols as f32).min(m.key_min * 0.3).floor();
                for bank in &mut banks {
                    for col in &mut bank.cols {
                        let Col::Keys { w, .. } = col;
                        *w += extra;
                        bank.w += extra;
                    }
                }
                return (rows, banks, Some(extra));
            }
        }
        loop {
            let can = drop_one(&mut groups);
            let banks: Vec<Bank> = groups.iter().map(|g| self.plan_bank(gpu, g, most, size)).collect();
            if !can || width(&banks) <= room {
                return (most, banks, None);
            }
        }
    }

    /// The whole panel: ground, screen, banks and keys, and a pressed key's
    /// signal leaving it upward.
    pub(super) fn panel_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let r = self.layout.panel;
        if r.h <= 0.0 {
            return Vec::new();
        }
        let size = self.panel_size();
        let m = Measures::of(size);
        let t = self.theme.clone();
        let mut quads = self.panel_ground(r);
        let keys_top = r.y + m.keys_top;
        let keys_h = r.bottom() - m.bottom - keys_top;
        // The screen (in a narrow window's board instead, where the keys
        // need the panel's whole width: `screen_on_board`).
        // (The player's strip is keys alone, as mock-up A's: its four banks
        // need the width, and the count is under the frame.)
        let mut screen_right = None;
        let x0 = if self.screen_on_board() || (self.side_pane_is_open(SidePane::Player) && size == PanelSize::Strip) {
            r.x + m.margin
        } else {
            let screen = Rect::new(r.x + m.margin, keys_top, m.screen_w(r.w), keys_h);
            screen_right = Some(screen.right());
            if size != PanelSize::Strip {
                let words = self.heading_label("JUST CHANGED");
                let name = self.text(gpu, &words, self.label_face(LOOK_NAME));
                self.put(&mut quads, &name, screen.x + 2.0, r.y + m.name_y, self.label_colour(), 1.0);
                // A maker's mark at the screen's right, where the look has one
                // (omitted when the Less toggle uses that header corner).
                let show_less = self.deck_expanded() && self.mode_hints().is_none() && self.side_pane_mode_groups(None).is_none() && self.actions.bar().banks.is_empty() && !self.actions.bar().hidden;
                if !show_less {
                    if let Some(mark) = self.look().label_words().screen_mark {
                        let shown = self.text(gpu, mark, self.label_face(LOOK_NAME));
                        if shown.w + name.w + 24.0 <= screen.w {
                            self.put(&mut quads, &shown, screen.right() - shown.w - 2.0, r.y + m.name_y, self.label_colour(), 1.0);
                        }
                    }
                }
            }
            let cue = self.status_screen_cue();
            let cue_w = cue.as_deref().map_or(0.0, |c| self.text(gpu, c, LOOK_NAME).w + 10.0);
            let lines = self.screen_lines((screen.w - 2.0 * SCREEN_PAD - cue_w).max(20.0), m.lines);
            quads.extend(self.panel_screen(gpu, screen, &lines, cue.as_deref(), cue_w));
            self.button(screen, Button::StatusScreen);
            screen.right() + m.bank_gap
        };
        // Toggle button on the map: Keys (expand) or Less (collapse).
        // In Strip it sits at the right edge and reserves its width; in Full/Medium
        // it sits in the screen's header row (above keys_top) so it takes 0 px from
        // the expanded banks and never overlaps any keycap.
        let mut right = r.right() - m.margin;
        let on_map = self.mode_hints().is_none() && self.side_pane_mode_groups(None).is_none();
        let show_toggle = on_map && self.actions.bar().banks.is_empty() && !self.actions.bar().hidden;
        if show_toggle {
            let label = if self.deck_expanded() { self.label("LESS") } else { self.label("KEYS") };
            let shown = self.text(gpu, &label, self.label_face(LOOK_NAME));
            let tw = shown.w + 18.0;
            let (tx, ty, th) = if size == PanelSize::Strip {
                let th = 26.0;
                (right - tw, r.y + (r.h - th) / 2.0, th)
            } else {
                let th = 18.0;
                let tx = screen_right.map_or(right - tw, |sr| sr - tw);
                let ty = (r.y + m.name_y - 2.0).min(keys_top - th - 1.0);
                (tx, ty, th)
            };
            let tr = Rect::new(tx, ty, tw, th);
            let hovered = self.bar_hover == Some(Button::ToggleDeck);
            let border = if hovered { t.focus } else { t.ink };
            quads.extend(self.look().word_button(&self.ctx(), tr, hovered, border));
            let ink = if hovered { t.ink_bright } else { t.ink2 };
            self.put(&mut quads, &shown, tr.x + 9.0, tr.y + (tr.h - shown.h) / 2.0, ink, 1.0);
            self.button(tr, Button::ToggleDeck);
            if size == PanelSize::Strip {
                right = tr.x - m.bank_gap;
            }
        }
        // The banks.
        let (rows, banks) = self.plan_banks(gpu, (right - x0).max(0.0), size);
        let key_h = if rows == 1 { m.key_one } else { m.key_two };
        let block = key_h * rows as f32 + m.row_gap * (rows - 1) as f32;
        let ky = keys_top + ((keys_h - block) / 2.0).max(0.0);
        let mut bx = x0;
        for bank in &banks {
            if bx >= right {
                break;
            }
            let well = if size == PanelSize::Strip {
                Rect::new(bx, keys_top - 3.0, bank.w.min(right - bx), keys_h + 6.0)
            } else {
                Rect::new(bx, r.y + m.name_y - 5.0, bank.w.min(right - bx), r.bottom() - m.bottom + 5.0 - (r.y + m.name_y - 5.0))
            };
            quads.extend(self.bank_tab(gpu, well, bank.group.job, &bank.group.tag, size, bank.name_w));
            let mut cx = bx + if size == PanelSize::Strip { 8.0 + bank.name_w } else { m.bank_pad };
            for col in &bank.cols {
                let Col::Keys { items, w } = col;
                if cx + w > right + 0.5 {
                    break;
                }
                for (row, item) in items.iter().enumerate() {
                    let kr = Rect::new(cx, ky + row as f32 * (key_h + m.row_gap), *w, key_h);
                    match item {
                        Item::Btn(b) => quads.extend(self.panel_key(gpu, b, kr, size)),
                        Item::Words(words) => {
                            let shown = self.text(gpu, words, LOOK_WORD);
                            self.put(&mut quads, &shown, kr.x + m.key_pad, kr.y + (kr.h - shown.h) / 2.0, t.ink2, 1.0);
                        }
                        Item::Readout { big, small, .. } => {
                            // Centred in its place: the value, and under it
                            // what it is (the value alone in the strip).
                            let value = self.text(gpu, big, LOOK_READOUT);
                            let under = (size != PanelSize::Strip).then(|| self.text(gpu, small, LOOK_FACE));
                            let tall = value.h + under.as_ref().map_or(0.0, |u| u.h + 2.0);
                            let vy = kr.y + (kr.h - tall) / 2.0;
                            self.put(&mut quads, &value, kr.x + (kr.w - value.w) / 2.0, vy, t.ink_bright, 1.0);
                            if let Some(u) = under {
                                self.put(&mut quads, &u, kr.x + (kr.w - u.w) / 2.0, vy + value.h + 2.0, self.look().bank_ink(&t), 1.0);
                            }
                        }
                    }
                }
                cx += w + m.key_gap;
            }
            bx += bank.w + m.bank_gap;
        }
        self.bar_shown = banks.into_iter().map(|b| b.group).collect();
        // A pressed key's signal leaves the panel upward. The key itself
        // shows the press by sinking; no outline round it (the user's
        // recording, Nov 29 2026: the amber box over the cap read as a fault).
        quads.extend(self.pulse_quads(r));
        quads
    }

    /// One key on the panel: its click targets (the whole cap, or an arrow
    /// pair's two halves, or an unbound action cap), its lift and press, and its cap.
    fn panel_key(&mut self, gpu: &Gpu, b: &Btn, r: Rect, size: PanelSize) -> Vec<Quad> {
        let now = self.frame_now;
        let targets: Vec<(String, Option<caps::Chord>, Rect)> = if b.keys.is_empty() {
            match &b.action {
                Some(action_id) => vec![(action_id.clone(), None, r)],
                None => Vec::new(),
            }
        } else {
            let n = b.keys.len() as f32;
            b.keys
                .iter()
                .enumerate()
                .map(|(i, k)| (k.clone(), caps::chord(k), Rect::new(r.x + r.w * i as f32 / n, r.y, r.w / n, r.h)))
                .collect()
        };
        let mut lift: f32 = 0.0;
        let mut down = false;
        for (label, chord, target) in &targets {
            let id = caps::CapId { bar: caps::Bar::Bottom, label: label.clone() };
            if chord.is_some() || b.action.is_some() {
                self.cap_drawn(&id, *target, now);
            }
            let (l, d) = self.cap_state(&id, chord.as_ref(), now);
            lift = lift.max(l);
            down |= d;
        }
        let state = if b.dim {
            KeyState::Dim
        } else if down {
            KeyState::Pressed
        } else {
            KeyState::Up { lift }
        };
        let under = b.ctrl();
        let cap = KeyCap {
            word: b.word.clone(),
            faces: b.keys.iter().map(|k| face(k, under)).collect(),
            kind: if under { KeyKind::Ctrl } else { KeyKind::Plain },
            state,
            lamp: self.lamp_of(b),
        };
        let quads = self.key_cap(gpu, r, &cap, size);
        for (label, chord, target) in targets {
            if chord.is_some() || b.action.is_some() {
                self.caps.push(caps::Placed {
                    rect: target,
                    id: caps::CapId { bar: caps::Bar::Bottom, label },
                    chord,
                    action: b.action.clone(),
                    dim: b.dim,
                });
            }
        }
        quads
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::caps::{test_scene, Bar};
    use delve_render::shared_gpu::test_gpu as gpu;

    fn bottom_caps(scene: &Scene) -> Vec<caps::Placed> {
        scene.caps.iter().filter(|c| c.id.bar == Bar::Bottom).cloned().collect()
    }

    /// At the user's width every bank is one row; narrower full and medium
    /// panels go to two rows before any key drops; the strip is one row.
    #[test]
    fn one_row_at_2560_two_when_narrower() {
        let Some(gpu) = gpu() else { return };
        let now = Instant::now();
        for (w, h, rows) in [(2560.0, 1400.0, 1), (2560.0, 1100.0, 1), (1440.0, 1100.0, 2), (1440.0, 900.0, 2), (1440.0, 700.0, 1), (1100.0, 900.0, 2), (560.0, 480.0, 1)] {
            let (mut scene, dir) = test_scene("rows", w, h);
            scene.set_deck_expanded(true);
            scene.frame(&gpu, now);
            let caps = bottom_caps(&scene);
            let mut ys: Vec<i32> = caps.iter().map(|c| c.rect.y.round() as i32).collect();
            ys.sort();
            ys.dedup();
            assert_eq!(ys.len(), rows, "{w}x{h}: {rows} row(s) of keys");
            // Every key at 2560. Below it, PAGE's tail, AI's tail, and OPEN's
            // tail (settings, health) drop before VIEW, so VIEW (T and L) shows
            // whole at 1440; MOVE never drops at these sizes. Every dropped key still works.
            if (w, h) == (2560.0, 1400.0) {
                assert_eq!(without_files_cap(&scene.bar_shown), without_files_cap(&scene.bar_groups()), "{w}x{h}: every base key, none dropped");
            }
            if matches!((w, h), (1440.0, 1100.0) | (1440.0, 900.0) | (1100.0, 900.0)) {
                let full = scene.bar_groups();
                let of = |groups: &[BarGroup], job: Job| groups.iter().find(|g| g.job == job).cloned();
                assert_eq!(of(&scene.bar_shown, Job::Move), of(&full, Job::Move), "{w}x{h}: MOVE whole");
                if w == 1440.0 {
                    // (Since 7.6b-3a VIEW holds sides B at every size, and
                    // it drops first: T and L show whole.)
                    // (Like this, N, 10.1c, drops before B.)
                    let tl = |g: Option<BarGroup>| g.map(|g| g.buttons().filter(|b| b.keys != ["B"] && b.keys != ["V"] && b.keys != ["N"]).cloned().collect::<Vec<_>>());
                    assert_eq!(tl(of(&scene.bar_shown, Job::View)), tl(of(&full, Job::View)), "{w}x{h}: T and L whole");
                }
            }
            // Every key inside the panel, and none over another.
            let p = scene.layout.panel;
            for (i, c) in caps.iter().enumerate() {
                assert!(c.rect.x >= p.x && c.rect.right() <= p.right() && c.rect.y >= p.y && c.rect.bottom() <= p.bottom(), "{w}x{h}: {} in the panel", c.id.label);
                for o in &caps[i + 1..] {
                    assert!(!c.rect.overlaps(&o.rect), "{w}x{h}: {} over {}", c.id.label, o.id.label);
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// An arrow pair is one cap split down its middle, each key drawn at
    /// the start of its own half: a click on the ↓ presses ↓.
    /// OPEN's files cap (10.2b-2) shows only where every other key draws
    /// as it would without it: not at 2560 with all five banks whole (it would
    /// take the keys to two rows), nor where keys drop (1440); in a wider
    /// window, with every key, in one row.
    #[test]
    fn the_files_cap_never_moves_the_other_keys() {
        let Some(gpu) = gpu() else { return };
        let now = Instant::now();
        let files = |scene: &Scene| bottom_caps(scene).iter().any(|c| c.id.label == "Ctrl+Shift+F");
        for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
            let (mut scene, _dir) = test_scene("files-cap", w, h);
            scene.set_deck_expanded(true);
            scene.frame(&gpu, now);
            assert!(!files(&scene), "{w}x{h}: no room for it");
        }
        let (mut scene, _dir) = test_scene("files-cap-wide", 3400.0, 1400.0);
        scene.set_deck_expanded(true);
        scene.frame(&gpu, now);
        assert!(files(&scene), "{:?}", bottom_caps(&scene).iter().map(|c| c.id.label.clone()).collect::<Vec<_>>());
        assert_eq!(scene.bar_shown, scene.bar_groups(), "files and pdf fit without moving other keys");
        let mut ys: Vec<i32> = bottom_caps(&scene).iter().map(|c| c.rect.y.round() as i32).collect();
        ys.dedup();
        assert_eq!(ys.len(), 1, "one row");
    }

    #[test]
    fn an_arrow_pair_presses_the_arrow_clicked() {
        let Some(gpu) = gpu() else { return };
        for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (1100.0, 900.0), (560.0, 480.0)] {
            let (mut scene, dir) = test_scene("pair", w, h);
            assert!(scene.toggle_settings());
            scene.frame(&gpu, Instant::now());
            let caps = bottom_caps(&scene);
            let up = caps.iter().find(|c| c.id.label == "↑").unwrap_or_else(|| panic!("{w}: ↑"));
            let down = caps.iter().find(|c| c.id.label == "↓").unwrap_or_else(|| panic!("{w}: ↓"));
            assert_eq!(up.rect.right(), down.rect.x, "{w}: halves side by side");
            assert_eq!(up.rect.w, down.rect.w);
            let m = Measures::of(PanelSize::of(h));
            // Where `key_cap` draws ↓: the start of its half, in it whole.
            let face = scene.text(&gpu, "↓", LOOK_FACE);
            let fx = down.rect.x + m.key_pad;
            assert!(fx >= down.rect.x && fx + face.w <= down.rect.right(), "{w}: ↓ inside its half");
            let (x, y) = (fx + face.w / 2.0, down.rect.y + down.rect.h / 2.0);
            assert_eq!(scene.cap_at(x, y).map(|c| c.id.label.as_str()), Some("↓"), "{w}: a click on ↓");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// In a narrow window with the medium panel, Just changed is on the
    /// board (one line, beside sync); the strip keeps its screen.
    #[test]
    fn a_narrow_window_puts_just_changed_on_the_board() {
        let (mut scene, dir) = test_scene("board", 1100.0, 900.0);
        scene.set_deck_expanded(true);
        assert!(scene.screen_on_board());
        scene.selection = Selection::Cell(Group::Children, 0);
        scene.cycle_label();
        let line = scene.changed_line();
        assert!((line.text.starts_with("JUST CHANGED · ") || line.text.starts_with("Just changed · ")) && line.text.ends_with(" · Ctrl+Z puts it back"), "{}", line.text);
        for (w, h, on) in [(560.0, 480.0, false), (1440.0, 900.0, false), (2560.0, 1400.0, false), (1100.0, 1100.0, true)] {
            scene.resize(w, h, 1.0);
            assert_eq!(scene.screen_on_board(), on, "{w}x{h}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The screen: the newest change, how to put it back, the ones
    /// before; a message wraps over the lines it needs.
    #[test]
    fn the_screen_says_what_just_changed() {
        let (mut scene, dir) = test_scene("screen", 2560.0, 1400.0);
        let lines = scene.screen_lines(300.0, 4);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, "Nothing yet");
        // A change: it, then Ctrl+Z.
        scene.selection = Selection::Cell(Group::Children, 0);
        scene.cycle_label();
        let lines = scene.screen_lines(300.0, 4);
        assert!(lines.len() >= 2, "{lines:?}");
        assert_eq!(lines.last().unwrap().text, "Ctrl+Z puts it back", "{lines:?}");
        // (Wide enough that the line isn't wrapped: a link's label line
        // names both pages, find e.)
        let first = scene.screen_lines(600.0, 4)[0].text.clone();
        // A second change: the first moves down, dimmer.
        scene.cycle_label();
        let lines = scene.screen_lines(600.0, 4);
        assert!(lines.iter().any(|l| l.text == first && l.colour == scene.theme.dim), "{lines:?}");
        // One line: the newest alone.
        assert_eq!(scene.screen_lines(300.0, 1).len(), 1);
        // Undone: saved, not undoable again.
        scene.undo();
        let lines = scene.screen_lines(1000.0, 4);
        assert!(lines[0].text.starts_with("Undid:"), "{lines:?}");
        assert_eq!(lines[1].text, "Saved to the library");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slim_bar_is_default_with_core_page_actions_and_toggle() {
        let Some(gpu) = gpu() else { return };
        let now = Instant::now();
        for (w, h) in [(1280.0, 1408.0), (2560.0, 1400.0)] {
            let (mut scene, _dir) = test_scene("slim-default", w, h);
            assert!(!scene.deck_expanded(), "{w}x{h}: slim by default");
            assert_eq!(scene.layout.panel.h, PanelSize::Strip.height(), "{w}x{h}: 50 px slim panel");
            scene.frame(&gpu, now);
            let caps = bottom_caps(&scene);
            let mut ys: Vec<i32> = caps.iter().map(|c| c.rect.y.round() as i32).collect();
            ys.sort();
            ys.dedup();
            assert_eq!(ys.len(), 1, "{w}x{h}: single row of keys");
            let words: Vec<&str> = scene.bar_shown.iter().flat_map(|g| g.buttons()).map(|b| b.word.as_str()).collect();
            assert_eq!(words, vec!["ask", "agent", "notes", "chat", "debrief"], "{w}x{h}: core this-page actions only");
            let toggle = scene.buttons.iter().find(|(_, b)| *b == Button::ToggleDeck).map(|(r, _)| *r);
            assert!(toggle.is_some(), "{w}x{h}: Keys toggle button drawn");
            let toggle = toggle.unwrap();
            let p = scene.layout.panel;
            assert!(toggle.x >= p.x && toggle.right() <= p.right() && toggle.y >= p.y && toggle.bottom() <= p.bottom(), "{w}x{h}: toggle inside panel");

            scene.press(Button::ToggleDeck, now);
            assert!(scene.deck_expanded(), "{w}x{h}: expanded after toggle");
            assert_eq!(scene.layout.panel.h, PanelSize::of(h).height(), "{w}x{h}: full panel height when expanded");
            scene.frame(&gpu, now);
            assert!(scene.bar_shown.iter().any(|g| g.job == Job::Move), "{w}x{h}: full banks shown when expanded");
            let less = scene.buttons.iter().find(|(_, b)| *b == Button::ToggleDeck).map(|(r, _)| *r).expect("Less toggle drawn");
            for c in bottom_caps(&scene) {
                assert!(!less.overlaps(&c.rect), "{w}x{h}: Less does not overlap cap {}", c.id.label);
            }

            scene.press(Button::ToggleDeck, now);
            assert!(!scene.deck_expanded(), "{w}x{h}: collapsed back");
            assert_eq!(scene.layout.panel.h, PanelSize::Strip.height(), "{w}x{h}: back to 50 px");
        }
        // Short windows (<720 tall) also keep the Keys toggle and can expand to reach all banks.
        for (w, h) in [(560.0, 480.0), (1440.0, 700.0)] {
            let (mut scene, _dir) = test_scene("slim-short", w, h);
            assert!(!scene.deck_expanded());
            scene.frame(&gpu, now);
            assert!(scene.buttons.iter().any(|(_, b)| *b == Button::ToggleDeck), "{w}x{h}: Keys toggle drawn under 720 tall");
            scene.press(Button::ToggleDeck, now);
            scene.frame(&gpu, now);
            assert!(scene.bar_shown.iter().any(|g| g.job == Job::Move), "{w}x{h}: MOVE reachable after expanding");
        }
        // Hidden keys still report refusals in default slim mode.
        let (mut scene, _dir) = test_scene("slim-refusals", 1280.0, 1408.0);
        scene.go(graph::ROOT, now, true);
        assert!(
            scene.refused_cap(&winit::keyboard::Key::Character("-".into()), false, false, false).is_some(),
            "- at Library still refuses in slim mode"
        );
    }

    #[test]
    fn map_header_view_switcher_draws_and_switches_views() {
        let Some(gpu) = gpu() else { return };
        let now = Instant::now();
        let (mut scene, _dir) = test_scene("map-view-switcher", 1280.0, 1408.0);
        scene.frame(&gpu, now);
        let find_btn = |scene: &Scene, view: MapView| {
            scene.buttons.iter().find(|(_, b)| *b == Button::MapView(view)).map(|(r, _)| *r)
        };
        let map_r = find_btn(&scene, MapView::Map).expect("Map segment drawn");
        let tl_r = find_btn(&scene, MapView::Timeline).expect("Timeline segment drawn");
        let lin_r = find_btn(&scene, MapView::Lineage).expect("Lineage segment drawn");
        let die = scene.layout.die;
        for (name, r) in [("Map", map_r), ("Timeline", tl_r), ("Lineage", lin_r)] {
            assert!(r.x >= die.x && r.right() <= die.right() && r.y >= die.y && r.bottom() <= die.bottom(), "{name} inside die");
            for (_, crumb) in &scene.crumbs {
                assert!(!r.overlaps(crumb), "{name} does not overlap breadcrumb");
            }
            assert!(!r.overlaps(&scene.layout.hub), "{name} does not overlap hub");
        }
        assert!(map_r.right() <= tl_r.x + 1.0 && tl_r.right() <= lin_r.x + 1.0, "ordered Map | Timeline | Lineage");
        // Clicking Timeline and Lineage invokes their handlers (opening or refusing cleanly).
        scene.press(Button::MapView(MapView::Timeline), now);
        assert!(scene.timeline_view().is_some() || scene.said.is_some(), "Timeline click acts");
        scene.said = None;
        if scene.timeline_view().is_some() {
            scene.toggle_timeline(now);
        }
        scene.press(Button::MapView(MapView::Lineage), now);
        assert!(scene.lineage_view().is_some() || scene.said.is_some(), "Lineage click acts");

        // Compact narrow window hides the switcher cleanly (no MapView buttons).
        let (mut narrow, _dir2) = test_scene("map-view-narrow", 560.0, 480.0);
        narrow.frame(&gpu, now);
        assert!(find_btn(&narrow, MapView::Map).is_none(), "560x480: switcher hidden cleanly");

        // Two-way switching on a real timeline: switcher stays visible over Timeline and Map closes it.
        let tl_dir = delve::testdir::TestDir::unmade("switcher-two-way");
        delve::timeline::write_fixture(&tl_dir).unwrap();
        let mut tl_scene = Scene::new(tl_dir.to_path_buf());
        tl_scene.motion = false;
        tl_scene.resize(2560.0, 1400.0, 1.0);
        tl_scene.go("q", now, true);
        tl_scene.press(Button::MapView(MapView::Timeline), now);
        assert!(tl_scene.timeline_view().is_some(), "Timeline opened via switcher");
        tl_scene.frame(&gpu, now);
        assert!(find_btn(&tl_scene, MapView::Map).is_some(), "Map segment drawn over Timeline");
        tl_scene.press(Button::MapView(MapView::Map), now);
        assert!(tl_scene.timeline_view().is_none(), "Map segment closes Timeline");
        tl_scene.frame(&gpu, now);
        assert_eq!(tl_scene.layout.panel.h, PanelSize::Strip.height(), "Back to slim panel on map");
    }

    /// Test 11 (K6): plan_bank emits no CTRL divider columns for any map or mode bank,
    /// while Ctrl caps keep their `^` prefix and stay grouped at the end of each bank.
    #[test]
    fn k6_no_ctrl_dividers_emitted_and_ctrl_caps_stay_at_end() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, _dir) = test_scene("k6-no-dividers", 2560.0, 1400.0);
        scene.set_deck_expanded(true);
        let map_groups = scene.bar_groups();
        let mode_groups = [
            super::bar::mode_group("CHAT", "Enter sends · Ctrl+J closes the chat"),
            super::bar::mode_group("FIND", "↑↓ choose · Enter opens · Esc closes · Ctrl+K toggles"),
        ];
        for g in map_groups.iter().chain(mode_groups.iter()) {
            // Ctrl buttons stay grouped at the end of each bank and keep `^` face prefix.
            let mut seen_ctrl = false;
            for b in g.buttons() {
                if b.ctrl() {
                    seen_ctrl = true;
                    assert!(
                        b.keys.iter().all(|k| face(k, false).starts_with('^')),
                        "{}: Ctrl cap {:?} must keep ^ prefix",
                        g.tag,
                        b.keys
                    );
                } else {
                    assert!(!seen_ctrl, "{}: plain cap {} must precede Ctrl caps", g.tag, b.word);
                }
            }
            for size in [PanelSize::Full, PanelSize::Medium, PanelSize::Strip] {
                for rows in [1, 2] {
                    let bank = scene.plan_bank(&gpu, g, rows, size);
                    assert!(
                        bank.cols.iter().all(|c| matches!(c, Col::Keys { .. })),
                        "{} ({size:?}, rows={rows}): plan_bank must emit no Col::Divider",
                        g.tag
                    );
                }
            }
        }
    }

    #[test]
    fn k4_ai_tab_colour_is_agent_violet_in_both_palettes() {
        let (scene, _dir) = test_scene("k4-ai-tab-colour", 2560.0, 1400.0);
        let groups = scene.map_groups();
        let ai = groups.iter().find(|g| g.tag == "AI").expect("AI bank must exist on map bar");
        for theme in [Theme::dark(), Theme::light()] {
            assert_eq!(
                tab_colour(ai.job, &theme),
                theme.agent,
                "{:?}: AI tab colour must equal theme.agent",
                theme.palette
            );
        }
    }
}
