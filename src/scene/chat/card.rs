//! The run card (step 10.1d): a run proposed in the chat, by the model's
//! `EXPAND id` or `ASK id "question"` line or offered by Delve when the
//! library has nothing on a question. Only Ctrl+Y starts it, through the
//! boxes' own start (`start_run_on`); it never starts on its own. One card
//! is live at a time, the newest; a new message ends it. Ctrl+Y never
//! starts a card that isn't fully in view: the first press scrolls it back.

use super::short_model;
use crate::agents::{AT_ONCE, EXPAND_PAGES};
use crate::models::ModelId;
use crate::scene::Scene;

use super::expand_ask::RunOn;

/// Who proposed the run.
#[derive(Debug, Clone, PartialEq)]
pub enum By {
    /// The chat's model, by its reply line.
    Model(ModelId),
    /// Delve, after its question check found nothing.
    Delve,
}

/// Why a card that was live no longer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// The user sent another message.
    Sent,
    /// A newer card came (the reply's, after Delve's offer).
    Newer,
    /// Delve's offer came in after the model had proposed a run for the
    /// same message (the check was slow): it never goes live.
    Late,
}

/// Where a card is in its life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardState {
    /// Ctrl+Y starts it.
    Live,
    /// Started: its run's id ("" in a dry run).
    Started(String),
    NotStarted(Ended),
}

/// One run card in the chat.
#[derive(Debug, Clone, PartialEq)]
pub struct RunCard {
    /// None: an Expand. Some: an Ask's question.
    pub question: Option<String>,
    pub page: String,
    pub title: String,
    pub by: By,
    /// The run's model: the Expand or `?` box's pick when it was made.
    pub model: ModelId,
    /// "likely about $0.62, median of 12 Expand runs", read once.
    pub cost: String,
    pub state: CardState,
    /// Drawn after this many of the chat's turns.
    pub after: usize,
}

impl RunCard {
    pub fn new(question: Option<String>, page: String, title: String, by: By, model: ModelId, cost: String, after: usize) -> RunCard {
        RunCard { question, page, title, by, model, cost, state: CardState::Live, after }
    }

    fn kind(&self) -> &'static str {
        if self.question.is_some() { "ASK" } else { "EXPAND" }
    }

    /// The card's lines, as drawn, with `running` runs going.
    pub fn lines(&self, running: usize) -> Lines {
        let kind = self.kind();
        let count = format!("{running} OF {AT_ONCE} RUNNING");
        let what = match &self.question {
            None => Line::Title(self.title.clone()),
            Some(q) => Line::Question(format!("\"{q}\"")),
        };
        let root = if self.page == crate::graph::ROOT { " (its root)" } else { "" };
        match &self.state {
            CardState::Live => {
                let full = running >= AT_ONCE;
                let (head, side) = match (&self.by, full) {
                    (_, true) => (format!("{kind} · NO CORE FREE"), count.clone()),
                    (By::Delve, false) => (format!("{kind} · OFFERED BY DELVE"), format!("nothing found, under {:.2}", delve::local::NOTHING_THRESHOLD)),
                    (By::Model(m), false) => (format!("{kind} · PROPOSED BY {}", short_model(&m.name()).to_uppercase()), count.clone()),
                };
                let (least, most) = EXPAND_PAGES;
                let under = match &self.question {
                    None => format!("{least} TO {most} PAGES, PROPOSED · they wait in your review (Ctrl+R)"),
                    Some(_) => format!("A QUESTION, ANSWERED UNDER {}{root} · {count}", self.title),
                };
                // A card runs Expand or Ask, on a built-in (configured
                // backends are Chat-only), so no registry is read here.
                let paid = if crate::models::paid_for_model(&self.model, &crate::models::ModelRegistry::default()) { "PAID" } else { "FREE" };
                let tag = format!("{} · {paid}", short_model(&self.model.name()).to_uppercase());
                let go = if full { Go::NoCore } else { Go::Starts };
                Lines { head, side, lines: vec![what, Line::Under(under), Line::On(tag, self.cost.clone())], go: Some(go), tone: if full { Tone::Wait } else { Tone::Live } }
            }
            CardState::Started(run) => {
                let side = if run.is_empty() { "on the board".to_string() } else { format!("run {run}") };
                let waits = if self.question.is_some() { "Its answer waits" } else { "Its pages wait" };
                Lines { head: format!("{kind} · STARTED"), side, lines: vec![what, Line::Under(format!("In What's running (Space). {waits} in your review (Ctrl+R)."))], go: None, tone: Tone::Done }
            }
            CardState::NotStarted(why) => {
                let side = match why {
                    Ended::Sent => "you sent another message",
                    Ended::Newer => "a newer card is live",
                    Ended::Late => "the model proposed a run after it",
                };
                Lines { head: format!("{kind} · NOT STARTED"), side: side.into(), lines: vec![what], go: None, tone: Tone::Old }
            }
        }
    }
}

/// A card's lines, top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Lines {
    pub head: String,
    pub side: String,
    pub lines: Vec<Line>,
    pub go: Option<Go>,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// The page's title (an Expand): at most two lines, then "…".
    Title(String),
    /// The Ask's question, in quotes.
    Question(String),
    /// What the run does, and how many are going.
    Under(String),
    /// The model's tag and the likely cost.
    On(String, String),
}

/// The key row of a live card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Go {
    Starts,
    /// 3 of 3 running: ^Y dimmed, and why.
    NoCore,
}

/// The card's colour, by state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Live,
    Wait,
    Done,
    Old,
}

/// What Ctrl+Y says with no core free.
pub const NO_CORE: &str = "3 of 3 running: wait for one to end.";
/// What the key row says on a live card.
pub const IGNORE: &str = "Ignore it and nothing starts.";

