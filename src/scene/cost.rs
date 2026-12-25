//! The estimated model cost in the window (`cost.rs`
//! has the ledger). Settings' Cost row (On by default) shows it; Off hides
//! every figure, and the ledger is still written.
//!
//! - The top bar: "≈ $6.83 TODAY" beside REVIEW (every app in the ledger,
//!   plus Delve's run folders it doesn't have; "· ALL APPS" when another
//!   app's spend is in it). Its tooltip, and the panel's screen on a click,
//!   say "est. at list price", since open, and what isn't priced. It's the
//!   first thing the top bar drops when room runs out.
//! - Each finished run's card, its run log row, and its debrief's head.
//! - The Navigator's head: the chat's total so far.
//!
//! Figures change in place when a call ends; nothing moves.

use super::Scene;
use crate::agents::State;
use crate::cost::{self, Total, Usage};

impl Scene {
    /// Settings' Cost row is On: figures show.
    pub fn cost_shown(&self) -> bool {
        self.settings.cost
    }

    /// Reads the ledger again if it (or the finished runs) changed, and
    /// says once if a run's ledger line couldn't be written. True when a
    /// figure on screen changed (redraw).
    pub fn cost_refresh(&mut self) -> bool {
        if let Some(problem) = self.board.agents.ledger_problem.take() {
            if !self.board.cost.problem.as_ref().is_some_and(|p| *p == problem) {
                self.say(format!("Couldn't write the cost ledger: {problem}"), true);
                self.board.cost.problem = Some(problem);
            }
        }
        let now = crate::agents::now();
        let finished = self.board.agents.cards.iter().filter(|c| c.state != State::Running).count() + self.board.agents.closed_count();
        self.board.cost.refresh(super::runlog::today_start(now), finished as u64) && self.cost_shown()
    }

    /// The chat's replies so far, summed (None before the first one).
    pub fn chat_cost(&self) -> Option<Total> {
        let pane = self.chat.as_ref()?;
        if pane.spent.is_empty() {
            return None;
        }
        let mut total = Total::default();
        for usage in &pane.spent {
            total.add(cost::APP, usage);
        }
        Some(total)
    }

    /// A chat reply ended (or was stopped): its usage counts in the chat's
    /// total, and a real call gets its ledger line. `real`: it was a call,
    /// not a test's or a shot's made-up one.
    pub(super) fn chat_spent(&mut self, model: &str, mut usage: Usage, real: bool) {
        // A free configured backend (local Ollama) reports no cost: it
        // costs nothing, so it's priced at 0, not "cost unknown". A paid
        // one with no figure stays not priced.
        if usage.cost.is_none() {
            let free = crate::models::ModelId::parse_with_registry(model, &self.sign_ins.registry).is_some_and(|m| m.backend == crate::models::Backend::Custom && !self.model_paid(&m));
            if free {
                usage.cost = Some(0.0);
            }
        }
        if let Some(pane) = self.chat.as_mut() {
            pane.spent.push(usage);
        }
        if !real {
            return;
        }
        let Some(ledger) = self.board.cost.ledger.clone() else { return };
        let line = cost::Line::delve(crate::agents::now(), "chat", model, None, usage);
        match cost::append(&ledger, &line) {
            Ok(()) => {
                self.cost_refresh();
            }
            Err(problem) => {
                if self.board.cost.problem.is_none() {
                    self.say(format!("Couldn't write the cost ledger: {problem}"), true);
                }
                self.board.cost.problem = Some(problem);
            }
        }
    }

    /// A shot's cost On (`--set cost=on`): the ledger under
    /// `$XDG_STATE_HOME` read (a made-up one, never the user's: bin/shots
    /// points it at a temp folder), the window "opened" half an hour ago.
    pub fn shot_cost(&mut self, on: bool) {
        self.settings.cost = on;
        if on {
            let now = crate::agents::now();
            self.board.cost = cost::Board::new(Some(cost::ledger_file()), crate::agents::default_root(), now.saturating_sub(1800));
            self.cost_refresh();
        }
    }

