//! Acting at a stop: K keep, Shift+K keep strong, D doubt, Q question (each
//! one Ctrl+Z), which page stops are handled or still waiting, and the
//! keys the debrief takes.

use super::*;

impl Scene {
    /// K at a page stop: keep. Accepts the page as Ctrl+Enter does (takes
    /// "from an agent" off it and confirms the labels in its file), and
    /// confirms the agent's labels on links to it written in other pages'
    /// files, in one Ctrl+Z. The user has read the stop, so it stops waiting.
    pub fn debrief_keep(&mut self) {
        self.target_check();
        let id = match self.can_keep() {
            Ok(id) => id,
            Err(why) => return self.refuse(why),
        };
        let title = self.page_title(&id);
        let rows = self.review_label_rows();
        let kept = self.keep_page(&id, &rows);
        if kept.changes.is_empty() {
            return self.say(kept.problem.unwrap_or_else(|| "Nothing was kept".into()), true);
        }
        let n = kept.labels;
        let plural = if n == 1 { "" } else { "s" };
        let what = match (kept.accepted, n) {
            (true, 0) => format!("Kept \"{title}\" (yours now)"),
            (true, _) => format!("Kept \"{title}\" (yours now, {n} agent label{plural} confirmed)"),
            (false, _) => format!("Confirmed {n} agent label{plural} on \"{title}\""),
        };
        let warning = kept.problem.map(|why| format!("{what}, but not all of it: {why}"));
        self.finish_decision(id, Ok(Change::joined(kept.changes, what)), warning);
    }

    /// Walk forward in review order, wrapping once for pages skipped earlier.
    fn finish_decision(&mut self, id: String, result: Result<Change, String>, warning: Option<String>) {
        let Some(pane) = self.debrief.as_ref() else { return };
        let (run, at) = (pane.run().to_owned(), pane.at);
        if !self.done(result.map(|mut change| {
            change.review_origin = Some(Box::new((run, id)));
            change
        })) {
            return;
        }
        if let Some(warning) = warning {
            return self.say(warning, true);
        }
        let waiting = self.handled();
        let Some(pane) = self.debrief.as_ref() else { return };
        let stops = pane.stops();
        let next = (at + 1..stops.len()).chain(0..at).find(|&i| matches!(stops[i], Stop::Page(j) if waiting[j].is_none()));
        if next.is_some() || waiting.iter().all(Option::is_some) {
            self.debrief_after_write(next);
        }
    }

    /// True when the page, or a link to it, still waits for the user.
    pub(super) fn waits(&self, id: &str, rows: &[crate::scene::ReviewRow]) -> bool {
        self.can_accept(id) || rows.iter().any(|r| (r.page == id || r.other.as_deref() == Some(id)) && self.graph.held(&r.page, r.other.as_deref()).is_none())
    }

    /// Why a mark on the page, or on a link to it, can't be kept: DOCUMENTED
    /// on an exposure or inference link (`Graph::held`).
    pub(super) fn held_on(&self, id: &str, rows: &[crate::scene::ReviewRow]) -> Option<String> {
        rows.iter().filter(|r| r.page == id || r.other.as_deref() == Some(id)).find_map(|r| self.graph.held(&r.page, r.other.as_deref()))
    }

