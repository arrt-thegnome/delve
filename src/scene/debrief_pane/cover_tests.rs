//! What the debrief's screen covers takes no key or click, what opens over
//! it shows, and a page outside the run is read from any stop. On
//! `entry_tests.rs`'s review, in both views, through its keys and clicks.

use super::*;
use crate::scene::like_this::testlib::indexed_scene;
use winit::keyboard::{KeyCode, PhysicalKey};

const WIDE: (f32, f32) = (1440.0, 900.0);
const NARROW: (f32, f32) = (560.0, 480.0);

fn row(app: &App, at: usize) -> Option<Rect> {
    app.scene.button_spot(&format!("DebriefStop({at})"))
}

/// The answer links a page outside the run too.
fn run_naming_the_claim() -> crate::debrief::Debrief {
    let mut run = by_hand();
    run.answer = "It rests on [[Evidence]], not [[The claim]].".into();
    run
}

fn reopen(r: &mut Review, run: crate::debrief::Debrief) {
    r.app.scene.close_debrief();
    assert!(r.app.scene.open_debrief_with(card("2", State::Done, Some("x")), run, now()));
    r.frame();
}

/// A preview shows, with its way back, and nothing is decided in it.
fn previews(r: &mut Review, at: usize, title: &str) {
    r.frame();
    assert_eq!(r.at(), at, "{}: the stop is kept", r.view);
    for words in [format!("PREVIEW · {title}"), "RETURN TO REVIEW".to_string()] {
        assert!(r.app.scene.drew(&words), "{} stop {at}: {words}, on {}: {}", r.view, r.app.scene.focus, r.said());
    }
    let before = r.files();
    for key in ["k", "d", "q", "K"] {
        r.key(key);
        assert_eq!(r.files(), before, "{} stop {at}: {key} waits", r.view);
        assert!(r.said().contains("preview"), "{} stop {at} {key}: {}", r.view, r.said());
    }
}

/// A key held down: its first press and three repeats.
pub(super) fn hold(app: &mut App, key: Key, code: KeyCode, text: Option<&str>) {
    app.modifiers = ModifiersState::empty();
    for repeat in [false, true, true, true] {
        app.key_press(Win::Main, &key, PhysicalKey::Code(code), text, repeat);
    }
}

fn open_studio(r: &mut Review) {
    key_with(&mut r.app, Key::Character("D".into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
    r.frame();
    assert!(r.app.scene.studio_open(), "{}: Studio opens over it", r.view);
}

// ---- what's under it ----

#[test]
fn like_this_rows_take_no_click_under_the_debrief() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(2560.0, 1400.0), WIDE] {
        let (scene, dir) = indexed_scene("under-debrief", w, h);
        let (mut app, _dir) = app_of(scene, dir);
        app.scene.frame(&gpu, now());
        let rows = app.scene.like_hits();
        assert!(!rows.is_empty(), "{w}x{h}: its rows were drawn on the map");
        assert!(app.scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now()));
        for framed in [false, true] {
            if framed {
                app.scene.frame(&gpu, now());
            }
            for (spot, _) in &rows {
                click(&mut app, spot.mid());
                assert_eq!(app.scene.like_chosen(), None, "{w}x{h}, framed {framed}: the list stays shut");
                assert!(app.scene.debrief_open());
            }
        }
        app.scene.close_debrief();
        app.scene.go("claim", now(), true);
        app.scene.frame(&gpu, now());
        let spot = app.scene.like_hits()[0].0;
        click(&mut app, spot.mid());
        assert!(app.scene.like_has_keys(), "{w}x{h}: back on the map they answer again");
    }
}

