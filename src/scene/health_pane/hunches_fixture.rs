//! HEALTH › HUNCHES' test fixture, shared by its screen's tests
//! (`hunches_tests.rs`) and its keys' (`hunches_act_tests.rs`): the
//! library and runs folder, a scene on them, and the key helpers.

use std::time::Instant;

use winit::keyboard::{Key, NamedKey, SmolStr};

use super::hunches::{List, Source};
use super::*;
use delve::hunches::fixture::{followup, refused, request, run};
use delve::testdir::TestDir;

/// Dec 6 and Dec 2 2026, at noon UTC (the same day anywhere near).
pub(super) const DEC_6: u64 = 1_796_558_400;
pub(super) const DEC_2: u64 = 1_796_212_800;
pub(super) const NEW: &str = "1796558400-new";
pub(super) const OLD: &str = "1796212800-old";

/// A library with two hunch pages and two others, and a runs folder:
///
/// - `NEW` (Dec 6, focus "focus"): 1 a run-sorted could-be on "about"
///   with settles; 2 an old could-be ("unread") with no page, so the
///   run's; 3 an old no-record; 4 a run-sorted ruled-out on "about";
///   5 a could-be the saved file drops; 6 a could-be the saved file
///   sorts ruled out.
/// - `OLD` (Dec 2, by its name; no request, so no page): 1 an old
///   could-be ("snippet").
///
/// Listed: ON THE MAP Hunch A, Hunch B; COULD BE TRUE new:1, new:2,
/// old:1; NO RECORD new:3; RULED OUT new:4, new:6.
pub(super) fn library(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("hunches-screen-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let page = |title: &str, extra: &str| format!("---\ntitle: {title}\n{extra}---\nText.\n");
    for (id, text) in [
        ("topic", page("Topic", "parents:\n  - library\n")),
        ("hunch-a", page("Hunch A", "kind: hunch\nsettles: A papers\nparents:\n  - topic\n")),
        ("hunch-b", page("Hunch B", "kind: hunch\nparents:\n  - topic\n")),
        ("about", page("About", "parents:\n  - topic\n")),
        ("focus", page("Focus", "parents:\n  - topic\n")),
    ] {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    let runs = dir.join("runs");
    std::fs::create_dir_all(&runs).unwrap();
    run(
        &runs,
        NEW,
        Some(&request("focus", DEC_6)),
        Some(&[
            &refused("Idea one", "could-be", Some("about"), Some("the ledger")),
            &followup("Refused link: Idea two -> unread book"),
            &followup("Refused tie: Idea three -> About. Rule: no record in it"),
            &refused("Idea four", "ruled-out", Some("about"), None),
            &followup("Refused link: Idea dropped -> unread"),
            &followup("Refused link: Idea moved -> unread"),
        ]),
    );
    run(&runs, OLD, None, Some(&[&followup("Refused link: Idea five -> snippet only")]));
    std::fs::create_dir_all(dir.join("state")).unwrap();
    std::fs::write(dir.join("state/hunches"), format!("{NEW}:5 drop\n{NEW}:6 sort ruled-out\n")).unwrap();
    dir
}

/// A scene on `dir`, its hunches read from the test's runs and saved file.
pub(super) fn scene_on(dir: &TestDir, w: f32, h: f32) -> Scene {
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.hunches.source = Source::new(dir.join("runs"), dir.join("state/hunches"));
    scene.resize(w, h, 1.0);
    scene.dry = Some(Default::default());
    scene
}

pub(super) fn scene(name: &str) -> (Scene, TestDir) {
    let dir = library(name);
    let scene = scene_on(&dir, 2560.0, 1400.0);
    (scene, dir)
}

pub(super) fn key_with(scene: &mut Scene, k: Key, shift: bool) {
    scene.health_key(&k, false, shift, false, Instant::now());
}

pub(super) fn key(scene: &mut Scene, k: Key) {
    key_with(scene, k, false);
}

/// Ctrl and the key, as Ctrl+Z.
pub(super) fn ctrl(scene: &mut Scene, k: Key) {
    scene.health_key(&k, true, false, false, Instant::now());
}

pub(super) fn named(k: NamedKey) -> Key {
    Key::Named(k)
}

pub(super) fn letter(c: &str) -> Key {
    Key::Character(SmolStr::new(c))
}

pub(super) fn said(scene: &Scene) -> String {
    scene.said.as_ref().map(|s| s.text.clone()).unwrap_or_default()
}

pub(super) fn screen(scene: &Scene) -> Screen {
    scene.health.as_ref().expect("HEALTH open").screen
}

pub(super) fn list(scene: &Scene) -> &List {
    &scene.health.as_ref().expect("HEALTH open").hunches
}

/// HEALTH open, then H.
pub(super) fn on_hunches(scene: &mut Scene) {
    assert!(scene.open_health(Instant::now()));
    key(scene, letter("h"));
    assert_eq!(screen(scene), Screen::Hunches);
}

/// Chooses `row` with ↑ ↓ from where the list is.
pub(super) fn walk_to(scene: &mut Scene, row: Row) {
    let at = scene.health_rows().iter().position(|r| *r == row).unwrap_or_else(|| panic!("{row:?} isn't a row: {:?}", scene.health_rows()));
    for _ in 0..40 {
        let now = scene.health_rows().iter().position(|r| Some(*r) == scene.health_row()).unwrap();
        match now.cmp(&at) {
            std::cmp::Ordering::Less => key(scene, named(NamedKey::ArrowDown)),
            std::cmp::Ordering::Greater => key(scene, named(NamedKey::ArrowUp)),
            std::cmp::Ordering::Equal => return,
        }
    }
    panic!("never reached {row:?}");
}

/// The index of the refusal with this text.
pub(super) fn refusal(scene: &Scene, text: &str) -> usize {
    list(scene).data.refusals.iter().position(|r| r.text.contains(text)).unwrap_or_else(|| panic!("no refusal {text}"))
}

pub(super) fn drawn(scene: &mut Scene, gpu: &crate::gpu::Gpu) -> Vec<crate::gpu::Quad> {
    scene.made.clear();
    scene.buttons.clear();
    scene.frame(gpu, Instant::now())
}

pub(super) fn put(scene: &Scene) -> Vec<String> {
    scene.made.put.borrow().clone()
}
