//! Moving through a debrief and finding its stops: a run finishing,
//! scrolling, stepping the tour (the map, the lit links and the chat
//! follow it), where the stop's parts are, and a click in the reading
//! frame.

use super::finish::Step;
use super::*;

/// How what's said of a preview, and of a decision refused in one or while
/// something is over the stop (`COVERED`), starts (`covered_said_goes`
/// takes it away).
pub(super) const PREVIEW_SAID: &str = "Preview · Esc returns to the review";
pub(super) const COVERED: &str = "Esc, then decide";
pub(super) const PREVIEW_REFUSED: &str = "Esc, then decide: this is a preview";
pub(super) const LIST_REFUSED: &str = "Esc, then decide: the list is over the stop";
const LIST_STEP: &str = "List open · Esc to close it before stepping";

impl Scene {
    /// After the agents are polled: a run that finished while Delve watched
    /// it says so on the panel's screen (its debrief opens only when the user asks), and
    /// the run log's runs are read again when the board's cards changed.
    pub fn agents_polled(&mut self) {
        let mut answered = Vec::new();
        for card in &self.board.agents.cards {
            if card.state == State::Running {
                self.board.running_seen.insert(card.id.clone());
            } else if self.board.running_seen.remove(&card.id) && readable(card) {
                answered.push(matches!(card.state, State::Failed(_)));
            }
        }
        let ids: std::collections::HashSet<&str> = self.board.agents.cards.iter().map(|c| c.id.as_str()).collect();
        self.board.running_seen.retain(|id| ids.contains(id.as_str()));
        // The board changed (a run finished, started or was put away): the
        // log's runs again, and the DONE row's count with them.
        let board: Vec<(String, bool)> = self.board.agents.cards.iter().map(|c| (c.id.clone(), c.state == State::Running)).collect();
        if self.board.runs_board.as_ref() != Some(&board) {
            self.board.runs_board = Some(board);
            self.refresh_runs();
        }
        match answered.as_slice() {
            [] => {}
            [false] => self.say("The agent answered · click its card for the debrief · Ctrl+Shift+A".into(), false),
            [true] => self.say("The agent stopped with an error · click its card to read why · Ctrl+Shift+A".into(), true),
            many => self.say(format!("{} agents finished · click a card for its debrief · Ctrl+Shift+A the newest", many.len()), false),
        }
    }

    /// The wheel over the debrief, Page Up/Down, Space: down is > 0.
    pub fn debrief_scroll(&mut self, by: f32) {
        if let Some(pane) = self.debrief.as_mut() {
            pane.scroll = (pane.scroll + by).clamp(0.0, pane.scroll_max);
        }
    }