    /// Keeps one page, as K does, writing each file but not yet pushing the
    /// undo: accepts it (its own label and the links in its own file), then
    /// confirms the agent's labels on links to it in other pages' files.
    fn keep_page(&self, id: &str, rows: &[crate::scene::ReviewRow]) -> Kept {
        let title = self.page_title(id);
        let rows: Vec<&crate::scene::ReviewRow> = rows.iter().filter(|r| r.page == id || r.other.as_deref() == Some(id)).collect();
        let mut kept = Kept::default();
        if self.can_accept(id) {
            match write::accept(&self.graph, id) {
                Ok(change) => {
                    kept.changes.push(change);
                    kept.accepted = true;
                    kept.labels += rows.iter().filter(|r| r.page == id && self.graph.held(&r.page, r.other.as_deref()).is_none()).count();
                    // A held mark in the page's own file stays waiting: say so.
                    if let Some(why) = rows.iter().filter(|r| r.page == id).find_map(|r| self.graph.held(&r.page, r.other.as_deref())) {
                        kept.problem.get_or_insert(why);
                    }
                }
                Err(why) => kept.problem = Some(format!("\"{title}\" wasn't accepted: {why}")),
            }
        }
        // Rows in the page's own file go with accept; if it failed, they
        // can't be written either (same file), so they're left waiting.
        for row in rows.iter().filter(|r| r.page != id) {
            let result = match &row.other {
                None => write::confirm_label(&self.graph, &row.page),
                Some(other) => write::confirm_link_label(&self.graph, &row.page, other),
            };
            match result {
                Ok(change) => {
                    kept.changes.push(change);
                    kept.labels += 1;
                }
                Err(why) => kept.problem = Some(why),
            }
        }
        kept
    }

    /// What Shift+K would do now: the run's pages still waiting that it
    /// keeps (graded Strong), and those it leaves for the user with why (doubted
    /// by him, a follow-up made a question under it, or graded Weak or
    /// Follow up), in tour order.
    pub(in crate::scene) fn keep_all_plan(&self) -> KeepAll {
        let mut plan = KeepAll::default();
        let Some(pane) = self.debrief.as_ref() else { return plan };
        let rows = self.review_label_rows();
        for stop in &pane.debrief.stops {
            let Some(page) = self.graph.get(&stop.id) else { continue };
            if !self.waits(&stop.id, &rows) {
                continue;
            }
            let why = if page.label == Label::Disputed && !page.label_by_agent {
                Some(Held::Doubted)
            } else if self.asked(stop) {
                Some(Held::Questioned)
            } else if self.target_changed(&stop.id) {
                Some(Held::Changed)
            } else {
                match stop.grade {
                    Grade::Strong => None,
                    Grade::Weak => Some(Held::Weak),
                    Grade::FollowUp => Some(Held::FollowUp),
                }
            };
            match why {
                Some(why) => plan.left.push((stop.id.clone(), why)),
                None => plan.keep.push(stop.id.clone()),
            }
        }
        plan
    }

    /// True when one of the stop's follow-ups is a page under it (Q made
    /// it). Walks the map's links, so only for a stop with follow-ups.
    fn asked(&self, stop: &crate::debrief::Stop) -> bool {
        if stop.followups.is_empty() {
            return false;
        }
        let children = self.graph.neighbours(&stop.id).children;
        stop.followups.iter().any(|f| children.iter().any(|c| self.graph.get(&c.id).is_some_and(|p| p.title.trim().eq_ignore_ascii_case(f.trim()))))
    }

    /// Each of these page stops handled, or still waiting (None), in order.
    pub(super) fn handled_of(&self, stops: &[crate::debrief::Stop]) -> Vec<Option<Handled>> {
        // A merge mark waits too, for both its pages (the user decides it).
        let merges = self.graph.merges().into_iter().flat_map(|(drop, mark)| [drop, mark.keep]);
        let review: std::collections::HashSet<String> = self.graph.review().into_iter().flat_map(|(page, other)| std::iter::once(page).chain(other)).chain(merges).collect();
        stops
            .iter()
            .map(|stop| {
                let Some(page) = self.graph.get(&stop.id) else { return Some(Handled::Gone) };
                if page.label == Label::Disputed && !page.label_by_agent {
                    Some(Handled::Doubted)
                } else if self.asked(stop) {
                    Some(Handled::Questioned)
                } else if page.proposed || review.contains(&stop.id) {
                    None
                } else {
                    Some(Handled::Kept)
                }
            })
            .collect()
    }

    /// The open debrief's page stops, handled or waiting, by `Debrief::stops`.
    pub(in crate::scene) fn handled(&self) -> Vec<Option<Handled>> {
        self.debrief.as_ref().map(|p| self.handled_of(&p.debrief.stops)).unwrap_or_default()
    }

