//! The boxes that write or start a run: Enter in the add and rename box,
//! and opening the `/`, `?` and Expand boxes.

use super::*;

impl Scene {
    /// Enter in the add or rename box.
    pub(super) fn write_from_box(&mut self, mode: Mode, query: &str, chosen: Option<String>) {
        let focus = self.focus.clone();
        match mode {
            Mode::Rename => {
                let result = write::rename(&self.graph, &focus, query);
                self.done(result);
            }
            Mode::Add(_) if chosen.as_deref() == Some(TAKEN) => {
                // (The TAKEN row, which LOOK UP may come before.)
                let text = self.find_results_for(mode, query).into_iter().find(|(id, _)| id == TAKEN).map(|(_, what)| what).unwrap_or_default();
                self.say(text, true);
            }
            Mode::Add(role) if chosen.as_deref() == Some(find::LOOK_UP) => self.start_lookup(role, query),
            Mode::Add(role) => {
                let result = match chosen.filter(|id| !id.is_empty()) {
                    Some(id) => write::link(&self.graph, &focus, role, &id).map(|c| (id, c)),
                    None => write::add(&self.dir.clone(), &self.graph, query, Some((&focus, role)), false),
                };
                let added = result.as_ref().ok().map(|(id, _)| id.clone());
                if self.done(result.map(|(_, c)| c)) {
                    if let Some(id) = added {
                        self.select(Self::group_of(role), &id);
                    }
                }
            }
            Mode::Agent => {
                // (A box opened on LINE, then LOCAL: refused here too.)
                if let Some(why) = self.local_refusal(line::Spend::Agent, &self.agent_model()) {
                    self.find = Some(Find::with_query(Mode::Agent, query));
                    return self.say(why, true);
                }
                let title = self.thought().title.clone();
                // A selected name is "that" in "link this to that".
                let selected = match self.selection {
                    Selection::Cell(..) => self.selected_id(self.selection).and_then(|id| self.graph.get(&id).map(|t| (id, t.title.clone()))),
                    Selection::Center => None,
                };
                match self.board.agents.start(query, &focus, &title, selected.as_ref().map(|(id, t)| (id.as_str(), t.as_str()))) {
                    Ok(run) => {
                        // Seen running now, so even a run that fails before
                        // the next check says so on the panel's screen.
                        self.board.running_seen.insert(run);
                        self.say("Agent started. It's on the board (What's running); what it proposes is marked for your review".into(), false)
                    }
                    Err(error) => {
                        self.say(format!("Couldn't start the agent: {error}"), true);
                        // Keep what was said, so it isn't lost.
                        self.find = Some(Find::with_query(Mode::Agent, query));
                    }
                }
            }
            Mode::Ask => self.ask_now(query),
            Mode::Expand => self.expand_now(),
            Mode::Go | Mode::Lens | Mode::Review | Mode::Commands { .. } => {}
        }
    }

    /// The `/` box: ask an agent, starting from the centre.
    /// LOCAL refuses it (a `/` run is paid): said, and no box opens.
    pub fn start_agent_box(&mut self) {
        if let Some(why) = self.local_refusal(line::Spend::Agent, &self.agent_model()) {
            return self.say(why, true);
        }
        self.health_unask();
        self.modal_close(Modal::Status);
        self.find = Some(Find::new(Mode::Agent));
    }

    /// `?`: the box for a question to answer on the map, under the centre.
    /// LOCAL refuses it on a paid model.
    pub fn start_ask_box(&mut self) {
        if let Some(why) = self.local_refusal(line::Spend::Ask, &self.ask_model) {
            return self.say(why, true);
        }
        self.health_unask();
        self.modal_close(Modal::Status);
        self.find = Some(Find::new(Mode::Ask));
    }

    /// Ctrl+Shift+E: the Expand box, showing the model it will run on;
    /// Enter starts it (its neighbourhood, proposed). LOCAL refuses it on
    /// a paid model.
    pub fn start_expand(&mut self) {
        if let Some(why) = self.local_refusal(line::Spend::Expand, &self.expand_model) {
            return self.say(why, true);
        }
        self.health_unask();
        self.modal_close(Modal::Status);
        self.find = Some(Find::new(Mode::Expand));
    }
}
