//! Opening and closing a debrief (a card click, Ctrl+Shift+A, the run
//! log, Esc), and R (loading it into the chat, and which of the
//! two has the typing keys).

use super::*;

impl Scene {
    pub fn debrief_open(&self) -> bool {
        self.debrief.is_some()
    }

    /// The newest card with a debrief on the board, else the newest run.
    fn newest_debrief(&self) -> Option<Card> {
        self.board.agents.cards.iter().find(|c| readable(c)).cloned().or_else(|| self.board.runs.iter().filter(|c| readable(c)).max_by_key(|c| c.started).cloned())
    }

    /// Opens the run's debrief at its answer, in the side pane (beside the
    /// chat, if it's open: neither shuts the other out). Text being written
    /// is saved first, and the keys go to the debrief.
    pub fn open_debrief(&mut self, card: Card, now: Instant) -> bool {
        let debrief = crate::debrief::debrief(&self.graph, &card);
        self.open_debrief_with(card, debrief, now)
    }

    /// As `open_debrief`, with the debrief given (shots and tests). The map
    /// goes to the run's page (`run_page`), as a click on it would. Opened
    /// again this session, it goes to the first page stop still waiting
    /// instead, if one does. Page stops already handled now are stepped
    /// over (`Pane::step`), unless every one is.
    pub fn open_debrief_with(&mut self, card: Card, debrief: Debrief, now: Instant) -> bool {
        if !self.end_edit() {
            return false;
        }
        self.close_find();
        self.picker = None;
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        self.keys_to_map();
        // The settings had the notes' place: the debrief takes it.
        self.settings_pane = None;
        self.close_properties_under_pane();
        self.close_studio();
        self.health = None;
        self.close_files();
        self.close_doc_panes();
        self.player_gives_way();
        if self.like.open {
            self.toggle_like();
        }
        // The chat stays; a debrief it had loaded is another run's now.
        if let Some(loaded) = self.chat.as_mut().and_then(|p| p.chat.debrief.as_mut()) {
            loaded.open = false;
        }
        // The board card says REVIEWED once each page stop is handled; it
        // was opened before this session if it's there already.
        let again = self.walked.insert(card.id.clone(), debrief.stops.clone()).is_some();
        let handled = self.handled_of(&debrief.stops);
        let all = handled.iter().all(Option::is_some);
        let mut pane = Pane::new(card, debrief);
        pane.done_at_open = handled.iter().map(|h| h.is_some() && !all).collect();
        let page = self.run_page(&pane.card);
        self.debrief = Some(pane);
        self.page_mode_said_goes();
        self.target_opened();
        // A narrow window gives it the chat's room under the die.
        self.relayout();
        if let Some(to) = self.first_waiting().filter(|_| again) {
            self.debrief_at(to, now);
            return true;
        }
        match page {
            Some(Ok(id)) if id != self.focus => self.tour_goes(&id, now, true),
            Some(Err(why)) => self.say(why, false),
            _ => {}
        }
        true
    }

    /// The page a run's debrief opens on: an Ask's question page, else the
    /// centre it started from. Err says why the map stays (it's gone).
    fn run_page(&self, card: &Card) -> Option<Result<String, String>> {
        let id = match &card.mode {
            RunMode::Ask { .. } => card.added.iter().find(|id| self.graph.get(id).is_some_and(|p| p.question.is_some())).or(card.added.first())?.clone(),
            RunMode::Free | RunMode::Expand | RunMode::Garden | RunMode::Hunt if card.focus.is_empty() => return None,
            RunMode::Free | RunMode::Expand | RunMode::Garden | RunMode::Hunt => card.focus.clone(),
        };
        if self.graph.get(&id).is_some() {
            return Some(Ok(id));
        }
        let what = match &card.mode {
            RunMode::Ask { .. } => "This Ask's question page".to_string(),
            RunMode::Free | RunMode::Expand | RunMode::Garden | RunMode::Hunt => match self.board.records.get(&card.id).map(|r| r.focus_title.trim()).filter(|t| !t.is_empty()) {
                Some(title) => format!("\"{title}\""),
                None => "The page this run started from".to_string(),
            },
        };
        Some(Err(format!("{what} is gone from the map (archived or put back), so the map stays where it is")))
    }

    /// Esc, or the run's card again: the map or the page is back, with the
    /// chat if it's open, where the tour left it.
    pub fn close_debrief(&mut self) {
        if self.debrief.take().is_some() {
            self.clear_debrief_said();
            self.connects_from = None;
            if let Some(loaded) = self.chat.as_mut().and_then(|p| p.chat.debrief.as_mut()) {
                loaded.open = false;
            }
            self.notes = None;
            self.relayout();
        }
    }

