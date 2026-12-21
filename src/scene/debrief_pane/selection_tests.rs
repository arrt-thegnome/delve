//! One selected stop: a row, the view and a preview all agree on it, its
//! words and what K, D, Q and Shift+K write. On `entry_tests.rs`'s review
//! (its links are tested there), each case in Map and in Page, through the
//! window's keys and clicks.

use std::collections::BTreeMap;

use super::*;

const WIDE: [(f32, f32); 2] = [(2560.0, 1440.0), (1440.0, 900.0)];
const NARROW: (f32, f32) = (560.0, 480.0);
/// The run's pages past Far away and Evidence, in `long_review`.
const MORE: usize = 10;

fn row(app: &App, at: usize) -> Option<Rect> {
    app.scene.button_spot(&format!("DebriefStop({at})"))
}

/// What a stop's row on the left says.
fn row_words(r: &Review, at: usize) -> Vec<String> {
    row(&r.app, at).map(|b| r.app.scene.drew_in(b)).unwrap_or_default()
}

/// The stops whose rows have `words`.
fn rows_saying(r: &Review, words: &str) -> Vec<usize> {
    (0..60).filter(|at| row_words(r, *at).iter().any(|w| w.contains(words))).collect()
}

fn click_button(r: &mut Review, name: &str) {
    r.frame();
    let b = r.app.scene.button_spot(name).unwrap_or_else(|| panic!("{}: no {name}", r.view));
    click(&mut r.app, b.mid());
}

/// The left side scrolled, by the wheel, until a stop's row is whole.
fn bring(r: &mut Review, at: usize) -> Rect {
    let area = r.app.scene.debrief_rows_area().mid();
    for by in std::iter::once(-100.0).chain([2.0; 40]) {
        if let Some(b) = row(&r.app, at).filter(|b| b.h > 45.0) {
            return b;
        }
        r.app.scene.scroll_at(area.0, area.1, by);
        r.frame();
    }
    panic!("{}: stop {at} is listed", r.view);
}

/// Every page's file in the throwaway library.
fn pages(r: &Review) -> BTreeMap<String, String> {
    let dir = std::fs::read_dir(r.dir.join("pages")).unwrap();
    dir.map(|f| f.unwrap().path()).map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap())).collect()
}

/// The pages whose files aren't as they were in `before`.
fn wrote(r: &Review, before: &BTreeMap<String, String>) -> Vec<String> {
    pages(r).into_iter().filter(|(id, text)| before.get(id) != Some(text)).map(|(id, _)| id).collect()
}

/// A review of 12 pages (stops 1 to 12), a fix (13) and one left open (14).
fn long_review(name: &str, page: bool) -> Option<Review> {
    let mut r = review_with(name, page, |dir| {
        for n in 0..MORE {
            std::fs::write(dir.join(format!("pages/more-{n}.md")), format!("---\ntitle: Finding number {n}\nkind: claim\nfrom: agent\nparents:\n  - evidence\n---\nOnly finding {n} says this.\n")).unwrap();
        }
    })?;
    let mut run = by_hand();
    for n in 0..MORE {
        let mut stop = run.stops[1].clone();
        (stop.id, stop.title) = (format!("more-{n}"), format!("Finding number {n}"));
        run.stops.push(stop);
    }
    r.app.scene.close_debrief();
    assert!(r.app.scene.open_debrief_with(card("2", State::Done, Some("x")), run, now()));
    r.frame();
    Some(r)
}

// ---- 1. a row anywhere in the run is the stop read and decided on ----

