//! The decision bar: its buttons do what the keys do, its words say what
//! each choice does (or why it can't), and it has its own room. Each case in
//! Map and in Page, on `entry_tests.rs`'s review.

use super::*;

const SIZES: [(f32, f32); 5] = [(2560.0, 1440.0), (1440.0, 900.0), (1440.0, 700.0), (900.0, 700.0), (560.0, 480.0)];
const SMALL: (f32, f32) = (560.0, 480.0);
const CHOICES: [&str; 6] = ["Previous", "Next", "Keep", "Doubt", "Question", "Undo"];

fn spot(r: &Review, choice: &str) -> Rect {
    r.app.scene.button_spot(&format!("DebriefDecide({choice})")).unwrap_or_else(|| panic!("{}: no {choice} on the bar", r.view))
}

fn press(r: &mut Review, choice: &str) {
    r.frame();
    let b = spot(r, choice);
    click(&mut r.app, b.mid());
}

/// Holds the clock still from here, so a loaded machine can't stretch the
/// time between two clicks past the double-click window.
fn hold_clock() {
    crate::clock::fake(std::time::Instant::now());
}

/// The second click of a double-click: 100 ms after the held clock.
fn click_again(r: &mut Review, (x, y): (f32, f32)) {
    let s = r.app.scene.scale;
    r.app.scene.click(x * s, y * s, crate::clock::now() + std::time::Duration::from_millis(100));
}

#[test]
fn a_slow_save_does_not_use_up_the_double_click_window() {
    in_each_view("queued-click", |mut r| {
        r.stop(1);
        let (x, y) = spot(&r, "Keep").mid();
        let scale = r.app.scene.scale;
        hold_clock();
        r.app.scene.click(x * scale, y * scale, crate::clock::now() - std::time::Duration::from_secs(1));
        r.frame();
        click_again(&mut r, (x, y));
        assert_eq!(r.app.scene.undo_count(), 1);
        r.agrees_on("evidence");
    });
}

#[test]
fn double_click_decides_only_one_page_even_at_the_end() {
    in_each_view("double-decision", |mut r| {
        r.app.scene.debrief.as_mut().unwrap().debrief.stops[0].followups.push("Another question?".into());
        for last in [false, true] {
            if last {
                r.stop(1);
                r.key("k");
            }
            for choice in ["Keep", "Doubt", "Question"] {
                r.stop(2);
                let point = spot(&r, choice).mid();
                let count = r.app.scene.undo_count();
                hold_clock();
                click(&mut r.app, point);
                r.frame();
                assert_eq!(r.app.scene.undo_count(), count + 1);
                let after = (r.files(), r.page_count(), r.said());
                click_again(&mut r, point);
                r.frame();
                assert_eq!(r.app.scene.undo_count(), count + 1, "{choice} twice");
                assert_eq!((r.files(), r.page_count(), r.said()), after);
                assert!(r.app.scene.debrief_open());
                assert_eq!(r.app.scene.drew("REVIEW PROGRESS"), last);
                r.undo();
            }
        }
    });
}

/// Every word the last frame drew, in the order it was drawn.
fn words(r: &Review) -> String {
    r.app.scene.drew_in(Rect::new(0.0, 0.0, 9000.0, 9000.0)).join(" ")
}

/// The bar's own words: from its buttons' top up to the reader's foot.
fn bar_words(r: &Review) -> String {
    let (keep, reader) = (spot(r, "Keep"), r.app.scene.layout.notes);
    r.app.scene.drew_in(Rect::new(0.0, reader.bottom(), 9000.0, keep.bottom() - reader.bottom())).join(" ")
}

// ---- 1. the buttons are the keys ----