    /// True when the open debrief's run is still on the What's running board.
    pub(super) fn debrief_on_board(&self) -> bool {
        self.debrief.as_ref().is_some_and(|p| self.board.agents.cards.iter().any(|c| c.id == p.run()))
    }

    /// Whether the chat's box has the typing keys: it's open, and no
    /// debrief beside it has them.
    pub fn chat_has_keys(&self) -> bool {
        self.chat.is_some() && self.debrief.as_ref().is_none_or(|d| d.chat_keys)
    }

    /// Gives the typing keys to the chat (true) or the debrief beside it.
    pub fn debrief_chat_keys(&mut self, chat: bool) {
        if let Some(pane) = self.debrief.as_mut() {
            pane.chat_keys = chat && self.chat.is_some();
        }
    }

    /// The open debrief, loaded in the chat (its run's, still open).
    pub(super) fn chat_has_this_debrief(&self) -> bool {
        let Some(run) = self.debrief.as_ref().map(|p| p.run().to_string()) else { return false };
        self.chat.as_ref().and_then(|p| p.chat.debrief.as_ref()).is_some_and(|l| l.run == run && l.open)
    }

    /// Why R can't act now, in words; None when it can. R needs a chat
    /// model that can chat (the chat's, or the default for a new one).
    pub(in crate::scene) fn reply_refused(&self) -> Option<String> {
        self.debrief.as_ref()?;
        let model = self.picked(crate::scene::Picking::Chat);
        // LOCAL: the chat it opens would call a paid model.
        if let Some(why) = self.local_refusal(crate::scene::line::Spend::Debrief, &model) {
            return Some(why);
        }
        crate::scene::chat::why_not(model.backend, crate::models::Mode::Chat, self.sign_ins.got.get(&model.backend)).map(|why| format!("R can't open the chat: {} can't chat ({why}); pick another model in the chat (Ctrl+J)", model.name()))
    }

    /// R in the debrief: the chat opens (or keeps what's in it) with the
    /// debrief loaded, and takes the typing keys. Its context gains the
    /// run's request, answer and stops, and the stop the user is on; each stop
    /// after this adds a Delve line. The chat still writes nothing.
    pub fn debrief_reply(&mut self) {
        if let Some(why) = self.reply_refused() {
            return self.say(why, false);
        }
        let Some(pane) = self.debrief.as_ref() else { return };
        let (loaded, words, count) = (pane.loaded(), pane.stop_words(self), pane.stops().len().saturating_sub(1));
        let request = pane.card.request.trim().to_string();
        if self.chat.is_none() {
            self.toggle_chat();
        }
        if !self.chat_has_this_debrief() {
            let Some(chat) = self.chat.as_mut() else { return };
            let again = chat.chat.debrief.is_some();
            let at = loaded.at;
            chat.chat.debrief = Some(loaded);
            let what = if request.is_empty() { "this run".to_string() } else { format!("\"{request}\"") };
            let plural = if count == 1 { "" } else { "s" };
            let text = format!("{} the debrief of {what} ({count} stop{plural}); now at stop {at}: {words}. Enter asks the Navigator; Shift+Enter sends it as a / run.", if again { "Now" } else { "Loaded" });
            self.chat_note(text);
        }
        self.debrief_chat_keys(true);
        self.relayout();
    }

    /// Ctrl+Shift+A: the newest debrief, or closes the one open when it's
    /// that one.
    pub fn toggle_debrief(&mut self, now: Instant) {
        let newest = self.newest_debrief();
        match (self.debrief.as_ref().map(|p| p.run().to_string()), newest) {
            (Some(open), Some(newest)) if open == newest.id => self.close_debrief(),
            (_, Some(newest)) => {
                self.open_debrief(newest, now);
            }
            (Some(_), None) => self.close_debrief(),
            (None, None) => self.say("No finished run to debrief (Ctrl+H lists them all)".into(), false),
        }
    }

    /// A click on a card: a finished one opens its debrief (or closes it
    /// when it's open); a running one goes to its pages, as it always has.
    pub(in crate::scene) fn card_clicked(&mut self, id: &str, now: Instant) {
        let Some(card) = self.board.agents.cards.iter().find(|c| c.id == id).cloned() else { return };
        if !readable(&card) {
            return self.go_to_card(id, now);
        }
        if self.debrief.as_ref().is_some_and(|p| p.run() == id) {
            self.close_debrief();
        } else {
            self.open_debrief(card, now);
        }
    }
}
