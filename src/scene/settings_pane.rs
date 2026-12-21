//! The settings pane: Ctrl+, opens it in the notes'
//! place, like the chat (Ctrl+J) and an agent's answer (Ctrl+Shift+A).
//! Nine rows: the ripple's style, its strength, the idle pulse (the same
//! switch as P), the window's style (Nov 27 2026, the same as
//! Ctrl+Shift+S), the theme (Nov 30 2026, `themes.rs`: every theme file,
//! with the shown one's failing contrast pairs and the files that didn't
//! load), the cost shown (Nov 27 2026, `scene/cost.rs`), and the
//! UI and reading text sizes (Nov 29 2026, the same as Ctrl+Shift+= and
//! Ctrl+=, `scene/sizes.rs`), and agent pages folded or shown (Nov 29
//! 2026, the same as A, `scene/fold.rs`). Up and Down choose a row; Left and Right step its
//! value, Enter goes round; a click on a value picks it. Every change takes
//! effect at once and is kept at once (`settings.rs`). Esc or Ctrl+,
//! closes it and the notes come back.
//!
//! While it's open it has the keys: nothing goes on to the map or opens a
//! box behind it. It doesn't open over a box, a model list or the menu,
//! and like an answer it won't throw away a chat with something said in it.

use winit::keyboard::{Key, NamedKey};

use super::{Button, Scene};
use crate::gpu::{Gpu, Quad};
use crate::looks;
use crate::plex::Rect;
use super::sizes::Which;
use crate::settings::{ConnectorsSetting, Strength, Style, SIZES};
use crate::text::Look;

/// The heading and the hints.
const LOOK_HEAD: Look = Look::data(13.0).bold();
const LOOK_HINT: Look = Look::data(12.0);
/// A row's name.
const LOOK_NAME: Look = Look::read(16.0);
/// The values, as chips.
const LOOK_VALUE: Look = Look::data(13.0);
/// What the row does, under it.
const LOOK_ABOUT: Look = Look::read(13.0);

/// The rows, in order (all motion controls grouped at the top).
pub const ROWS: usize = 16;
/// Master switch for every animation in Delve.
const ANIMATIONS: usize = 0;
/// Page zoom, timeline/lineage swaps, arrival ring, trail slide, overflow nudge.
const TRANSITIONS: usize = 1;
/// Selection glide, hover/source/bar-preview/preview-pane/Find/lens fades, cap lifts, switch slide.
const HOVER_MOTION: usize = 2;
/// Bar signals, trace draw-in, relabel, review fill, fold/hot glow.
const SIGNALS_TRACES: usize = 3;
/// Rolling digit drums and status/header line rolls.
const ROLLING_COUNTERS: usize = 4;
/// Blinking lights (running register, NEW, sync) and moving agent dashes.
const BLINKS_PULSES: usize = 5;
const RIPPLE: usize = 6;
const STRENGTH: usize = 7;
const PULSE: usize = 8;
/// The window's style (`looks::Style`).
const LOOK: usize = 9;
/// The theme (Nov 30 2026, `themes.rs`): every theme file by name, with
/// the shown one's contrast failures and the files that didn't load.
const THEME: usize = 10;
/// Connector routing override (`settings::ConnectorsSetting`): follow theme,
/// or force curved or orthogonal connectors in Default look.
const CONNECTORS: usize = 11;
/// The estimated model cost shown (`scene/cost.rs`), on or off.
const COST: usize = 12;
/// The two text sizes (Nov 29 2026, `sizes.rs`), 80% to 160%.
const UI_SIZE: usize = 13;
const READING_SIZE: usize = 14;
/// Agent pages folded on long buses, or shown (Nov 29 2026, `fold.rs`;
/// the same as A on the map).
const AGENTS: usize = 15;
/// The most problem lines the Theme row shows (then how many more).
const THEME_LINES: usize = 3;
/// The size rows' values, as their chips say them (`settings::SIZES`).
const SIZE_WORDS: [&str; 9] = ["80%", "90%", "100%", "110%", "120%", "130%", "140%", "150%", "160%"];

/// How far the wheel's one notch scrolls the rows, and Page Up/Down.
const WHEEL_STEP: f32 = 48.0;
const PAGE_STEP: f32 = 240.0;

/// The pane while it's open: the row with the keys, and how far its rows
/// are scrolled (Nov 29 2026: at a large UI size they can be taller than
/// the pane). The scroll answers the wheel, Page Up/Down, and a new
/// chosen row (kept in view on the next frame); nothing scrolls on its own.
#[derive(Debug, Clone, Default)]
pub struct Pane {
    pub row: usize,
    /// Logical pixels scrolled down, 0 to `scroll_max`.
    pub scroll: f32,
    /// How far the rows can scroll, as last drawn (0 when they all fit).
    pub scroll_max: f32,
    /// The chosen row changed: the next frame scrolls it into view.
    pub follow: bool,
}

impl Pane {
    /// Row `row` chosen, and kept in view.
    fn choose(&mut self, row: usize) {
        self.row = row.min(ROWS - 1);
        self.follow = true;
    }

    /// The scroll for rows at `tops` with `heights`, in a list `room`
    /// high: clamped, and (after a new chosen row) moved just enough to
    /// show it whole, or its top when it's taller than the list.
    fn fit_scroll(&mut self, tops: &[f32], heights: &[f32], total: f32, room: f32) {
        self.scroll_max = (total - room).max(0.0);
        if std::mem::take(&mut self.follow) {
            if let (Some(top), Some(h)) = (tops.get(self.row), heights.get(self.row)) {
                if top + h > self.scroll + room {
                    self.scroll = top + h - room;
                }
                if *top < self.scroll {
                    self.scroll = *top;
                }
            }
        }
        self.scroll = self.scroll.clamp(0.0, self.scroll_max);
    }
}

impl Scene {
    pub fn settings_open(&self) -> bool {
        self.settings_pane.is_some()
    }

    /// Ctrl+,: opens the pane, or closes it. False when it couldn't open.
    pub fn toggle_settings(&mut self) -> bool {
        if self.settings_pane.is_some() {
            self.close_settings();
            return true;
        }
        self.open_settings()
    }

    /// Opens the pane in the notes' place, as an answer opens: not over a
    /// box, a model list or the menu; the chat goes if nothing was said in
    /// it (a reply on its way, or a conversation, refuses so nothing is
    /// lost); an answer goes (its card brings it back); text being written
    /// is saved first; the keys come off the notes.
    pub fn open_settings(&mut self) -> bool {
        if self.modal_refuses_panes() {
            return false;
        }
        if self.chat_waiting() {
            self.say("The chat is still answering: Esc stops it, or wait, then open the settings".into(), true);
            return false;
        }
        if self.chat.as_ref().is_some_and(|p| !p.chat.turns.is_empty()) {
            self.say("The chat is open: close it first (Ctrl+J), then open the settings".into(), true);
            return false;
        }
        if !self.end_edit() {
            return false;
        }
        if self.chat.is_some() {
            self.toggle_chat();
        }
        self.close_properties_under_pane();
        self.close_studio();
        self.close_debrief();
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        self.health = None;
        self.close_files();
        self.close_doc_panes();
        self.player_gives_way();
        self.keys_to_map();
        self.settings_pane = Some(Pane::default());
        self.ripples.clear();
        self.relayout();
        true
    }

    /// Esc or Ctrl+,: the notes come back.
    pub fn close_settings(&mut self) {
        if self.settings_pane.take().is_some() {
            self.notes = None;
            self.relayout();
        }
    }

