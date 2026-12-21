//! The review's end: what was visited, what was decided and what waits are
//! three counts, and going on, closing for now and dismissing the run are
//! three choices. Each case in Map and in Page, by mouse and by keyboard.

use super::cover_tests::hold;
use super::*;

const WIDE: (f32, f32) = (2560.0, 1440.0);
const SMALL: (f32, f32) = (560.0, 480.0);

/// The review with its run still on What's running.
fn on_the_board(name: &str, page: bool) -> Option<Review> {
    let mut r = review_with(name, page, |_| {})?;
    r.app.scene.board.agents.cards = vec![card("1", State::Done, Some("x"))];
    r.frame();
    Some(r)
}

/// `test` in each view, by keyboard (false) and by mouse (true).
fn each_way(name: &str, test: impl Fn(Review, bool)) {
    for page in [false, true] {
        for mouse in [false, true] {
            if let Some(r) = on_the_board(&format!("{name}-{mouse}"), page) {
                test(r, mouse);
            }
        }
    }
}

fn press(r: &mut Review, choice: &str) {
    r.frame();
    let spot = r.app.scene.button_spot(&format!("DebriefDecide({choice})")).unwrap_or_else(|| panic!("{}: no {choice} on the bar", r.view));
    click(&mut r.app, spot.mid());
    r.frame();
}

/// One step on: → or the Next button.
fn next(r: &mut Review, mouse: bool) {
    if mouse {
        press(r, "Next");
    } else {
        named(&mut r.app, NamedKey::ArrowRight);
        r.frame();
    }
}

/// The end's own choice, by its key or its button.
fn choose(r: &mut Review, mouse: bool, choice: &str) {
    match (mouse, choice) {
        (true, _) => return press(r, choice),
        (false, "Waiting") => named(&mut r.app, NamedKey::ArrowRight),
        (false, "Close") => named(&mut r.app, NamedKey::Escape),
        (false, "Dismiss") => r.key("c"),
        (false, other) => panic!("no key for {other}"),
    }
    r.frame();
}

/// From stop `at` on past the last one, to the review's end.
fn to_the_end(r: &mut Review, mouse: bool, at: usize) {
    r.stop(at);
    for _ in at..4 {
        next(r, mouse);
    }
    assert_eq!(r.at(), 4, "{}: the last stop", r.view);
    assert!(!ended(r), "{}: the last stop is read first", r.view);
    next(r, mouse);
    assert!(ended(r), "{}: past it, the end", r.view);
}

fn ended(r: &Review) -> bool {
    r.app.scene.drew("REVIEW PROGRESS")
}

fn counts(r: &Review) -> String {
    r.app.scene.debrief_plain_words()
}

/// No fixes or open tasks. Back from progress remembers Evidence.
fn end_on_page(r: &mut Review) {
    let mut run = by_hand();
    run.fixes.clear();
    run.followups.clear();
    let mut entry = card("1", State::Done, Some("x"));
    entry.added.push("far".into());
    assert!(r.app.scene.open_debrief_with(entry, run, now()));
    r.stop(1);
    next(r, false);
    r.agrees_on("evidence");
    let (links, fold, _) = r.app.scene.review_map_marks();
    assert!(links && fold);
    next(r, false);
    assert!(ended(r));
}

fn leave_progress_preview(r: &mut Review, before: &str) {
    assert!(r.app.scene.drew("PREVIEW"), "{}", r.view);
    assert_eq!(r.app.scene.decisions_on(), (false, false, false));
    assert_eq!(r.at(), 2);
    named(&mut r.app, NamedKey::Escape);
    r.frame();
    assert!(ended(r));
    assert_eq!(r.app.scene.focus, "evidence");
    assert_eq!(counts(r), before);
    assert!(!r.said().starts_with("Debrief · stop"), "{}", r.said());
    assert_eq!(r.app.scene.review_map_marks(), (false, false, false));
}

#[test]
fn progress_has_no_stop_message_links_or_fold_after_a_preview() {
    in_each_view("progress-page", |mut r| {
        let files = r.files();
        end_on_page(&mut r);
        let before = counts(&r);
        r.click_page("claim");
        leave_progress_preview(&mut r, &before);
        named(&mut r.app, NamedKey::ArrowLeft);
        r.agrees_on("evidence");
        assert!(r.app.scene.review_map_marks().0);
        assert_eq!(r.files(), files);
    });
}

