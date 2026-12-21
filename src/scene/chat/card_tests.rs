//! The run card's tests (step 10.1d): a reply's EXPAND or ASK line as a
//! card in the chat, Ctrl+Y, and Delve's question check before the model.

use std::time::Instant;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::card::{self, By, CardState, Ended};
use super::check::{self, Checker};
use super::*;
use crate::agents::{Card, RunMode, State};
use crate::models::Who;
use delve::local::{self, fake::Fake, Found, Loaded};

/// Library › Topic › Claim (with a child), and one far away. Nothing
/// here is ever called.
fn library(name: &str) -> delve::testdir::TestDir {
    let dir = delve::testdir::TestDir::new(&format!("card-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    let pages = [
        ("topic", "---\ntitle: Topic\nparents:\n  - library\n---\nkw-topic words.\n"),
        ("claim", "---\ntitle: The claim\nkind: claim\nlabel: DOCUMENTED\nparents:\n  - topic\nchildren:\n  - evidence\n---\nkw-claim words.\n"),
        ("evidence", "---\ntitle: Evidence\nkind: claim\n---\nkw-evidence words.\n"),
        ("far", "---\ntitle: Far away\n---\nkw-far words.\n"),
    ];
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    std::fs::write(dir.join("pages/long.md"), format!("---\ntitle: {}\n---\nkw-far long words.\n", long_title())).unwrap();
    dir
}

/// A page title longer than any real one.
fn long_title() -> String {
    "People's reasons for their own choices come from theories they hold about themselves ".repeat(6).trim().to_string()
}

/// The fake embedder's vectors: the pages lie in the first two
/// dimensions, so a question's third one sets its best score.
const TABLE: &[(&str, [f32; 3])] = &[
    ("kw-topic", [1.0, 0.0, 0.0]),
    ("kw-claim", [0.6, 0.8, 0.0]),
    ("kw-evidence", [0.0, 1.0, 0.0]),
    ("kw-far", [0.8, 0.6, 0.0]),
    // Best 0.54 (Topic), just under the threshold; and 0.55, at it.
    ("Zimmermann", [0.54, 0.0, 0.841_665]),
    // (0.835, not 0.835165: in f32 that one lands a hair under 0.55.)
    ("Bernays", [0.55, 0.0, 0.835]),
];

/// The library's meaning index, built with the fake into a state folder.
fn index_of(dir: &std::path::Path) -> (local::Index, delve::testdir::TestDir) {
    let state = delve::testdir::TestDir::new("card-state");
    delve::state::set_home(Some(state.to_path_buf()));
    let (index, _) = local::update(dir, &crate::graph::load(dir), &Fake::new("bge-m3", TABLE), false, &mut |_, _| {}).unwrap();
    delve::state::set_home(None);
    (index, state)
}

/// Waits for the question check to answer (it runs off this thread).
fn wait_check(scene: &mut Scene) {
    let until = Instant::now() + std::time::Duration::from_secs(10);
    while scene.chat_checking() && Instant::now() < until {
        if !scene.chat_check_take() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    assert!(!scene.chat_checking(), "the check answered");
}

/// Delve's check lines in the chat.
fn check_lines(scene: &Scene) -> Vec<String> {
    scene.chat.as_ref().unwrap().chat.turns.iter().filter_map(|t| t.text.strip_prefix(check::HEAD).map(|l| l.trim().to_string())).collect()
}

/// A scene on `library(name)` that keeps runs instead of starting them,
/// the chat open on the claim.
fn scene(name: &str) -> (Scene, delve::testdir::TestDir) {
    scene_with(name, None)
}

/// The same, with a question check.
fn scene_with(name: &str, check: Option<Checker>) -> (Scene, delve::testdir::TestDir) {
    let dir = library(name);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = Some(Dry { check, ..Dry::default() });
    scene.lens_file = dir.join("state/lens");
    scene.motion = false;
    scene.board.cost = crate::cost::Board::new(None, dir.join("agents"), 0);
    scene.go("claim", Instant::now(), true);
    scene.toggle_chat();
    (scene, dir)
}

fn send(scene: &mut Scene, text: &str) {
    scene.chat.as_mut().unwrap().input.set_text(text);
    assert!(scene.chat_send());
}

/// `text` sent, and the model's `reply` to it.
fn exchange(scene: &mut Scene, text: &str, reply: &str) {
    send(scene, text);
    scene.chat_feed(vec![Event::Text(reply.into()), Event::Done { model: "claude/claude-sonnet-5-5".into() }], Instant::now());
}

/// Ctrl+Y through the chat's keys, as the window sends it.
fn ctrl_y(scene: &mut Scene) {
    let key = winit::keyboard::Key::Character("y".into());
    let no_paste = || None;
    let press = crate::scene::side_pane::PanePress { key: &key, text: None, ctrl: true, shift: false, alt: false, now: Instant::now(), paste: &no_paste, add: crate::app::add_text };
    assert!(scene.chat_typing_key(&press).is_some(), "the chat takes Ctrl+Y");
}

fn runs(scene: &Scene) -> Vec<(String, String)> {
    scene.dry.as_ref().unwrap().runs.iter().map(|(what, m)| (what.clone(), m.name())).collect()
}

fn said(scene: &Scene) -> String {
    scene.said.as_ref().map(|s| s.text.clone()).unwrap_or_default()
}

const OPUS_RUN: &str = "claude/claude-opus-5-5";

/// Case 4: Ctrl+Y on the live card starts it once, on the card's page
/// and the box's model; a second Ctrl+Y does nothing more.
#[test]
fn ctrl_y_starts_the_live_card_once() {
    let (mut scene, _dir) = scene("start");
    exchange(&mut scene, "What tests it?", "Nothing on the map tests it.\nEXPAND evidence");
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene), [("expand".to_string(), OPUS_RUN.to_string())]);
    assert!(said(&scene).contains("Expand started on \"Evidence\""), "on the card's page, not the centre's: {}", said(&scene));
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene).len(), 1, "started once");
    // An Ask on another page: its question, under that page.
    exchange(&mut scene, "Who paid?", "An Ask would look.\nASK topic \"Who paid for it?\"");
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene)[1], ("ask: Who paid for it?".to_string(), OPUS_RUN.to_string()));
    assert!(said(&scene).contains("under \"Topic\""), "{}", said(&scene));
    assert_eq!(scene.focus, "claim", "starting moves nothing");
    assert_eq!(scene.dry.as_ref().unwrap().pages, ["evidence", "topic"], "each on its card's page");
    let states: Vec<CardState> = scene.chat.as_ref().unwrap().cards.list.iter().map(|c| c.state.clone()).collect();
    assert_eq!(states, [CardState::Started(String::new()), CardState::Started(String::new())], "a started card stays started when a message follows");
    let lines = scene.chat.as_ref().unwrap().cards.list[0].lines(0);
    assert_eq!((lines.head.as_str(), lines.side.as_str()), ("EXPAND · STARTED", "on the board"));
}