#[test]
fn start_review_is_filled_on_the_answer_and_takes_the_same_step_as_right() {
    in_each_view("start-review", |mut r| {
        let before = r.files();
        for (w, h) in SIZES {
            r.app.scene.resize(w, h, 1.0);
            r.stop(0);
            let start = spot(&r, "Next");
            let why = format!("{} {w}x{h}", r.view);
            assert_eq!(r.app.scene.drew_in(start), ["Start review", "→"], "{why}");
            assert!(r.app.scene.review_button_filled(&r.gpu, now(), start), "{why}");
            press(&mut r, "Next");
            assert_eq!(r.at(), 1, "{why}");
            r.frame();
            let next = spot(&r, "Next");
            assert_eq!(r.app.scene.drew_in(next), ["Next", "→"], "{why}");
            assert!(!r.app.scene.review_button_filled(&r.gpu, now(), next), "{why}");
            named(&mut r.app, NamedKey::ArrowLeft);
            r.frame();
            assert_eq!(r.app.scene.drew_in(start), ["Start review", "→"], "{why}");
            named(&mut r.app, NamedKey::ArrowRight);
            assert_eq!(r.at(), 1, "{why}");
            assert_eq!(r.files(), before, "{why}");
        }
    });
}

#[test]
fn start_review_is_not_lit_under_the_list_or_on_a_preview() {
    in_each_view("start-covered", |mut r| {
        r.app.scene.resize(SMALL.0, SMALL.1, 1.0);
        r.stop(0);
        r.key("l");
        r.frame();
        let start = spot(&r, "Next");
        assert!(!r.app.scene.review_button_filled(&r.gpu, now(), start));
        no_step(&mut r, "Next", NamedKey::ArrowRight, "List open");
        named(&mut r.app, NamedKey::Escape);
        r.app.scene.go("topic", now(), true);
        r.frame();
        assert!(r.app.scene.drew("PREVIEW"));
        assert!(!r.app.scene.review_button_filled(&r.gpu, now(), spot(&r, "Next")));
        assert!(!bar_words(&r).contains("Start review"));
    });
}

fn buttons_do_what_the_keys_do(page: bool) {
    let Some(mut r) = review_with("choice-keys", page, |_| {}) else { return };
    for (w, h) in SIZES {
        r.app.scene.resize(w, h, 1.0);
        r.stop(2);
        let why = format!("{} {w}x{h}", r.view);
        let before = r.files();
        for (key, choice) in [("k", "Keep"), ("d", "Doubt"), ("q", "Question")] {
            let count = r.page_count();
            r.key(key);
            let (by_key, said) = ((r.files(), r.page_count()), r.said());
            assert_ne!(by_key, (before.clone(), count), "{why}: {key} writes");
            press(&mut r, "Undo");
            assert_eq!((r.files(), r.page_count()), (before.clone(), count), "{why}: the Undo button after {key}");
            press(&mut r, choice);
            assert_eq!(((r.files(), r.page_count()), r.said()), (by_key, said), "{why}: {choice} is {key}");
            r.undo();
        }
        r.stop(1);
        press(&mut r, "Next");
        assert_eq!(r.at(), 2, "{why}");
        press(&mut r, "Previous");
        assert_eq!(r.at(), 1, "{why}");
    }
}

#[test]
fn buttons_do_what_the_keys_do_in_map() {
    buttons_do_what_the_keys_do(false);
}

#[test]
fn buttons_do_what_the_keys_do_in_page() {
    buttons_do_what_the_keys_do(true);
}

fn no_step(r: &mut Review, choice: &str, key: NamedKey, reason: &str) {
    let before = (r.at(), r.files());
    named(&mut r.app, key);
    let said = r.said();
    // Only the first ten characters fit the narrow status panel.
    assert!(said.starts_with(reason), "{} {choice}: {said}", r.view);
    assert_eq!((r.at(), r.files()), before);
    r.app.scene.said_before("another message", false, std::time::Duration::ZERO);
    press(r, choice);
    assert_eq!(r.said(), said, "{}: {choice}", r.view);
    assert_eq!((r.at(), r.files()), before);
}

#[test]
fn review_steps_explain_both_ends_and_the_list() {
    in_each_view("step-ends", |mut r| {
        r.stop(0);
        no_step(&mut r, "Previous", NamedKey::ArrowLeft, "At start");
        // (Past the last stop is the review's end: `finish_tests.rs`.)
        r.app.scene.resize(SMALL.0, SMALL.1, 1.0);
        r.stop(2);
        r.key("l");
        no_step(&mut r, "Next", NamedKey::ArrowRight, "List open");
        no_step(&mut r, "Previous", NamedKey::ArrowLeft, "List open");
    });
}