/// Ctrl+L labels the page being read, whatever the map under it has
/// selected, and its list opens by the words.
#[test]
fn the_label_list_is_for_the_page_read() {
    in_each_view("label-read", |mut r| {
        for (w, h) in [(2560.0, 1440.0), WIDE, NARROW] {
            r.app.scene.resize(w, h, 1.0);
            // (At the answer, the page read is a preview.)
            for (at, page, link) in [(2, "evidence", "claim"), (0, "claim", "evidence")] {
                r.stop(1);
                r.stop(at);
                r.app.scene.go(page, now(), true);
                r.frame();
                assert!(r.app.scene.select_link(link), "{}: the map under it has a link chosen", r.view);
                let before = r.files();
                key_with(&mut r.app, Key::Character("l".into()), None, ModifiersState::CONTROL);
                r.frame();
                let (id, is_link, list) = r.app.scene.label_list().unwrap_or_else(|| panic!("{} {w}x{h}: it opens: {}", r.view, r.said()));
                assert_eq!((id.as_str(), is_link), (page, false), "{} {w}x{h}", r.view);
                let reader = r.app.scene.layout.notes;
                assert!(reader.contains(list.mid().0, list.mid().1), "{} {w}x{h}: {list:?} by the words in {reader:?}", r.view);
                assert!(r.app.scene.drew("PAGE LABEL"), "{}", r.view);
                r.key("2");
                let wrote: Vec<String> = r.files().into_iter().zip(&before).filter(|(now, was)| now != *was).map(|((id, _), _)| id).collect();
                assert_eq!(wrote, [page], "{} {w}x{h}: {}", r.view, r.said());
                r.undo();
                assert_eq!(r.files(), before, "{}: one undo", r.view);
            }
        }
    });
}

// ---- what's over it ----

#[test]
fn studio_shows_over_the_debrief_docked_and_expanded() {
    in_each_view("studio-over", |mut r| {
        for ((w, h), list) in [((2560.0, 1440.0), false), (WIDE, false), (NARROW, false), (NARROW, true)] {
            r.app.scene.resize(w, h, 1.0);
            r.stop(2);
            if list {
                r.key("l");
                r.frame();
                assert!(row(&r.app, 2).is_some(), "{}: the list is open", r.view);
            }
            open_studio(&mut r);
            let docked = r.app.scene.studio_rect();
            assert!(r.app.scene.drew_in(docked).iter().any(|w| w == "STUDIO"), "{} {w}x{h}, list {list}: docked", r.view);
            if w < 660.0 {
                assert!(row(&r.app, 2).is_none(), "{}: the list isn't drawn over it", r.view);
            }
            key_with(&mut r.app, Key::Character("p".into()), None, ModifiersState::ALT);
            r.frame();
            let sheet = r.app.scene.studio_rect();
            assert!(r.app.scene.drew_in(sheet).iter().any(|w| w == "COMMAND STUDIO"), "{} {w}x{h}, list {list}: the sheet", r.view);
            assert!(r.app.scene.drew("STOP 2 OF 4"), "{} {w}x{h}, list {list}: the stop is still behind it", r.view);
            let files = r.files();
            named(&mut r.app, NamedKey::Escape);
            r.frame();
            assert!(!r.app.scene.studio_open() && r.app.scene.debrief_open(), "{}: Esc closes Studio alone", r.view);
            assert_eq!((r.at(), r.files()), (2, files), "{}", r.view);
            if list {
                named(&mut r.app, NamedKey::Escape);
                r.frame();
            }
            r.agrees_on("evidence");
        }
    });
}

/// With the guide or Studio over a narrow window's reader, the list's
/// button says what's in its way.
#[test]
fn the_lists_button_says_whats_over_the_reader() {
    in_each_view("list-covered", |mut r| {
        r.app.scene.resize(NARROW.0, NARROW.1, 1.0);
        for (over, says) in [("studio", "Studio is over the list"), ("guide", "The guide is over the list")] {
            r.stop(2);
            if over == "studio" {
                open_studio(&mut r);
            } else {
                named(&mut r.app, NamedKey::F1);
                r.frame();
            }
            let b = r.app.scene.button_spot("DebriefList").expect("the button");
            click(&mut r.app, b.mid());
            r.frame();
            assert!(r.said().contains(says), "{} {over}: {}", r.view, r.said());
            named(&mut r.app, NamedKey::Escape);
            r.frame();
            assert!(row(&r.app, 2).is_none(), "{} {over}: no list turns up after it", r.view);
            r.agrees_on("evidence");
        }
    });
}

// ---- a page outside the run ----

