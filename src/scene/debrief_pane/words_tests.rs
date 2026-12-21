//! What a decision says, on the bar before it and on the panel after:
//! titles as plain words, and the labels that stay waiting never cut off.
//! Each case in Map and in Page, on `entry_tests.rs`'s review.

use super::*;

/// Evidence under a title with marks in it.
fn marked_title(dir: &std::path::Path) {
    let path = dir.join("pages/evidence.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("title: Evidence", "title: The **first** search in `plex`")).unwrap();
}

fn said_in_plain_words(page: bool) {
    let Some(mut r) = review_with("said-plain", page, marked_title) else { return };
    r.app.scene.close_debrief();
    let mut run = by_hand();
    run.stops[1].followups = vec!["Who said *it* in [[The claim]]?".into()];
    assert!(r.app.scene.open_debrief_with(card("2", State::Done, Some("x")), run, now()));
    r.stop(2);
    for (key, want) in [("k", "Kept \"The first search in plex\""), ("d", "\"The first search in plex\" is now DISPUTED"), ("q", "an open question under \"The first search in plex\": \"Who said it in The claim?\"")] {
        r.key(key);
        assert!(r.said().contains(want), "{} {key}: {}", r.view, r.said());
        r.undo();
        assert!(!r.said().contains(['*', '`']) && !r.said().contains("[["), "{} undo of {key}: {}", r.view, r.said());
    }
}

#[test]
fn said_in_plain_words_in_map() {
    said_in_plain_words(false);
}

#[test]
fn said_in_plain_words_in_page() {
    said_in_plain_words(true);
}

/// Three long titles to name, and one link label Keep has to leave.
fn crowded(dir: &std::path::Path) {
    let long = "A study of how forty listeners in two cities described the same slow movement after hearing it twice in one evening";
    for (id, link) in [("one", "agent: disputed"), ("two", "agent: documented"), ("three", "agent: disputed"), ("held", "influence | exposure | agent: documented")] {
        std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\ntitle: {long}, part {id}\nkind: claim\nparents:\n  - topic\nchildren:\n  - evidence | {link}\n---\n")).unwrap();
    }
}

fn bar_says(r: &Review) -> String {
    let keep = r.app.scene.button_spot("DebriefDecide(Keep)").expect("Keep is on the bar");
    let top = r.app.scene.layout.notes.bottom();
    r.app.scene.drew_in(Rect::new(0.0, top, 9000.0, keep.bottom() - top)).join(" ")
}

fn the_held_count_is_never_cut(page: bool) {
    let Some(mut r) = review_with("held-count", page, crowded) else { return };
    for (w, h) in [(2560.0, 1440.0), (1440.0, 1100.0), (1440.0, 900.0), (1440.0, 700.0), (900.0, 700.0), (560.0, 480.0)] {
        r.app.scene.resize(w, h, 1.0);
        r.stop(0);
        r.stop(2);
        let bar = bar_says(&r);
        assert!(bar.contains("1 link label stays waiting"), "{} {w}x{h}: {bar}", r.view);
        assert!(bar.contains("4 link labels"), "{} {w}x{h}: what Keep confirms is still counted: {bar}", r.view);
    }
    // And after a reread, with the titles as long as they were.
    r.app.scene.resize(1440.0, 900.0, 1.0);
    r.frame();
    let text = r.text("evidence");
    std::fs::write(r.dir.join("pages/evidence.md"), format!("{text}One more line.\n")).unwrap();
    r.app.scene.reload();
    r.key("k");
    r.frame();
    r.frame();
    let bar = bar_says(&r);
    assert!(bar.contains("1 link label stays waiting"), "{}: read again: {bar}", r.view);
}

#[test]
fn the_held_count_is_never_cut_in_map() {
    the_held_count_is_never_cut(false);
}

#[test]
fn the_held_count_is_never_cut_in_page() {
    the_held_count_is_never_cut(true);
}