    pub(super) fn step_to(&self, by: isize) -> Result<Step, &'static str> {
        if self.debrief_list_shows() {
            return Err(LIST_STEP);
        }
        let pane = self.debrief.as_ref().ok_or("No review is open")?;
        if pane.ended && by > 0 {
            return self.next_waiting();
        }
        pane.step_destination(by)
    }

    /// Steps the tour `by` stops; a stop on a page moves the map there, with
    /// the zoom (a cut with motion off). Past the last stop is the review's
    /// end, and from there the first page waiting. Nothing moves on its own.
    pub fn debrief_step(&mut self, by: isize, now: Instant) {
        match self.step_to(by) {
            Ok(Step::Stop(at)) => self.debrief_at(at, now),
            Ok(Step::End) => self.debrief_end(now),
            Err(why) => self.say(why.into(), false),
        }
    }

    /// The tour moved to another stop: the map, the run's lit links, Just
    /// changed and the chat follow it (`tell`: not back from the end to the
    /// stop the chat was told last).
    fn debrief_moved(&mut self, now: Instant, tell: bool) {
        let Some(pane) = self.debrief.as_ref() else { return };
        let page = pane.page_of(pane.stop()).map(str::to_string);
        if let Some(id) = page.filter(|id| self.graph.get(id).is_some()) {
            self.tour_goes(&id, now, true);
        }
        self.target_entered();
        self.debrief_settled(now);
        if tell {
            self.debrief_tells_chat();
        }
    }

    /// The map is where the stop shown wants it: the fold, the run's lit
    /// links and Just changed follow.
    pub(super) fn debrief_settled(&mut self, now: Instant) {
        let Some(pane) = self.debrief.as_ref() else { return };
        let at = pane.at;
        let page_stop = matches!(pane.active_stop(), Some(Stop::Page(_)));
        let total = pane.stops().len().saturating_sub(1);
        // The fold opens for the run's pages only while a page stop is up
        // on its page (`connects.rs`): fold again (or open) now. (What was
        // said about a preview just left goes with it.)
        self.relayout();
        // The run's links draw in once the map move lands (a cut with
        // motion off).
        self.connects_from = page_stop.then(|| self.arrived.as_ref().map_or(now, |(lands, _)| *lands).max(now)).filter(|_| self.signals_traces_on());
        // In Just changed, unless what the step came with (Keep strong's
        // tally, said just now) is being said.
        let fresh = Instant::now() + crate::scene::SAID_FOR - std::time::Duration::from_millis(200);
        self.page_mode_said_goes();
        let quiet = self.said.as_ref().is_none_or(|s| s.text.starts_with("Debrief · ") || s.until < fresh);
        if let Some(c) = self.stop_connects().filter(|_| quiet) {
            let n = c.lit().len();
            let lit = match n {
                _ if !c.known => "this run kept no copies, so its links aren't known".to_string(),
                0 => "no link here is this run's".to_string(),
                1 => "this run made 1 link here".to_string(),
                n => format!("this run made {n} links here"),
            };
            self.say(format!("Debrief · stop {at} of {total} · {lit}"), false);
        } else {
            self.clear_debrief_said();
        }
    }

    /// A preview ended at the stop it left: settled there as a move is,
    /// but what else was being said stays said.
    pub(super) fn debrief_resumed(&mut self, now: Instant) {
        self.covered_said_goes();
        self.page_mode_said_goes();
        self.clear_debrief_said();
        let said = self.said.take();
        self.debrief_settled(now);
        if said.is_some() {
            self.said = said;
        }
    }

    /// Takes a preview's hint off the panel once no page is previewed, and
    /// "Esc, then decide" once what covered the stop (the guide, a preview,
    /// the list) is gone or under another. Asked on every layout and frame,
    /// so no way out of one leaves it there.
    pub(in crate::scene) fn covered_said_goes(&mut self) {
        let Some(said) = self.said.as_ref() else { return };
        let was = |start: &str| said.text.starts_with(start);
        // (Esc closes what's over a preview first, then leaves it.)
        let preview = was(PREVIEW_SAID) && (self.over_reader().is_some() || self.previewing().is_none());
        let refused = was(COVERED) && self.covered_refused().as_ref() != Some(&said.text);
        if preview || refused || (was(LIST_STEP) && !self.debrief_list_shows()) {
            self.said = None;
        }
    }

    /// The chat with this debrief loaded follows the tour, in a line.
    pub(super) fn debrief_tells_chat(&mut self) {
        let Some((at, words)) = self.debrief.as_ref().map(|p| (p.at, p.stop_words(self))) else { return };
        if self.chat_has_this_debrief() {
            if let Some(loaded) = self.chat.as_mut().and_then(|p| p.chat.debrief.as_mut()) {
                loaded.at = at;
            }
            self.chat_note(format!("Now at stop {at}: {words}"));
        }
    }

    /// The pane's two parts when split: the debrief above, the chat below.
    pub(in crate::scene) fn split_rects(&self) -> (Rect, Rect) {
        let r = self.layout.notes;
        if let Some(chat) = self.debrief_chat_beside() {
            return (r, chat);
        }
        let top = (r.h * 0.5).round();
        (Rect::new(r.x, r.y, r.w, top), Rect::new(r.x, r.y + top, r.w, r.h - top))
    }

    /// The open debrief is `run`'s (its card closed: it goes with it).
    pub(in crate::scene) fn debrief_is_of(&self, run: &str) -> bool {
        self.debrief.as_ref().is_some_and(|p| p.run() == run)
    }

    /// Where the stop's group row and body are: as last drawn (when that
    /// was in `frame`), else where they'd go in it.
    pub(in crate::scene) fn debrief_parts(&self, frame: Rect) -> StopParts {
        let drawn = self.debrief.as_ref().and_then(|p| p.parts).filter(|p| frame.contains(p.body.x + 1.0, p.body.y + 1.0));
        drawn.unwrap_or_else(|| {
            let top = frame.y + 22.0;
            let body_y = top + 100.0;
            StopParts {
                rail: Some(Rect::new(frame.x + 10.0, top + 29.0, frame.w - 20.0, 24.0)),
                body: Rect::new(frame.x + 2.0, body_y, frame.w - 4.0, (frame.bottom() - 10.0 - body_y).max(20.0)),
                grading: None,
            }
        })
    }

    /// A click in the reading frame: which of the debrief and the chat
    /// it's in gets the typing keys.
    pub(in crate::scene) fn debrief_clicked(&mut self, x: f32, y: f32) {
        if self.debrief.is_none() {
            return;
        }
        if self.chat_pane_rect().is_some_and(|r| r.contains(x, y)) {
            self.debrief_chat_keys(true);
        } else if self.debrief_pane_rect().is_some_and(|r| r.contains(x, y)) {
            self.debrief_chat_keys(false);
        }
    }

    /// Goes straight to the stop at `at` (shots and tests), the map with it.
    pub fn debrief_at(&mut self, at: usize, now: Instant) {
        let Some(pane) = self.debrief.as_mut() else { return };
        let was = pane.at;
        if pane.go_to(at) {
            let tell = pane.at != was;
            self.debrief_moved(now, tell);
        }
    }

    /// The page K, D and Q act on: the shown stop's, when it's a page stop
    /// and that page is the centre. Err says why there's none.
    pub(super) fn stop_page(&self) -> Result<String, String> {
        if let Some(why) = self.covered_refused() {
            return Err(why);
        }
        let pane = self.debrief.as_ref().ok_or("no debrief is open")?;
        if pane.ended {
            return Err("This is the end of the review: → opens the next page waiting, to decide there".into());
        }
        let Stop::Page(i) = pane.stop() else {
            return Err(match pane.stop() {
                Stop::Answer => "This is the answer: → steps to the pages, then keep, doubt or question there".into(),
                Stop::Fix(_) => "A proposed fix is yours to make: Ctrl+E writes the page".into(),
                Stop::Open(i) => format!("This is left open {}; nothing to keep or doubt here", self.about_title(&pane.debrief.followups[i])),
                Stop::Page(_) => unreachable!("a page stop returned above"),
            });
        };
        let stop = &pane.debrief.stops[i];
        if self.graph.get(&stop.id).is_none() {
            return Err(format!("\"{}\" is gone from the map (archived or put back)", self.stop_title(stop)));
        }
        Ok(stop.id.clone())
    }
}
