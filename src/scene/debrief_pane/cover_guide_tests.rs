//! The guide (F1) over the reader holds K, D, Q, Shift+K and Ctrl+L, as the
//! narrow list does; beside it, they act. Each case in Map and in Page.

use super::*;

const NARROW: [(f32, f32); 2] = [(560.0, 480.0), (620.0, 900.0)];
const WIDE: (f32, f32) = (2560.0, 1440.0);
const GUIDE: &str = "Esc, then decide: the guide is over the stop";
const LIST: &str = "Esc, then decide: the list is over the stop";

fn label_key(r: &mut Review) {
    key_with(&mut r.app, Key::Character("l".into()), None, ModifiersState::CONTROL);
}

/// K, D, Q, Shift+K and Ctrl+L, and the bar's caps for them, all say
/// `words`, write nothing, open no list and leave the stop where it is.
fn all_refused(r: &mut Review, at: usize, words: &str, why: &str) {
    let (before, count) = (r.files(), r.page_count());
    let focus = r.app.scene.focus.clone();
    let scroll = r.app.scene.debrief_scrolled();
    for (key, cap) in [("k", "K"), ("d", "D"), ("q", "Q"), ("K", "Shift+K"), ("l", "Ctrl+L")] {
        for by_cap in [false, true] {
            // (So what's said next was said by this press.)
            r.app.scene.say("nothing yet".into(), false);
            if !by_cap && key == "l" {
                label_key(r);
            } else if !by_cap {
                r.key(key);
            } else if r.cap_spot(cap).is_some() {
                r.click_cap(cap);
            } else {
                continue;
            }
            assert!(r.said().starts_with(words), "{why}, {cap}, cap {by_cap}: {:?}", r.said());
            r.frame();
            assert!(r.app.scene.label_list().is_none(), "{why}, {cap}: no label list");
            assert_eq!((r.files(), r.page_count()), (before.clone(), count), "{why}, {cap}: wrote nothing");
            assert_eq!((r.at(), &r.app.scene.focus), (at, &focus), "{why}, {cap}: moved nothing");
            assert_eq!(r.app.scene.debrief_scrolled(), scroll, "{why}, {cap}: scrolled nothing");
        }
    }
}

fn guide(r: &mut Review, open: bool) {
    named(&mut r.app, if open { NamedKey::F1 } else { NamedKey::Escape });
    r.frame();
    assert_eq!(r.app.scene.guide_rect().is_some(), open, "{}: the guide", r.view);
    assert!(r.app.scene.debrief_open(), "{}: still in the debrief", r.view);
}

fn the_guide_on_the_stop_holds_decisions(page: bool) {
    let Some(mut r) = review_with("guide-stop", page, |_| {}) else { return };
    for (w, h) in NARROW {
        r.app.scene.resize(w, h, 1.0);
        for at in [1, 2] {
            r.stop(at);
            let why = format!("{} {w}x{h} stop {at}", r.view);
            guide(&mut r, true);
            all_refused(&mut r, at, GUIDE, &why);
            r.key("k");
            guide(&mut r, false);
            assert!(!r.said().contains("then decide"), "{why}: said goes with the guide: {}", r.said());
            r.agrees_on(if at == 1 { "far" } else { "evidence" });
        }
    }
}

#[test]
fn the_guide_on_the_stop_holds_decisions_in_map() {
    the_guide_on_the_stop_holds_decisions(false);
}

#[test]
fn the_guide_on_the_stop_holds_decisions_in_page() {
    the_guide_on_the_stop_holds_decisions(true);
}

/// L, then F1: the list is under the guide. What's said names what's on
/// top, as that changes, also when the list refused first.
fn the_guide_over_the_list_holds_decisions(page: bool) {
    let Some(mut r) = review_with("guide-list", page, |_| {}) else { return };
    for (w, h) in NARROW {
        r.app.scene.resize(w, h, 1.0);
        for refused_first in [false, true] {
            r.stop(2);
            let why = format!("{} {w}x{h}, refused first {refused_first}", r.view);
            r.key("l");
            r.frame();
            if refused_first {
                r.key("k");
                assert!(r.said().starts_with(LIST), "{why}: {}", r.said());
            }
            guide(&mut r, true);
            assert!(!r.said().contains("the list is over"), "{why}: the guide is on top: {}", r.said());
            all_refused(&mut r, 2, GUIDE, &why);
            r.key("k");
            guide(&mut r, false);
            assert!(!r.said().contains("the guide is over"), "{why}: the guide went: {}", r.said());
            assert_eq!(r.app.scene.debrief_chosen(), Some(2), "{why}: the list is back");
            all_refused(&mut r, 2, LIST, &why);
            named(&mut r.app, NamedKey::Escape);
            r.frame();
            assert!(!r.said().contains("then decide"), "{why}: {}", r.said());
            r.agrees_on("evidence");
        }
    }
}

#[test]
fn the_guide_over_the_list_holds_decisions_in_map() {
    the_guide_over_the_list_holds_decisions(false);
}

