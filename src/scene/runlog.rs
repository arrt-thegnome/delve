//! The run log (Ctrl+H): every finished run, closed
//! cards too, newest first, so a summary is never gone once its card is put
//! away. Built like the review list (Ctrl+R): a box over the map, ↑ ↓
//! choose, Esc closes. Each row says the kind, when it ran, how long it took,
//! the model, and the whole summary, wrapped. Failed and stopped runs say so
//! in words. Runs from before today sit under "Earlier"; nothing drops out.
//! Enter opens the chosen run's debrief; a click opens the one under it.
//!
//! On the side board, the closed cards fold into one row under What's
//! running: DONE · N TODAY · CTRL+H, which opens the log too.
//!
//! The runs come from `Agents::history` (the back end's). They're read when
//! the log opens and when the board's cards change, not every frame.

use std::time::Instant;

use super::{Scene, LOOK_TAG};
use crate::agents::{self, Card, RunMode, State};
// The local day moved to the library's clock (refactor 2a), so the
// explainer crate reads the same one; `scene::today_start` and the rest
// still reach it through here.
#[cfg(feature = "explainer")]
pub use crate::clock::local_date;
pub use crate::clock::{local_day, today_start};
use crate::clock::{civil, local_offset};
use crate::gpu::{Gpu, Quad};
use crate::plex::Rect;
use crate::silicon;
use crate::text::Look;

/// The summary's words, as the notes' (reading text, `sizes.rs`).
const LOOK_TEXT: Look = Look::read(14.0).for_reading();
/// What was asked (reading text).
const LOOK_ASKED: Look = Look::read(15.5).for_reading();
/// The head line of a row (kind, when, how long, model) and group heads.
const LOOK_HEAD: Look = Look::data(12.0);
/// Lines of a summary shown at most (a very long one says how to read it all).
const MOST_LINES: usize = 60;

/// One drawn line of a row: its words, look and colour.
type Line = (String, Look, crate::theme::Rgb);

/// A laid-out line of the log: the item, its height, its wrapped lines.
type Laid = (Item, f32, Vec<Line>);

/// The log's rows wrapped once and kept: wrapping measures every line
/// through the shaper word by word, so doing it for every run each frame
/// made a long log lag (137 runs, Dec 10 2026). Laid again only when the
/// runs, the width, the scale or the colours change (`key`).
pub(super) struct LaidRows {
    key: u64,
    pub(super) rows: std::rc::Rc<Vec<Laid>>,
}

/// The run log, while it's open.
pub struct RunLog {
    /// The rows as last laid out, while nothing they depend on changed.
    pub(super) laid: Option<LaidRows>,
    /// The chosen run, by its place in `AgentsBoard::runs` (newest first).
    pub chosen: usize,
    /// How far the list is scrolled, logical pixels.
    scroll: f32,
    scroll_max: f32,
    /// Rows drawn last frame, for clicks: where, and which run.
    rows: Vec<(Rect, usize)>,
    /// The part of the box the rows show in, under its head.
    list: Rect,
    /// The box drawn last frame (a click outside it closes it).
    pub(super) area: Option<Rect>,
    /// Keep the chosen row in view on the next frame.
    follow: bool,
}

/// A line of the log: a group's head, or a run (its place in the runs).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Item {
    Head(&'static str),
    Run(usize),
}

/// The log's lines: newest first, today's runs under TODAY, the rest under
/// EARLIER. `runs` are in any order; the places are into it.
pub fn items(runs: &[Card], today: u64) -> Vec<Item> {
    let mut order: Vec<usize> = (0..runs.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse((runs[i].started, runs[i].id.clone())));
    let mut out = Vec::new();
    let (now, earlier): (Vec<usize>, Vec<usize>) = order.into_iter().partition(|&i| runs[i].started >= today);
    if !now.is_empty() {
        out.push(Item::Head("TODAY"));
        out.extend(now.into_iter().map(Item::Run));
    }
    if !earlier.is_empty() {
        out.push(Item::Head("EARLIER"));
        out.extend(earlier.into_iter().map(Item::Run));
    }
    out
}

/// The runs in the order the log shows them (places into `runs`).
pub fn order(runs: &[Card], today: u64) -> Vec<usize> {
    items(runs, today).into_iter().filter_map(|i| if let Item::Run(at) = i { Some(at) } else { None }).collect()
}