#[test]
fn the_page_already_centred_is_a_preview_too() {
    for page in [false, true] {
        let Some(mut r) = review_with("outside-centred", page, |_| {}) else { return };
        for (at, back) in [(0, "esc"), (0, "button"), (0, "row"), (4, "esc")] {
            // Opened first, it's at the answer with the map on The claim,
            // which no page stop is. (Opened again, it resumes at a stop.)
            reopen(&mut r, run_naming_the_claim());
            if (r.at(), r.app.scene.focus.as_str()) != (at, "claim") {
                r.stop(3);
                r.stop(at);
            }
            assert_eq!(r.app.scene.focus, "claim", "{}", r.view);
            let left = r.app.scene.debrief.as_ref().unwrap().unvisited_count();
            r.click_page("claim");
            previews(&mut r, at, "THE CLAIM");
            match back {
                "esc" => named(&mut r.app, NamedKey::Escape),
                "button" => {
                    let b = r.app.scene.button_spot("DebriefReturn").expect("the button");
                    click(&mut r.app, b.mid());
                }
                _ => {
                    let b = row(&r.app, 0).expect("the answer's row");
                    click(&mut r.app, b.mid());
                }
            }
            r.frame();
            assert!(r.app.scene.debrief_open() && !r.app.scene.drew("RETURN TO REVIEW"), "{}: {back}", r.view);
            assert_eq!((r.at(), r.app.scene.focus.as_str()), (at, "claim"), "{}: {back}", r.view);
            assert_eq!(r.app.scene.debrief.as_ref().unwrap().unvisited_count(), left, "{}: no visit", r.view);
            // On from it to a page of the run: that stop, no preview.
            r.click_page("claim");
            r.app.scene.go("far", now(), true);
            r.agrees_on("far");
        }
        // The map's row for it, where no link goes to it.
        if !page {
            reopen(&mut r, by_hand());
            r.stop(3);
            r.stop(0);
            let b = r.app.scene.button_spot("DebriefPage(\"claim\")").expect("its dashed row");
            click(&mut r.app, b.mid());
            previews(&mut r, 0, "THE CLAIM");
        }
        // At a fix the page is the stop's own: no preview of it.
        r.stop(3);
        r.app.scene.go("claim", now(), true);
        r.frame();
        assert!(!r.app.scene.drew("RETURN TO REVIEW"), "{}", r.view);
    }
}

/// From one preview back to the page the map started on: that page, as its
/// link or row says, then Esc to the stop. Back ends the preview.
#[test]
fn the_page_left_is_a_preview_when_gone_to_from_another() {
    let linked = |dir: &std::path::Path| {
        std::fs::write(dir.join("pages/topic.md"), "---\ntitle: Topic\nparents:\n  - library\n---\nSee [[The claim]].\n").unwrap();
    };
    for page in [false, true] {
        let Some(mut r) = review_with("outside-back", page, linked) else { return };
        for at in [0, 4] {
            for by in ["link", "row", "find", "history"] {
                r.stop(3);
                r.stop(at);
                r.click_page("topic");
                previews(&mut r, at, "TOPIC");
                match by {
                    "link" => {
                        assert!(!r.app.scene.link_spots("claim").is_empty(), "{}: Topic links it", r.view);
                        r.click_page("claim");
                    }
                    // (Only the map has a row for it.)
                    "row" if !page => {
                        let b = r.app.scene.button_spot("DebriefPage(\"claim\")").expect("its dashed row");
                        click(&mut r.app, b.mid());
                    }
                    "history" => {
                        named(&mut r.app, NamedKey::Backspace);
                        r.frame();
                        assert!(!r.app.scene.drew("RETURN TO REVIEW"), "{} stop {at}: Back ends it", r.view);
                        assert_eq!((r.at(), r.app.scene.focus.as_str()), (at, "claim"), "{}", r.view);
                        continue;
                    }
                    _ => r.app.scene.go("claim", now(), true),
                }
                previews(&mut r, at, "THE CLAIM");
                named(&mut r.app, NamedKey::Escape);
                r.frame();
                assert!(r.app.scene.debrief_open() && !r.app.scene.drew("RETURN TO REVIEW"), "{} stop {at} {by}", r.view);
                assert_eq!((r.at(), r.app.scene.focus.as_str()), (at, "claim"), "{} {by}", r.view);
            }
        }
    }
}

#[test]
fn an_outside_page_opens_from_a_stop_whose_page_is_gone() {
    in_each_view("outside-gone", |mut r| {
        let evidence = r.text("evidence");
        for comes_back in [false, true] {
            r.stop(1);
            r.stop(2);
            std::fs::remove_file(r.dir.join("pages/evidence.md")).unwrap();
            r.app.scene.reload();
            r.frame();
            assert!(r.app.scene.drew("ITS PAGE IS GONE FROM THE MAP") && !r.app.scene.drew("RETURN TO REVIEW"), "{}", r.view);
            let was = r.app.scene.focus.clone();
            let other = if was == "topic" { "claim" } else { "topic" };
            r.app.scene.go(other, now(), true);
            previews(&mut r, 2, if other == "topic" { "TOPIC" } else { "THE CLAIM" });
            if comes_back {
                std::fs::write(r.dir.join("pages/evidence.md"), &evidence).unwrap();
                r.app.scene.reload();
                r.frame();
            }
            named(&mut r.app, NamedKey::Escape);
            r.frame();
            assert!(r.app.scene.debrief_open() && !r.app.scene.drew("RETURN TO REVIEW"), "{}: Esc goes back to it", r.view);
            assert_eq!(r.at(), 2, "{}", r.view);
            if comes_back {
                r.agrees_on("evidence");
            } else {
                assert_eq!(r.app.scene.focus, was, "{}", r.view);
                assert!(r.app.scene.drew("ITS PAGE IS GONE FROM THE MAP"), "{}", r.view);
                std::fs::write(r.dir.join("pages/evidence.md"), &evidence).unwrap();
                r.app.scene.reload();
            }
        }
    });
}

