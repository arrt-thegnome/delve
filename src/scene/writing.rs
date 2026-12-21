//! Writing from the map: the footer's messages, undo, adding and renaming,
//! and a link's label, question and stance.

use super::*;

impl Scene {
    // ---- writing ----

    pub fn say(&mut self, text: String, error: bool) {
        self.said = Some(Said { text, error, until: crate::clock::now() + SAID_FOR });
    }

    /// Clears a footer message whose time is up. True when one went.
    pub fn said_expired(&mut self, now: Instant) -> bool {
        if self.said.as_ref().is_some_and(|s| now >= s.until) {
            self.said = None;
            return true;
        }
        false
    }

    /// Whether the selected link is a crux (7.6b-3b), from either end: the
    /// keys refuse there, and the bar's caps and the menu's row say why.
    pub(super) fn crux_link_selected(&self) -> bool {
        let Selection::Cell(group, index) = self.selection else { return false };
        group != Group::Siblings && self.list(group).get(index).is_some_and(|n| n.crux)
    }

    /// Says This link's crux line, for a label or stance key, when the
    /// selected link is a crux (7.6b-3b): it takes neither, so nothing is
    /// written. True when it is.
    pub(super) fn refuse_on_crux(&mut self) -> bool {
        if !self.crux_link_selected() {
            return false;
        }
        self.say(desk::CRUX_LINE.into(), true);
        true
    }

    /// Keeps a change for undo and shows it, or shows why it failed.
    pub(super) fn done(&mut self, result: Result<Change, String>) -> bool {
        match result {
            Ok(change) => {
                self.say(format!("{} · Ctrl+Z undoes", change.what), false);
                self.last_change = Some(change.what.clone());
                if let Some(paths) = self.synced_paths(&change) {
                    self.written.push((paths, change.what.clone()));
                }
                let (paths, unseen) = (change.paths(), self.target_unseen());
                self.undo.push(change);
                self.reload_own_write();
                self.target_wrote(&paths, &unseen);
                true
            }
            Err(error) => {
                self.say(error, true);
                false
            }
        }
    }

    pub fn undo(&mut self) {
        // Files sent to the system trash come back from there first
        // (`files_pane/act.rs`).
        if self.undo.last().is_some_and(|c| !c.trashed().is_empty()) {
            return self.files_untrash();
        }
        let Some(change) = self.undo.pop() else {
            self.say("Nothing to undo".into(), false);
            return;
        };
        let (mut paths, unseen) = (Vec::new(), self.target_unseen());
        match change.undo() {
            Ok(()) => {
                paths = change.paths();
                self.say(format!("Undid: {}", change.what), false);
                self.last_change = Some(format!("Undid: {}", change.what));
                if let Some(paths) = self.synced_paths(&change) {
                    self.written.push((paths, format!("Undid: {}", change.what)));
                }
                // A label confirmed in the open review list is waiting again
                // (its row is drawn hollow again, with no motion back).
                self.review.review_done.clear();
                self.review_filled.clear();
            }
            Err(error) => self.say(format!("Couldn't undo: {error}"), true),
        }
        self.reload();
        self.target_wrote(&paths, &unseen);
        if let Some((run, id)) = change.review_origin.as_deref().filter(|_| !paths.is_empty()) {
            self.debrief_undone(run, id);
        }
    }

    pub(super) fn group_of(role: Role) -> Group {
        match role {
            Role::Parent => Group::Parents,
            Role::Child => Group::Children,
            Role::Jump => Group::Jumps,
        }
    }

    /// Opens the add box. With no role given, the side that's selected decides.
    pub fn start_add(&mut self, role: Option<Role>) {
        let role = role.unwrap_or(match self.selection {
            Selection::Cell(Group::Parents, _) => Role::Parent,
            Selection::Cell(Group::Jumps, _) => Role::Jump,
            _ => Role::Child,
        });
        self.health_unask();
        self.modal_close(Modal::Status);
        self.find = Some(Find::new(Mode::Add(role)));
    }

    pub fn start_rename(&mut self) {
        let thought = self.thought();
        if thought.kind != Kind::Thought {
            let what = if thought.kind == Kind::Note { "a long note; rename it in its file (Ctrl+Alt+O)" } else { "from the root page (README); rename it there" };
            let text = format!("\"{}\" is {what}", thought.title);
            self.say(text, true);
            return;
        }
        let title = thought.title.clone();
        self.health_unask();
        self.modal_close(Modal::Status);
        self.find = Some(Find::with_query(Mode::Rename, title));
    }

    /// Steps the label of what's selected: the centre's own label, or the
    /// link to a neighbour. None, DOCUMENTED, DISPUTED, FALSE, then none.
    /// (Retained for unit tests; user `Ctrl+L` opens the standalone label picker.)
    #[cfg(test)]
    pub fn cycle_label(&mut self) {
        if self.refuse_on_fold() || self.refuse_on_crux() {
            return;
        }
        let next = |label: Label| match label {
            Label::None => Label::Documented,
            Label::Documented => Label::Disputed,
            Label::Disputed => Label::False,
            Label::False => Label::None,
        };
        let result = match self.selection {
            Selection::Center => {
                let label = next(self.thought().label);
                write::set_label(&self.graph, &self.focus.clone(), label)
            }
            Selection::Cell(Group::Siblings, _) => Err("siblings aren't linked to this thought, so there's no link to label".into()),
            Selection::Cell(group, index) => match self.list(group).get(index).cloned() {
                Some(n) => {
                    let old = self.trace_between(&self.focus.clone(), &n.id);
                    // An exposure or inference link can't be DOCUMENTED
                    // (`graph::documented_refusal`), so the step passes it.
                    let mut label = next(n.label);
                    if label == Label::Documented && matches!(n.known, Some(graph::Known::Exposure | graph::Known::Inference)) {
                        label = next(label);
                    }
                    let result = write::set_link_label(&self.graph, &self.focus.clone(), &n.id, label);
                    if self.done(result) {
                        self.relabelled(&self.focus.clone(), &n.id, old);
                    }
                    return;
                }
                None => return,
            },
        };
        self.done(result);
    }

