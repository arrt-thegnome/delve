//! The SETTLE IT plate (step 7.7b, part 3b): cases 6 to 9 of its brief, on
//! the notes as drawn (`scene.frame`).

use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use crate::gpu::Gpu;
use crate::scene::props::PropsField;
use crate::scene::tests::gpu;
use crate::scene::Scene;
use delve::testdir::TestDir;

const SETTLES: &str = "The harbour ledger for 1712 in full, and the letter book of its clerk";

/// A made-up library: a hunch with `settles:` and an agent's `model:`
/// ("plated"), one with neither ("bare"), one with `settles:` and no model
/// ("mine"), a crux with `settles:` under a question, and a claim with one.
/// `long` is the plated hunch's settles line (single-quoted in YAML, so
/// it holds no `'`).
fn library(name: &str, long: &str) -> TestDir {
    assert!(!long.contains('\''), "single-quoted as written");
    let dir = TestDir::new(&format!("settle-plate-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let quoted = format!("'{long}'");
    let page = |title: &str, extra: &str, text: &str| format!("---\ntitle: {title}\n{extra}---\n{text}\n");
    for (id, text) in [
        ("topic", page("Topic", "parents:\n  - library\n", "A topic.")),
        ("plated", page("Plated", &format!("kind: hunch\nfrom: agent\nmodel: claude/claude-opus-5-5\nsettles: {quoted}\nparents:\n  - topic\n"), "The hunch's own text.")),
        ("bare", page("Bare", "kind: hunch\nparents:\n  - topic\n", "Bare text.")),
        ("mine", page("Mine", "kind: hunch\nsettles: A letter book\nparents:\n  - topic\n", "Mine text.")),
        ("question", page("Question", "kind: question\nparents:\n  - topic\nchildren:\n  - crux | crux\n", "A question.")),
        ("crux", page("Crux", "kind: question\nsettles: The licence rolls\n", "A crux.")),
        ("claim", page("Claim", "kind: claim\nsettles: A stray line\nparents:\n  - topic\n", "A claim.")),
    ] {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

fn scene_on(dir: &TestDir, w: f32, h: f32) -> Scene {
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.resize(w, h, 1.0);
    scene.dry = Some(Default::default());
    scene
}

/// The notes' blocks as drawn, each its lines' text joined.
fn blocks(scene: &Scene) -> Vec<String> {
    let Some(notes) = scene.notes.as_ref() else { return Vec::new() };
    notes.pieces.iter().map(|p| p.lines.iter().map(|l| format!("{}{}", l.text, l.after)).collect::<String>().trim().to_string()).collect()
}

/// The map on `id`, one frame drawn: its notes' blocks.
fn drawn_on(scene: &mut Scene, gpu: &Gpu, id: &str) -> Vec<String> {
    scene.go(id, Instant::now(), true);
    scene.frame(gpu, Instant::now());
    blocks(scene)
}

fn at(blocks: &[String], words: &str) -> Option<usize> {
    blocks.iter().position(|b| b.contains(words))
}

fn plated(blocks: &[String]) -> bool {
    blocks.iter().any(|b| b == "Settle it")
}

/// Case 6: a hunch with `settles:` shows Settle it, Would settle it: with
/// its text, and Came from: (an agent's run with its model; you on a page
/// with no model), above the page's text.
#[test]
fn the_plate_says_what_settles_it_and_where_it_came_from() {
    let Some(gpu) = gpu() else { return };
    let dir = library("says", SETTLES);
    let mut scene = scene_on(&dir, 2560.0, 1400.0);
    let b = drawn_on(&mut scene, &gpu, "plated");
    let head = b.iter().position(|x| x == "Settle it").unwrap_or_else(|| panic!("the plate's head: {b:?}"));
    let would = at(&b, "Would settle it:").unwrap_or_else(|| panic!("{b:?}"));
    assert_eq!(b[would], format!("Would settle it: {SETTLES}"));
    let came = at(&b, "Came from:").unwrap_or_else(|| panic!("{b:?}"));
    assert_eq!(b[came], "Came from: an agent's run (opus 5.5)");
    let text = at(&b, "The hunch's own text.").unwrap_or_else(|| panic!("{b:?}"));
    assert!(head < would && would < came && came < text, "above the page's text: {b:?}");
    let b = drawn_on(&mut scene, &gpu, "mine");
    assert_eq!(at(&b, "Came from:").map(|i| b[i].as_str()), Some("Came from: you"), "{b:?}");
    assert_eq!(at(&b, "Would settle it:").map(|i| b[i].as_str()), Some("Would settle it: A letter book"), "{b:?}");
}

/// Case 7: a hunch with no `settles:` says nothing does yet. No plate on a
/// crux with `settles:`, on a claim, or on a hunch while HEALTH has the
/// notes' place; it shows again when HEALTH closes.
#[test]
fn no_settles_says_so_and_no_plate_elsewhere() {
    let Some(gpu) = gpu() else { return };
    let dir = library("where", SETTLES);
    let mut scene = scene_on(&dir, 2560.0, 1400.0);
    let b = drawn_on(&mut scene, &gpu, "bare");
    assert!(plated(&b), "{b:?}");
    assert!(b.iter().any(|x| x == "Would settle it: Nothing says yet · Ctrl+I writes it"), "{b:?}");
    for id in ["crux", "claim", "topic"] {
        let b = drawn_on(&mut scene, &gpu, id);
        assert!(!b.is_empty(), "{id}: the notes drew");
        assert!(!plated(&b) && at(&b, "Would settle it").is_none(), "{id}: no plate: {b:?}");
    }
    scene.notes = None;
    assert!(scene.open_health(Instant::now()));
    // (HEALTH took the map to its first row: back on the hunch, HEALTH open.)
    scene.go("plated", Instant::now(), true);
    assert!(scene.health.is_some());
    scene.frame(&gpu, Instant::now());
    assert!(!plated(&blocks(&scene)), "HEALTH has the notes' place");
    scene.close_health();
    scene.frame(&gpu, Instant::now());
    assert!(plated(&blocks(&scene)), "back when HEALTH closes");
}

/// Case 8: the plate follows the page: after `settles:` is saved from
/// Properties, and after the page's file changes on disk and is read
/// again, the next frame draws the new text.
#[test]
fn the_plate_follows_the_page() {
    let Some(gpu) = gpu() else { return };
    let dir = library("follows", SETTLES);
    let mut scene = scene_on(&dir, 2560.0, 1400.0);
    let b = drawn_on(&mut scene, &gpu, "bare");
    assert!(at(&b, "Nothing says yet").is_some(), "{b:?}");
    assert!(scene.open_properties());
    let pane = scene.props.as_mut().expect("Properties");
    pane.focused = PropsField::Settles;
    pane.settles.set_text("The ledger volumes");
    scene.props_key(&Key::Named(NamedKey::Enter), None, false, false, false, &|| None);
    scene.frame(&gpu, Instant::now());
    let b = blocks(&scene);
    assert!(b.iter().any(|x| x == "Would settle it: The ledger volumes"), "saved from Properties: {b:?}");
    scene.close_properties();
    let path = dir.join("pages/bare.md");
    let text = std::fs::read_to_string(&path).unwrap().replace("The ledger volumes", "The clerk's letter book");
    std::fs::write(&path, text).unwrap();
    scene.reload();
    scene.frame(&gpu, Instant::now());
    let b = blocks(&scene);
    assert!(b.iter().any(|x| x == "Would settle it: The clerk's letter book"), "read again from disk: {b:?}");
}

/// Case 9: a settles line longer than any real one, with `[[Link]]`, `*`
/// and `#` in it: under the map at 560x480 and at 2548x1402, its words
/// wrap inside the notes' area, every quad inside it, the marks as typed.
#[test]
fn a_long_settles_line_wraps_inside_the_notes() {
    let Some(gpu) = gpu() else { return };
    let long = format!("[[Harbour office]] copy, *not* the printed #2 calendar; {}", "and the letter book of the second clerk for the same winter ".repeat(12).trim_end());
    let dir = library("long", &long);
    for (w, h) in [(560.0, 480.0), (2548.0, 1402.0)] {
        let mut scene = scene_on(&dir, w, h);
        let b = drawn_on(&mut scene, &gpu, "plated");
        assert!(b.contains(&format!("Would settle it: {long}")), "{w}: the marks as typed: {b:?}");
        let at = b.iter().position(|x| x.starts_with("Would settle it:")).unwrap();
        let (lines, px, py, pw) = {
            let piece = &scene.notes.as_ref().expect("drawn").pieces[at];
            (piece.lines.len(), piece.x, piece.y, piece.shown.w)
        };
        assert!(lines > 2, "{w}: it wraps: {lines} lines");
        let (body_x, body_w) = scene.body_column();
        let area = scene.text_area();
        assert!(area.w > 0.0 && area.h > 0.0, "{w}: the notes show");
        let (left, right) = (body_x + px, body_x + px + pw);
        assert!(left >= area.x - 0.5 && right <= area.right() + 0.5 && right <= body_x + body_w + 0.5, "{w}: inside the notes: {left}..{right} in {area:?}");
        // Every picture quad the notes drew, in the notes' area.
        let quads = scene.frame(&gpu, Instant::now());
        let s = scene.scale;
        let top = scene.text_top();
        let y = ((top + py) * s).round();
        let mine: Vec<_> = quads.iter().filter(|q| q.picture.is_some() && (q.rect[1] - y).abs() < 1.0 && (q.rect[0] - ((body_x + px) * s).round()).abs() < 1.0).collect();
        assert!(!mine.is_empty() || y >= area.bottom() * s, "{w}: its quad is drawn");
        for q in mine {
            let [x, _, qw, _] = q.rect;
            assert!(x >= area.x * s - 0.5 && x + qw <= area.right() * s + 0.5, "{w}: a quad {:?} outside {area:?}", q.rect);
        }
    }
}