/// Case 5: a live card scrolled out of view: the first Ctrl+Y scrolls it
/// back and starts nothing; the next starts it.
#[test]
fn ctrl_y_scrolls_an_unseen_card_back_first() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let (mut scene, _dir) = scene("scroll");
    scene.resize(1440.0, 700.0, 1.0);
    let long = "A long reply that fills the chat. ".repeat(60);
    exchange(&mut scene, "What tests it?", &format!("{long}\nEXPAND evidence"));
    let _ = scene.frame(&gpu, Instant::now());
    scene.chat_scroll(-100_000.0);
    let _ = scene.frame(&gpu, Instant::now());
    let up = scene.chat.as_ref().unwrap().scroll;
    assert!(up > 0.0, "scrolled up to the start");
    ctrl_y(&mut scene);
    assert!(runs(&scene).is_empty(), "the first Ctrl+Y starts nothing");
    assert!(scene.chat.as_ref().unwrap().scroll < up, "it scrolled the card back");
    let _ = scene.frame(&gpu, Instant::now());
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene).len(), 1, "the next one starts it");
}

/// Case 6: a new message ends the live card; Ctrl+Y then starts nothing.
#[test]
fn a_new_message_ends_the_live_card() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let (mut scene, _dir) = scene("ended");
    scene.resize(1440.0, 900.0, 1.0);
    exchange(&mut scene, "What tests it?", "Nothing yet.\nEXPAND evidence");
    exchange(&mut scene, "Thanks", "You're welcome.");
    ctrl_y(&mut scene);
    assert!(runs(&scene).is_empty());
    let _ = scene.frame(&gpu, Instant::now());
    assert!(scene.drew("EXPAND · NOT STARTED") && scene.drew("you sent another message"), "{}", scene.drawn_text());
}