#[test]
fn progress_keeps_the_last_page_out_of_the_map_and_off_the_reader() {
    in_each_view("progress-no-stop", |mut r| {
        end_on_page(&mut r);
        assert_eq!(r.app.scene.review_map_marks(), (false, false, false));
        std::fs::remove_file(r.dir.join("pages/evidence.md")).unwrap();
        r.app.scene.reload();
        r.frame();
        assert!(ended(&r));
        assert!(!r.app.scene.drew("ITS PAGE IS GONE FROM THE MAP"));
    });
}

fn browse_from_progress(r: &mut Review, history: bool) {
    let files = r.files();
    end_on_page(r);
    let before = counts(r);
    if history {
        named(&mut r.app, NamedKey::Backspace);
    } else {
        key_with(&mut r.app, Key::Character("r".into()), None, ModifiersState::CONTROL);
        named(&mut r.app, NamedKey::ArrowDown);
        named(&mut r.app, NamedKey::Escape);
    }
    r.frame();
    assert_eq!(r.app.scene.focus, "far");
    leave_progress_preview(r, &before);
    // Explicitly following the waiting link still enters its stop.
    r.click_link("far");
    r.agrees_on("far");
    assert_eq!(r.files(), files);
}

#[test]
fn progress_history_previews_another_page_of_the_run() {
    in_each_view("progress-history", |mut r| browse_from_progress(&mut r, true));
}

#[test]
fn progress_review_list_browsing_previews_another_page_of_the_run() {
    in_each_view("progress-browse", |mut r| browse_from_progress(&mut r, false));
}

fn check_close(r: &mut Review, esc: bool, filled: bool) {
    r.frame();
    let close = r.app.scene.button_spot("DebriefDecide(Close)").unwrap();
    assert_eq!(r.app.scene.review_button_filled(&r.gpu, now(), close), filled);
    assert_eq!(r.app.scene.drew_in(close).iter().any(|w| w == "Esc"), esc);
    let header = r.app.scene.button_spot("DebriefClose").unwrap();
    assert_eq!(r.app.scene.drew_in(header).iter().any(|w| w == "Esc"), esc && r.app.scene.layout.size.0 >= 1000.0);
}

#[test]
fn progress_close_is_not_primary_under_the_narrow_list() {
    in_each_view("progress-list", |mut r| {
        r.app.scene.resize(SMALL.0, SMALL.1, 1.0);
        to_the_end(&mut r, false, 4);
        check_close(&mut r, true, false);
        r.key("l");
        check_close(&mut r, false, false);
        named(&mut r.app, NamedKey::Escape);
        check_close(&mut r, true, false);
        assert!(ended(&r));
    });
}

#[test]
fn progress_close_offers_esc_only_when_it_closes_the_review() {
    in_each_view("progress-esc", |mut r| {
        let mut run = by_hand();
        run.stops.clear();
        assert!(r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), run, now()));
        r.stop(2);
        next(&mut r, false);
        check_close(&mut r, true, true);
        for layer in ["preview", "list", "guide", "chat"] {
            match layer {
                "preview" => r.app.scene.go("topic", now(), true),
                "list" => r.key("l"),
                "guide" => named(&mut r.app, NamedKey::F1),
                _ => r.key("r"),
            }
            check_close(&mut r, false, false);
            named(&mut r.app, NamedKey::Escape);
            check_close(&mut r, true, true);
            assert!(ended(&r), "{layer}");
        }
        named(&mut r.app, NamedKey::Escape);
        assert!(!r.app.scene.debrief_open());
    });
}

fn on_board(r: &Review) -> bool {
    r.app.scene.board.agents.cards.iter().any(|c| c.id == "1")
}

fn says(r: &Review, parts: &[&str]) {
    let words = counts(r);
    for part in parts {
        assert!(words.contains(part), "{}: {part:?} in {words:?}", r.view);
    }
}

// ---- 3. visits aren't decisions ----

#[test]
fn visiting_everything_leaves_every_page_waiting() {
    each_way("end-visits", |mut r, mouse| {
        let before = r.files();
        to_the_end(&mut r, mouse, 0);
        assert!(r.app.scene.drew("2 pages still wait for you"), "{}", r.view);
        says(&r, &["Visited: 4 of 4 stops", "Decided: 0 of 2 pages", "Waiting: 2 pages · 2 agent labels", "1 fix · 1 left open"]);
        assert!(r.app.scene.drew("0 decided · 2 waiting"), "{}: the left side agrees", r.view);
        assert_eq!(r.files(), before, "{}: nothing was written", r.view);
        // Dismissed from What's running: the work waits all the same.
        choose(&mut r, mouse, "Dismiss");
        assert!(!r.app.scene.debrief_open() && !on_board(&r), "{}: dismissed", r.view);
        assert!(r.said().contains("What's running") && r.said().contains("2 pages") && r.said().contains("Ctrl+R"), "{}: {}", r.view, r.said());
        assert_eq!(r.files(), before, "{}: dismissing writes nothing", r.view);
        for id in ["far", "evidence"] {
            assert!(r.app.scene.graph.get(id).unwrap().proposed, "{}: {id} still waits in the review list", r.view);
        }
    });
}