/// Finished runs started since `today` (the board's DONE count).
pub fn done_today(runs: &[Card], today: u64) -> usize {
    runs.iter().filter(|c| c.state != State::Running && c.started >= today).count()
}

/// "2:05 PM" today, "YESTERDAY 9:12 AM", "NOV 25 2:05 PM", or with the year
/// when it isn't this one.
pub fn when(at: u64, now: u64) -> String {
    when_at(at, now, local_offset())
}

fn when_at(at: u64, now: u64, offset: i64) -> String {
    const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
    let local = at as i64 + offset;
    let (day, secs) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    let today = (now as i64 + offset).div_euclid(86_400);
    let (hour, minute) = (secs / 3600, secs % 3600 / 60);
    let clock = format!("{}:{minute:02} {}", if hour % 12 == 0 { 12 } else { hour % 12 }, if hour < 12 { "AM" } else { "PM" });
    let (year, month, date) = civil(day);
    match today - day {
        0 => clock,
        1 => format!("YESTERDAY {clock}"),
        _ if civil(today).0 == year => format!("{} {date} {clock}", MONTHS[month as usize - 1]),
        _ => format!("{} {date} {year} {clock}", MONTHS[month as usize - 1]),
    }
}

/// The kind of run, as the log says it.
fn kind(mode: &RunMode) -> &'static str {
    match mode {
        RunMode::Free => "AGENT",
        RunMode::Expand => "EXPAND",
        RunMode::Ask { .. } => "ASK",
        RunMode::Garden => "GARDEN",
        RunMode::Hunt => "HUNT",
    }
}

/// How a run ended, in words: (word, is it a failure).
fn ending(state: &State) -> (&'static str, bool) {
    match state {
        State::Running => ("RUNNING", false),
        State::Done => ("DONE", false),
        State::Failed(_) => ("FAILED", true),
        State::Stopped => ("STOPPED", true),
    }
}

/// What a run said at the end: its summary, or for a failed one why (and
/// its summary after, if it had one). Markdown flattened to lines.
fn said(card: &Card) -> Vec<String> {
    let mut text = String::new();
    if let State::Failed(why) = &card.state {
        text.push_str(&format!("Why it failed: {}\n", why.trim()));
    }
    if card.state == State::Stopped {
        text.push_str("Stopped before it finished. What it proposed before that stays.\n");
    }
    if let Some(summary) = card.summary.as_deref().filter(|s| !s.trim().is_empty()) {
        text.push_str(summary);
    }
    let lines: Vec<String> = text.lines().map(agents::plain).filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return vec!["It said nothing at the end.".into()];
    }
    lines
}

impl Scene {
    /// (Tests ask; the window goes through `modal.rs`.)
    #[cfg(test)]
    pub fn run_log_open(&self) -> bool {
        self.run_log.is_some()
    }

    /// Where a run's row was last drawn (tests click it), in the box's
    /// list or partly out of it.
    #[cfg(test)]
    pub fn run_log_row(&self, run: &str) -> Option<Rect> {
        let log = self.run_log.as_ref()?;
        log.rows.iter().find(|(_, at)| self.board.runs[*at].id == run).map(|(r, _)| *r)
    }

    /// The log's box as last drawn (tests).
    #[cfg(test)]
    pub fn run_log_area(&self) -> Option<Rect> {
        self.run_log.as_ref()?.area
    }

    /// A new look or size: the log's wrapped rows are laid out again on the
    /// next frame (`apply_style`, as `side_pane_restyle` does the panes').
    pub(super) fn run_log_restyle(&mut self) {
        if let Some(log) = self.run_log.as_mut() {
            log.laid = None;
        }
    }

    /// Reads the runs again (closed ones too, newest first).
    pub fn refresh_runs(&mut self) {
        self.board.runs = self.board.agents.history();
    }

    /// The runs in the log's order (places into `runs`).
    fn log_order(&self) -> Vec<usize> {
        order(&self.board.runs, today_start(agents::now()))
    }

    /// Ctrl+H, or the board's DONE row: the run log, open or closed. Not
    /// over the settings (they keep the keys); another box gives way, and
    /// text being written is saved first.
    pub fn toggle_run_log(&mut self) {
        if self.run_log.take().is_some() {
            return;
        }
        self.open_run_log(true);
    }

