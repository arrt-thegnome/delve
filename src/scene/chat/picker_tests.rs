//! The chat's model list with configured backends (`[models.<id>]` in
//! `config.toml`, `[[models]]` in enabled plugins): what it lists, names,
//! greys and picks, and that Expand, Ask and the gardener stay on the
//! built-ins.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::shots::custom_registry;
use super::{Picking, LOOK_PICK};
use crate::models::{Event, ModelId, ModelRegistry};
use crate::scene::caps::test_scene;
use crate::scene::line::{refusal, Spend};
use crate::scene::{Button, Scene};

fn gpu() -> Option<crate::gpu::Gpu> {
    crate::scene::tests::gpu()
}

/// A test's own api key variable, set to a stand-in (never a real key)
/// while it lives.
struct KeySet(&'static str);

impl KeySet {
    fn new(name: &'static str) -> KeySet {
        std::env::set_var(name, "stand-in-not-a-key");
        KeySet(name)
    }
}

impl Drop for KeySet {
    fn drop(&mut self) {
        std::env::remove_var(self.0);
    }
}

/// A test scene at `w` × `h` with `registry` and the chat open.
fn chat_with(name: &str, registry: ModelRegistry, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    assert!(registry.errors.is_empty(), "{:?}", registry.errors);
    let (mut scene, dir) = test_scene(name, w, h);
    scene.sign_ins.registry = registry;
    scene.toggle_chat();
    (scene, dir)
}

/// Backends from `[models.<id>]` text alone (no plugins).
fn from_config(text: &str) -> ModelRegistry {
    let config = crate::config::parse(text, std::path::Path::new("/")).unwrap();
    ModelRegistry::from_config_and_plugins(&config, &[])
}

fn astra() -> ModelId {
    ModelId::custom("astra", "gpt-6.3")
}

fn ollama() -> ModelId {
    ModelId::custom("ollama", "qwen2.5")
}

fn why(scene: &Scene, model: &ModelId) -> Option<String> {
    scene.offers(Picking::Chat).into_iter().find(|o| &o.model == model).unwrap_or_else(|| panic!("{} listed", model.name())).why
}

fn send(scene: &mut Scene, text: &str) -> bool {
    scene.chat.as_mut().unwrap().input.set_text(text);
    scene.chat_send()
}

fn answered(scene: &mut Scene, model: &ModelId) {
    scene.chat_feed(vec![Event::Text("Here.".into()), Event::Done { model: model.name() }], Instant::now());
}

fn pick_rect(scene: &Scene, row: usize) -> Option<crate::plex::Rect> {
    scene.buttons.iter().rev().find(|(_, b)| *b == Button::Pick(row)).map(|(r, _)| *r)
}

/// The chat's six built-in rows, as listed before configured backends.
const SIX: [&str; 6] = ["claude/claude-sonnet-5-5", "claude/claude-opus-5-5", "claude/claude-haiku-5-5", "codex/gpt-5.5", "gemini/default", "grok/default"];

fn names(scene: &Scene, picking: Picking) -> Vec<String> {
    scene.offers(picking).iter().map(|o| o.model.name()).collect()
}

/// With no configured backend (every other test and shot), the chat's
/// list is exactly today's six rows.
#[test]
fn with_no_configured_backend_the_chat_lists_todays_six() {
    let (mut scene, _dir) = test_scene("picker-none", 1440.0, 900.0);
    scene.toggle_chat();
    assert_eq!(names(&scene, Picking::Chat), SIX);
}

/// Expand, Ask and the gardener never take a configured backend's model.
#[test]
fn expand_ask_and_the_gardener_refuse_a_configured_model() {
    let (mut scene, _dir) = test_scene("picker-research", 1440.0, 900.0);
    let astra = ModelId::custom("astra", "gpt-6.3");
    for picking in [Picking::Expand, Picking::Ask, Picking::Garden] {
        let before = (names(&scene, picking), scene.picked(picking));
        assert!(!scene.pick_model(picking, astra.clone()), "{picking:?}");
        assert_eq!((names(&scene, picking), scene.picked(picking)), before, "{picking:?} unchanged");
    }
}

/// The six built-ins, then one row per configured backend in id order;
/// a disabled plugin's isn't there, and the config's `ollama` beats the
/// plugin's.
#[test]
fn the_chat_lists_each_configured_backend_after_the_built_ins() {
    let (scene, _dir) = chat_with("picker-offers", custom_registry("DELVE_TEST_PICKER_KEY_OFFERS"), 1440.0, 900.0);
    let mut want: Vec<String> = SIX.iter().map(|s| s.to_string()).collect();
    want.extend(["astra/gpt-6.3", "ollama/qwen2.5", "plug/llama3"].map(String::from));
    assert_eq!(names(&scene, Picking::Chat), want);
    assert_eq!(scene.backend_label(&ollama()), "Local Ollama", "the config's label");
    assert!(!names(&scene, Picking::Chat).iter().any(|n| n.starts_with("off/")), "a disabled plugin's backend isn't listed");
}

/// Each configured row names its label and short model, never "Custom";
/// PAID and FREE come from the registry's `paid`, in the list and on
/// the chip.
#[test]
fn a_configured_row_shows_its_label_and_its_cost() {
    let Some(gpu) = gpu() else { return };
    const KEY: &str = "DELVE_TEST_PICKER_KEY_DRAWN";
    let _key = KeySet::new(KEY);
    let (mut scene, _dir) = chat_with("picker-drawn", custom_registry(KEY), 1440.0, 900.0);
    scene.frame(&gpu, Instant::now());
    scene.open_picker(Picking::Chat);
    scene.frame(&gpu, Instant::now());
    for row in ["Astra · gpt-6.3", "Local Ollama · qwen2.5", "Plug · llama3"] {
        assert!(scene.drew(row), "{row}: {}", scene.drawn_text());
    }
    assert!(!scene.drew("Custom"), "{}", scene.drawn_text());
    // Each row's own tag, drawn right after its name (review, Dec 22 2026).
    let put: Vec<String> = scene.made.put.borrow().clone();
    for (row, tag) in [("Astra · gpt-6.3", "PAID"), ("Local Ollama · qwen2.5", "FREE"), ("Plug · llama3", "FREE")] {
        let at = put.iter().position(|s| s == row).unwrap_or_else(|| panic!("{row}: {put:?}"));
        assert_eq!(put.get(at + 1).map(String::as_str), Some(tag), "{row}'s tag: {put:?}");
    }
    assert!(scene.model_paid(&astra()) && !scene.model_paid(&ollama()));
    for (model, chip) in [(astra(), "GPT-6.3 · PAID"), (ollama(), "QWEN2.5 · FREE")] {
        scene.picker = None;
        assert!(scene.pick_model(Picking::Chat, model.clone()), "{}", model.name());
        scene.frame(&gpu, Instant::now());
        assert!(scene.drew(chip), "{chip}: {}", scene.drawn_text());
    }
}

/// Expand, Ask and the gardener list exactly what they do with no
/// registry, and refuse a configured model.
#[test]
fn the_research_pickers_stay_on_the_built_ins() {
    let (bare, _bare_dir) = test_scene("picker-research-bare", 1440.0, 900.0);
    let (mut scene, _dir) = chat_with("picker-research-reg", custom_registry("DELVE_TEST_PICKER_KEY_RESEARCH"), 1440.0, 900.0);
    for picking in [Picking::Expand, Picking::Ask, Picking::Garden] {
        assert_eq!(names(&scene, picking), names(&bare, picking), "{picking:?}");
        let before = scene.picked(picking);
        assert!(!scene.pick_model(picking, astra()), "{picking:?}");
        assert_eq!(scene.picked(picking), before, "{picking:?}");
    }
}

/// An HTTP backend with no default model is greyed and can't be picked; a
/// `cli` one with none is pickable as `<id>/default`.
#[test]
fn a_backend_without_a_default_model() {
    let registry = from_config("[models.bare]\nkind = \"openai\"\nendpoint = \"https://bare.example/v1\"\n\n[models.tool]\nkind = \"cli\"\nargv = [\"true\"]\n");
    let (mut scene, _dir) = chat_with("picker-no-model", registry, 1440.0, 900.0);
    let bare = ModelId::custom("bare", "default");
    let tool = ModelId::custom("tool", "default");
    assert_eq!(why(&scene, &bare).as_deref(), Some("no default model in its config"));
    assert!(!scene.pick_model(Picking::Chat, bare));
    assert_eq!(why(&scene, &tool), None);
    assert!(scene.pick_model(Picking::Chat, tool));
    assert_eq!(scene.picked(Picking::Chat).name(), "tool/default");
}

/// With its key's variable unset, Astra is greyed by the variable's name
/// (never a value), and pickable once it's set.
#[test]
fn a_missing_key_greys_the_backend_until_it_is_set() {
    const KEY: &str = "DELVE_TEST_PICKER_KEY_MISSING";
    std::env::remove_var(KEY);
    let (mut scene, _dir) = chat_with("picker-key", custom_registry(KEY), 1440.0, 900.0);
    assert_eq!(why(&scene, &astra()).as_deref(), Some("missing env var DELVE_TEST_PICKER_KEY_MISSING"));
    assert!(!scene.pick_model(Picking::Chat, astra()));
    let _key = KeySet::new(KEY);
    assert_eq!(why(&scene, &astra()), None);
    assert!(scene.pick_model(Picking::Chat, astra()));
}

/// Ctrl+M steps through every pickable row, the configured ones too, and
/// wraps back to Claude.
#[test]
fn ctrl_m_steps_through_the_configured_backends() {
    const KEY: &str = "DELVE_TEST_PICKER_KEY_CTRL_M";
    let _key = KeySet::new(KEY);
    let (mut scene, _dir) = chat_with("picker-ctrl-m", custom_registry(KEY), 1440.0, 900.0);
    let mut seen = Vec::new();
    for _ in 0..6 {
        scene.next_model(Picking::Chat);
        seen.push(scene.picked(Picking::Chat).name());
    }
    assert_eq!(seen, ["claude/claude-opus-5-5", "claude/claude-haiku-5-5", "astra/gpt-6.3", "ollama/qwen2.5", "plug/llama3", "claude/claude-sonnet-5-5"]);
}

/// A click on the chip, then on Astra's row, swaps the chat with the swap
/// line, and the next message is a call on Astra; Enter on Ollama's row
/// picks it the same way.
#[test]
fn a_click_or_enter_picks_a_configured_backend() {
    let Some(gpu) = gpu() else { return };
    const KEY: &str = "DELVE_TEST_PICKER_KEY_CLICK";
    let _key = KeySet::new(KEY);
    let (mut scene, _dir) = chat_with("picker-click", custom_registry(KEY), 1440.0, 900.0);
    let now = Instant::now();
    scene.frame(&gpu, now);
    let (cx, cy) = scene.chat_chip.expect("the chat's chip").mid();
    scene.click(cx, cy, now);
    assert!(scene.picker.is_some(), "the chip opens the list");
    scene.frame(&gpu, now);
    let row = scene.offers(Picking::Chat).iter().position(|o| o.model == astra()).unwrap();
    let (rx, ry) = pick_rect(&scene, row).expect("Astra's row is drawn").mid();
    scene.click(rx, ry, now);
    assert_eq!(scene.picked(Picking::Chat), astra());
    assert_eq!(scene.chat.as_ref().unwrap().chat.turns.last().unwrap().text, "Now talking to astra/gpt-6.3");
    assert!(send(&mut scene, "What's here?"));
    assert_eq!(scene.dry.as_ref().unwrap().calls.last().map(|(_, m)| m.clone()), Some(astra()));
    answered(&mut scene, &astra());
    scene.open_picker(Picking::Chat);
    let row = scene.offers(Picking::Chat).iter().position(|o| o.model == ollama()).unwrap();
    while scene.picker.as_ref().unwrap().chosen < row {
        scene.picker_step(true);
    }
    scene.picker_key(&Key::Named(NamedKey::Enter), false);
    assert!(scene.picker.is_none());
    assert_eq!(scene.picked(Picking::Chat), ollama());
}

/// `DELVE_LOCAL` (passed in, not the process's): Astra, which needs the
/// network, is greyed and Ctrl+M skips it; Ollama stays pickable.
#[test]
fn delve_local_greys_a_network_backend() {
    const KEY: &str = "DELVE_TEST_PICKER_KEY_LOCAL_ENV";
    let _key = KeySet::new(KEY);
    let (mut scene, _dir) = chat_with("picker-delve-local", custom_registry(KEY), 1440.0, 900.0);
    assert_eq!((why(&scene, &astra()), why(&scene, &ollama())), (None, None), "without it, both");
    scene.sign_ins.local_mode = true;
    assert_eq!(why(&scene, &astra()).as_deref(), Some("blocked by DELVE_LOCAL"));
    assert_eq!(why(&scene, &ollama()), None);
    assert!(scene.pick_model(Picking::Chat, ModelId::new(crate::models::Backend::Claude, super::HAIKU)));
    scene.next_model(Picking::Chat);
    assert_eq!(scene.picked(Picking::Chat), ollama(), "Ctrl+M skips Astra");
}

/// The LOCAL switch greys nothing new, but Enter on a paid backend says
/// LOCAL's refusal and keeps nothing; a free one sends, and so does a
/// remote one with `paid = false` (LOCAL stops spending, not the network).
#[test]
fn local_refuses_a_paid_backend_and_sends_a_free_one() {
    const KEY: &str = "DELVE_TEST_PICKER_KEY_LOCAL";
    let _key = KeySet::new(KEY);
    let (mut scene, _dir) = chat_with("picker-local", custom_registry(KEY), 1440.0, 900.0);
    scene.settings.local = true;
    assert_eq!(why(&scene, &astra()), None, "LOCAL greys nothing new");
    assert!(scene.pick_model(Picking::Chat, astra()));
    assert!(send(&mut scene, "What's here?"));
    assert_eq!(scene.said.as_ref().map(|s| s.text.clone()), Some(refusal(Spend::Chat)));
    assert!(scene.dry.as_ref().unwrap().calls.is_empty(), "nothing kept");
    assert!(scene.pick_model(Picking::Chat, ollama()));
    assert!(send(&mut scene, "What's here?"));
    assert_eq!(scene.dry.as_ref().unwrap().calls.last().map(|(_, m)| m.clone()), Some(ollama()));

    let registry = from_config("[models.selfhost]\nkind = \"openai\"\nendpoint = \"https://selfhost.example/v1\"\nmodel = \"m1\"\npaid = false\n");
    let (mut scene, _dir) = chat_with("picker-local-unpaid", registry, 1440.0, 900.0);
    scene.settings.local = true;
    let selfhost = ModelId::custom("selfhost", "m1");
    assert!(scene.pick_model(Picking::Chat, selfhost.clone()));
    assert!(send(&mut scene, "What's here?"));
    assert_eq!(scene.dry.as_ref().unwrap().calls.last().map(|(_, m)| m.clone()), Some(selfhost));
}

/// Fourteen configured backends at 560 × 480: the open list stays in the
/// window, and after ↓ to the last row it's drawn, inside, and picks.
#[test]
fn a_long_list_scrolls_inside_a_small_window() {
    let Some(gpu) = gpu() else { return };
    let text: String = (1..=14).map(|i| format!("[models.b{i:02}]\nkind = \"ollama\"\nlabel = \"Box {i}\"\nmodel = \"m{i}\"\n\n")).collect();
    let (mut scene, _dir) = chat_with("picker-room", from_config(&text), 560.0, 480.0);
    let now = Instant::now();
    scene.frame(&gpu, now);
    scene.open_picker(Picking::Chat);
    let count = scene.offers(Picking::Chat).len();
    assert_eq!(count, 20);
    let (ceiling, floor) = (scene.layout.top.bottom(), scene.layout.panel.y);
    let inside = |r: crate::plex::Rect| r.x >= 0.0 && r.y >= ceiling && r.right() <= 560.0 && r.bottom() <= floor;
    for _ in 0..count {
        scene.frame(&gpu, now);
        let rows: Vec<_> = scene.buttons.iter().filter(|(_, b)| matches!(b, Button::Pick(_))).map(|(r, _)| *r).collect();
        assert!(!rows.is_empty() && rows.iter().all(|r| inside(*r)), "{rows:?}");
        let chosen = scene.picker.as_ref().unwrap().chosen;
        assert!(pick_rect(&scene, chosen).is_some_and(inside), "row {chosen} drawn inside");
        scene.picker_step(true);
    }
    scene.frame(&gpu, now);
    assert_eq!(scene.picker.as_ref().unwrap().chosen, count - 1);
    assert!(pick_rect(&scene, count - 1).is_some_and(inside), "the last row");
    scene.picker_choose(None);
    assert_eq!(scene.picked(Picking::Chat).name(), "b14/m14");
}

/// A 70-character label and model stay inside their row, cut with "…".
#[test]
fn a_long_name_is_cut_inside_its_row() {
    let Some(gpu) = gpu() else { return };
    let label = "A configured backend whose label goes on well past the room it has her";
    let model = "a-model-name-that-also-runs-on-and-on-for-seventy-characters-in-all-xx";
    assert_eq!((label.chars().count(), model.chars().count()), (70, 70));
    let registry = from_config(&format!("[models.long]\nkind = \"ollama\"\nlabel = \"{label}\"\nmodel = \"{model}\"\n"));
    let (mut scene, _dir) = chat_with("picker-long", registry, 560.0, 480.0);
    let now = Instant::now();
    scene.frame(&gpu, now);
    scene.open_picker(Picking::Chat);
    for _ in 0..6 {
        scene.picker_step(true);
    }
    scene.frame(&gpu, now);
    let row = pick_rect(&scene, 6).expect("its row");
    let drawn: Vec<String> = scene.made.put.borrow().iter().filter(|s| s.starts_with("A configured")).cloned().collect();
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert!(drawn[0].ends_with('…'), "{drawn:?}");
    let w = scene.measure_logical(&drawn[0], LOOK_PICK);
    assert!(row.x + 12.0 + w <= row.right(), "{w} in {row:?}");
}

/// Tests and shots never read the user's config: `Scene::new` and
/// `test_scene` leave the registry empty (only the window's `set_up`
/// loads it).
#[test]
fn a_test_scene_reads_no_configured_backend() {
    let (scene, dir) = test_scene("picker-empty", 1440.0, 900.0);
    assert_eq!(scene.sign_ins.registry, ModelRegistry::default());
    assert!(!scene.sign_ins.local_mode);
    let fresh = Scene::new(dir.to_path_buf());
    assert_eq!(fresh.sign_ins.registry, ModelRegistry::default());
}

/// A configured backend that didn't load (no endpoint, an unknown kind,
/// a built-in's id) isn't dropped in silence: the chat's open list says how
/// many didn't, and where to see why. Expand's list, and a chat with none
/// broken, say nothing of it (review, Dec 22 2026).
#[test]
fn a_backend_that_did_not_load_is_counted_in_the_list() {
    let Some(gpu) = gpu() else { return };
    // (A broken `[models.<id>]` in config.toml fails the whole config's
    // parse; the registry's errors are a plugin's `[[models]]`, as
    // `from_config_and_plugins` writes them.)
    let with_errors = |n: usize| {
        let mut reg = from_config("[models.fine]\nkind = \"ollama\"\nmodel = \"qwen2.5\"\n");
        reg.errors = (0..n).map(|i| format!("plugin 'p{i}': model backend 'b{i}' (openai) requires 'endpoint'")).collect();
        reg
    };
    let broken = with_errors(2);
    let (mut scene, _dir) = test_scene("picker-broken", 560.0, 480.0);
    scene.sign_ins.registry = broken;
    scene.toggle_chat();
    let now = Instant::now();
    scene.frame(&gpu, now);
    scene.open_picker(Picking::Chat);
    scene.frame(&gpu, now);
    let line = "2 configured backends didn't load · delve models says why";
    assert!(scene.drew(line), "{}", scene.drawn_text());
    // Scroll to the final backend and check the whole menu, including the footer.
    let last = names(&scene, Picking::Chat).len() - 1;
    for _ in 0..last { scene.picker_step(true); }
    scene.frame(&gpu, now);
    let row = pick_rect(&scene, last).expect("the last row");
    assert!(row.y >= scene.layout.top.bottom() && row.bottom() <= scene.layout.panel.y, "{row:?}");
    let quads = scene.picker_quads(&gpu);
    let menu = quads.iter().find(|q| q.rect[2] > 500.0 && q.tint[3] == 1.0).expect("menu background");
    let [_, y, _, h] = menu.rect;
    assert!(y >= scene.layout.top.bottom() && y + h <= scene.layout.panel.y, "{:?}", menu.rect);
    // One reads "backend", not "backends".
    scene.sign_ins.registry = with_errors(1);
    scene.frame(&gpu, now);
    assert!(scene.drew("1 configured backend didn't load · delve models says why"), "{}", scene.drawn_text());
    // Expand's list doesn't list configured backends, so it says nothing.
    scene.picker = None;
    scene.open_picker(Picking::Expand);
    scene.frame(&gpu, now);
    assert!(!scene.drew("didn't load"), "{}", scene.drawn_text());
    // None broken: nothing said.
    let (mut fine, _fine_dir) = chat_with("picker-none-broken", from_config("[models.fine]\nkind = \"ollama\"\nmodel = \"qwen2.5\"\n"), 560.0, 480.0);
    fine.frame(&gpu, now);
    fine.open_picker(Picking::Chat);
    fine.frame(&gpu, now);
    assert!(!fine.drew("didn't load"), "{}", fine.drawn_text());
}

/// An HTTP backend whose config says `model = "default"` asked for its
/// server's default, as `delve chat --model <id>` takes it: it can be
/// picked. Only one with no model at all is greyed (review, Dec 22 2026).
#[test]
fn a_backend_set_to_its_servers_default_can_be_picked() {
    let registry = from_config("[models.said]\nkind = \"openai\"\nendpoint = \"https://said.example/v1\"\nmodel = \"default\"\n\n[models.bare]\nkind = \"openai\"\nendpoint = \"https://bare.example/v1\"\n");
    let (scene, _dir) = chat_with("picker-said-default", registry, 1440.0, 900.0);
    let offers = scene.offers(Picking::Chat);
    let why = |name: &str| offers.iter().find(|o| o.model.name() == name).unwrap_or_else(|| panic!("{name}: {offers:?}")).why.clone();
    assert_eq!(why("said/default"), None);
    assert_eq!(why("bare/default").as_deref(), Some("no default model in its config"));
}

/// A configured model's long name is cut in the chat's chip, which keeps
/// its PAID or FREE tag and its ▼ and stays inside the pane, at the
/// smallest window and in the box's chip too (review, Dec 22 2026).
#[test]
fn a_long_model_name_is_cut_in_the_chip() {
    let Some(gpu) = gpu() else { return };
    let model = "a-model-name-that-also-runs-on-and-on-for-seventy-characters-in-all-xx";
    let registry = from_config(&format!("[models.long]\nkind = \"ollama\"\nlabel = \"Long\"\nmodel = \"{model}\"\n"));
    let (mut scene, _dir) = chat_with("chip-long", registry, 560.0, 480.0);
    let now = Instant::now();
    assert!(scene.pick_model(Picking::Chat, ModelId::custom("long", model)));
    scene.frame(&gpu, now);
    let chip = scene.chat_chip.expect("the chat's chip");
    assert!(chip.right() <= 560.0 - 12.0, "{chip:?}");
    let drawn: Vec<String> = scene.made.put.borrow().iter().filter(|s| s.starts_with("A-MODEL")).cloned().collect();
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert!(drawn[0].contains('…') && drawn[0].ends_with("FREE  ▼"), "{drawn:?}");
}

/// A free configured backend's reply costs nothing: with Cost on, the chat
/// head says neither "cost unknown" nor "not priced" beside its FREE chip,
/// alone or after a priced Sonnet reply. A paid one that gave no figure
/// stays not priced (review, Dec 22 2026).
#[test]
fn a_free_backends_reply_costs_nothing() {
    use crate::cost::Usage;
    let gpu = gpu();
    const KEY: &str = "DELVE_TEST_PICKER_KEY_COST";
    let _key = KeySet::new(KEY);
    let (mut scene, _dir) = chat_with("picker-cost", custom_registry(KEY), 1440.0, 900.0);
    scene.settings.cost = true;
    assert!(scene.pick_model(Picking::Chat, ollama()));
    scene.chat_spent(&ollama().name(), Usage { input: 40, output: 9, ..Usage::default() }, false);
    let total = scene.chat_cost().unwrap();
    assert_eq!((total.unpriced, total.words(), total.not_priced()), (0, "≈ $0.00".to_string(), String::new()));
    if let Some(gpu) = &gpu {
        scene.frame(gpu, Instant::now());
        let head = scene.drawn_text().to_uppercase();
        assert!(!head.contains("COST UNKNOWN") && !head.contains("NOT PRICED"), "{head}");
    }
    scene.chat_spent("claude/claude-sonnet-5-5", Usage { cost: Some(0.03), ..Usage::default() }, false);
    let total = scene.chat_cost().unwrap();
    assert_eq!((total.unpriced, total.words(), total.not_priced()), (0, "≈ $0.03".to_string(), String::new()));
    if let Some(gpu) = &gpu {
        scene.frame(gpu, Instant::now());
        let head = scene.drawn_text().to_uppercase();
        assert!(!head.contains("COST UNKNOWN") && !head.contains("NOT PRICED"), "{head}");
    }
    scene.chat_spent(&astra().name(), Usage { input: 40, ..Usage::default() }, false);
    assert_eq!(scene.chat_cost().unwrap().unpriced, 1, "a paid backend with no figure stays not priced");
}