    /// How the link between two pages is drawn now (None: no link).
    pub(super) fn trace_between(&self, a: &str, b: &str) -> Option<crate::silicon::Trace> {
        let n = self.graph.neighbours(a);
        [n.parents, n.children, n.jumps].into_iter().flatten().find(|x| x.id == b).map(|x| draw::trace_of(&x).0)
    }

    /// A link's label changed: its trace crossfades from how it was drawn
    /// (`old`) to how it's drawn now, where it's on the die.
    pub(super) fn relabelled(&mut self, a: &str, b: &str, old: Option<crate::silicon::Trace>) {
        let Some(old) = old else { return };
        if self.signals_traces_on() && self.trace_between(a, b) != Some(old) {
            self.relabels.insert(pair(a, b), (old, crate::clock::now()));
        }
    }

    /// Ctrl+/ on the centre: not a question, then open, then answered, then
    /// not a question again. On a name it says to go to it first.
    pub fn cycle_question(&mut self) {
        if self.selection != Selection::Center {
            self.say("Questions are set on the centre: Enter to go there, then Ctrl /".into(), true);
            return;
        }
        if self.refuse_question() {
            return;
        }
        let next = match self.thought().question {
            None => Some(Question::Open),
            Some(Question::Open) => Some(Question::Answered),
            Some(Question::Answered) => None,
        };
        let result = write::set_question(&self.graph, &self.focus.clone(), next);
        self.done(result);
    }

    /// When the centre is a hunch, position or work, says Ctrl+/ won't make
    /// it a question (that would write over its kind) and returns true.
    pub fn refuse_question(&mut self) -> bool {
        let Some(what) = question_refused(self.thought().what) else { return false };
        self.say(format!("{what} can't be a question; Ctrl / is for claims and plain pages"), true);
        true
    }

    /// Ctrl+; on a child: steps its link's stance, none, for, against, none.
    pub fn cycle_stance(&mut self) {
        if self.refuse_on_fold() || self.refuse_on_crux() {
            return;
        }
        let Selection::Cell(Group::Children, index) = self.selection else {
            self.say("For and against are on a child's link: select a child below the centre, then Ctrl ;".into(), true);
            return;
        };
        let Some(n) = self.list(Group::Children).get(index).cloned() else { return };
        let result = write::set_stance(&self.graph, &self.focus.clone(), &n.id, next_stance(n.stance));
        if self.done(result) {
            // It moves in the list when its stance changes; keep it selected.
            self.select(Group::Children, &n.id);
        }
    }

    /// "This link": sets the selected link's label to `label`.
    pub(super) fn set_selected_label(&mut self, label: Label) {
        if self.refuse_on_fold() || self.refuse_on_crux() {
            return;
        }
        let Selection::Cell(group, index) = self.selection else { return };
        if group == Group::Siblings {
            return;
        }
        let Some(n) = self.list(group).get(index).cloned() else { return };
        if n.label == label && !n.label_by_agent {
            return;
        }
        let old = self.trace_between(&self.focus.clone(), &n.id);
        let result = write::set_link_label(&self.graph, &self.focus.clone(), &n.id, label);
        if self.done(result) {
            self.relabelled(&self.focus.clone(), &n.id, old);
        }
    }

    /// "This link", on a child: sets its stance.
    pub(super) fn set_selected_stance(&mut self, stance: Stance) {
        if self.refuse_on_fold() || self.refuse_on_crux() {
            return;
        }
        let Selection::Cell(Group::Children, index) = self.selection else { return };
        let Some(n) = self.list(Group::Children).get(index).cloned() else { return };
        if n.stance == stance {
            return;
        }
        let result = write::set_stance(&self.graph, &self.focus.clone(), &n.id, stance);
        if self.done(result) {
            self.select(Group::Children, &n.id);
        }
    }

    /// Why `id` cannot be set as Home right now: `(plain reason, short tag)`.
    pub fn set_home_refusal(&self, id: &str) -> Option<(String, &'static str)> {
        let Some(thought) = self.graph.get(id) else {
            return Some((format!("there's no thought '{id}'"), "NOT FOUND"));
        };
        if thought.kind == Kind::Root || thought.path.is_none() {
            return Some(("synthetic Library root is not a page file".into(), "NOT A PAGE FILE"));
        }
        if thought.list {
            return Some((format!("\"{}\" is a list page, so it can't be Home", thought.title), "LIST PAGE"));
        }
        let has_other_home = self.graph.thoughts.values().any(|t| t.home && t.id != id);
        if thought.home && !has_other_home {
            return Some((format!("\"{}\" is already Home", thought.title), "ALREADY HOME"));
        }
        None
    }

    /// Sets `id` as the library's Home page (`home: true`), undoable via `Ctrl+Z`.
    pub fn set_home(&mut self, id: &str, _now: Instant) {
        let result = write::set_home(&self.graph, id);
        self.done(result);
    }
}