/// The page a preview would go back to was deleted meanwhile: Esc still
/// ends the preview.
#[test]
fn a_preview_ends_when_the_page_left_is_gone() {
    in_each_view("left-gone", |mut r| {
        r.stop(1);
        r.stop(0);
        r.click_page("topic");
        std::fs::remove_file(r.dir.join("pages/far.md")).unwrap();
        r.app.scene.reload();
        previews(&mut r, 0, "TOPIC");
        named(&mut r.app, NamedKey::Escape);
        r.frame();
        assert!(r.app.scene.debrief_open() && !r.app.scene.drew("RETURN TO REVIEW"), "{}", r.view);
        assert_eq!(r.at(), 0, "{}", r.view);
    });
}

// ---- keys under the list, and held ----

#[test]
fn the_stop_under_the_open_list_stays_where_it_is() {
    in_each_view("list-arrows", |mut r| {
        r.app.scene.resize(NARROW.0, NARROW.1, 1.0);
        r.stop(1);
        let left = r.app.scene.debrief.as_ref().unwrap().unvisited_count();
        r.key("l");
        for key in [NamedKey::ArrowRight, NamedKey::ArrowLeft, NamedKey::PageDown, NamedKey::ArrowRight] {
            named(&mut r.app, key);
            r.key(" ");
            r.frame();
            assert_eq!(r.at(), 1, "{}: {key:?}", r.view);
            assert_eq!(r.app.scene.debrief_scrolled(), 0.0, "{}: {key:?}: the covered text stays put", r.view);
        }
        assert_eq!(r.app.scene.debrief.as_ref().unwrap().unvisited_count(), left, "{}: nothing under it was visited", r.view);
        named(&mut r.app, NamedKey::Escape);
        named(&mut r.app, NamedKey::ArrowRight);
        assert_eq!(r.at(), 2, "{}: with the list shut they step", r.view);
    });
}

#[test]
fn a_held_key_switches_the_screen_once() {
    in_each_view("held-switch", |mut r| {
        r.stop(2);
        hold(&mut r.app, Key::Character("v".into()), KeyCode::KeyV, Some("v"));
        assert_eq!(r.app.scene.page_view(), r.view != "page", "{}: V once", r.view);
        r.app.scene.resize(NARROW.0, NARROW.1, 1.0);
        r.frame();
        for opens in [true, false, true] {
            hold(&mut r.app, Key::Character("l".into()), KeyCode::KeyL, Some("l"));
            assert_eq!(r.app.scene.debrief_chosen().is_some(), opens, "{}: L once", r.view);
        }
        // Esc held closes the list, not the debrief with it.
        hold(&mut r.app, Key::Named(NamedKey::Escape), KeyCode::Escape, None);
        assert!(r.app.scene.debrief_open() && r.app.scene.debrief_chosen().is_none(), "{}: Esc once", r.view);
        // Nor does it go on past a preview, or what's over the stop.
        for over in ["preview", "studio", "guide"] {
            r.stop(2);
            match over {
                "preview" => r.app.scene.go("topic", now(), true),
                "studio" => open_studio(&mut r),
                _ => named(&mut r.app, NamedKey::F1),
            }
            r.frame();
            hold(&mut r.app, Key::Named(NamedKey::Escape), KeyCode::Escape, None);
            r.frame();
            assert!(r.app.scene.debrief_open(), "{}: Esc held on the {over} leaves the debrief", r.view);
            r.agrees_on("evidence");
        }
        // Moving still repeats.
        r.stop(0);
        hold(&mut r.app, Key::Named(NamedKey::ArrowRight), KeyCode::ArrowRight, None);
        assert!(r.at() > 1, "{}: → steps on while held", r.view);
    });
}
