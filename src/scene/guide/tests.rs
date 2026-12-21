//! The guide's keys, where it sits and what it outlines (brief-guide.md,
//! "Test first": one assertion per case).

use super::*;
use crate::agents::State;
use crate::guide::Target;
use crate::scene::debrief_pane::tests::{by_hand, card, scene as map_scene, wide};
use crate::scene::side_pane::PaneShows;
use crate::theme::{contrast, Palette};
use std::time::Instant;
use winit::keyboard::{Key, NamedKey};

fn named(k: NamedKey) -> Key {
    Key::Named(k)
}

fn ch(c: &str) -> Key {
    Key::Character(c.into())
}

/// One key as the window passes it on: F1 and Shift+F1 from anywhere,
/// then the guide's keys, then the debrief's (`app.rs`, `key_on`).
fn press(scene: &mut Scene, key: Key, shift: bool) -> bool {
    let now = Instant::now();
    scene.guide_global_key(&key, false, shift, false, now) || scene.guide_key(&key, false, shift, false, now) || scene.debrief_key(&key, false, shift, false, now)
}

fn chapter(scene: &Scene) -> &'static str {
    scene.guide_chapter().map(|c| c.id.as_str()).unwrap_or("")
}

fn state(scene: &Scene) -> &GuideState {
    scene.guide.as_ref().expect("the guide is open")
}

/// At the user's screen, a debrief open at its first page stop (it floats),
/// with its run's card on the board.
fn debriefing(name: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = wide(name);
    scene.board.agents.cards = vec![card("1", State::Done, Some("It rests on [[Evidence]]."))];
    scene.close_debrief();
    scene.open_debrief_with(card("1", State::Done, Some("It rests on [[Evidence]].")), by_hand(), Instant::now());
    scene.debrief_at(1, Instant::now());
    (scene, dir)
}