    /// Opens the log; `fresh`: read the runs again first (a shot's are made up).
    fn open_run_log(&mut self, fresh: bool) {
        self.health_unask();
        if self.side_pane_refuses(super::side_pane::Behind::RunLog) {
            return;
        }
        if !self.end_edit() {
            return;
        }
        self.close_find();
        self.modal_close(super::Modal::Status);
        self.picker = None;
        self.menu = None;
        self.player_gives_way();
        if fresh {
            self.refresh_runs();
        }
        self.run_log = Some(RunLog { laid: None, chosen: 0, scroll: 0.0, scroll_max: 0.0, rows: Vec::new(), list: Rect::default(), area: None, follow: true });
    }

    /// What a run row asks, as its first lines say it.
    pub(super) fn run_asked(&self, card: &Card) -> String {
        match &card.mode {
            RunMode::Expand => format!("Expand \"{}\"", self.graph.get(&card.focus).map(|p| p.title.clone()).unwrap_or_else(|| card.focus.clone())),
            RunMode::Ask { question } if !question.is_empty() => question.clone(),
            RunMode::Free | RunMode::Ask { .. } | RunMode::Garden | RunMode::Hunt => card.request.clone(),
        }
    }

    /// Every row of the log, wrapped to `text_w` (logical pixels): kept on
    /// the open log and reused until the runs, width, scale or colours
    /// change. Empty when the log is closed.
    pub(super) fn run_log_rows(&mut self, text_w: f32) -> std::rc::Rc<Vec<Laid>> {
        use std::hash::{Hash, Hasher};
        if self.run_log.is_none() {
            return Default::default();
        }
        let t = self.theme.clone();
        let today = today_start(agents::now());
        let items = items(&self.board.runs, today);
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        (text_w.to_bits(), self.scale.to_bits(), self.px(LOOK_TEXT).size.to_bits(), today).hash(&mut hash);
        (t.ink_bright, t.notes, t.alarm, t.dim, t.ink2).hash(&mut hash);
        for item in &items {
            if let Item::Run(at) = item {
                let card = &self.board.runs[*at];
                (&card.id, card.started, card.ended, format!("{:?}", card.state), &card.summary, self.run_asked(card)).hash(&mut hash);
            }
        }
        items.hash(&mut hash);
        let key = hash.finish();
        if let Some(laid) = self.run_log.as_ref().and_then(|l| l.laid.as_ref()).filter(|l| l.key == key) {
            return laid.rows.clone();
        }
        let s = self.scale;
        let mut laid: Vec<Laid> = Vec::new();
        for item in &items {
            match item {
                Item::Head(word) => laid.push((item.clone(), 30.0, vec![(word.to_string(), LOOK_HEAD, t.ink2)])),
                Item::Run(at) => {
                    let card = &self.board.runs[*at];
                    let asked = self.run_asked(card);
                    let (_, bad) = ending(&card.state);
                    let ink = if matches!(card.state, State::Failed(_)) { t.alarm } else { t.notes };
                    let said = said(card);
                    let mut lines: Vec<Line> = Vec::new();
                    for line in self.text.wrap(&asked, self.px(LOOK_ASKED), text_w * s, 3) {
                        lines.push((line, LOOK_ASKED, t.ink_bright));
                    }
                    let mut count = 0;
                    'said: for para in said {
                        for line in self.text.wrap(&para, self.px(LOOK_TEXT), text_w * s, MOST_LINES) {
                            if count >= MOST_LINES {
                                lines.push(("… the rest is in its debrief (Enter)".into(), LOOK_TEXT, t.dim));
                                break 'said;
                            }
                            lines.push((line, LOOK_TEXT, if bad && count == 0 { ink } else { t.notes }));
                            count += 1;
                        }
                    }
                    // (Each line as tall as its text is drawn: `sizes.rs`.)
                    let h = 26.0 + lines.iter().map(|(_, look, _)| self.logical_size(*look) + 6.0).sum::<f32>() + 10.0;
                    laid.push((item.clone(), h, lines));
                }
            }
        }
        let rows = std::rc::Rc::new(laid);
        if let Some(log) = self.run_log.as_mut() {
            log.laid = Some(LaidRows { key, rows: rows.clone() });
        }
        rows
    }

    /// The chosen run, if any.
    fn log_chosen(&self) -> Option<Card> {
        let log = self.run_log.as_ref()?;
        self.log_order().get(log.chosen).map(|&at| self.board.runs[at].clone())
    }

    /// ↑ ↓ in the log.
    pub fn run_log_step(&mut self, down: bool) {
        let count = self.log_order().len();
        if let Some(log) = self.run_log.as_mut() {
            log.chosen = if down { (log.chosen + 1).min(count.saturating_sub(1)) } else { log.chosen.saturating_sub(1) };
            log.follow = true;
        }
    }

    /// The wheel, Page Up/Down over the log: down is > 0.
    pub fn run_log_scroll(&mut self, by: f32) {
        if let Some(log) = self.run_log.as_mut() {
            log.scroll = (log.scroll + by).clamp(0.0, log.scroll_max);
            log.follow = false;
        }
    }

    /// Enter: the chosen run's debrief; the log closes.
    pub fn run_log_enter(&mut self, now: Instant) {
        let Some(card) = self.log_chosen() else { return };
        if card.state == State::Running {
            return self.say("That run is still going: its debrief opens once it's done".into(), false);
        }
        self.run_log = None;
        self.open_debrief(card, now);
    }

    /// Every key while the log is open. Esc (and Ctrl+H, before this) closes.
    pub fn run_log_key(&mut self, key: &winit::keyboard::Key, now: Instant) {
        use winit::keyboard::{Key, NamedKey};
        match key {
            Key::Named(NamedKey::Escape) => self.run_log = None,
            Key::Named(NamedKey::ArrowDown) => self.run_log_step(true),
            Key::Named(NamedKey::ArrowUp) => self.run_log_step(false),
            Key::Named(NamedKey::Enter) => self.run_log_enter(now),
            k if matches!(k, Key::Named(NamedKey::PageDown)) || crate::scene::caps::is_space(k) => {
                let page = self.run_log.as_ref().and_then(|l| l.area).map(|a| a.h * 0.8).unwrap_or(300.0);
                self.run_log_scroll(page);
            }
            Key::Named(NamedKey::PageUp) => {
                let page = self.run_log.as_ref().and_then(|l| l.area).map(|a| a.h * 0.8).unwrap_or(300.0);
                self.run_log_scroll(-page);
            }
            _ => {}
        }
    }

    /// A click while the log is open: a row's debrief, as Enter on it (a
    /// running one is chosen and says why not); anywhere outside the box
    /// closes it. A row scrolled on under the head isn't clicked there.
    /// Logical pixels.
    pub(super) fn run_log_click(&mut self, x: f32, y: f32, now: Instant) {
        let Some(log) = self.run_log.as_ref() else { return };
        if !log.area.is_some_and(|a| a.contains(x, y)) {
            self.run_log = None;
            return;
        }
        let order = self.log_order();
        let Some(&(_, at)) = log.rows.iter().find(|(r, _)| log.list.contains(x, y) && r.contains(x, y)) else { return };
        let Some(place) = order.iter().position(|&o| o == at) else { return };
        if let Some(log) = self.run_log.as_mut() {
            log.chosen = place;
        }
        self.run_log_enter(now);
    }

    /// The board's DONE row words: "DONE · 3 TODAY · CTRL+H".
    pub(super) fn done_words(&self) -> (String, usize) {
        let today = today_start(agents::now());
        // The runs read last, and any finished card on the board since.
        let mut all: Vec<Card> = self.board.runs.clone();
        all.extend(self.board.agents.cards.iter().filter(|c| c.state != State::Running && !self.board.runs.iter().any(|r| r.id == c.id)).cloned());
        let n = done_today(&all, today);
        let earlier = all.iter().filter(|c| c.started < today).count();
        let words = match (n, earlier) {
            (0, 0) => "DONE · NO RUNS YET · CTRL+H".to_string(),
            (0, e) => format!("DONE · NONE TODAY · {e} EARLIER · CTRL+H"),
            (n, _) => format!("DONE · {n} TODAY · CTRL+H"),
        };
        (words, n)
    }

    /// The log, a box over the map like the review list's, as tall as the
    /// window allows: a head, then each run (its head line, what was asked,
    /// and every line it said), under TODAY and EARLIER.
    pub(super) fn run_log_quads(&mut self, gpu: &Gpu) -> Vec<Quad> {
        let Some(chosen) = self.run_log.as_ref().map(|l| l.chosen) else { return Vec::new() };
        let t = self.theme.clone();
        let s = self.scale;
        let (sw, sh) = (self.layout.size.0, self.layout.size.1);
        let w = 760.0f32.min(sw - 32.0);
        let x = (sw - w) / 2.0;
        let y = self.layout.top.bottom() + 12.0;
        // Down to the machine panel with its keys (or the narrow board over
        // it), not over them.
        let floor = if self.layout.side.is_some() { self.layout.panel.y } else { self.layout.board.y };
        let h = (floor.min(sh) - y - 8.0).max(80.0);
        let area = Rect::new(x, y, w, h);
        // The veil stops at the machine panel: its keys are the log's.
        let (look, c) = (self.look(), self.ctx());
        let mut quads = look.modal(&c, area, (self.size.0, (self.layout.panel.y * self.scale).round()));
        let now = agents::now();
        let today = today_start(now);
        let order = order(&self.board.runs, today);
        let failed = self.board.runs.iter().filter(|c| matches!(c.state, State::Failed(_))).count();
        let mut head = format!("RUNS · {} · NEWEST FIRST · CLICK OR ENTER OPENS ONE", order.len());
        if failed > 0 {
            head.push_str(&format!(" · {failed} FAILED"));
        }
        // The rows' costs, said once for them all (Settings' Cost on).
        if self.cost_shown() {
            head.push_str(" · COSTS EST. AT LIST PRICE");
        }
        let (tag, _) = self.fitted(gpu, &head, LOOK_TAG, w - 40.0);
        self.put(&mut quads, &tag, x + 20.0, y + 12.0, t.accent_bright, 1.0);
        let top = y + 34.0;
        self.solid(&mut quads, Rect::new(x, top, w, 1.0), t.bg_light, 1.0);
        let list = Rect::new(x + 6.0, top + 6.0, w - 12.0, (y + h - 8.0 - top - 6.0).max(0.0));
        if order.is_empty() {
            let none = self.text(gpu, "No runs yet. Ctrl+Shift+E expands, ? asks, / starts an agent.", super::LOOK_META);
            self.put(&mut quads, &none, x + 20.0, top + 14.0, t.muted, 1.0);
            if let Some(log) = self.run_log.as_mut() {
                log.area = Some(area);
                log.rows.clear();
            }
            return quads;
        }
        // Every row laid out (the words wrapped to the box; kept between
        // frames), then scroll.
        let laid = self.run_log_rows(list.w - 28.0);
        let total: f32 = laid.iter().map(|(_, h, _)| h + 4.0).sum();
        // Keep the chosen run's top (and as much of it as fits) in view.
        let chosen_at = order.get(chosen).copied();
        let mut cy = 0.0;
        let mut chosen_span = (0.0, 0.0);
        for (item, h, _) in laid.iter() {
            if *item == Item::Run(chosen_at.unwrap_or(usize::MAX)) {
                chosen_span = (cy, cy + h);
            }
            cy += h + 4.0;
        }
        let (scroll, scroll_max) = {
            let Some(log) = self.run_log.as_mut() else { return quads };
            log.scroll_max = (total - list.h).max(0.0);
            if log.follow {
                if chosen_span.0 < log.scroll {
                    log.scroll = chosen_span.0;
                } else if chosen_span.1 > log.scroll + list.h {
                    log.scroll = (chosen_span.1 - list.h).min(chosen_span.0);
                }
                log.follow = false;
            }
            log.scroll = log.scroll.clamp(0.0, log.scroll_max);
            (log.scroll, log.scroll_max)
        };
        let clip = |q: Quad| q.clipped((list.x * s).round(), (list.y * s).round(), (list.w * s).round(), (list.h * s).round());
        let mut drawn = Vec::new();
        let mut rows = Vec::new();
        let mut ry = list.y - scroll;
        for (item, h, lines) in laid.iter() {
            let (item, h) = (item.clone(), *h);
            let row = Rect::new(list.x, ry, list.w, h);
            ry += h + 4.0;
            if row.bottom() < list.y || row.y > list.bottom() {
                continue;
            }
            match item {
                Item::Head(_) => {
                    let (word, look, colour) = &lines[0];
                    let shown = self.text(gpu, word, *look);
                    self.put(&mut drawn, &shown, row.x + 14.0, row.y + 14.0 - shown.h / 2.0 + 2.0, *colour, 1.0);
                    self.solid(&mut drawn, Rect::new(row.x + 20.0 + shown.w, row.y + 16.0, row.w - shown.w - 34.0, 1.0), t.rule, 1.0);
                }
                Item::Run(at) => {
                    let card = self.board.runs[at].clone();
                    let is_chosen = chosen_at == Some(at);
                    if is_chosen {
                        drawn.extend(look.row_lit(&c, row));
                    }
                    // The head: its ending's lamp and word, kind, when, how long, model.
                    let (word, bad) = ending(&card.state);
                    let lamp = match &card.state {
                        State::Failed(_) => t.alarm,
                        State::Stopped => t.lamp_off,
                        State::Running => t.lamp_running,
                        State::Done => t.lamp_done,
                    };
                    drawn.extend(look.lamp(&c, row.x + 20.0, row.y + 14.0, 9.0, lamp, card.state != State::Stopped));
                    let took = card.ended.unwrap_or(now).saturating_sub(card.started);
                    let mut head = format!("{word} · {} · {} · {}", kind(&card.mode), when(card.started, now), agents::elapsed(took).to_uppercase());
                    let model = card.model.clone();
                    if let Some(model) = &model {
                        head.push_str(&format!(" · {}", super::chat::short_model(model).to_uppercase()));
                    }
                    // Its cost, last (cut first in a narrow log; the tip has it).
                    let cost = (self.cost_shown() && card.state != State::Running).then(|| crate::cost::call_detail(card.cost.as_ref()));
                    if cost.is_some() {
                        head.push_str(&format!(" · {}", crate::cost::call_words(card.cost.as_ref()).to_uppercase()));
                    }
                    let (shown, _) = self.fitted(gpu, &head, LOOK_HEAD, row.w - 44.0);
                    self.put(&mut drawn, &shown, row.x + 32.0, row.y + 14.0 - shown.h / 2.0, if bad && word == "FAILED" { t.alarm } else { t.ink2 }, 1.0);
                    let tip = match (&model, &cost) {
                        (Some(model), Some(cost)) => Some(format!("Run by {model} · {cost}")),
                        (Some(model), None) => Some(format!("Run by {model}")),
                        (None, Some(cost)) => Some(cost.clone()),
                        (None, None) => None,
                    };
                    if let Some(tip) = tip {
                        self.model_tip(Rect::new(row.x + 30.0, row.y + 4.0, shown.w + 4.0, 20.0), &tip);
                    }
                    let mut ly = row.y + 26.0;
                    for (line, look, colour) in lines {
                        let shown = self.text(gpu, line, *look);
                        self.put(&mut drawn, &shown, row.x + 14.0, ly, *colour, 1.0);
                        ly += self.logical_size(*look) + 6.0;
                    }
                    rows.push((row, at));
                }
            }
        }
        quads.extend(drawn.into_iter().map(clip));
        // A thin edge where more is cut off below.
        if scroll < scroll_max {
            quads.push(Quad::solid((list.x * s).round(), (list.bottom() * s).round(), (list.w * s).round(), silicon::px(1.0, s), t.rule, 1.0));
        }
        if let Some(log) = self.run_log.as_mut() {
            log.area = Some(area);
            log.list = list;
            log.rows = rows.into_iter().filter(|(r, _)| r.bottom() > list.y && r.y < list.bottom()).collect();
        }
        quads
    }

    /// `delve shot --runs open|board`: made-up runs, today's (one done with a
    /// long summary, one failed, one stopped) and earlier ones, with the log
    /// open (open) or only the board's DONE row (board). Nothing is read or
    /// written.
    pub fn shot_runs(&mut self, what: &str) -> Result<(), String> {
        let now = agents::now();
        let today = today_start(now);
        // Today's runs, a few minutes apart (never before midnight).
        let at = |ago: u64| now.saturating_sub(ago).max(today);
        let title = self.thought().title.clone();
        let focus = self.focus.clone();
        let card = |id: &str, mode: RunMode, request: &str, started: u64, took: u64, state: State, summary: &str, model: &str| Card {
            id: id.into(),
            mode,
            model: Some(model.into()),
            request: request.into(),
            focus: focus.clone(),
            started,
            ended: Some(started + took),
            // Made up, from how long it took; a stopped run has no figure.
            cost: (state != State::Stopped).then(|| crate::cost::Usage { input: 20 + took, output: took * 40, cache_read: took * 2_400, cache_write: took * 100, cost: Some(took as f64 * 0.00309) }),
            state,
            doing: String::new(),
            added: Vec::new(),
            touched: Vec::new(),
            summary: (!summary.is_empty()).then(|| summary.to_string()),
        };
        let opus = "claude/claude-opus-5-5";
        let sonnet = "claude/claude-sonnet-5-5";
        self.board.runs = vec![
            card("shot-run-1", RunMode::Expand, "", at(240), 380, State::Done,
                &format!("Added 4 pages around \"{title}\" and linked one that was already there.\n\n- **The Council of Nicaea (325)**: a child, sourced to the creed's text; read in full.\n- **Arius's letter to Eusebius**: a child, against; one source, an excerpt in a later collection, so it's marked DISPUTED.\n- **Athanasius, On the Incarnation**: a jump; the 1944 translation, read in excerpts.\n- **Origen's subordinationism**: a hunch; no primary I could reach.\n\nTwo labels wait for you (Ctrl+R). I couldn't reach the Greek text of the creed; that's a follow-up."),
                opus),
            card("shot-run-2", RunMode::Ask { question: "Did the early church read this as one God?".into() }, "Did the early church read this as one God?", at(1500), 610,
                State::Failed("Claude Code stopped: the usage limit for this login was reached. It resets at 9 pm.".into()), "", sonnet),
            card("shot-run-3", RunMode::Free, "Find who first argued this and add them", at(2900), 95, State::Stopped, "", opus),
            card("shot-run-4", RunMode::Free, "Label the link to the Nicene Creed documented", today.saturating_sub(86_400) + 15 * 3600, 22, State::Done, "Labelled the link from this page to **The Nicene Creed** DOCUMENTED (agent says). Nothing else changed.", opus),
            card("shot-run-5", RunMode::Expand, "", today.saturating_sub(3 * 86_400) + 10 * 3600, 540, State::Done, "Added 3 pages; one is a hunch. Found nothing I could source against it.", opus),
        ];
        match what {
            "open" => {
                self.open_run_log(false);
                if self.run_log.is_none() {
                    return Err("--runs open: the log didn't open".into());
                }
            }
            "board" => {}
            other => return Err(format!("--runs takes open or board, not '{other}'")),
        }
        self.relayout();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, started: u64, state: State) -> Card {
        Card {
            id: id.into(),
            mode: RunMode::Expand,
            model: None,
            request: String::new(),
            focus: "claim".into(),
            started,
            ended: Some(started + 60),
            state,
            doing: String::new(),
            added: Vec::new(),
            touched: Vec::new(),
            summary: Some("Added 3 pages".into()),
            cost: None,
        }
    }

    /// A long log (137 runs of 60-line summaries, as on Dec 10 2026) wraps
    /// once: the next frame reuses the rows, and a changed run, width or
    /// scale lays them out again.
    #[test]
    fn a_long_log_wraps_once_not_every_frame() {
        let dir = delve::testdir::TestDir::new("runlog-laid");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
        std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\n---\nShort.\n").unwrap();
        let mut scene = Scene::new(dir.to_path_buf());
        scene.motion = false;
        scene.resize(2548.0, 1402.0, 1.0);
        scene.go("claim", Instant::now(), false);
        scene.shot_runs("open").unwrap();
        let para = "Read both chapters whole from the PDF with all their endnotes, and checked each claim against the record it cites. ".repeat(6);
        scene.board.runs = (0..137u64)
            .map(|i| {
                let mut c = card(&format!("r{i}"), 1_000_000 + i, State::Done);
                c.summary = Some([para.as_str(); 12].join("\n"));
                c
            })
            .collect();
        let t0 = Instant::now();
        let first = scene.run_log_rows(720.0);
        let cold = t0.elapsed();
        let t1 = Instant::now();
        let again = scene.run_log_rows(720.0);
        let warm = t1.elapsed();
        eprintln!("137 runs laid out: first {cold:?}, next frame {warm:?}");
        assert_eq!(first.len(), 138, "a head and every run");
        assert!(std::rc::Rc::ptr_eq(&first, &again), "the next frame reuses the wrapped rows");
        assert!(warm * 10 < cold, "reusing is far cheaper than wrapping: {warm:?} vs {cold:?}");

        // A run's summary changes: laid again, with the new words.
        scene.board.runs[0].summary = Some("Only this.".into());
        let changed = scene.run_log_rows(720.0);
        assert!(!std::rc::Rc::ptr_eq(&first, &changed));
        assert!(changed.iter().any(|(_, _, lines)| lines.iter().any(|(w, _, _)| w == "Only this.")));
        // A narrower box: laid again.
        let narrow = scene.run_log_rows(500.0);
        assert!(!std::rc::Rc::ptr_eq(&changed, &narrow));
        // A bigger scale: laid again.
        scene.resize(2548.0, 1402.0, 2.0);
        let scaled = scene.run_log_rows(500.0);
        assert!(!std::rc::Rc::ptr_eq(&narrow, &scaled));
        // New fonts (a theme's, Studio's) forget what was drawn: laid again.
        scene.forget_drawn();
        let refaced = scene.run_log_rows(500.0);
        assert!(!std::rc::Rc::ptr_eq(&scaled, &refaced));
        // Closed: nothing kept.
        scene.run_log = None;
        assert!(scene.run_log_rows(720.0).is_empty());
    }

    /// Space (a character since winit 0.31) scrolls the log as Page Down.
    #[test]
    fn space_scrolls_the_log_as_page_down() {
        use winit::keyboard::{Key, NamedKey};
        let dir = delve::testdir::TestDir::new("runlog-space");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
        std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\n---\nShort.\n").unwrap();
        let mut scene = Scene::new(dir.to_path_buf());
        scene.motion = false;
        scene.resize(1440.0, 900.0, 1.0);
        scene.go("claim", Instant::now(), false);
        scene.shot_runs("open").unwrap();
        let now = Instant::now();
        scene.run_log.as_mut().unwrap().scroll_max = 10_000.0;
        scene.run_log_key(&Key::Named(NamedKey::PageDown), now);
        let page = scene.run_log.as_ref().unwrap().scroll;
        assert!(page > 0.0, "Page Down scrolls");
        scene.run_log_scroll(-f32::MAX);
        scene.run_log_key(&Key::Character(" ".into()), now);
        assert_eq!(scene.run_log.as_ref().unwrap().scroll, page, "Space scrolls a page");
    }

    #[test]
    fn newest_first_under_today_then_earlier() {
        let today = 1_000_000;
        let runs = vec![card("a", today - 10, State::Done), card("b", today + 50, State::Failed("x".into())), card("c", today + 500, State::Done), card("d", today - 90_000, State::Stopped)];
        assert_eq!(items(&runs, today), vec![Item::Head("TODAY"), Item::Run(2), Item::Run(1), Item::Head("EARLIER"), Item::Run(0), Item::Run(3)]);
        assert_eq!(order(&runs, today), vec![2, 1, 0, 3]);
        assert_eq!(done_today(&runs, today), 2, "failed runs are finished runs too");
        // Only earlier ones: no TODAY head; none at all: nothing.
        assert_eq!(items(&runs[3..], today), vec![Item::Head("EARLIER"), Item::Run(0)]);
        assert!(items(&[], today).is_empty());
    }

    #[test]
    fn failed_and_stopped_runs_say_so_in_words() {
        assert_eq!(ending(&State::Failed("limit".into())), ("FAILED", true));
        assert_eq!(ending(&State::Stopped), ("STOPPED", true));
        let mut failed = card("f", 0, State::Failed("the usage limit".into()));
        failed.summary = None;
        assert_eq!(said(&failed), vec!["Why it failed: the usage limit"]);
        let mut stopped = card("s", 0, State::Stopped);
        stopped.summary = None;
        assert!(said(&stopped)[0].starts_with("Stopped before it finished"));
        // The whole summary, every line, Markdown taken out.
        let mut long = card("l", 0, State::Done);
        long.summary = Some("Added **3** pages.\n\n- [[One]]\n- Two\n".into());
        assert_eq!(said(&long), vec!["Added 3 pages.", "One", "Two"]);
    }

    #[test]
    fn times_read_as_a_clock_today_and_a_date_before() {
        use crate::clock::start_of_day;
        // (The offset's parsing is tested in the library's clock.)
        // 2026-11-27 19:05 UTC; at -0500 that's 2:05 PM.
        let now = 1_795_806_300;
        let offset = -5 * 3600;
        assert_eq!(when_at(now, now, offset), "2:05 PM");
        assert_eq!(when_at(now - 86_400, now, offset), "YESTERDAY 2:05 PM");
        assert_eq!(when_at(now - 2 * 86_400 - 14 * 3600, now, offset), "NOV 25 12:05 AM");
        assert_eq!(when_at(now - 400 * 86_400, now, offset), "OCT 23 2025 2:05 PM");
        // Today began at local midnight.
        let start = start_of_day(now, offset);
        assert_eq!(when_at(start, now, offset), "12:00 AM");
        assert_eq!(when_at(start - 1, now, offset), "YESTERDAY 11:59 PM");
    }
}
