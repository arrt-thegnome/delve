//! Talking in the chat (moved out of `chat.rs` in split 1d): opening and
//! closing it, the input box's mouse, sending (and Shift+Enter's `/` run),
//! reading a reply while it streams, playing its map moves, stopping it
//! and scrolling.

use std::time::Instant;

use super::{short_model, spoken, Pane, Pending, Picking};
use crate::models::{self, Event, ModelId, Running, Turn, Who};
use crate::navigator::{Action, Chat};
use crate::plex::{Group, Selection};
use crate::scene::{Find, Mode, Scene};

impl Scene {
    // ---- the chat ----

    pub fn chat_open(&self) -> bool {
        self.chat.is_some()
    }

    /// The chat's model: the open chat's, else the one picked for it.
    pub(in crate::scene) fn chat_model(&self) -> ModelId {
        self.chat.as_ref().map(|p| p.chat.model.clone()).unwrap_or_else(|| self.picked(Picking::Chat))
    }

    /// Something is typed in the open chat's box.
    pub(in crate::scene) fn chat_typed(&self) -> bool {
        self.chat.as_ref().is_some_and(|p| !p.input.as_str().trim().is_empty())
    }

    pub(in crate::scene) fn chat_input_mouse_down(&mut self, lx: f32, ly: f32) -> bool {
        if !matches!(self.pane_shows(), crate::scene::side_pane::PaneShows::Chat | crate::scene::side_pane::PaneShows::Split) {
            return false;
        }
        let Some(hit) = self.chat.as_ref().and_then(|p| p.input_hit).filter(|h| self.here(h.rect) && h.rect.contains(lx, ly)) else { return false };
        self.debrief_chat_keys(true);
        let (phys, s) = (self.px(hit.look), self.scale);
        let Some(pane) = self.chat.as_mut() else { return false };
        pane.transcript_sel.select.clear();
        hit.mouse_down(&mut pane.input, &mut self.text, phys, s, lx);
        true
    }
    pub(in crate::scene) fn chat_input_mouse_drag(&mut self, lx: f32) -> bool {
        let Some(hit) = self.chat.as_ref().and_then(|p| p.input_hit).filter(|h| self.here(h.rect)) else { return false };
        let (phys, s) = (self.px(hit.look), self.scale);
        self.chat.as_mut().is_some_and(|p| hit.drag(&mut p.input, &mut self.text, phys, s, lx))
    }
    pub(in crate::scene) fn chat_input_mouse_up(&mut self) -> bool { self.chat.as_mut().is_some_and(|p| p.input.mouse_up()) }
    pub(in crate::scene) fn chat_input_dragging(&self) -> bool { self.chat.as_ref().is_some_and(|p| p.input.is_dragging()) }
    pub(in crate::scene) fn chat_input_click(&mut self, lx: f32, ly: f32) -> bool {
        let Some(hit) = self.chat.as_ref().and_then(|p| p.input_hit).filter(|h| self.here(h.rect) && h.rect.contains(lx, ly)) else { return false };
        self.debrief_chat_keys(true);
        let (phys, s) = (self.px(hit.look), self.scale);
        let Some(pane) = self.chat.as_mut() else { return false };
        hit.click(&mut pane.input, &mut self.text, phys, s, lx);
        true
    }

    /// True while a reply is on its way (Delve reads it every `POLL`).
    pub fn chat_waiting(&self) -> bool {
        self.chat.as_ref().is_some_and(|p| p.pending.is_some())
    }

