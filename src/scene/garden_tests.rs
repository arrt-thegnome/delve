//! Living Garden on the real map (10.12a): chosen through Style and kept,
//! drawn only there, each shoot on a real trace, still while idle, clear
//! of everything on the die, and the copper trial kept to shots.

use std::path::Path;
use std::time::{Duration, Instant};

use super::*;
use crate::garden::{self, Art, Kind, Plan, CLEAR, JOIN};
use crate::gpu::Gpu;
use crate::looks::Style;
use crate::plex::Rect;
use crate::scene::{Button, Dry};
use crate::theme::Palette;

#[path = "garden_growth_tests.rs"]
mod growth;

fn gpu() -> Option<Gpu> {
    crate::scene::tests::gpu()
}

/// A copy of the Digital gardens sample (the shots' library), in a test folder.
fn sample(name: &str) -> delve::testdir::TestDir {
    let dir = delve::testdir::TestDir::new(&format!("garden-{name}"));
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sample-digital-gardens");
    copy(&from, &dir);
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy(&path, &to.join(entry.file_name()));
        } else {
            std::fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

/// The window at Digital gardens, `w` by `h`, in `style`.
fn scene(name: &str, w: f32, h: f32, style: Style) -> (Scene, delve::testdir::TestDir) {
    let dir = sample(name);
    let mut scene = Scene::new(dir.to_path_buf());
    scene.dry = Some(Dry::default());
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.lens_file = dir.join("state/lens");
    scene.settings = crate::settings::Settings::default();
    scene.lens = None;
    scene.motion = false;
    scene.board.agents = crate::agents::Agents::new(dir.join("agents"), dir.to_path_buf());
    scene.board.agents.cards.clear();
    scene.palette = Palette::Dark;
    scene.settings.style = style;
    scene.apply_style();
    scene.resize(w, h, 1.0);
    scene.go("digital-gardens", Instant::now(), false);
    (scene, dir)
}

fn restyle(scene: &mut Scene, style: Style) {
    scene.settings.style = style;
    scene.apply_style();
}

/// What a quad draws, to compare frames.
fn sig(q: &Quad) -> String {
    format!("{:?} {:?} {:?} {:?} {}", q.rect, q.tint, q.shape, q.segment, q.picture.is_some())
}

fn sigs(quads: &[Quad]) -> Vec<String> {
    quads.iter().map(sig).collect()
}

/// The frame in Default, and the plan Living Garden draws over the same map.
fn plain_and_plan(scene: &mut Scene, gpu: &Gpu, now: Instant) -> (Vec<Quad>, Option<Plan>) {
    let style = scene.settings.style;
    restyle(scene, Style::Default);
    let plain = scene.frame(gpu, now);
    restyle(scene, style);
    let plan = scene.garden_plan(&plain);
    (plain, plan)
}

/// The traces on this map: every bus path and every card's trace.
fn traces(scene: &Scene) -> Vec<Vec<[f32; 2]>> {
    let mut all = Vec::new();
    for g in &scene.layout.groups {
        for b in &g.branches {
            all.extend(b.paths.iter().cloned());
        }
        for st in &g.stations {
            all.push(vec![st.pin, st.port]);
        }
    }
    all
}

fn to_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let k = if len2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    ((p[0] - a[0] - k * dx).powi(2) + (p[1] - a[1] - k * dy).powi(2)).sqrt()
}