    /// True when the run's debrief was opened this session and each of its
    /// page stops is handled: its board card says REVIEWED, not DONE.
    pub(in crate::scene) fn reviewed(&self, run: &str) -> bool {
        self.walked.get(run).is_some_and(|stops| !stops.is_empty() && self.handled_of(stops).iter().all(Option::is_some))
    }

    /// The first page stop still waiting, by its place in the tour.
    pub(super) fn first_waiting(&self) -> Option<usize> {
        let handled = self.handled();
        let pane = self.debrief.as_ref()?;
        pane.stops().into_iter().position(|s| matches!(s, Stop::Page(i) if handled.get(i).is_some_and(Option::is_none)))
    }

    /// Shift+K: keep strong. Keeps every Strong page of the run still waiting,
    /// as K does one, except those the user doubted or questioned
    /// (`keep_all_plan`). One Ctrl+Z undoes the lot. Then the tour goes to
    /// the first page still waiting, if it isn't at one.
    pub fn debrief_keep_all(&mut self, now: Instant) {
        if self.debrief.is_none() {
            return self.say("no debrief is open".into(), false);
        }
        self.target_check();
        let plan = match self.can_keep_all() {
            Ok(plan) => plan,
            Err(why) => {
                let covered = self.covered_refused().is_some();
                self.say(why, false);
                // (A preview, or the list, keeps the stop under it.)
                if !covered {
                    self.go_first_waiting(now);
                }
                return;
            }
        };
        let left = plan.left_words();
        let (mut changes, mut problems) = (Vec::new(), Vec::new());
        let (mut pages, mut labels) = (0, 0);
        for id in &plan.keep {
            // Read the map again after each page: a link between two of the
            // run's pages is confirmed once, and the next page sees it so.
            let rows = self.review_label_rows();
            if self.graph.get(id).is_none() || !self.waits(id, &rows) {
                continue;
            }
            let kept = self.keep_page(id, &rows);
            if kept.accepted {
                pages += 1;
            }
            labels += kept.labels;
            problems.extend(kept.problem);
            if !kept.changes.is_empty() {
                changes.extend(kept.changes);
                self.graph = crate::graph::load(&self.dir);
            }
        }
        if changes.is_empty() {
            self.reload();
            return self.say(problems.into_iter().next().unwrap_or_else(|| "Nothing was kept".into()), true);
        }
        let s = |n: usize| if n == 1 { "" } else { "s" };
        let mut what = match (pages, labels) {
            (0, _) => format!("Confirmed {labels} agent label{} from this run", s(labels)),
            (_, 0) => format!("Kept {pages} page{} from this run", s(pages)),
            _ => format!("Kept {pages} page{} from this run, {labels} agent label{} confirmed", s(pages), s(labels)),
        };
        if !plan.left.is_empty() {
            what.push_str(&format!("; {left}"));
        }
        self.done(Ok(Change::joined(changes, what.clone())));
        if let Some(why) = problems.first() {
            self.say(format!("{what}, but not all of it: {why}"), true);
        }
        self.go_first_waiting(now);
    }

    /// The tour to the first page stop still waiting, the map with it, when
    /// the stop shown isn't one that waits.
    fn go_first_waiting(&mut self, now: Instant) {
        let Some(to) = self.first_waiting() else { return };
        let handled = self.handled();
        let here = self.debrief.as_ref().filter(|p| !p.ended).map(|p| p.stop());
        let waits_here = matches!(here, Some(Stop::Page(i)) if handled.get(i).is_some_and(Option::is_none));
        if !waits_here {
            self.debrief_at(to, now);
        }
    }

    /// D at a page stop: doubt. The page's own label becomes DISPUTED,
    /// the user's. One Ctrl+Z.
    pub fn debrief_doubt(&mut self) {
        self.target_check();
        let id = match self.can_doubt() {
            Ok(id) => id,
            Err(why) => return self.refuse(why),
        };
        let said = format!("\"{}\" is now DISPUTED", self.page_title(&id));
        let result = write::set_label(&self.graph, &id, Label::Disputed);
        self.finish_decision(id, result.map(|change| Change::joined(vec![change], said)), None);
    }