    /// A key while the pane is open; it takes them all (nothing goes on to
    /// the map or opens a box). P still turns the idle pulse, as its row.
    pub fn settings_key(&mut self, key: &Key, ctrl: bool, alt: bool) {
        let Some(pane) = self.settings_pane.as_mut() else { return };
        match key {
            Key::Named(NamedKey::Escape) => self.close_settings(),
            Key::Named(NamedKey::ArrowUp) => pane.choose(pane.row.saturating_sub(1)),
            Key::Named(NamedKey::ArrowDown) => pane.choose(pane.row + 1),
            Key::Named(NamedKey::PageUp) => self.settings_scroll(-PAGE_STEP),
            Key::Named(NamedKey::PageDown) => self.settings_scroll(PAGE_STEP),
            // The size rows step as their keys do, and say so at the ends.
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) => {
                // The row may grow (a size step): it stays in view.
                pane.follow = true;
                let (row, by) = (pane.row, if matches!(key, Key::Named(NamedKey::ArrowLeft)) { -1 } else { 1 });
                match row {
                    UI_SIZE => self.step_text_size(Which::Ui, by),
                    READING_SIZE => self.step_text_size(Which::Reading, by),
                    _ => self.settings_step(row, by, false),
                }
            }
            Key::Named(NamedKey::Enter) => {
                let row = pane.row;
                self.settings_step(row, 1, true);
            }
            // A, as on the map: agent pages shown or folded.
            Key::Character(c) if !ctrl && !alt && c.eq_ignore_ascii_case("a") => {
                pane.choose(AGENTS);
                self.toggle_agent_pages();
            }
            _ => {}
        }
    }

    /// How many values row `row` has, and which is on now.
    fn settings_value(&self, row: usize) -> (usize, usize) {
        let s = &self.settings;
        match row {
            ANIMATIONS => (2, usize::from(s.animations)),
            TRANSITIONS => (2, usize::from(s.transitions)),
            HOVER_MOTION => (2, usize::from(s.hover_motion)),
            SIGNALS_TRACES => (2, usize::from(s.signals_traces)),
            ROLLING_COUNTERS => (2, usize::from(s.rolling_counters)),
            BLINKS_PULSES => (2, usize::from(s.blinks_pulses)),
            RIPPLE => (Style::ALL.len(), Style::ALL.iter().position(|v| *v == s.ripple).unwrap_or(0)),
            STRENGTH => (Strength::ALL.len(), Strength::ALL.iter().position(|v| *v == s.strength).unwrap_or(0)),
            PULSE => (2, usize::from(s.idle_pulse)),
            LOOK => (looks::Style::ALL.len(), looks::Style::ALL.iter().position(|v| *v == s.style).unwrap_or(0)),
            THEME => {
                let names = self.themes.drawable();
                (names.len(), names.iter().position(|n| *n == self.theme.name).unwrap_or(0))
            }
            CONNECTORS => (ConnectorsSetting::ALL.len(), ConnectorsSetting::ALL.iter().position(|v| *v == s.connectors).unwrap_or(0)),
            COST => (2, usize::from(s.cost)),
            UI_SIZE => (SIZES.len(), SIZES.iter().position(|v| *v == s.ui_size).unwrap_or(2)),
            READING_SIZE => (SIZES.len(), SIZES.iter().position(|v| *v == s.reading_size).unwrap_or(2)),
            AGENTS => (2, usize::from(s.agent_pages)),
            _ => (2, 0),
        }
    }

    /// Steps row `row`'s value by `by`: stops at the ends, or goes round
    /// (Enter).
    fn settings_step(&mut self, row: usize, by: i32, round: bool) {
        let (n, at) = self.settings_value(row);
        let next = at as i32 + by;
        let next = if round { next.rem_euclid(n as i32) } else { next.clamp(0, n as i32 - 1) } as usize;
        if next != at {
            self.settings_pick(row, next);
        }
    }

    /// Row `row` set to its value `value` (a click, or a step): at once,
    /// and kept.
    pub(super) fn settings_pick(&mut self, row: usize, value: usize) {
        if let Some(pane) = self.settings_pane.as_mut() {
            pane.choose(row);
        }
        let (_, at) = self.settings_value(row);
        if value == at {
            return;
        }
        match row {
            ANIMATIONS => {
                let on = value == 1;
                self.settings.animations = on;
                if !on {
                    self.clear_active_animations();
                    self.keep_settings_still("Animations off · every animation cuts", true);
                } else {
                    self.keep_settings("Animations on");
                }
            }
            TRANSITIONS => {
                let on = value == 1;
                self.settings.transitions = on;
                if !on {
                    self.clear_transition_animations();
                }
                self.keep_settings(if on { "Transitions on" } else { "Transitions off · zoom, swaps and arrival cut" });
            }
            HOVER_MOTION => {
                let on = value == 1;
                self.settings.hover_motion = on;
                if !on {
                    self.clear_hover_animations();
                }
                self.keep_settings(if on { "Selection & hover motion on" } else { "Selection & hover motion off · highlights cut" });
            }
            SIGNALS_TRACES => {
                let on = value == 1;
                self.settings.signals_traces = on;
                if !on {
                    self.clear_signal_animations();
                }
                self.keep_settings(if on { "Signals & traces on" } else { "Signals & traces off" });
            }
            ROLLING_COUNTERS => {
                let on = value == 1;
                self.settings.rolling_counters = on;
                self.keep_settings(if on { "Rolling counters on" } else { "Rolling counters off · numbers change at once" });
            }
            BLINKS_PULSES => {
                let on = value == 1;
                self.settings.blinks_pulses = on;
                self.keep_settings(if on { "Blinks & pulses on" } else { "Blinks & pulses off · lights stay steady" });
            }
            RIPPLE => {
                let Some(style) = Style::ALL.get(value).copied() else { return };
                self.settings.ripple = style;
                self.ripples.clear();
                let word = match style {
                    Style::Off => "Ripple off",
                    Style::Ripple => "Ripple: rings spread from the pointer",
                    Style::Wake => "Ripple: wake, the dots lift round the pointer",
                    Style::Both => "Ripple: rings and wake, softer",
                };
                if style != Style::Off && !self.theme.shape.dot_grid {
                    self.keep_settings(&format!("{word} · this theme has no dot grid, so none shows (Theme, Alt+1)"));
                } else {
                    self.keep_settings(word);
                }
            }
            STRENGTH => {
                let Some(strength) = Strength::ALL.get(value).copied() else { return };
                self.settings.strength = strength;
                let word = format!("Ripple strength: {}", title(strength.word()));
                self.keep_settings(&word);
            }
            PULSE => self.toggle_idle_pulse(),
            LOOK => {
                let Some(style) = looks::Style::ALL.get(value).copied() else { return };
                self.set_style(style);
            }
            THEME => {
                let Some(name) = self.themes.drawable().get(value).map(|n| n.to_string()) else { return };
                self.pick_theme(&name);
            }
            CONNECTORS => {
                let Some(connectors) = ConnectorsSetting::ALL.get(value).copied() else { return };
                self.set_connectors(connectors);
            }
            COST => {
                self.settings.cost = value == 1;
                self.cost_refresh();
                self.keep_settings_still(if self.settings.cost { "Cost shown: the estimated model cost so far" } else { "Cost hidden (the ledger is still written)" }, true);
            }
            // The same as the size keys (`sizes.rs`).
            UI_SIZE => {
                let Some(size) = SIZES.get(value).copied() else { return };
                self.set_text_size(Which::Ui, size);
            }
            READING_SIZE => {
                let Some(size) = SIZES.get(value).copied() else { return };
                self.set_text_size(Which::Reading, size);
            }
            AGENTS => self.toggle_agent_pages(),
            _ => {}
        }
    }

    fn clear_transition_animations(&mut self) {
        self.zoom = None;
        self.trail.slides.clear();
        self.nudges.clear();
        self.cover_marks.swapped = None;
        self.cover_marks.timeline_swap = None;
        if !self.signals_traces_on() || self.runs_hot().is_none() {
            self.arrived = None;
        }
    }

    fn clear_hover_animations(&mut self) {
        let now = crate::clock::now();
        let hover = self.hover_lit.wanted().copied();
        self.hover_lit.set(hover, now, false);
        let via = self.via_lit.wanted().copied();
        self.via_lit.set(via, now, false);
        let source = self.source_lit.wanted().copied();
        self.source_lit.set(source, now, false);
        let keyed = self.source_keyed.wanted().copied();
        self.source_keyed.set(keyed, now, false);
        let find = self.find_lit.wanted().cloned();
        self.find_lit.set(find, now, false);
        let cap = self.cap_pointer.clone();
        self.cap_hover.set(cap.as_ref(), now, false);
        let peek = self.peek.wanted().map(str::to_string);
        self.peek.set(peek, now, false);
        self.glide = None;
        self.lens_change = None;
        self.line_slid = None;
        self.cap_input.tapped = None;
        self.preview.since = None;
    }

    fn clear_signal_animations(&mut self) {
        self.pulse = None;
        self.drawing_in.clear();
        self.relabels.clear();
        self.review_filled.clear();
        self.connects_from = None;
    }

    fn clear_active_animations(&mut self) {
        self.ripples.clear();
        self.arrived = None;
        self.clear_transition_animations();
        self.clear_hover_animations();
        self.clear_signal_animations();
    }

    /// `delve shot --settings --set NAME=VALUE`: one setting changed in
    /// memory (never written), with its row chosen.
    pub fn shot_setting(&mut self, pair: &str) -> Result<(), String> {
        let (name, value) = pair.split_once('=').ok_or(format!("--set needs NAME=VALUE (animations, transitions, hover-motion, signals-traces, rolling-counters, blinks-pulses, ripple, strength, pulse, style, connectors, cost, agents, folded, row, motion=off), not '{pair}'"))?;
        let value = value.trim().to_ascii_lowercase();
        let on_off = |name: &str, value: &str| match value {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(format!("--set {name}= takes on or off, not '{value}'")),
        };
        let row = match name.trim() {
            "animations" => {
                self.settings.animations = on_off("animations", &value)?;
                ANIMATIONS
            }
            "transitions" => {
                self.settings.transitions = on_off("transitions", &value)?;
                TRANSITIONS
            }
            "hover-motion" => {
                self.settings.hover_motion = on_off("hover-motion", &value)?;
                HOVER_MOTION
            }
            "signals-traces" => {
                self.settings.signals_traces = on_off("signals-traces", &value)?;
                SIGNALS_TRACES
            }
            "rolling-counters" => {
                self.settings.rolling_counters = on_off("rolling-counters", &value)?;
                ROLLING_COUNTERS
            }
            "blinks-pulses" => {
                self.settings.blinks_pulses = on_off("blinks-pulses", &value)?;
                BLINKS_PULSES
            }
            "ripple" => {
                self.settings.ripple = Style::ALL.into_iter().find(|s| s.word() == value).ok_or(format!("--set ripple= takes off, ripple, wake or both, not '{value}'"))?;
                RIPPLE
            }
            "style" => {
                let words: Vec<_> = looks::Style::ALL.iter().map(|s| s.word()).collect();
                let style = looks::Style::parse(&value).ok_or(format!("--set style= takes {}, not '{value}'", words.join(", ")))?;
                self.settings.style = style;
                // A dark-only look has no light picture to take.
                if self.look().palette(self.palette).is_none() {
                    return Err(format!("{} has no {:?} palette: leave out --palette", style.name(), self.palette));
                }
                self.apply_style();
                LOOK
            }
            "connectors" => {
                let c = ConnectorsSetting::ALL.into_iter().find(|v| v.word() == value).ok_or(format!("--set connectors= takes theme, curved or orthogonal, not '{value}'"))?;
                self.settings.connectors = c;
                self.apply_style();
                CONNECTORS
            }
            "strength" => {
                self.settings.strength = Strength::ALL.into_iter().find(|s| s.word() == value).ok_or(format!("--set strength= takes faint, medium or strong, not '{value}'"))?;
                STRENGTH
            }
            "pulse" => {
                self.settings.idle_pulse = match value.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("--set pulse= takes on or off, not '{value}'")),
                };
                PULSE
            }
            // LINE or LOCAL (`line.rs`), in memory only: the top bar's
            // switch and the dimmed keys. (No row of its own: the switch
            // is on the top bar.)
            "line" => {
                self.settings.local = match value.as_str() {
                    "local" => true,
                    "line" => false,
                    _ => return Err(format!("--set line= takes line or local, not '{value}'")),
                };
                return Ok(());
            }
            // The cost shown, from a made-up ledger (`shot_cost`).
            "cost" => {
                let on = match value.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return Err(format!("--set cost= takes on or off, not '{value}'")),
                };
                self.shot_cost(on);
                COST
            }
            // Agent pages folded on long buses, or shown (`fold.rs`).
            "agents" => {
                let shown = match value.as_str() {
                    "shown" => true,
                    "folded" => false,
                    _ => return Err(format!("--set agents= takes folded or shown, not '{value}'")),
                };
                if shown != self.settings.agent_pages {
                    let selected = self.selected_id(self.selection).map(|id| (self.selection, id));
                    self.settings.agent_pages = shown;
                    self.relayout();
                    if let Some((crate::plex::Selection::Cell(group, _), id)) = selected {
                        self.selection = crate::plex::Selection::Center;
                        self.select(group, &id);
                    }
                }
                AGENTS
            }
            // The desktop's animations off, as GNOME would say (shots only).
            "motion" if value == "off" => {
                self.motion = false;
                return Ok(());
            }
            // Side-column sections folded to their title (`buses`, `dupes`,
            // `orphans`, `topics`, `board`, comma-separated, or `none`).
            "folded" => {
                let words: Vec<_> = crate::settings::Fold::ALL.iter().map(|f| f.word()).collect();
                self.settings.folded = crate::settings::Folded::parse(&value).ok_or(format!("--set folded= takes none or {}, comma-separated, not '{value}'", words.join(", ")))?;
                self.relayout();
                return Ok(());
            }
            // The chosen row by its number (1 to 7) or "last", scrolled
            // into view (shots of a pane taller than its place).
            "row" => {
                let row = if value == "last" { ROWS } else { value.parse::<usize>().ok().filter(|n| (1..=ROWS).contains(n)).ok_or(format!("--set row= takes 1 to {ROWS} or last, not '{value}'"))? };
                row - 1
            }
            other => return Err(format!("--set knows animations, transitions, hover-motion, signals-traces, rolling-counters, blinks-pulses, ripple, strength, pulse, style, connectors, cost, agents, folded, row and motion=off, not '{other}={value}'")),
        };
        if let Some(pane) = self.settings_pane.as_mut() {
            pane.choose(row);
        }
        Ok(())
    }

    /// `shot --saved`: the settings and palette kept in `state` (Delve's
    /// state folder: `settings`, `palette`), read only, as the window
    /// opens with them. The cost stays off: a shot shows no real figures.
    pub fn shot_saved(&mut self, state: &std::path::Path) {
        self.settings = crate::settings::read(&state.join("settings"), &state.join("pulse"));
        self.settings.cost = false;
        self.palette = crate::theme::read_palette(&state.join("palette"));
        self.apply_style();
        self.apply_sizes();
        self.relayout();
    }

    /// The wheel over the pane, Page Up/Down: down is > 0. It leaves the
    /// chosen row where it is (it may scroll out of view).
    pub fn settings_scroll(&mut self, by: f32) {
        if let Some(pane) = self.settings_pane.as_mut() {
            pane.follow = false;
            pane.scroll = (pane.scroll + by).clamp(0.0, pane.scroll_max);
        }
    }

    /// One wheel notch's scroll, for `scroll_at`.
    pub(super) fn settings_wheel(&mut self, lines: f32) {
        self.settings_scroll(lines * WHEEL_STEP);
    }

    /// The pane in the notes' place: SETTINGS, then each row's name with
    /// its values as chips (the one on lit, the rest dimmed), what it does
    /// under it, and the chosen row marked with an edge.
    pub(super) fn settings_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let t = self.theme.clone();
        let s = self.scale;
        let r = self.layout.notes;
        let (look, c) = (self.look(), self.ctx());
        let mut quads = look.pane(&c, r);
        self.note_links.clear();
        self.source_rows.clear();
        let Some(chosen) = self.settings_pane.as_ref().map(|p| p.row) else { return quads };
        let pad = if r.w >= 600.0 { 28.0 } else { 16.0 };
        let (x, w) = (r.x + pad, (r.w - pad * 2.0).max(60.0));
        let mut y = r.y + 12.0;
        let head_face = self.label_face(LOOK_HEAD);
        let hint_face = self.label_face(LOOK_HINT);
        let value_face = self.label_face(LOOK_VALUE);
        let head = self.text(gpu, "SETTINGS", head_face);
        self.put(&mut quads, &head, x, y, t.ink2, 1.0);
        let head_y = y;
        y += head.h + 8.0;
        self.solid(&mut quads, Rect::new(x, y, w, 1.0), t.rule, 1.0);
        // The rows scroll in the list under the rule (Nov 29 2026), clipped
        // to it, the pane's own edge left whole.
        let list = Rect::new(r.x, y + 4.0, r.w, (r.bottom() - 4.0 - (y + 4.0)).max(0.0));
        y += 8.0;
        let first_y = y - list.y;
        let still = !self.motion;
        let master_off = !still && !self.settings.animations;
        // One style for now (Nov 30 2026): its row says so, in every size
        // of pane.
        let one_style = (looks::Style::ALL.len() == 1).then_some(looks::ONE_STYLE);
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<String>>();
        let rows: [(&str, Vec<String>, String); ROWS] = [
            ("Animations", words(&["off", "on"]), "All animations in Delve. Off keeps your choices below.".into()),
            ("Transitions", words(&["off", "on"]), "Page zoom, view swaps, arrival ring, trail slide, nudge.".into()),
            ("Selection & hover", words(&["off", "on"]), "Selection glide, hover/Find/lens/preview fades, caps.".into()),
            ("Signals & traces", words(&["off", "on"]), "Bar signals, trace draw-in, relabel, fill, fold/hot glow.".into()),
            ("Rolling counters", words(&["off", "on"]), "Digit drums and status lines rolling on change.".into()),
            ("Blinks & pulses", words(&["off", "on"]), "Blinking lights (running, NEW, sync) and agent dashes.".into()),
            ("Ripple style", Style::ALL.iter().map(|v| v.word().to_string()).collect(), "The empty die: rings, or the dots near it lift.".into()),
            ("Ripple strength", Strength::ALL.iter().map(|v| v.word().to_string()).collect(), "How far the dots brighten toward the blue.".into()),
            ("Idle pulse", words(&["off", "on"]), "Buses breathe while Delve has the keys.".into()),
            ("Style", looks::Style::ALL.iter().map(|v| v.name().to_string()).collect(), style_about()),
            ("Theme", self.themes.drawable().into_iter().map(str::to_string).collect(), "Colours, effects, fonts. Ctrl+Shift+T: light/dark.".into()),
            ("Connectors", ConnectorsSetting::ALL.iter().map(|v| v.word().to_string()).collect(), "Follow the theme, or force curved or orthogonal connectors in Default look.".into()),
            ("Cost", words(&["off", "on"]), "Est. at list price, not billed: top bar, runs, chat.".into()),
            ("UI size", words(&SIZE_WORDS), "Bars, cards, panels, menus, boxes and their text.".into()),
            ("Reading size", words(&SIZE_WORDS), "The notes, the preview, the chat, the debrief and the run log.".into()),
            ("Agent pages", words(&["folded", "shown"]), "Unaccepted agent pages on long buses. A does the same.".into()),
        ];
        // The Theme row's lines over what it does, in every size of pane:
        // the shown theme's failing contrast pairs, then the theme files
        // that didn't load (or loaded with a warning).
        let theme_lines = self.theme_row_lines();
        let chip_h = 22.0;
        let chip_pad = 14.0;
        let chip_gap = 4.0;
        let chip_row_gap = 3.0;
        let short = r.h < 300.0;
        let mut gap = if short { 8.0 } else { 14.0 };
        // Each row measured as it's drawn below, so the chosen row can be
        // scrolled into view whole.
        let line_h = self.text(gpu, "Ag", LOOK_ABOUT).h + 1.0;
        let mut heights = Vec::with_capacity(ROWS);
        for (row, (name, values, about)) in rows.iter().enumerate() {
            let name_shown = self.text(gpu, name, LOOK_NAME);
            let widths: Vec<f32> = values.iter().map(|v| self.text(gpu, &v.to_uppercase(), value_face).w + chip_pad).collect();
            let chips_w = widths.iter().sum::<f32>() + chip_gap * widths.len().saturating_sub(1) as f32;
            let beside = name_shown.w + 18.0 + chips_w <= w - 10.0;
            let mut h = if beside { 0.0 } else { name_shown.h + chip_row_gap };
            let mut cx = x + 10.0;
            for (value, chip_w) in widths.iter().enumerate() {
                if !beside && value > 0 && cx + chip_w > x + w {
                    (cx, h) = (x + 10.0, h + chip_h + chip_row_gap);
                }
                cx += chip_w + chip_gap;
            }
            h += chip_h + chip_row_gap;
            let mut lines = usize::from((still || master_off) && row == ANIMATIONS) + usize::from(one_style.is_some() && row == LOOK) + self.size_row_wrapped(row, w - 10.0).len();
            if row == THEME {
                lines += theme_lines.iter().map(|(l, _)| self.text.wrap(l, self.px(LOOK_ABOUT), (w - 10.0) * s, 3).len()).sum::<usize>();
            }
            if !short {
                lines += self.text.wrap(about, self.px(LOOK_ABOUT), (w - 10.0) * s, 2).len();
            }
            heights.push(h + lines as f32 * line_h);
        }
        // The gap between rows closes up (14 down to 4) before the rows
        // scroll, so as many rows as possible fit before scrolling.
        let bare = first_y + heights.iter().sum::<f32>() + 4.0;
        let room = (list.h - bare) / (ROWS - 1) as f32;
        gap = room.floor().clamp(4.0, gap);
        let heights: Vec<f32> = heights.iter().map(|h| h + gap).collect();
        // Where each row starts in the list, and how tall they are together
        // (the last row's gap, past its edge, isn't needed to show it).
        let tops: Vec<f32> = heights.iter().scan(first_y, |at, h| Some(std::mem::replace(at, *at + h))).collect();
        let total = first_y + heights.iter().sum::<f32>() - gap + 4.0;
        let Some(pane) = self.settings_pane.as_mut() else { return quads };
        pane.fit_scroll(&tops, &heights, total, list.h);
        let (scroll, scroll_max) = (pane.scroll, pane.scroll_max);
        let (more_above, more_below) = (scroll > 0.5, scroll < scroll_max - 0.5);
        // Top right: how to close, or (scrolled) that rows are above, as
        // the chat says its earlier lines are.
        let right = self.text(gpu, if more_above { "MORE ABOVE · WHEEL" } else { "Esc closes" }, hint_face);
        if head.w + 16.0 + right.w <= w {
            self.put(&mut quads, &right, x + w - right.w, head_y + (head.h - right.h) / 2.0, t.dim, 1.0);
        }
        // The rows, drawn in a list of their own and clipped to it. Their
        // chips are buttons only where they show whole.
        let mut drawn = Vec::new();
        let buttons_from = self.buttons.len();
        y -= scroll;
        for (row, (name, values, about)) in rows.into_iter().enumerate() {
            let mut quads = std::mem::take(&mut drawn);
            let top = y;
            let (_, on) = self.settings_value(row);
            let lit = row == chosen;
            let name_shown = self.text(gpu, name, LOOK_NAME);
            // The chips: on one line beside the name when they fit, else under it.
            let shown: Vec<_> = values.iter().map(|v| self.text(gpu, &v.to_uppercase(), value_face)).collect();
            let chips_w: f32 = shown.iter().map(|v| v.w + chip_pad).sum::<f32>() + chip_gap * shown.len().saturating_sub(1) as f32;
            let beside = name_shown.w + 18.0 + chips_w <= w - 10.0;
            let name_y = if beside { y + (chip_h - name_shown.h) / 2.0 } else { y };
            let sub_paused = (still || master_off) && (TRANSITIONS..=PULSE).contains(&row);
            let name_ink = if lit { t.ink_bright } else if sub_paused { t.dim } else { t.ink };
            self.put(&mut quads, &name_shown, x + 10.0, name_y, name_ink, 1.0);
            let (mut cx, mut cy) = if beside { (x + w - chips_w, y) } else { (x + 10.0, y + name_shown.h + chip_row_gap) };
            for (value, chip) in shown.iter().enumerate() {
                // Under the name, a chip that doesn't fit starts a new line.
                if !beside && value > 0 && cx + chip.w + chip_pad > x + w {
                    (cx, cy) = (x + 10.0, cy + chip_h + chip_row_gap);
                }
                let r = Rect::new(cx, cy, chip.w + chip_pad, chip_h);
                quads.extend(look.setting_chip(&c, r, value == on));
                let ink = if value == on { t.selected_ink } else { t.dim };
                self.put(&mut quads, chip, r.x + chip_pad * 0.5, r.y + (chip_h - chip.h) / 2.0, ink, 1.0);
                self.button(r, Button::Setting(row, value));
                cx += r.w + chip_gap;
            }
            y = cy + chip_h + chip_row_gap;
            // With motion off, why nothing moves comes first, on its own
            // line, in every size of pane. Then what it does, two lines at
            // most, dim (left out in a short pane, so more rows fit).
            let mut lines = Vec::new();
            if still && row == ANIMATIONS {
                lines.push(("Still now: the desktop's animations are off".to_string(), t.ink2));
            } else if master_off && row == ANIMATIONS {
                lines.push(("Paused: all animations below are off".to_string(), t.ink2));
            }
            if let Some(why) = one_style.filter(|_| row == LOOK) {
                lines.push((why.to_string(), t.ink2));
            }
            // A size row's keys (in every size of pane), and what the
            // window holds when it's less than asked.
            lines.extend(self.size_row_wrapped(row, w - 10.0).into_iter().map(|l| (l, t.ink2)));
            if row == THEME {
                for (line, error) in &theme_lines {
                    let colour = if *error { t.alarm } else { t.ink2 };
                    lines.extend(self.text.wrap(line, self.px(LOOK_ABOUT), (w - 10.0) * s, 3).into_iter().map(|l| (l, colour)));
                }
            }
            if !short {
                lines.extend(self.text.wrap(&about, self.px(LOOK_ABOUT), (w - 10.0) * s, 2).into_iter().map(|l| (l, t.dim)));
            }
            for (line, colour) in lines {
                let (shown, _) = self.fitted(gpu, &line, LOOK_ABOUT, w - 10.0);
                self.put(&mut quads, &shown, x + 10.0, y, colour, 1.0);
                y += shown.h + 1.0;
            }
            // The chosen row: an edge in the focus colour down its left.
            if lit {
                quads.extend(look.setting_row(&c, Rect::new(x, top - 2.0, 3.0, y - top + 4.0)));
            }
            y += gap;
            drawn = quads;
        }
        quads.extend(drawn.into_iter().map(|q| clip_to(q, list, s)));
        // Cut off below: a thin edge, and words saying there's more (as the
        // debrief's stop says it).
        let mut tag = None;
        if more_below {
            quads.push(Quad::solid((list.x * s).round(), (list.bottom() * s).round(), (list.w * s).round(), crate::silicon::px(1.0, s), t.rule, 1.0));
            let more = self.text(gpu, "MORE BELOW · WHEEL", hint_face);
            let (mx, my) = (x + w - more.w, list.bottom() - more.h - 2.0);
            let behind = Rect::new(mx - 4.0, my - 2.0, more.w + 8.0, more.h + 4.0);
            self.solid(&mut quads, behind, t.bench, 1.0);
            self.put(&mut quads, &more, mx, my, t.dim, 1.0);
            tag = Some(behind);
        }
        // This pane's chips are buttons only where they show whole (not cut
        // by the list's edges, nor under the tag); the buttons drawn before
        // it (the trail's) stay.
        let overlaps = |a: &Rect, b: &Rect| a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom();
        let whole = |b: &Rect| b.y >= list.y - 0.5 && b.bottom() <= list.bottom() + 0.5 && !tag.is_some_and(|t| overlaps(b, &t));
        let mine = self.buttons.split_off(buttons_from.min(self.buttons.len()));
        self.buttons.extend(mine.into_iter().filter(|(b, _)| whole(b)));
        quads
    }
}

