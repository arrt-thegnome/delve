//! The whole review by keyboard: Tab goes round what the screen shows in
//! the order it's drawn, what has the keys wears a ring, Enter presses it,
//! and Esc steps out one thing at a time. Told by the ring in the frame, so
//! a focus nobody can see fails. Each case in Map and in Page.

use super::cover_tests::hold;
use super::*;
use winit::keyboard::KeyCode;

const WIDE: (f32, f32) = (2560.0, 1440.0);
const SMALL: (f32, f32) = (560.0, 480.0);

/// Shift with a key.
fn shifted(r: &mut Review, key: Key) {
    key_with(&mut r.app, key, None, ModifiersState::SHIFT);
}

fn tab(r: &mut Review) -> String {
    named(&mut r.app, NamedKey::Tab);
    ringed(r)
}

fn back_tab(r: &mut Review) -> String {
    shifted(r, Key::Named(NamedKey::Tab));
    ringed(r)
}

/// What the ring in a fresh frame is round: a button by its name, a link by
/// its page, "" with no ring. One thing at most.
fn ringed(r: &mut Review) -> String {
    let mut found = r.app.scene.focus_ringed(&r.gpu, now());
    assert!(found.len() <= 1, "{}: one thing has the keys: {found:?}", r.view);
    found.pop().unwrap_or_default()
}

/// Tabs until `name` has the ring.
fn tab_to(r: &mut Review, name: &str) {
    let mut seen = Vec::new();
    for _ in 0..40 {
        let here = tab(r);
        if here == name {
            return;
        }
        seen.push(here);
    }
    panic!("{}: Tab never reached {name}: {seen:?}", r.view);
}

fn enter(r: &mut Review) {
    named(&mut r.app, NamedKey::Enter);
    r.frame();
}

const HEADER: [&str; 4] = ["DebriefView(false)", "DebriefView(true)", "DebriefSummary", "DebriefClose"];
const BAR: [&str; 6] = ["DebriefDecide(Previous)", "DebriefDecide(Next)", "DebriefDecide(Keep)", "DebriefDecide(Doubt)", "DebriefDecide(Question)", "DebriefDecide(Undo)"];

#[test]
fn tab_goes_round_the_screen_as_it_is_drawn() {
    in_each_view("focus-round", |mut r| {
        for size in [WIDE, SMALL] {
            r.app.scene.resize(size.0, size.1, 1.0);
            r.stop(0);
            let head = r.app.scene.layout.top;
            click(&mut r.app, (head.x + 4.0, head.mid().1));
            assert_eq!(ringed(&mut r), "", "{}: no ring before Tab", r.view);
            let mut want: Vec<&str> = HEADER.to_vec();
            want.push(if size == WIDE { "DebriefStop(0)" } else { "DebriefList" });
            want.push("link evidence");
            want.extend(BAR);
            let seen: Vec<String> = want.iter().map(|_| tab(&mut r)).collect();
            assert_eq!(seen, want, "{} {size:?}", r.view);
            assert_eq!(tab(&mut r), want[0], "{}: and round again", r.view);
            for name in want.iter().rev() {
                assert_eq!(back_tab(&mut r), *name, "{} {size:?}: Shift+Tab", r.view);
            }
            assert_eq!((r.at(), r.app.scene.debrief_chosen()), (0, None), "{}: looking moves nothing", r.view);
        }
    });
}

#[test]
fn enter_presses_what_has_the_ring() {
    in_each_view("focus-enter", |mut r| {
        for size in [WIDE, SMALL] {
            r.app.scene.resize(size.0, size.1, 1.0);
            r.stop(1);
            let files = r.files();
            // Keep, then Undo, then on, with the ring staying put.
            tab_to(&mut r, "DebriefDecide(Keep)");
            enter(&mut r);
            assert_ne!(r.text("far"), files[3].1, "{}: kept Far away", r.view);
            assert_eq!((r.text("evidence"), r.at()), (files[2].1.clone(), 2), "{}: moved to Evidence without changing it", r.view);
            tab_to(&mut r, "DebriefDecide(Undo)");
            enter(&mut r);
            assert_eq!(r.files(), files, "{}: undone", r.view);
            assert_eq!(r.at(), 1, "{}: back to Far away", r.view);
            tab_to(&mut r, "DebriefDecide(Next)");
            enter(&mut r);
            assert_eq!((r.at(), ringed(&mut r).as_str()), (2, "DebriefDecide(Next)"), "{}", r.view);
            enter(&mut r);
            assert_eq!(r.at(), 3, "{}: Enter again steps again", r.view);
            // The other view, and back, from the header.
            let was = r.app.scene.page_view();
            tab_to(&mut r, if was { HEADER[0] } else { HEADER[1] });
            enter(&mut r);
            assert_eq!((r.app.scene.page_view(), r.at()), (!was, 3), "{}: the other view", r.view);
            tab_to(&mut r, if was { HEADER[1] } else { HEADER[0] });
            enter(&mut r);
            tab_to(&mut r, "DebriefSummary");
            enter(&mut r);
            assert_eq!((r.app.scene.page_view(), r.at()), (was, 0), "{}: the answer", r.view);
        }
        tab_to(&mut r, "DebriefClose");
        enter(&mut r);
        assert!(!r.app.scene.debrief_open(), "{}: closed", r.view);
    });
}

