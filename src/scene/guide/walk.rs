//! The first walk (learning curve 1): the Starting out chapter's steps
//! that carry a `Do:` line (`crate::guide::Do`) wait for the user to do
//! them, and the guide moves on to the next step by itself once it's done,
//! with the outline's usual one-shot draw-in. A fresh copy of the sample
//! opens the guide here (`guide_first_walk`); nothing is saved.
//!
//! How it sees an action: from the state it changes, not from the key, so
//! a key and a click both count. The window arms the walk before each key
//! or click (`guide_walk_arm`: what's on screen now) and asks after it
//! (`guide_walk_watch`): the step is done when the change between the two
//! is the one it waits for. `]` still skips a waiting step. Nothing loops
//! or pulses while it waits: one line of words says it's the user's turn.

use std::time::Instant;

use super::View;
use crate::graph::Label;
use crate::guide::{Do, Target};
use crate::plex::{Rect, Selection};
use crate::scene::{Button, Mode, Scene};

/// The id of the chapter whose steps wait.
const WALK_CHAPTER: &str = "start";

/// What the walk compares before and after a key or click.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    focus: String,
    /// The page Backspace goes back to (`Scene::history`'s top). Its
    /// length can't say a move: at its cap a move pushes one and drops one.
    last: Option<String>,
    /// How far back Backspace can go: Backspace pops one, so it's shorter.
    depth: usize,
    page: bool,
    selection: Selection,
    /// The selection is a link that carries a label.
    labelled: bool,
    pages: usize,
    writing: bool,
    /// Find (Ctrl+K) is open.
    find: bool,
    /// The review list (Ctrl+R) is open.
    review: bool,
}

/// The walk's watch, held on `GuideState`: what was on screen before the
/// key or click being handled, for which step.
#[derive(Debug, Default)]
pub struct Walk {
    armed: Option<(usize, usize, Seen)>,
}

/// Whether `act` happened between `before` and `now`.
fn done(act: Do, before: &Seen, now: &Seen) -> bool {
    let moved = now.focus != before.focus;
    match act {
        // Went there: the page left is now the one Backspace comes back to
        // (a push; at the cap the length stays, so not by length).
        Do::Go => moved && now.last.as_ref() == Some(&before.focus) && now.depth >= before.depth && !before.find,
        // Came back: a pop, to the page Backspace named.
        Do::Back => moved && now.depth < before.depth && before.last.as_ref() == Some(&now.focus),
        Do::Find => before.find && !now.find && moved,
        Do::Page => !before.page && now.page,
        Do::Link => now.labelled && now.selection != before.selection,
        Do::Add => now.pages > before.pages,
        Do::Write => !before.writing && now.writing,
        Do::Review => !before.review && now.review,
    }
}

/// The waiting line's words: what to do, then that `]` skips.
fn your_turn(act: Do) -> &'static str {
    match act {
        Do::Go => "Your turn: ↓ chooses a card and Enter goes there, or click it. ] skips",
        Do::Back => "Your turn: Backspace (or the mouse's back button) comes back. ] skips",
        Do::Find => "Your turn: Ctrl+K, type a page's name, Enter. ] skips",
        Do::Page => "Your turn: Enter on the centre opens page mode. ] skips",
        Do::Link => "Your turn: ↓ selects the first card below; its link's label shows. ] skips",
        Do::Add => "Your turn: Ctrl+N, type a name, Enter. ] skips",
        Do::Write => "Your turn: Ctrl+E starts writing on this page. ] skips",
        Do::Review => "Your turn: Ctrl+R opens the review list. ] skips",
    }
}

impl Scene {
    /// A fresh copy of the sample just opened: the guide at Starting out's
    /// walkthrough, step 1, armed.
    pub fn guide_first_walk(&mut self, now: Instant) {
        self.guide_open_at(WALK_CHAPTER);
        let Some(g) = self.guide.as_mut() else { return };
        g.view = View::Steps;
        g.step = 0;
        g.scroll = 0.0;
        g.follow = true;
        g.changed = Some(now);
        self.guide_walk_arm();
    }

    /// What the current step waits for (None: nothing waits, as in every
    /// chapter but Starting out, its Rules, its last step and the chapter
    /// list).
    pub(in crate::scene) fn guide_waiting(&self) -> Option<Do> {
        let g = self.guide.as_ref()?;
        if g.view != View::Steps || g.list.is_some() {
            return None;
        }
        let chapter = self.guide_chapter()?;
        if chapter.id != WALK_CHAPTER {
            return None;
        }
        chapter.steps.get(g.step)?.act
    }

