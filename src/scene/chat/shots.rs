//! The chat's shot fixtures (moved out of `chat.rs` in split 1d): `delve
//! shot --chat STATE` and the made-up sign-ins.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use delve::local::Found;

use super::{Dry, Picking, OPUS};
use crate::models::{Backend, Event, ModelId, ModelRegistry, SignIn};
use crate::plugin::LoadedPlugin;
use crate::scene::Scene;

impl Scene {
    /// `delve shot --chat STATE`: the chat open in a made-up state, with
    /// made-up sign-ins and made-up replies (nothing is called or written).
    pub fn shot_chat(&mut self, state: &str, now: Instant) -> Result<(), String> {
        // Each made-up reply "cost" what a short Sonnet answer does.
        self.dry = Some(Dry { usage: Some(crate::cost::Usage { input: 12, output: 310, cache_read: 21_400, cache_write: 6_900, cost: Some(0.0412) }), ..Dry::default() });
        self.shot_sign_ins();
        self.toggle_chat();
        let title = self.thought().title.clone();
        let child = self.neighbours.children.first().and_then(|n| self.graph.get(&n.id)).map(|t| (t.id.clone(), t.title.clone()));
        let say = |scene: &mut Scene, text: &str| {
            if let Some(pane) = scene.chat.as_mut() {
                pane.input.set_text(text);
            }
            scene.chat_send();
        };
        let reply = |text: String, model: &str| vec![Event::Step("delve show".into()), Event::Text(text), Event::Done { model: model.into() }];
        match state {
            "empty" => {}
            "picker" => self.open_picker(Picking::Chat),
            // Configured backends after the built-ins (made up: nothing
            // is read from the user's config, nothing is called).
            "picker-custom" => {
                self.sign_ins.registry = custom_registry(SHOT_KEY_ENV);
                self.open_picker(Picking::Chat);
            }
            "streaming" => {
                say(self, "What's disputed under this page?");
                self.chat_feed(vec![Event::Step(format!("delve show {}", self.focus)), Event::Text(format!("Under \"{title}\" two pages carry an agent's DISPUTED label, and neither has a second source yet.\n\nThe first one"))], now);
            }
            "reply" | "go" => {
                let (id, name) = child.ok_or("--chat reply needs a page with children (try --focus topic-faith)")?;
                say(self, &format!("Take me to {name}"));
                self.chat_feed(reply(format!("Going to \"{name}\". It sits under \"{title}\"; its label and sources are in the side panel.\n\nGO {id}"), "claude/claude-sonnet-5-5"), now);
            }
            "swap" => {
                say(self, "What's missing under this page?");
                // Markdown, as a model writes it: drawn like the notes.
                self.chat_feed(reply(format!("**[[{title}]]** is missing:\n\n- a page **against** it\n- a second source for two children\n\n## Next\nAn `Ask` on it would find both."), "claude/claude-sonnet-5-5"), now);
                self.pick_model(Picking::Chat, ModelId::new(Backend::Claude, OPUS));
                say(self, "Which source would settle it?");
                self.chat_feed(reply("A primary document: the minutes or the letters themselves, not a later summary.".into(), "claude/claude-opus-5-5"), now);
            }
            "refused" => {
                say(self, "Take me to the Vatican II claim");
                let far = self.graph.thoughts.values().filter(|t| t.id != self.focus && !self.on_die(&t.id)).map(|t| t.id.clone()).min().unwrap_or_default();
                self.chat_feed(reply(format!("I can't find a page for that here. Selecting the closest one I know.\n\nGO vatican-ii-claim\nSELECT {far}"), "claude/claude-sonnet-5-5"), now);
            }
            "error" => {
                say(self, "Hello?");
                // It stopped without a result: no figure.
                if let Some(dry) = self.dry.as_mut() {
                    dry.usage = None;
                }
                self.chat_feed(vec![Event::Error("no answer after 5 minutes; stopped".into())], now);
            }
            card if card.starts_with("card") => self.shot_run_card(card, now)?,
            other => return Err(format!("--chat takes empty, picker, picker-custom, streaming, reply, swap, refused, error or card, card-offer, card-started, card-wait, card-off, not '{other}'")),
        }
        Ok(())
    }