/// Case 7: two cards in the chat: only the newest is live.
#[test]
fn only_the_newest_card_is_live() {
    let (mut scene, _dir) = scene("newest");
    exchange(&mut scene, "What tests it?", "EXPAND evidence");
    exchange(&mut scene, "Who paid?", "ASK topic \"Who paid for it?\"");
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene), [("ask: Who paid for it?".to_string(), OPUS_RUN.to_string())]);
    let states: Vec<CardState> = scene.chat.as_ref().unwrap().cards.list.iter().map(|c| c.state.clone()).collect();
    assert_eq!(states, [CardState::NotStarted(Ended::Sent), CardState::Started(String::new())]);
    // Two in one exchange (Delve's offer, then the reply's): the reply's
    // is the live one.
    let mut cards = card::Cards::default();
    let model = ModelId::new(crate::models::Backend::Claude, OPUS);
    cards.add(card::RunCard::new(None, "claim".into(), "The claim".into(), By::Model(model.clone()), model.clone(), String::new(), 4));
    cards.add(card::RunCard::new(Some("Who?".into()), "library".into(), "Library".into(), By::Delve, model, String::new(), 2));
    let states: Vec<(usize, CardState)> = cards.list.iter().map(|c| (c.after, c.state.clone())).collect();
    assert_eq!(states, [(2, CardState::NotStarted(Ended::Newer)), (4, CardState::Live)], "in transcript order, the later one live");
}

/// Case 8: 3 of 3 running: Ctrl+Y refuses in words and starts nothing;
/// the card stays live.
#[test]
fn no_core_free_refuses_in_words() {
    let (mut scene, _dir) = scene("cores");
    let running = |id: &str| Card { id: id.into(), mode: RunMode::Free, model: Some(OPUS_RUN.into()), request: "x".into(), focus: "claim".into(), started: 100, ended: None, state: State::Running, doing: "Reading".into(), added: Vec::new(), touched: Vec::new(), summary: None, cost: None };
    scene.board.agents.cards = vec![running("1"), running("2"), running("3")];
    exchange(&mut scene, "What tests it?", "EXPAND evidence");
    ctrl_y(&mut scene);
    assert!(runs(&scene).is_empty());
    assert_eq!(said(&scene), "3 of 3 running: wait for one to end.");
    let lines = scene.chat.as_ref().unwrap().cards.list[0].lines(3);
    assert_eq!((lines.head.as_str(), lines.side.as_str(), lines.go), ("EXPAND · NO CORE FREE", "3 OF 3 RUNNING", Some(card::Go::NoCore)));
    scene.board.agents.cards.clear();
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene).len(), 1, "still live once a core is free");
}

/// Case 9: LOCAL with a paid run model: Ctrl+Y gives the Expand box's
/// LOCAL refusal and starts nothing.
#[test]
fn local_refuses_as_the_box_does() {
    let (mut scene, _dir) = scene("local");
    exchange(&mut scene, "What tests it?", "EXPAND evidence");
    scene.settings.local = true;
    ctrl_y(&mut scene);
    assert!(runs(&scene).is_empty());
    assert_eq!(said(&scene), crate::scene::line::refusal(crate::scene::line::Spend::Expand));
    assert_eq!(scene.chat.as_ref().unwrap().cards.list[0].state, CardState::Live, "still live");
}