    /// The step's waiting line, in words.
    pub(super) fn guide_your_turn(&self) -> Option<&'static str> {
        match self.guide_waiting()? {
            // Met in page mode already (Enter on the centre earlier): Enter
            // does nothing new here, so say the way back first.
            Do::Page if self.page_mode_on() => Some("Your turn: you're already in page mode. Esc goes back to the map, then Enter on the centre. ] skips"),
            act => Some(your_turn(act)),
        }
    }

    /// While a step waits in page mode, Esc leaves page mode first (the
    /// walk's own steps go back to the map); the next Esc closes the guide.
    pub(super) fn walk_yields_esc(&self) -> bool {
        self.guide_waiting().is_some() && self.page_mode_on()
    }

    /// What's on screen now, as the walk compares it.
    fn walk_seen(&self) -> Seen {
        let labelled = match self.selection {
            Selection::Cell(group, i) => self.list(group).get(i).is_some_and(|n| n.label != Label::None),
            Selection::Center => false,
        };
        let mode = self.find_mode();
        Seen {
            focus: self.focus.clone(),
            last: self.history.last().cloned(),
            depth: self.history.len(),
            page: self.page_mode_on(),
            selection: self.selection,
            labelled,
            pages: self.graph.thoughts.len(),
            writing: self.edit.is_some(),
            find: mode == Some(Mode::Go),
            review: mode == Some(Mode::Review),
        }
    }

    /// Before a key or click: what's on screen, for the step that waits.
    pub fn guide_walk_arm(&mut self) {
        let at = self.guide_waiting().and_then(|_| self.guide.as_ref().map(|g| (g.chapter, g.step)));
        let seen = at.map(|_| self.walk_seen());
        if let Some(g) = self.guide.as_mut() {
            g.walk.armed = at.zip(seen).map(|((chapter, step), seen)| (chapter, step, seen));
        }
    }

    /// After it: the step moves on by itself when the change is the one it
    /// waits for (true: it moved). A step changed meanwhile (`]`, a click
    /// on a step) waits afresh.
    pub fn guide_walk_watch(&mut self, now: Instant) -> bool {
        let Some(act) = self.guide_waiting() else { return false };
        let Some(g) = self.guide.as_mut() else { return false };
        let Some((chapter, step, before)) = g.walk.armed.take() else { return false };
        if (chapter, step) != (g.chapter, g.step) {
            return false;
        }
        if !done(act, &before, &self.walk_seen()) {
            return false;
        }
        let last = self.guide_chapter().map_or(0, |c| c.steps.len().saturating_sub(1));
        let Some(g) = self.guide.as_mut() else { return false };
        g.step = (g.step + 1).min(last);
        g.follow = true;
        g.changed = Some(now);
        true
    }

    /// Where the walk's own targets are on screen now (None: not shown).
    pub(super) fn walk_target(&self, target: Target) -> Option<Rect> {
        match target {
            Target::Cell => match self.selection {
                Selection::Cell(group, i) if !self.page_mode_on() => self.layout.group(group)?.cells.iter().find(|(j, _)| *j == i).map(|(_, r)| *r),
                Selection::Cell(..) | Selection::Center => None,
            },
            Target::FindBox => (self.find_mode() == Some(Mode::Go)).then_some(self.find_box).flatten(),
            Target::ReviewList => {
                if self.find_mode() == Some(Mode::Review) {
                    return self.find_box;
                }
                // The top bar's count (What's running has a Review row too).
                self.buttons.iter().filter(|(_, b)| *b == Button::Review).map(|(r, _)| *r).min_by(|a, b| a.y.total_cmp(&b.y))
            }
            Target::DoneRow | Target::CardGroups | Target::Reading | Target::CardBody | Target::CardKeys | Target::DecisionBar | Target::Hub | Target::MapKey | Target::PaneGrading => None,
        }
    }

    /// Why one of the walk's targets isn't outlined, in words.
    pub(super) fn walk_why_not(&self, target: Target) -> String {
        match target {
            Target::Cell if self.page_mode_on() => "In page mode the links are the list on the left: Esc goes back to the map".into(),
            Target::Cell => "No card is selected: ↓ ↑ ← → choose one".into(),
            Target::FindBox => "Find isn't open: Ctrl+K opens it".into(),
            Target::ReviewList => "Nothing waits for review here: Ctrl+R still opens the list".into(),
            Target::DoneRow | Target::CardGroups | Target::Reading | Target::CardBody | Target::CardKeys | Target::DecisionBar | Target::Hub | Target::MapKey | Target::PaneGrading => "Not on screen in this window".into(),
        }
    }
}