fn to_rect(p: [f32; 2], r: Rect) -> f32 {
    let dx = (r.x - p[0]).max(p[0] - r.right()).max(0.0);
    let dy = (r.y - p[1]).max(p[1] - r.bottom()).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

fn on_a_trace(p: [f32; 2], traces: &[Vec<[f32; 2]>]) -> bool {
    traces.iter().any(|t| t.windows(2).any(|w| to_segment(p, w[0], w[1]) < 0.5))
}

/// Every circle the plan covers, with its shoot.
fn circles(plan: &Plan) -> Vec<(&garden::Shoot, [f32; 3])> {
    plan.shoots.iter().flat_map(|s| s.reach().into_iter().map(move |c| (s, c))).collect()
}

/// Each kind of thing on the die, checked on its own: the cards, the
/// badges' and other words, the other traces, the tabs, the panes, the
/// controls and the viewport's edge.
fn assert_clear(scene: &Scene, plain: &[Quad], plan: &Plan, what: &str) {
    let s = scene.scale;
    let die = scene.layout.die;
    let cards: Vec<Rect> = scene.layout.groups.iter().flat_map(|g| g.stations.iter().flat_map(|st| [st.plate, st.mark])).chain([scene.layout.hub]).collect();
    let words: Vec<Rect> = plain.iter().filter(|q| q.picture.is_some() && q.camera == 0 && !q.ripple).map(|q| Rect::new(q.rect[0] / s, q.rect[1] / s, q.rect[2] / s, q.rect[3] / s)).filter(|r| r.overlaps(&die)).collect();
    let lines: Vec<[[f32; 2]; 2]> = plain.iter().filter_map(|q| q.segment).map(|seg| [[seg.from[0] / s, seg.from[1] / s], [seg.to[0] / s, seg.to[1] / s]]).collect();
    let tabs: Vec<Rect> = scene.buttons.iter().filter(|(_, b)| matches!(b, Button::MapView(_))).map(|(r, _)| *r).collect();
    let controls: Vec<Rect> = scene.buttons.iter().filter(|(_, b)| matches!(b, Button::Up | Button::Down | Button::Ancestor(_))).map(|(r, _)| *r).collect();
    let panes: Vec<Rect> = [scene.layout.side, scene.layout.head, scene.layout.desk, Some(scene.layout.notes), Some(scene.layout.board), Some(scene.layout.panel), Some(scene.layout.top)].into_iter().flatten().filter(|r| r.w > 0.0 && r.h > 0.0).collect();
    let extras: Vec<Rect> = [scene.layout.legend, scene.layout.preview].into_iter().flatten().collect();
    // A page's plant may touch its own card, and only within JOIN of where
    // it joins it (10.12b-1); a shoot may touch none.
    let grown = scene.garden_ground(plain).cards;
    let shoots = plan.shoots.iter().map(|s| (s.kind, s.anchor, JOIN * s.size, None, s.reach()));
    let plants = plan.plants.iter().map(|p| (p.kind, p.anchor, JOIN, Some(&grown[p.card]), p.reach()));
    for (kind, anchor, join, own, [x, y, r]) in shoots.chain(plants).flat_map(|(k, a, j, own, reach)| reach.into_iter().map(move |c| (k, a, j, own, c))) {
        let at = format!("{what}: {kind:?} at {anchor:?}, circle {x:.1},{y:.1} r{r:.1}");
        let near_join = (x - anchor[0]).hypot(y - anchor[1]) <= join;
        let mine = |c: &Rect| near_join && own.is_some_and(|o| *c == o.plate || o.wired.is_some_and(|w| *c == w.mark));
        for c in cards.iter().filter(|c| !mine(c)) {
            assert!(to_rect([x, y], *c) >= r + CLEAR - 0.01, "{at} covers a card {c:?}");
        }
        // (The words in its own card are its card, drawn over the plant.)
        let in_mine = |w: &Rect| near_join && own.is_some_and(|o| w.union(&o.plate) == o.plate || o.wired.is_some_and(|m| w.union(&m.mark) == m.mark));
        for w in words.iter().filter(|w| !in_mine(w)) {
            assert!(to_rect([x, y], *w) >= r + CLEAR - 0.01, "{at} covers words {w:?}");
        }
        if !near_join {
            for [a, b] in &lines {
                assert!(to_segment([x, y], *a, *b) >= r + CLEAR - 0.01, "{at} crosses another trace {a:?}-{b:?}");
            }
        }
        for t in &tabs {
            assert!(to_rect([x, y], *t) >= r + CLEAR - 0.01, "{at} covers a tab {t:?}");
        }
        for c in &controls {
            assert!(to_rect([x, y], *c) >= r + CLEAR - 0.01, "{at} covers a control {c:?}");
        }
        for p in &panes {
            assert!(to_rect([x, y], *p) >= r - 0.01, "{at} reaches a pane {p:?}");
        }
        for e in &extras {
            assert!(to_rect([x, y], *e) >= r + CLEAR - 0.01, "{at} covers the key or preview {e:?}");
        }
        assert!(x - r >= die.x && y - r >= die.y && x + r <= die.right() && y + r <= die.bottom(), "{at} leaves the die {die:?}");
    }
}

// ---- 1. Opt in through Style, reopen and switch back ----

#[test]
fn living_garden_is_a_style_choice_kept_and_switched_back() {
    assert_eq!(Style::default(), Style::Default, "the default stays Default");
    assert_eq!(*Style::ALL.last().unwrap(), Style::LivingGarden, "offered in the Style row, after the others");
    assert_eq!(Style::parse("living-garden"), Some(Style::LivingGarden));
    assert_eq!(Style::LivingGarden.name(), "Living Garden");
    let (mut scene, dir) = scene("opt-in", 1440.0, 900.0, Style::Default);
    let default_theme = scene.theme.clone();
    scene.set_style(Style::LivingGarden);
    assert_eq!(scene.said.as_ref().map(|s| s.text.clone()).as_deref(), Some("Style: Living Garden"));
    let kept = crate::settings::read(&scene.settings_file, &scene.pulse_file);
    assert_eq!(kept.style, Style::LivingGarden, "kept in the settings file");
    assert!(std::fs::read_to_string(&scene.settings_file).unwrap().contains("style: living-garden\n"));
    assert_eq!(scene.look().style(), Style::Default, "Default's look draws everything but the garden");
    assert_eq!(scene.theme, default_theme, "both palettes and the connectors are Default's");
    // Reopened: a new window reads it back.
    let mut next = Scene::new(dir.to_path_buf());
    next.settings = crate::settings::read(&scene.settings_file, &scene.pulse_file);
    next.palette = Palette::Dark;
    next.apply_style();
    assert_eq!(next.settings.style, Style::LivingGarden);
    assert_eq!(next.theme, default_theme);
    // And back.
    scene.set_style(Style::Default);
    assert_eq!(crate::settings::read(&scene.settings_file, &scene.pulse_file).style, Style::Default);
}

/// The garden is drawn in Living Garden only: Default and Silicon rig
/// draw as they did, and the garden's frame is Default's with the garden
/// in it.
#[test]
fn the_garden_is_drawn_in_living_garden_and_nowhere_else() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = scene("drawn", 1440.0, 900.0, Style::Default);
    let before = sigs(&scene.frame(&gpu, now));
    assert!(scene.garden_plan(&[]).is_none(), "no garden in Default");
    restyle(&mut scene, Style::LivingGarden);
    let garden_frame = sigs(&scene.frame(&gpu, now));
    let (plain, plan) = plain_and_plan(&mut scene, &gpu, now);
    assert_eq!(sigs(&plain), before, "Default draws as it did");
    let plan = plan.expect("a plan in Living Garden");
    assert!(!plan.shoots.is_empty(), "the garden grows at Digital gardens");
    let drawn = sigs(&plan.quads(&scene.ctx()));
    assert!(!drawn.is_empty());
    // The garden's frame is Default's with the garden's quads in one run,
    // behind the map (before the first card is drawn).
    assert_eq!(garden_frame.len(), before.len() + drawn.len(), "only the garden is added");
    let at = garden_frame.iter().position(|q| *q == drawn[0]).expect("the garden is in the frame");
    assert_eq!(garden_frame[at..at + drawn.len()], drawn[..], "the whole garden, in one run");
    assert_eq!([&garden_frame[..at], &garden_frame[at + drawn.len()..]].concat(), before, "and nothing else changed");
    // Back to Default: as before.
    restyle(&mut scene, Style::Default);
    assert_eq!(sigs(&scene.frame(&gpu, now)), before);
    // Silicon rig: no garden.
    restyle(&mut scene, Style::SiliconRig);
    assert!(scene.garden_plan(&[]).is_none(), "no garden in Silicon rig");
}

