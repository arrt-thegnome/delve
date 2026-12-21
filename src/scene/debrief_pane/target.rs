//! The one page a decision acts on: the shown stop's, while it's the
//! centre and reads as it did when it was shown. Going to another of the
//! run's pages takes its stop with it; a page outside the run is a preview,
//! with the decisions off until the review is back; a page changed on disk
//! is read again before K, D, Q or Shift+K take it.

use std::collections::HashMap;
use std::path::PathBuf;

use super::moving::{PREVIEW_REFUSED, PREVIEW_SAID};
use super::*;
use crate::graph::{self, Graph, Link, Thought};

#[path = "reread.rs"]
mod reread;

/// A page stop as it was shown: what its file says, and the agent's labels
/// waiting on links to it in other pages' files (Keep confirms those too).
#[derive(Debug, Clone, PartialEq)]
struct Print {
    page: Thought,
    own: Vec<Link>,
    /// Keep confirms every occurrence, including repeated links in one file.
    waiting: Vec<Link>,
}

impl Print {
    fn of(graph: &Graph, id: &str) -> Option<Print> {
        // (What other pages give it isn't in its file: left out.)
        let page = Thought { on_lists: Vec::new(), subjects: Vec::new(), place: String::new(), first_subject: None, ..graph.get(id)?.clone() };
        let own = graph.links.iter().filter(|l| l.on == id).cloned().collect();
        let waiting = graph.links.iter().filter(|l| l.on != id && (l.from == id || l.to == id) && l.label_by_agent && l.label != Label::None);
        Some(Print { page, own, waiting: waiting.cloned().collect() })
    }

    /// Nothing here that wasn't shown. A label that no longer waits is no
    /// news (Keep says what it couldn't confirm).
    fn shows(&self, now: &Print) -> bool {
        self.page == now.page && self.own == now.own && Self::unseen(&self.waiting, &now.waiting).next().is_none()
    }

    /// Match each previously displayed link at most once. The order in
    /// which other files were read is immaterial.
    fn unseen<'a>(old: &'a [Link], now: &'a [Link]) -> impl Iterator<Item = &'a Link> {
        let mut remaining: Vec<_> = old.iter().collect();
        now.iter().filter(move |link| {
            if let Some(i) = remaining.iter().position(|seen| seen == link) {
                remaining.swap_remove(i);
                false
            } else {
                true
            }
        })
    }

    /// Name the change and the agent's label that Keep would confirm.
    fn link_news(&self, now: &Print, scene: &Scene) -> Vec<String> {
        let own = Self::unseen(&self.own, &now.own).filter(|l| l.label_by_agent && l.label != Label::None);
        own.chain(Self::unseen(&self.waiting, &now.waiting)).map(|link| {
            let other = if link.from == now.page.id { &link.to } else { &link.from };
            let title = scene.page_title(other);
            let known = link.known.map_or(String::new(), |k| format!(" ({})", k.word()));
            let previous = self.own.iter().chain(&self.waiting).find(|l| l.on == link.on && l.from == link.from && l.to == link.to);
            let change = match previous {
                Some(old) if old == link => "Added link",
                Some(old) if old.stance != link.stance => match link.stance {
                    graph::Stance::For => "Now for",
                    graph::Stance::Against => "Now against",
                    graph::Stance::None => "Link stance removed",
                },
                Some(old) if old.kind != link.kind => "Link type changed",
                Some(old) if old.cites != link.cites || old.sources != link.sources => "Link sources changed",
                Some(old) if old.influence != link.influence || old.via != link.via || old.push != link.push => "Influence changed",
                Some(old) if old.label == link.label && old.known == link.known => "Link details changed",
                _ => "Agent link",
            };
            format!("{change} · {}{known} · \"{title}\"", link.label.word())
        }).collect()
    }
}

/// What the review has shown of its page stops, for `Pane`.
#[derive(Default)]
pub(super) struct Target {
    /// Where a mouse decision replaced the card under the pointer.
    pub(super) decision_click: Option<(Instant, f32, f32)>,
    shown: HashMap<String, Print>,
    /// The page stops that read differently now (as of the last reload).
    changed: Vec<String>,
    /// A decision was refused for a change: the page counts as shown again
    /// once it's drawn.
    again: Option<String>,
    /// The changed page was drawn after that, with the link labels that were
    /// new: its lines stay up until a decision or another stop.
    reread: Option<Reread>,
    /// Furthest safe scroll through a new headline, for this layout.
    title_scroll: TitleScroll,
    /// A page outside the run is previewed from a stop with no page on the
    /// map (the answer, what's left open, a page gone): the page the map
    /// was on, which can be that same page.
    left: Option<String>,
    /// The tour is moving the map: the map's move picks no stop.
    touring: bool,
}