#[test]
fn a_dim_button_with_the_ring_says_why() {
    in_each_view("focus-dim", |mut r| {
        r.stop(0);
        let before = (r.files(), r.page_count());
        tab_to(&mut r, "DebriefDecide(Keep)");
        enter(&mut r);
        assert!(r.said().contains("This is the answer"), "{}: {}", r.view, r.said());
        assert_eq!((r.files(), r.page_count()), before, "{}", r.view);
    });
}

#[test]
fn the_list_has_the_arrows_and_enter_goes_to_its_choice() {
    in_each_view("focus-rows", |mut r| {
        r.stop(1);
        tab_to(&mut r, "DebriefStop(1)");
        for _ in 0..8 {
            named(&mut r.app, NamedKey::ArrowUp);
        }
        assert_eq!(ringed(&mut r), "DebriefStop(0)", "{}: up to the first row", r.view);
        let mut seen = Vec::new();
        for _ in 0..8 {
            seen.push(ringed(&mut r));
            named(&mut r.app, NamedKey::ArrowDown);
        }
        for at in 0..5 {
            assert!(seen.contains(&format!("DebriefStop({at})")), "{}: stop {at}'s row: {seen:?}", r.view);
        }
        assert_eq!(seen.contains(&"DebriefPage(\"topic\")".to_string()), r.view == "map", "{}: the map's page outside the run: {seen:?}", r.view);
        assert_eq!(r.at(), 1, "{}: choosing isn't going", r.view);
        let left = r.app.scene.debrief.as_ref().unwrap().unvisited_count();
        while ringed(&mut r) != "DebriefStop(2)" {
            named(&mut r.app, NamedKey::ArrowUp);
        }
        enter(&mut r);
        r.agrees_on("evidence");
        assert_eq!(r.app.scene.debrief.as_ref().unwrap().unvisited_count(), left - 1, "{}: a visit", r.view);
        // The row's choice goes along with the steps.
        named(&mut r.app, NamedKey::ArrowRight);
        assert_eq!(ringed(&mut r), "DebriefStop(3)", "{}", r.view);
        // Esc leaves the list before it leaves the review.
        named(&mut r.app, NamedKey::Escape);
        assert_eq!(ringed(&mut r), "", "{}", r.view);
        assert!(r.app.scene.debrief_open(), "{}", r.view);
        named(&mut r.app, NamedKey::Escape);
        assert!(!r.app.scene.debrief_open(), "{}", r.view);
    });
}

#[test]
fn losing_a_map_row_returns_the_ring_and_enter_to_the_current_stop() {
    for size in [WIDE, SMALL] {
        for change in ["key", "header", "reload"] {
            let Some(mut r) = review_with("focus-row-gone", false, |_| {}) else { return };
            r.app.scene.resize(size.0, size.1, 1.0);
            r.stop(1);
            r.key("l");
            named(&mut r.app, NamedKey::ArrowUp);
            assert_eq!(ringed(&mut r), "DebriefPage(\"topic\")");
            match change {
                "key" => r.key("v"),
                "header" => {
                    let steps = if size == SMALL { 4 } else { 3 };
                    for _ in 0..steps {
                        back_tab(&mut r);
                    }
                    assert_eq!(ringed(&mut r), HEADER[1]);
                    enter(&mut r);
                    for _ in 0..steps {
                        tab(&mut r);
                    }
                }
                _ => {
                    std::fs::remove_file(r.dir.join("pages/topic.md")).unwrap();
                    r.app.scene.reload();
                }
            }
            assert_eq!(r.app.scene.page_view(), change != "reload");
            let before = r.files();
            assert_eq!(ringed(&mut r), "DebriefStop(1)", "{size:?} {change}");
            enter(&mut r);
            assert_eq!(r.at(), 1);
            r.agrees_on("far");
            assert_eq!(r.files(), before);
        }
    }
}

#[test]
fn a_row_that_still_exists_keeps_the_ring_after_a_view_switch_or_reload() {
    let Some(mut r) = review_with("focus-row-kept", false, |_| {}) else { return };
    r.stop(1);
    r.key("l");
    named(&mut r.app, NamedKey::ArrowUp);
    r.app.scene.reload();
    assert_eq!(ringed(&mut r), "DebriefPage(\"topic\")");
    named(&mut r.app, NamedKey::ArrowUp);
    assert_eq!(ringed(&mut r), "DebriefStop(0)");
    r.key("v");
    assert_eq!(ringed(&mut r), "DebriefStop(0)");
    enter(&mut r);
    assert_eq!(r.at(), 0);
}