    /// Ctrl+J: opens a fresh chat in the notes' place, or closes it (which
    /// stops a reply on its way, and brings the notes back).
    pub fn toggle_chat(&mut self) {
        if let Some(pane) = self.chat.take() {
            // A reply cut off by closing still spent: its ledger line.
            if let Some(run) = pane.pending.as_ref().and_then(|p| p.run.as_ref()) {
                let (model, usage) = (pane.chat.model.name(), run.usage());
                drop(pane);
                self.chat_spent(&model, usage, true);
            }
            if self.picker.as_ref().is_some_and(|p| p.picking == Picking::Chat) {
                self.picker = None;
            }
            self.notes = None;
            self.relayout();
            return;
        }
        // The text being written shares the panel: save it first.
        if !self.end_edit() {
            return;
        }
        self.close_find();
        // The settings had the notes' place: the chat takes it (the run
        // log, over the map, closes too). A debrief stays open beside it
        // (Nov 27 2026: they no longer shut each other out).
        self.run_log = None;
        self.modal_close(crate::scene::Modal::Status);
        self.settings_pane = None;
        self.close_properties_under_pane();
        self.close_studio();
        self.health = None;
        self.close_files();
        self.close_doc_panes();
        self.player_gives_way();
        // The chat takes the notes' place: the keys go back to the map.
        self.keys_to_map();
        let mut pane = Pane::new(Chat::new(self.dir.clone()));
        // Delve's question check: a test's or a shot's own, else the
        // window's (the saved index and Ollama).
        pane.checker = match self.dry.as_ref() {
            Some(dry) => dry.check.clone(),
            None => Some(super::check::library_checker(self.dir.clone())),
        };
        self.chat = Some(pane);
        // Asked for: its box has the typing keys, over a debrief.
        self.debrief_chat_keys(true);
        // A narrow window gives the chat more room under the die.
        self.relayout();
        self.sign_ins.check(Instant::now());
    }

    /// Delve's own line in the chat (a bar before it), the chat scrolled
    /// to it.
    pub(in crate::scene) fn chat_note(&mut self, text: String) {
        if let Some(pane) = self.chat.as_mut() {
            pane.chat.turns.push(Turn { who: Who::Note, text });
            pane.scroll = 0.0;
        }
    }

    /// Whether the chat has a run's debrief loaded (R): Shift+Enter can
    /// then send a message as a `/` run replying to it.
    pub fn chat_loaded(&self) -> bool {
        self.chat.as_ref().is_some_and(|p| p.chat.debrief.is_some())
    }

    /// Shift+Enter in the chat: what's typed goes as a new `/` run, from
    /// the centre, replying to the loaded debrief's run (its request and
    /// answer first in the message; `reply_to` in its `request.json`). A
    /// normal `/` run otherwise: the same lock, the 3 at once, its own card
    /// and debrief. False when nothing's typed.
    pub fn chat_send_run(&mut self) -> bool {
        let Some(pane) = self.chat.as_mut() else { return false };
        let text = pane.input.as_str().trim().to_string();
        if text.is_empty() {
            return false;
        }
        // LOCAL: a / run is paid; kept in the box.
        if let Some(why) = self.local_refusal(crate::scene::line::Spend::Reply, &self.agent_model()) {
            self.say(why, true);
            return true;
        }
        let Some(pane) = self.chat.as_mut() else { return false };
        if pane.pending.is_some() {
            // Its turn would land before the reply still coming: kept in the box.
            let who = spoken(&pane.chat.model);
            self.say(format!("{who} is still answering: Shift+Enter once it's done, or Esc to stop it"), false);
            return true;
        }
        let Some(loaded) = pane.chat.debrief.clone() else {
            self.say("Shift+Enter sends a / run replying to a debrief: press R in one first (Enter asks the Navigator)".into(), false);
            return true;
        };
        let to = crate::agents::ReplyTo { run: loaded.run.clone(), request: loaded.request.clone(), answer: loaded.answer.clone() };
        let (focus, title) = (self.focus.clone(), self.thought().title.clone());
        let started = match self.dry.as_mut() {
            Some(dry) => {
                let (message, meta) = crate::agents::reply_preview(&self.dir, &text, &focus, &title, to);
                dry.runs.push((format!("reply {}: {message}", loaded.run), ModelId::research()));
                dry.requests.push(meta);
                Ok(String::new())
            }
            None => self.board.agents.start_reply(&text, &focus, &title, to),
        };
        match started {
            Ok(run) => {
                if !run.is_empty() {
                    self.board.running_seen.insert(run);
                }
                if let Some(pane) = self.chat.as_mut() {
                    pane.cards.end_live();
                    pane.chat.turns.push(Turn { who: Who::User, text });
                    pane.input.clear();
                }
                self.chat_note(format!("Sent as a / run from \"{title}\", replying to run {}: it's on the board (What's running) and gets its own debrief.", loaded.run));
                self.say("Agent started, replying to the debrief. It's on the board (What's running)".into(), false);
            }
            Err(error) => {
                // Kept in the box, so it isn't lost.
                self.chat_note(format!("Couldn't start the / run: {error}"));
                self.say(format!("Couldn't start the agent: {error}"), true);
            }
        }
        true
    }

