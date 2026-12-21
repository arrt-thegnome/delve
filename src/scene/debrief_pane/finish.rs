//! The review's end, past the last stop: what was visited, what was decided
//! and what still waits, each counted apart, and the three ways on (the next
//! page waiting, close for now, dismiss the run from What's running). It
//! decides nothing, and the tour's place stays the last stop, so the chat
//! isn't told.

use super::scope::{s, Asked};
use super::words::Part;
use super::*;

/// The most waiting pages, and the most work by hand, named one by one.
const NAMED: usize = 8;

/// Where a step of the tour goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Stop(usize),
    End,
}

/// The run's work, counted. A visit is no decision, and a page gone from the
/// map is neither decided nor waiting.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Tally {
    /// Stops after the answer, and those visited since it opened.
    pub stops: usize,
    pub visited: usize,
    /// Page stops skipped, done before it opened.
    pub before: usize,
    pub kept: usize,
    pub doubted: usize,
    pub questioned: usize,
    pub gone: usize,
    pub waiting: usize,
    /// The agents' labels on the run's pages and their links, not confirmed.
    pub labels: usize,
    pub fixes: usize,
    pub open: usize,
}

impl Tally {
    pub fn decided(&self) -> usize {
        self.kept + self.doubted + self.questioned
    }

    /// "1 page · 2 agent labels", or None with neither.
    fn waiting_words(&self) -> Option<String> {
        let labels = (self.labels > 0).then(|| format!("{} agent label{}", self.labels, s(self.labels)));
        match (self.waiting, labels) {
            (0, None) => None,
            (0, Some(labels)) => Some(labels),
            (n, labels) => Some(std::iter::once(format!("{n} page{}", s(n))).chain(labels).collect::<Vec<_>>().join(" · ")),
        }
    }
}

impl Pane {
    /// Progress remembers a stop for Back, but has no stop of its own.
    pub(in crate::scene) fn active_stop(&self) -> Option<Stop> {
        (!self.ended).then(|| self.stop())
    }

    /// Stops to visit before the run can be dismissed: not visited since it
    /// opened, and not a page already done then.
    pub fn unvisited_count(&self) -> usize {
        self.stops().into_iter().zip(&self.visited).filter(|(stop, seen)| !**seen && !self.was_done(*stop)).count()
    }

    /// A page stop already dealt with when this opening began.
    pub(super) fn was_done(&self, stop: Stop) -> bool {
        matches!(stop, Stop::Page(i) if self.done_at_open.get(i).copied().unwrap_or(false))
    }
}

impl Scene {
    /// The review is past its last stop.
    pub(in crate::scene) fn debrief_ended(&self) -> bool {
        self.debrief.as_ref().is_some_and(|p| p.ended)
    }

    pub(super) fn tally(&self) -> Tally {
        let Some(pane) = self.debrief.as_ref() else { return Tally::default() };
        let handled = self.handled();
        let how = |want: Option<Handled>| handled.iter().filter(|h| **h == want).count();
        let seen = pane.stops().into_iter().zip(&pane.visited).skip(1);
        let ours = |id: &str| pane.debrief.stops.iter().any(|stop| stop.id == id);
        Tally {
            stops: pane.stops().len() - 1,
            visited: seen.clone().filter(|(_, seen)| **seen).count(),
            before: seen.filter(|(stop, seen)| !**seen && pane.was_done(*stop)).count(),
            kept: how(Some(Handled::Kept)),
            doubted: how(Some(Handled::Doubted)),
            questioned: how(Some(Handled::Questioned)),
            gone: how(Some(Handled::Gone)),
            waiting: how(None),
            labels: self.review_label_rows().iter().filter(|r| !r.merge && (ours(&r.page) || r.other.as_deref().is_some_and(ours))).count(),
            fixes: pane.debrief.fixes.len(),
            open: pane.debrief.followups.len(),
        }
    }

    /// Next past the last stop. A preview there ends first.
    pub(super) fn debrief_end(&mut self, now: Instant) {
        if self.previewing().is_some() {
            self.debrief_return(now);
        }
        let Some(pane) = self.debrief.as_mut() else { return };
        pane.ended = true;
        pane.focus_follows();
        pane.previewed = None;
        pane.scroll = 0.0;
        pane.body_sel.select.clear();
        self.connects_from = None;
        self.clear_debrief_said();
        self.relayout();
    }

