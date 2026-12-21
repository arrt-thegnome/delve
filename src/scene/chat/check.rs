//! Delve's question check (step 10.1d): before the model answers a
//! message that reads as a question, Delve scores it against the meaning
//! index, off the window's thread (the window never waits on Ollama).
//! Under `NOTHING_THRESHOLD` the chat says the library has nothing on it
//! and offers an Ask under the library's root; Ollama off or no index,
//! it says it couldn't check. The model answers either way. Loopback
//! Ollama only (`local::endpoint`); nothing else is sent anywhere.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

use super::card::{By, RunCard};
use crate::graph::Graph;
use delve::local::{self, Embedder, Found, Loaded};
use delve::state;
use crate::models::{Turn, Who};
use crate::scene::Scene;

/// The head of Delve's line in the chat; the turn's first line.
pub const HEAD: &str = "DELVE · BEFORE THE MODEL";

/// What checks a question: the closest page and its score (None: the
/// index has no page), or why it couldn't, in one sentence. Runs off the
/// window's thread, so it may wait on Ollama.
pub type Checker = Arc<dyn Fn(&str, &Graph) -> Result<Option<Found>, String> + Send + Sync>;

/// The words that start a question (case ignored).
const STARTS: [&str; 13] = ["what", "who", "when", "where", "why", "how", "is", "are", "do", "does", "did", "can", "has"];

/// Only a message that reads as a question is checked: it ends in "?" or
/// starts with a question word (a follow-up like "thanks" would score
/// under the threshold and get a needless offer).
pub fn reads_as_question(text: &str) -> bool {
    let text = text.trim();
    if text.ends_with('?') {
        return true;
    }
    let first: String = text.split_whitespace().next().unwrap_or("").chars().filter(|c| c.is_alphanumeric() || *c == '\'').collect::<String>().to_lowercase();
    let first = first.split('\'').next().unwrap_or("");
    STARTS.contains(&first)
}

/// The check itself, given the saved index and the embedder: the
/// closest page, or why not ("run `delve index`" with no index).
pub fn check_with(index: Loaded, embedder: &dyn Embedder, graph: &Graph, question: &str) -> Result<Option<Found>, String> {
    let index = match index {
        Loaded::Found(index) => index,
        Loaded::Missing => return Err("No meaning index for this library yet: run `delve index`.".into()),
        Loaded::Ignored(why) => return Err(format!("{why}: run `delve index`.")),
    };
    embedder.ready()?;
    let vector = embedder.embed(&[question])?.pop().ok_or("Ollama gave no vector for the question.")?;
    if vector.len() != index.dims {
        return Err(format!("{} gave {} numbers for the question where the index has {}: run `delve index --rebuild`.", embedder.model(), vector.len(), index.dims));
    }
    Ok(local::find(&index, graph, &vector, 1).into_iter().next())
}

/// The window's checker: the library's saved index (the model it was
/// last built with) and Ollama on the configured loopback endpoint. It
/// only reads the index; it never builds or updates it.
pub fn library_checker(dir: PathBuf) -> Checker {
    // The state folder is per thread (`--state-dir`): the check's thread
    // uses the window's.
    let home = state::is_overridden().then(state::home);
    Arc::new(move |question: &str, graph: &Graph| {
        if let Some(home) = &home {
            state::set_home(Some(home.clone()));
        }
        let model = local::last_model(&dir).unwrap_or_else(|| local::DEFAULT_MODEL.to_string());
        let ollama = local::Ollama::new(&local::endpoint(&crate::config::load()), &model)?;
        check_with(local::load(&dir, &model), &ollama, graph, question)
    })
}

/// A check on its way: for the user's turn at `turn`.
pub(super) struct Checking {
    pub turn: usize,
    pub question: String,
    coming: Receiver<Result<Option<Found>, String>>,
}

impl Scene {
    /// Starts the check of the user's turn at `turn` when it reads as a
    /// question and the chat has a checker. Never waits.
    pub(super) fn chat_check_start(&mut self, turn: usize, question: &str) {
        let graph = self.graph.clone();
        let Some(pane) = self.chat.as_mut() else { return };
        let Some(checker) = pane.checker.clone().filter(|_| reads_as_question(question)) else { return };
        let (send, coming) = mpsc::channel();
        let asked = question.to_string();
        std::thread::spawn(move || {
            let _ = send.send(checker(&asked, &graph));
        });
        pane.checking.push(Checking { turn, question: question.to_string(), coming });
    }

    /// A check is on its way (the window reads it every poll).
    pub fn chat_checking(&self) -> bool {
        self.chat.as_ref().is_some_and(|p| !p.checking.is_empty())
    }

    /// Takes in every check's answer that came: Delve's line after its
    /// user's turn, and under the threshold an offered Ask under the
    /// root. True when anything changed.
    pub fn chat_check_take(&mut self) -> bool {
        let mut changed = false;
        while let Some((checking, said)) = self.chat_check_next() {
            changed |= self.chat_check_land(checking, said);
        }
        changed
    }

    /// The first check on its way that has answered, taken off the list.
    fn chat_check_next(&mut self) -> Option<(Checking, Result<Option<Found>, String>)> {
        let pane = self.chat.as_mut()?;
        for i in 0..pane.checking.len() {
            let said = match pane.checking[i].coming.try_recv() {
                Ok(said) => said,
                Err(TryRecvError::Empty) => continue,
                Err(TryRecvError::Disconnected) => Err("the check stopped without an answer.".into()),
            };
            return Some((pane.checking.remove(i), said));
        }
        None
    }

    /// One check's answer into the chat.
    fn chat_check_land(&mut self, checking: Checking, said: Result<Option<Found>, String>) -> bool {
        let Checking { turn, question, .. } = checking;
        let closest = |f: &Found| self.graph.get(&f.page).map(|t| format!(" (closest: {} ({}), {:.2})", t.title, t.id, f.score));
        let line = match &said {
            Err(why) => format!("Couldn't check the library: {why}"),
            Ok(Some(f)) if f.score >= local::NOTHING_THRESHOLD => return false,
            Ok(found) => format!("The library has nothing on this{}.", found.as_ref().and_then(closest).unwrap_or_default()),
        };
        let at = turn + 1;
        let Some(pane) = self.chat.as_mut() else { return false };
        let at = at.min(pane.chat.turns.len());
        pane.chat.turns.insert(at, Turn { who: Who::Note, text: format!("{HEAD}\n{line}") });
        pane.cards.shift(at);
        // Checks still on their way for later turns: those turns moved down one.
        for other in pane.checking.iter_mut().filter(|c| c.turn >= at) {
            other.turn += 1;
        }
        // A newer message since: the line stays, its offer is already over.
        let newer = pane.chat.turns.iter().skip(at + 1).any(|t| t.who == Who::User);
        // A card after the line (the reply's, live or already started):
        // the offer comes in ended, so it never goes live behind it.
        let later_card = pane.cards.list.iter().any(|c| c.after > at);
        if said.is_ok() && !newer {
            let home = self.graph.home_id().to_string();
            let title = self.graph.get(&home).map_or_else(|| "Library".to_string(), |t| t.title.clone());
            let model = self.ask_model.clone();
            let cost = self.likely_cost(true, &model);
            let mut card = RunCard::new(Some(question), home, title, By::Delve, model, cost, at + 1);
            if later_card {
                card.state = super::card::CardState::NotStarted(super::card::Ended::Late);
            }
            if let Some(pane) = self.chat.as_mut() {
                pane.cards.add(card);
            }
        }
        true
    }
}