impl Scene {
    /// The Theme row's lines (each with whether it's an error): the shown
    /// theme's failing contrast pairs, worded with their ratio, then each
    /// theme file's problem, a few at most and then how many more.
    pub(super) fn theme_row_lines(&self) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        let failing = self.themes.get(self.theme.name).map(|e| e.contrast.clone()).unwrap_or_default();
        for line in failing.iter().take(THEME_LINES) {
            out.push((format!("Contrast fails: {line}"), false));
        }
        if failing.len() > THEME_LINES {
            out.push((format!("+{} more pairs · delve theme check its file", failing.len() - THEME_LINES), false));
        }
        let problems = self.themes.all_problems();
        for problem in problems.iter().take(THEME_LINES) {
            let kind = if problem.error { "Not loaded" } else { "Warning" };
            out.push((format!("{kind}: {problem}"), problem.error));
        }
        if problems.len() > THEME_LINES {
            out.push((format!("+{} more · delve theme check FILE", problems.len() - THEME_LINES), false));
        }
        out
    }

    /// A size row's lines over what it does, wrapped to `w` (never cut, so
    /// every key shows). None for the other rows.
    fn size_row_wrapped(&mut self, row: usize, w: f32) -> Vec<String> {
        let s = self.scale;
        let look = self.px(LOOK_ABOUT);
        self.size_row_lines(row).iter().flat_map(|line| self.text.wrap(line, look, w * s, 3)).collect()
    }

    /// A size row's lines over what it does: its keys, and what this
    /// window holds when it's less than the UI size asked. None for the
    /// other rows.
    fn size_row_lines(&self, row: usize) -> Vec<String> {
        match row {
            UI_SIZE => {
                let mut lines = vec!["Ctrl+Shift+= larger · Ctrl+Shift+- smaller · Ctrl+0 both 100%".to_string()];
                if self.ui_shown() != self.settings.ui_size {
                    lines.push(format!("This window holds {}%; a larger one draws {}%", self.ui_shown(), self.settings.ui_size));
                }
                lines
            }
            READING_SIZE => vec!["Ctrl+= larger · Ctrl+- smaller · Ctrl+0 both 100%".to_string()],
            _ => Vec::new(),
        }
    }
}