/// Case 10: the likely cost is the median of past runs of that kind on
/// that model, read from the ledger when the card is made; under 3, none.
#[test]
fn the_likely_cost_is_the_median_of_past_runs() {
    let (mut scene, dir) = scene("cost");
    let ledger = dir.join("state/cost.jsonl");
    let line = |what: &str, model: &str, cost: f64, n: usize| crate::cost::Line::delve(1_000 + n as u64, what, model, Some(&format!("run-{what}-{n}")), crate::cost::Usage { cost: Some(cost), ..Default::default() });
    // 12 Expand runs on Opus, median 0.62; runs on Sonnet and an Ask
    // don't count.
    for (n, cost) in [0.52, 0.55, 0.58, 0.60, 0.61, 0.62, 0.62, 0.64, 0.66, 0.69, 0.70, 0.75].into_iter().enumerate() {
        crate::cost::append(&ledger, &line("expand", OPUS_RUN, cost, n)).unwrap();
    }
    for n in 0..5 {
        crate::cost::append(&ledger, &line("expand", "claude/claude-sonnet-5-5", 9.0, n)).unwrap();
    }
    crate::cost::append(&ledger, &line("ask", OPUS_RUN, 0.60, 0)).unwrap();
    crate::cost::append(&ledger, &line("ask", OPUS_RUN, 0.61, 1)).unwrap();
    scene.board.cost = crate::cost::Board::new(Some(ledger.clone()), dir.join("agents"), 0);
    exchange(&mut scene, "What tests it?", "EXPAND evidence");
    assert_eq!(scene.chat.as_ref().unwrap().cards.list[0].cost, "likely about $0.62, median of 12 Expand runs");
    exchange(&mut scene, "Who paid?", "ASK topic \"Who paid?\"");
    assert_eq!(scene.chat.as_ref().unwrap().cards.list[1].cost, "no cost history for this model yet", "2 Ask runs aren't enough");
    // Read once, when the card was made: a later run doesn't change it.
    crate::cost::append(&ledger, &line("expand", OPUS_RUN, 5.0, 99)).unwrap();
    assert_eq!(scene.chat.as_ref().unwrap().cards.list[0].cost, "likely about $0.62, median of 12 Expand runs");
    let sonnet = ModelId::new(crate::models::Backend::Claude, "claude-sonnet-5-5");
    assert_eq!(card::likely(&crate::cost::read(&ledger), false, &sonnet), "likely about $9.00, median of 5 Expand runs");
}

/// Case 11: the question check, with the fake embedder: just under 0.55
/// says the library has nothing and offers an Ask under the root; at
/// 0.55, nothing; Ollama off or no index, it says it couldn't check and
/// offers nothing. The model's reply comes every time.
#[test]
fn the_question_check_says_nothing_found_and_offers_an_ask() {
    let dir = library("check-index");
    let (index, _state) = index_of(&dir);
    let found = index.clone();
    let fake: Checker = Arc::new(move |q: &str, g: &crate::graph::Graph| check::check_with(Loaded::Found(found.clone()), &Fake::new("bge-m3", TABLE), g, q));
    let (mut scene, _dir) = scene_with("check", Some(fake));
    let asked = "What do I have on the Zimmermann telegram?";
    send(&mut scene, asked);
    wait_check(&mut scene);
    assert_eq!(check_lines(&scene), ["The library has nothing on this (closest: Topic (topic), 0.54)."]);
    let cards = &scene.chat.as_ref().unwrap().cards.list;
    assert_eq!(cards.len(), 1);
    assert_eq!((cards[0].page.as_str(), cards[0].question.as_deref(), &cards[0].by, &cards[0].state), ("library", Some(asked), &By::Delve, &CardState::Live));
    let lines = cards[0].lines(0);
    assert_eq!((lines.head.as_str(), lines.side.as_str()), ("ASK · OFFERED BY DELVE", "nothing found, under 0.55"));
    assert!(matches!(&lines.lines[1], card::Line::Under(u) if u.starts_with("A QUESTION, ANSWERED UNDER Library (its root)")), "{lines:?}");
    // The model's reply comes after Delve's line, its words its own.
    scene.chat_feed(vec![Event::Text("Nothing on it in the pages I can read.".into()), Event::Done { model: String::new() }], Instant::now());
    let who: Vec<&Who> = scene.chat.as_ref().unwrap().chat.turns.iter().map(|t| &t.who).collect();
    assert!(matches!(who.as_slice(), [Who::User, Who::Note, Who::Model(_)]), "{who:?}");
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene), [(format!("ask: {asked}"), OPUS_RUN.to_string())]);
    assert_eq!(scene.dry.as_ref().unwrap().pages, ["library"]);

    // At 0.55: no line, no card.
    send(&mut scene, "What did Bernays sell?");
    wait_check(&mut scene);
    assert_eq!(check_lines(&scene).len(), 1, "no new line");
    assert_eq!(scene.chat.as_ref().unwrap().cards.list.len(), 1, "no new card");
    assert_eq!(scene.dry.as_ref().unwrap().calls.len(), 2, "the model was asked both times");

    // Ollama off, and no index: why, in today's words; no card.
    let down: Checker = Arc::new(move |q: &str, g: &crate::graph::Graph| check::check_with(Loaded::Found(index.clone()), &local::Ollama::new("http://127.0.0.1:1", "bge-m3")?, g, q));
    let missing: Checker = Arc::new(|q: &str, g: &crate::graph::Graph| check::check_with(Loaded::Missing, &Fake::new("bge-m3", TABLE), g, q));
    for (name, checker, words) in [("down", down, "Couldn't check the library: Ollama isn't running at http://127.0.0.1:1"), ("missing", missing, "Couldn't check the library: No meaning index for this library yet: run `delve index`.")] {
        let (mut scene, _dir) = scene_with(&format!("check-{name}"), Some(checker));
        send(&mut scene, asked);
        wait_check(&mut scene);
        let lines = check_lines(&scene);
        assert!(lines.len() == 1 && lines[0].starts_with(words), "{name}: {lines:?}");
        assert!(scene.chat.as_ref().unwrap().cards.list.is_empty(), "{name}: no Ask offered");
        assert_eq!(scene.dry.as_ref().unwrap().calls.len(), 1, "{name}: the model still answers");
    }
}

