use std::time::Instant;

use winit::keyboard::{Key, NamedKey, SmolStr};

use super::*;
use crate::graph;
use crate::models::{Backend, ModelId};
use crate::scene::{Mode, Picking};

fn library(name: &str) -> delve::testdir::TestDir {
    let dir = delve::testdir::TestDir::new(&format!("health-pane-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let page = |title: &str, extra: &str| format!("---\ntitle: {title}\n{extra}---\nText.\n");
    let mut pages = vec![
        ("topic".to_string(), page("Topic", "parents:\n  - library\n")),
        ("q".to_string(), page("Who paid?", "kind: question\nparents:\n  - topic\n")),
        ("alpha".to_string(), page("Alpha claim", "kind: claim\nparents:\n  - topic\n")),
        ("beta".to_string(), page("Beta claim", "kind: claim\nparents:\n  - topic\n")),
        ("hot".to_string(), page("A hot bus", "parents:\n  - topic\n")),
        ("warm".to_string(), page("A long but not hot bus", "parents:\n  - topic\n")),
    ];
    for i in 0..10 {
        pages.push((format!("h{i}"), page(&format!("Hot child {i}"), "kind: question\nparents:\n  - hot\n")));
    }
    for i in 0..9 {
        pages.push((format!("w{i}"), page(&format!("Warm child {i}"), "kind: question\nparents:\n  - warm\n")));
    }
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

fn scene(name: &str) -> (Scene, delve::testdir::TestDir) {
    let dir = library(name);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    // Folding writes the settings: never the user's own file.
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.resize(1440.0, 900.0, 1.0);
    scene.dry = Some(Default::default());
    (scene, dir)
}

fn named(k: NamedKey) -> Key {
    Key::Named(k)
}

fn letter(c: &str) -> Key {
    Key::Character(SmolStr::new(c))
}

fn strays_now(dir: &std::path::Path) -> Vec<String> {
    health::strays(&graph::load(dir)).into_iter().map(|n| n.id).collect()
}

/// User's picks for the strays list (Nov 29 2026): Del archives the
/// chosen stray as on the map (asked first; one Ctrl+Z), F "fine here"
/// takes it off the list for good (gone after a reload; Ctrl+Z brings
/// it back), and there's no other drop key.
#[test]
fn in_the_strays_del_archives_and_f_is_fine_here() {
    let (mut scene, dir) = scene("strays");
    let now = Instant::now();
    assert_eq!(strays_now(&dir), ["alpha", "beta"]);
    assert!(scene.open_health(now));
    scene.health_key(&letter("s"), false, false, false, now);
    assert_eq!(scene.health.as_ref().unwrap().screen, Screen::Strays);
    assert_eq!(scene.focus, "alpha", "the map is on the chosen stray");
    // No other key drops a stray.
    for key in [letter("x"), letter("d"), named(NamedKey::Backspace), letter("s"), letter(" ")] {
        scene.health_key(&key, false, false, false, now);
        scene.health_screen(Screen::Strays, now);
    }
    assert_eq!(strays_now(&dir), ["alpha", "beta"], "nothing but Del and F takes a stray off");
    assert!(dir.join("pages/alpha.md").exists() && dir.join("pages/beta.md").exists());
    // F: fine here. Off the list for good, the map on the next one.
    scene.health_key(&letter("f"), false, false, false, now);
    assert!(std::fs::read_to_string(dir.join("pages/alpha.md")).unwrap().contains("stray: fine"));
    assert_eq!(strays_now(&dir), ["beta"], "gone after a reload");
    assert_eq!(scene.health.as_ref().unwrap().report.strays.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["beta"]);
    assert_eq!(scene.focus, "beta");
    // Ctrl+Z brings it back.
    scene.health_key(&letter("z"), true, false, false, now);
    assert_eq!(strays_now(&dir), ["alpha", "beta"], "Ctrl+Z puts it back on the list");
    // Del: archives, as on the map: the first press asks.
    scene.health_choose(1, now);
    assert_eq!(scene.focus, "beta");
    scene.health_key(&named(NamedKey::Delete), false, false, false, now);
    assert!(dir.join("pages/beta.md").exists(), "the first Delete asks");
    scene.health_key(&named(NamedKey::Delete), false, false, false, now);
    assert!(!dir.join("pages/beta.md").exists() && dir.join("archives/beta.md").exists(), "the second archives it");
    assert_eq!(strays_now(&dir), ["alpha"]);
    // One Ctrl+Z puts it back.
    scene.health_key(&letter("z"), true, false, false, now);
    assert!(dir.join("pages/beta.md").exists());
    assert_eq!(strays_now(&dir), ["alpha", "beta"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ctrl+N on a stray opens today's add box (a box dictation types into:
/// the window's IME commit goes to any find box but the lists), as the
/// stray's parent, and Enter on a question links it: the stray leaves
/// the list, HEALTH stays open.
#[test]
fn ctrl_n_places_a_stray_under_a_question() {
    let (mut scene, dir) = scene("place");
    let now = Instant::now();
    assert!(scene.open_health(now));
    scene.health_key(&letter("s"), false, false, false, now);
    assert_eq!(scene.focus, "alpha");
    scene.health_key(&letter("n"), true, false, false, now);
    let mode = scene.find.as_ref().map(|f| f.mode);
    assert_eq!(mode, Some(Mode::Add(Role::Parent)), "today's Ctrl+N box, as the stray's parent");
    assert!(!matches!(mode, Some(Mode::Lens | Mode::Review | Mode::Expand)), "a box the IME commit types into");
    // Dictated, as the IME commit adds it.
    scene.find.as_mut().unwrap().set_query("Who paid");
    let at = scene.find_results().iter().position(|(id, _)| id == "q").expect("the question is offered");
    scene.find.as_mut().unwrap().chosen = at;
    scene.find_choose(now);
    assert!(graph::load(&dir).neighbours("alpha").parents.iter().any(|p| p.id == "q"), "the link is written");
    assert_eq!(strays_now(&dir), ["beta"]);
    assert!(scene.health_open(), "HEALTH stays open");
    assert!(scene.health.as_ref().unwrap().report.strays.iter().all(|n| n.id != "alpha"), "the list refreshed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// a gardener run on a model that costs money asks
/// a second time (Enter starts, Esc doesn't); a free model doesn't ask.
#[test]
fn a_paid_gardener_run_asks_twice_and_a_free_one_starts() {
    let (mut scene, dir) = scene("garden");
    let now = Instant::now();
    assert!(scene.open_health(now));
    let runs = |scene: &Scene| scene.dry.as_ref().unwrap().runs.clone();
    assert!(scene.garden_model().paid(), "Opus costs money");
    // Paid: ⇧G asks, Esc doesn't start.
    scene.health_key(&letter("G"), false, true, false, now);
    assert!(scene.health.as_ref().unwrap().asking, "a paid model asks");
    assert!(runs(&scene).is_empty(), "nothing starts on the first press");
    scene.health_key(&named(NamedKey::Escape), false, false, false, now);
    assert!(runs(&scene).is_empty(), "Esc doesn't start it");
    assert!(scene.health_open() && !scene.health.as_ref().unwrap().asking, "Esc answers the question, the pane stays");
    // Paid: ⇧G, then Enter starts.
    scene.health_key(&letter("G"), false, true, false, now);
    scene.health_key(&named(NamedKey::Enter), false, false, false, now);
    assert_eq!(runs(&scene), [("garden".to_string(), ModelId::research())], "Enter starts it");
    // Free: ⇧G starts at once.
    let local = ModelId::new(Backend::Claude, "local-test");
    assert!(!local.paid());
    scene.gardener_model = local.clone();
    scene.health_key(&letter("G"), false, true, false, now);
    assert!(!scene.health.as_ref().unwrap().asking, "a free model doesn't ask");
    assert_eq!(runs(&scene).last(), Some(&("garden".to_string(), local)));
    let _ = std::fs::remove_dir_all(&dir);
}

fn runs(scene: &Scene) -> Vec<(String, String)> {
    scene.dry.as_ref().unwrap().runs.iter().map(|(what, m)| (what.clone(), m.name())).collect()
}

fn said(scene: &Scene) -> String {
    scene.said.as_ref().map(|s| s.text.clone()).unwrap_or_default()
}

const OPUS: &str = "claude/claude-opus-5-5";
const SONNET: &str = "claude/claude-sonnet-5-5";

/// the gardener has its own model, Opus 5.5 by
/// default. Changing Expand's or Ask's never changes it, nor it theirs.
/// The question names it; Ctrl+M there steps to the next model, as in
/// the Expand box, offering only models held to the gardener's limits.
/// It's kept until Delve closes, as Expand's is (in memory, not in the
/// settings file).
#[test]
fn the_gardener_has_its_own_model() {
    let (mut scene, dir) = scene("own-model");
    let now = Instant::now();
    let sonnet = ModelId::new(Backend::Claude, "claude-sonnet-5-5");
    // Opus 5.5 by default.
    assert_eq!(scene.garden_model().name(), OPUS, "Opus 5.5 by default");
    // Expand's pick doesn't change it.
    assert!(scene.pick_model(Picking::Expand, sonnet.clone()));
    assert_eq!(scene.garden_model().name(), OPUS, "Expand's model isn't the gardener's");
    // Nor Ask's.
    assert!(scene.pick_model(Picking::Ask, sonnet.clone()));
    assert_eq!(scene.garden_model().name(), OPUS, "Ask's model isn't the gardener's");
    scene.expand_model = ModelId::research();
    scene.ask_model = ModelId::research();
    // The question names it.
    assert!(scene.open_health(now));
    scene.health_key(&letter("G"), false, true, false, now);
    assert_eq!(scene.garden_question(), "Start a gardener run on Opus 5.5? Enter / Esc");
    assert!(said(&scene).contains("Start a gardener run on Opus 5.5? Enter / Esc"), "{}", said(&scene));
    // Ctrl+M in the question steps to the next model; the question stays.
    scene.health_key(&letter("m"), true, false, false, now);
    assert_eq!(scene.garden_model().name(), SONNET, "Ctrl+M steps the gardener's model");
    assert!(scene.health_asking(), "the question stays open");
    assert_eq!(scene.garden_question(), "Start a gardener run on Sonnet 5.5? Enter / Esc");
    assert!(said(&scene).contains("Sonnet 5.5"), "{}", said(&scene));
    // ...and never Expand's or Ask's.
    assert_eq!(scene.expand_model.name(), OPUS, "the gardener's pick doesn't change Expand's");
    assert_eq!(scene.ask_model.name(), OPUS, "nor Ask's");
    // Only models held to the gardener's limits are offered.
    let mut seen = vec![scene.garden_model()];
    for _ in 0..6 {
        scene.health_key(&letter("m"), true, false, false, now);
        seen.push(scene.garden_model());
    }
    let offers = scene.offers(Picking::Garden);
    for model in &seen {
        assert!(crate::models::lockable(model.backend, crate::models::Mode::Expand), "{} can't be held to the limits", model.name());
        assert!(offers.iter().any(|o| o.model == *model && o.pickable()), "{} isn't offered", model.name());
    }
    assert!(offers.iter().filter(|o| !crate::models::lockable(o.model.backend, crate::models::Mode::Expand)).all(|o| !o.pickable()), "a model not held to the limits can't be picked");
    // Enter starts it on the model the question names.
    while scene.garden_model() != sonnet {
        scene.health_key(&letter("m"), true, false, false, now);
    }
    scene.health_key(&named(NamedKey::Enter), false, false, false, now);
    assert_eq!(runs(&scene), [("garden".to_string(), SONNET.to_string())], "Enter starts it on the stepped model");
    // Kept until Delve closes: closing HEALTH keeps it...
    scene.close_health();
    assert!(scene.open_health(now));
    assert_eq!(scene.garden_model().name(), SONNET, "kept while Delve is open");
    // ...and a new window starts on Opus again, as Expand's does.
    let fresh = Scene::new(dir.to_path_buf());
    assert_eq!(fresh.garden_model().name(), OPUS, "not kept past closing");
    assert_eq!(fresh.expand_model.name(), OPUS);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The window's paid question as one call: ⇧G, asked.
fn ask(scene: &mut Scene, now: Instant) {
    if !scene.health_open() {
        assert!(scene.open_health(now));
    }
    scene.health_screen(Screen::Health, now);
    scene.health_key(&letter("G"), false, true, false, now);
    assert!(scene.health_asking(), "asked");
}

/// Enter, then nothing may have started.
fn enter_starts_nothing(scene: &mut Scene, now: Instant, case: &str) {
    assert!(!scene.health_asking(), "{case}: the question is gone");
    scene.find = None;
    scene.picker = None;
    scene.run_log = None;
    if scene.health_open() {
        scene.health_key(&named(NamedKey::Enter), false, false, false, now);
    }
    assert!(runs(scene).is_empty(), "{case}: Enter after it started a run");
}

/// CHANGE 1 (Nov 29 2026): after ⇧G asks, any click, scroll, row change
/// or box opening clears the question; Enter after any of them never
/// starts a run.
#[test]
fn the_paid_question_dies_on_any_click_scroll_row_change_or_box() {
    let (mut scene, dir) = scene("stale");
    let now = Instant::now();
    let die = scene.layout.die;
    let notes = scene.layout.notes;
    // A click on the map.
    ask(&mut scene, now);
    scene.click(die.x + die.w / 2.0, die.y + die.h / 2.0, now);
    enter_starts_nothing(&mut scene, now, "a click on the map");
    // A click in the pane that misses every row (its head).
    ask(&mut scene, now);
    scene.click(notes.x + 12.0, notes.y + 6.0, now);
    enter_starts_nothing(&mut scene, now, "a click in the pane");
    // A right click.
    ask(&mut scene, now);
    scene.right_click(die.x + die.w / 2.0, die.y + die.h / 2.0, now);
    enter_starts_nothing(&mut scene, now, "a right click");
    // The wheel, over the pane and over the map.
    ask(&mut scene, now);
    scene.scroll_at(notes.x + 20.0, notes.y + notes.h / 2.0, 1.0);
    enter_starts_nothing(&mut scene, now, "the wheel over the pane");
    ask(&mut scene, now);
    scene.scroll_at(die.x + die.w / 2.0, die.y + die.h / 2.0, 1.0);
    enter_starts_nothing(&mut scene, now, "the wheel over the map");
    // A row change: a row clicked, ↓, Home, Tab.
    ask(&mut scene, now);
    // (Row 1 is the first bus, chosen on opening; row 0 its title.)
    scene.health_choose(2, now);
    enter_starts_nothing(&mut scene, now, "a row chosen by a click");
    for key in [named(NamedKey::ArrowDown), named(NamedKey::Home), named(NamedKey::Tab)] {
        ask(&mut scene, now);
        scene.health_key(&key, false, false, false, now);
        enter_starts_nothing(&mut scene, now, &format!("{key:?}"));
    }
    // Another screen.
    ask(&mut scene, now);
    scene.health_screen(Screen::Strays, now);
    enter_starts_nothing(&mut scene, now, "the strays opened");
    // A box opening: the review list, the add box, the Expand box, a
    // model list, the run log.
    for (case, open) in [
        ("the review list", (|s: &mut Scene| s.start_review()) as fn(&mut Scene)),
        ("the add box", |s: &mut Scene| s.start_add(None)),
        ("the Expand box", |s: &mut Scene| s.start_expand()),
        ("a model list", |s: &mut Scene| s.open_picker(Picking::Expand)),
        ("the run log", |s: &mut Scene| s.toggle_run_log()),
        ("Ctrl+K's box, set by the window", |s: &mut Scene| s.find = Some(crate::scene::Find::new(Mode::Go))),
    ] {
        ask(&mut scene, now);
        open(&mut scene);
        scene.health_settle();
        enter_starts_nothing(&mut scene, now, case);
    }
    // A press on the bar (where "Enter starts it" is): it only calls
    // the question off; letting go fires nothing, no cap and no click.
    ask(&mut scene, now);
    let bar = scene.layout.panel;
    assert!(scene.cap_press(bar.x + bar.w / 2.0, bar.y + bar.h / 2.0), "the press is taken");
    assert!(!scene.health_asking());
    assert!(matches!(scene.cap_release(bar.x + bar.w / 2.0, bar.y + bar.h / 2.0), crate::scene::caps::Release::Cancelled), "letting go fires nothing");
    assert!(scene.health_open(), "HEALTH stays open");
    enter_starts_nothing(&mut scene, now, "a press on the bar");
    // Any other key answers it: nothing starts.
    ask(&mut scene, now);
    scene.health_key(&letter("k"), true, false, false, now);
    enter_starts_nothing(&mut scene, now, "Ctrl+K");
    // A modifier alone (on the way to Ctrl+M) keeps it; Enter then starts.
    ask(&mut scene, now);
    scene.health_key(&named(NamedKey::Control), true, false, false, now);
    assert!(scene.health_asking(), "Ctrl alone keeps the question");
    scene.health_key(&named(NamedKey::Enter), false, false, false, now);
    assert_eq!(runs(&scene).len(), 1, "Enter straight after asks starts it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// CHANGE 2: in the small window HEALTH is a box over the map; a click
/// inside it that misses a row never reaches the map.
#[test]
fn a_click_in_the_small_box_never_reaches_the_map() {
    let (mut scene, dir) = scene("box-click");
    let now = Instant::now();
    scene.resize(560.0, 480.0, 1.0);
    assert!(scene.layout.side.is_none(), "560x480 has no side pane");
    assert!(scene.open_health(now));
    let focus = scene.focus.clone();
    let selection = scene.selection;
    let r = scene.health_rect().expect("the box");
    // Every point on a coarse grid inside the box: the map never moves.
    let mut y = r.y + 2.0;
    while y < r.bottom() - 1.0 {
        let mut x = r.x + 2.0;
        while x < r.right() - 1.0 {
            if !matches!(scene.button_at(x, y), Some(crate::scene::Button::HealthRow(_))) {
                scene.click(x, y, now);
                assert!(scene.health_open(), "a click at {x},{y} in the box closed it");
                assert_eq!((scene.focus.as_str(), scene.selection), (focus.as_str(), selection), "a click at {x},{y} in the box reached the map");
            }
            x += 37.0;
        }
        y += 23.0;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// CHANGE 3: a click on a HEALTH row doesn't give the notes the keys:
/// after Esc the arrows walk the map, not the notes.
#[test]
fn a_click_in_the_health_pane_keeps_the_keys_off_the_notes() {
    let (mut scene, dir) = scene("pane-keys");
    let now = Instant::now();
    assert!(scene.open_health(now));
    let notes = scene.layout.notes;
    scene.click(notes.x + notes.w / 2.0, notes.y + notes.h / 2.0, now);
    assert!(!scene.notes_keys, "a click in HEALTH gave the notes the keys");
    assert!(!scene.notes_have_keys(), "the notes don't have the keys while HEALTH is open");
    scene.health_key(&named(NamedKey::Escape), false, false, false, now);
    assert!(!scene.health_open());
    assert!(!scene.notes_have_keys(), "after Esc the arrows are the map's");
    let _ = std::fs::remove_dir_all(&dir);
}

/// CHANGE 9: Ctrl+Z after an archive brings HEALTH's orphans and bus
/// counts back at once, not on reopening.
#[test]
fn undo_refreshes_the_orphans_and_the_buses() {
    let (mut scene, dir) = scene("undo-counts");
    let now = Instant::now();
    // An orphan of its own, and a hot bus whose child goes.
    std::fs::write(dir.join("pages/lonely.md"), "---\ntitle: Lonely page\n---\nText.\n").unwrap();
    scene.reload();
    assert!(scene.open_health(now));
    let counts = |scene: &Scene| {
        let r = &scene.health.as_ref().unwrap().report;
        (r.orphans.iter().map(|n| n.id.clone()).collect::<Vec<_>>(), r.biggest.iter().find(|b| b.page.id == "hot").map(|b| b.children), r.hot.len())
    };
    let before = counts(&scene);
    assert_eq!(before.0, ["lonely"]);
    assert_eq!(before.1, Some(10));
    assert_eq!(before.2, 1);
    // Archive the orphan, then a hot bus's child: the counts drop.
    scene.go("lonely", now, false);
    scene.selection = Selection::Center;
    scene.delete_selected(now);
    scene.delete_selected(now);
    assert!(!dir.join("pages/lonely.md").exists());
    scene.go("h0", now, false);
    scene.selection = Selection::Center;
    scene.delete_selected(now);
    scene.delete_selected(now);
    assert!(!dir.join("pages/h0.md").exists());
    let gone = counts(&scene);
    assert!(gone.0.is_empty(), "the archived orphan left the list");
    assert_eq!(gone.1, Some(9), "the bus lost a child");
    assert_eq!(gone.2, 0, "9 children: not hot");
    // Ctrl+Z twice: both come back at once.
    scene.health_key(&letter("z"), true, false, false, now);
    assert_eq!(counts(&scene).1, Some(10), "the bus count is back after Ctrl+Z");
    assert_eq!(counts(&scene).2, 1, "the hot bus is back after Ctrl+Z");
    scene.health_key(&letter("z"), true, false, false, now);
    assert_eq!(counts(&scene).0, ["lonely"], "the orphan is back after Ctrl+Z");
    let _ = std::fs::remove_dir_all(&dir);
}

/// CHANGE 7: the merge screen counts shared sources exactly as the
/// merge does (one function): "smith 2001" and "Smith 2001" are one
/// source in both.
#[test]
fn the_merge_screen_counts_shared_sources_as_the_merge_does() {
    let (mut scene, dir) = scene("merge-case");
    std::fs::write(dir.join("pages/keep.md"), "---\ntitle: Keep\nkind: claim\nsources:\n  - Smith 2001\n  - Keep's own, 1990\nparents:\n  - topic\n---\nKeep.\n").unwrap();
    std::fs::write(dir.join("pages/drop.md"), "---\ntitle: Drop\nkind: claim\nmerge: agent: keep\nsources:\n  - smith 2001\n  - Drop's own, 1999\nparents:\n  - topic\n---\nDrop.\n").unwrap();
    scene.reload();
    let view = scene.merge_view("drop", "keep").expect("a merge view");
    assert_eq!(view.shared, 1, "the screen: one shared source");
    assert_eq!(write::shared_sources(&["Smith 2001".to_string()], &["smith 2001".to_string()]), 1, "the one function: case doesn't count");
    let then = view.keep_sources + view.drop_sources - view.shared;
    write::confirm_merge(&dir, &scene.graph, "drop").expect("merged");
    let merged = graph::load(&dir);
    assert_eq!(merged.get("keep").unwrap().sources.len(), then, "the merge: as many sources as the screen said");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Wherever a model is shown it says paid or free in a word: HEALTH's
/// start says "OPUS 5.5 · PAID", and a local model draws "· FREE".
#[test]
fn health_says_paid_or_free_beside_the_gardener_model() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("cost-word");
    let now = Instant::now();
    scene.resize(2560.0, 1400.0, 1.0);
    assert!(scene.open_health(now));
    scene.made.clear();
    scene.frame(&gpu, now);
    assert!(scene.made.iter().any(|s| s == "OPUS 5.5 · PAID"), "{:?}", scene.made);
    // The question names the gardener's model, with the PAID mark beside it.
    ask(&mut scene, now);
    scene.made.clear();
    scene.frame(&gpu, now);
    // (Wrapped to the foot's width: its lines, joined.)
    assert!(scene.made.join(" ").contains("Start a gardener run on Opus 5.5? Enter / Esc"), "{:?}", scene.made);
    assert!(scene.made.iter().any(|s| s == "OPUS 5.5 · PAID"), "the question has the PAID mark");
    // Its keys are words on the bar, not caps a click could press.
    assert!(scene.bar_groups().iter().all(|g| g.items.iter().all(|i| !matches!(i, crate::scene::bar::Item::Btn(_)))), "no caps while the question waits");
    scene.health_key(&named(NamedKey::Escape), false, false, false, now);
    // Expand's model isn't the gardener's: a local Expand changes nothing here.
    scene.expand_model = ModelId::new(Backend::Claude, "local-test");
    scene.made.clear();
    scene.frame(&gpu, now);
    assert!(scene.made.iter().any(|s| s == "OPUS 5.5 · PAID"), "the gardener's own model");
    scene.gardener_model = ModelId::new(Backend::Claude, "local-test");
    scene.made.clear();
    scene.frame(&gpu, now);
    assert!(scene.made.iter().any(|s| s.ends_with("· FREE")), "a local model draws free");
    assert!(!scene.made.iter().any(|s| s.ends_with("· PAID")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// User's warm trunk (Nov 29 2026): a bus with more than `LONG_BUS` (9)
/// children is drawn hot; 9 or fewer isn't.
#[test]
fn a_bus_past_nine_children_runs_hot() {
    let (mut scene, dir) = scene("hot");
    let now = Instant::now();
    scene.go("hot", now, false);
    assert_eq!(scene.runs_hot(), Some(10));
    assert_eq!(scene.children_trunk(now), scene.theme.hot, "10 children: the trunk is hot");
    scene.go("warm", now, false);
    assert_eq!(scene.runs_hot(), None);
    assert_eq!(scene.children_trunk(now), scene.theme.bus_children, "9 children: copper, as ever");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rows_walk_with_the_map_and_tab_steps_sections() {
    let (mut scene, dir) = scene("walk");
    let now = Instant::now();
    assert!(scene.open_health(now));
    let rows = rows_of(&scene.health.as_ref().unwrap().report, Screen::Health, Folded::default());
    assert_eq!(rows.first(), Some(&Row::Head(Section::Buses)), "the buses' title first");
    assert_eq!(scene.health_row(), Some(Row::Bus(0)), "the first page's row is chosen on opening");
    assert_eq!(scene.focus, "hot", "the map is on the biggest bus");
    scene.health_key(&named(NamedKey::ArrowDown), false, false, false, now);
    assert_eq!(scene.focus, "warm", "the map follows the choice");
    assert!(scene.health_open(), "the pane keeps the keys");
    scene.health_key(&named(NamedKey::Tab), false, false, false, now);
    assert_ne!(scene.health_row().and_then(Row::section), Some(Section::Buses), "Tab: the next section");
    scene.health_key(&named(NamedKey::Enter), false, false, false, now);
    assert!(!scene.health_open(), "Enter goes there and closes");
    assert!(scene.toggle_health(now) && scene.health_open());
    scene.health_key(&named(NamedKey::Escape), false, false, false, now);
    assert!(!scene.health_open(), "Esc closes");
    let _ = std::fs::remove_dir_all(&dir);
}

use delve_render::shared_gpu::test_gpu as gpu;

fn running_card(id: &str) -> crate::agents::Card {
    crate::agents::Card {
        id: id.into(),
        mode: crate::agents::RunMode::Expand,
        model: Some(OPUS.into()),
        request: "Expand it".into(),
        focus: "topic".into(),
        started: crate::agents::now(),
        ended: None,
        state: crate::agents::State::Running,
        doing: "reading".into(),
        added: Vec::new(),
        touched: Vec::new(),
        summary: None,
        cost: None,
    }
}

/// while HEALTH is open it has the whole
/// side column below the page's title (the notes' place, This link's
/// and the board's), What's running folds to one line, and Esc gives
/// the board back exactly. Nothing else moves.
#[test]
fn health_has_the_whole_side_column_and_the_board_folds() {
    let (mut scene, dir) = scene("column");
    let now = Instant::now();
    scene.resize(2560.0, 1400.0, 1.0);
    scene.board.agents.cards.push(running_card("run-1"));
    scene.relayout();
    let before = scene.layout.clone();
    let (head, desk) = (before.head.expect("a heading"), before.desk.expect("This link"));
    assert!(scene.open_health(now));
    let r = scene.health_rect().expect("HEALTH in the pane");
    // The whole column below the title.
    assert_eq!(r.y, head.bottom(), "HEALTH starts under the page's title");
    assert!(scene.layout.desk.is_none(), "This link's place is HEALTH's");
    assert!(r.bottom() > desk.bottom(), "past This link's place, into the board's");
    // The board: one line at the column's foot.
    let board = scene.layout.board;
    assert_eq!(board.h, crate::plex::BOARD_FOLD_H, "What's running is one line");
    assert_eq!(board.bottom(), before.board.bottom(), "at the column's foot");
    assert_eq!(r.bottom(), board.y, "HEALTH runs down to it");
    // Nothing else in the window moves.
    assert_eq!((scene.layout.die, scene.layout.side, scene.layout.head, scene.layout.panel), (before.die, before.side, before.head, before.panel));
    // Esc restores the board, This link and the notes exactly.
    scene.health_key(&named(NamedKey::Escape), false, false, false, now);
    assert!(!scene.health_open());
    assert_eq!((scene.layout.notes, scene.layout.desk, scene.layout.board), (before.notes, before.desk, before.board), "Esc gives the column back");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The folded board says what's running, done today and Ctrl+H; a
/// running agent still says so in words. Small windows keep B's box and
/// their own board.
#[test]
fn the_folded_board_says_whats_running_in_words() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("fold-words");
    let now = Instant::now();
    scene.resize(2560.0, 1400.0, 1.0);
    assert!(scene.open_health(now));
    scene.made.clear();
    scene.frame(&gpu, now);
    let made = scene.made.join(" | ");
    // (Words as the look sets labels: Silicon rig's are in sentence case.)
    let (nothing, done, ctrl_h) = (scene.label("NOTHING RUNNING"), scene.label("DONE · "), scene.label("CTRL+H"));
    assert!(scene.made.contains(&nothing), "whole, not cut: {made}");
    assert!(scene.made.iter().any(|s| s.starts_with(&done) && s.ends_with(&ctrl_h)), "{made}");
    assert!(!made.to_uppercase().contains("SYNC"), "one line: no sync or review rows");
    // A running agent says so.
    scene.board.agents.cards.push(running_card("run-1"));
    scene.relayout();
    scene.made.clear();
    scene.frame(&gpu, now);
    let made = scene.made.join(" | ");
    let running = scene.label("1 RUNNING · EXPAND");
    assert!(scene.made.contains(&running), "whole, not cut: {made}");
    assert_eq!(scene.layout.board.h, crate::plex::BOARD_FOLD_H, "still one line with a card");
    // A small window: B's box, the board as ever.
    scene.resize(560.0, 480.0, 1.0);
    assert!(scene.layout.side.is_none());
    assert_eq!(scene.layout.board.h, crate::plex::narrow_board_h(480.0), "the narrow board is untouched");
    assert!(scene.health_rect().is_some_and(|r| r.y < scene.layout.die.bottom()), "B's box over the map");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tiles (with HUNCHES since 7.7b-2): five compact counts (number and
/// word) in the side column, one row wherever the column holds five whole,
/// else two rows of three. The small window's box: all nine in two rows of
/// five where it's wide, else five in two rows of three.
#[test]
fn the_tiles_are_one_row_of_five_where_they_fit() {
    // The side pane at its default width: two rows of three.
    let w = crate::plex::SIDE_W - 32.0;
    assert_eq!(Scene::tile_grid(true, w), (3, 2), "the default side column: two rows");
    assert_eq!(Scene::tile_grid(true, 452.0), (5, 1), "one row of five from 452");
    assert_eq!(Scene::tile_grid(true, 451.0), (3, 2));
    assert_eq!(Scene::tile_grid(false, 512.0), (5, 2), "the box at 560 wide: all nine");
    assert_eq!(Scene::tile_grid(false, 501.0), (3, 2), "the box, narrow: five");
    assert_eq!((Scene::tile_count(5, 2), Scene::tile_count(3, 2), Scene::tile_count(5, 1)), (9, 5, 5));
    // Drawn, at the default width and where five fit in one row: the five
    // counts and their words whole, no small words.
    let Some(gpu) = gpu() else { return };
    for side_w in [400, 484] {
        let (mut scene, _dir) = scene("tiles");
        let now = Instant::now();
        scene.layout_cfg.side_pane_width = side_w;
        scene.resize(2560.0, 1400.0, 1.0);
        assert!(scene.open_health(now));
        scene.made.clear();
        scene.frame(&gpu, now);
        let put = scene.made.put.borrow().clone();
        for word in ["PAGES", "HOT BUSES", "DUPES", "STRAYS", "HUNCHES"] {
            assert!(put.iter().any(|s| s == word), "{side_w}: {word} whole: {put:?}");
        }
        for gone in ["AGENT PILE", "YOURS", "past 9", "likely pairs", "S lists them", "H lists them"] {
            assert!(!put.iter().any(|s| s == gone), "{gone} isn't a tile in the column");
        }
    }
}

/// The garden line is one line when not asking; the question may take
/// its lines while it asks.
#[test]
fn the_garden_line_is_one_line_until_it_asks() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("garden-line");
    let now = Instant::now();
    scene.resize(2560.0, 1400.0, 1.0);
    assert!(scene.open_health(now));
    scene.made.clear();
    scene.frame(&gpu, now);
    let foot = scene.health.as_ref().unwrap().foot_h;
    assert!(foot > 0.0 && foot <= 30.0, "one line: {foot}");
    for word in ["garden", "⇧G", "OPUS 5.5 · PAID"] {
        assert!(scene.made.iter().any(|s| s == word), "{word}: {:?}", scene.made);
    }
    ask(&mut scene, now);
    scene.made.clear();
    scene.frame(&gpu, now);
    assert!(scene.made.join(" ").contains("Start a gardener run on Opus 5.5? Enter / Esc"), "{:?}", scene.made);
    assert!(scene.health.as_ref().unwrap().foot_h > foot, "the question takes its lines");
    // The small window's box keeps B's foot: the cap and what a run does.
    scene.health_key(&named(NamedKey::Escape), false, false, false, now);
    scene.resize(560.0, 480.0, 1.0);
    scene.made.clear();
    scene.frame(&gpu, now);
    assert!(scene.health.as_ref().unwrap().foot_h > foot, "the box's foot as before");
    assert!(scene.made.join(" ").contains("A gardener run, up to"), "{:?}", scene.made);
    let _ = std::fs::remove_dir_all(&dir);
}

/// At the user's settings and window (2548×1402, Silicon rig, UI 120%, reading
/// 100%), the 5 biggest buses, the 3 duplicates and the orphan show
/// whole with no scroll.
#[test]
fn at_desktop_settings_the_buses_dupes_and_orphan_show_whole() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("user");
    let now = Instant::now();
    scene.resize(2548.0, 1402.0, 1.0);
    scene.settings.ui_size = 120;
    scene.settings.reading_size = 100;
    scene.settings.style = crate::looks::Style::SiliconRig;
    scene.apply_style();
    scene.apply_sizes();
    assert!(scene.open_health(now));
    // the user's library: 5 buses, 3 pairs, 1 orphan, 10 topics, long titles.
    {
        let r = &mut scene.health.as_mut().unwrap().report;
        let named = |id: &str, title: &str| health::Named { id: id.into(), title: title.into() };
        let long = "I'm Upping My P(doom) (song): what a long page title looks like here";
        r.biggest = (0..5).map(|i| health::Bus { page: named("hot", &format!("{long} {i}")), children: 40 - i, jumps: 3, agent_children: 2, child_ids: Vec::new() }).collect();
        r.dupes = (0..3).map(|i| health::Dupe { keep: named("alpha", &format!("{long} keep {i}")), drop: named("beta", &format!("{long} drop {i}")), why: vec!["same title".into(), "3 shared sources".into(), "siblings".into()], score: 0.9 }).collect();
        r.orphans = vec![named("q", long)];
        r.topics = (0..10).map(|i| health::Topic { page: named("topic", &format!("Topic {i}")), pages: 90 - i }).collect();
    }
    scene.buttons.clear();
    scene.frame(&gpu, now);
    let pane = scene.health.as_ref().unwrap();
    assert_eq!(pane.scroll, 0.0, "no scroll");
    let rows = rows_of(&pane.report, Screen::Health, Folded::default());
    let shown_to = pane.shown_to;
    let mut checked = 0;
    for (i, row) in rows.iter().enumerate() {
        if !matches!(row, Row::Bus(_) | Row::Dupe(_) | Row::Orphan(_)) {
            continue;
        }
        let at = scene.buttons.iter().find(|(_, b)| matches!(b, crate::scene::Button::HealthRow(n) if *n == i)).map(|(r, _)| *r);
        let at = at.unwrap_or_else(|| panic!("{row:?} isn't shown whole"));
        assert!(at.bottom() <= shown_to + 0.5, "{row:?} runs under MORE BELOW ({} > {shown_to})", at.bottom());
        checked += 1;
    }
    assert_eq!(checked, 9, "5 buses, 3 pairs and the orphan");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- folding a side-column section ----

/// Every HEALTH section with rows: 3 buses (one hot), 2 pairs, 2
/// orphans, 3 topics.
fn fill(scene: &mut Scene) {
    let r = &mut scene.health.as_mut().unwrap().report;
    let named = |id: &str, title: &str| health::Named { id: id.into(), title: title.into() };
    // (Titles of their own, so the map's words never match a row's.)
    r.biggest = vec![
        health::Bus { page: named("hot", "Bus row hot"), children: 10, jumps: 0, agent_children: 0, child_ids: Vec::new() },
        health::Bus { page: named("warm", "Bus row warm"), children: 9, jumps: 0, agent_children: 0, child_ids: Vec::new() },
        health::Bus { page: named("topic", "Bus row topic"), children: 5, jumps: 0, agent_children: 0, child_ids: Vec::new() },
    ];
    r.dupes = (0..2).map(|i| health::Dupe { keep: named("alpha", &format!("Keep row {i}")), drop: named("beta", &format!("Drop row {i}")), why: vec!["same title".into()], score: 0.9 }).collect();
    r.orphans = vec![named("q", "Orphan row q"), named("alpha", "Orphan row alpha")];
    r.topics = (0..3).map(|i| health::Topic { page: named("topic", &format!("Topic row {i}")), pages: 9 - i }).collect();
}

/// The window at 2560×1400 with HEALTH open and every section filled.
fn opened(name: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = scene(name);
    scene.resize(2560.0, 1400.0, 1.0);
    assert!(scene.open_health(Instant::now()));
    fill(&mut scene);
    (scene, dir)
}

fn drawn(scene: &mut Scene, gpu: &crate::gpu::Gpu) -> Vec<String> {
    scene.made.clear();
    scene.buttons.clear();
    scene.frame(gpu, Instant::now());
    scene.made.clone()
}

/// A section title's button, by its section.
fn title_at(scene: &Scene, section: Section) -> Rect {
    let at = scene.health_rows().iter().position(|r| *r == Row::Head(section)).expect("the title is a row");
    scene.buttons.iter().find(|(_, b)| matches!(b, crate::scene::Button::HealthRow(n) if *n == at)).map(|(r, _)| *r).unwrap_or_else(|| panic!("{section:?}'s title isn't a button"))
}

fn click_title(scene: &mut Scene, section: Section) {
    let r = title_at(scene, section);
    scene.click(r.x + r.w / 2.0, r.y + r.h / 2.0, Instant::now());
}

use crate::scene::Rect;

/// Clicking a section's title folds it to its title line with its
/// count ("▸ 3 BIGGEST BUSES · 1 HOT"); clicking again opens it ("▾").
#[test]
fn a_click_on_a_title_folds_it_to_its_line_and_again_opens_it() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = opened("fold-click");
    let made = drawn(&mut scene, &gpu);
    assert!(made.iter().any(|s| s == "3 BIGGEST BUSES"), "open: the title as before: {made:?}");
    assert_eq!(made.iter().filter(|s| *s == "▾").count(), 4, "open: ▾ on the four titles (What's running is HEALTH's one line): {made:?}");
    assert!(made.iter().any(|s| s == "Bus row hot"), "open: its rows show");
    click_title(&mut scene, Section::Buses);
    assert!(scene.section_folded(Section::Buses), "the click folds it");
    let made = drawn(&mut scene, &gpu);
    assert!(made.iter().any(|s| s == "3 BIGGEST BUSES · 1 HOT"), "folded: the title line with its count: {made:?}");
    assert_eq!(made.iter().filter(|s| *s == "▸").count(), 1, "folded: ▸ on its title");
    assert!(!made.iter().any(|s| s.starts_with("Bus row")), "folded: its rows go");
    assert!(!made.iter().any(|s| s == "THE MAP IS ON THE LIT ONE"), "folded: one line, the title and its key");
    click_title(&mut scene, Section::Buses);
    assert!(!scene.section_folded(Section::Buses), "a second click opens it");
    let made = drawn(&mut scene, &gpu);
    assert!(made.iter().any(|s| s == "Bus row hot") && made.iter().any(|s| s == "3 BIGGEST BUSES"));
    assert_eq!(made.iter().filter(|s| *s == "▾").count(), 4, "open again: ▾");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same by key: Tab reaches a section's title and Space folds or
/// opens it. Every title shows its key, SPACE (dimmed, not hidden,
/// where it can't act); Space on a page's row folds nothing.
#[test]
fn tab_reaches_a_title_and_space_folds_or_opens_it() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = opened("fold-keys");
    let now = Instant::now();
    assert_eq!(scene.health_row(), Some(Row::Bus(0)), "a page's row is chosen");
    let made = drawn(&mut scene, &gpu);
    assert_eq!(made.iter().filter(|s| *s == "SPACE").count(), 4, "each title shows its key, where it can't act too: {made:?}");
    // Space on a page's row: nothing folds.
    scene.health_key(&letter(" "), false, false, false, now);
    assert!(Section::ALL.iter().all(|s| !scene.section_folded(*s)), "Space on a row folds nothing");
    // Tab: the next section's title; Space folds it, Space opens it.
    scene.health_key(&named(NamedKey::Tab), false, false, false, now);
    assert_eq!(scene.health_row(), Some(Row::Head(Section::Dupes)), "Tab reaches the next title");
    scene.health_key(&letter(" "), false, false, false, now);
    assert!(scene.section_folded(Section::Dupes), "Space folds it");
    assert_eq!(scene.health_row(), Some(Row::Head(Section::Dupes)), "its title stays chosen");
    let made = drawn(&mut scene, &gpu);
    assert!(made.iter().any(|s| s == "LIKELY DUPLICATES · 2"), "{made:?}");
    assert!(!made.iter().any(|s| s.starts_with("Drop row")), "its rows go");
    assert_eq!(made.iter().filter(|s| *s == "SPACE").count(), 4, "the keys stay where they are");
    scene.health_key(&letter(" "), false, false, false, now);
    assert!(!scene.section_folded(Section::Dupes), "Space opens it");
    // Tab round: every title, then the first again.
    for want in [Section::Orphans, Section::Topics, Section::Buses] {
        scene.health_key(&named(NamedKey::Tab), false, false, false, now);
        assert_eq!(scene.health_row(), Some(Row::Head(want)));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each section folds: HEALTH's 5 biggest buses, likely duplicates,
/// orphans and pages per topic (and What's running, below).
#[test]
fn every_health_section_folds_with_its_count() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = opened("fold-each");
    for (section, folded_title, row_words) in [
        (Section::Buses, "3 BIGGEST BUSES · 1 HOT", "Bus row hot"),
        (Section::Dupes, "LIKELY DUPLICATES · 2", "Drop row 0  ↔  Keep row 0"),
        (Section::Orphans, "ORPHANS · 2", "Orphan row q"),
        (Section::Topics, "PAGES PER TOPIC · 3 TOPICS", "Topic row 0"),
    ] {
        drawn(&mut scene, &gpu);
        click_title(&mut scene, section);
        let made = drawn(&mut scene, &gpu);
        assert!(scene.section_folded(section), "{section:?}");
        assert!(made.iter().any(|s| s == folded_title), "{section:?}: {made:?}");
        assert!(!made.iter().any(|s| s == row_words), "{section:?}: its rows go");
        click_title(&mut scene, section);
        let made = drawn(&mut scene, &gpu);
        assert!(made.iter().any(|s| s == row_words), "{section:?}: open again");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folded section's rows aren't walked by ↑ ↓; the rows below move
/// up into the room.
#[test]
fn a_folded_sections_rows_arent_walked_and_the_rows_below_move_up() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = opened("fold-walk");
    let now = Instant::now();
    drawn(&mut scene, &gpu);
    let dupes_open = title_at(&scene, Section::Dupes);
    click_title(&mut scene, Section::Buses);
    drawn(&mut scene, &gpu);
    let dupes_folded = title_at(&scene, Section::Dupes);
    assert!(dupes_folded.y < dupes_open.y - 2.0 * 28.0, "the rows below move up into the room ({} → {})", dupes_open.y, dupes_folded.y);
    // ↓ from the folded title goes straight on to the next title.
    assert_eq!(scene.health_row(), Some(Row::Head(Section::Buses)));
    scene.health_key(&named(NamedKey::ArrowDown), false, false, false, now);
    assert_eq!(scene.health_row(), Some(Row::Head(Section::Dupes)), "the buses' rows are skipped");
    // ↑ from the next section's first row: its title, then the folded one.
    scene.health_key(&named(NamedKey::ArrowDown), false, false, false, now);
    assert_eq!(scene.health_row(), Some(Row::Dupe(0)));
    scene.health_key(&named(NamedKey::ArrowUp), false, false, false, now);
    scene.health_key(&named(NamedKey::ArrowUp), false, false, false, now);
    assert_eq!(scene.health_row(), Some(Row::Head(Section::Buses)));
    // Walking all the way down never lands on a bus.
    let mut seen = Vec::new();
    for _ in 0..30 {
        scene.health_key(&named(NamedKey::ArrowDown), false, false, false, now);
        seen.push(scene.health_row());
    }
    assert!(!seen.iter().any(|r| matches!(r, Some(Row::Bus(_)))), "{seen:?}");
    // A title names no page: the map stays where it was.
    let focus = scene.focus.clone();
    scene.health_choose(0, now);
    assert_eq!(scene.focus, focus, "a title doesn't move the map");
    // Opening HEALTH with the buses folded chooses the first page's row under an open section.
    scene.close_health();
    assert!(scene.open_health(now));
    assert!(matches!(scene.health_row(), Some(r) if !matches!(r, Row::Bus(_) | Row::Head(_))), "{:?}", scene.health_row());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each section's state is kept in settings and survives a restart;
/// the defaults are all open, so today's shots draw as before.
#[test]
fn each_fold_is_kept_in_settings_and_survives_a_restart() {
    let (mut scene, dir) = opened("fold-kept");
    assert!(Section::ALL.iter().all(|s| !scene.section_folded(*s)), "all open by default");
    assert!(!scene.settings.folded.is(Fold::Board));
    scene.health_fold(Section::Orphans);
    scene.health_fold(Section::Topics);
    scene.toggle_board_fold();
    let kept = crate::settings::read(&scene.settings_file, &scene.pulse_file);
    assert!(kept.folded.is(Fold::Orphans) && kept.folded.is(Fold::Topics) && kept.folded.is(Fold::Board), "written to the settings file");
    assert!(!kept.folded.is(Fold::Buses) && !kept.folded.is(Fold::Dupes));
    assert!(std::fs::read_to_string(&scene.settings_file).unwrap().contains("folded: orphans, topics, board\n"));
    // A restart: a new window reads the file, as the window does.
    let mut fresh = Scene::new(dir.to_path_buf());
    fresh.settings = crate::settings::read(&scene.settings_file, &scene.pulse_file);
    fresh.resize(2560.0, 1400.0, 1.0);
    assert!(fresh.open_health(Instant::now()));
    assert!(fresh.section_folded(Section::Orphans) && fresh.section_folded(Section::Topics) && !fresh.section_folded(Section::Buses));
    assert!(fresh.health_rows().iter().all(|r| !matches!(r, Row::Orphan(_) | Row::Topic(_))), "folded after the restart");
    fresh.close_health();
    assert!(fresh.board_collapsed(), "What's running stays folded after the restart");
    // Opened again: kept open.
    scene.health_fold(Section::Orphans);
    assert!(!crate::settings::read(&scene.settings_file, &scene.pulse_file).folded.is(Fold::Orphans));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What's running on the board folds too: a click on its title (or
/// Tab from the notes, then Space) folds it to one line, and a folded
/// What's running still says in words when an agent is running.
#[test]
fn whats_running_folds_and_still_says_an_agent_is_running() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("fold-board");
    let now = Instant::now();
    scene.resize(2560.0, 1400.0, 1.0);
    scene.board.agents.cards.push(running_card("run-1"));
    scene.relayout();
    let before = scene.layout.clone();
    let made = drawn(&mut scene, &gpu);
    assert!(made.iter().any(|s| s.eq_ignore_ascii_case("WHAT'S RUNNING · 1 OF 3 CORES")), "open: the title as before: {made:?}");
    // (Any case: Silicon rig sets its keys' words in sentence case.)
    assert!(made.iter().any(|s| s == "▾") && made.iter().any(|s| s.eq_ignore_ascii_case("SPACE")), "▾ and its key");
    // A click on the title folds it to one line.
    let title = scene.buttons.iter().find(|(_, b)| *b == crate::scene::Button::BoardFold).map(|(r, _)| *r).expect("the title is a button");
    scene.click(title.x + title.w / 2.0, title.y + title.h / 2.0, now);
    assert!(scene.board_collapsed());
    assert_eq!(scene.layout.board.h, crate::plex::BOARD_COLLAPSED_H, "the title, then DONE, sync and review");
    assert_eq!(scene.layout.board.bottom(), before.board.bottom(), "at the column's foot");
    let desk = scene.layout.desk.expect("This link");
    assert_eq!(desk.bottom(), scene.layout.board.y, "This link moves down into the room");
    assert_eq!(scene.layout.notes.y, before.notes.y, "the notes start where they did, and take the room");
    assert!(scene.layout.notes.h > before.notes.h);
    assert_eq!((scene.layout.die, scene.layout.side, scene.layout.head, scene.layout.panel), (before.die, before.side, before.head, before.panel), "nothing else moves");
    let made = drawn(&mut scene, &gpu);
    assert!(made.iter().any(|s| s.eq_ignore_ascii_case("WHAT'S RUNNING · 1 RUNNING · EXPAND")), "a running agent says so in words: {made:?}");
    assert!(made.iter().any(|s| s == "▸"));
    assert!(!made.iter().any(|s| s.starts_with("Reading:")), "its cards go");
    // Only the cards fold: DONE, sync and review stay, so a failed sync
    // or notes save never hides behind the fold.
    let joined = made.join(" | ").to_uppercase();
    assert!(joined.contains("DONE"), "DONE stays: {joined}");
    assert!(joined.contains("SYNC"), "sync stays: {joined}");
    assert!(joined.contains("REVIEW"), "review stays: {joined}");
    // Nothing running: says so.
    scene.board.agents.cards.clear();
    let made = drawn(&mut scene, &gpu);
    assert!(made.iter().any(|s| s.eq_ignore_ascii_case("WHAT'S RUNNING · NOTHING RUNNING")), "{made:?}");
    scene.board.agents.cards.push(running_card("run-1"));
    scene.relayout();
    // By key: Tab to the notes, Tab to the title, Space opens it.
    assert!(scene.keys_to_notes());
    assert!(scene.reading_key(&named(NamedKey::Tab), false, false, now));
    assert!(scene.board_has_keys() && !scene.notes_have_keys(), "Tab reaches What's running's title");
    // The bar says its keys, as caps that do what the keys do.
    let caps: Vec<String> = scene.bar_groups().iter().flat_map(|g| g.items.iter()).filter_map(|i| match i {
        crate::scene::bar::Item::Btn(b) => b.keys.first().cloned(),
        _ => None,
    }).collect();
    assert_eq!(caps, ["Space", "Tab", "Esc"], "the board's caps");
    assert!(scene.board_key(&letter(" "), false, false));
    assert!(!scene.board_collapsed(), "Space opens it");
    assert_eq!(scene.layout.board, before.board, "the board back exactly");
    assert_eq!((scene.layout.notes, scene.layout.desk), (before.notes, before.desk));
    assert!(scene.board_key(&letter(" "), false, false));
    assert!(scene.board_collapsed(), "Space folds it");
    assert!(scene.board_key(&named(NamedKey::Escape), false, false));
    assert!(!scene.board_has_keys(), "Esc gives the map the keys");
    // Any other key goes back to the map, which takes it.
    scene.keys_to_notes();
    scene.reading_key(&named(NamedKey::Tab), false, false, now);
    assert!(!scene.board_key(&named(NamedKey::ArrowDown), false, false), "the map takes ↓");
    assert!(!scene.board_has_keys());
    // A click in the notes after Tab reached the title: the notes have
    // the keys, not the board (Space scrolls them, never folds).
    scene.keys_to_notes();
    scene.reading_key(&named(NamedKey::Tab), false, false, now);
    assert!(scene.board_has_keys());
    let notes = scene.layout.notes;
    scene.click(notes.x + notes.w / 2.0, notes.y + 40.0, now);
    assert!(scene.notes_have_keys() && !scene.board_has_keys(), "the click gave the notes the keys");
    // Another page: the keys go back to the map, the board's too.
    scene.keys_to_notes();
    scene.reading_key(&named(NamedKey::Tab), false, false, now);
    assert!(scene.board_has_keys());
    scene.go("warm", now, false);
    assert!(!scene.board_has_keys(), "another page: the map has the keys");
    scene.go(crate::graph::ROOT, now, false);
    // HEALTH folds it its own way (and its title can't take the keys).
    assert!(scene.open_health(now));
    assert!(!scene.board_collapsed() && scene.board_folded());
    let made = drawn(&mut scene, &gpu);
    assert!(made.iter().any(|s| s.eq_ignore_ascii_case("1 RUNNING · EXPAND")), "HEALTH's one line, as before: {made:?}");
    scene.close_health();
    assert!(scene.board_collapsed(), "Esc: folded as the user left it");
    // A small window's board has no title: it never folds there.
    scene.resize(560.0, 480.0, 1.0);
    assert!(!scene.board_collapsed());
    assert_eq!(scene.layout.board.h, crate::plex::narrow_board_h(480.0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn root_library_is_exempt_from_runs_hot_while_non_root_still_runs_hot() {
    let dir = delve::testdir::TestDir::new("root-hot-exempt");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for i in 0..12 {
        std::fs::write(
            dir.join(format!("pages/top{i}.md")),
            format!("---\ntitle: Top {i}\nparents:\n  - library\n---\nText.\n"),
        )
        .unwrap();
    }
    std::fs::write(dir.join("pages/hot.md"), "---\ntitle: Hot Page\nparents:\n  - top0\n---\nText.\n").unwrap();
    for i in 0..10 {
        std::fs::write(
            dir.join(format!("pages/kid{i}.md")),
            format!("---\ntitle: Kid {i}\nparents:\n  - hot\n---\nText.\n"),
        )
        .unwrap();
    }
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.resize(1440.0, 900.0, 1.0);
    scene.dry = Some(Default::default());
    let now = Instant::now();

    scene.go(crate::graph::ROOT, now, false);
    assert_eq!(scene.runs_hot(), None, "root library with 12 children must not run hot");
    assert_eq!(scene.children_trunk(now), scene.theme.bus_children, "root library children trunk stays copper");
    if let Some(gpu) = gpu() {
        let made = drawn(&mut scene, &gpu);
        assert!(
            !made.iter().any(|s| s.to_lowercase().contains("runs hot")),
            "root library must not draw Runs hot badge: {made:?}"
        );
    }

    scene.go("hot", now, false);
    assert_eq!(scene.runs_hot(), Some(10), "non-root page with 10 children still runs hot");
    assert_eq!(scene.children_trunk(now), scene.theme.hot, "non-root hot bus trunk draws hot");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 9.5b: strays under a work, MORE BELOW, marks and batch triage ----

/// A library with `n` strays under a topic ("Stray claim 00", …), a claim
/// under a work (placed, by rule) and a page linking to the first stray.
fn many_strays(name: &str, n: usize) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = scene(name);
    let page = |title: &str, extra: &str| format!("---\ntitle: {title}\n{extra}---\nText.\n");
    std::fs::write(dir.join("pages/song.md"), page("A song", "kind: work\nparents:\n  - topic\n")).unwrap();
    std::fs::write(dir.join("pages/in-song.md"), page("A line in the song", "kind: claim\nparents:\n  - song\n")).unwrap();
    for i in 0..n {
        std::fs::write(dir.join(format!("pages/s{i:02}.md")), page(&format!("Stray claim {i:02}"), "kind: claim\nparents:\n  - topic\n")).unwrap();
    }
    std::fs::write(dir.join("pages/ref.md"), page("Cites the first stray", "parents:\n  - s00\n")).unwrap();
    scene.reload();
    (scene, dir)
}

fn on_strays(scene: &mut Scene) {
    let now = Instant::now();
    assert!(scene.open_health(now));
    scene.health_key(&letter("s"), false, false, false, now);
    assert_eq!(scene.health.as_ref().unwrap().screen, Screen::Strays);
}

fn key(scene: &mut Scene, k: Key) {
    scene.health_key(&k, false, false, false, Instant::now());
}

fn frame_of(scene: &mut Scene, gpu: &crate::gpu::Gpu) -> Vec<crate::gpu::Quad> {
    scene.made.clear();
    scene.buttons.clear();
    scene.frame(gpu, Instant::now())
}

/// A quad as it shows: its box inside its clip (left, top, right,
/// bottom), or None when nothing of it shows.
fn shows(q: &crate::gpu::Quad) -> Option<[f32; 4]> {
    if q.camera != 0 || q.segment.is_some() {
        return None;
    }
    let [x, y, w, h] = q.rect;
    let (mut l, mut t, mut r, mut b) = (x, y, x + w, y + h);
    if let Some([cx, cy, cw, ch]) = q.clip {
        (l, t, r, b) = (l.max(cx), t.max(cy), r.min(cx + cw), b.min(cy + ch));
    }
    (r - l > 0.01 && b - t > 0.01).then_some([l, t, r, b])
}

/// MORE BELOW's plate (the bench box behind its words) inside `r`.
fn more_below_plate(scene: &Scene, quads: &[crate::gpu::Quad], r: Rect) -> Option<[f32; 4]> {
    let bench = crate::gpu::Quad::solid(0.0, 0.0, 0.0, 0.0, scene.theme.bench, 1.0).tint;
    quads
        .iter()
        .filter(|q| q.picture.is_none() && q.tint == bench)
        .filter_map(shows)
        // Only its words wide (a full-width bench box is something else).
        .filter(|e| e[3] - e[1] < 40.0 && e[2] - e[0] < r.w * 0.6 && e[0] >= r.x - 0.5 && e[2] <= r.right() + 0.5 && e[1] > r.y + 30.0)
        .max_by(|a, b| a[1].total_cmp(&b[1]))
}

/// Nothing drawn in the list (below the head, above the plate's foot)
/// reaches below `limit`, beside the plate or under it; the plate and its
/// words are the only things there.
fn nothing_under_more_below(quads: &[crate::gpu::Quad], r: Rect, plate: [f32; 4], limit: f32, what: &str) {
    for q in quads {
        let Some(e) = shows(q) else { continue };
        let inside = |e: [f32; 4]| e[0] >= plate[0] - 0.5 && e[2] <= plate[2] + 0.5 && e[1] >= plate[1] - 0.5 && e[3] <= plate[3] + 0.5;
        if e == plate || inside(e) || e[2] <= r.x || e[0] >= r.right() {
            continue;
        }
        // The pane's ground and head start above the list; the rule and
        // the foot start at or under the plate's foot.
        if e[1] < r.y + 30.0 || e[1] >= plate[3] - 0.5 {
            continue;
        }
        assert!(e[3] <= limit + 0.5, "{what}: a quad in the list reaches {} under MORE BELOW's top {limit} ({e:?}, plate {plate:?})", e[3]);
    }
}

/// Scrolls the pane through its list, a few pixels at a time, and checks
/// every frame where MORE BELOW shows: nothing in the list under it, and
/// a row is a button only where it shows whole above it.
fn scroll_and_check(scene: &mut Scene, gpu: &crate::gpu::Gpu, what: &str) -> usize {
    frame_of(scene, gpu);
    let max = scene.health.as_ref().unwrap().scroll_max;
    assert!(max > 0.0, "{what}: the list must scroll for this test");
    let mut checked = 0;
    let mut at = 0.0;
    while at < max - 1.0 {
        {
            let pane = scene.health.as_mut().unwrap();
            pane.scroll = at;
            pane.follow = false;
        }
        let quads = frame_of(scene, gpu);
        let r = scene.health_rect().unwrap();
        let shown_to = scene.health.as_ref().unwrap().shown_to;
        let plate = more_below_plate(scene, &quads, r).unwrap_or_else(|| panic!("{what}: MORE BELOW at scroll {at}"));
        assert!((plate[1] - shown_to).abs() < 4.0, "{what}: shown_to {shown_to} is MORE BELOW's top {plate:?}");
        nothing_under_more_below(&quads, r, plate, shown_to, &format!("{what} at scroll {at}"));
        for (b, button) in &scene.buttons {
            if matches!(button, crate::scene::Button::HealthRow(_)) {
                assert!(b.bottom() <= shown_to + 0.5, "{what} at scroll {at}: {button:?} is a button under MORE BELOW ({} > {shown_to})", b.bottom());
            }
        }
        checked += 1;
        at += 7.0;
    }
    checked
}

/// The usability audit's live bug (Part 1 #7): the last row drew through
/// MORE BELOW. Rows are cut at its top across the list's whole width,
/// and are buttons only where they show whole above it.
#[test]
fn no_stray_row_draws_through_more_below() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = many_strays("more-below", 40);
    on_strays(&mut scene);
    assert!(scroll_and_check(&mut scene, &gpu, "strays") > 3);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_health_or_dupes_row_draws_through_more_below() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("more-below-health");
    scene.resize(1440.0, 700.0, 1.0);
    assert!(scene.open_health(Instant::now()));
    fill(&mut scene);
    {
        let r = &mut scene.health.as_mut().unwrap().report;
        let named = |id: &str, title: &str| health::Named { id: id.into(), title: title.into() };
        r.topics = (0..30).map(|i| health::Topic { page: named("topic", &format!("Topic row {i}")), pages: 90 - i }).collect();
        r.dupes = (0..30).map(|i| health::Dupe { keep: named("alpha", &format!("Keep row {i}")), drop: named("beta", &format!("Drop row {i}")), why: vec!["same title".into()], score: 0.9 }).collect();
    }
    assert!(scroll_and_check(&mut scene, &gpu, "health") > 3);
    scene.health_screen(Screen::Dupes, Instant::now());
    assert!(scroll_and_check(&mut scene, &gpu, "dupes") > 3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The merge screen's body is cut at its MORE BELOW plate's top too.
#[test]
fn the_merge_screen_draws_nothing_through_more_below() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("more-below-merge");
    let sources: String = (0..12).map(|i| format!("  - A long source citation number {i}, Some Press 19{i:02}\n")).collect();
    std::fs::write(dir.join("pages/keep.md"), format!("---\ntitle: Keep\nkind: claim\nsources:\n{sources}parents:\n  - topic\n---\nKeep.\n")).unwrap();
    std::fs::write(dir.join("pages/drop.md"), format!("---\ntitle: Drop with a title long enough to wrap across the card more than once at this width\nkind: claim\nmerge: agent: keep\nsources:\n{sources}parents:\n  - topic\n---\nDrop.\n")).unwrap();
    scene.resize(1440.0, 560.0, 1.0);
    scene.reload();
    scene.start_review();
    let at = scene.review_rows().iter().position(|r| r.merge).expect("a merge row");
    scene.find.as_mut().unwrap().chosen = at;
    frame_of(&mut scene, &gpu);
    let mut checked = 0;
    for step in 0..60 {
        scene.merge_scroll.1 = step as f32 * 7.0;
        if scene.merge_scroll.1 >= scene.merge_scroll.2 - 1.0 {
            break;
        }
        let quads = frame_of(&mut scene, &gpu);
        let r = scene.layout.notes;
        let plate = more_below_plate(&scene, &quads, r).expect("MORE BELOW over the merge screen");
        nothing_under_more_below(&quads, r, plate, plate[1], &format!("merge at {}", scene.merge_scroll.1));
        checked += 1;
    }
    assert!(checked > 2, "the merge screen must scroll for this test ({checked})");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every stray can be seen whole: at 560×480 the last one, chosen,
/// scrolls clear and is a button.
#[test]
fn the_last_stray_shows_whole_in_the_small_box() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = many_strays("last-whole", 40);
    scene.resize(560.0, 480.0, 1.0);
    on_strays(&mut scene);
    let last = scene.health_rows().len() - 1;
    scene.health_choose(last, Instant::now());
    frame_of(&mut scene, &gpu);
    frame_of(&mut scene, &gpu);
    let shown_to = scene.health.as_ref().unwrap().shown_to;
    let b = scene.buttons.iter().find(|(_, b)| matches!(b, crate::scene::Button::HealthRow(n) if *n == last)).map(|(r, _)| *r);
    let b = b.expect("the last stray is a button, shown whole");
    assert!(b.bottom() <= shown_to + 0.5);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The head as drawn.
fn head_drawn(scene: &mut Scene, gpu: &crate::gpu::Gpu) -> String {
    frame_of(scene, gpu);
    scene.made.iter().find(|s| s.starts_with("HEALTH")).cloned().unwrap_or_default()
}

/// The bright marks drawn inside row `at`'s button.
fn marks_in_row(scene: &mut Scene, gpu: &crate::gpu::Gpu, at: usize) -> usize {
    let quads = frame_of(scene, gpu);
    let row = scene.buttons.iter().find(|(_, b)| matches!(b, crate::scene::Button::HealthRow(n) if *n == at)).map(|(r, _)| *r).expect("the row is a button");
    let bright = crate::gpu::Quad::solid(0.0, 0.0, 0.0, 0.0, scene.theme.ink_bright, 1.0).tint;
    quads
        .iter()
        .filter(|q| q.picture.is_none() && q.tint == bright)
        .filter_map(shows)
        .filter(|e| e[0] >= row.x && e[2] <= row.right() && e[1] >= row.y && e[3] <= row.bottom() && e[2] - e[0] <= 20.0)
        .count()
}

/// The user's pick, Dec 8 2026 ("multi-select"): Space marks a stray row (and
/// unmarks it); the row draws a mark and the head counts them. Marks
/// clear when the screen changes and when HEALTH closes. Space on a
/// section's title still folds it.
#[test]
fn space_marks_a_stray_and_the_head_counts_them() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = many_strays("marks", 6);
    on_strays(&mut scene);
    let count = scene.health.as_ref().unwrap().report.strays.len();
    assert_eq!(count, 8, "alpha, beta and six; the claim under the work isn't one");
    assert_eq!(head_drawn(&mut scene, &gpu), format!("HEALTH › STRAYS · {count}"));
    // (The chosen row's lit edge may be bright too: count against it.)
    let lit = marks_in_row(&mut scene, &gpu, 0);
    key(&mut scene, letter(" "));
    assert!(marks_in_row(&mut scene, &gpu, 0) > lit, "the marked row draws a mark");
    assert_eq!(marks_in_row(&mut scene, &gpu, 1), 0, "an unmarked row draws none");
    for _ in 0..2 {
        key(&mut scene, named(NamedKey::ArrowDown));
        key(&mut scene, letter(" "));
    }
    assert_eq!(head_drawn(&mut scene, &gpu), format!("HEALTH › STRAYS · {count} · 3 MARKED"));
    // Space again unmarks.
    key(&mut scene, letter(" "));
    assert_eq!(head_drawn(&mut scene, &gpu), format!("HEALTH › STRAYS · {count} · 2 MARKED"));
    assert!(marks_in_row(&mut scene, &gpu, 1) > 0, "row 1 stays marked");
    assert_eq!(marks_in_row(&mut scene, &gpu, 3), 0, "row 3 was never marked");
    assert_eq!(strays_now(&dir).len(), count, "marking writes nothing");
    // Marks clear when the screen changes…
    key(&mut scene, named(NamedKey::Backspace));
    key(&mut scene, letter("s"));
    assert_eq!(head_drawn(&mut scene, &gpu), format!("HEALTH › STRAYS · {count}"), "the screen changed: marks cleared");
    // …and when HEALTH closes.
    key(&mut scene, letter(" "));
    key(&mut scene, named(NamedKey::Escape));
    on_strays(&mut scene);
    assert_eq!(head_drawn(&mut scene, &gpu), format!("HEALTH › STRAYS · {count}"), "HEALTH closed: marks cleared");
    // Space on a section's title still folds it.
    key(&mut scene, named(NamedKey::Backspace));
    scene.health_choose(0, Instant::now());
    let Some(Row::Head(section)) = scene.health_row() else { panic!("HEALTH's first row is a title") };
    let was = scene.section_folded(section);
    key(&mut scene, letter(" "));
    assert_eq!(scene.section_folded(section), !was, "Space on a title folds or opens it");
    let _ = std::fs::remove_dir_all(&dir);
}

fn files_of(dir: &std::path::Path, ids: &[&str]) -> Vec<Option<String>> {
    ids.iter().map(|id| std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).ok()).collect()
}

/// Marks rows 2, 4 and 6 (s00, s02, s04: alpha and beta come first).
fn mark_three(scene: &mut Scene) -> Vec<String> {
    let mut ids = Vec::new();
    for at in [2, 4, 6] {
        scene.health_choose(at, Instant::now());
        ids.push(scene.health.as_ref().unwrap().report.strays[at].id.clone());
        key(scene, letter(" "));
    }
    ids
}

/// F with rows marked: every marked page gets `stray: fine` in one
/// change; one Ctrl+Z puts every file back byte for byte. After it, F
/// acts on the chosen row only, as before.
#[test]
fn f_on_marks_is_fine_here_for_each_in_one_change() {
    let (mut scene, dir) = many_strays("batch-fine", 6);
    on_strays(&mut scene);
    let ids = mark_three(&mut scene);
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let before = files_of(&dir, &ids);
    let undo_before = scene.undo.len();
    key(&mut scene, letter("f"));
    for id in &ids {
        assert!(std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap().contains("stray: fine"), "{id}");
        assert!(!strays_now(&dir).iter().any(|s| s == id), "{id} left the list");
        assert!(scene.health.as_ref().unwrap().report.strays.iter().all(|n| n.id != *id), "{id} left the pane's list");
    }
    assert_eq!(scene.undo.len(), undo_before + 1, "one change");
    assert!(said(&scene).contains("3 strays"), "Just changed says how many: {}", said(&scene));
    scene.health_key(&letter("z"), true, false, false, Instant::now());
    assert_eq!(files_of(&dir, &ids), before, "one Ctrl+Z puts every file back byte for byte");
    assert_eq!(strays_now(&dir).len(), 8, "the rows return");
    // Marks cleared after the batch: F now acts on the chosen row only.
    scene.health_choose(0, Instant::now());
    let chosen = scene.health.as_ref().map(|p| p.report.strays[0].id.clone()).unwrap();
    key(&mut scene, letter("f"));
    assert_eq!(strays_now(&dir).len(), 7, "nothing marked: F takes the chosen row only");
    assert!(!strays_now(&dir).contains(&chosen));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Del with rows marked asks first (writing nothing); a second Del
/// archives every marked page in one change, links to them taken out;
/// any other key between calls the ask off; one Ctrl+Z puts it all back.
#[test]
fn del_on_marks_asks_then_archives_each_in_one_change() {
    let (mut scene, dir) = many_strays("batch-del", 6);
    on_strays(&mut scene);
    let ids = mark_three(&mut scene);
    assert!(ids.iter().any(|i| i == "s00"), "s00, which `ref` links to, is marked: {ids:?}");
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let before = files_of(&dir, &ids);
    let ref_before = std::fs::read_to_string(dir.join("pages/ref.md")).unwrap();
    key(&mut scene, named(NamedKey::Delete));
    assert_eq!(files_of(&dir, &ids), before, "the first Del writes nothing");
    assert!(said(&scene).contains("Del again archives 3 strays"), "it says what the second press does: {}", said(&scene));
    // Another key calls it off: the next Del asks again.
    key(&mut scene, named(NamedKey::ArrowDown));
    key(&mut scene, named(NamedKey::Delete));
    assert_eq!(files_of(&dir, &ids), before, "asked again: still nothing written");
    assert!(said(&scene).contains("Del again archives 3 strays"), "{}", said(&scene));
    let undo_before = scene.undo.len();
    key(&mut scene, named(NamedKey::Delete));
    for id in &ids {
        assert!(!dir.join(format!("pages/{id}.md")).exists() && dir.join(format!("archives/{id}.md")).exists(), "{id} archived");
    }
    assert!(!std::fs::read_to_string(dir.join("pages/ref.md")).unwrap().contains("s00"), "the link to it is taken out");
    assert_eq!(scene.undo.len(), undo_before + 1, "one change");
    assert_eq!(scene.health.as_ref().unwrap().report.strays.len(), 5);
    scene.health_key(&letter("z"), true, false, false, Instant::now());
    assert_eq!(files_of(&dir, &ids), before, "every page back");
    assert_eq!(std::fs::read_to_string(dir.join("pages/ref.md")).unwrap(), ref_before, "every link back");
    for id in &ids {
        assert!(!dir.join(format!("archives/{id}.md")).exists(), "{id} out of the archive");
    }
    assert_eq!(strays_now(&dir).len(), 8);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Ctrl+N with marks places nothing: one stray at a time.
#[test]
fn ctrl_n_with_marks_writes_nothing_and_says_one_at_a_time() {
    let (mut scene, dir) = many_strays("batch-place", 6);
    on_strays(&mut scene);
    mark_three(&mut scene);
    scene.health_key(&letter("n"), true, false, false, Instant::now());
    assert!(scene.find.is_none(), "no add box");
    assert!(said(&scene).contains("one stray at a time"), "{}", said(&scene));
    assert_eq!(strays_now(&dir).len(), 8);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The docs say the rule (a question or a work above) and the keys.
#[test]
fn the_docs_say_the_strays_rule_and_the_batch_keys() {
    let guide = include_str!("../../../GUIDE.md");
    if guide.to_lowercase().contains("stray") {
        assert!(guide.contains("a question or a work"), "GUIDE.md's strays mention says the rule");
    }
    let cli = include_str!("../../../docs/reference/agents-and-cli.md");
    let strays = cli.lines().find(|l| l.contains("**Strays (S in HEALTH):**")).expect("the Strays bullet");
    for words in ["a question or a work", "**Space**", "marked"] {
        assert!(strays.contains(words), "the Strays bullet says {words}");
    }
    let command = cli.lines().find(|l| l.contains("**`delve strays [--json]`**")).expect("delve strays");
    assert!(command.contains("no question or work above them"), "delve strays says the rule");
    assert!(cli.contains("--health-marks"), "the shot flag is in the shot list");
    let format = include_str!("../../../FORMAT.md");
    let fine = format.lines().find(|l| l.contains("**stray: fine**")).expect("FORMAT.md's stray: fine line");
    assert!(fine.contains("a question or a work"), "FORMAT.md's stray: fine line says the rule");
}

// ---- 9.5b review round 1 (Dec 8 2026) ----

/// Del's ask on the marks lasts as long as a single row's (`SAID_FOR`):
/// a second Del after it only asks again.
#[test]
fn a_late_second_del_on_marks_only_asks_again() {
    let (mut scene, dir) = many_strays("batch-del-late", 6);
    on_strays(&mut scene);
    let ids = mark_three(&mut scene);
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let before = files_of(&dir, &ids);
    let t0 = Instant::now();
    scene.health_key(&named(NamedKey::Delete), false, false, false, t0);
    scene.health_key(&named(NamedKey::Delete), false, false, false, t0 + std::time::Duration::from_secs(60));
    assert_eq!(files_of(&dir, &ids), before, "a minute later the second Del only asks");
    assert!(said(&scene).contains("Del again archives 3 strays"), "{}", said(&scene));
    scene.health_key(&named(NamedKey::Delete), false, false, false, t0 + std::time::Duration::from_secs(61));
    assert!(!dir.join(format!("pages/{}.md", ids[0])).exists(), "a prompt second Del archives");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Only a plain Del archives from STRAYS: ⇧Del or Ctrl+Del, held or
/// pressed twice, writes nothing (9.5b merge review).
#[test]
fn only_a_plain_del_archives_strays() {
    let (mut scene, dir) = many_strays("batch-del-mods", 6);
    on_strays(&mut scene);
    let ids = mark_three(&mut scene);
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let before = files_of(&dir, &ids);
    for (ctrl, shift) in [(false, true), (true, false)] {
        for _ in 0..3 {
            scene.health_key(&named(NamedKey::Delete), ctrl, shift, false, Instant::now());
        }
    }
    assert_eq!(files_of(&dir, &ids), before, "no modified Del archives");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The bar's Del cap, clicked twice with rows marked, asks then archives
/// them, as Del pressed twice does (Gemini's 9.5b review: the press on the
/// cap called the ask off before the cap fired).
#[test]
fn clicking_the_del_cap_twice_archives_the_marked_strays() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = many_strays("batch-del-cap", 6);
    on_strays(&mut scene);
    let ids = mark_three(&mut scene);
    scene.frame(&gpu, Instant::now());
    let del = |c: &&crate::scene::caps::Placed| c.chord.as_ref().is_some_and(|ch| matches!(ch.key, Key::Named(NamedKey::Delete)) && !ch.ctrl && !ch.shift && !ch.alt);
    let cap = scene.caps.iter().find(del).map(|c| c.rect).expect("STRAYS' bar has a Del cap");
    let (x, y) = ((cap.x + cap.w / 2.0) * scene.scale, (cap.y + cap.h / 2.0) * scene.scale);
    for _ in 0..2 {
        assert!(scene.cap_press(x, y), "the press is the cap's");
        let crate::scene::caps::Release::Fire(fire) = scene.cap_release(x, y) else { panic!("the Del cap fires") };
        let chord = fire.chord.expect("the cap fires its key");
        // The window sends the cap's key on as a key press.
        scene.health_key(&chord.key, chord.ctrl, chord.shift, chord.alt, Instant::now());
    }
    for id in &ids {
        assert!(!dir.join(format!("pages/{id}.md")).exists(), "{id} archived by the second click: {}", said(&scene));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A batch whose rollback fails says which pages stayed changed, never
/// "nothing was changed".
#[test]
fn a_failed_rollback_names_the_pages_left_changed() {
    use std::os::unix::fs::PermissionsExt;
    let (mut scene, dir) = many_strays("batch-rollback", 6);
    on_strays(&mut scene);
    let ids = mark_three(&mut scene);
    let first = ids[0].clone();
    let pages = dir.join("pages");
    let calls = std::cell::Cell::new(0);
    scene.strays_batch(
        Instant::now(),
        |scene, id| {
            calls.set(calls.get() + 1);
            if calls.get() > 1 {
                return Err("can't write the second".into());
            }
            let change = write::mark_stray_fine(&scene.graph, id)?;
            // The folder turns read-only: putting the first back fails.
            std::fs::set_permissions(&pages, std::fs::Permissions::from_mode(0o555)).unwrap();
            Ok(change)
        },
        |n| format!("{n}"),
    );
    std::fs::set_permissions(&pages, std::fs::Permissions::from_mode(0o755)).unwrap();
    let text = said(&scene);
    assert!(!text.contains("nothing was changed"), "the rollback failed, so something was: {text}");
    let title = scene.graph.get(&first).map(|t| t.title.clone()).unwrap_or(first.clone());
    assert!(text.contains(&title), "names the page left changed ({title}): {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The window keeps no report (brief health-shot-scan, Dec 10 2026): each
/// Ctrl+G scans the pages as they are then, so a page gone since the last
/// open is gone from the counts. Only shots reuse a scan.
#[test]
fn the_window_scans_on_every_open() {
    let (mut scene, dir) = scene("every-open");
    let now = Instant::now();
    assert!(scene.open_health(now));
    let before = scene.health.as_ref().unwrap().report.pages;
    scene.close_health();
    scene.graph.thoughts.remove("alpha");
    assert!(scene.open_health(now));
    assert_eq!(scene.health.as_ref().unwrap().report.pages, before - 1, "a fresh scan, not a stored report");
    let _ = std::fs::remove_dir_all(&dir);
}