    /// Enter in the chat: sends what's typed, with the page the user is on.
    /// False when there's nothing typed (Enter then opens the selection).
    pub fn chat_send(&mut self) -> bool {
        let selected = match self.selection {
            Selection::Cell(..) => self.selected_id(self.selection),
            Selection::Center => None,
        };
        let Some(pane) = self.chat.as_mut() else { return false };
        let text = pane.input.as_str().trim().to_string();
        if text.is_empty() {
            return false;
        }
        if pane.pending.is_some() {
            let who = spoken(&pane.chat.model);
            self.say(format!("{who} is still answering; wait, or Esc stops it"), false);
            return true;
        }
        let model = pane.chat.model.clone();
        // LOCAL: kept in the box; nothing goes out.
        if let Some(why) = self.local_refusal(crate::scene::line::Spend::Chat, &model) {
            self.say(why, true);
            return true;
        }
        let why = self.model_why(&model, models::Mode::Chat);
        let Some(pane) = self.chat.as_mut() else { return false };
        if let Some(why) = why {
            // Kept in the box; nothing goes out.
            pane.chat.turns.push(Turn { who: Who::Note, text: format!("{} can't chat ({why}); pick another model", short_model(&model.name())) });
            pane.scroll = 0.0;
            return true;
        }
        // A new message ends the live run card ("not started").
        pane.cards.end_live();
        let call = pane.chat.send(&text, &self.graph, &self.focus, selected.as_deref(), &self.path);
        let turn = pane.chat.turns.len() - 1;
        pane.input.clear();
        pane.transcript_sel.select.clear();
        pane.scroll = 0.0;
        match self.dry.as_mut() {
            Some(dry) => {
                dry.calls.push((call, model));
                pane.pending = Some(Pending { run: None, events: Vec::new(), step: None });
            }
            // The registry read when the window opened: what the picker
            // listed is what's called (no config read on Enter).
            None => match models::start_with_registry(call, &model, &self.sign_ins.registry) {
                Ok(run) => pane.pending = Some(Pending { run: Some(run), events: Vec::new(), step: None }),
                Err(error) => pane.chat.turns.push(Turn { who: Who::Note, text: format!("Couldn't start {}: {error}", model.name()) }),
            },
        }
        // Delve checks a question against the library, off this thread.
        self.chat_check_start(turn, &text);
        true
    }

    /// Reads the reply on its way. True when anything came (redraw).
    pub fn chat_poll(&mut self, now: Instant) -> bool {
        // Delve's question check, if its answer came.
        let checked = self.chat_check_take();
        let events = match self.chat.as_mut().and_then(|p| p.pending.as_mut()).and_then(|p| p.run.as_mut()) {
            Some(run) => run.poll(),
            None => return checked,
        };
        if events.is_empty() {
            return checked;
        }
        self.chat_feed(events, now);
        true
    }