fn a_far_row_is_read_and_decided_on(page: bool) {
    let Some(mut r) = long_review("select-far", page) else { return };
    for (w, h) in WIDE {
        r.app.scene.resize(w, h, 1.0);
        for (from, at) in [(1, 12), (12, 4), (0, 9)] {
            r.stop(from);
            let b = bring(&mut r, at);
            click(&mut r.app, b.mid());
            r.frame();
            let n = at - 3;
            let id = format!("more-{n}");
            assert_eq!((r.at(), rows_saying(&r, "NOW READING")), (at, vec![at]), "{} {w}x{h}: from {from}", r.view);
            let reader = r.app.scene.layout.notes;
            assert!(r.app.scene.drew_in(reader).contains(&format!("Finding number {n}")), "{} {w}x{h}: its title", r.view);
            assert!(r.app.scene.debrief_markdown().contains(&format!("Only finding {n} says this.")), "{} {w}x{h}: its evidence", r.view);
            r.agrees_on(&id);
            let before = pages(&r);
            for (by_cap, key) in [(false, "k"), (true, "K"), (false, "d"), (true, "D"), (false, "q"), (true, "Q")] {
                if by_cap {
                    r.click_cap(key);
                } else {
                    r.key(key);
                }
                let wrote = wrote(&r, &before);
                if key.eq_ignore_ascii_case("q") {
                    assert!(!wrote.is_empty() && wrote.iter().all(|w| !before.contains_key(w)), "{}: Q only adds a page: {wrote:?}", r.view);
                    assert!(r.app.scene.graph.neighbours(&id).children.iter().any(|c| wrote.contains(&c.id)), "{}: under the stop's", r.view);
                } else {
                    assert_eq!(wrote, [id.as_str()], "{} {w}x{h}: {key} (cap {by_cap}): {}", r.view, r.said());
                }
                r.undo();
                assert_eq!(pages(&r), before, "{}: one undo", r.view);
            }
        }
        // The stops that aren't a page: read, and nothing to decide.
        for (at, words) in [(13, "Fix: The claim"), (14, "Left open"), (0, "14 STOPS")] {
            r.stop(6);
            let b = bring(&mut r, at);
            click(&mut r.app, b.mid());
            r.frame();
            assert_eq!((r.at(), rows_saying(&r, "NOW READING")), (at, vec![at]), "{} {w}x{h}", r.view);
            let reader = r.app.scene.layout.notes;
            assert!(r.app.scene.drew_in(reader).iter().any(|w| w.contains(words)), "{} {w}x{h}: {words}", r.view);
            let before = pages(&r);
            for key in ["k", "d", "q"] {
                r.key(key);
                r.click_cap(&key.to_uppercase());
                assert!(wrote(&r, &before).is_empty(), "{}: {key} at stop {at}", r.view);
            }
        }
    }
}

#[test]
fn a_far_row_is_read_and_decided_on_in_map() {
    a_far_row_is_read_and_decided_on(false);
}

#[test]
fn a_far_row_is_read_and_decided_on_in_page() {
    a_far_row_is_read_and_decided_on(true);
}

// ---- 3. the view keeps the stop and its decision ----

/// V and the header's button, from `page` to the other view and back.
fn the_view_keeps_the_decision(page: bool) {
    let Some(mut r) = review_with("select-view", page, |_| {}) else { return };
    for at in 0..5 {
        r.stop(at);
        for decide in [None, Some(("d", "DOUBTED")), Some(("k", "KEPT"))] {
            if decide.is_some() && at != 2 {
                continue;
            }
            if let Some((key, _)) = decide {
                r.key(key);
                r.stop(at);
            }
            let (files, on, focus) = (r.files(), r.app.scene.decisions_on(), r.app.scene.focus.clone());
            for by_key in [true, false, true, false] {
                let to = !r.app.scene.page_view();
                if by_key {
                    r.key("v");
                } else {
                    click_button(&mut r, &format!("DebriefView({to})"));
                }
                r.frame();
                assert_eq!(r.app.scene.page_view(), to, "{}: it switched", r.view);
                assert_eq!((r.at(), r.app.scene.focus.as_str(), rows_saying(&r, "NOW READING")), (at, focus.as_str(), vec![at]), "{}", r.view);
                assert_eq!((r.files(), r.app.scene.decisions_on()), (files.clone(), on), "{} stop {at}", r.view);
                if let Some((_, word)) = decide {
                    assert!(row_words(&r, at).iter().any(|w| w.contains(word)), "{}: {:?}", r.view, row_words(&r, at));
                    assert!(r.app.scene.drew(&format!("STOP 2 OF 4 · {word}")), "{}: over the claim too", r.view);
                }
            }
            if decide.is_some() {
                r.undo();
            }
        }
        // A preview is kept across the views, and the way back with it.
        r.app.scene.go("topic", now(), true);
        r.key("v");
        r.frame();
        assert!(r.app.scene.drew("PREVIEW · TOPIC"), "{} stop {at}", r.view);
        assert_eq!(r.app.scene.decisions_on(), (false, false, false), "{} stop {at}", r.view);
        named(&mut r.app, NamedKey::Escape);
        r.frame();
        assert_eq!((r.at(), rows_saying(&r, "NOW READING")), (at, vec![at]), "{}: back at it", r.view);
        r.key("v");
    }
}