/// Where the live card was last drawn: its place in the transcript, its
/// height, the transcript's and the area's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Seen {
    pub card: usize,
    pub offset: f32,
    pub h: f32,
    pub total: f32,
    pub area_h: f32,
}

/// The chat's run cards, in transcript order (by `after`).
#[derive(Debug, Default)]
pub struct Cards {
    pub list: Vec<RunCard>,
    pub(super) seen: Option<Seen>,
    /// Tests: each card line drawn this frame, and where (logical px).
    #[cfg(test)]
    pub(super) drawn: Vec<(String, crate::plex::Rect)>,
}

impl Cards {
    /// The live card, if any.
    pub fn live(&self) -> Option<usize> {
        self.list.iter().position(|c| c.state == CardState::Live)
    }

    /// A new card in its place; only the newest in the transcript stays
    /// live (the reply's, after Delve's offer).
    pub fn add(&mut self, card: RunCard) {
        let at = self.list.iter().position(|c| c.after > card.after).unwrap_or(self.list.len());
        self.list.insert(at, card);
        let newest = self.list.iter().rposition(|c| c.state == CardState::Live);
        for (i, c) in self.list.iter_mut().enumerate() {
            if c.state == CardState::Live && Some(i) != newest {
                c.state = CardState::NotStarted(Ended::Newer);
            }
        }
    }

    /// A new message: the live card ends.
    pub fn end_live(&mut self) {
        if let Some(i) = self.live() {
            self.list[i].state = CardState::NotStarted(Ended::Sent);
        }
    }

    /// A turn went in at `at`: the cards drawn at or after it move down
    /// one. (A reply with no words leaves its card right after the user's
    /// turn, at `at` itself, and it belongs under Delve's line there.)
    pub fn shift(&mut self, at: usize) {
        for c in self.list.iter_mut().filter(|c| c.after >= at) {
            c.after += 1;
        }
    }

    /// The scroll that brings the live card fully into view, when it
    /// isn't (None: it is, or it was never drawn, or can't move).
    pub(super) fn scroll_to_see(&self, scroll: f32, scroll_max: f32) -> Option<f32> {
        let seen = self.seen.filter(|s| Some(s.card) == self.live())?;
        if seen.total <= seen.area_h {
            return None;
        }
        let top = seen.area_h - seen.total + scroll + seen.offset;
        let bottom = top + seen.h;
        let to = if seen.h > seen.area_h || top < -0.5 {
            scroll - top
        } else if bottom > seen.area_h + 0.5 {
            scroll - (bottom - seen.area_h)
        } else {
            return None;
        };
        let to = to.clamp(0.0, scroll_max);
        ((to - scroll).abs() > 0.5).then_some(to)
    }
}

/// "likely about $0.62, median of 12 Expand runs": the median cost of
/// the past runs of this kind on this model; under 3, none yet.
pub fn likely(lines: &[crate::cost::Line], ask: bool, model: &ModelId) -> String {
    let (what, name) = if ask { ("ask", "Ask") } else { ("expand", "Expand") };
    let model = model.name();
    let mut costs: Vec<f64> = lines.iter().filter(|l| l.what == what && l.model == model).filter_map(|l| l.usage.cost).collect();
    if costs.len() < 3 {
        return "no cost history for this model yet".into();
    }
    costs.sort_by(f64::total_cmp);
    let n = costs.len();
    let median = if n % 2 == 1 { costs[n / 2] } else { (costs[n / 2 - 1] + costs[n / 2]) / 2.0 };
    let money = crate::cost::money(median);
    format!("likely about {}, median of {n} {name} runs", money.trim_start_matches("≈ "))
}

impl Scene {
    /// The likely cost of an Expand or Ask on `model`, from the ledger
    /// and the run folders (read now, once per card).
    pub(super) fn likely_cost(&self, ask: bool, model: &ModelId) -> String {
        let cost = &self.board.cost;
        let ledger = cost.ledger.clone().unwrap_or_default();
        likely(&crate::cost::all_lines(&ledger, &cost.runs), ask, model)
    }

    /// A reply's proposal as a card, after the first `after` turns.
    pub(super) fn chat_card_from_reply(&mut self, run: crate::navigator::Proposal, by: ModelId, after: usize) {
        let Some(title) = self.graph.get(&run.page).map(|t| t.title.clone()) else { return };
        let model = if run.question.is_some() { self.ask_model.clone() } else { self.expand_model.clone() };
        let cost = self.likely_cost(run.question.is_some(), &model);
        let card = RunCard::new(run.question, run.page, title, By::Model(by), model, cost, after);
        if let Some(pane) = self.chat.as_mut() {
            pane.cards.add(card);
        }
    }

    /// Ctrl+Y in the chat: starts the live card, through the boxes' own
    /// start. Not fully in view, it's scrolled back first and nothing
    /// starts. No live card: nothing, and nothing new said.
    pub(super) fn chat_start_card(&mut self) {
        let Some(pane) = self.chat.as_mut() else { return };
        let Some(i) = pane.cards.live() else { return };
        if let Some(to) = pane.cards.scroll_to_see(pane.scroll, pane.scroll_max) {
            pane.scroll = to;
            return self.say("The run card is in view: Ctrl+Y again starts it".into(), false);
        }
        if self.board.agents.running() >= AT_ONCE {
            return self.say(NO_CORE.into(), true);
        }
        let card = pane.cards.list[i].clone();
        let started = self.start_run_on(RunOn { page: &card.page, title: &card.title, model: &card.model, question: card.question.as_deref() });
        if let (Some(run), Some(pane)) = (started, self.chat.as_mut()) {
            pane.cards.list[i].state = CardState::Started(run);
        }
    }
}