    /// What the call said (from `chat_poll`, or made up by a test or a
    /// shot). Done or an error ends the reply: it goes in the chat and its
    /// map moves are played.
    pub fn chat_feed(&mut self, events: Vec<Event>, now: Instant) {
        let Some(pending) = self.chat.as_mut().and_then(|p| p.pending.as_mut()) else { return };
        for event in &events {
            if let Event::Step(step) = event {
                pending.step = Some(step.clone());
            }
        }
        let ended = events.iter().any(|e| matches!(e, Event::Done { .. } | Event::Error(_)));
        pending.events.extend(events);
        if !ended {
            return;
        }
        let Some(pane) = self.chat.as_mut() else { return };
        let Some(pending) = pane.pending.take() else { return };
        let before = pane.chat.turns.len();
        let mut reply = pane.chat.receive(&pending.events, &self.graph, &self.focus);
        pane.scroll = 0.0;
        // A proposed run: a card under the reply's text, before its notes.
        let by = match pane.chat.turns.get(before).map(|t| &t.who) {
            Some(Who::Model(m)) => (m.clone(), before + 1),
            _ => (pane.chat.model.clone(), before),
        };
        let model = pane.chat.model.name();
        if let Some(run) = reply.run.take() {
            self.chat_card_from_reply(run, by.0, by.1);
        }
        // What it used: a real call's stream, or a made-up one's.
        let (usage, real) = match &pending.run {
            Some(run) => (run.usage(), true),
            None => (self.dry.as_ref().and_then(|d| d.usage).unwrap_or_default(), false),
        };
        drop(pending);
        self.chat_spent(&model, usage, real);
        // A box or a model list opened while the reply streamed: its moves
        // would land on top of it (Enter would then act on another page),
        // so they're named in the chat instead of played.
        if !reply.actions.is_empty() && self.modal_holds_keys() {
            let named: Vec<String> = reply.actions.iter().map(|a| self.move_words(a)).collect();
            let text = format!("Not played, because a box was open: {}.", named.join(" · "));
            if let Some(pane) = self.chat.as_mut() {
                pane.chat.turns.push(Turn { who: Who::Note, text });
            }
            return;
        }
        self.play(reply.actions, now);
    }

    /// A map move in words: go to "Title", select "Title", find "words".
    fn move_words(&self, action: &Action) -> String {
        let title = |id: &str| self.graph.get(id).map(|t| t.title.clone()).unwrap_or_else(|| id.to_string());
        match action {
            Action::Go(id) => format!("go to \"{}\"", title(id)),
            Action::Select(id) => format!("select \"{}\"", title(id)),
            Action::Find(words) => format!("find \"{words}\""),
        }
    }

    /// Plays a reply's map moves with the motions a click or a key has:
    /// GO zooms in like a click (history, the trail, the ring), SELECT
    /// glides the selection, FIND opens Find with the words.
    fn play(&mut self, actions: Vec<Action>, now: Instant) {
        for action in actions {
            match action {
                Action::Go(id) => self.go(&id, now, true),
                Action::Select(id) => {
                    let _ = Group::ALL.iter().any(|g| self.select(*g, &id));
                }
                Action::Find(words) => {
                    self.modal_close(crate::scene::Modal::Status);
                    self.find = Some(Find::with_query(Mode::Go, words));
                }
            }
        }
    }

    /// Esc while a reply streams: stops it. What came so far stays, then
    /// "Stopped." False when nothing was on its way.
    pub fn chat_stop(&mut self) -> bool {
        let Some(pane) = self.chat.as_mut() else { return false };
        let said = pane.streamed();
        let Some(mut pending) = pane.pending.take() else { return false };
        if let Some(run) = pending.run.as_mut() {
            run.stop();
        }
        if !said.is_empty() {
            pane.chat.turns.push(Turn { who: Who::Model(pane.chat.model.clone()), text: said });
        }
        pane.chat.turns.push(Turn { who: Who::Note, text: "Stopped.".into() });
        pane.scroll = 0.0;
        // A stopped call still spent: counted, its cost unknown unless the
        // stream said.
        let model = pane.chat.model.name();
        let (usage, real) = (pending.run.as_ref().map(Running::usage).unwrap_or_default(), pending.run.is_some());
        drop(pending);
        self.chat_spent(&model, usage, real);
        true
    }

    /// The wheel over the chat (or Page Up/Down): up shows earlier lines.
    pub fn chat_scroll(&mut self, by: f32) {
        if let Some(pane) = self.chat.as_mut() {
            pane.scroll = (pane.scroll - by).clamp(0.0, pane.scroll_max);
        }
    }
}
