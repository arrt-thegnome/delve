//! Starting an Expand or an Ask on its picked model (moved out of
//! `chat.rs` in split 1d): Enter in the Expand box and in the `?` box,
//! and Ctrl+Y on the chat's run card (step 10.1d), all through
//! `start_run_on`.

use super::short_model;
use crate::models::ModelId;
use crate::scene::{Find, Mode, Scene};

/// What a run starts on: its page, its model, and an Ask's question
/// (None: an Expand).
pub(in crate::scene) struct RunOn<'a> {
    pub page: &'a str,
    pub title: &'a str,
    pub model: &'a ModelId,
    pub question: Option<&'a str>,
}

impl Scene {
    // ---- Expand and Ask, on their picked models ----

    /// Enter in the Expand box: an Expand from the centre, on its model.
    pub(in crate::scene) fn expand_now(&mut self) {
        let (focus, title, model) = (self.focus.clone(), self.thought().title.clone(), self.expand_model.clone());
        self.start_run_on(RunOn { page: &focus, title: &title, model: &model, question: None });
    }

    /// Enter in the `?` box: an Ask from the centre, on its model. Not
    /// started, it's kept in the box, so what was said isn't lost.
    pub(in crate::scene) fn ask_now(&mut self, question: &str) {
        let (focus, title, model) = (self.focus.clone(), self.thought().title.clone(), self.ask_model.clone());
        if self.start_run_on(RunOn { page: &focus, title: &title, model: &model, question: Some(question) }).is_none() {
            self.find = Some(Find::with_query(Mode::Ask, question));
        }
    }

    /// Starts an Expand (no question) or an Ask on `on`'s page and model,
    /// and says so; the LOCAL refusal and the dry run come along. The
    /// run's id ("" in a dry run), or None when it didn't start (said).
    pub(in crate::scene) fn start_run_on(&mut self, on: RunOn) -> Option<String> {
        let RunOn { page, title, model, question } = on;
        let spend = if question.is_some() { crate::scene::line::Spend::Ask } else { crate::scene::line::Spend::Expand };
        // (The box opened on LINE, then LOCAL: refused here too.)
        if let Some(why) = self.local_refusal(spend, model) {
            self.say(why, true);
            return None;
        }
        let started = match (self.dry.as_mut(), question) {
            (Some(_), Some(q)) if q.trim().is_empty() => Err("say what to ask".to_string()),
            (Some(dry), _) => {
                dry.runs.push((question.map_or("expand".into(), |q| format!("ask: {}", q.trim())), model.clone()));
                dry.pages.push(page.to_string());
                Ok(String::new())
            }
            (None, None) => self.board.agents.start_expand_on(model, page, title),
            (None, Some(q)) => self.board.agents.start_ask_on(model, q, page, title),
        };
        let what = if question.is_some() { "Ask" } else { "Expand" };
        match started {
            Ok(run) => {
                if !run.is_empty() {
                    self.board.running_seen.insert(run.clone());
                }
                let short = short_model(&model.name());
                let (least, most) = crate::agents::EXPAND_PAGES;
                self.say(
                    match question {
                        None => format!("Expand started on \"{title}\" ({short}): {least} to {most} pages, proposed. It's on the board"),
                        Some(_) => format!("Ask started ({short}): a question page under \"{title}\", answered on the map. It's on the board"),
                    },
                    false,
                );
                Some(run)
            }
            Err(error) => {
                self.say(format!("Couldn't start the {what}: {error}"), true);
                None
            }
        }
    }
}