#[test]
fn the_end_opens_the_fix_by_mouse_and_enter_even_if_its_page_is_already_centred() {
    in_each_view("focus-end-fix", |mut r| {
        let mut run = by_hand();
        run.followups.clear();
        let mut other = run.fixes[0].clone();
        other.id = "topic".into();
        other.title = "Topic".into();
        other.note = "A second correction.".into();
        run.fixes.insert(0, other);
        r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), run, now());
        let before = r.files();
        for mouse in [true, false] {
            for (id, at, note) in [("claim", 4, "Its date is wrong."), ("topic", 3, "A second correction.")] {
                r.stop(4);
                named(&mut r.app, NamedKey::ArrowRight);
                r.frame();
                assert!(r.app.scene.drew("REVIEW PROGRESS"));
                if mouse {
                    r.click_link(id);
                } else {
                    tab_to(&mut r, &format!("link {id}"));
                    enter(&mut r);
                }
                assert!(!r.app.scene.drew("REVIEW PROGRESS"), "{} {id} mouse={mouse}", r.view);
                assert_eq!((r.at(), r.app.scene.focus.as_str()), (at, id));
                assert!(r.app.scene.debrief_plain_words().contains(note));
                assert_eq!(r.app.scene.decisions_on(), (false, false, false));
                assert_eq!(r.files(), before);
            }
        }
    });
}

#[test]
fn progress_fix_links_open_each_proposal_for_the_same_page() {
    in_each_view("progress-pair", |mut r| {
        let mut run = by_hand();
        run.followups.clear();
        let mut second = run.fixes[0].clone();
        second.note = "Check the quotation.".into();
        run.fixes.push(second);
        r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), run, now());
        let before = r.files();
        for mouse in [true, false] {
            for (i, note) in [(1, "Check the quotation."), (0, "Its date is wrong.")] {
                r.stop(4);
                named(&mut r.app, NamedKey::ArrowRight);
                r.frame();
                assert!(r.app.scene.drew("REVIEW PROGRESS"));
                let links = r.app.scene.link_spots("claim");
                assert_eq!(links.len(), 2);
                if mouse {
                    click(&mut r.app, links[i].mid());
                    r.frame();
                } else {
                    tab_to(&mut r, "link claim");
                    if i == 1 {
                        assert_eq!(tab(&mut r), "link claim");
                    }
                    enter(&mut r);
                }
                assert_eq!(r.at(), 3 + i, "{} mouse={mouse}", r.view);
                assert!(r.app.scene.debrief_plain_words().contains(note));
                assert_eq!(r.app.scene.decisions_on(), (false, false, false));
                assert_eq!(r.files(), before);
            }
        }
    });
}

#[test]
fn progress_fix_and_waiting_links_to_one_page_open_different_stops() {
    in_each_view("progress-waiting-fix", |mut r| {
        let mut run = by_hand();
        run.fixes[0].id = "far".into();
        run.fixes[0].title = "Far away".into();
        r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), run, now());
        let before = r.files();
        for i in [1, 0] {
            r.stop(4);
            named(&mut r.app, NamedKey::ArrowRight);
            r.frame();
            let links = r.app.scene.link_spots("far");
            assert_eq!(links.len(), 2);
            click(&mut r.app, links[i].mid());
            r.frame();
            if i == 0 {
                assert_eq!(r.at(), 1);
                r.agrees_on("far");
            } else {
                assert_eq!(r.at(), 3);
                assert!(r.app.scene.debrief_plain_words().contains("Its date is wrong."));
                assert_eq!(r.app.scene.decisions_on(), (false, false, false));
            }
            assert_eq!(r.files(), before);
        }
    });
}

#[test]
fn progress_waiting_links_distinguish_pages_with_the_same_title() {
    for page in [false, true] {
        let Some(mut r) = review_with("progress-same-title", page, |dir| {
            std::fs::write(dir.join("pages/far.md"), FAR.replace("Far away", "Evidence")).unwrap();
        }) else { return };
        let before = r.files();
        for (at, id) in [(1, "far"), (2, "evidence")] {
            for mouse in [true, false] {
                r.stop(4);
                named(&mut r.app, NamedKey::ArrowRight);
                r.frame();
                assert_eq!(r.app.scene.link_spots(id).len(), 1, "one link to {id}");
                if mouse {
                    r.click_link(id);
                } else {
                    tab_to(&mut r, &format!("link {id}"));
                    enter(&mut r);
                }
                assert_eq!(r.at(), at);
                r.agrees_on(id);
                assert_eq!(r.files(), before);
            }
        }
    }
}

