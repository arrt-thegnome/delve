//! A finished run's debrief: the answer is its first stop.
//!
//! It opens only when the user asks (a done card's click, Ctrl+Shift+A, or
//! Enter in the run log), never on its own when a run finishes. Then the
//! stops, in order: the pages the run wrote or reported, under Strong, Weak
//! and Follow up (Delve's grade, from the page files); the fixes it proposed
//! (the user makes them); and what it left open about no page. Each page stop
//! moves the map there with the usual zoom (only on the user's key; a cut with
//! motion off) and shows the title, the grade in words, why, the agent's
//! note and its follow-ups.
//!
//! At a page stop the user can keep (confirm the agent's labels on that page,
//! as the review list does), doubt (the page's label to DISPUTED, his), or
//! make the stop's follow-up an open question page under it. Each is one
//! Ctrl+Z.
//!
//! The debrief is read once when it opens (`debrief::debrief`, the back
//! end's), so the stops hold still while the user acts on them; each stop's
//! "Now" line is read from the map, so it shows what he just did.
//!
//! **Where it draws:** on a screen of its own (`debrief_pane/screen.rs`),
//! with the run's map (Map) or its stops in order (Page) on the left and
//! the stop in a reading frame on the right, the frame being the side
//! pane's place. The chat has a column beside it where there's room, else
//! shares or takes the frame. R loads the debrief into the chat, and each
//! stop after that adds a Delve line there.

use std::time::Instant;

use super::reading::READ_STEP;
use super::text_select::{LinkTarget, PaneSelection};
use super::{NotePiece, Scene};
use crate::agents::{Card, RunMode, State};
use crate::debrief::{grade_means, Debrief, Grade};
use crate::gpu::{Gpu, Quad};
use crate::graph::{Label, Question};
use crate::navigator::Loaded;
use crate::plex::Rect;
use crate::silicon;
use crate::text::Look;
use crate::theme::{Rgb, Theme};
use crate::write::{self, Change, Role};

/// The least pane height split between the answer and the chat; shorter,
/// the one with the keys shows.
pub(super) const SPLIT_MIN: f32 = 480.0;

/// One page kept: the files written (not yet one undo), whether the page
/// was accepted, how many agent labels were confirmed, and what failed.
#[derive(Default)]
struct Kept {
    changes: Vec<Change>,
    accepted: bool,
    labels: usize,
    problem: Option<String>,
}

/// Why keep strong leaves a page waiting for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    Weak,
    /// Graded Follow up: not strong, with something left open about it.
    FollowUp,
    Doubted,
    Questioned,
    /// Changed on disk since it was shown (`target.rs`).
    Changed,
}

/// What Shift+K would do: the pages it keeps and those it leaves (with why).
#[derive(Debug, Default)]
pub struct KeepAll {
    pub keep: Vec<String>,
    pub left: Vec<(String, Held)>,
}

impl KeepAll {
    /// "left 3 waiting: 2 weak, 1 doubted".
    pub fn left_words(&self) -> String {
        let count = |h: Held| self.left.iter().filter(|(_, w)| *w == h).count();
        let parts: Vec<String> = [(Held::Weak, "weak"), (Held::FollowUp, "follow up"), (Held::Doubted, "doubted"), (Held::Questioned, "questioned"), (Held::Changed, "changed on disk")]
            .into_iter()
            .filter(|(h, _)| count(*h) > 0)
            .map(|(h, word)| format!("{} {word}", count(h)))
            .collect();
        format!("left {} waiting: {}", self.left.len(), parts.join(", "))
    }
}

/// How the user has dealt with a page stop, read from the map (so Ctrl+Z
/// puts it back to waiting). A page stop not handled still waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handled {
    /// Nothing of it waits for review: kept here, or accepted before.
    Kept,
    /// Its label is DISPUTED, the user's.
    Doubted,
    /// A follow-up of it is a question under it.
    Questioned,
    /// Gone from the map (archived or put back).
    Gone,
}

impl Handled {
    pub fn word(self) -> &'static str {
        match self {
            Handled::Kept => "KEPT",
            Handled::Doubted => "DOUBTED",
            Handled::Questioned => "QUESTIONED",
            Handled::Gone => "GONE",
        }
    }
}

