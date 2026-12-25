//! LINE / LOCAL (after the Teletype 33's dial): a slide switch at the
//! right of the top bar. On LINE, models and agents
//! can run and spend. On LOCAL, every action that would start a paid
//! model call from the window is dimmed in place and says why when
//! pressed; a model that runs on this machine (free) still runs, and an
//! agent already running finishes its run. Ctrl+Shift+O and a click on
//! the switch go through `toggle_line`. Kept in the settings file
//! (`line: local`), so a restart doesn't quietly go back on LINE.
//!
//! The command line's `--start` runs aren't blocked by the window's
//! switch: they already need `--start` to spend.

use super::Scene;
use crate::models::ModelId;
use std::time::{Duration, Instant};
#[cfg(test)]
use winit::keyboard::Key;

/// What would spend, in the words its refusal says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spend {
    /// `?`: an Ask.
    Ask,
    /// `/`: an agent run.
    Agent,
    /// Ctrl+Shift+E: an Expand.
    Expand,
    /// Enter in the chat: the Navigator.
    Chat,
    /// Shift+Enter in the chat: a / run replying to a debrief.
    Reply,
    /// R in a debrief: the chat about it.
    Debrief,
    /// ⇧G in HEALTH: a gardener run.
    Garden,
}

impl Spend {
    /// "an Expand", as the refusal says it.
    pub fn words(self) -> &'static str {
        match self {
            Spend::Ask => "an Ask",
            Spend::Agent => "an agent run",
            Spend::Expand => "an Expand",
            Spend::Chat => "the chat",
            Spend::Reply => "a / run",
            Spend::Debrief => "the debrief's chat (R)",
            Spend::Garden => "a gardener run",
        }
    }
}

/// The refusal's words for `what`.
pub fn refusal(what: Spend) -> String {
    format!("LOCAL: {} calls a paid model, and nothing spends while LOCAL. Ctrl+Shift+O goes back on LINE", what.words())
}

/// What Just changed says when the switch changes.
pub const GONE_LOCAL: &str = "LOCAL: nothing spends. Runs already going finish";
pub const GONE_LINE: &str = "On LINE: models can spend again";

/// The switch's knob slides over this, once (off with reduced motion).
pub const SLIDE: Duration = Duration::from_millis(200);

/// The switch's key, as its cap shows it.
pub const KEY: &str = "Ctrl+Shift+O";

/// Ctrl+Shift+O, the switch's key.
#[cfg(test)]
pub fn is_line_key(key: &Key, ctrl: bool, shift: bool, alt: bool) -> bool {
    ctrl && shift && !alt && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("o"))
}

impl Scene {
    /// LOCAL now.
    pub fn local(&self) -> bool {
        self.settings.local
    }

    /// Ctrl+Shift+O, or a click on the switch: LINE to LOCAL or back,
    /// kept, and said on Just changed. Runs already going are left alone.
    pub fn toggle_line(&mut self) {
        self.settings.local = !self.settings.local;
        self.line_slid = Some(crate::clock::now());
        let word = if self.settings.local { GONE_LOCAL } else { GONE_LINE };
        // (Nothing to do with motion: the knob's slide isn't the news.)
        self.keep_settings_still(word, true);
    }

    /// A click on the switch in the top bar (its button): `toggle_line`.
    pub(super) fn press_line_switch(&mut self) {
        self.toggle_line();
    }

    /// Why `what` on `model` can't start now: LOCAL, and the model is
    /// paid. None when it can (LINE, or a free model). A configured
    /// backend is paid as its config says (`paid = false` sends on LOCAL:
    /// LOCAL stops spending, not the network).
    pub fn local_refusal(&self, what: Spend, model: &ModelId) -> Option<String> {
        (self.local() && self.model_paid(model)).then(|| refusal(what))
    }

    /// Where the switch's knob is now, 0 (LINE) to 1 (LOCAL): sliding for
    /// `SLIDE` after a change, while motion is on.
    pub(super) fn line_knob(&self, now: Instant) -> f32 {
        let to = if self.local() { 1.0 } else { 0.0 };
        match self.line_slid.filter(|_| self.hover_motion_on()).and_then(|start| crate::motion::playing(start, now, SLIDE)) {
            Some(p) => {
                let e = crate::motion::smooth(p);
                if self.local() { e } else { 1.0 - e }
            }
            None => to,
        }
    }