#[test]
fn review_next_goes_to_the_end_when_every_later_stop_was_done_at_open() {
    in_each_view("step-skips", |mut r| {
        r.stop(2);
        r.key("k");
        r.app.scene.close_debrief();
        let mut run = by_hand();
        run.fixes.clear();
        run.followups.clear();
        assert!(r.app.scene.open_debrief_with(card("2", State::Done, Some("x")), run, now()));
        r.stop(1);
        let files = r.files();
        named(&mut r.app, NamedKey::ArrowRight);
        r.frame();
        assert!(r.app.scene.drew("REVIEW PROGRESS"), "{}", r.view);
        assert_eq!(r.files(), files);
        press(&mut r, "Previous");
        r.frame();
        assert!(!r.app.scene.drew("REVIEW PROGRESS"), "{}", r.view);
        r.stop(0);
        named(&mut r.app, NamedKey::ArrowRight);
        assert_eq!(r.at(), 1);
    });
}

#[test]
fn review_doubt_only_mentions_link_labels_that_wait() {
    in_each_view("doubt-links", |mut r| {
        r.stop(2);
        assert!(bar_words(&r).contains("Its link labels still wait"));
        r.stop(1);
        let bar = bar_words(&r);
        assert!(bar.contains("Doubt labels it DISPUTED") && !bar.contains("link labels still wait"), "{bar}");
    });
}

#[test]
fn reread_lights_keep_all_in_the_first_frame() {
    in_each_view("strong-reread", |mut r| {
        for (w, h) in [SIZES[0], SMALL] {
            r.app.scene.resize(w, h, 1.0);
            r.stop(1);
            assert!(!r.app.scene.keep_all_drawn_dim());
            std::fs::write(r.dir.join("pages/far.md"), r.text("far") + "New text.\n").unwrap();
            r.app.scene.reload();
            r.frame();
            assert!(r.app.scene.keep_all_drawn_dim());
            let before = r.files();
            r.key("k");
            r.frame();
            assert_eq!(r.files(), before);
            assert!(r.app.scene.decisions_on().0 && r.app.scene.decision_why("Shift+K").is_none());
            assert!(!r.app.scene.keep_all_drawn_dim(), "{} {w}: Keep and keep all must agree", r.view);
        }
    });
}

#[test]
fn reread_in_a_short_reader_includes_the_other_choices_in_the_first_frame() {
    in_each_view("other-choices", |mut r| {
        r.app.scene.resize(SMALL.0, SMALL.1, 1.0);
        r.stop(2);
        std::fs::write(r.dir.join("pages/evidence.md"), r.text("evidence") + "New text.\n").unwrap();
        r.key("k");
        r.frame();
        assert!(r.app.scene.decisions_on().0);
        let text = r.app.scene.debrief_markdown();
        for part in ["The other choices", "Doubt makes its label DISPUTED", "Question adds"] {
            assert!(text.contains(part), "{}: missing {part}", r.view);
        }
    });
}

#[test]
fn review_bar_matches_the_first_frame_of_a_reread() {
    in_each_view("bar-reread", |mut r| {
        r.stop(2);
        std::fs::write(r.dir.join("pages/evidence.md"), r.text("evidence") + "Revised claim.\n").unwrap();
        r.key("k");
        assert!(!r.app.scene.decisions_on().0);
        r.frame();
        assert!(r.app.scene.debrief_first_piece_visible() && r.app.scene.decisions_on().0);
        let bar = bar_words(&r);
        assert!(bar.contains("Does the evidence support DOCUMENTED?") && !bar.contains("read it again"), "{}: {bar}", r.view);
    });
}