/// What the Style row says: the whole window's look, and which aren't built.
fn style_about() -> String {
    // What isn't built first: the pane keeps two lines at most.
    let missing: Vec<_> = looks::Style::ALL.iter().filter(|s| looks::built(**s).is_none()).map(|s| s.name()).collect();
    match missing.as_slice() {
        // (One line at the user's screen, so all eight rows fit there at 100%.
        // With one style, the row's own line says so: `ONE_STYLE`.)
        [] if looks::Style::ALL.len() == 1 => "The whole window's look.".into(),
        [] => "The whole window's look. Ctrl+Shift+S too.".into(),
        [one] => format!("{one} isn't built yet: it shows Silicon rig."),
        [rest @ .., last] => format!("{} and {last} aren't built yet: they show Silicon rig.", rest.join(", ")),
    }
}

/// `q` clipped to `r` (logical pixels, at scale `s`), inside any clip it
/// already has.
fn clip_to(q: Quad, r: Rect, s: f32) -> Quad {
    let (x, y, right, bottom) = ((r.x * s).round(), (r.y * s).round(), (r.right() * s).round(), (r.bottom() * s).round());
    let [cx, cy, cw, ch] = q.clip.unwrap_or([x, y, right - x, bottom - y]);
    let (x, y) = (x.max(cx), y.max(cy));
    let (right, bottom) = (right.min(cx + cw), bottom.min(cy + ch));
    q.clipped(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
}

/// "faint" → "Faint".
fn title(word: &str) -> String {
    let mut c = word.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use winit::keyboard::{Key, NamedKey, SmolStr};

    use super::*;
    use crate::scene::{Find, Mode};
    use crate::settings::Settings;

    fn library(name: &str) -> delve::testdir::TestDir {
        let dir = delve::testdir::TestDir::new(&format!("settings-pane-{name}"));
        std::fs::create_dir_all(dir.join("thoughts")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        std::fs::write(dir.join("thoughts/topic.md"), "---\nparents: [library]\n---\n# Topic\n\nText.\n").unwrap();
        std::fs::write(dir.join("thoughts/child.md"), "---\nparents: [topic]\n---\n# Child\n\nText.\n").unwrap();
        dir
    }

    fn scene(name: &str) -> (crate::scene::Scene, delve::testdir::TestDir) {
        let dir = library(name);
        let mut scene = crate::scene::Scene::new(dir.to_path_buf());
        scene.lens = None;
        scene.settings_file = dir.join("state/settings");
        scene.pulse_file = dir.join("state/pulse");
        scene.resize(1440.0, 900.0, 1.0);
        scene.go("topic", Instant::now(), false);
        (scene, dir)
    }

    fn named(k: NamedKey) -> Key {
        Key::Named(k)
    }

    fn kept(scene: &crate::scene::Scene) -> Settings {
        crate::settings::read(&scene.settings_file, &scene.pulse_file)
    }

    #[test]
    fn ctrl_comma_opens_and_closes_and_esc_closes() {
        let (mut scene, dir) = scene("open");
        assert!(scene.toggle_settings());
        assert!(scene.settings_open());
        assert!(scene.toggle_settings());
        assert!(!scene.settings_open(), "Ctrl+, again closes it");
        scene.toggle_settings();
        scene.settings_key(&named(NamedKey::Escape), false, false);
        assert!(!scene.settings_open(), "Esc closes it");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn arrows_move_and_change_and_each_change_is_kept() {
        let (mut scene, dir) = scene("keys");
        scene.toggle_settings();
        assert_eq!(scene.settings, Settings::default());
        // Down to Ripple style: Right steps Ripple → Wake, kept at once.
        for _ in 0..RIPPLE {
            scene.settings_key(&named(NamedKey::ArrowDown), false, false);
        }
        assert_eq!(scene.settings_pane.as_ref().unwrap().row, RIPPLE);
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!(scene.settings.ripple, Style::Wake);
        assert_eq!(kept(&scene).ripple, Style::Wake);
        // Left twice: Ripple, Off; it stops at the end.
        scene.settings_key(&named(NamedKey::ArrowLeft), false, false);
        scene.settings_key(&named(NamedKey::ArrowLeft), false, false);
        scene.settings_key(&named(NamedKey::ArrowLeft), false, false);
        assert_eq!(scene.settings.ripple, Style::Off);
        // Enter goes round: Off → Ripple.
        scene.settings_key(&named(NamedKey::Enter), false, false);
        assert_eq!(scene.settings.ripple, Style::Ripple);
        // Down to strength: Right twice is Strong, and it stays there.
        scene.settings_key(&named(NamedKey::ArrowDown), false, false);
        for _ in 0..3 {
            scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        }
        assert_eq!(scene.settings.strength, Strength::Strong);
        assert_eq!(kept(&scene).strength, Strength::Strong);
        // Down past Idle pulse, Style, Theme and Connectors.
        for _ in 0..5 {
            scene.settings_key(&named(NamedKey::ArrowDown), false, false);
        }
        assert_eq!(scene.settings_pane.as_ref().unwrap().row, COST);
        // The Cost row: Left turns it off, and it's kept.
        scene.settings_key(&named(NamedKey::ArrowLeft), false, false);
        assert!(!scene.settings.cost && !kept(&scene).cost);
        scene.settings_key(&named(NamedKey::Enter), false, false);
        assert!(scene.settings.cost && kept(&scene).cost);
        // Down past the last row stays on it; Up past the first too.
        for _ in 0..5 {
            scene.settings_key(&named(NamedKey::ArrowDown), false, false);
        }
        assert_eq!(scene.settings_pane.as_ref().unwrap().row, AGENTS);
        // The Agent pages row: Right shows them all, kept; A folds them again.
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert!(scene.settings.agent_pages && kept(&scene).agent_pages);
        scene.settings_key(&Key::Character("a".into()), false, false);
        assert!(!scene.settings.agent_pages && !kept(&scene).agent_pages);
        for _ in 0..ROWS {
            scene.settings_key(&named(NamedKey::ArrowUp), false, false);
        }
        assert_eq!(scene.settings_pane.as_ref().unwrap().row, ANIMATIONS);
        // A click on a value picks it (and chooses its row).
        scene.settings_pick(STRENGTH, 1);
        assert_eq!((scene.settings.strength, scene.settings_pane.as_ref().unwrap().row), (Strength::Medium, STRENGTH));
        // Other keys do nothing here (no box opens behind it).
        scene.settings_key(&Key::Character(SmolStr::new("k")), true, false);
        scene.settings_key(&Key::Character(SmolStr::new("/")), false, false);
        assert!(scene.find.is_none() && scene.settings_open());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_size_rows_step_as_the_keys_do() {
        let (mut scene, dir) = scene("sizes");
        scene.toggle_settings();
        assert_eq!(scene.settings_value(UI_SIZE), (9, 2), "nine sizes, 100% on");
        // Right on the UI row: 110%, kept, said as the key says it.
        scene.settings_pane.as_mut().unwrap().row = UI_SIZE;
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!((scene.settings.ui_size, kept(&scene).ui_size), (110, 110));
        assert_eq!(scene.said.as_ref().unwrap().text, "UI 110%");
        // A click on 160% on the reading row picks it, and chooses the row.
        scene.settings_pick(READING_SIZE, 8);
        assert_eq!((scene.settings.reading_size, scene.settings_pane.as_ref().unwrap().row), (160, READING_SIZE));
        assert_eq!(scene.said.as_ref().unwrap().text, "Reading text 160%");
        // Right at the end stays and says so (as Ctrl+= does); Enter goes
        // round to 80%.
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!(scene.settings.reading_size, 160);
        assert_eq!(scene.said.as_ref().unwrap().text, "Reading text is at its largest, 160%");
        scene.settings_key(&named(NamedKey::Enter), false, false);
        assert_eq!(scene.settings.reading_size, 80);
        // The rows show their keys, in every size of pane.
        assert!(scene.size_row_lines(UI_SIZE)[0].starts_with("Ctrl+Shift+= larger"));
        assert!(scene.size_row_lines(READING_SIZE)[0].starts_with("Ctrl+= larger"));
        assert!(scene.size_row_lines(COST).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn idle_pulse_and_the_pane_stay_in_step_and_bare_p_is_unbound() {
        let (mut scene, dir) = scene("pulse");
        assert!(scene.settings.idle_pulse);
        // Command/toggle: off, kept in the settings file, without advertising P.
        scene.toggle_idle_pulse();
        assert!(!scene.settings.idle_pulse && !kept(&scene).idle_pulse);
        assert_eq!(scene.said.as_ref().unwrap().text, "Idle pulse off");
        scene.toggle_settings();
        let (_, on) = scene.settings_value(PULSE);
        assert_eq!(on, 0, "the pane shows it off");
        // The pane's row turns it back on; bare P in the pane does nothing (K7).
        scene.settings_pick(PULSE, 1);
        assert!(scene.settings.idle_pulse && kept(&scene).idle_pulse);
        assert_eq!(scene.said.as_ref().unwrap().text, "Idle pulse on");
        let row_before = scene.settings_pane.as_ref().unwrap().row;
        scene.settings_key(&Key::Character(SmolStr::new("p")), false, false);
        assert!(scene.settings.idle_pulse && kept(&scene).idle_pulse, "bare P must not toggle idle pulse");
        assert_eq!(scene.settings_pane.as_ref().unwrap().row, row_before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_style_row_switches_between_installed_styles() {
        // Dec 6 2026: Default and Silicon rig are both installed; arrows switch.
        // Living Garden (10.12a) is the third.
        let (mut scene, dir) = scene("style");
        scene.toggle_settings();
        assert_eq!(scene.settings_value(LOOK), (3, 0), "Default active, Silicon rig and Living Garden beside it");
        scene.settings_pane.as_mut().unwrap().row = LOOK;
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!(scene.settings.style, looks::Style::SiliconRig);
        scene.settings_key(&named(NamedKey::ArrowLeft), false, false);
        assert_eq!(scene.settings.style, looks::Style::Default);
        scene.settings_pick(LOOK, 1);
        assert_eq!(scene.settings.style, looks::Style::SiliconRig);
        scene.settings_pick(LOOK, 2);
        assert_eq!(scene.settings.style, looks::Style::LivingGarden);
        // Every style is built, so the row's words name none as missing.
        assert_eq!(style_about(), "The whole window's look. Ctrl+Shift+S too.");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_scroll_keeps_the_chosen_row_in_view_and_clamps() {
        // Seven rows 100 high from 10, in a list 250 high: 710 in all.
        let tops: Vec<f32> = (0..ROWS).map(|i| 10.0 + 100.0 * i as f32).collect();
        let heights = vec![100.0; ROWS];
        let mut pane = Pane::default();
        pane.fit_scroll(&tops, &heights, 710.0, 250.0);
        assert_eq!((pane.scroll, pane.scroll_max), (0.0, 460.0));
        // The last row chosen: scrolled just far enough to show it whole.
        pane.choose(ROWS - 1);
        pane.fit_scroll(&tops, &heights, 710.0, 250.0);
        assert_eq!(pane.scroll, 460.0);
        assert!(!pane.follow, "followed once");
        // Back up to row 1: its top shows.
        pane.choose(1);
        pane.fit_scroll(&tops, &heights, 710.0, 250.0);
        assert_eq!(pane.scroll, 110.0);
        // A row taller than the list shows its top.
        let tall = vec![400.0; ROWS];
        let tall_tops: Vec<f32> = (0..ROWS).map(|i| 400.0 * i as f32).collect();
        pane.choose(2);
        pane.fit_scroll(&tall_tops, &tall, 2800.0, 250.0);
        assert_eq!(pane.scroll, 800.0);
        // Everything fits: no scroll at all, whatever was asked.
        pane.scroll = 300.0;
        pane.fit_scroll(&tops, &heights, 200.0, 250.0);
        assert_eq!((pane.scroll, pane.scroll_max), (0.0, 0.0));
    }

    use delve_render::shared_gpu::test_gpu as gpu;

    #[test]
    fn at_a_large_ui_size_every_row_scrolls_into_reach() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = scene("scroll");
        scene.resize(2548.0, 1402.0, 1.0);
        scene.set_text_size(Which::Ui, 160);
        scene.toggle_settings();
        let chips = |scene: &crate::scene::Scene, row: usize| scene.buttons.iter().filter(|(_, b)| matches!(b, Button::Setting(r, _) if *r == row)).map(|(r, _)| *r).collect::<Vec<_>>();
        scene.buttons.clear();
        scene.settings_quads(&gpu);
        let pane = scene.settings_pane.clone().unwrap();
        assert!(pane.scroll_max > 0.0, "the rows don't fit at 160%");
        assert_eq!(pane.scroll, 0.0);
        assert!(chips(&scene, READING_SIZE).is_empty(), "a hidden row's chips aren't buttons");
        // Down to the last row: it scrolls into view, every chip whole.
        for _ in 0..ROWS {
            scene.settings_key(&named(NamedKey::ArrowDown), false, false);
        }
        scene.buttons.clear();
        scene.settings_quads(&gpu);
        let pane = scene.settings_pane.clone().unwrap();
        assert_eq!(pane.scroll, pane.scroll_max, "the last row brings the bottom into view");
        let notes = scene.layout.notes;
        let shown = chips(&scene, READING_SIZE);
        assert_eq!(shown.len(), SIZES.len(), "every value can be clicked");
        assert!(shown.iter().all(|c| c.y >= notes.y && c.bottom() <= notes.bottom()), "inside the pane");
        assert!(chips(&scene, ANIMATIONS).is_empty(), "the first row scrolled away");
        // The wheel: up past the top stays at 0, down past the end at the most.
        scene.settings_wheel(-100.0);
        assert_eq!(scene.settings_pane.as_ref().unwrap().scroll, 0.0);
        scene.settings_quads(&gpu);
        assert_eq!(scene.settings_pane.as_ref().unwrap().scroll, 0.0, "a wheel scroll isn't undone by the chosen row");
        scene.settings_wheel(100.0);
        let pane = scene.settings_pane.clone().unwrap();
        assert_eq!(pane.scroll, pane.scroll_max);
        // Buttons drawn before the pane (the trail's, above it) stay.
        scene.buttons.clear();
        let trail = Rect::new(10.0, 70.0, 80.0, 20.0);
        scene.button(trail, Button::Up);
        scene.settings_quads(&gpu);
        assert!(scene.buttons.iter().any(|(r, b)| *r == trail && matches!(b, Button::Up)), "the trail's button kept");
        // Scrolled to the top, ← → on the last row (Agent pages) brings it
        // back into view.
        scene.settings_wheel(-100.0);
        scene.settings_quads(&gpu);
        assert_eq!(scene.settings_pane.as_ref().unwrap().scroll, 0.0);
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert!(scene.settings.agent_pages);
        scene.settings_quads(&gpu);
        let pane = scene.settings_pane.clone().unwrap();
        assert_eq!(pane.scroll, pane.scroll_max, "the stepped row is in view again");
        // The wheel over the pane reaches it (logical = physical here).
        for _ in 0..10 {
            scene.settings_key(&named(NamedKey::PageUp), false, false);
        }
        assert_eq!(scene.settings_pane.as_ref().unwrap().scroll, 0.0, "Page Up scrolls to the top");
        let s = scene.scale;
        scene.scroll_at((notes.x + 20.0) * s, (notes.y + 60.0) * s, 1.0);
        assert!(scene.settings_pane.as_ref().unwrap().scroll > 0.0, "the wheel scrolls the rows");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The reviewer (Nov 30 2026): a theme file that reads but can't be
    /// built isn't a chip the arrows get stuck on; the row says why.
    #[test]
    fn the_theme_row_steps_past_a_theme_that_cant_be_drawn() {
        let (mut scene, dir) = scene("theme-row");
        let head = "look = \"silicon-rig\"\n[colours]\nled = \"#5cff7a\"\n";
        scene.themes.add("a.toml", &format!("name = \"a\"\nbased-on = \"silicon-rig-drak\"\n{head}"), None);
        scene.themes.add("b.toml", &format!("name = \"b\"\nbased-on = \"silicon-rig-dark\"\n{head}"), None);
        assert_eq!(scene.themes.drawable(), ["obsidian-dark", "obsidian-light", "silicon-rig-dark", "silicon-rig-light", "b"]);
        let lines = scene.theme_row_lines();
        assert!(lines.iter().any(|(l, error)| *error && l.starts_with("Not loaded: a.toml: can't be drawn: based-on \"silicon-rig-drak\"")), "{lines:?}");
        scene.toggle_settings();
        scene.settings_pane.as_mut().unwrap().choose(THEME);
        // Right from obsidian-dark: obsidian-light, silicon-rig-dark, silicon-rig-light, then b.
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!(scene.theme.name, "obsidian-light");
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!(scene.theme.name, "silicon-rig-dark");
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!(scene.theme.name, "silicon-rig-light");
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!((scene.theme.name, scene.settings.theme), ("b", "b"));
        assert_eq!(kept(&scene).theme, "b", "kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn at_100_in_a_tall_pane_settings_replaces_desk_and_scrolls_to_last_row() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = scene("fits");
        scene.resize(2560.0, 1400.0, 1.0);
        let (notes, desk) = (scene.layout.notes, scene.layout.desk.expect("a wide window has This link"));
        scene.toggle_settings();
        // The pane takes This link's place and folds What's running to one
        // line (as HEALTH does), and gives both back on close.
        assert!(scene.layout.desk.is_none());
        assert_eq!((scene.layout.notes.y, scene.layout.notes.bottom()), (notes.y, scene.layout.board.y));
        scene.buttons.clear();
        scene.settings_quads(&gpu);
        // All 9 motion rows (Animations through Idle pulse) show whole on open without scrolling.
        for row in ANIMATIONS..=PULSE {
            assert!(
                scene.buttons.iter().any(|(_, b)| matches!(b, Button::Setting(r, _) if *r == row)),
                "motion row {row} should be visible and clickable on open at 2560x1400"
            );
        }
        // Selecting the last row scrolls it into view with clickable chips.
        scene.settings_pane.as_mut().unwrap().choose(AGENTS);
        scene.buttons.clear();
        scene.settings_quads(&gpu);
        let pane = scene.settings_pane.clone().unwrap();
        assert_eq!(pane.scroll, pane.scroll_max, "last row scrolls cleanly to bottom");
        assert!(scene.buttons.iter().any(|(_, b)| matches!(b, Button::Setting(r, _) if *r == AGENTS)), "last row chips clickable");
        scene.toggle_settings();
        assert_eq!((scene.layout.notes, scene.layout.desk), (notes, Some(desk)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn it_never_opens_over_a_box_or_throws_away_a_chat() {
        let (mut scene, dir) = scene("refuse");
        scene.find = Some(Find::new(Mode::Go));
        assert!(!scene.toggle_settings() && !scene.settings_open(), "not over Find");
        scene.find = None;
        // A chat with something said in it stays; the panel's screen says why.
        scene.dry = Some(Default::default());
        scene.toggle_chat();
        scene.chat.as_mut().unwrap().input.set_text("hello");
        scene.chat_send();
        assert!(!scene.toggle_settings() && scene.chat.is_some(), "a chat with turns stays");
        scene.toggle_chat();
        // An empty chat makes way, and the pane takes its place.
        scene.toggle_chat();
        assert!(scene.toggle_settings() && scene.chat.is_none());
        // Opening the chat takes the pane's place again.
        scene.toggle_chat();
        assert!(scene.chat.is_some() && !scene.settings_open());
        scene.toggle_chat();
        // The right-click menu doesn't open while it's open.
        scene.toggle_settings();
        scene.menu_for_selection(Instant::now() + Duration::from_secs(1));
        assert!(scene.menu.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The `saved` shots draw with the user's kept settings: style, palette, the
    /// two text sizes, the ripple; read only, and never his cost figures.
    #[test]
    fn a_shot_takes_the_saved_settings_read_only() {
        let (mut scene, dir) = scene("saved");
        let state = dir.join("user-state");
        std::fs::create_dir_all(&state).unwrap();
        let text = "ripple: both\nstrength: medium\nidle-pulse: on\nstyle: silicon-rig\ncost: on\nui-size: 120\nreading-size: 140\nagent-pages: folded\n";
        std::fs::write(state.join("settings"), text).unwrap();
        std::fs::write(state.join("palette"), "light\n").unwrap();
        scene.shot_saved(&state);
        assert_eq!(scene.settings.style, looks::Style::SiliconRig);
        assert_eq!(scene.palette, crate::theme::Palette::Light);
        assert_eq!(scene.settings.ui_size, 120);
        assert_eq!(scene.settings.reading_size, 140);
        assert_eq!(scene.settings.ripple, Style::Both);
        assert_eq!(scene.settings.strength, Strength::Medium);
        assert!(!scene.settings.cost, "a shot shows no cost figures");
        assert_eq!(scene.theme.bg, looks::theme_of(scene.look(), crate::theme::Palette::Light).bg, "drawn in that look");
        // Read only: the files as they were, and nothing new beside them.
        assert_eq!(std::fs::read_to_string(state.join("settings")).unwrap(), text);
        assert_eq!(std::fs::read_dir(&state).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_pane_has_sixteen_rows_and_reaches_every_row() {
        assert_eq!(ROWS, 16, "Settings pane includes the 6 animation rows plus the 10 existing rows");
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = scene("sixteen-rows");
        // the user's window (2548x1402, UI 110%): all 9 motion rows show whole on open, and stepping reaches the last row.
        scene.resize(2548.0, 1402.0, 1.0);
        scene.set_text_size(Which::Ui, 110);
        scene.toggle_settings();
        scene.buttons.clear();
        scene.settings_quads(&gpu);
        for row in ANIMATIONS..=PULSE {
            assert!(
                scene.buttons.iter().any(|(_, b)| matches!(b, Button::Setting(r, _) if *r == row)),
                "motion row {row} should show on open at 2548x1402 UI 110%"
            );
        }
        for _ in 0..ROWS {
            scene.settings_key(&named(NamedKey::ArrowDown), false, false);
        }
        scene.buttons.clear();
        scene.settings_quads(&gpu);
        let pane = scene.settings_pane.clone().unwrap();
        assert_eq!(pane.row, ROWS - 1);
        assert_eq!(pane.scroll, pane.scroll_max, "last row scrolls into view at desktop window");
        assert!(scene.buttons.iter().any(|(_, b)| matches!(b, Button::Setting(r, _) if *r == ROWS - 1)), "last row clickable at desktop window");
        // Small window (560x480, UI 100%): last row scrolls into view whole.
        scene.set_text_size(Which::Ui, 100);
        scene.resize(560.0, 480.0, 1.0);
        scene.settings_pane.as_mut().unwrap().choose(0);
        scene.settings_quads(&gpu);
        for _ in 0..ROWS {
            scene.settings_key(&named(NamedKey::ArrowDown), false, false);
        }
        scene.buttons.clear();
        scene.settings_quads(&gpu);
        let pane = scene.settings_pane.clone().unwrap();
        assert_eq!(pane.row, ROWS - 1);
        assert_eq!(pane.scroll, pane.scroll_max, "last row scrolls into view at 560x480");
        let last_chips: Vec<Rect> = scene.buttons.iter().filter(|(_, b)| matches!(b, Button::Setting(r, _) if *r == ROWS - 1)).map(|(r, _)| *r).collect();
        assert!(!last_chips.is_empty(), "last row's chips are visible and clickable at 560x480");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn connectors_row_overrides_theme_shape_and_updates_just_changed() {
        let (mut scene, dir) = scene("connectors-row");
        scene.apply_style();
        assert_eq!(scene.theme.name, "obsidian-dark");
        assert_eq!(scene.theme.shape.connectors, looks::Connectors::Curved, "obsidian-dark defaults to curved");
        scene.toggle_settings();
        // Navigate down to Connectors row (index 5).
        for _ in 0..CONNECTORS {
            scene.settings_key(&named(NamedKey::ArrowDown), false, false);
        }
        assert_eq!(scene.settings_pane.as_ref().unwrap().row, CONNECTORS);
        assert_eq!(scene.settings_value(CONNECTORS), (3, 0), "Theme, Curved, Orthogonal; Theme active");
        // Right -> Curved.
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!(scene.settings.connectors, ConnectorsSetting::Curved);
        assert_eq!(kept(&scene).connectors, ConnectorsSetting::Curved);
        assert_eq!(scene.theme.shape.connectors, looks::Connectors::Curved);
        assert_eq!(scene.said.as_ref().unwrap().text, "Connectors: curved");
        // Right -> Orthogonal (overrides obsidian-dark's curved immediately).
        scene.settings_key(&named(NamedKey::ArrowRight), false, false);
        assert_eq!(scene.settings.connectors, ConnectorsSetting::Orthogonal);
        assert_eq!(kept(&scene).connectors, ConnectorsSetting::Orthogonal);
        assert_eq!(scene.theme.shape.connectors, looks::Connectors::Orthogonal);
        assert_eq!(scene.said.as_ref().unwrap().text, "Connectors: orthogonal");
        // Enter wraps Orthogonal -> Theme, restoring obsidian-dark's Curved.
        scene.settings_key(&named(NamedKey::Enter), false, false);
        assert_eq!(scene.settings.connectors, ConnectorsSetting::Theme);
        assert_eq!(kept(&scene).connectors, ConnectorsSetting::Theme);
        assert_eq!(scene.theme.shape.connectors, looks::Connectors::Curved, "Theme restores obsidian-dark's curved");
        assert_eq!(scene.said.as_ref().unwrap().text, "Connectors: follow theme");
        // Click picks Orthogonal directly, and Left returns to Curved.
        scene.settings_pick(CONNECTORS, 2);
        assert_eq!(scene.settings.connectors, ConnectorsSetting::Orthogonal);
        assert_eq!(scene.theme.shape.connectors, looks::Connectors::Orthogonal);
        scene.settings_key(&named(NamedKey::ArrowLeft), false, false);
        assert_eq!(scene.settings.connectors, ConnectorsSetting::Curved);
        assert_eq!(scene.theme.shape.connectors, looks::Connectors::Curved);
        // On a theme whose [shape].connectors is orthogonal, Curved overrides it and Theme restores Orthogonal.
        scene.themes.add(
            "obs-ortho.toml",
            "name = \"obs-ortho\"\nlook = \"default\"\nbased-on = \"obsidian-dark\"\n\n[shape]\nconnectors = \"orthogonal\"\n",
            None,
        );
        scene.pick_theme("obs-ortho");
        assert_eq!(scene.theme.shape.connectors, looks::Connectors::Curved, "Curved override persists across theme switch");
        scene.settings_pick(CONNECTORS, 0);
        assert_eq!(scene.theme.shape.connectors, looks::Connectors::Orthogonal, "Theme restores obs-ortho's orthogonal");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn animation_rows_toggle_persist_and_preserve_choices_under_master() {
        let (mut scene, dir) = scene("animation-rows");
        assert_eq!(ROWS, 16, "6 animation rows + 10 existing rows");
        assert_eq!(ANIMATIONS, 0);
        assert_eq!(TRANSITIONS, 1);
        assert_eq!(HOVER_MOTION, 2);
        assert_eq!(SIGNALS_TRACES, 3);
        assert_eq!(ROLLING_COUNTERS, 4);
        assert_eq!(BLINKS_PULSES, 5);
        assert_eq!(RIPPLE, 6);
        assert_eq!(STRENGTH, 7);
        assert_eq!(PULSE, 8);
        scene.motion = true;
        scene.toggle_settings();
        // Turn off Transitions and Rolling counters via arrows and click.
        scene.settings_pane.as_mut().unwrap().choose(TRANSITIONS);
        scene.settings_key(&named(NamedKey::ArrowLeft), false, false);
        assert!(!scene.settings.transitions && !kept(&scene).transitions);
        scene.settings_pick(ROLLING_COUNTERS, 0);
        assert!(!scene.settings.rolling_counters && !kept(&scene).rolling_counters);
        // Turn off the master Animations switch: individual choices stay preserved.
        scene.settings_pick(ANIMATIONS, 0);
        assert!(!scene.settings.animations && !kept(&scene).animations);
        assert!(!scene.settings.transitions && scene.settings.hover_motion && scene.settings.signals_traces && !scene.settings.rolling_counters && scene.settings.blinks_pulses);
        assert_eq!(scene.said.as_ref().unwrap().text, "Animations off · every animation cuts");
        // Changing an animation sub-row while master is off saves it and says Animations is off.
        scene.settings_pick(HOVER_MOTION, 0);
        assert!(!scene.settings.hover_motion && !kept(&scene).hover_motion);
        assert!(scene.said.as_ref().unwrap().text.contains("Animations is off"), "got {:?}", scene.said.as_ref().map(|s| &s.text));
        // Changing a non-animation setting (Cost) does NOT mention Animations being off.
        scene.settings_pick(COST, 0);
        assert!(!scene.said.as_ref().unwrap().text.contains("Animations is off"), "got {:?}", scene.said.as_ref().map(|s| &s.text));
        // Turning master back on keeps every individual choice intact.
        scene.settings_pick(ANIMATIONS, 1);
        assert!(scene.settings.animations && kept(&scene).animations);
        assert!(!scene.settings.transitions && !scene.settings.hover_motion && scene.settings.signals_traces && !scene.settings.rolling_counters && scene.settings.blinks_pulses);
        // shot_setting supports all 6 animation keys and rejects invalid values.
        for pair in [
            "animations=off",
            "transitions=on",
            "hover-motion=off",
            "signals-traces=off",
            "rolling-counters=on",
            "blinks-pulses=off",
        ] {
            scene.shot_setting(pair).unwrap();
        }
        assert!(!scene.settings.animations && scene.settings.transitions && !scene.settings.hover_motion && !scene.settings.signals_traces && scene.settings.rolling_counters && !scene.settings.blinks_pulses);
        assert!(scene.shot_setting("animations=maybe").is_err());
        assert!(scene.shot_setting("transitions=fast").is_err());
        let bad_pair = scene.shot_setting("invalid").unwrap_err();
        assert!(bad_pair.contains("animations"), "error lists new settings: {bad_pair}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn animations_off_renders_paused_note_and_desktop_off_renders_still_note() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = scene("paused-note");
        scene.resize(2560.0, 1400.0, 1.0);
        scene.motion = true;
        scene.toggle_settings();
        scene.settings_pick(ANIMATIONS, 0);
        scene.cache.clear();
        scene.settings_quads(&gpu);
        assert!(
            scene.cache.keys().any(|k| k.text == "Paused: all animations below are off"),
            "Animations off draws the paused note; got: {:?}",
            scene.cache.keys().filter(|k| k.text.contains("Paused") || k.text.contains("Still")).map(|k| &k.text).collect::<Vec<_>>()
        );
        // Desktop reduced motion wins and draws the desktop note instead.
        scene.motion = false;
        scene.cache.clear();
        scene.settings_quads(&gpu);
        assert!(
            scene.cache.keys().any(|k| k.text == "Still now: the desktop's animations are off"),
            "Desktop animations off draws the still note; got: {:?}",
            scene.cache.keys().filter(|k| k.text.contains("Paused") || k.text.contains("Still")).map(|k| &k.text).collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