    /// Q at a page stop: its next follow-up becomes an open question page
    /// under the page, the user's (not "from an agent"). One Ctrl+Z takes it away.
    pub fn debrief_question(&mut self) {
        self.target_check();
        let (id, text) = match self.can_question() {
            Ok(found) => found,
            Err(why) => return self.refuse(why),
        };
        let title = self.page_title(&id);
        let (new, added) = match write::add(&self.dir.clone(), &self.graph, &text, Some((&id, Role::Child)), false) {
            Ok(done) => done,
            Err(why) => return self.say(why, true),
        };
        // The new page has to be on the map to be made a question.
        self.reload();
        match write::set_question(&self.graph, &new, Some(Question::Open)) {
            Ok(question) => {
                let what = format!("Made a follow-up an open question under \"{title}\": \"{}\"", self.title_words(self.graph.get(&new).map_or(text.as_str(), |p| &p.title)));
                self.finish_decision(id, Ok(Change::joined(vec![added, question], what)), None);
            }
            Err(why) => {
                // Not half made: the page goes again.
                let _ = added.undo();
                self.reload();
                self.say(format!("Couldn't make it a question: {why}"), true);
            }
        }
    }

    /// Every key the debrief takes while open: ← → step, K keep,
    /// Shift+K keep strong, D doubt, Q question, R reply (the chat, with the debrief loaded),
    /// C dismiss (takes the run from What's running once every stop is visited),
    /// Ctrl+Z undo, ↑ ↓ scroll a line, Page Up/Down and Space a page, Tab and
    /// Enter (`focus.rs`), L the list, Esc closes (in a preview: back to the review). False for the
    /// rest (they work the map, as before). With the chat's box holding
    /// the typing keys, only the arrows (and Esc, from `chat_key`) get here.
    pub fn debrief_key(&mut self, key: &winit::keyboard::Key, ctrl: bool, shift: bool, alt: bool, now: Instant) -> bool {
        use winit::keyboard::{Key, NamedKey};
        if self.debrief.is_none() || alt {
            return false;
        }
        if self.debrief_screen_key(key, ctrl, shift, now) {
            return true;
        }
        let page = self.debrief_pane_rect().unwrap_or(self.layout.notes).h * 0.8;
        match key {
            Key::Named(NamedKey::Escape) if self.previewing().is_some() => self.debrief_return(now),
            // (Then off the list on the left, then the debrief.)
            Key::Named(NamedKey::Escape) if self.debrief_focus() == Some(super::focus::Focus::Rows) => self.focus_on(None),
            Key::Named(NamedKey::Escape) => self.close_debrief(),
            Key::Named(NamedKey::ArrowRight) if !ctrl => self.debrief_step(1, now),
            Key::Named(NamedKey::ArrowLeft) if !ctrl => self.debrief_step(-1, now),
            Key::Named(NamedKey::ArrowDown) if !ctrl => self.debrief_scroll(READ_STEP),
            Key::Named(NamedKey::ArrowUp) if !ctrl => self.debrief_scroll(-READ_STEP),
            k if matches!(k, Key::Named(NamedKey::PageDown)) || crate::scene::caps::is_space(k) => self.debrief_scroll(page),
            Key::Named(NamedKey::PageUp) => self.debrief_scroll(-page),
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("z") => self.undo(),
            Key::Character(c) if !ctrl && shift && c.eq_ignore_ascii_case("k") => self.debrief_keep_all(now),
            Key::Character(c) if !ctrl && c.eq_ignore_ascii_case("k") => self.debrief_keep(),
            Key::Character(c) if !ctrl && !shift && c.eq_ignore_ascii_case("d") => self.debrief_doubt(),
            Key::Character(c) if !ctrl && !shift && c.eq_ignore_ascii_case("q") => self.debrief_question(),
            Key::Character(c) if !ctrl && !shift && c.eq_ignore_ascii_case("r") => self.debrief_reply(),
            Key::Character(c) if !ctrl && !shift && c.eq_ignore_ascii_case("c") => self.debrief_clear(),
            _ => return false,
        }
        true
    }
}