/// The stop's title over a change in a short frame (else `article.rs`).
const LOOK_TITLE: Look = Look::serif(17.0);
/// A reading frame this wide sets its title and text larger.
const READER_WIDE: f32 = 700.0;
/// The mode and model, the stop's place, the groups: small, but 12 px or more.
const LOOK_TAG: Look = Look::data(12.0);
/// Under scrolled words that are cut, the strip MORE BELOW sits in.
const MORE_ROOM: f32 = 20.0;
/// Each new link label over a stop that changed.
const LOOK_LINE: Look = Look::read(13.0);
/// The most pages named under the answer.
const PAGES_SHOWN: usize = 8;

/// One stop of the tour, in order: the answer, a page (its place in
/// `Debrief::stops`), a fix, a follow-up about no page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Answer,
    Page(usize),
    Fix(usize),
    Open(usize),
}

/// The debrief that's open: whose run, what it says, which stop.
pub struct Pane {
    pub card: Card,
    pub debrief: Debrief,
    /// The stop shown, by its place in `stops()`.
    pub at: usize,
    scroll: f32,
    /// The most it can scroll, as last drawn.
    scroll_max: f32,
    /// The stop's text laid out, by (text, width, theme).
    pub(super) drawn: Option<Drawn>,
    /// The page's numbered sources among `drawn`'s pieces: (first, count).
    sources_at: Option<(usize, usize)>,
    /// Where the grade's words run among them: (top, height).
    mark: Option<(f32, f32)>,
    /// Each whole source line on screen and its number, as last drawn
    /// (pointing at one lights its ticks on the map, as in the notes).
    source_rows: Vec<(Rect, usize)>,
    /// While the chat is open beside it: true when the chat's box has the
    /// typing keys (R, a click in the chat, Ctrl+J), false when the
    /// debrief does (opening it, Esc in an empty chat box, a click on it).
    pub chat_keys: bool,
    /// Where the stop's group row and body were last drawn: what the
    /// guide's steps outline.
    pub(super) parts: Option<StopParts>,
    /// Each page stop (by `debrief.stops`) already handled when this
    /// opening began: → and ← step over those. None true when every one
    /// was (a run already reviewed walks every stop).
    done_at_open: Vec<bool>,
    /// Each stop (by `stops()`) visited during this opening (the answer
    /// from the start). Those `done_at_open` need no visit.
    visited: Vec<bool>,
    /// Past the last stop, at the review's end (`finish.rs`). `at` stays
    /// the last stop read.
    ended: bool,
    /// What has the ring, by keyboard (`focus.rs`).
    focus: Option<focus::Focus>,
    /// What was shown of each page stop, and what changed since.
    target: target::Target,
    pub(super) body_sel: PaneSelection,
    /// The left side of its screen: the run's map or review order.
    pub(super) nav: nav::Nav,
    /// The page previewed in the reader as last drawn, and where the stop
    /// was scrolled to before it (put back on the return).
    previewed: Option<(String, f32)>,
}

/// The stop's parts as last drawn. `rail`: none when a short frame left
/// the groups out. `grading`: none with Delve's grade scrolled out of sight,
/// or at a stop without one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StopParts {
    pub rail: Option<Rect>,
    pub body: Rect,
    pub grading: Option<Rect>,
}

// (What the side pane shows, `PaneShows` and `pane_shows_for`, is
// `side_pane.rs`'s since refactor 3c.)

/// A stop's Markdown laid out: its key (text, width, theme), the pieces,
/// and their height.
type Drawn = ((String, u32, u64), Vec<NotePiece>, f32);