#[test]
fn progress_chat_links_still_preview_pages_that_have_fixes() {
    in_each_view("progress-chat", |mut r| {
        r.stop(4);
        named(&mut r.app, NamedKey::ArrowRight);
        r.frame();
        let before = r.files();
        click_chat_claim(&mut r);
        assert_eq!(r.at(), 4, "{}: the chat didn't select the fix", r.view);
        assert!(r.app.scene.drew("PREVIEW"));
        assert_eq!(r.files(), before);
    });
}

fn click_chat_claim(r: &mut Review) {
    r.key("r");
    r.app.scene.add_test_chat_link();
    r.frame();
    let chat = r.app.scene.debrief_chat_beside().expect("chat beside progress");
    let link = r.app.scene.link_spots("claim").into_iter().find(|b| chat.contains(b.x, b.y)).expect("chat link");
    click(&mut r.app, link.mid());
    r.frame();
}

/// The fix is last. Its page has a Map row but no page stop.
fn last_fix(r: &mut Review) {
    let mut run = by_hand();
    run.followups.clear();
    r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), run, now());
    r.stop(2);
    named(&mut r.app, NamedKey::ArrowRight);
    r.frame();
    assert_eq!(r.at(), 3);
    assert_eq!(r.app.scene.focus, "claim");
}

fn finish_fix(r: &mut Review) {
    named(&mut r.app, NamedKey::ArrowRight);
    r.frame();
    assert!(r.app.scene.drew("REVIEW PROGRESS"));
    assert!(!r.app.scene.drew("PREVIEW"));
    assert_eq!(r.app.scene.focus, "claim");
}

fn back_to_progress(r: &mut Review) {
    assert!(r.app.scene.drew("PREVIEW"), "{}", r.view);
    assert!(!r.app.scene.drew("REVIEW PROGRESS"));
    assert_eq!(r.app.scene.focus, "claim");
    assert_eq!(r.app.scene.decisions_on(), (false, false, false));
    named(&mut r.app, NamedKey::Escape);
    r.frame();
    assert!(r.app.scene.drew("REVIEW PROGRESS"));
    assert!(!r.app.scene.drew("PREVIEW"));
    assert_eq!(r.at(), 3);
}

#[test]
fn progress_chat_previews_the_centred_page_of_the_last_fix() {
    in_each_view("progress-centred-chat", |mut r| {
        let before = r.files();
        last_fix(&mut r);
        finish_fix(&mut r);
        click_chat_claim(&mut r);
        // Esc leaves the empty chat box before it leaves the preview.
        assert!(r.app.scene.chat_has_keys());
        assert!(r.app.scene.drew("PREVIEW"));
        named(&mut r.app, NamedKey::Escape);
        r.frame();
        assert!(!r.app.scene.chat_has_keys());
        back_to_progress(&mut r);
        assert_eq!(r.files(), before);
    });
}

#[test]
fn progress_map_row_previews_the_centred_page_by_mouse_and_enter() {
    for size in [WIDE, SMALL] {
        for mouse in [true, false] {
            let Some(mut r) = review_with("progress-centred-row", false, |_| {}) else { return };
            let before = r.files();
            r.app.scene.resize(size.0, size.1, 1.0);
            last_fix(&mut r);
            finish_fix(&mut r);
            let row = "DebriefPage(\"claim\")";
            if !mouse || size == SMALL {
                r.key("l");
                // Bring the parent into view in the short list too.
                for _ in 0..6 {
                    if ringed(&mut r) == row {
                        break;
                    }
                    named(&mut r.app, NamedKey::ArrowUp);
                }
                assert_eq!(ringed(&mut r), row);
            }
            if mouse {
                let spot = r.app.scene.button_spot(row).expect("outside parent");
                click(&mut r.app, spot.mid());
                r.frame();
            } else {
                enter(&mut r);
            }
            back_to_progress(&mut r);
            assert_eq!(r.files(), before);
        }
    }
}

#[test]
fn progress_finishing_inside_a_preview_returns_to_the_last_fix_first() {
    in_each_view("progress-finish-preview", |mut r| {
        let before = r.files();
        last_fix(&mut r);
        r.app.scene.go("topic", now(), true);
        r.frame();
        assert!(r.app.scene.drew("PREVIEW"));
        finish_fix(&mut r);
        named(&mut r.app, NamedKey::ArrowLeft);
        r.frame();
        assert_eq!(r.at(), 3);
        assert!(r.app.scene.debrief_plain_words().contains("Its date is wrong."));
        assert_eq!(r.files(), before);
    });
}

#[test]
fn keep_strong_refusal_names_the_cap_for_clicks_and_keys() {
    in_each_view("focus-strong", |mut r| {
        r.stop(1);
        r.key("k");
        r.frame();
        let before = r.files();
        for mouse in [true, false] {
            if mouse {
                r.click_cap("Shift+K");
            } else {
                r.key("K");
            }
            assert!(r.said().contains("Nothing for keep strong"), "{}: {}", r.view, r.said());
            assert_eq!(r.files(), before);
        }
    });
}