/// The bar is whole, apart from the reader and the bottom bar, at the same
/// place on every stop, and K, D, Q and the steps aren't said twice.
fn the_bar_has_its_own_room(page: bool) {
    let Some(mut r) = review_with("choice-room", page, |_| {}) else { return };
    for (w, h) in SIZES {
        for size in [100, 160] {
            r.app.scene.resize(w, h, 1.0);
            r.app.scene.set_text_size(crate::scene::Which::Reading, size);
            let mut at_first = Vec::new();
            for stop in 0..=4 {
                r.stop(stop);
                let why = format!("{} {w}x{h} {size}% stop {stop}", r.view);
                let spots: Vec<Rect> = CHOICES.iter().map(|c| spot(&r, c)).collect();
                let reader = r.app.scene.layout.notes;
                let foot = if r.app.scene.layout.panel.h > 0.0 { r.app.scene.layout.panel.y } else { h };
                for (b, name) in spots.iter().zip(CHOICES) {
                    assert!(b.x >= 0.0 && b.right() <= w && b.y >= reader.bottom() && b.bottom() <= foot && b.h >= 24.0, "{why}: {name} {b:?}, reader {reader:?}, foot {foot}");
                }
                for (i, a) in spots.iter().enumerate() {
                    for b in &spots[i + 1..] {
                        assert!(a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y, "{why}: {a:?} on {b:?}");
                    }
                }
                let places: Vec<(f32, f32)> = spots.iter().map(|b| (b.x, b.y)).collect();
                if at_first.is_empty() {
                    at_first = places;
                } else {
                    assert_eq!(places, at_first, "{why}: the buttons don't move");
                }
                let bottom = r.app.scene.cap_labels(crate::scene::caps::Bar::Bottom);
                for key in ["K", "D", "Q", "←", "→", "Ctrl+Z"] {
                    assert!(!bottom.iter().any(|l| l == key), "{why}: {key} is said once: {bottom:?}");
                }
                for key in ["R", "Shift+K"] {
                    assert!(h < 600.0 || bottom.iter().any(|l| l == key), "{why}: {key} stays on the bottom bar: {bottom:?}");
                }
            }
        }
    }
}

#[test]
fn the_bar_has_its_own_room_in_map() {
    the_bar_has_its_own_room(false);
}

#[test]
fn the_bar_has_its_own_room_in_page() {
    the_bar_has_its_own_room(true);
}

// ---- 2. what each choice does ----

/// DOCUMENTED proposed on weak support, two links to it waiting and one
/// held: the bar asks about the label and names exactly what Keep confirms.
fn keep_names_exactly_what_it_confirms(page: bool) {
    let setup = |dir: &std::path::Path| {
        let source = |title: &str, link: &str| format!("---\ntitle: {title}\nkind: claim\nparents:\n  - topic\nchildren:\n  - evidence | {link}\n---\n");
        std::fs::write(dir.join("pages/claim.md"), source("The claim", "agent: documented")).unwrap();
        std::fs::write(dir.join("pages/second.md"), source("Second source", "agent: disputed")).unwrap();
        std::fs::write(dir.join("pages/third.md"), source("Third source", "influence | exposure | agent: documented")).unwrap();
    };
    let Some(mut r) = review_with("choice-scope", page, setup) else { return };
    r.stop(2);
    let bar = bar_words(&r);
    for part in [
        "Does the evidence support DOCUMENTED?",
        "Keep makes this page yours and confirms its DOCUMENTED label and 2 link labels",
        "DOCUMENTED with \"The claim\"",
        "DISPUTED with \"Second source\"",
        "1 link label stays waiting",
        "Doubt makes its label DISPUTED, yours",
        "Question adds \"Who first said it?\" as an open question under it",
    ] {
        assert!(bar.contains(part), "{}: {part:?} in {bar:?}", r.view);
    }
    assert!(!bar.contains("with \"Third source\""), "{}: the held one isn't Keep's: {bar}", r.view);
    let waiting = |r: &Review, id: &str| r.text(id).contains("agent:");
    r.key("k");
    assert!(r.said().contains("3 agent labels confirmed"), "{}: {}", r.view, r.said());
    assert!(!waiting(&r, "claim") && !waiting(&r, "second") && waiting(&r, "third"), "{}: as it said", r.view);
    r.frame();
    let bar = bar_words(&r);
    assert!(!bar.contains("Does the evidence support"), "{}: asked no more: {bar}", r.view);
}

#[test]
fn keep_names_exactly_what_it_confirms_in_map() {
    keep_names_exactly_what_it_confirms(false);
}