    /// `--chat card…`: the run card (step 10.1d) in each of its states,
    /// with a made-up question check (nothing reaches Ollama): `card` a
    /// live Expand the model proposed; `card-offer` that one ended by a
    /// second question, which Delve finds nothing on and offers an Ask
    /// for; `card-started` after Ctrl+Y (a dry run); `card-wait` with 3 of
    /// 3 running; `card-off` the check with Ollama off.
    fn shot_run_card(&mut self, state: &str, now: Instant) -> Result<(), String> {
        let home = self.graph.home_id();
        let far = self.graph.thoughts.values().filter(|t| t.id != self.focus && t.id != home && !t.list).map(|t| t.id.clone()).min().unwrap_or_default();
        let check: super::check::Checker = match state {
            "card-off" => Arc::new(|_: &str, _: &crate::graph::Graph| Err("Ollama isn't running at http://127.0.0.1:11434: start it with `ollama serve` or its service.".into())),
            _ => Arc::new(move |q: &str, _: &crate::graph::Graph| Ok(Some(Found { page: far.clone(), score: if q.contains("Zimmermann") { 0.53 } else { 0.71 }, heading: None, text: String::new() }))),
        };
        if let Some(pane) = self.chat.as_mut() {
            pane.checker = Some(check);
        }
        let exchange = |scene: &mut Scene, text: &str, reply: String| {
            if let Some(pane) = scene.chat.as_mut() {
                pane.input.set_text(text);
            }
            scene.chat_send();
            // The made-up check answers at once; take it before the reply.
            let until = Instant::now() + std::time::Duration::from_secs(5);
            while scene.chat_checking() && Instant::now() < until && !scene.chat_check_take() {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            scene.chat_feed(vec![Event::Step("delve show".into()), Event::Text(reply), Event::Done { model: "claude/claude-sonnet-5-5".into() }], now);
        };
        let focus = self.focus.clone();
        let proposal = format!("Around here the map has this page and what's linked to it, but no later test of the claim itself. An Expand on this page would propose them.\n\nEXPAND {focus}");
        match state {
            "card" | "card-started" | "card-wait" => {
                if state == "card-wait" {
                    let running = |id: &str| crate::agents::Card { id: id.into(), mode: crate::agents::RunMode::Free, model: Some(format!("claude/{OPUS}")), request: "x".into(), focus: focus.clone(), started: 100, ended: None, state: crate::agents::State::Running, doing: "Reading".into(), added: Vec::new(), touched: Vec::new(), summary: None, cost: None };
                    self.board.agents.cards = vec![running("1796951100"), running("1796951150"), running("1796951200")];
                }
                exchange(self, "Has anyone repeated this result?", proposal);
                if state == "card-started" {
                    self.chat_start_card();
                }
            }
            "card-offer" | "card-off" => {
                if state == "card-offer" {
                    exchange(self, "Has anyone repeated this result?", proposal);
                }
                exchange(self, "What do I have on the Zimmermann telegram?", "I don't see anything on it in the pages I can read. The Ask Delve offered would look for it.".into());
            }
            other => return Err(format!("--chat takes card, card-offer, card-started, card-wait or card-off, not '{other}'")),
        }
        Ok(())
    }

    /// Made-up sign-ins for shots: Claude ready, Codex not signed in,
    /// Gemini ready (closed anyway), Grok ready but not proved.
    pub fn shot_sign_ins(&mut self) {
        self.sign_ins.got = HashMap::from([
            (Backend::Claude, SignIn::Ready),
            (Backend::Codex, SignIn::NeedsSignIn(Backend::Codex.sign_in_hint().into())),
            (Backend::Gemini, SignIn::Ready),
            (Backend::Grok, SignIn::Ready),
        ]);
    }
}

/// The api key variable the shots' Astra names (never set: it shows
/// greyed with why).
const SHOT_KEY_ENV: &str = "DELVE_SHOT_ASTRA_KEY";

/// Made-up configured backends (shots and tests): Astra, a remote
/// OpenAI-compatible one (paid, needs the network, its key in `key_env`);
/// a local Ollama (free); an enabled plugin's `plug`, which also defines
/// `ollama` (the config's wins); and a disabled plugin's `off`.
pub(in crate::scene) fn custom_registry(key_env: &str) -> ModelRegistry {
    let home = std::path::Path::new("/");
    let config = crate::config::parse(&format!("[models.astra]\nkind = \"openai\"\nlabel = \"Astra\"\nendpoint = \"https://astra.example/v1\"\nmodel = \"gpt-6.3\"\napi_key_env = \"{key_env}\"\n\n[models.ollama]\nkind = \"ollama\"\nlabel = \"Local Ollama\"\nendpoint = \"http://127.0.0.1:11434\"\nmodel = \"qwen2.5\"\n"), home).unwrap_or_default();
    let plugin = |id: &str, enabled: bool, models: &str| {
        let manifest = crate::plugin::parse_manifest(&format!("id = \"{id}\"\nname = \"{id}\"\nenabled = true\n\n{models}"), home).ok()?;
        Some(LoadedPlugin { manifest, dir: home.join(id), manifest_path: home.join(id).join("plugin.toml"), enabled, schema_path: None })
    };
    let plugins: Vec<LoadedPlugin> = [
        plugin("pack-on", true, "[[models]]\nid = \"plug\"\nlabel = \"Plug\"\nkind = \"ollama\"\nendpoint = \"http://127.0.0.1:11435\"\nmodel = \"llama3\"\n\n[[models]]\nid = \"ollama\"\nlabel = \"Plugin Ollama\"\nkind = \"ollama\"\nmodel = \"mistral\"\n"),
        plugin("pack-off", false, "[[models]]\nid = \"off\"\nlabel = \"Off\"\nkind = \"ollama\"\nmodel = \"gemma2\"\n"),
    ]
    .into_iter()
    .flatten()
    .collect();
    ModelRegistry::from_config_and_plugins(&config, &plugins)
}
