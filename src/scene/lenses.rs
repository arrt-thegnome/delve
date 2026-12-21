//! Lenses and review actions: the lens picker, accepting or putting back
//! what an agent proposed, the review note, and Delete (archiving the
//! centre).

use super::*;

impl Scene {
    // ---- lenses ----

    /// True when `thought` is inside the lens (or there's no lens).
    pub fn in_lens(&self, thought: &Thought) -> bool {
        in_lens_of(self.lens.as_deref(), &self.graph, thought)
    }

    /// Ctrl+Shift+L, or a click on the chip: the lens picker, on the lens
    /// that's on now.
    pub fn start_lens(&mut self) {
        let mut find = Find::new(Mode::Lens);
        let rows = self.find_results_for(Mode::Lens, "");
        find.chosen = rows.iter().position(|(id, _)| Some(id) == self.lens.as_ref()).unwrap_or(0);
        self.health_unask();
        self.modal_close(Modal::Status);
        self.find = Some(find);
    }

    /// Puts a lens on (None: "All") and keeps it for next time.
    pub fn set_lens(&mut self, lens: Option<String>) {
        // Cards fading back (or forward) to their new strength.
        if self.hover_motion_on() && lens != self.lens {
            self.lens_change = Some((self.lens.clone(), crate::clock::now()));
        }
        self.lens = lens;
        let what = match &self.lens {
            Some(lens) => format!("Lens: {}. Pages outside it are faded; Ctrl K finds inside it first", lens_name(lens)),
            None => "Lens: All".to_string(),
        };
        match write_lens(&self.lens_file, self.lens.as_deref()) {
            Ok(()) => self.say(what, false),
            Err(e) => self.say(format!("{what} (not kept for next time: {e})"), true),
        }
    }

    /// Ctrl+Shift+W: the work's link, when it's a web address. Says why not
    /// otherwise.
    pub fn work_link(&mut self) -> Option<String> {
        let thought = self.thought();
        let link = thought.work.as_ref().map(|w| w.link.trim().to_string()).unwrap_or_default();
        if link.is_empty() {
            let text = format!("\"{}\" has no link to open (a work's link: line)", thought.title);
            self.say(text, true);
            return None;
        }
        // Only web pages: a link an agent wrote never opens a file or a program.
        if let Err(why) = delve::web::only_web(&link) {
            self.say(why, true);
            return None;
        }
        Some(link)
    }

    /// True when Ctrl+Enter has something to do on the page: it's from an
    /// agent, or its file holds an agent's label not yet confirmed (accept
    /// confirms those too).
    pub fn can_accept(&self, id: &str) -> bool {
        // A held mark (DOCUMENTED on an exposure or inference link) can't be
        // confirmed, so on its own it gives Ctrl+Enter nothing to do.
        self.graph.get(id).is_some_and(|t| t.proposed) || self.graph.review().iter().any(|(page, other)| page == id && self.graph.held(page, other.as_deref()).is_none())
    }

    /// Accepts the selected thought if it's waiting for review.
    pub fn accept_selected(&mut self) {
        let Some(id) = self.selected_id(self.selection) else { return };
        let result = write::accept(&self.graph, &id);
        self.done(result);
    }

    /// Ctrl+Backspace on the centre: undoes what the latest agents changed
    /// in it, if it's still what they left. A thought an agent made is
    /// archived; one it changed gets its earlier text back. Either can be
    /// undone (Ctrl+Z).
    pub fn put_back(&mut self, now: Instant) {
        let id = self.focus.clone();
        // The rule and its refusals are the library's (`write::put_back_page`),
        // shared with the phone.
        let result = write::put_back_page(&self.dir.clone(), &self.graph, &self.board.agents, &id).map(|(change, archived)| {
            if archived {
                self.back(now);
                if self.focus == id {
                    self.go_home(now, false);
                }
            }
            change
        });
        self.done(result);
    }

    /// What agents changed in the centre, as markdown above its notes.
    pub(super) fn review_note(&self) -> Option<String> {
        let thought = self.thought();
        if thought.kind != Kind::Thought || !thought.proposed {
            return None;
        }
        let review = self.board.agents.review(thought.path.as_ref()?).filter(|r| !r.changed_since)?;
        let mut request: String = review.request.split_whitespace().collect::<Vec<_>>().join(" ");
        if request.chars().count() > 200 {
            request = request.chars().take(200).collect::<String>() + "…";
        }
        let who = if review.agents > 1 { format!(" ({} agents; the latest was asked)", review.agents) } else { String::new() };
        let mut out = match &review.before {
            None => format!("### New, from an agent\n\nAsked{who}: _{request}_\n\nCtrl+Enter accepts it · Ctrl+Backspace takes it out (to the archive)\n"),
            Some(before) => {
                let title = |id: &str| self.graph.get(id).map(|t| t.title.clone()).unwrap_or_else(|| id.to_string());
                let mut lines = crate::review::describe(before, &review.after, title);
                if lines.is_empty() {
                    lines.push("- Nothing you'd see changed.".into());
                }
                format!("### Changed by an agent\n\nAsked{who}: _{request}_\n\n{}\n\nCtrl+Enter accepts it · Ctrl+Backspace puts it back\n", lines.join("\n"))
            }
        };
        out.push_str("\n---\n\n");
        Some(out)
    }

    /// Delete: unlinks a selected neighbour; on the centre, asks once, then
    /// archives it and goes back.
    pub fn delete_selected(&mut self, now: Instant) {
        if self.refuse_on_fold() {
            return;
        }
        match self.selection {
            Selection::Cell(Group::Siblings, _) => self.say("siblings aren't linked to this thought; open it to change its links".into(), true),
            Selection::Cell(group, index) => {
                let Some(n) = self.list(group).get(index).cloned() else { return };
                let result = write::unlink(&self.graph, &self.focus.clone(), &n.id);
                self.done(result);
            }
            Selection::Center => self.archive_centre(now, "Press Delete again"),
        }
    }

    /// Archives the centre, asking first: the first call asks on the panel's screen
    /// (`again` says how to answer), a second one while that's on screen
    /// archives it and goes back. Delete and the menu's Archive… share it.
    pub(super) fn archive_centre(&mut self, now: Instant, again: &str) {
        let id = self.focus.clone();
        if self.thought().kind != Kind::Thought {
            let text = format!("\"{}\" isn't a thought file; Delve only archives thought files", self.thought().title);
            self.say(text, true);
            return;
        }
        // The second press counts only while the question is on screen.
        if !self.archive_asked(now) {
            let text = format!("{again} to archive \"{}\" (it moves to the archive; Ctrl+Z undoes)", self.thought().title);
            self.armed = Some((id, now + SAID_FOR));
            self.say(text, false);
            return;
        }
        self.armed = None;
        let result = write::archive(&self.dir.clone(), &self.graph, &id);
        if result.is_ok() {
            self.back(now);
            if self.focus == id {
                self.go_home(now, false);
            }
        }
        self.done(result);
    }

    /// True while archiving the centre has been asked and not run out.
    pub(super) fn archive_asked(&self, now: Instant) -> bool {
        self.armed.as_ref().is_some_and(|(armed, until)| *armed == self.focus && now < *until)
    }
}