#[test]
fn the_view_keeps_the_decision_from_map() {
    the_view_keeps_the_decision(false);
}

#[test]
fn the_view_keeps_the_decision_from_page() {
    the_view_keeps_the_decision(true);
}

// ---- 4. a preview: what the left side says, and what's left of it after ----

/// The stop behind a preview isn't what's read: its row says PAUSED until
/// the review is back, in a wide window and in a narrow one's list.
fn a_preview_takes_now_reading_off_the_stop(page: bool) {
    let Some(mut r) = review_with("select-paused", page, |_| {}) else { return };
    for (w, h) in [WIDE[0], WIDE[1], NARROW] {
        r.app.scene.resize(w, h, 1.0);
        let narrow = w < 660.0;
        // (A narrow window has its rows in the list: L, to and fro.)
        let list = |r: &mut Review| {
            if narrow {
                r.key("l");
            }
            r.frame();
        };
        for at in 0..5 {
            for back in ["esc", "button", "row"] {
                r.stop(3);
                r.stop(at);
                r.app.scene.go("topic", now(), true);
                list(&mut r);
                let why = format!("{} {w}x{h} stop {at}, {back}", r.view);
                assert!(!r.app.scene.drew("NOW READING"), "{why}: the stop isn't what's read");
                assert_eq!(rows_saying(&r, "PAUSED"), [at], "{why}: {:?}", row_words(&r, at));
                if narrow {
                    assert!(r.app.scene.drew("BACK TO THE PREVIEW"), "{why}: the button says what's under the list");
                }
                if back == "row" {
                    click_button(&mut r, &format!("DebriefStop({at})"));
                } else {
                    list(&mut r);
                    if back == "esc" {
                        named(&mut r.app, NamedKey::Escape);
                    } else {
                        click_button(&mut r, "DebriefReturn");
                    }
                }
                list(&mut r);
                assert_eq!(r.at(), at, "{why}");
                assert_eq!(rows_saying(&r, "NOW READING"), [at], "{why}: it's read again");
                assert!(!r.app.scene.drew("PAUSED") && !r.app.scene.drew("BACK TO THE PREVIEW"), "{why}");
                list(&mut r);
            }
        }
    }
}

#[test]
fn a_preview_takes_now_reading_off_the_stop_in_map() {
    a_preview_takes_now_reading_off_the_stop(false);
}

#[test]
fn a_preview_takes_now_reading_off_the_stop_in_page() {
    a_preview_takes_now_reading_off_the_stop(true);
}

/// The map has a row for a page outside the run that one of the run's hangs
/// from (Page has none): previewed, it says so.
#[test]
fn the_page_previewed_is_marked_on_the_map() {
    let Some(mut r) = review_with("select-previewed", false, |_| {}) else { return };
    let claim = "DebriefPage(\"claim\")";
    let marked = |r: &Review| r.app.scene.drew_in(r.app.scene.button_spot(claim).expect("its row")).iter().any(|w| w.contains("PREVIEWING"));
    r.stop(2);
    assert!(!marked(&r));
    click_button(&mut r, claim);
    r.frame();
    assert!(r.app.scene.drew("PREVIEW · THE CLAIM") && marked(&r));
    named(&mut r.app, NamedKey::Escape);
    r.frame();
    assert!(!marked(&r));
}