#[test]
fn an_outside_page_previews_and_returns_by_keys_alone() {
    in_each_view("focus-preview", |mut r| {
        for way in ["return", "esc"] {
            // Topic: the map's own row for it, or a link to it in Page.
            r.stop(1);
            if r.view == "map" {
                tab_to(&mut r, "DebriefStop(1)");
                named(&mut r.app, NamedKey::ArrowUp);
                assert_eq!(ringed(&mut r), "DebriefPage(\"topic\")");
            } else {
                tab_to(&mut r, "link topic");
            }
            let left = r.app.scene.debrief.as_ref().unwrap().unvisited_count();
            let files = r.files();
            enter(&mut r);
            assert_eq!(r.app.scene.focus, "topic", "{}", r.view);
            for key in ["k", "d", "q", "K"] {
                r.key(key);
            }
            assert_eq!(r.files(), files, "{}: a preview decides nothing", r.view);
            if way == "return" {
                tab_to(&mut r, "DebriefReturn");
                enter(&mut r);
            } else {
                named(&mut r.app, NamedKey::Escape);
                r.frame();
            }
            r.agrees_on("far");
            assert_eq!(r.app.scene.debrief.as_ref().unwrap().unvisited_count(), left, "{}: no visit", r.view);
        }
    });
}

#[test]
fn a_link_out_of_sight_scrolls_in_when_it_has_the_keys() {
    let long = |dir: &std::path::Path| {
        let path = dir.join("pages/far.md");
        let far = std::fs::read_to_string(&path).unwrap();
        std::fs::write(path, far + &"\nMore words to read on the way down.\n".repeat(60) + "\nAt last, [[The claim]].\n").unwrap();
    };
    for page in [false, true] {
        let Some(mut r) = review_with("focus-scroll", page, long) else { return };
        for size in [WIDE, SMALL] {
            r.app.scene.resize(size.0, size.1, 1.0);
            r.stop(2);
            r.stop(1);
            assert!(r.app.scene.link_spots("claim").is_empty(), "{}: it starts below", r.view);
            tab_to(&mut r, "link claim");
            let (clip, link) = (r.app.scene.debrief_words_rect(), r.app.scene.link_spots("claim")[0]);
            assert!(link.y >= clip.y && link.bottom() <= clip.bottom(), "{} {size:?}: all of it shows", r.view);
        }
    }
}

#[test]
fn the_ring_round_a_link_leaves_the_words_beside_it_clear() {
    let stopped = |dir: &std::path::Path| {
        let path = dir.join("pages/far.md");
        let far = std::fs::read_to_string(&path).unwrap();
        std::fs::write(path, far + "\nSee ([[The claim]]).\n").unwrap();
    };
    for page in [false, true] {
        let Some(mut r) = review_with("focus-beside", page, stopped) else { return };
        for (size, scale) in [(WIDE, 1.0), (SMALL, 1.0), ((1440.0, 900.0), 1.25)] {
            r.app.scene.resize(size.0 * scale, size.1 * scale, scale);
            r.stop(1);
            tab_to(&mut r, "link claim");
            let link = r.app.scene.link_spots("claim")[0];
            let focus = crate::gpu::Quad::solid(0.0, 0.0, 1.0, 1.0, r.app.scene.theme.focus, 1.0).tint;
            let rings: Vec<(Rect, Rect)> = r.app.scene.frame(&r.gpu, now()).iter().filter(|q| q.tint == focus && q.shape[1] > 0.0 && q.clip.is_some()).map(|q| {
                let at = |r: [f32; 4]| Rect::new(r[0] / scale, r[1] / scale, r[2] / scale, r[3] / scale);
                (at(q.rect), at(q.clip.unwrap()))
            }).collect();
            let drawn = |x: f32, y: f32| rings.iter().any(|(ring, clip)| ring.contains(x, y) && clip.contains(x, y));
            let why = format!("{} {size:?} at {scale}", r.view);
            for part in [0.15, 0.5, 0.85] {
                let y = link.y + link.h * part;
                assert!(!drawn(link.right() + 2.0, y), "{why}: the mark after it, {part} down");
                assert!(!drawn(link.x - 2.0, y), "{why}: the mark before it, {part} down");
            }
            let middle = link.mid().0;
            assert!(drawn(middle, link.y - 2.0) && drawn(middle, link.bottom() + 2.0), "{why}: and it shows over and under");
        }
    }
}