#[test]
fn the_guide_over_the_list_holds_decisions_in_page() {
    the_guide_over_the_list_holds_decisions(true);
}

/// The guide's steps outline where things are now: the grading by its own
/// words under the title, K, D and Q on the bar under the reader, and
/// Shift+K and C on the one along the bottom.
fn the_guide_points_at_the_grading_and_the_bar(page: bool) {
    let Some(mut r) = review_with("guide-points", page, |_| {}) else { return };
    let target = |name: &str| crate::guide::Target::parse(name).unwrap_or_else(|| panic!("no target {name:?}"));
    let inside = |a: Rect, b: Rect| a.x >= b.x && a.right() <= b.right() && a.y >= b.y && a.bottom() <= b.bottom();
    for (w, h) in [WIDE, (1440.0, 700.0), NARROW[0]] {
        r.app.scene.resize(w, h, 1.0);
        // (From the top: the last size left it scrolled.)
        r.stop(1);
        r.stop(2);
        let why = format!("{} {w}x{h}", r.view);
        let spot = |r: &Review, name: &str| r.app.scene.guide_target(target(name)).unwrap_or_else(|| panic!("{why}: {name} isn't on screen"));
        let (words, body, grading) = (r.app.scene.debrief_words_rect(), spot(&r, "card-body"), spot(&r, "pane-grading"));
        assert!(inside(grading, body) && grading.h < body.h, "{why}: the grading {grading:?} in {body:?}");
        let first = r.app.scene.debrief_first_piece();
        assert!(grading.y <= first.y && grading.bottom() >= first.y + first.h.min(words.bottom() - first.y), "{why}: {grading:?} round {first:?}");
        let bar = spot(&r, "decision-bar");
        for name in ["Previous", "Keep", "Undo"] {
            let b = r.app.scene.button_spot(&format!("DebriefDecide({name})")).unwrap();
            assert!(inside(b, bar), "{why}: {name} {b:?} in {bar:?}");
        }
        assert_eq!(spot(&r, "card-keys"), r.app.scene.layout.panel, "{why}");
        // Scrolled past, the words it's in are outlined.
        r.app.scene.debrief_scroll(9000.0);
        r.frame();
        if r.app.scene.debrief_scrolled() > first.bottom() - words.y {
            assert_eq!(spot(&r, "pane-grading"), spot(&r, "card-body"), "{why}: scrolled past");
        }
    }
}

#[test]
fn the_guide_points_at_the_grading_and_the_bar_in_map() {
    the_guide_points_at_the_grading_and_the_bar(false);
}

#[test]
fn the_guide_points_at_the_grading_and_the_bar_in_page() {
    the_guide_points_at_the_grading_and_the_bar(true);
}

/// A wide window has the guide beside the reader: every decision acts. One
/// made narrow with it open is covered, and wide again isn't.
fn the_guide_beside_the_stop_holds_nothing(page: bool) {
    let Some(mut r) = review_with("guide-beside", page, |_| {}) else { return };
    r.stop(2);
    guide(&mut r, true);
    let place = r.app.scene.guide_rect().unwrap();
    let reader = r.app.scene.layout.notes;
    assert!(place.right() <= reader.x || place.x >= reader.right(), "{}: {place:?} beside {reader:?}", r.view);
    r.agrees_on("evidence");
    let before = r.files();
    for key in ["k", "d", "q"] {
        let count = r.page_count();
        r.key(key);
        assert!(r.files() != before || r.page_count() > count, "{}: {key} acts: {}", r.view, r.said());
        r.undo();
        assert_eq!((r.files(), r.page_count()), (before.clone(), count), "{}: {key} undone", r.view);
    }
    r.stop(2);
    label_key(&mut r);
    r.frame();
    assert_eq!(r.app.scene.label_list().map(|l| l.0).as_deref(), Some("evidence"), "{}: Ctrl+L: {}", r.view, r.said());
    named(&mut r.app, NamedKey::Escape);
    // (Shift+K keeps Far away, the strong one.)
    r.key("K");
    assert!(!r.text("far").contains("from: agent"), "{}: Shift+K acts: {}", r.view, r.said());
    r.undo();
    r.stop(2);
    r.app.scene.resize(NARROW[0].0, NARROW[0].1, 1.0);
    r.frame();
    let view = r.view;
    all_refused(&mut r, 2, GUIDE, view);
    r.key("k");
    r.app.scene.resize(WIDE.0, WIDE.1, 1.0);
    r.frame();
    assert!(!r.said().contains("then decide"), "{}: beside it again: {}", r.view, r.said());
    r.agrees_on("evidence");
}

#[test]
fn the_guide_beside_the_stop_holds_nothing_in_map() {
    the_guide_beside_the_stop_holds_nothing(false);
}

#[test]
fn the_guide_beside_the_stop_holds_nothing_in_page() {
    the_guide_beside_the_stop_holds_nothing(true);
}
