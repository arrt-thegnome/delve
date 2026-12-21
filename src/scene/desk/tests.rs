//! Step 7.6b-3b's This link tests: a crux link, from either end, draws a
//! line in the switches' place, lays out no label or stance switch, and
//! its keys refuse before writing. Built from `fixtures/sides-library`.

use super::*;
use delve_render::shared_gpu::test_gpu as gpu;

/// The fixture's question, its crux 1, and a plain child of it.
const Q: &str = "is-ai-as-god-talk-a-religion";
const CRUX: &str = "crux-story-shape";
const PLAIN: &str = "noble";
/// The line's start: the rest may be cut to the desk's width.
const LINE: &str = "Crux: it splits the question";
const SWITCHES: [&str; 7] = ["DOCUMENTED", "DISPUTED", "FALSE", "NO LABEL", "FOR", "NO STANCE", "AGAINST"];

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let to = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_dir(&path, &to);
        } else {
            std::fs::copy(&path, to).unwrap();
        }
    }
}

/// Every file in the library under `dir`, with its bytes (not Delve's own
/// `state/` and `agents/` there: showing every agent page saves a setting).
fn files(dir: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().is_some_and(|n| n == "state" || n == "agents") {
            continue;
        }
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
    out
}

/// The fixture, copied, at `w`x`h`.
fn scene(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    let dir = delve::testdir::TestDir::new(&format!("desk-crux-{name}"));
    copy_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/sides-library"), &dir);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.dry = Some(Default::default());
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(w, h, 1.0);
    (scene, dir)
}

/// Centred on `at` with `id` selected in `group`.
fn select(scene: &mut Scene, at: &str, group: Group, id: &str) {
    scene.go(at, Instant::now(), true);
    // (The cruxes are an agent's: show every agent page, so none is folded.)
    if !scene.list(group).iter().any(|n| n.id == id) {
        scene.toggle_agent_pages();
    }
    let index = scene.list(group).iter().position(|n| n.id == id).unwrap_or_else(|| panic!("{id} is in {at}'s {group:?}: {:?}", scene.list(group).iter().map(|n| n.id.clone()).collect::<Vec<_>>()));
    scene.selection = Selection::Cell(group, index);
}

/// Whether a drawn piece is `switch`'s word (in the labels' case, with an
/// agent's "(AGENT)" after it).
fn is_switch(drawn: &str, switch: &str) -> bool {
    let drawn = drawn.to_uppercase();
    drawn == switch || drawn.starts_with(&format!("{switch} ("))
}

/// What This link drew, and whether a label or stance switch was laid out.
fn desk(scene: &mut Scene, gpu: &Gpu) -> (Vec<String>, bool, bool) {
    scene.frame(gpu, Instant::now());
    let r = scene.layout.desk.expect("This link is drawn");
    scene.made.put.borrow_mut().clear();
    scene.buttons.clear();
    let _ = scene.desk_quads(gpu, r);
    let words = scene.made.put.borrow().clone();
    let label = scene.buttons.iter().any(|(_, b)| matches!(b, Button::Label(_)));
    let stance = scene.buttons.iter().any(|(_, b)| matches!(b, Button::Stance(_)));
    (words, label, stance)
}

fn assert_crux_desk(scene: &mut Scene, gpu: &Gpu, what: &str) {
    let (words, label, stance) = desk(scene, gpu);
    assert!(words.iter().any(|w| w.starts_with(LINE)), "{what}: the crux line is drawn: {words:?}");
    for switch in SWITCHES {
        assert!(!words.iter().any(|w| is_switch(w, switch)), "{what}: no {switch} switch: {words:?}");
    }
    assert!(!label && !stance, "{what}: no label ({label}) or stance ({stance}) hit rect");
}

/// Tests 1 and 2: crux 1 selected under its question, and the question
/// selected above crux 1, draw the crux line and no switch, at 2560×1400
/// and 560×480 (where This link is drawn).
#[test]
fn this_link_on_a_crux_draws_its_line_and_no_switch() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        let (mut scene, _dir) = scene(&format!("line-{w}"), w, h);
        scene.frame(&gpu, Instant::now());
        if scene.layout.desk.is_none() {
            continue;
        }
        select(&mut scene, Q, Group::Children, CRUX);
        assert!(scene.list(Group::Children)[scene_index(&scene)].crux, "the link is a crux");
        assert_crux_desk(&mut scene, &gpu, &format!("crux under its question at {w}x{h}"));
        select(&mut scene, CRUX, Group::Parents, Q);
        assert_crux_desk(&mut scene, &gpu, &format!("the question above its crux at {w}x{h}"));
    }
}