struct Reread {
    id: String,
    news: Vec<String>,
    renamed: bool,
}

#[derive(Default)]
struct TitleScroll {
    width: f32,
    height: f32,
    limit: f32,
}

impl Pane {
    /// A wheel fling or Page Down must not skip a screen of the new claim.
    /// Keep the first line of the body reachable even with a very tall title.
    pub(super) fn limit_title_scroll(&mut self, width: f32, height: f32) {
        if self.target.again.is_none() {
            return;
        }
        let seen = &mut self.target.title_scroll;
        if (seen.width, seen.height) != (width, height) {
            *seen = TitleScroll { width, height, limit: 0.0 };
        }
        self.scroll = self.scroll.min(seen.limit);
    }

    fn page_stop_at(&self, id: &str) -> Option<usize> {
        self.stops().into_iter().position(|s| matches!(s, Stop::Page(_)) && self.page_of(s) == Some(id))
    }
}

impl Scene {
    pub(in crate::scene) fn debrief_undone(&mut self, run: &str, id: &str) {
        let Some(pane) = self.debrief.as_mut().filter(|p| p.run() == run) else { return };
        pane.target.decision_click = None;
        if let Some(at) = pane.page_stop_at(id) {
            self.debrief_after_write(Some(at));
        }
    }

    /// Show the write's confirmation for its full time after loading and moving.
    pub(super) fn debrief_after_write(&mut self, at: Option<usize>) {
        let said = self.said.take();
        let now = crate::clock::now();
        match at {
            Some(at) => self.debrief_go_stop(at, now),
            None => self.debrief_end(now),
        }
        if let Some(message) = said {
            self.say(message.text, message.error);
        }
    }

    /// A debrief opened: its page stops as the map has them now.
    pub(super) fn target_opened(&mut self) {
        let Some(pane) = self.debrief.as_mut() else { return };
        pane.target.shown = pane.debrief.stops.iter().filter_map(|s| Some((s.id.clone(), Print::of(&self.graph, &s.id)?))).collect();
    }

    /// The library was read again: which page stops aren't as they were
    /// shown. (The app's own writes follow with `target_wrote`.)
    pub(in crate::scene) fn target_reloaded(&mut self) {
        self.nav_rows_changed();
        let Some(pane) = self.debrief.as_mut() else { return };
        pane.target.title_scroll = Default::default();
        let Target { shown, changed, .. } = &mut pane.target;
        *changed = changed_in(&self.graph, &pane.debrief.stops, shown);
    }

    /// The page stops changed and not read again, taken before a write of
    /// the app's own reads the library again (`target_wrote`).
    pub(in crate::scene) fn target_unseen(&self) -> Vec<String> {
        self.debrief.as_ref().map(|p| p.target.changed.clone()).unwrap_or_default()
    }

    /// The app wrote or undid these files: what it put in them is no
    /// surprise. Anything else about a page stays as it was shown, and a
    /// page that had changed unseen before the write (`unseen`) still has.
    pub(in crate::scene) fn target_wrote(&mut self, paths: &[PathBuf], unseen: &[String]) {
        let Some(pane) = self.debrief.as_mut() else { return };
        let wrote = |id: &str| paths.iter().any(|p| p.file_stem().is_some_and(|s| s == id));
        let target = &mut pane.target;
        for stop in pane.debrief.stops.iter().filter(|s| !unseen.contains(&s.id)) {
            let Some(now) = Print::of(&self.graph, &stop.id) else { continue };
            let decided = wrote(&stop.id) || target.shown.get(&stop.id).is_some_and(|p| p.waiting.iter().any(|l| wrote(&l.on)));
            if decided && target.reread.as_ref().is_some_and(|read| read.id == stop.id) {
                target.reread = None;
            }
            let Some(shown) = target.shown.get_mut(&stop.id) else {
                if wrote(&stop.id) {
                    target.shown.insert(stop.id.clone(), now);
                }
                continue;
            };
            shown.waiting.retain(|l| !wrote(&l.on));
            shown.waiting.extend(now.waiting.into_iter().filter(|l| wrote(&l.on)));
            if wrote(&stop.id) {
                (shown.page, shown.own) = (now.page, now.own);
            }
        }
        target.changed = changed_in(&self.graph, &pane.debrief.stops, &target.shown);
    }