// ---- 4. the counts, and what's next ----

#[test]
fn decisions_visits_labels_and_handwork_are_counted_apart() {
    each_way("end-counts", |mut r, mouse| {
        r.stop(2);
        r.key("d");
        to_the_end(&mut r, mouse, 2);
        // Doubt visited Far away automatically. Evidence's link still waits.
        assert!(r.app.scene.drew("1 page still waits for you"), "{}", r.view);
        says(&r, &["Visited: 4 of 4 stops", "Decided: 1 of 2 pages · 1 doubted", "Waiting: 1 page · 1 agent label", "Far away"]);
        // The waiting page's link goes to its stop.
        r.click_link("far");
        assert!(!ended(&r) && r.at() == 1, "{}: at stop {}", r.view, r.at());
        r.agrees_on("far");
        r.key("k");
        to_the_end(&mut r, mouse, 1);
        assert!(r.app.scene.drew("Every page has a decision"), "{}", r.view);
        says(&r, &["Visited: 4 of 4 stops", "Decided: 2 of 2 pages · 1 kept · 1 doubted", "Waiting: no pages · 1 agent label", "1 fix · 1 left open"]);
        choose(&mut r, mouse, "Waiting");
        assert!(ended(&r) && r.said().contains("No page"), "{}: nothing to go to: {}", r.view, r.said());
    });
}

#[test]
fn next_waiting_opens_the_first_stop_still_waiting() {
    each_way("end-next", |mut r, mouse| {
        to_the_end(&mut r, mouse, 2);
        choose(&mut r, mouse, "Waiting");
        assert_eq!(r.at(), 1, "{}", r.view);
        r.agrees_on("far");
        r.key("k");
        to_the_end(&mut r, mouse, 1);
        choose(&mut r, mouse, "Waiting");
        assert_eq!(r.at(), 2, "{}: the one left", r.view);
        r.agrees_on("evidence");
    });
}

#[test]
fn closing_for_now_keeps_the_run_and_the_place() {
    each_way("end-close", |mut r, mouse| {
        r.stop(1);
        r.key("k");
        let before = r.files();
        to_the_end(&mut r, mouse, 1);
        choose(&mut r, mouse, "Close");
        assert!(!r.app.scene.debrief_open() && on_board(&r), "{}: closed, still on What's running", r.view);
        assert_eq!(r.app.scene.page_view(), r.view == "page", "{}: the view it came from", r.view);
        assert_eq!(r.files(), before, "{}", r.view);
        // Opened again, it's at the page that waits.
        assert!(r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now()));
        r.agrees_on("evidence");
    });
}

#[test]
fn dismissing_waits_for_every_visit_and_says_why() {
    each_way("end-dismiss", |mut r, mouse| {
        to_the_end(&mut r, mouse, 3);
        says(&r, &["Visited: 2 of 4 stops"]);
        choose(&mut r, mouse, "Dismiss");
        assert!(r.app.scene.debrief_open() && on_board(&r), "{}: not yet", r.view);
        assert!(r.said().contains("2 stops"), "{}: {}", r.view, r.said());
        // A run opened from the log has nothing to dismiss.
        r.app.scene.board.agents.cards.clear();
        choose(&mut r, mouse, "Dismiss");
        assert!(r.app.scene.debrief_open(), "{}", r.view);
        assert!(r.said().contains("isn't on What's running"), "{}: {}", r.view, r.said());
    });
}

#[test]
fn dismissal_is_offered_at_the_end_alone() {
    each_way("end-offer", |mut r, mouse| {
        to_the_end(&mut r, mouse, 0);
        assert!(r.app.scene.button_spot("DebriefDecide(Dismiss)").is_some(), "{}", r.view);
        named(&mut r.app, NamedKey::ArrowLeft);
        r.frame();
        assert!(!ended(&r) && r.at() == 4, "{}: back to the last stop", r.view);
        assert!(r.app.scene.button_spot("DebriefDecide(Dismiss)").is_none(), "{}: no reward for visits beside a claim", r.view);
        assert!(!r.app.scene.drew("ALL STOPS VISITED"), "{}", r.view);
        // (C works from any stop, once each was visited.)
        r.key("c");
        assert!(!r.app.scene.debrief_open() && !on_board(&r), "{}", r.view);
    });
}