/// Case 12: only a message that reads as a question is checked.
#[test]
fn only_a_question_is_checked() {
    for (text, checked) in [("Has anyone repeated it?", true), ("what about Lippmann", true), ("Why", true), ("What's under it", true), ("thanks", false), ("go to its parent", false), ("Tell me more.", false), ("Isn't it odd", false)] {
        assert_eq!(check::reads_as_question(text), checked, "{text}");
    }
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let checker: Checker = Arc::new(move |_: &str, _: &crate::graph::Graph| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(None)
    });
    let (mut scene, _dir) = scene_with("which", Some(checker));
    for text in ["thanks", "go to its parent", "Tell me more."] {
        send(&mut scene, text);
        assert!(!scene.chat_checking(), "{text}: not checked");
        scene.chat_feed(vec![Event::Text("Sure.".into()), Event::Done { model: String::new() }], Instant::now());
    }
    assert_eq!((calls.load(Ordering::SeqCst), check_lines(&scene).len()), (0, 0), "no embed call, no line");
    for text in ["Has anyone repeated it?", "what about Lippmann"] {
        send(&mut scene, text);
        wait_check(&mut scene);
        scene.chat_feed(vec![Event::Text("Sure.".into()), Event::Done { model: String::new() }], Instant::now());
    }
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

/// Case 13: the check never blocks the window: send returns while the
/// embedder is still waiting, and its line comes when it answers.
#[test]
fn the_check_never_blocks_the_window() {
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let wait = Arc::new(Mutex::new(wait));
    let checker: Checker = Arc::new(move |_: &str, _: &crate::graph::Graph| {
        let _ = wait.lock().unwrap().recv();
        Ok(Some(Found { page: "topic".into(), score: 0.41, heading: None, text: String::new() }))
    });
    let (mut scene, _dir) = scene_with("blocks", Some(checker));
    send(&mut scene, "Who paid for the Zimmermann telegram?");
    assert!(scene.chat_checking() && check_lines(&scene).is_empty(), "sent, the check still waiting");
    assert!(!scene.chat_check_take(), "nothing yet");
    release.send(()).unwrap();
    wait_check(&mut scene);
    assert_eq!(check_lines(&scene), ["The library has nothing on this (closest: Topic (topic), 0.41)."]);
}