    /// Re-entering a stop can queue a redraw but cannot acknowledge it.
    /// Keep comparing against the old page until the actual body is visible.
    pub(super) fn target_entered(&mut self) {
        let Some(pane) = self.debrief.as_mut() else { return };
        (pane.target.again, pane.target.reread, pane.target.left) = (None, None, None);
        self.target_again();
    }

    /// The page changed since it was shown.
    pub(super) fn target_changed(&self, id: &str) -> bool {
        self.debrief.as_ref().is_some_and(|p| p.target.changed.iter().any(|c| c == id))
    }

    /// The lines over a stop whose page changed on disk while the review
    /// was open: that it did, then each link label that's new.
    pub(super) fn changed_words(&self) -> Option<(&'static str, Vec<String>)> {
        let id = self.stop_page().ok()?;
        let target = &self.debrief.as_ref()?.target;
        let news = if self.target_changed(&id) {
            let was = target.shown.get(&id);
            was.zip(Print::of(&self.graph, &id)).map(|(was, now)| was.link_news(&now, self)).unwrap_or_default()
        } else {
            target.reread.as_ref().filter(|r| r.id == id)?.news.clone()
        };
        Some(("CHANGED ON DISK · READ IT AGAIN", news))
    }

    /// Before a decision writes: the library's files as they are now. When
    /// one of the run's pages differs from what was shown, the map is read
    /// again, so what's refused is also what's drawn next.
    pub(super) fn target_check(&mut self) {
        let now = graph::load(&self.dir);
        let stale = self.debrief.as_ref().is_some_and(|pane| {
            let gone = |s: &crate::debrief::Stop| now.get(&s.id).is_none() && self.graph.get(&s.id).is_some();
            pane.debrief.stops.iter().any(gone) || changed_in(&now, &pane.debrief.stops, &pane.target.shown) != pane.target.changed
        });
        if stale {
            self.reload();
        }
    }

    /// A decision was refused for a change: the next frame shows the page.
    pub(super) fn target_again(&mut self) {
        let Some(id) = self.stop_page().ok().filter(|id| self.target_changed(id)) else { return };
        // The old offset may point at sources far below the revised claim,
        // the one kept through a preview too.
        if let Some(pane) = self.debrief.as_mut() {
            pane.previewed = None;
            pane.scroll = 0.0;
            pane.target.title_scroll = Default::default();
            pane.target.again = Some(id);
        }
    }

    /// The shown stop's own page, while it's on the map. None at the
    /// answer, at what's left open, and where that page is gone. Progress
    /// remembers the last stop for Back but shows no page of its own.
    fn stops_own_page(&self) -> Option<&str> {
        let pane = self.debrief.as_ref()?;
        pane.page_of(pane.active_stop()?).filter(|id| self.graph.get(id).is_some())
    }

    /// The page the review is on: the stop's, or (where it has none) the
    /// one left for a page outside the run.
    fn review_page(&self) -> Option<&str> {
        self.stops_own_page().or(self.debrief.as_ref()?.target.left.as_deref())
    }

    /// The page in the review's place: its title, when the centre isn't the
    /// page the review is on. A stop with no page of its own is left for
    /// one only by going there, the page the map is on already included.
    pub(in crate::scene) fn previewing(&self) -> Option<String> {
        let away = match self.stops_own_page() {
            Some(page) => page != self.focus,
            None => self.debrief.as_ref()?.target.left.is_some(),
        };
        away.then(|| self.title_words(&self.thought().title))
    }

    /// Why no decision is taken while another page is previewed: what to do
    /// first, since a long title is cut at its end.
    pub(in crate::scene) fn preview_refused(&self) -> Option<String> {
        self.previewing().map(|title| format!("{PREVIEW_REFUSED} · \"{title}\""))
    }