#[test]
fn keep_names_exactly_what_it_confirms_in_page() {
    keep_names_exactly_what_it_confirms(true);
}

/// The question over the buttons, by what's proposed.
fn the_prompt_fits_the_proposal(page: bool) {
    let evidence = |head: &str| format!("---\ntitle: Evidence\n{head}parents:\n  - claim\n---\nIts words.\n");
    let cases = [
        ("kind: claim\nlabel: agent: documented\nfrom: agent\n", "Does the evidence support DOCUMENTED?", "Keep makes this page yours and confirms its DOCUMENTED label"),
        ("kind: claim\nlabel: agent: disputed\nfrom: agent\n", "Do you agree that it's DISPUTED?", "confirms its DISPUTED label"),
        ("kind: claim\nlabel: agent: false\nfrom: agent\n", "Do you agree that it's FALSE?", "confirms its FALSE label"),
        ("kind: claim\nfrom: agent\n", "Keep this page without a label?", "Keep makes this page yours"),
        ("kind: question\nquestion: open\nfrom: agent\n", "Keep this open question?", "Keep makes this question yours"),
        ("kind: question\nquestion: answered\nfrom: agent\n", "Keep this answered question?", "Keep makes this question yours"),
        ("kind: claim\nlabel: documented\n", "Do its link labels hold?", "Keep confirms 1 link label: DOCUMENTED with \"The claim\""),
    ];
    for (head, prompt, scope) in cases {
        let Some(mut r) = review_with("choice-prompt", page, |dir| std::fs::write(dir.join("pages/evidence.md"), evidence(head)).unwrap()) else { return };
        r.stop(2);
        let bar = bar_words(&r);
        assert!(bar.contains(prompt) && bar.contains(scope), "{}: {prompt:?}, {scope:?} in {bar:?}", r.view);
    }
}

#[test]
fn the_prompt_fits_the_proposal_in_map() {
    the_prompt_fits_the_proposal(false);
}

#[test]
fn the_prompt_fits_the_proposal_in_page() {
    the_prompt_fits_the_proposal(true);
}

/// A long reason wraps into the bar's free lines, whole; and where there's
/// room the buttons take it.
fn a_long_reason_reads_whole(page: bool) {
    let head = "---\ntitle: Why the second copy of the record differs from the first\nkind: question\nquestion: open\nfrom: agent\nparents:\n  - claim\n---\nIts words.\n";
    let Some(mut r) = review_with("choice-long", page, |dir| std::fs::write(dir.join("pages/evidence.md"), head).unwrap()) else { return };
    for (w, h) in [(2560.0, 1440.0), (1440.0, 900.0), (1440.0, 700.0)] {
        r.app.scene.resize(w, h, 1.0);
        r.stop(2);
        let bar = bar_words(&r);
        assert!(bar.contains("doubt the pages under it instead") && bar.contains("as an open question under it"), "{} {w}x{h}: {bar}", r.view);
        for name in CHOICES {
            let b = spot(&r, name);
            assert!(b.w >= 88.0, "{} {w}x{h}: {name} is cramped: {b:?}", r.view);
        }
    }
}

#[test]
fn a_long_reason_reads_whole_in_map() {
    a_long_reason_reads_whole(false);
}

#[test]
fn a_long_reason_reads_whole_in_page() {
    a_long_reason_reads_whole(true);
}

// ---- 3. what can't be done says why ----