/// A decision refused in a preview says "Esc, then decide". Once the review
/// is back that's done with: gone at once, with no frame between.
fn the_refusal_goes_with_the_preview(page: bool) {
    let Some(mut r) = review_with("select-refusal", page, |_| {}) else { return };
    for at in 0..5 {
        for key in ["k", "d", "q", "K"] {
            for back in ["esc", "button", "backspace", "row", "summary", "close"] {
                if !r.app.scene.debrief_open() {
                    assert!(r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now()));
                }
                r.stop(3);
                r.stop(at);
                r.click_page("topic");
                let files = r.files();
                let why = format!("{} stop {at}, {key}, {back}", r.view);
                let cap = if key == "K" { "Shift+K".to_string() } else { key.to_uppercase() };
                for by_cap in [false, true] {
                    if by_cap {
                        r.click_cap(&cap);
                    } else {
                        r.key(key);
                    }
                    assert_eq!(r.files(), files, "{why}: still refused (cap {by_cap})");
                    assert!(r.said().starts_with("Esc, then decide"), "{why}: {}", r.said());
                }
                match back {
                    "esc" => named(&mut r.app, NamedKey::Escape),
                    "backspace" => named(&mut r.app, NamedKey::Backspace),
                    "button" => click_button(&mut r, "DebriefReturn"),
                    "row" => click_button(&mut r, &format!("DebriefStop({at})")),
                    "summary" => click_button(&mut r, "DebriefSummary"),
                    _ => click_button(&mut r, "DebriefClose"),
                }
                assert!(!r.said().contains("then decide") && !r.said().contains("Preview"), "{why}: {}", r.said());
                r.frame();
                assert!(!r.app.scene.drew("then decide"), "{why}: nor on the panel");
                if back != "close" {
                    assert_eq!(r.at(), if back == "summary" { 0 } else { at }, "{why}");
                }
            }
        }
    }
}

#[test]
fn the_refusal_goes_with_the_preview_in_map() {
    the_refusal_goes_with_the_preview(false);
}

#[test]
fn the_refusal_goes_with_the_preview_in_page() {
    the_refusal_goes_with_the_preview(true);
}

/// Anything else said in a preview is still said once the review is back,
/// and for as long as it would have been.
fn other_messages_outlive_the_preview(page: bool) {
    let Some(mut r) = review_with("select-messages", page, |_| {}) else { return };
    for at in 0..5 {
        for back in ["esc", "button", "backspace"] {
            for (text, error) in [("Copied 3 lines", false), ("Couldn't open the file", true)] {
                r.stop(3);
                r.stop(at);
                r.click_page("topic");
                r.key("d");
                r.app.scene.said_before(text, error, std::time::Duration::from_secs(2));
                let said = r.app.scene.said_until();
                match back {
                    "esc" => named(&mut r.app, NamedKey::Escape),
                    "backspace" => named(&mut r.app, NamedKey::Backspace),
                    _ => click_button(&mut r, "DebriefReturn"),
                }
                let why = format!("{} stop {at}, {back}", r.view);
                assert_eq!(r.app.scene.said_until(), said, "{why}: {text} is kept");
                r.frame();
                assert!(!r.app.scene.drew("RETURN TO REVIEW"), "{why}: the review is back");
            }
        }
        // While the preview lasts, so does what to do about it.
        r.stop(3);
        r.stop(at);
        r.click_page("topic");
        r.key("d");
        for _ in 0..2 {
            r.key("v");
            r.frame();
            assert!(r.app.scene.drew("Esc, then decide"), "{} stop {at}: {}", r.view, r.said());
        }
        named(&mut r.app, NamedKey::Escape);
    }
}

#[test]
fn other_messages_outlive_the_preview_in_map() {
    other_messages_outlive_the_preview(false);
}

#[test]
fn other_messages_outlive_the_preview_in_page() {
    other_messages_outlive_the_preview(true);
}

/// The stop's page is deleted while another is previewed: with no page to
/// go back to, what's shown is the stop, and the refusal goes too.
fn a_reload_that_ends_a_preview_ends_its_refusal(page: bool) {
    let Some(mut r) = review_with("select-reload", page, |_| {}) else { return };
    r.stop(2);
    r.click_page("topic");
    r.key("k");
    assert!(r.said().starts_with("Esc, then decide"), "{}: {}", r.view, r.said());
    std::fs::remove_file(r.dir.join("pages/evidence.md")).unwrap();
    r.app.scene.reload();
    assert!(!r.said().contains("then decide"), "{}: {}", r.view, r.said());
    r.frame();
    assert!(r.app.scene.drew("ITS PAGE IS GONE FROM THE MAP"), "{}", r.view);
    assert_eq!(rows_saying(&r, "NOW READING"), [2], "{}", r.view);
}