    /// The centre moved while the debrief is open. To one of the run's
    /// pages: its stop, so what's shown and what's decided on are one page.
    /// `forward`: the user went there; going back in the history (or a list
    /// following its row) neither counts as a visit nor leaves the answer,
    /// a fix or what's left open. Anywhere else: a preview. `from` is the
    /// page it left.
    pub(in crate::scene) fn debrief_follow(&mut self, from: &str, now: Instant, forward: bool) {
        if self.debrief.as_ref().is_none_or(|p| p.target.touring) {
            return;
        }
        if self.review_page() == Some(self.focus.as_str()) {
            // Clicking back to the preview's origin is an explicit visit.
            // As with a click on an already centred row, debrief_here
            // counts even a stop the list showed without visiting it.
            // Only a change of stop has already settled the debrief.
            if forward && self.debrief_here(now) {
                return;
            }
            // Gone to by its link or row from another preview, the page a
            // stop with none of its own left is a preview too. (Back, Esc
            // and a list following its rows end it.)
            if forward && !self.modal_open() && self.stops_own_page().is_none() {
                return self.preview_shown();
            }
            if let Some(pane) = self.debrief.as_mut() {
                pane.target.left = None;
            }
            return self.debrief_resumed(now);
        }
        let Some(pane) = self.debrief.as_ref() else { return };
        // Chat and Guide can cover the pane while the map remains clickable.
        let forward = forward && !self.modal_open();
        let at = pane.page_stop_at(&self.focus);
        match at {
            Some(at) if forward || matches!(pane.active_stop(), Some(Stop::Page(_))) => {
                if let Some(pane) = self.debrief.as_mut() {
                    let visited = pane.visited.get(at).copied().unwrap_or(false);
                    pane.go_to(at);
                    if let Some(v) = pane.visited.get_mut(at).filter(|_| !forward) {
                        *v = visited;
                    }
                }
                self.target_entered();
                self.debrief_settled(now);
                self.debrief_tells_chat();
            }
            _ => {
                self.connects_from = None;
                // Even a history or review-list move must suspend decisions.
                // Keep the first origin through subsequent preview moves.
                // (A page deleted under the map isn't one to go back to.)
                let no_page = self.review_page().is_none() && from != self.focus && self.graph.get(from).is_some();
                if let Some(pane) = self.debrief.as_mut().filter(|_| no_page) {
                    pane.target.left = Some(from.to_string());
                }
                self.preview_shown();
            }
        }
    }

    /// A preview began: the stop's links are out, and how to go back.
    fn preview_shown(&mut self) {
        if let Some(title) = self.previewing() {
            self.relayout();
            self.say(format!("{PREVIEW_SAID} · \"{title}\""), false);
        }
    }

    /// Explicitly enter an already centred page. Following a list row can
    /// show its stop without visiting it. Even then, go_to records the visit.
    /// A page outside the run is previewed from a stop with no page of its
    /// own. True when the reader shows something else for it.
    pub(in crate::scene) fn debrief_here(&mut self, now: Instant) -> bool {
        let Some(pane) = self.debrief.as_ref() else { return false };
        if pane.target.touring || self.modal_open() {
            return false;
        }
        let Some(at) = pane.page_stop_at(&self.focus) else {
            let here = self.focus.clone();
            let begins = self.review_page().is_none();
            if let Some(pane) = self.debrief.as_mut().filter(|_| begins) {
                pane.target.left = Some(here);
                self.preview_shown();
            }
            return begins;
        };
        let moved = pane.at != at || pane.ended;
        self.debrief_at(at, now);
        moved
    }

    /// Esc or RETURN TO REVIEW in a preview: the map back on the review's
    /// page, the stop as it was left (the preview isn't put in the history).
    pub fn debrief_return(&mut self, now: Instant) {
        let Some(id) = self.review_page().map(str::to_string) else { return };
        self.tour_goes(&id, now, false);
        // (Gone meanwhile: the map stays, and the stop is back all the same.)
        if self.focus == id || self.graph.get(&id).is_none() {
            if let Some(pane) = self.debrief.as_mut() {
                pane.target.left = None;
            }
            self.debrief_resumed(now);
        }
    }

    /// The tour moves the map itself: the stop is set already.
    pub(super) fn tour_goes(&mut self, id: &str, now: Instant, remember: bool) {
        self.touring(true);
        self.go(id, now, remember);
        self.touring(false);
    }

    fn touring(&mut self, on: bool) {
        if let Some(pane) = self.debrief.as_mut() {
            pane.target.touring = on;
        }
    }
}

/// The page stops `graph` has differently from what was shown.
fn changed_in(graph: &Graph, stops: &[crate::debrief::Stop], shown: &HashMap<String, Print>) -> Vec<String> {
    let differs = |id: &str| Print::of(graph, id).is_some_and(|now| shown.get(id).is_none_or(|was| !was.shows(&now)));
    stops.iter().filter(|s| differs(&s.id)).map(|s| s.id.clone()).collect()
}