/// "FOLLOW UP" → "Follow up".
fn title_case(word: &str) -> String {
    let lower = word.to_lowercase();
    let mut chars = lower.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

impl Pane {
    pub fn new(card: Card, debrief: Debrief) -> Pane {
        let len = 1 + debrief.stops.len() + debrief.fixes.len() + debrief.followups.len();
        let mut visited = vec![false; len];
        if let Some(first) = visited.first_mut() {
            *first = true;
        }
        Pane { card, debrief, at: 0, scroll: 0.0, scroll_max: 0.0, drawn: None, sources_at: None, mark: None, source_rows: Vec::new(), chat_keys: false, parts: None, done_at_open: Vec::new(), visited, ended: false, focus: None, target: Default::default(), body_sel: Default::default(), nav: Default::default(), previewed: None }
    }

    /// The debrief as the chat is told it (R): the run's request and
    /// answer, each stop in a few words, the stop shown.
    pub fn loaded(&self) -> Loaded {
        let d = &self.debrief;
        let stops = self
            .stops()
            .into_iter()
            .map(|stop| match stop {
                Stop::Answer => "The answer".to_string(),
                Stop::Page(i) => {
                    let s = &d.stops[i];
                    let mut words = format!("{} · {} [{}]", title_case(grade_word(s.grade)), s.title, s.id);
                    if !s.why.is_empty() {
                        words.push_str(&format!(" (why: {})", s.why.join("; ")));
                    }
                    if !s.followups.is_empty() {
                        words.push_str(&format!(" (follow up: {})", s.followups.join("; ")));
                    }
                    if !s.refused.is_empty() {
                        words.push_str(&format!(" (refused: {})", s.refused.join("; ")));
                    }
                    words
                }
                Stop::Fix(i) => format!("Proposed fix to \"{}\" [{}]: {}", d.fixes[i].title, d.fixes[i].id, d.fixes[i].note.trim()),
                Stop::Open(i) => format!("Left open, {}: {}", d.followups[i].about_words(), d.followups[i].text.trim()),
            })
            .collect();
        let answer = match &self.card.state {
            State::Failed(why) => format!("(It failed.) {why}"),
            _ => d.answer.clone(),
        };
        Loaded { run: self.card.id.clone(), request: self.card.request.clone(), answer, stops, at: self.at, open: true }
    }

    /// The stop shown, in a few words for the chat's Delve line: "Weak ·
    /// Stoic logic", "Fix: Bacon wrote…", "the answer".
    fn stop_words(&self, scene: &Scene) -> String {
        let cut = |text: &str| {
            let text = text.trim();
            if text.chars().count() <= 70 {
                text.to_string()
            } else {
                format!("{}…", text.chars().take(68).collect::<String>().trim_end())
            }
        };
        match self.stop() {
            Stop::Answer => "the answer".into(),
            Stop::Page(i) => format!("{} · {}", title_case(grade_word(self.debrief.stops[i].grade)), cut(&scene.stop_title(&self.debrief.stops[i]))),
            Stop::Fix(i) => format!("Fix · {}", cut(&scene.fix_title(&self.debrief.fixes[i]))),
            Stop::Open(i) => format!("Left open · {}", cut(&scene.title_words(&self.debrief.followups[i].text))),
        }
    }

    pub fn run(&self) -> &str {
        &self.card.id
    }

    /// Every stop, in the tour's order.
    pub fn stops(&self) -> Vec<Stop> {
        let d = &self.debrief;
        let mut out = vec![Stop::Answer];
        out.extend((0..d.stops.len()).map(Stop::Page));
        out.extend((0..d.fixes.len()).map(Stop::Fix));
        out.extend((0..d.followups.len()).map(Stop::Open));
        out
    }

    pub fn stop(&self) -> Stop {
        self.stops().get(self.at).copied().unwrap_or(Stop::Answer)
    }

    /// The page a stop is about (a page stop's, a fix's).
    pub fn page_of(&self, stop: Stop) -> Option<&str> {
        match stop {
            Stop::Page(i) => self.debrief.stops.get(i).map(|s| s.id.as_str()),
            Stop::Fix(i) => self.debrief.fixes.get(i).map(|f| f.id.as_str()),
            Stop::Answer | Stop::Open(_) => None,
        }
    }

    /// Both the buttons and the arrow keys skip pages done before opening.
    /// Past the last stop is the end, and back from it that stop.
    fn step_destination(&self, by: isize) -> Result<finish::Step, &'static str> {
        use finish::Step;
        if self.ended {
            return Ok(if by < 0 { Step::Stop(self.at) } else { Step::End });
        }
        let stops = self.stops();
        let last = stops.len().saturating_sub(1) as isize;
        let done = |at: isize| self.was_done(stops[at as usize]);
        let mut to = self.at as isize;
        for _ in 0..by.unsigned_abs() {
            let mut next = to + by.signum();
            while (0..=last).contains(&next) && done(next) {
                next += by.signum();
            }
            if !(0..=last).contains(&next) {
                break;
            }
            to = next;
        }
        if to as usize != self.at {
            Ok(Step::Stop(to as usize))
        } else if by < 0 {
            Err("At start")
        } else {
            Ok(Step::End)
        }
    }

    /// Goes straight to the stop at `at` (kept in the tour). True when it moved.
    pub fn go_to(&mut self, at: usize) -> bool {
        let to = at.min(self.stops().len().saturating_sub(1));
        if let Some(v) = self.visited.get_mut(to) {
            *v = true;
        }
        let moved = to != self.at || std::mem::take(&mut self.ended);
        (self.at, self.ended) = (to, false);
        self.nav.chosen = nav::Place::Stop(to);
        if moved {
            self.focus_follows();
            self.previewed = None;
            self.scroll = 0.0;
            self.body_sel.select.clear();
        }
        moved
    }
}