#[test]
fn a_narrow_windows_list_opens_with_l_and_holds_the_keys() {
    in_each_view("focus-list", |mut r| {
        r.app.scene.resize(SMALL.0, SMALL.1, 1.0);
        r.stop(1);
        for by_key in [true, false] {
            if by_key {
                r.key("l");
            } else {
                tab_to(&mut r, "DebriefList");
                enter(&mut r);
            }
            assert_eq!((r.app.scene.debrief_chosen(), ringed(&mut r).as_str()), (Some(1), "DebriefStop(1)"), "{}: at the stop", r.view);
            // Nothing under it is in the round, and the bar still refuses.
            let mut seen = Vec::new();
            for _ in 0..24 {
                seen.push(tab(&mut r));
            }
            assert!(!seen.iter().any(|s| s.starts_with("link ") || s == "DebriefReturn"), "{}: {seen:?}", r.view);
            assert!(seen.contains(&"DebriefClose".to_string()) && seen.contains(&"DebriefStop(1)".to_string()), "{}: {seen:?}", r.view);
            let files = r.files();
            tab_to(&mut r, "DebriefDecide(Keep)");
            enter(&mut r);
            assert!(r.said().starts_with("Esc, then decide: the list"), "{}: {}", r.view, r.said());
            assert_eq!(r.files(), files, "{}", r.view);
            named(&mut r.app, NamedKey::Escape);
            r.frame();
            assert!(r.app.scene.debrief_open() && r.app.scene.debrief_chosen().is_none(), "{}: Esc closes it", r.view);
        }
        r.key("l");
        named(&mut r.app, NamedKey::ArrowDown);
        while ringed(&mut r) != "DebriefStop(2)" {
            named(&mut r.app, NamedKey::ArrowDown);
        }
        enter(&mut r);
        r.agrees_on("evidence");
        assert!(r.app.scene.debrief_chosen().is_none(), "{}", r.view);
    });
}

#[test]
fn the_list_chooses_an_outside_page_too() {
    let Some(mut r) = review_with("focus-list-outside", false, |_| {}) else { return };
    r.app.scene.resize(SMALL.0, SMALL.1, 1.0);
    r.stop(1);
    r.key("l");
    named(&mut r.app, NamedKey::ArrowUp);
    assert_eq!(ringed(&mut r), "DebriefPage(\"topic\")");
    enter(&mut r);
    assert!(r.app.scene.drew("RETURN TO REVIEW"));
    assert_eq!(r.app.scene.focus, "topic");
}

#[test]
fn the_end_is_walked_and_left_by_keys_alone() {
    in_each_view("focus-end", |mut r| {
        r.stop(4);
        tab_to(&mut r, "DebriefDecide(Next)");
        enter(&mut r);
        assert!(r.app.scene.drew("REVIEW PROGRESS"), "{}", r.view);
        assert_eq!(ringed(&mut r), "DebriefDecide(Waiting)", "{}: the ring goes to the way on", r.view);
        assert_eq!(tab(&mut r), "DebriefDecide(Close)", "{}", r.view);
        assert_eq!(tab(&mut r), "DebriefDecide(Dismiss)", "{}", r.view);
        back_tab(&mut r);
        back_tab(&mut r);
        enter(&mut r);
        assert_eq!((r.at(), ringed(&mut r).as_str()), (1, "DebriefDecide(Next)"), "{}: the first waiting", r.view);
    });
}

#[test]
fn a_held_enter_presses_once() {
    in_each_view("focus-held", |mut r| {
        r.stop(0);
        tab_to(&mut r, "DebriefDecide(Next)");
        hold(&mut r.app, Key::Named(NamedKey::Enter), KeyCode::Enter, None);
        assert_eq!(r.at(), 1, "{}: one step", r.view);
        tab_to(&mut r, "DebriefDecide(Keep)");
        let count = r.app.scene.undo_count();
        hold(&mut r.app, Key::Named(NamedKey::Enter), KeyCode::Enter, None);
        assert_eq!(r.app.scene.undo_count(), count + 1, "{}: one decision", r.view);
    });
}

#[test]
fn keys_with_ctrl_or_shift_press_and_decide_nothing() {
    in_each_view("focus-mods", |mut r| {
        r.stop(2);
        let before = (r.files(), r.page_count());
        tab_to(&mut r, "DebriefStop(2)");
        named(&mut r.app, NamedKey::ArrowUp);
        for mods in [ModifiersState::CONTROL, ModifiersState::SHIFT, ModifiersState::ALT] {
            key_with(&mut r.app, Key::Named(NamedKey::Enter), None, mods);
            r.frame();
            assert_eq!((r.at(), r.app.scene.focus.as_str()), (2, "evidence"), "{}: {mods:?}+Enter opens no row", r.view);
        }
        tab_to(&mut r, "DebriefDecide(Doubt)");
        key_with(&mut r.app, Key::Named(NamedKey::Enter), None, ModifiersState::CONTROL);
        for c in ["D", "Q", "R"] {
            key_with(&mut r.app, Key::Character(c.into()), Some(c), ModifiersState::SHIFT);
            r.frame();
            assert!(r.app.scene.debrief_open() && !r.app.scene.chat_has_keys(), "{}: Shift+{c}", r.view);
        }
        assert_eq!((r.files(), r.page_count(), r.app.scene.undo_count()), (before.0, before.1, 0), "{}: nothing decided", r.view);
        assert!(r.app.scene.debrief_open(), "{}", r.view);
    });
}