#[test]
fn f1_in_a_debrief_opens_the_debrief_chapter_in_rules() {
    let (mut scene, dir) = debriefing("f1-debrief");
    assert!(press(&mut scene, named(NamedKey::F1), false));
    assert!(scene.guide_open());
    assert_eq!(chapter(&scene), "debrief");
    assert_eq!(state(&scene).view, View::Rules);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f1_again_closes_the_guide() {
    let (mut scene, dir) = debriefing("f1-again");
    press(&mut scene, named(NamedKey::F1), false);
    assert!(press(&mut scene, named(NamedKey::F1), false));
    assert!(!scene.guide_open());
    assert!(scene.debrief_open(), "the debrief stays");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn f1_on_the_map_opens_the_map_key_chapter_and_shows_the_key() {
    let (mut scene, dir) = map_scene("f1-map");
    let key_was = scene.key;
    assert!(press(&mut scene, named(NamedKey::F1), false));
    assert_eq!(chapter(&scene), "map-key");
    assert!(scene.key && scene.layout.legend.is_some(), "the chapter turns the key on");
    press(&mut scene, named(NamedKey::Escape), false);
    assert_eq!(scene.key, key_was, "closing gives the key back as it was");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shift_f1_opens_the_chapter_list() {
    let (mut scene, dir) = debriefing("shift-f1");
    assert!(press(&mut scene, named(NamedKey::F1), true));
    assert!(state(&scene).list.is_some(), "Shift+F1 opens the list");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn enter_on_a_chapter_in_the_list_opens_it() {
    let (mut scene, dir) = debriefing("list-enter");
    press(&mut scene, named(NamedKey::F1), true);
    press(&mut scene, named(NamedKey::ArrowDown), false);
    assert!(press(&mut scene, named(NamedKey::Enter), false));
    assert_eq!(chapter(&scene), "labels");
    assert!(state(&scene).list.is_none(), "the list closes on the chapter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn w_switches_rules_and_walkthrough_and_back() {
    let (mut scene, dir) = debriefing("w");
    press(&mut scene, named(NamedKey::F1), false);
    assert!(press(&mut scene, ch("w"), false));
    assert_eq!(state(&scene).view, View::Steps);
    press(&mut scene, ch("w"), false);
    assert_eq!(state(&scene).view, View::Rules);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn right_bracket_steps_on_and_stops_at_the_last() {
    let (mut scene, dir) = debriefing("next");
    press(&mut scene, named(NamedKey::F1), false);
    press(&mut scene, ch("w"), false);
    assert_eq!(state(&scene).step, 0);
    assert!(press(&mut scene, ch("]"), false));
    assert_eq!(state(&scene).step, 1);
    for _ in 0..20 {
        press(&mut scene, ch("]"), false);
    }
    assert_eq!(state(&scene).step, 9, "stops at the tenth");
    assert_eq!(scene.guide_can(), (true, false), "] dims at the last step");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn left_bracket_steps_back_and_stops_at_the_first() {
    let (mut scene, dir) = debriefing("back");
    press(&mut scene, named(NamedKey::F1), false);
    press(&mut scene, ch("w"), false);
    press(&mut scene, ch("]"), false);
    press(&mut scene, ch("]"), false);
    assert!(press(&mut scene, ch("["), false));
    assert_eq!(state(&scene).step, 1);
    for _ in 0..5 {
        press(&mut scene, ch("["), false);
    }
    assert_eq!(state(&scene).step, 0, "stops at the first");
    assert_eq!(scene.guide_can(), (false, true), "[ dims at step 1");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_words_paragraph_shows_at_step_one_only() {
    let (mut scene, dir) = debriefing("words");
    press(&mut scene, named(NamedKey::F1), false);
    press(&mut scene, ch("w"), false);
    assert!(scene.guide_words_shown());
    press(&mut scene, ch("]"), false);
    assert!(!scene.guide_words_shown());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn esc_closes_only_the_guide_and_the_debrief_stays_at_its_stop() {
    let (mut scene, dir) = debriefing("esc");
    let at = scene.debrief.as_ref().unwrap().at;
    press(&mut scene, named(NamedKey::F1), false);
    assert!(press(&mut scene, named(NamedKey::Escape), false));
    assert!(!scene.guide_open());
    assert!(scene.debrief_open());
    assert_eq!(scene.debrief.as_ref().unwrap().at, at, "at the same stop");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_second_esc_closes_the_debrief() {
    let (mut scene, dir) = debriefing("esc2");
    press(&mut scene, named(NamedKey::F1), false);
    press(&mut scene, named(NamedKey::Escape), false);
    assert!(press(&mut scene, named(NamedKey::Escape), false));
    assert!(!scene.debrief_open());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn r_with_the_guide_open_still_loads_the_reply_and_the_guide_stays() {
    let (mut scene, dir) = debriefing("reply");
    press(&mut scene, named(NamedKey::F1), false);
    assert!(press(&mut scene, ch("r"), false));
    assert!(scene.chat_open() && scene.chat_has_keys(), "the chat opens, as today");
    assert!(scene.guide_open(), "the guide stays open");
    let _ = std::fs::remove_dir_all(&dir);
}

/// R's reply stays in view while the user takes the keys back to press K, D
/// or Q (the merge review, Nov 30 2026): with the room, the open chat has
/// its own column beside the stop and its grading, whichever has the keys;
/// closing the chat gives the stop the whole reader back.
#[test]
fn an_open_chat_keeps_the_pane_when_the_card_takes_the_keys_back() {
    let (mut scene, dir) = debriefing("reply-keys-back");
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "a page stop and its grading have the reader");
    let alone = scene.layout.side.unwrap();
    assert!(press(&mut scene, ch("r"), false));
    assert!(scene.chat_has_keys());
    assert_eq!(scene.pane_shows(), PaneShows::Split, "the chat beside the stop");
    scene.debrief_chat_keys(false); // a click on the stop, or Esc in the empty box
    assert!(!scene.chat_has_keys());
    assert_eq!(scene.pane_shows(), PaneShows::Split, "the reply stays in view");
    let (stop, chat) = (scene.debrief_pane_rect().unwrap(), scene.chat_pane_rect().unwrap());
    assert!(!stop.overlaps(&chat) && chat.w >= 380.0, "{stop:?} {chat:?}");
    scene.toggle_chat();
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "closing the chat brings the stop back alone");
    assert_eq!(scene.layout.side, Some(alone));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_debriefs_keys_still_act_with_the_guide_open() {
    let (mut scene, dir) = debriefing("keys");
    let now = Instant::now();
    press(&mut scene, named(NamedKey::F1), false);
    for (key, shift) in [(ch("k"), false), (ch("d"), false), (ch("q"), false), (ch("K"), true), (named(NamedKey::ArrowLeft), false), (named(NamedKey::ArrowRight), false)] {
        assert!(!scene.guide_key(&key, false, shift, false, now), "the guide leaves {key:?} to the debrief");
    }
    let at = scene.debrief.as_ref().unwrap().at;
    assert!(press(&mut scene, named(NamedKey::ArrowRight), false));
    let then = scene.debrief.as_ref().unwrap().at;
    assert!(then > at, "→ steps the debrief");
    assert!(press(&mut scene, named(NamedKey::ArrowLeft), false));
    // ← may step over a page done before it opened (Far away).
    assert!(scene.debrief.as_ref().unwrap().at < then, "← steps back");
    assert!(press(&mut scene, ch("d"), false), "D reaches the debrief");
    assert!(press(&mut scene, ch("k"), false), "K reaches the debrief");
    assert!(press(&mut scene, ch("q"), false), "Q reaches the debrief");
    assert!(press(&mut scene, ch("K"), true), "⇧K reaches the debrief");
    assert!(scene.guide_open());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn in_a_debrief_with_room_the_guide_sits_beside_the_stop() {
    let (mut scene, dir) = debriefing("float");
    press(&mut scene, named(NamedKey::F1), false);
    let r = scene.guide_rect().expect("placed");
    assert!(!scene.guide_in_pane(), "on the left side at 2560");
    let reader = scene.layout.side.expect("the reader");
    assert_eq!(scene.pane_shows(), PaneShows::Debrief, "the stop still shows");
    assert!(!r.overlaps(&reader), "clear of the stop");
    assert!(r.y >= scene.layout.top.bottom(), "and of the header");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn in_a_small_window_the_guide_covers_the_pane() {
    let (mut scene, dir) = debriefing("small");
    scene.resize(560.0, 480.0, 1.0);
    press(&mut scene, named(NamedKey::F1), false);
    assert!(scene.guide_in_pane());
    let (r, notes) = (scene.guide_rect().unwrap(), scene.layout.notes);
    assert!(r.contains(notes.x, notes.y) && r.contains(notes.right() - 1.0, notes.bottom() - 1.0), "covers the pane: {r:?} {notes:?}");
    // All of the reader's room, so a step reads whole; the header and the
    // keys stay.
    let reader = scene.layout.side.expect("the reader");
    assert_eq!((r.x, r.y, r.w, r.h), (reader.x, reader.y, reader.w, reader.h));
    assert!(r.w >= 560.0 && r.y >= scene.layout.top.bottom() && r.bottom() <= scene.layout.panel.y, "{r:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn outside_a_debrief_the_guide_uses_the_side_pane() {
    let (mut scene, dir) = map_scene("pane");
    scene.resize(2560.0, 1400.0, 1.0);
    press(&mut scene, named(NamedKey::F1), false);
    assert!(scene.guide_in_pane());
    let (r, notes) = (scene.guide_rect().unwrap(), scene.layout.notes);
    assert_eq!((r.x, r.y, r.w), (notes.x, notes.y, notes.w), "in the notes' place");
    assert!(r.bottom() >= notes.bottom() && !r.overlaps(&scene.layout.board), "and This link's, not What's running's");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn health_opened_over_the_guide_shows_and_esc_brings_the_guide_back() {
    let (mut scene, dir) = map_scene("health-over");
    scene.resize(2560.0, 1400.0, 1.0);
    press(&mut scene, named(NamedKey::F1), false);
    assert!(scene.open_health(Instant::now()));
    assert_eq!(scene.pane_shows(), PaneShows::Health, "HEALTH, which has the keys, is what shows");
    assert!(!scene.guide_shown(), "no outline for a guide under it");
    scene.health_key(&named(NamedKey::Escape), false, false, false, Instant::now());
    assert_eq!(scene.pane_shows(), PaneShows::Guide, "Esc closes HEALTH; the guide is back");
    assert!(scene.open_health(Instant::now()));
    assert!(press(&mut scene, named(NamedKey::F1), false));
    assert_eq!(scene.pane_shows(), PaneShows::Guide, "F1 over HEALTH brings the guide forward");
    assert!(scene.guide_open());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_steps_target_is_found_at_desktop_screen() {
    let (mut scene, dir) = debriefing("targets");
    press(&mut scene, named(NamedKey::F1), false);
    for target in Target::ALL {
        // Shown while its own chapter is open, or the notes are (below);
        // the first walk's own need their state: a selected card, Find or
        // the review list open (`walk_tests.rs`, and the card below).
        if matches!(target, Target::MapKey | Target::Reading | Target::Cell | Target::FindBox | Target::ReviewList) {
            continue;
        }
        // The debrief has the window: the map's own say so (and are found
        // once it closes, below).
        if matches!(target, Target::DoneRow | Target::Hub) {
            assert!(scene.guide_target(target).is_none(), "{target:?} isn't drawn under the debrief");
            assert!(scene.guide_why_not(target).contains("Esc closes it"), "{target:?}: {}", scene.guide_why_not(target));
            continue;
        }
        assert!(scene.guide_target(target).is_some(), "{target:?} at 2560 in a debrief");
    }
    // The reading panel holds the page's notes again once the guide and
    // the debrief close.
    press(&mut scene, named(NamedKey::Escape), false);
    scene.close_debrief();
    for target in [Target::DoneRow, Target::Hub, Target::Reading] {
        assert!(scene.guide_target(target).is_some(), "{target:?} with the debrief closed");
    }
    // A selected card is outlined where it's drawn.
    scene.go("claim", Instant::now(), false);
    let card =[crate::plex::Group::Children, crate::plex::Group::Parents, crate::plex::Group::Jumps, crate::plex::Group::Siblings]
        .into_iter()
        .find_map(|g| scene.layout.group(g).and_then(|l| l.cells.first().map(|(i, r)| (g, *i, *r))));
    let (group, i, rect) = card.expect("a card on the map");
    scene.selection = crate::plex::Selection::Cell(group, i);
    assert_eq!(scene.guide_target(Target::Cell), Some(rect), "the selected card");
    scene.selection = crate::plex::Selection::Center;
    assert_eq!(scene.guide_target(Target::Cell), None, "no card selected: none");
    scene.guide_open_at("map-key");
    assert!(scene.guide_target(Target::MapKey).is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn each_steps_outline_is_inside_the_window_or_said_in_words() {
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        let (mut scene, dir) = debriefing(&format!("inside-{w}"));
        scene.resize(w, h, 1.0);
        press(&mut scene, named(NamedKey::F1), false);
        let window = crate::plex::Rect::new(0.0, 0.0, w, h);
        for id in ["start", "debrief", "labels", "lineage", "map-key"] {
            scene.guide_open_at(id);
            press(&mut scene, ch("w"), false);
            let steps = scene.guide_chapter().unwrap().steps.len();
            for step in 0..steps {
                scene.guide.as_mut().unwrap().step = step;
                let (outline, note) = scene.guide_outline();
                match outline {
                    Some(r) => assert!(r.x >= 0.0 && r.y >= 0.0 && r.right() <= window.w && r.bottom() <= window.h, "{w}x{h} {id} step {}: {r:?}", step + 1),
                    None => assert!(note.as_deref().is_some_and(|n| !n.is_empty()), "{w}x{h} {id} step {}: no outline and no words", step + 1),
                }
            }
            press(&mut scene, named(NamedKey::Escape), false);
            press(&mut scene, named(NamedKey::F1), false);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn step_five_outlines_the_page_in_the_reader() {
    let (mut scene, dir) = debriefing("step5-page");
    press(&mut scene, named(NamedKey::F1), false);
    press(&mut scene, ch("w"), false);
    scene.guide.as_mut().unwrap().step = 4;
    assert_eq!(scene.guide_chapter().unwrap().steps[4].target, Target::CardBody);
    let (outline, _) = scene.guide_outline();
    let card = scene.debrief_pane_rect().expect("the stop is in the reader");
    assert!(outline.is_some_and(|r| card.contains(r.x + r.w / 2.0, r.y + r.h / 2.0)), "{outline:?} in {card:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// With the page window open, a step pointing at the side panel is
/// outlined inside the page window (not "Not on screen"), and drawn there,
/// not in the main window. A debrief has the main window, so its steps are
/// outlined and drawn in that one.
#[test]
fn steps_on_the_side_panel_are_outlined_in_the_page_window() {
    let Some(gpu) = delve_render::shared_gpu::test_gpu() else { return };
    let (mut scene, dir) = debriefing("guide-page");
    scene.open_page_window(720.0, 1280.0, 1.0);
    press(&mut scene, named(NamedKey::F1), false);
    press(&mut scene, ch("w"), false);
    // In the debrief, step 4: the grading, in the main window's reader.
    let reader = scene.layout.side.expect("the reader");
    assert!(reader.x < crate::plex::PAGE_X, "{reader:?}");
    let steps = scene.guide_chapter().unwrap().steps.len();
    for step in 0..steps {
        scene.guide.as_mut().unwrap().step = step;
        let (outline, note) = scene.guide_outline();
        assert!(!note.as_deref().is_some_and(|n| n.starts_with("Not on screen")), "step {}: {note:?}", step + 1);
        assert!(outline.is_none_or(|r| r.right() <= scene.layout.size.0 && r.bottom() <= scene.layout.size.1), "step {}: {outline:?}", step + 1);
    }
    scene.guide.as_mut().unwrap().step = 3;
    let (outline, note) = scene.guide_outline();
    let r = outline.unwrap_or_else(|| panic!("step 4 outlined, not: {note:?}"));
    assert!(r.x >= reader.x && r.y >= reader.y && r.right() <= reader.right() && r.bottom() <= reader.bottom(), "inside the reader: {r:?} in {reader:?}");
    scene.frame(&gpu, Instant::now());
    assert!(!scene.guide_outline_quads(&gpu, Instant::now()).is_empty(), "the main window draws it");
    assert!(scene.on_page(|scene| scene.guide_outline_quads(&gpu, Instant::now())).is_empty(), "the page window doesn't");
    // Closed, the side panel is the page window's again: a step on it is
    // outlined and drawn there only.
    press(&mut scene, named(NamedKey::Escape), false);
    scene.close_debrief();
    let side = scene.layout.side.expect("the side panel, in the page window");
    assert!(side.x >= crate::plex::PAGE_X);
    scene.guide_open_at("debrief");
    press(&mut scene, ch("w"), false);
    let chapter = scene.guide_chapter().unwrap();
    let step = chapter.steps.iter().position(|s| s.target == Target::DoneRow).expect("a step on What's running");
    scene.guide.as_mut().unwrap().step = step;
    let (outline, note) = scene.guide_outline();
    let r = outline.unwrap_or_else(|| panic!("What's running outlined, not: {note:?}"));
    assert!(r.x >= side.x && r.y >= side.y && r.right() <= side.right() && r.bottom() <= side.bottom(), "inside the page window: {r:?} in {side:?}");
    scene.frame(&gpu, Instant::now());
    assert!(scene.guide_outline_quads(&gpu, Instant::now()).is_empty(), "the main window doesn't draw it");
    assert!(!scene.on_page(|scene| scene.guide_outline_quads(&gpu, Instant::now())).is_empty(), "the page window does");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn step_four_outlines_the_grading_in_the_reader() {
    let (mut scene, dir) = debriefing("step4");
    press(&mut scene, named(NamedKey::F1), false);
    press(&mut scene, ch("w"), false);
    scene.guide.as_mut().unwrap().step = 3;
    assert_eq!(scene.guide_chapter().unwrap().steps[3].target, Target::PaneGrading);
    let (outline, _) = scene.guide_outline();
    let notes = scene.layout.notes;
    assert!(outline.is_some_and(|r| r.contains(notes.x + notes.w / 2.0, notes.y + notes.h / 2.0)), "{outline:?} round {notes:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn step_four_with_the_chat_open_says_to_close_it() {
    let (mut scene, dir) = debriefing("step4-chat");
    scene.toggle_chat();
    press(&mut scene, named(NamedKey::F1), false);
    press(&mut scene, ch("w"), false);
    scene.guide.as_mut().unwrap().step = 3;
    // With the room, the chat is beside the stop: the grading is outlined.
    assert!(scene.guide_outline().0.is_some_and(|r| !r.overlaps(&scene.chat_pane_rect().unwrap())), "clear of the chat");
    // Without it, the chat covers the grading.
    scene.resize(560.0, 480.0, 1.0);
    scene.debrief_chat_keys(true);
    assert_eq!(scene.pane_shows(), PaneShows::Chat);
    let (outline, note) = scene.guide_outline();
    assert!(outline.is_none(), "the grading isn't showing");
    assert!(note.is_some_and(|n| n.contains("Ctrl+J")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_outline_reaches_three_to_one_in_both_palettes() {
    // Silicon rig's two palettes, as the scene applies them.
    let (mut scene, dir) = map_scene("outline");
    scene.set_palette(Palette::Dark);
    let dark = scene.theme.clone();
    scene.set_palette(Palette::Light);
    let light = scene.theme.clone();
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(dark.die, light.die);
    assert_eq!(outline_colour(&dark, Palette::Dark), dark.ink_bright, "ink_bright on dark");
    for (t, palette) in [(dark.clone(), Palette::Dark), (light, Palette::Light)] {
        let c = outline_colour(&t, palette);
        for (name, bg) in [("die", t.die), ("bench", t.bench), ("terminal", t.screen)] {
            assert!(contrast(c, bg) >= 3.0, "{palette:?} outline on {name}: {:.2}", contrast(c, bg));
        }
    }
}
