use super::*;
use crate::scene::Dry;
use delve_render::shared_gpu::test_gpu as gpu;

/// The library's longest title (94 characters).
const LONG: &str = "The Round Table, Rockefeller money, central banking and the birth of the intelligence services";
const JUMP: &str = "Max Mason announced a Rockefeller program for the science of man and funded it across the country";

/// Library › Topic › the long page, with a child, a jump and a sibling.
fn library(name: &str) -> delve::testdir::TestDir {
    let dir = delve::testdir::TestDir::new(&format!("titles-{name}"));
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n").unwrap();
    let long = format!("---\ntitle: {LONG}\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nThe long page's notes.\n");
    let jump = format!("---\ntitle: {JUMP}\nkind: claim\n---\nA jump.\n");
    let pages = [
        ("topic", "---\ntitle: Topic\nparents:\n  - library\n---\nA topic.\n".to_string()),
        ("long", long),
        ("kid", "---\ntitle: Kid\nkind: claim\n---\n".to_string()),
        ("jump", jump),
        ("sib", "---\ntitle: Sibling\nparents:\n  - topic\n---\n".to_string()),
    ];
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

fn scene(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    let dir = library(name);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = Some(Dry::default());
    scene.lens_file = dir.join("state/lens");
    scene.motion = false;
    // Never the user's runs: an empty folder of agents.
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(w, h, 1.0);
    scene.go("long", Instant::now(), true);
    (scene, dir)
}

/// At the user's size and smaller full ones, the hub grows to hold the whole
/// title, and the cells around it stay clear of it.
#[test]
fn a_long_hub_title_is_whole() {
    for (w, h) in [(2560.0, 1400.0), (1920.0, 1080.0), (1440.0, 900.0), (1100.0, 900.0)] {
        let (mut scene, dir) = scene("hub", w, h);
        assert_eq!(scene.thought().title, LONG);
        assert!(!scene.layout.compact, "{w}x{h}: a full die");
        assert!(scene.layout.hub_lines > 2, "{w}x{h}: more than two lines");
        assert!(!scene.hub_cut_now(), "{w}x{h}: the hub's title isn't cut");
        let hub = scene.layout.hub;
        assert!(hub.h > 124.0, "{w}x{h}: the hub grew");
        for g in &scene.layout.groups {
            for st in &g.stations {
                assert!(!st.area().overlaps(&hub), "{w}x{h}: {:?} {} clear of the hub", g.group, st.index);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A short title keeps the usual hub.
#[test]
fn a_short_hub_title_keeps_the_hub() {
    let (mut scene, dir) = scene("short", 2560.0, 1400.0);
    scene.go("topic", Instant::now(), true);
    assert_eq!(scene.layout.hub_lines, 2);
    assert_eq!(scene.layout.hub.h, 124.0);
    assert_eq!(scene.layout.head.map(|r| r.h), Some(plex::HEAD_H));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Silicon rig's notes sit on a glass that ends above the area's foot
/// (the cabinet's margin and the bezel under it): a long page's words
/// are cut at the glass, never drawn on the cabinet or into This link
/// (at his window's size).
/// The long page with 80 paragraphs of notes and 30 sources, in
/// Silicon rig at the user's window's size.
fn rig_scene(name: &str) -> (Scene, delve::testdir::TestDir) {
    let dir = library(name);
    let body: String = (0..80).map(|i| format!("Line {i} of a long page's notes, long enough to wrap.\n\n")).collect();
    let sources: String = (1..=30).map(|i| format!("  - Source {i}\n")).collect();
    std::fs::write(dir.join("pages/long.md"), format!("---\ntitle: {LONG}\nkind: claim\nsources:\n{sources}parents:\n  - topic\n---\n{body}")).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = Some(Dry::default());
    scene.lens_file = dir.join("state/lens");
    scene.motion = false;
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.resize(2548.0, 1402.0, 1.0);
    scene.go("long", Instant::now(), true);
    scene.set_style(crate::looks::Style::SiliconRig);
    (scene, dir)
}

/// A source shown from the map (its tick pointed at) scrolls whole onto
/// Silicon rig's glass, where its row can be lit and clicked.
#[test]
fn a_shown_source_lands_whole_on_the_rigs_glass() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = rig_scene("rig-source");
    scene.frame(&gpu, Instant::now());
    for number in [12, 30] {
        scene.reveal = Some(number);
        scene.frame(&gpu, Instant::now());
        assert!(scene.source_rows.iter().any(|(_, n)| *n == number), "source {number} is a whole row");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn silicon_rigs_notes_stop_at_the_glass() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = rig_scene("rig-glass");
    let quads = scene.frame(&gpu, Instant::now());
    let notes = scene.layout.notes;
    let glass = scene.look().notes_glass(notes);
    assert!(glass.bottom() < notes.bottom(), "the glass ends above the area's foot");
    let (body_x, body_w) = scene.body_column();
    // The words: quads inside the body column, starting on the notes.
    let words: Vec<_> = quads
        .iter()
        .filter(|q| q.rect[0] >= body_x - 0.5 && q.rect[0] + q.rect[2] <= body_x + body_w + 0.5)
        .filter(|q| q.rect[1] >= notes.y && q.rect[1] < notes.bottom())
        .collect();
    assert!(!words.is_empty(), "the notes are drawn");
    for q in words {
        // What shows: the quad cut by its clip.
        let foot = q.clip.map_or(q.rect[1] + q.rect[3], |c| (q.rect[1] + q.rect[3]).min(c[1] + c[3]));
        assert!(foot <= glass.bottom() + 0.5, "cut at the glass ({foot} > {}): {:?} {:?}", glass.bottom(), q.rect, q.clip);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The side panel's heading wraps the whole title instead of cutting it
/// at two lines, and the notes then don't repeat it.
#[test]
fn the_notes_header_wraps() {
    let (mut scene, dir) = scene("head", 2560.0, 1400.0);
    let head = scene.layout.head.expect("a side panel");
    assert!(head.h > plex::HEAD_H, "the heading grew for a third line");
    assert!(!scene.title_cut(), "the heading isn't cut");
    assert!(scene.layout.notes.y >= head.bottom(), "the notes start under it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A compact die cuts the hub to one line: pointing at it shows the
/// whole title in the tooltip.
#[test]
fn a_cut_hub_shows_its_title_when_pointed_at() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("compact", 560.0, 480.0);
    assert!(scene.layout.compact);
    assert!(scene.hub_cut_now(), "one line can't hold it");
    let now = Instant::now();
    scene.frame(&gpu, now);
    assert!(scene.tip_shown.is_none(), "selected, but the notes show it whole");
    let (x, y) = scene.layout.hub.mid();
    assert!(scene.point_at(x, y), "pointing at a cut hub redraws");
    scene.frame(&gpu, now);
    assert_eq!(scene.tip_shown.as_ref().map(|(_, t)| t.as_str()), Some(LONG));
    assert!(scene.point_away(), "leaving it redraws");
    scene.frame(&gpu, now);
    assert!(scene.tip_shown.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// With the chat open at 560 × 480 the die is the hub alone, selected:
/// its tooltip shows the title, over the hub, on the die, clear of the
/// line under it naming what's hidden and of the chat's head.
#[test]
fn the_hub_tip_stays_on_the_die() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("chat", 560.0, 480.0);
    scene.toggle_chat();
    assert!(scene.chat.is_some() && scene.layout.groups.is_empty(), "the hub alone");
    let now = Instant::now();
    let quads = scene.frame(&gpu, now);
    let (cell, title) = scene.tip_shown.clone().expect("the selected hub's tooltip");
    assert_eq!(cell, scene.layout.hub);
    assert_eq!(title, LONG);
    // The tooltip's plate: the board-coloured quad drawn at the hub's top.
    let die = scene.layout.die;
    let hub = scene.layout.hub;
    let plate = quads.iter().rev().find(|q| (q.rect[1] - (hub.y + 4.0)).abs() < 1.0 && q.rect[2] > 100.0).expect("the tooltip's plate");
    assert!(plate.rect[1] + plate.rect[3] <= die.bottom() + 0.5, "on the die");
    assert!(plate.rect[1] + plate.rect[3] <= hub.bottom() + 20.0 - 14.0, "clear of the hidden line");
    assert!(plate.rect[1] + plate.rect[3] <= scene.layout.notes.y, "clear of the chat");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The settings in the notes' place hide the notes' title too, so the
/// selected hub's tooltip shows it, as with the chat.
#[test]
fn the_hub_tip_shows_with_the_settings_open() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = scene("settings", 560.0, 480.0);
    assert!(scene.open_settings(), "the settings open");
    let _ = scene.frame(&gpu, Instant::now());
    let (cell, title) = scene.tip_shown.clone().expect("the selected hub's tooltip");
    assert_eq!(cell, scene.layout.hub);
    assert_eq!(title, LONG);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where the die has room for only some of the lines, the hub grows to
/// those (the rest cut, with the tooltip) rather than staying at two.
#[test]
fn the_hub_grows_as_far_as_it_can() {
    let counts = Counts { parents: 1, children: 1, hub_lines: 4, ..Counts::default() };
    let full = plex::layout(1440.0, 900.0, counts, 468.0, [0; 4], 200.0, false);
    assert_eq!(full.hub_lines, 4);
    let mut short = None;
    for h in (480..900).step_by(4) {
        let l = plex::layout(1440.0, h as f32, counts, 468.0, [0; 4], 200.0, false);
        if !l.compact && l.hub_lines == 3 {
            short = Some(l);
            break;
        }
    }
    let l = short.expect("some height fits three lines but not four");
    assert_eq!(l.hub.h, 124.0 + plex::HUB_LINE);
}

/// A side cell whose name is cut: its tooltip shows the whole title
/// when pointed at, and when selected with the arrows where the preview
/// has no room (it shows the title itself where it has).
#[test]
fn a_cut_cell_shows_its_title_on_hover_and_selection() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    for (w, h) in [(2560.0, 1400.0), (1100.0, 900.0)] {
        let (mut scene, dir) = scene("cell", w, h);
        let jump = Selection::Cell(Group::Jumps, 0);
        let cell = scene.layout.group(Group::Jumps).and_then(|g| g.cells.first().map(|(_, r)| *r)).expect("the jump is drawn");
        // Pointed at.
        let (x, y) = cell.mid();
        scene.point_at(x, y);
        assert_eq!(scene.hover, Some(jump));
        scene.frame(&gpu, now);
        assert_eq!(scene.tip_shown.as_ref().map(|(_, t)| t.as_str()), Some(JUMP), "{w}x{h}: hovered");
        scene.point_away();
        // Selected.
        scene.selection = jump;
        scene.frame(&gpu, now);
        let tip = scene.tip_shown.as_ref().map(|(_, t)| t.as_str());
        if scene.layout.preview.is_some() {
            assert_eq!(tip, None, "{w}x{h}: the preview shows it");
        } else {
            assert_eq!(tip, Some(JUMP), "{w}x{h}: selected, no preview");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The tooltip wraps a long title rather than cutting it, even in the
/// smallest window.
#[test]
fn the_tooltip_wraps() {
    let (mut scene, dir) = scene("wrap", 560.0, 480.0);
    let max = 900.0f32.min(scene.layout.size.0 - 40.0);
    let lines = scene.title_lines(LONG, LOOK_PLATE, max, TIP_LINES);
    assert!((2..TIP_LINES).contains(&lines), "{lines} lines");
    let wrapped = scene.text.wrap(LONG, LOOK_PLATE, max, TIP_LINES);
    assert!(!wrapped.last().unwrap().ends_with('…'));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The trail's names in the top margin never sit on a card: a page
/// three levels under long-titled pages, at the user's half-screen window
/// (1270 wide) and full one, keeps its parent card under the names
/// (the parent's title ran through them).
#[test]
fn the_trail_names_clear_the_cards() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(1270.0, 1402.0), (2548.0, 1402.0), (1100.0, 900.0)] {
        let dir = library("trail");
        let mid = format!("---\ntitle: {JUMP}\nkind: claim\nparents:\n  - long\n---\nMid.\n");
        std::fs::write(dir.join("pages/mid.md"), mid).unwrap();
        std::fs::write(dir.join("pages/deep.md"), "---\ntitle: Deep\nkind: claim\nparents:\n  - mid\n---\nDeep.\n").unwrap();
        let mut scene = Scene::new(dir.to_path_buf());
        scene.dry = Some(Dry::default());
        scene.lens_file = dir.join("state/lens");
        scene.motion = false;
        scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
        scene.board.agents.cards.clear();
        scene.resize(w, h, 1.0);
        scene.go("deep", Instant::now(), true);
        assert!(!scene.layout.compact, "{w}x{h}: a full die");
        scene.frame(&gpu, Instant::now());
        assert!(scene.crumbs.len() >= 2, "{w}x{h}: the trail names the pages above");
        // With the room a question card's pin takes above its top (11).
        let pin = |r: Rect| Rect::new(r.x, r.y - 11.0, r.w, r.h + 11.0);
        let cells: Vec<Rect> = scene.layout.groups.iter().flat_map(|g| g.stations.iter().map(|s| pin(s.area()))).chain([pin(scene.layout.hub)]).collect();
        for (at, crumb) in &scene.crumbs {
            for cell in &cells {
                assert!(!crumb.overlaps(cell), "{w}x{h}: crumb {at} {crumb:?} sits on a card {cell:?}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