/// Old settings files (no style line, Default, Silicon rig, a retired
/// style) open as they did, with no garden.
#[test]
fn old_settings_open_without_a_garden() {
    let (scene, dir) = scene("old", 1440.0, 900.0, Style::Default);
    std::fs::create_dir_all(scene.settings_file.parent().unwrap()).unwrap();
    for (text, style) in [("ripple: wake\n", Style::Default), ("style: default\n", Style::Default), ("style: silicon-rig\n", Style::SiliconRig), ("style: bakelite\n", Style::Default)] {
        std::fs::write(&scene.settings_file, text).unwrap();
        let mut next = Scene::new(dir.to_path_buf());
        next.settings = crate::settings::read(&scene.settings_file, &scene.pulse_file);
        next.palette = Palette::Dark;
        next.apply_style();
        assert_eq!(next.settings.style, style, "{text:?}");
        assert!(next.garden_plan(&[]).is_none(), "{text:?}: no garden");
    }
}

/// Picking a theme in Living Garden keeps Living Garden (its themes are
/// Default's), and so does the Connectors row.
#[test]
fn a_theme_or_connectors_picked_in_living_garden_keep_it() {
    let (mut scene, dir) = scene("theme", 1440.0, 900.0, Style::LivingGarden);
    scene.pick_theme_in("obsidian-light", &dir.join("state/palette"));
    assert_eq!(scene.theme.name, "obsidian-light");
    assert_eq!(scene.settings.style, Style::LivingGarden, "the garden stays");
    scene.set_connectors(crate::settings::ConnectorsSetting::Orthogonal);
    assert_eq!(scene.settings.style, Style::LivingGarden);
    assert_eq!(scene.theme.shape.connectors, crate::looks::Connectors::Orthogonal);
    // A Silicon rig theme is Silicon rig's: picking it leaves the garden.
    scene.pick_theme_in("silicon-rig-dark", &dir.join("state/palette"));
    assert_eq!(scene.settings.style, Style::SiliconRig);
}