    /// The `/` box's run's model (a `/` run is on the research model).
    pub(super) fn agent_model(&self) -> ModelId {
        ModelId::research()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::{Card, RunMode, State};
    use crate::models::{Backend, ModelId};
    use crate::scene::caps::test_scene;
    use crate::scene::Mode;
    use std::time::Instant;

    fn said(scene: &Scene) -> String {
        scene.said_text().unwrap_or_default().to_string()
    }

    fn local_scene(name: &str) -> (Scene, delve::testdir::TestDir) {
        let (mut scene, dir) = test_scene(name, 2560.0, 1400.0);
        scene.settings.local = true;
        (scene, dir)
    }

    fn btn_dim(scene: &Scene, key: &str) -> (bool, Option<String>) {
        let b = scene.bar_groups().into_iter().flat_map(|g| g.items).find_map(|i| match i {
            crate::scene::bar::Item::Btn(b) if b.keys.iter().any(|k| k == key) => Some(b),
            _ => None,
        });
        let b = b.unwrap_or_else(|| panic!("no {key} on the bar"));
        (b.dim, b.why)
    }

    /// The CHAT group's button for `key` (Enter is also the page's open).
    fn chat_btn(scene: &Scene, key: &str) -> (bool, Option<String>) {
        let b = scene.bar_groups().into_iter().filter(|g| g.tag == "CHAT").flat_map(|g| g.items).find_map(|i| match i {
            crate::scene::bar::Item::Btn(b) if b.keys.iter().any(|k| k == key) => Some(b),
            _ => None,
        });
        let b = b.unwrap_or_else(|| panic!("no {key} in CHAT"));
        (b.dim, b.why)
    }

    fn debrief_card() -> Card {
        Card {
            id: "1".into(),
            mode: RunMode::Free,
            model: Some("claude/claude-opus-5-5".into()),
            request: "What does this rest on?".into(),
            focus: "claim".into(),
            started: 100,
            ended: Some(200),
            state: State::Done,
            doing: String::new(),
            added: Vec::new(),
            touched: Vec::new(),
            summary: Some("It rests on the claim.".into()),
            cost: None,
        }
    }

    fn debrief() -> crate::debrief::Debrief {
        crate::debrief::Debrief { answer: "It rests on the claim.".into(), stops: Vec::new(), fixes: Vec::new(), followups: Vec::new(), links: Default::default() }
    }

    /// the user's rule (Nov 30 2026): in LOCAL each paid entry point is dimmed
    /// in place and refuses with its reason; nothing is called.
    #[test]
    fn local_blocks_each_paid_entry_point_and_says_why() {
        let (mut scene, dir) = local_scene("local-blocks");
        let now = Instant::now();
        // Ask (?): dim on the bar, with its why; the box doesn't open.
        assert_eq!(btn_dim(&scene, "?"), (true, Some(refusal(Spend::Ask))));
        scene.start_ask_box();
        assert!(scene.find.is_none(), "the Ask box stays shut");
        assert_eq!(said(&scene), refusal(Spend::Ask));
        assert!(said(&scene).starts_with("LOCAL: an Ask calls a paid model, and nothing spends while LOCAL. Ctrl+Shift+O goes back on LINE"));
        // The agent box (/).
        assert_eq!(btn_dim(&scene, "/"), (true, Some(refusal(Spend::Agent))));
        scene.start_agent_box();
        assert!(scene.find.is_none(), "the / box stays shut");
        assert_eq!(said(&scene), refusal(Spend::Agent));
        // Expand (Ctrl+Shift+E).
        assert_eq!(btn_dim(&scene, "Ctrl+Shift+E"), (true, Some(refusal(Spend::Expand))));
        scene.start_expand();
        assert!(scene.find.is_none(), "the Expand box stays shut");
        assert_eq!(said(&scene), refusal(Spend::Expand));
        assert_eq!(said(&scene), "LOCAL: an Expand calls a paid model, and nothing spends while LOCAL. Ctrl+Shift+O goes back on LINE");
        // A box opened on LINE, then LOCAL: Enter refuses too.
        scene.settings.local = false;
        scene.start_expand();
        scene.settings.local = true;
        scene.expand_now();
        assert!(scene.dry.as_ref().unwrap().runs.is_empty(), "no Expand ran");
        assert_eq!(said(&scene), refusal(Spend::Expand));
        scene.find = None;
        scene.ask_now("Who first said this?");
        assert!(scene.dry.as_ref().unwrap().runs.is_empty(), "no Ask ran");
        assert_eq!(said(&scene), refusal(Spend::Ask));
        assert_eq!(scene.find.as_ref().map(|f| f.query()), Some("Who first said this?"), "the question kept in its box");
        scene.find = None;
        // Sending in the chat (Enter): nothing called, the words kept.
        scene.toggle_chat();
        // An empty box: Enter only opens the selection (free), so it isn't
        // dimmed and nothing is said. (Shift+Enter is on the bar only with
        // a debrief loaded; the same rule covers it.)
        assert_eq!(chat_btn(&scene, "Enter"), (false, None), "empty chat: Enter opens, free");
        scene.chat.as_mut().unwrap().input.set_text("What does this rest on?");
        assert_eq!(chat_btn(&scene, "Enter"), (true, Some(refusal(Spend::Chat))));
        assert!(scene.chat_send());
        assert!(scene.dry.as_ref().unwrap().calls.is_empty(), "the chat called nothing");
        assert_eq!(scene.chat.as_ref().unwrap().input.as_str(), "What does this rest on?", "kept in the box");
        assert_eq!(said(&scene), refusal(Spend::Chat));
        // Shift+Enter in the chat (a / run): refused before anything else.
        assert!(scene.chat_send_run());
        assert!(scene.dry.as_ref().unwrap().runs.is_empty(), "no / run");
        assert_eq!(said(&scene), refusal(Spend::Reply));
        // The answer's debrief: R (its chat) refuses with its reason.
        assert!(scene.open_debrief_with(debrief_card(), debrief(), now));
        assert_eq!(scene.reply_refused(), Some(refusal(Spend::Debrief)));
        // The gardener (⇧G in HEALTH), on its paid model.
        assert!(scene.garden_model().paid());
        scene.health_garden();
        assert!(scene.dry.as_ref().unwrap().runs.is_empty(), "no gardener run");
        assert_eq!(said(&scene), refusal(Spend::Garden));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A model that runs on this machine is free: LOCAL leaves its calls alone.
    #[test]
    fn local_leaves_a_free_models_call_alone() {
        let (mut scene, dir) = local_scene("local-free");
        let free = ModelId::new(Backend::Claude, "local-test");
        assert!(!free.paid());
        assert_eq!(scene.local_refusal(Spend::Expand, &free), None);
        assert_eq!(scene.local_refusal(Spend::Expand, &ModelId::research()), Some(refusal(Spend::Expand)));
        scene.expand_model = free.clone();
        scene.ask_model = free.clone();
        scene.gardener_model = free.clone();
        assert!(!btn_dim(&scene, "Ctrl+Shift+E").0 && !btn_dim(&scene, "?").0, "free: lit");
        scene.start_expand();
        assert!(scene.find.as_ref().is_some_and(|f| f.mode == Mode::Expand), "the Expand box opens");
        scene.expand_now();
        scene.find = None;
        scene.start_ask_box();
        assert!(scene.find.as_ref().is_some_and(|f| f.mode == Mode::Ask), "the Ask box opens");
        scene.ask_now("Who first said this?");
        scene.find = None;
        assert!(scene.open_health(Instant::now()));
        scene.health_garden();
        let runs: Vec<String> = scene.dry.as_ref().unwrap().runs.iter().map(|(w, _)| w.clone()).collect();
        assert_eq!(runs, ["expand", "ask: Who first said this?", "garden"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ctrl+Shift+O and the switch's click go through the same handler, and
    /// the state is kept in the settings file and read back.
    #[test]
    fn the_key_and_the_switch_toggle_the_same_state_and_it_is_kept() {
        let (mut scene, dir) = test_scene("line-toggle", 2560.0, 1400.0);
        assert!(!scene.local(), "LINE to start");
        assert!(is_line_key(&Key::Character("O".into()), true, true, false));
        assert!(is_line_key(&Key::Character("o".into()), true, true, false));
        assert!(!is_line_key(&Key::Character("o".into()), true, false, false), "Ctrl+O isn't it");
        assert!(!is_line_key(&Key::Character("o".into()), false, true, false));
        // The switch's key cap fires the same chord.
        let chord = crate::scene::caps::chord("Ctrl+Shift+O").expect("a chord");
        assert!(chord.is(&Key::Character("O".into()), true, true, false));
        // The key.
        scene.toggle_line();
        assert!(scene.local());
        assert_eq!(said(&scene), GONE_LOCAL);
        let kept = crate::settings::read(&scene.settings_file, &scene.pulse_file);
        assert!(kept.local, "LOCAL kept");
        // The click: the switch's button runs the same handler.
        scene.press_line_switch();
        assert!(!scene.local());
        assert_eq!(said(&scene), GONE_LINE);
        assert!(!crate::settings::read(&scene.settings_file, &scene.pulse_file).local, "LINE kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Going LOCAL leaves a running agent alone: it finishes its run.
    #[test]
    fn a_running_agent_keeps_running_when_you_go_local() {
        let (mut scene, dir) = test_scene("line-running", 2560.0, 1400.0);
        scene.fake_card("agent-running").unwrap();
        let running = |scene: &Scene| scene.board.agents.cards.iter().filter(|c| c.state == State::Running).map(|c| c.id.clone()).collect::<Vec<_>>();
        let before = running(&scene);
        assert_eq!(before.len(), 1);
        scene.toggle_line();
        assert!(scene.local());
        assert_eq!(running(&scene), before, "still running");
        assert!(!dir.join("agents").join(&before[0]).join("stopped").exists(), "not stopped");
        assert_eq!(said(&scene), "LOCAL: nothing spends. Runs already going finish");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