/// The bar, its buttons and the keys give one reason, at every kind of stop
/// and after a decision, and nothing is written.
fn unavailable_choices_say_why(page: bool) {
    let Some(mut r) = review_with("choice-why", page, |_| {}) else { return };
    let mut refused = 0;
    for (w, h) in [SIZES[0], SIZES[1], SMALL] {
        r.app.scene.resize(w, h, 1.0);
        for (at, first) in [(0, None), (1, None), (2, Some("k")), (2, Some("d")), (3, None), (4, None)] {
            r.stop(at);
            if let Some(key) = first {
                r.key(key);
                r.stop(at);
            }
            let before = (r.files(), r.page_count());
            for (key, choice) in [("k", "Keep"), ("d", "Doubt"), ("q", "Question")] {
                let why = format!("{} {w}x{h} stop {at} after {first:?}: {choice}", r.view);
                let Some(reason) = r.app.scene.decision_why(&key.to_uppercase()) else { continue };
                refused += 1;
                r.key(key);
                assert_eq!(r.said(), reason, "{why}");
                r.app.scene.say("nothing yet".into(), false);
                press(&mut r, choice);
                assert_eq!(r.said(), reason, "{why}, clicked");
                assert_eq!((r.files(), r.page_count()), before, "{why}: wrote nothing");
                r.frame();
                if w >= 1440.0 {
                    let bar = bar_words(&r).replace('…', "");
                    let start: String = reason.chars().take(30).collect();
                    assert!(bar.contains(&start), "{why}: {reason:?} in {bar:?}");
                }
            }
            if first.is_some() {
                r.undo();
            }
        }
    }
    assert!(refused > 30, "the cases: {refused}");
}

#[test]
fn unavailable_choices_say_why_in_map() {
    unavailable_choices_say_why(false);
}

#[test]
fn unavailable_choices_say_why_in_page() {
    unavailable_choices_say_why(true);
}

/// With the stop under the list, the guide, the chat or Studio, or another
/// page in its place, its buttons refuse as its keys do.
fn buttons_wait_while_the_stop_is_covered(page: bool) {
    let Some(mut r) = review_with("choice-covered", page, |_| {}) else { return };
    r.app.scene.resize(SMALL.0, SMALL.1, 1.0);
    for over in ["list", "guide", "preview", "chat"] {
        r.stop(2);
        let before = (r.files(), r.page_count());
        match over {
            "list" => r.key("l"),
            "guide" => named(&mut r.app, NamedKey::F1),
            "chat" => r.key("r"),
            _ => r.app.scene.go("claim", now(), true),
        }
        for choice in ["Keep", "Doubt", "Question"] {
            r.app.scene.say("nothing yet".into(), false);
            press(&mut r, choice);
            let named = if over == "preview" { "this is a preview".to_string() } else { format!("the {over} is over the stop") };
            assert!(r.said().starts_with("Esc, then decide: ") && r.said().contains(&named), "{} {over}, {choice}: {}", r.view, r.said());
            assert_eq!((r.files(), r.page_count()), before, "{} {over}, {choice}", r.view);
        }
        r.frame();
        assert!(words(&r).contains("Decisions wait"), "{} {over}: the bar says so: {}", r.view, bar_words(&r));
        named(&mut r.app, NamedKey::Escape);
        r.frame();
        assert!(!r.said().contains("then decide"), "{} {over}: {}", r.view, r.said());
        r.agrees_on("evidence");
    }
}

#[test]
fn buttons_wait_while_the_stop_is_covered_in_map() {
    buttons_wait_while_the_stop_is_covered(false);
}

#[test]
fn buttons_wait_while_the_stop_is_covered_in_page() {
    buttons_wait_while_the_stop_is_covered(true);
}

/// A page changed on disk: the button refuses first, as the key does, and
/// keeps on the next press, at the smallest size with the largest text.
fn a_stale_claim_is_read_before_its_button_keeps(page: bool) {
    let Some(mut r) = review_with("choice-stale", page, |_| {}) else { return };
    r.app.scene.resize(SMALL.0, SMALL.1, 1.0);
    r.app.scene.set_text_size(crate::scene::Which::Reading, 160);
    r.stop(2);
    let path = r.dir.join("pages/evidence.md");
    std::fs::write(&path, r.text("evidence") + "\nA new sentence.\n").unwrap();
    press(&mut r, "Keep");
    assert!(r.said().starts_with("Read it again") && r.text("evidence").contains("from: agent"), "{}: {}", r.view, r.said());
    press(&mut r, "Keep");
    assert!(!r.text("evidence").contains("from: agent"), "{}: {}", r.view, r.said());
}

#[test]
fn a_stale_claim_is_read_before_its_button_keeps_in_map() {
    a_stale_claim_is_read_before_its_button_keeps(false);
}

#[test]
fn a_stale_claim_is_read_before_its_button_keeps_in_page() {
    a_stale_claim_is_read_before_its_button_keeps(true);
}