#[test]
fn a_theme_saved_in_studio_keeps_living_garden() {
    let (mut scene, dir) = scene("studio-save", 1440.0, 900.0, Style::LivingGarden);
    assert!(scene.toggle_studio());
    {
        let p = scene.studio.as_mut().unwrap();
        p.theme_dirty = true;
        p.themes_dir_override = Some(dir.join("themes"));
        p.layout_file_override = Some(dir.join("layout.toml"));
        p.draft_theme.name = "my-garden-dark".into();
    }
    scene.studio_save().expect("a custom theme saves");
    assert_eq!(scene.theme.name, "my-garden-dark");
    assert_eq!(scene.settings.style, Style::LivingGarden, "the garden stays");
    assert_eq!(crate::settings::read(&scene.settings_file, &scene.pulse_file).style, Style::LivingGarden, "and is kept");
}

// ---- 2. At Digital gardens: real traces, still, the map's clicks ----

#[test]
fn garden_follows_the_drawn_bends_in_both_connector_modes() {
    use crate::settings::ConnectorsSetting::{Curved, Orthogonal};
    let (mut scene, _dir) = scene("bends", 1440.0, 900.0, Style::LivingGarden);
    for mode in [Curved, Orthogonal] {
        scene.set_connectors(mode);
        let ground = scene.garden_ground(&[]);
        let ctx = scene.ctx();
        let mut bends = 0;
        for (raw, path) in traces(&scene).iter().zip(&ground.traces) {
            if raw.len() < 3 {
                continue;
            }
            let bus = scene.look().bus(&ctx, raw, 4.0, scene.theme.ink);
            let drawn: Vec<_> = bus.iter().filter_map(|q| q.segment.map(|seg| vec![seg.from, seg.to])).collect();
            for p in path {
                assert!(on_a_trace(*p, &drawn), "floating garden junction {p:?} on {raw:?}");
            }
            bends += 1;
        }
        assert!(bends > 0);
    }
}