/// Case 14: drawn, not only computed: the card at three sizes, every
/// line inside the chat's column, a long title ending in "…".
#[test]
fn the_card_draws_inside_the_chat_at_every_size() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        let (mut scene, _dir) = scene(&format!("draw-{w}"));
        scene.resize(w, h, 1.0);
        exchange(&mut scene, "What tests it?", "Nothing tests it yet.\nEXPAND long");
        let _ = scene.frame(&gpu, Instant::now());
        let column = scene.chat_pane_rect().expect("the chat shows");
        let drawn = scene.chat.as_ref().unwrap().cards.drawn.clone();
        assert!(drawn.iter().any(|(words, _)| words.starts_with("EXPAND · PROPOSED BY SONNET 5.5")), "{w}: {drawn:?}");
        assert!(drawn.iter().any(|(words, _)| words == "starts it  ^Y"), "{w}: the key row: {drawn:?}");
        for (words, r) in &drawn {
            assert!(r.x >= column.x && r.right() <= column.right() + 0.5, "{w}x{h}: {words:?} at {r:?} outside the column {column:?}");
        }
        let cut = drawn.iter().map(|(words, _)| words).find(|words| words.ends_with('…'));
        assert!(cut.is_some_and(|t| long_title().contains(t.trim_end_matches('…').trim())), "{w}: the long title is cut: {drawn:?}");
        assert!(scene.drew("EXPAND · PROPOSED BY SONNET 5.5"), "{w}: put on screen");
    }
}

/// A checker that answers "nothing" (0.41) once per `release` send, so a
/// test decides when each check comes back.
fn gated_checker() -> (std::sync::mpsc::Sender<()>, Checker) {
    let (release, wait) = std::sync::mpsc::channel::<()>();
    let wait = Arc::new(Mutex::new(wait));
    let checker: Checker = Arc::new(move |_: &str, _: &crate::graph::Graph| {
        let _ = wait.lock().unwrap().recv();
        Ok(Some(Found { page: "topic".into(), score: 0.41, heading: None, text: String::new() }))
    });
    (release, checker)
}

fn card_states(scene: &Scene) -> Vec<(By, CardState)> {
    scene.chat.as_ref().unwrap().cards.list.iter().map(|c| (c.by.clone(), c.state.clone())).collect()
}

/// Review fix 1: Delve's offer never goes live after the reply's card,
/// in either order. Check late (the reply's card already started): the
/// offer comes in already not started, and Ctrl+Y starts nothing more.
#[test]
fn a_late_check_never_makes_a_second_live_card() {
    // The check answers after the reply's card was started.
    let (release, checker) = gated_checker();
    let (mut scene, _dir) = scene_with("late", Some(checker));
    exchange(&mut scene, "Who paid for the telegram?", "Nothing here.\nASK topic \"Who paid for it?\"");
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene).len(), 1, "the reply's card started");
    release.send(()).unwrap();
    wait_check(&mut scene);
    assert_eq!(check_lines(&scene).len(), 1, "Delve's line still comes");
    assert_eq!(scene.chat.as_ref().unwrap().cards.live(), None, "no card is live: {:?}", card_states(&scene));
    assert!(card_states(&scene).iter().any(|(by, s)| *by == By::Delve && *s == CardState::NotStarted(Ended::Late)), "{:?}", card_states(&scene));
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene).len(), 1, "no second paid run");

    // The check answers after the reply came, before any Ctrl+Y: the
    // reply's card stays the live one.
    let (release, checker) = gated_checker();
    let (mut scene, _dir) = scene_with("late-unstarted", Some(checker));
    exchange(&mut scene, "Who paid for the telegram?", "Nothing here.\nEXPAND topic");
    release.send(()).unwrap();
    wait_check(&mut scene);
    let live = scene.chat.as_ref().unwrap().cards.live().expect("a live card");
    assert!(matches!(scene.chat.as_ref().unwrap().cards.list[live].by, By::Model(_)), "the reply's card is live: {:?}", card_states(&scene));
    ctrl_y(&mut scene);
    assert_eq!(runs(&scene), [("expand".to_string(), OPUS_RUN.to_string())]);

    // The check answers first, then the reply: the reply's card is live.
    let (release, checker) = gated_checker();
    let (mut scene, _dir) = scene_with("early", Some(checker));
    send(&mut scene, "Who paid for the telegram?");
    release.send(()).unwrap();
    wait_check(&mut scene);
    scene.chat_feed(vec![Event::Text("Nothing here.\nEXPAND topic".into()), Event::Done { model: "claude/claude-sonnet-5-5".into() }], Instant::now());
    let live = scene.chat.as_ref().unwrap().cards.live().expect("a live card");
    assert!(matches!(scene.chat.as_ref().unwrap().cards.list[live].by, By::Model(_)), "{:?}", card_states(&scene));
    assert_eq!(card_states(&scene).len(), 2);
}

