//! Levels: up and down the chain from Library (the scale bar and the
//! trail), and a click on an agent's card going to the pages it wrote.

use super::*;

impl Scene {
    /// Levels in from Library (None for an orphan).
    pub fn depth(&self) -> Option<usize> {
        depth::depth(&self.graph, &self.path)
    }

    /// True when − (up a level) would go somewhere.
    pub fn can_go_up(&self) -> bool {
        self.depth().is_some_and(|d| d > 0)
    }

    /// The page + (down a level) would go to.
    pub fn next_down(&self) -> Option<&String> {
        self.nav.down.next(&self.graph, &self.focus)
    }

    /// Up the chain to its page at `at` (Library 0): a scale bar tick or a
    /// trail name. It zooms out, goes in history like any move, and lights
    /// the page you came up from; + comes back down the same way.
    pub fn up_to(&mut self, at: usize, now: Instant) {
        if self.zooming(now) || self.depth().is_none() || at + 1 >= self.path.len() {
            return;
        }
        let path = self.path.clone();
        let target = path[at].clone();
        let mut down = std::mem::take(&mut self.nav.down);
        self.go_zooming_via(&target, now, true, true, Some(&path[at + 1]));
        if self.focus == target {
            down.up_to(&path, at);
        }
        self.nav.down = down;
    }

    /// `shot --bar up|down|N`: draws as if the pointer were on that part of
    /// the scale bar. False for a part that isn't there.
    pub fn point_at_bar(&mut self, part: &str) -> bool {
        self.bar_hover = match part {
            "up" => Some(Button::Up),
            "down" => Some(Button::Down),
            n => n.parse().ok().filter(|at| at + 1 < self.path.len()).map(Button::Ancestor),
        };
        self.bar_hover.is_some()
    }

    /// The scale bar's −, or `-`: up one level, to the parent on the chain.
    pub fn level_up(&mut self, now: Instant) {
        if let Some(d) = self.depth().filter(|d| *d > 0) {
            self.up_to(d - 1, now);
        }
    }

    /// The scale bar's +, or `=`: back down the way up went.
    pub fn level_down(&mut self, now: Instant) {
        if self.zooming(now) {
            return;
        }
        let Some(next) = self.next_down().cloned() else { return };
        let mut down = std::mem::take(&mut self.nav.down);
        self.go_zooming(&next, now, true, false);
        if self.focus == next {
            down.pop();
        }
        self.nav.down = down;
    }

    /// A click on an agent's card: go to the next page it wrote, or where
    /// it started.
    pub(super) fn go_to_card(&mut self, id: &str, now: Instant) {
        let Some(card) = self.board.agents.cards.iter().find(|c| c.id == id).cloned() else { return };
        // Each click goes to the next thought it wrote, round again after
        // the last; with none, to where it started.
        let thoughts: Vec<String> = card.thoughts().into_iter().filter(|t| self.graph.get(t).is_some()).collect();
        let next = thoughts.iter().position(|t| *t == self.focus).map(|at| (at + 1) % thoughts.len()).unwrap_or(0);
        let target = thoughts.get(next).cloned().or_else(|| self.graph.get(&card.focus).map(|_| card.focus.clone()));
        // While writing, going there saves first, and what that says (saved,
        // not saved, kept in a copy) is what the footer should show.
        // Clicking the card of the thought being written doesn't move, so it
        // doesn't save either: the card says its own message as usual.
        let writing = self.edit.is_some() && target.as_deref().is_some_and(|t| t != self.focus);
        if let Some(target) = target {
            self.go(&target, now, true);
        }
        if writing {
            return;
        }
        if thoughts.len() > 1 {
            self.say(format!("{} of {} thoughts this agent wrote · click the card again for the next", next + 1, thoughts.len()), false);
        } else if let Some(summary) = &card.summary {
            self.say(agents::plain(summary.lines().find(|l| !l.trim().is_empty()).unwrap_or("")), false);
        }
    }
}