#[test]
fn at_digital_gardens_each_shoot_joins_a_real_trace() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("traces", 1440.0, 900.0, Style::LivingGarden);
    let (_, plan) = plain_and_plan(&mut scene, &gpu, Instant::now());
    let plan = plan.unwrap();
    let count = |k: Kind| plan.shoots.iter().filter(|s| s.kind == k).count();
    // (10.12b-1: every junction here but the bus's corners is a card's own,
    // so its page's plants grow where the leaf pairs were.)
    assert!(plan.plants.len() >= 3, "the pages' own plants: {}", plan.plants.len());
    assert_eq!(count(Kind::Fern), 1, "a curled fern");
    assert_eq!(count(Kind::Snowdrop), 1, "a snowdrop cluster");
    let traces = scene.garden_ground(&[]).traces;
    for shoot in &plan.shoots {
        assert!(on_a_trace(shoot.anchor, &traces), "{:?} at {:?} joins a trace on the map", shoot.kind, shoot.anchor);
    }
}

#[test]
fn idle_frames_keep_the_garden_where_it_is() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = scene("still", 1440.0, 900.0, Style::LivingGarden);
    let first = sigs(&scene.frame(&gpu, now));
    for k in 1..4 {
        assert_eq!(sigs(&scene.frame(&gpu, now + Duration::from_secs(k))), first, "frame {k}: nothing moves");
    }
    assert!(!scene.attention_busy(now + Duration::from_secs(5)), "the garden asks for no frames");
}

/// The garden has no hit regions: every point on the die hits, points
/// and clicks as it does in Default, and a click selects the same card.
#[test]
fn clicks_focus_and_links_are_the_maps() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut plain, _a) = scene("clicks-plain", 1440.0, 900.0, Style::Default);
    let (mut garden, _b) = scene("clicks-garden", 1440.0, 900.0, Style::LivingGarden);
    plain.frame(&gpu, now);
    garden.frame(&gpu, now);
    let names = |s: &Scene| s.buttons.iter().map(|(r, b)| format!("{r:?} {b:?}")).collect::<Vec<_>>();
    assert_eq!(names(&garden), names(&plain), "the same click targets");
    let d = garden.layout.die;
    let mut y = d.y;
    while y < d.bottom() {
        let mut x = d.x;
        while x < d.right() {
            assert_eq!(garden.layout.hit(x, y), plain.layout.hit(x, y), "hit at {x},{y}");
            assert_eq!(garden.layout.hit_trace(x, y), plain.layout.hit_trace(x, y), "trace at {x},{y}");
            assert_eq!(garden.button_at(x, y).map(|b| format!("{b:?}")), plain.button_at(x, y).map(|b| format!("{b:?}")), "button at {x},{y}");
            x += 6.0;
        }
        y += 6.0;
    }
    // A click on a child card, and on its trace: the same selection.
    let child = plain.layout.group(crate::plex::Group::Children).unwrap().stations[0];
    let (cx, cy) = child.plate.mid();
    plain.click(cx, cy, now);
    garden.click(cx, cy, now);
    assert_eq!(garden.selection, plain.selection);
    assert_eq!(garden.focus, plain.focus);
}

// ---- 3. Clear of everything on the die, at every size ----

#[test]
fn a_wide_label_on_a_compact_map_displaces_the_shoot_under_it() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("wide-label", 560.0, 480.0, Style::LivingGarden);
    let (mut plain, plan) = plain_and_plan(&mut scene, &gpu, Instant::now());
    let plan = plan.unwrap();
    let [x, y] = plan.shoots.first().expect("room for a shoot before the label").anchor;
    let die = scene.layout.die;
    let picture = plain.iter().find(|q| q.picture.is_some() && !q.ripple).unwrap().picture.as_ref().unwrap();
    let width = die.w * 0.65;
    let left = (x - width * 0.5).clamp(die.x, die.right() - width);
    plain.push(Quad::picture(left, y - 10.0, width, 20.0, picture, scene.theme.ink, 1.0));
    let moved = scene.garden_plan(&plain).unwrap();
    assert_clear(&scene, &plain, &moved, "wide label");
}