// ---- the end takes no decision, and is a place like another ----

#[test]
fn nothing_is_decided_at_the_end() {
    for (w, h) in [WIDE, SMALL] {
        each_way("end-keys", |mut r, mouse| {
            r.app.scene.resize(w, h, 1.0);
            r.stop(2);
            r.key("d");
            r.undo();
            to_the_end(&mut r, mouse, 0);
            let before = (r.files(), r.page_count());
            for key in ["k", "d", "q"] {
                r.key(key);
                assert_eq!((r.files(), r.page_count()), before, "{} {w}: {key}", r.view);
                assert!(r.said().contains("end of the review"), "{} {w}: {}", r.view, r.said());
            }
            // Map, Page and the list keep it; Summary and a stop leave it.
            r.key("v");
            r.frame();
            assert!(ended(&r), "{} {w}: V keeps the place", r.view);
            assert!(!r.app.scene.drew("NOW READING"), "{} {w}: no stop is being read", r.view);
            r.key("s");
            r.frame();
            assert!(!ended(&r) && r.at() == 0, "{} {w}: the answer", r.view);
        });
    }
}

#[test]
fn a_held_arrow_stops_at_the_end() {
    each_way("end-held", |mut r, _| {
        r.stop(3);
        hold(&mut r.app, Key::Named(NamedKey::ArrowRight), winit::keyboard::KeyCode::ArrowRight, None);
        r.frame();
        assert!(ended(&r), "{}: it doesn't go round", r.view);
    });
}

#[test]
fn the_end_tells_the_chat_nothing() {
    each_way("end-chat", |mut r, _| {
        r.stop(4);
        r.key("r");
        r.app.scene.debrief_chat_keys(false);
        let note = r.app.scene.last_debrief_note().to_string();
        let told = |r: &Review| r.app.scene.chat.as_ref().map(|c| (c.chat.turns.len(), c.chat.debrief.as_ref().map(|d| (d.at, d.stops.clone()))));
        let before = told(&r);
        named(&mut r.app, NamedKey::ArrowRight);
        r.frame();
        assert!(ended(&r), "{}", r.view);
        named(&mut r.app, NamedKey::ArrowLeft);
        assert_eq!(r.app.scene.last_debrief_note(), note, "{}", r.view);
        assert_eq!(told(&r), before, "{}", r.view);
    });
}

#[test]
fn an_answer_alone_ends_with_nothing_to_decide() {
    each_way("end-answer", |mut r, mouse| {
        let mut run = by_hand();
        run.stops.clear();
        run.fixes.clear();
        run.followups.clear();
        assert!(r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), run, now()));
        r.frame();
        let finish = r.app.scene.button_spot("DebriefDecide(Next)").unwrap();
        assert_eq!(r.app.scene.drew_in(finish), ["Finish", "→"]);
        next(&mut r, mouse);
        assert!(ended(&r) && r.app.scene.drew("Nothing here waits for a decision"), "{}", r.view);
        choose(&mut r, mouse, "Dismiss");
        assert!(!r.app.scene.debrief_open() && !on_board(&r), "{}", r.view);
    });
}

#[test]
fn pages_done_before_it_opened_are_said_apart() {
    each_way("end-before", |mut r, mouse| {
        r.stop(1);
        r.key("k");
        r.app.scene.close_debrief();
        assert!(r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now()));
        to_the_end(&mut r, mouse, 2);
        says(&r, &["Visited: 3 of 4 stops", "1 more was done before you opened it", "Decided: 1 of 2 pages · 1 kept"]);
        assert!(r.app.scene.bar_why("C").is_none(), "{}: a page done before needs no visit", r.view);
    });
}

#[test]
fn a_page_gone_from_the_map_is_no_decision() {
    each_way("end-gone", |mut r, mouse| {
        std::fs::remove_file(r.dir.join("pages/far.md")).unwrap();
        r.app.scene.reload();
        to_the_end(&mut r, mouse, 0);
        says(&r, &["Decided: 0 of 1 page", "Waiting: 1 page", "1 gone from the map"]);
        assert!(r.app.scene.drew("0 decided · 1 waiting"), "{}", r.view);
    });
}