#[test]
fn the_ring_is_gone_while_something_else_has_the_keys() {
    in_each_view("focus-others", |mut r| {
        r.stop(1);
        tab_to(&mut r, "DebriefDecide(Keep)");
        let files = r.files();
        // The chat's box: Tab and Enter are its own.
        r.key("r");
        assert!(r.app.scene.chat_has_keys(), "{}", r.view);
        assert_eq!(ringed(&mut r), "", "{}: the chat has the keys", r.view);
        named(&mut r.app, NamedKey::Tab);
        assert_eq!((ringed(&mut r).as_str(), r.app.scene.chat_has_keys()), ("", true), "{}: Tab leaves the chat its keys", r.view);
        named(&mut r.app, NamedKey::Escape);
        r.frame();
        assert!(!r.app.scene.chat_has_keys() && r.app.scene.debrief_open(), "{}", r.view);
        // A click anywhere puts the ring away too.
        tab_to(&mut r, "DebriefDecide(Keep)");
        let head = r.app.scene.layout.top;
        click(&mut r.app, (head.x + 4.0, head.mid().1));
        assert_eq!(ringed(&mut r), "", "{}: a click", r.view);
        // Find's box over it.
        tab_to(&mut r, "DebriefDecide(Keep)");
        key_with(&mut r.app, Key::Character("k".into()), None, ModifiersState::CONTROL);
        assert_eq!(ringed(&mut r), "", "{}: Find has the keys", r.view);
        named(&mut r.app, NamedKey::Tab);
        named(&mut r.app, NamedKey::Escape);
        r.frame();
        assert!(r.app.scene.debrief_open(), "{}", r.view);
        assert_eq!(r.files(), files, "{}: none of it decided", r.view);
    });
}

#[test]
fn the_guide_keeps_what_it_covers_out_of_the_round() {
    in_each_view("focus-guide", |mut r| {
        for size in [WIDE, SMALL] {
            r.app.scene.resize(size.0, size.1, 1.0);
            r.stop(1);
            named(&mut r.app, NamedKey::F1);
            r.frame();
            let seen: Vec<String> = (0..24).map(|_| tab(&mut r)).collect();
            assert!(!seen.iter().any(|s| s.starts_with("DebriefStop") || s.starts_with("DebriefPage")), "{} {size:?}: the rows are under it: {seen:?}", r.view);
            assert_eq!(seen.iter().any(|s| s.starts_with("link ")), size == WIDE, "{} {size:?}: {seen:?}", r.view);
            assert!(seen.contains(&"DebriefClose".to_string()), "{} {size:?}", r.view);
            let files = r.files();
            tab_to(&mut r, "DebriefDecide(Keep)");
            if size == SMALL {
                enter(&mut r);
                assert_eq!(r.files(), files, "{}: covered, so it waits", r.view);
                assert!(r.said().contains("the guide is over the stop"), "{}: {}", r.view, r.said());
            }
            named(&mut r.app, NamedKey::Escape);
            r.frame();
            assert!(r.app.scene.debrief_open() && !r.app.scene.guide_open(), "{}: Esc closes the guide alone", r.view);
        }
    });
}

#[test]
fn every_other_action_has_a_cap_at_every_size() {
    in_each_view("focus-caps", |mut r| {
        for size in [WIDE, (1440.0, 700.0), SMALL] {
            r.app.scene.resize(size.0, size.1, 1.0);
            r.stop(1);
            let caps = r.app.scene.cap_labels(crate::scene::caps::Bar::Bottom);
            for key in ["R", "Shift+K", "Ctrl+L", "C", "F1"] {
                assert!(caps.iter().any(|c| c == key), "{} {size:?}: {key} on {caps:?}", r.view);
            }
        }
        // By mouse alone: the label list, and the guide.
        r.click_cap("Ctrl+L");
        r.frame();
        assert_eq!(r.app.scene.label_list().map(|(id, link, _)| (id, link)), Some(("far".to_string(), false)), "{}", r.view);
        named(&mut r.app, NamedKey::Escape);
        r.frame();
        r.click_cap("F1");
        assert!(r.app.scene.guide_open(), "{}", r.view);
    });
}

// ---- the whole review, from the library and back ----

/// The three ways to work it: the mouse, the keys on the caps, and Tab with
/// Enter alone.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    Mouse,
    Letters,
    Ring,
}

fn choose(r: &mut Review, way: Way, choice: &str) {
    let name = format!("DebriefDecide({choice})");
    match way {
        Way::Mouse => {
            r.frame();
            let spot = r.app.scene.button_spot(&name).unwrap_or_else(|| panic!("{}: no {choice}", r.view));
            click(&mut r.app, spot.mid());
        }
        Way::Ring => {
            if ringed(r) != name {
                tab_to(r, &name);
            }
            named(&mut r.app, NamedKey::Enter);
        }
        Way::Letters => match choice {
            "Next" | "Waiting" => named(&mut r.app, NamedKey::ArrowRight),
            "Keep" => r.key("k"),
            "Doubt" => r.key("d"),
            "Undo" => r.undo(),
            "Close" => named(&mut r.app, NamedKey::Escape),
            "Dismiss" => r.key("c"),
            other => panic!("no key for {other}"),
        },
    }
    r.frame();
}