fn scene_index(scene: &Scene) -> usize {
    match scene.selection {
        Selection::Cell(_, i) => i,
        _ => panic!("a cell is selected"),
    }
}

/// Test 3: a plain child under the same question still draws all seven
/// switches, with their hit rects.
#[test]
fn this_link_on_a_plain_child_keeps_its_switches() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("plain", 2560.0, 1400.0);
    select(&mut scene, Q, Group::Children, PLAIN);
    let (words, label, stance) = desk(&mut scene, &gpu);
    for switch in SWITCHES {
        assert!(words.iter().any(|w| is_switch(w, switch)), "the {switch} switch: {words:?}");
    }
    assert!(label && stance, "the switches' hit rects");
    assert!(!words.iter().any(|w| w.starts_with(LINE)), "no crux line: {words:?}");
}

/// Test 4: each label and stance key on a selected crux link, from either
/// end, says the crux line and leaves every file in the library as it was.
#[test]
fn label_and_stance_keys_refuse_on_a_crux_link() {
    let (mut scene, dir) = scene("keys", 2560.0, 1400.0);
    let before = files(&dir);
    type Press = fn(&mut Scene);
    let presses: [(&str, Press); 9] = [
        ("Ctrl+L", |s| s.cycle_label()),
        ("Ctrl+;", |s| s.cycle_stance()),
        ("DOCUMENTED", |s| s.set_selected_label(Label::Documented)),
        ("DISPUTED", |s| s.set_selected_label(Label::Disputed)),
        ("FALSE", |s| s.set_selected_label(Label::False)),
        ("NO LABEL", |s| s.set_selected_label(Label::None)),
        ("FOR", |s| s.set_selected_stance(Stance::For)),
        ("NO STANCE", |s| s.set_selected_stance(Stance::None)),
        ("AGAINST", |s| s.set_selected_stance(Stance::Against)),
    ];
    for (at, group, id) in [(Q, Group::Children, CRUX), (CRUX, Group::Parents, Q)] {
        for (what, press) in presses {
            select(&mut scene, at, group, id);
            scene.said = None;
            press(&mut scene);
            let said = scene.said_text().unwrap_or_default().to_string();
            assert!(said.starts_with(LINE), "{what} on {at}'s {group:?} {id} says the crux line: {said:?}");
            assert_eq!(files(&dir), before, "{what} on {at}'s {group:?} {id} changes no file");
        }
    }
}

/// Review (7.6b-3b): on a crux link, from either end, the map's `label` and
/// `for/against` caps are dimmed with the crux line, and the right-click
/// menu's Set label row carries it; on a plain child all stay live.
#[test]
fn a_crux_links_caps_and_menu_row_say_why() {
    let (mut scene, _dir) = scene("caps", 2560.0, 1400.0);
    let cap = |scene: &Scene, action: &str| -> super::bar::Btn {
        scene
            .map_groups()
            .into_iter()
            .flat_map(|g| g.items)
            .find_map(|i| match i {
                super::bar::Item::Btn(b) if b.action.as_deref() == Some(action) => Some(b),
                _ => None,
            })
            .unwrap_or_else(|| panic!("the {action} cap is in the bar"))
    };
    for (at, group, id) in [(Q, Group::Children, CRUX), (CRUX, Group::Parents, Q)] {
        select(&mut scene, at, group, id);
        for action in ["core.label", "core.stance"] {
            let b = cap(&scene, action);
            assert!(b.dim, "{action} on {at}'s {group:?} {id} is dimmed");
            assert_eq!(b.why.as_deref(), Some(CRUX_LINE), "{action}'s why on {at}'s {group:?} {id}");
        }
        scene.menu_for_selection(Instant::now());
        let rows = scene.menu_rows();
        let set = rows.iter().find(|r| r.words == "Set label").expect("Set label row");
        assert_eq!(set.why.as_deref(), Some(CRUX_LINE), "Set label's why on {at}'s {group:?} {id}");
        scene.menu = None;
    }
    select(&mut scene, Q, Group::Children, PLAIN);
    assert!(!cap(&scene, "core.label").dim && !cap(&scene, "core.stance").dim, "a plain child's caps stay live");
    scene.menu_for_selection(Instant::now());
    assert!(scene.menu_rows().iter().find(|r| r.words == "Set label").is_some_and(|r| r.why.is_none()), "a plain child's Set label is live");
}