    /// Next at the end: the first page still waiting.
    pub(super) fn next_waiting(&self) -> Result<Step, &'static str> {
        self.first_waiting().map(Step::Stop).ok_or("No page of this run waits for you · Esc closes")
    }

    /// The end's headline.
    pub(super) fn end_title(&self) -> String {
        let tally = self.tally();
        match tally.waiting {
            0 if tally.decided() == 0 => "Nothing here waits for a decision".into(),
            0 => "Every page has a decision".into(),
            1 => "1 page still waits for you".into(),
            n => format!("{n} pages still wait for you"),
        }
    }

    /// The end's words, as Markdown: each count on its own, with the pages
    /// that wait and the work by hand.
    pub(super) fn end_parts(&self, pane: &Pane) -> Vec<(Part, String)> {
        let mut parts = Vec::new();
        let t = self.tally();
        let mut visited = if t.stops == 0 { "the answer".to_string() } else { format!("{} of {} stop{}", t.visited, t.stops, s(t.stops)) };
        if t.before > 0 {
            visited.push_str(&format!(" · {} more {} done before you opened it", t.before, if t.before == 1 { "was" } else { "were" }));
        }
        let pages = t.decided() + t.waiting;
        let mut decided = if pages == 0 { "no pages".to_string() } else { format!("{} of {pages} page{}", t.decided(), s(pages)) };
        for (n, word) in [(t.kept, "kept"), (t.doubted, "doubted"), (t.questioned, "questioned"), (t.gone, "gone from the map")] {
            if n > 0 {
                decided.push_str(&format!(" · {n} {word}"));
            }
        }
        let labels = if t.labels > 0 { format!(" · {} agent label{} in the review list (Ctrl+R)", t.labels, s(t.labels)) } else { String::new() };
        let mut waiting = if t.waiting == 0 { "no pages".to_string() } else { format!("{} page{}", t.waiting, s(t.waiting)) };
        waiting.push_str(&labels);
        let mut text = format!("**Visited:** {visited}\n\n**Decided:** {decided}\n\n**Waiting:** {waiting}\n\n");
        let handled = self.handled();
        let left = pane.stops().into_iter().enumerate().filter_map(|(at, stop)| match stop {
            Stop::Page(i) if handled.get(i).is_some_and(Option::is_none) => Some(format!("Stop {at} · {}", self.stop_link(&pane.debrief.stops[i].id, &pane.debrief.stops[i].title))),
            _ => None,
        });
        listed(&mut text, left.collect());
        let by_hand = [(t.fixes, if t.fixes == 1 { "fix" } else { "fixes" }), (t.open, "left open")];
        let by_hand: Vec<String> = by_hand.iter().filter(|(n, _)| *n > 0).map(|(n, word)| format!("{n} {word}")).collect();
        if !by_hand.is_empty() {
            text.push_str(&format!("**Yours by hand:** {}\n\n", by_hand.join(" · ")));
            parts.push((Part::Stop, std::mem::take(&mut text)));
            for (at, stop) in pane.stops().into_iter().enumerate().filter(|(_, s)| matches!(s, Stop::Fix(_) | Stop::Open(_))).take(NAMED) {
                match stop {
                    Stop::Fix(i) => {
                        let fix = &pane.debrief.fixes[i];
                        let link = self.stop_link(&fix.id, &fix.title);
                        parts.push((Part::Fix(at), format!("- Fix · Stop {at} · {link}")));
                    }
                    Stop::Open(i) => text.push_str(&format!("- Left open · {}\n", self.title_words(&pane.debrief.followups[i].text))),
                    _ => {}
                }
            }
            if t.fixes + t.open > NAMED {
                text.push_str(&format!("- and {} more, on the list\n", t.fixes + t.open - NAMED));
            }
            text.push('\n');
        }
        // (A short window's bar has room for the first choice alone.)
        if !super::choices::bar_says_all(self.layout.size.1) {
            text.push_str("**The other choices**\n\n");
            listed(&mut text, self.end_choices());
        }
        if !text.trim().is_empty() {
            parts.push((Part::Stop, text));
        }
        parts
    }

    /// What closing and dismissing do, or why dismissing can't yet.
    fn end_choices(&self) -> Vec<String> {
        let close = if self.debrief_on_board() { "Close for now keeps the run on What's running. What you decided is saved, and the rest waits" } else { "Close for now leaves the run in the run log (Ctrl+H). What you decided is saved, and the rest waits" };
        let dismiss = match self.clear_refused() {
            Some(why) => format!("Dismiss from What's running: {why}"),
            None => "Dismiss from What's running moves the run to the run log (Ctrl+H). Waiting labels stay in Review (Ctrl+R)".into(),
        };
        vec![close.into(), dismiss]
    }

    /// The decision bar's words at the end.
    pub(super) fn end_asked(&self) -> Asked {
        let next = self.debrief.as_ref().and_then(|p| {
            let at = self.first_waiting()?;
            let Stop::Page(i) = p.stops()[at] else { return None };
            Some(format!("Next waiting opens stop {at} · {}", self.stop_title(&p.debrief.stops[i])))
        });
        Asked { prompt: "What next?".into(), keep: next.unwrap_or_else(|| "No page of this run waits for you".into()), rest: self.end_choices() }
    }

    /// Why the run can't be dismissed now, in words; None when it can. It
    /// needs every stop visited and the run still on What's running.
    pub(in crate::scene) fn clear_refused(&self) -> Option<String> {
        let pane = self.debrief.as_ref()?;
        if !self.debrief_on_board() {
            return Some("This run isn't on What's running now (Esc closes)".into());
        }
        let left = pane.unvisited_count();
        (left > 0).then(|| format!("Visit every stop first: {left} stop{} not visited yet", s(left)))
    }

    /// C or Dismiss, once every stop has been visited: takes the run off
    /// What's running (into the run log) and closes the debrief. Labels not
    /// confirmed stay waiting in Ctrl+R, same as × CLOSE.
    pub fn debrief_clear(&mut self) {
        if let Some(why) = self.clear_refused() {
            return self.say(why, false);
        }
        let Some(id) = self.debrief.as_ref().map(|p| p.run().to_string()) else { return };
        let tally = self.tally();
        self.board.agents.dismiss(&id);
        self.board.records.remove(&id);
        self.close_debrief();
        self.refresh_runs();
        self.relayout();
        let text = match tally.waiting_words() {
            Some(left) => format!("Dismissed from What's running ({left} still waiting in Ctrl+R; the run stays in Ctrl+H)"),
            None => "Dismissed from What's running (the run stays in Ctrl+H)".into(),
        };
        self.say(text, false);
    }
}

/// `lines` as a list, the first few and a count of the rest.
fn listed(text: &mut String, lines: Vec<String>) {
    for line in lines.iter().take(NAMED) {
        text.push_str(&format!("- {line}\n"));
    }
    if lines.len() > NAMED {
        text.push_str(&format!("- and {} more, on the list\n", lines.len() - NAMED));
    }
    if !lines.is_empty() {
        text.push('\n');
    }
}