/// Whether a card has a debrief to open: finished, with something said or
/// a page written. Running cards have nothing yet.
pub fn readable(card: &Card) -> bool {
    match &card.state {
        State::Running => false,
        State::Failed(why) => !why.trim().is_empty() || !card.thoughts().is_empty(),
        State::Done | State::Stopped => card.summary.as_deref().is_some_and(|s| !s.trim().is_empty()) || !card.thoughts().is_empty(),
    }
}

/// The card's mode, as the board says it, with the key that starts it.
fn mode_words(mode: &RunMode) -> &'static str {
    match mode {
        RunMode::Free => "/ AGENT",
        RunMode::Expand => "EXPAND",
        RunMode::Ask { .. } => "? ASK",
        RunMode::Garden => "GARDEN",
        RunMode::Hunt => "HUNT",
    }
}

/// A grade in words, as its group's head says it.
pub fn grade_word(grade: Grade) -> &'static str {
    match grade {
        Grade::Strong => "STRONG",
        Grade::Weak => "WEAK",
        Grade::FollowUp => "FOLLOW UP",
    }
}

/// Each grade's (and a fix's, an open item's) colour. The words carry it too.
fn stop_colour(t: &Theme, stop: Stop, pane: &Pane) -> Rgb {
    match stop {
        Stop::Answer => t.agent,
        Stop::Page(i) => match pane.debrief.stops.get(i).map(|s| s.grade) {
            Some(Grade::Strong) => t.label_documented,
            Some(Grade::Weak) => t.label_disputed,
            _ => t.agent,
        },
        Stop::Fix(_) => t.accent_bright,
        Stop::Open(_) => t.agent,
    }
}

/// The rail of groups, in order, with how many stops each holds: (word,
/// count, the first stop's place). Empty groups are left out.
fn groups(pane: &Pane) -> Vec<(&'static str, usize, usize)> {
    let mut out: Vec<(&'static str, usize, usize)> = Vec::new();
    for (at, stop) in pane.stops().into_iter().enumerate() {
        let word = match stop {
            Stop::Answer => "ANSWER",
            Stop::Page(i) => grade_word(pane.debrief.stops[i].grade),
            Stop::Fix(_) => "FIXES",
            Stop::Open(_) => "LEFT OPEN",
        };
        match out.last_mut() {
            Some(last) if last.0 == word => last.1 += 1,
            _ => out.push((word, 1, at)),
        }
    }
    out
}

/// The rail's words, in order: (words, whether something there is still
/// User's to do, the first stop's place). A page group counts what's left:
/// "WEAK 2", "WEAK 1 OF 2 LEFT", "WEAK 2 DONE". Fixes and left open are
/// his by hand, so they stay to do; the answer is only read.
fn rail_words(pane: &Pane, handled: &[Option<Handled>]) -> Vec<(String, bool, usize)> {
    let stops = pane.stops();
    groups(pane)
        .into_iter()
        .map(|(word, n, first)| {
            let pages: Vec<usize> = stops[first..first + n].iter().filter_map(|s| if let Stop::Page(i) = s { Some(*i) } else { None }).collect();
            if word == "ANSWER" {
                return (word.to_string(), false, first);
            }
            if pages.is_empty() {
                return (format!("{word} {n}"), true, first);
            }
            let left = pages.iter().filter(|i| handled.get(**i).is_some_and(Option::is_none)).count();
            let words = match left {
                0 => format!("{word} {n} DONE"),
                l if l == n => format!("{word} {n}"),
                l => format!("{word} {l} OF {n} LEFT"),
            };
            (words, left > 0, first)
        })
        .collect()
}

// `Scene`'s debrief methods, by job.
mod acting;
mod article;
mod body;
mod can;
pub(super) mod choices;
mod finish;
mod focus;
mod moving;
pub(super) mod nav;
mod nav_row;
mod opening;
mod placing;
mod scope;
mod screen;
mod shots;
mod steer;
mod target;
mod words;
#[cfg(test)]
pub(crate) mod tests;