/// Review round 2: a reply that is only its run line (no words, so no
/// model turn) still keeps a late offer from going live, and its card
/// draws after Delve's line; the offer says why it never went live.
#[test]
fn a_late_check_after_a_bare_run_line_stays_ended() {
    for (reply, start) in [("EXPAND topic", true), ("EXPAND topic", false), ("ASK topic \"Who paid for it?\"", true), ("ASK topic \"Who paid for it?\"", false)] {
        let (release, checker) = gated_checker();
        let (mut scene, _dir) = scene_with(&format!("bare-{start}-{}", reply.len()), Some(checker));
        exchange(&mut scene, "Who paid for the telegram?", reply);
        if start {
            ctrl_y(&mut scene);
        }
        let started = runs(&scene).len();
        release.send(()).unwrap();
        wait_check(&mut scene);
        let pane = scene.chat.as_ref().unwrap();
        let line = pane.chat.turns.iter().position(|t| t.text.starts_with(check::HEAD)).expect("Delve's line");
        let model_card = pane.cards.list.iter().find(|c| matches!(c.by, By::Model(_))).expect("the reply's card");
        assert!(model_card.after > line, "{reply} ({start}): the reply's card draws after Delve's line: card after {}, line at {line}", model_card.after);
        let offer = pane.cards.list.iter().find(|c| c.by == By::Delve).expect("Delve's offer");
        assert!(matches!(offer.state, CardState::NotStarted(_)), "{reply} ({start}): {:?}", card_states(&scene));
        assert_eq!(offer.lines(0).side, "the model proposed a run after it", "{reply} ({start})");
        if !start {
            assert_eq!(model_card.state, CardState::Live, "{reply}: the reply's card stays the live one");
        }
        ctrl_y(&mut scene);
        assert_eq!(runs(&scene).len(), if start { started } else { started + 1 }, "{reply} ({start}): at most the reply's own run");
    }
}

/// Review fix 2: a second question sent before the first check answers
/// keeps both checks; each line lands after its own question.
#[test]
fn two_checks_on_their_way_both_land() {
    let (release, checker) = gated_checker();
    let (mut scene, _dir) = scene_with("two", Some(checker));
    exchange(&mut scene, "Who paid for the telegram?", "Not on the map.");
    exchange(&mut scene, "Who sent the telegram?", "Not on the map either.");
    release.send(()).unwrap();
    release.send(()).unwrap();
    wait_check(&mut scene);
    assert_eq!(check_lines(&scene).len(), 2, "both lines: {:?}", check_lines(&scene));
    let turns = &scene.chat.as_ref().unwrap().chat.turns;
    let shape: Vec<(Who, bool)> = turns.iter().map(|t| (t.who.clone(), t.text.starts_with(check::HEAD))).collect();
    let user = |q: &str| turns.iter().position(|t| t.who == Who::User && t.text == q).unwrap();
    for q in ["Who paid for the telegram?", "Who sent the telegram?"] {
        let at = user(q);
        assert!(turns[at + 1].text.starts_with(check::HEAD), "{q}: its line right after it: {shape:?}");
    }
    // Only the newest offer can be live; the first was ended by the second message.
    assert_eq!(card_states(&scene).iter().filter(|(_, s)| *s == CardState::Live).count(), 1, "{:?}", card_states(&scene));
}