#[test]
fn the_garden_keeps_clear_of_cards_words_traces_tabs_panes_and_controls() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    for (w, h) in [(2560.0, 1440.0), (2548.0, 1402.0), (1440.0, 1100.0), (1440.0, 900.0), (1440.0, 700.0), (560.0, 480.0)] {
        let (mut scene, _dir) = scene(&format!("clear-{w}"), w, h, Style::LivingGarden);
        let (plain, plan) = plain_and_plan(&mut scene, &gpu, now);
        let plan = plan.unwrap();
        assert_clear(&scene, &plain, &plan, &format!("{w}x{h}"));
        // A roomy control still draws: the tabs and the scale bar's −.
        if w >= 1440.0 && h >= 900.0 {
            assert!(scene.buttons.iter().any(|(_, b)| matches!(b, Button::MapView(_))), "{w}x{h}: the tabs draw");
            assert!(scene.buttons.iter().any(|(_, b)| matches!(b, Button::Up)), "{w}x{h}: the scale bar draws");
            assert!(!plan.shoots.is_empty(), "{w}x{h}: room for a garden");
        }
    }
}

/// Resize, zoom and a new focus: the garden grows again from the new map,
/// larger on a larger die, and isn't drawn while the map zooms.
#[test]
fn resize_zoom_and_focus_grow_the_garden_again() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = scene("resize", 1440.0, 900.0, Style::LivingGarden);
    let (_, small) = plain_and_plan(&mut scene, &gpu, now);
    scene.resize(2560.0, 1440.0, 1.0);
    let (plain, big) = plain_and_plan(&mut scene, &gpu, now);
    let (small, big) = (small.unwrap(), big.unwrap());
    let most = |p: &Plan| p.shoots.iter().map(|s| s.size).fold(0.0, f32::max);
    assert!(most(&big) > most(&small), "larger at 2560: {} > {}", most(&big), most(&small));
    assert_clear(&scene, &plain, &big, "after resize");
    // A new focus: its own traces.
    scene.go("vannevar-bush", now, false);
    let (plain, plan) = plain_and_plan(&mut scene, &gpu, now);
    let plan = plan.unwrap();
    let traces = scene.garden_ground(&[]).traces;
    assert!(plan.shoots.iter().all(|s| on_a_trace(s.anchor, &traces)), "on the new map's traces");
    assert_clear(&scene, &plain, &plan, "new focus");
    // Zooming: the garden waits for the map to land.
    scene.motion = true;
    scene.settings.animations = true;
    scene.settings.transitions = true;
    scene.go("digital-gardens", now, false);
    let zooming = now + Duration::from_millis(60);
    assert!(scene.zoom.is_some(), "the map zooms back to Digital gardens");
    let with = sigs(&scene.frame(&gpu, zooming));
    restyle(&mut scene, Style::Default);
    let without = sigs(&scene.frame(&gpu, zooming));
    assert_eq!(with, without, "no garden mid-zoom");
}

// ---- 4. The copper trial ----

#[test]
fn the_copper_trial_uses_the_same_anchors_and_keeps_nothing() {
    let Some(gpu) = gpu() else { return };
    let now = Instant::now();
    let (mut scene, _dir) = scene("copper", 2560.0, 1440.0, Style::LivingGarden);
    scene.save_settings().unwrap();
    let kept = std::fs::read_to_string(&scene.settings_file).unwrap();
    let (plain, early) = plain_and_plan(&mut scene, &gpu, now);
    let early = early.unwrap();
    super::copper_trial(true);
    let copper = scene.garden_plan(&plain).unwrap();
    super::copper_trial(false);
    assert_eq!(copper.art, Art::Copper);
    assert!(copper.shoots.iter().any(|s| s.kind == Kind::Ginkgo), "engraved foliage in a roomy shot");
    let anchors = garden::anchors(&scene.garden_ground(&plain));
    for shoot in &copper.shoots {
        assert!(anchors.iter().any(|a| a.at == shoot.anchor), "on an Early Growth anchor: {:?}", shoot.anchor);
    }
    assert_clear(&scene, &plain, &copper, "copper");
    let extent = |p: &Plan| circles(p).iter().map(|(s, c)| (c[0] - s.anchor[0]).hypot(c[1] - s.anchor[1]) + c[2]).fold(0.0, f32::max);
    assert!(extent(&copper) > extent(&early), "larger bounds");
    assert_eq!(std::fs::read_to_string(&scene.settings_file).unwrap(), kept, "nothing kept");
    assert_eq!(scene.garden_plan(&plain).unwrap(), early, "the live garden is as it was");
}