#[test]
fn a_reload_that_ends_a_preview_ends_its_refusal_in_map() {
    a_reload_that_ends_a_preview_ends_its_refusal(false);
}

#[test]
fn a_reload_that_ends_a_preview_ends_its_refusal_in_page() {
    a_reload_that_ends_a_preview_ends_its_refusal(true);
}

// ---- 5. a narrow window's list over the claim ----

/// With the list over the stop, nothing under it is decided or clicked, by
/// key or by cap, until a stop is picked or the list is put away; and what
/// the refusal said goes with the list.
fn the_list_holds_decisions_until_its_gone(page: bool) {
    let Some(mut r) = long_review("select-list", page) else { return };
    for at in [0, 2, 12, 13, 14] {
        for away in ["esc", "l", "button", "enter", "click", "another", "wide"] {
            r.app.scene.resize(NARROW.0, NARROW.1, 1.0);
            r.stop(at);
            let why = format!("{} stop {at}, {away}", r.view);
            let links: Vec<(f32, f32)> = ["evidence", "claim", "far"].iter().flat_map(|id| r.app.scene.link_spots(id)).map(|l| l.mid()).collect();
            if away == "button" {
                click_button(&mut r, "DebriefList");
            } else {
                r.key("l");
            }
            r.frame();
            assert_eq!(rows_saying(&r, "NOW READING"), [at], "{why}: opened at the stop");
            let (before, focus) = (pages(&r), r.app.scene.focus.clone());
            // Where the stop's links were, unless a row is there now.
            for spot in links {
                if !r.app.scene.pointing(spot.0, spot.1) {
                    click(&mut r.app, spot);
                    assert_eq!((r.at(), r.app.scene.focus.as_str()), (at, focus.as_str()), "{why}: a link under it");
                }
            }
            for (key, cap) in [("k", "K"), ("d", "D"), ("q", "Q"), ("K", "Shift+K")] {
                r.key(key);
                assert!(r.said().starts_with("Esc, then decide: the list"), "{why}, {key}: {}", r.said());
                r.frame();
                // (The smallest window's bar hasn't room for Shift+K.)
                if r.cap_spot(cap).is_some() {
                    r.click_cap(cap);
                }
                assert!(wrote(&r, &before).is_empty(), "{why}: {key}");
                assert_eq!(r.app.scene.debrief_chosen(), Some(at), "{why}: {key} leaves the list open");
            }
            match away {
                "esc" => named(&mut r.app, NamedKey::Escape),
                "l" => r.key("l"),
                "button" => click_button(&mut r, "DebriefList"),
                "enter" => named(&mut r.app, NamedKey::Enter),
                "click" => click_button(&mut r, &format!("DebriefStop({at})")),
                "wide" => r.app.scene.resize(WIDE[1].0, WIDE[1].1, 1.0),
                _ => {
                    // (The map's rows have the page outside the run too.)
                    let on = if at == 0 { NamedKey::ArrowDown } else { NamedKey::ArrowUp };
                    for _ in 0..3 {
                        named(&mut r.app, on);
                        if r.app.scene.debrief_chosen().is_some_and(|chosen| chosen != at) {
                            break;
                        }
                    }
                    named(&mut r.app, NamedKey::Enter);
                }
            }
            assert!(!r.said().contains("then decide"), "{why}: {}", r.said());
            r.frame();
            assert!(r.app.scene.debrief_open() && r.app.scene.debrief_chosen().is_none(), "{why}: the stop is back");
            assert_eq!(r.at() != at, away == "another", "{why}: at {}", r.at());
            assert_eq!(r.app.scene.decisions_on().1, r.app.scene.at_page_stop(),"{why}: decided on where it's a page");
        }
    }
}

#[test]
fn the_list_holds_decisions_until_its_gone_in_map() {
    the_list_holds_decisions_until_its_gone(false);
}

#[test]
fn the_list_holds_decisions_until_its_gone_in_page() {
    the_list_holds_decisions_until_its_gone(true);
}