    /// The top bar's readout and its tooltip, when shown.
    pub(super) fn cost_readout(&self) -> Option<(String, String)> {
        (self.cost_shown() && self.board.cost.ledger.is_some()).then(|| (self.board.cost.readout(), self.board.cost.detail()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Dry;
    use delve_render::shared_gpu::test_gpu as gpu;
    use std::time::Instant;

    fn library(name: &str) -> delve::testdir::TestDir {
        let dir = delve::testdir::TestDir::new(&format!("scene-ledger-{name}"));
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        std::fs::write(dir.join("pages/topic.md"), "---\ntitle: Topic\nparents:\n  - library\nchildren:\n  - kid\n  - kid2\n  - kid3\n---\nA topic.\n").unwrap();
        for (id, title) in [("kid", "Kid"), ("kid2", "Second kid"), ("kid3", "Third kid")] {
            std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: {title}\nkind: claim\n---\n")).unwrap();
        }
        dir
    }

    /// A scene with a made-up ledger (today: $2.50 priced, one unpriced),
    /// a done card, the run log, a debrief and a chat reply: every place a
    /// figure shows.
    fn busy(name: &str) -> (Scene, delve::testdir::TestDir) {
        let dir = library(name);
        let ledger = dir.join("state/delve/model-cost.jsonl");
        let now = crate::agents::now();
        cost::append(&ledger, &cost::Line::delve(now - 5, "agent", "claude/claude-opus-5-5", Some("1"), Usage { cost: Some(2.5), ..Usage::default() })).unwrap();
        cost::append(&ledger, &cost::Line::delve(now - 4, "chat", "codex/gpt-5.5", None, Usage { input: 9, ..Usage::default() })).unwrap();
        let mut scene = Scene::new(dir.to_path_buf());
        scene.dry = Some(Dry { usage: Some(Usage { cost: Some(0.0412), ..Usage::default() }), ..Dry::default() });
        scene.motion = false;
        scene.lens_file = dir.join("state/lens");
        scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
        scene.board.cost = cost::Board::new(Some(ledger), dir.join("agents"), now - 60);
        scene.resize(2560.0, 1400.0, 1.0);
        scene.go("topic", Instant::now(), true);
        scene.fake_card("expand-done").unwrap();
        scene.cost_refresh();
        (scene, dir)
    }

    /// Every string drawn in a frame, in capitals (Silicon rig sets its
    /// labels in sentence case; these tests read the words, not the case).
    fn words(scene: &mut Scene, gpu: &crate::gpu::Gpu) -> String {
        scene.frame(gpu, Instant::now() + std::time::Duration::from_secs(2));
        scene.made.join("\n").to_uppercase()
    }

    #[test]
    fn the_figures_show_and_off_hides_every_one() {
        let Some(gpu) = gpu() else { return };
        let (mut scene, dir) = busy("off");
        let now = Instant::now();
        // The top bar and the done card.
        let on = words(&mut scene, &gpu);
        assert!(on.contains("≈ $2.50 TODAY"), "{on}");
        assert!(on.contains("≈ $1.17"), "the done card's figure: {on}");
        // The run log, the debrief, the chat: each its own figure.
        scene.shot_runs("open").unwrap();
        let log = words(&mut scene, &gpu);
        assert!(log.contains("EST. AT LIST PRICE") && log.contains("COST UNKNOWN"), "{log}");
        scene.run_log = None;
        scene.shot_debrief("answer", now).unwrap();
        let debrief = words(&mut scene, &gpu);
        // (A floating debrief is narrow: the figure alone, its tip in full.)
        assert!(debrief.contains("DEBRIEF · EXPAND · OPUS 5.5 · ≈ $0.84"), "{debrief}");
        scene.close_debrief();
        scene.go("topic", now, true);
        scene.shot_chat("reply", now).unwrap();
        scene.dry.as_mut().unwrap().usage = Some(Usage { cost: Some(0.0412), ..Usage::default() });
        let chat = words(&mut scene, &gpu);
        assert!(chat.contains("≈ $0.04"), "the chat's head: {chat}");
        // Off: no figure anywhere, the same views.
        scene.settings.cost = false;
        let mut off = words(&mut scene, &gpu);
        scene.toggle_chat();
        scene.shot_runs("open").unwrap();
        off.push_str(&words(&mut scene, &gpu));
        scene.run_log = None;
        scene.go("topic", now, true);
        scene.shot_debrief("answer", now).unwrap();
        off.push_str(&words(&mut scene, &gpu));
        for figure in ["≈", "$", "COST", "LIST PRICE", "cost unknown"] {
            assert!(!off.to_uppercase().contains(&figure.to_uppercase()), "Off hides {figure}: {off}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_chat_counts_each_reply_and_unknowns_apart() {
        let (mut scene, dir) = busy("chat");
        scene.toggle_chat();
        assert_eq!(scene.chat_cost(), None, "nothing said yet");
        scene.chat_spent("claude/claude-sonnet-5-5", Usage { cost: Some(0.03), ..Usage::default() }, false);
        scene.chat_spent("codex/gpt-5.5", Usage { input: 100, ..Usage::default() }, false);
        let total = scene.chat_cost().unwrap();
        assert_eq!((total.words(), total.not_priced()), ("≈ $0.03".to_string(), " + 1 not priced".to_string()));
        // Made-up replies write no ledger line.
        assert_eq!(cost::read(scene.board.cost.ledger.as_ref().unwrap()).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_real_reply_writes_one_line() {
        let (mut scene, dir) = busy("real");
        scene.toggle_chat();
        scene.chat_spent("claude/claude-sonnet-5-5", Usage { output: 7, cost: Some(0.02), ..Usage::default() }, true);
        let lines = cost::read(scene.board.cost.ledger.as_ref().unwrap());
        assert_eq!(lines.len(), 3);
        assert_eq!((lines[2].what.as_str(), lines[2].model.as_str(), lines[2].usage.cost), ("chat", "claude/claude-sonnet-5-5", Some(0.02)));
        // The top bar's figure took it in.
        assert!((scene.board.cost.today.cost - 2.52).abs() < 1e-9);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