/// Opened as it is in use: the finished card clicked, or Ctrl+Shift+A.
fn open_the_run(r: &mut Review, way: Way) {
    r.frame();
    if way == Way::Mouse {
        let card = r.app.scene.button_spot("Card(\"2\")").expect("the finished card");
        click(&mut r.app, card.mid());
    } else {
        key_with(&mut r.app, Key::Character("A".into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
    }
    r.frame();
    assert!(r.app.scene.debrief_open(), "{} {way:?}: it opened", r.view);
}

fn a_run_is_reviewed_from_the_library_and_back(way: Way) {
    for page in [false, true] {
        let Some(mut r) = review_with(&format!("whole-{way:?}"), page, |_| {}) else { return };
        let why = format!("{} {way:?}", r.view);
        r.app.scene.close_debrief();
        r.app.scene.resize(1440.0, 900.0, 1.0);
        // (A run not opened yet this session.)
        let mut run = card("2", State::Done, Some("It rests on [[Evidence]]."));
        run.added = vec!["far".into(), "evidence".into()];
        r.app.scene.board.agents.cards = vec![run];
        r.app.scene.relayout();
        r.frame();
        let library = (r.app.scene.layout.top, r.app.scene.layout.die, r.app.scene.page_view());
        let before = r.files();
        let text_in = |files: &[(String, String)], id: &str| files.iter().find(|(page, _)| page == id).expect("a page").1.clone();
        open_the_run(&mut r, way);
        assert_eq!(r.at(), 0, "{why}: at the answer");

        // Decide, take it back, and go on without deciding.
        choose(&mut r, way, "Next");
        let first = r.app.scene.focus.clone();
        choose(&mut r, way, "Keep");
        assert_ne!(r.files(), before, "{why}: kept");
        assert_ne!(r.app.scene.focus, first, "{why}: advanced");
        choose(&mut r, way, "Undo");
        assert_eq!(r.app.scene.focus, first, "{why}: back on the undone page");
        assert_eq!(r.files(), before, "{why}: undone");
        choose(&mut r, way, "Next");
        let second = r.app.scene.focus.clone();
        assert_ne!(first, second, "{why}");
        choose(&mut r, way, "Doubt");
        assert!(r.text(&second).contains("DISPUTED"), "{why}: the page shown");
        assert_eq!(r.text(&first), text_in(&before, &first), "{why}: and that one alone");
        let decided = r.files();

        // The end counts each apart, and goes to the page left.
        r.agrees_on(&first);
        choose(&mut r, way, "Next");
        choose(&mut r, way, "Next");
        let words = r.app.scene.debrief_plain_words();
        assert!(words.contains("Visited: 2 of 2 stops") && words.contains("Decided: 1 of 2 pages") && words.contains("Waiting: 1 page"), "{why}: {words}");
        choose(&mut r, way, "Waiting");
        r.agrees_on(&first);

        // Closed for now: the library as it was, and the run still there.
        choose(&mut r, way, "Next");
        choose(&mut r, way, "Next");
        choose(&mut r, way, "Close");
        let scene = &r.app.scene;
        assert!(!scene.debrief_open() && !scene.debrief_screen_on(), "{why}: closed");
        assert_eq!((scene.layout.top, scene.layout.die, scene.page_view()), library, "{why}: the library's own screen");
        assert!(scene.button_spot("DebriefClose").is_none() && scene.board.agents.cards.len() == 1, "{why}");
        assert_eq!(r.files(), decided, "{why}: closing writes nothing");

        // Opened again at what's left, and dismissed from its end.
        open_the_run(&mut r, way);
        r.agrees_on(&first);
        choose(&mut r, way, "Next");
        choose(&mut r, way, "Dismiss");
        assert!(!r.app.scene.debrief_open() && r.app.scene.board.agents.cards.is_empty(), "{why}: off What's running: {}", r.said());
        assert_eq!(r.files(), decided, "{why}: what waits still waits");
        assert!(r.said().contains("waiting in Ctrl+R"), "{why}: {}", r.said());
    }
}

#[test]
fn a_run_is_reviewed_and_left_by_mouse_alone() {
    a_run_is_reviewed_from_the_library_and_back(Way::Mouse);
}

#[test]
fn a_run_is_reviewed_and_left_by_its_keys_alone() {
    a_run_is_reviewed_from_the_library_and_back(Way::Letters);
}

#[test]
fn a_run_is_reviewed_and_left_by_tab_and_enter_alone() {
    a_run_is_reviewed_from_the_library_and_back(Way::Ring);
}
