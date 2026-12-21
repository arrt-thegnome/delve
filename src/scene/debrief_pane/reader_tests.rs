//! The focused reader: the claim, what the agent proposes, then Delve's
//! grade and the evidence, then the page, in one column that scrolls to its
//! last line. Each case in Map and in Page, on `entry_tests.rs`'s review.

use super::*;

const SIZES: [(f32, f32); 4] = [(2560.0, 1440.0), (1440.0, 900.0), (1440.0, 700.0), (560.0, 480.0)];
const SMALL: (f32, f32) = (560.0, 480.0);

fn reader_words(r: &Review) -> String {
    r.app.scene.drew_in(r.app.scene.layout.notes).join(" ")
}

/// Where `what` starts in the reader's text.
fn place(r: &Review, what: &str) -> usize {
    let text = r.app.scene.debrief_markdown();
    text.find(what).unwrap_or_else(|| panic!("{}: no {what:?} in:\n{text}", r.view))
}

fn source(title: &str, link: &str) -> String {
    format!("---\ntitle: {title}\nkind: claim\nparents:\n  - topic\nchildren:\n  - evidence | {link}\n---\n")
}

/// Evidence with a body, two sources, two link labels waiting and one held.
fn weakly_supported(dir: &std::path::Path) {
    std::fs::write(dir.join("pages/claim.md"), source("The claim", "agent: documented")).unwrap();
    std::fs::write(dir.join("pages/second.md"), source("Second source", "agent: disputed")).unwrap();
    std::fs::write(dir.join("pages/third.md"), source("Third source", "influence | exposure | agent: documented")).unwrap();
    let page = "---\ntitle: Evidence\nkind: claim\nlabel: agent: documented\nfrom: agent\nsources:\n  - The record [primary] (read: abstract)\n  - A later book\n---\nThe claim's own sentence rests on [[Topic]].\n";
    std::fs::write(dir.join("pages/evidence.md"), page).unwrap();
}

// ---- 1. the claim, the proposal, then the evidence ----

fn the_reader_leads_with_the_claim_and_its_evidence(page: bool) {
    let Some(mut r) = review_with("reader-lead", page, weakly_supported) else { return };
    for (w, h) in SIZES {
        r.app.scene.resize(w, h, 1.0);
        r.stop(2);
        let why = format!("{} {w}x{h}", r.view);
        let words = reader_words(&r);
        assert!(words.contains("CLAIM · STOP 2 OF 4"), "{why}: its kind and place: {words}");
        let (title, proposes) = (words.find("Evidence"), words.find("Agent proposes DOCUMENTED"));
        assert!(title.is_some() && title < proposes, "{why}: the claim, then what's proposed: {words}");
        // Delve's grade and why, how the sources were read, then the page.
        let grade = place(&r, "**Weak** · Why Delve graded it so: one source only");
        let read = place(&r, "2 sources · read: abstract, not said");
        let links = place(&r, "Keep also confirms");
        let body = place(&r, "The claim's own sentence");
        assert!(grade < read && read < links && links < body, "{why}: {grade} {read} {links} {body}");
        assert!(body < place(&r, "1. The record [primary]") && place(&r, "1. The record [primary]") < place(&r, "The agent's note"), "{why}");
        // Each link label Keep takes, as a link to its page, and the one it
        // leaves with why.
        let text = r.app.scene.debrief_markdown();
        for part in ["DOCUMENTED with [[The claim]]", "DISPUTED with [[Second source]]", "Stays waiting: DOCUMENTED with [[Third source]]"] {
            assert!(text.contains(part), "{why}: {part:?} in:\n{text}");
        }
        assert_eq!((text.matches("one source only").count(), text.matches("graded it so").count()), (1, 1), "{why}: the judgment is said once");
        assert!(!words.contains("WEAK · DOCUMENTED"), "{why}: and not in a strip too: {words}");
    }
}

#[test]
fn the_reader_leads_with_the_claim_and_its_evidence_in_map() {
    the_reader_leads_with_the_claim_and_its_evidence(false);
}

#[test]
fn the_reader_leads_with_the_claim_and_its_evidence_in_page() {
    the_reader_leads_with_the_claim_and_its_evidence(true);
}

/// Under the title: what's proposed, or whose label it is, or that there's
/// none to judge; and a page with no source says that.
fn every_status_is_worded(page: bool) {
    let cases = [
        ("kind: claim\nlabel: agent: documented\nfrom: agent\n", "CLAIM · STOP 2", "Agent proposes DOCUMENTED"),
        ("kind: claim\nlabel: agent: disputed\nfrom: agent\n", "CLAIM · STOP 2", "Agent proposes DISPUTED"),
        ("kind: claim\nlabel: agent: false\nfrom: agent\n", "CLAIM · STOP 2", "Agent proposes FALSE"),
        ("kind: claim\nlabel: disputed\n", "CLAIM · STOP 2", "Your label DISPUTED"),
        ("kind: claim\nfrom: agent\n", "CLAIM · STOP 2", "No label proposed"),
        ("kind: question\nquestion: open\nfrom: agent\n", "QUESTION · STOP 2", "Open question · no label to judge"),
        ("kind: question\nquestion: answered\nfrom: agent\n", "ANSWERED · STOP 2", "Answered question · no label to judge"),
        ("kind: hunch\nfrom: agent\n", "HUNCH · STOP 2", "Takes no label"),
    ];
    for (head, kind, status) in cases {
        let Some(mut r) = review_with("reader-status", page, |dir| std::fs::write(dir.join("pages/evidence.md"), format!("---\ntitle: Evidence\n{head}---\nIts words.\n")).unwrap()) else { return };
        for (w, h) in [SIZES[0], SMALL] {
            r.app.scene.resize(w, h, 1.0);
            r.stop(2);
            let words = reader_words(&r);
            assert!(words.contains(kind) && words.contains(status), "{} {w}x{h}: {kind:?}, {status:?} in {words}", r.view);
            place(&r, "No sources");
        }
    }
}

#[test]
fn every_status_is_worded_in_map() {
    every_status_is_worded(false);
}

#[test]
fn every_status_is_worded_in_page() {
    every_status_is_worded(true);
}

/// A page that changed on disk reads from its text: the change, then the
/// claim's words, and only then the evidence.
fn a_changed_claim_is_read_from_its_text(page: bool) {
    let Some(mut r) = review_with("reader-changed", page, weakly_supported) else { return };
    for (w, h) in [SIZES[1], SMALL] {
        for size in [100, 160] {
            r.app.scene.resize(w, h, 1.0);
            r.app.scene.set_text_size(crate::scene::Which::Reading, size);
            r.stop(1);
            r.stop(2);
            assert!(place(&r, "graded it so") < place(&r, "own sentence"), "{}: first the evidence", r.view);
            r.app.scene.debrief_scroll(9000.0);
            let path = r.dir.join("pages/evidence.md");
            std::fs::write(&path, r.text("evidence") + "More.\n").unwrap();
            r.key("k");
            r.frame();
            let why = format!("{} {w}x{h} {size}%", r.view);
            assert!(place(&r, "own sentence") < place(&r, "graded it so"), "{why}: the text comes first");
            assert_eq!(r.app.scene.debrief_scrolled(), 0.0, "{why}: from the start");
            let reader = r.app.scene.layout.notes;
            assert!(r.app.scene.link_spots("topic").iter().any(|l| l.y >= reader.y && l.bottom() <= reader.bottom()), "{why}: its first line shows");
            assert!(r.text("evidence").contains("from: agent"), "{why}: nothing kept yet");
        }
    }
}

#[test]
fn a_changed_claim_is_read_from_its_text_in_map() {
    a_changed_claim_is_read_from_its_text(false);
}

#[test]
fn a_changed_claim_is_read_from_its_text_in_page() {
    a_changed_claim_is_read_from_its_text(true);
}

#[test]
fn review_title_only_edit_reaches_the_reader_and_the_list() {
    in_each_view("title-only", |mut r| {
        r.stop(2);
        let path = r.dir.join("pages/evidence.md");
        let old = r.text("evidence");
        std::fs::write(&path, old.replace("title: Evidence", "title: X does not cause Y")).unwrap();
        let before = r.files();
        r.key("k");
        assert_eq!(r.files(), before);
        assert!(!r.app.scene.decisions_on().0);
        r.frame();
        let row = r.app.scene.button_spot("DebriefStop(2)").unwrap();
        assert!(reader_words(&r).contains("X does not cause Y"), "{}: {}", r.view, reader_words(&r));
        assert!(r.app.scene.drew_in(row).join(" ").contains("X does not cause Y"));
        assert!(r.app.scene.decisions_on().0);
        r.key("k");
        assert!(!r.text("evidence").contains("from: agent"));
        r.stop(2);
        std::fs::remove_file(path).unwrap();
        r.app.scene.reload();
        r.frame();
        assert!(reader_words(&r).contains("Evidence"));
        // Losing a page's links changes where the row sits in Map.
        let row = r.app.scene.button_spot("DebriefStop(2)").unwrap();
        assert!(r.app.scene.drew_in(row).join(" ").contains("Evidence"));
        assert!(!r.app.scene.decisions_on().0);
    });
}

#[test]
fn review_long_title_edit_is_read_to_its_end_before_keep() {
    in_each_view("title-tail", |mut r| {
        r.app.scene.resize(SMALL.0, SMALL.1, 1.0);
        r.app.scene.set_text_size(crate::scene::Which::Reading, 160);
        r.stop(2);
        let path = r.dir.join("pages/evidence.md");
        let revised = format!("Revised {} contradicted", [LONG; 4].join(" "));
        std::fs::write(path, r.text("evidence").replace("title: Evidence", &format!("title: {revised}"))).unwrap();
        let before = r.files();
        r.key("k");
        r.frame();
        assert!(reader_words(&r).contains("Revised"), "{}: {}", r.view, reader_words(&r));
        assert!(!r.app.scene.decisions_on().0);
        r.key("k");
        assert_eq!(r.files(), before);
        // Page Down must not skip the rest of the new title.
        r.frame();
        named(&mut r.app, NamedKey::PageDown);
        r.frame();
        assert!(r.app.scene.debrief_scrolled() > 0.0 && !r.app.scene.decisions_on().0);
        let mut end = false;
        for _ in 0..80 {
            r.app.scene.debrief_scroll(20.0);
            r.frame();
            end |= reader_words(&r).contains("contradicted");
            if r.app.scene.decisions_on().0 {
                break;
            }
        }
        assert!(end && r.app.scene.decisions_on().0, "{}: the title's end must be reachable before keeping", r.view);
        r.key("k");
        assert!(!r.text("evidence").contains("from: agent"));
    });
}

/// However long its title, a changed claim's first line shows before a
/// second K can keep it.
fn a_changed_claim_shows_under_a_long_title(page: bool) {
    let Some(mut r) = review_with("reader-changed-long", page, |dir| {
        weakly_supported(dir);
        let path = dir.join("pages/evidence.md");
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(path, text.replace("title: Evidence", &format!("title: {}", [LONG; 4].join(", and ")))).unwrap();
    }) else { return };
    for (w, h) in [SIZES[1], SIZES[2], (620.0, 900.0), (560.0, 720.0), SMALL] {
        r.app.scene.resize(w, h, 1.0);
        r.app.scene.set_text_size(crate::scene::Which::Reading, 160);
        r.stop(1);
        r.stop(2);
        let path = r.dir.join("pages/evidence.md");
        std::fs::write(&path, r.text("evidence") + "More.\n").unwrap();
        r.key("k");
        r.frame();
        let why = format!("{} {w}x{h}", r.view);
        assert!(r.text("evidence").contains("from: agent"), "{why}: not kept unread");
        let (first, clip) = (r.app.scene.debrief_first_piece(), r.app.scene.debrief_words_rect());
        assert!(first.y >= clip.y && first.y + 30.0 <= clip.bottom(), "{why}: its first line {first:?} shows in {clip:?}");
        r.key("k");
        assert!(!r.text("evidence").contains("from: agent"), "{why}: then K keeps it: {}", r.said());
        r.undo();
    }
}

#[test]
fn a_changed_claim_shows_under_a_long_title_in_map() {
    a_changed_claim_shows_under_a_long_title(false);
}

#[test]
fn a_changed_claim_shows_under_a_long_title_in_page() {
    a_changed_claim_shows_under_a_long_title(true);
}

// ---- 2. one column, to its last line ----

const LONG: &str = "Evidence of a claim with a title long enough to wrap onto a second and a third line in the smallest window";

/// With long text, many sources and links and the largest reading size, the
/// title scrolls with the words, they keep a real share of the window, and
/// the last line and the last link can be reached and clicked.
fn the_last_line_is_reachable(page: bool) {
    let setup = |dir: &std::path::Path| {
        weakly_supported(dir);
        let body = "A long sentence about how the record was copied, by whom, and what each copy leaves out of it. ".repeat(14);
        let sources: String = (0..9).map(|n| format!("  - Archive box {n}, with a title long enough to wrap in a narrow reader (read: summary)\n")).collect();
        let page = format!("---\ntitle: {LONG}\nkind: claim\nlabel: agent: documented\nfrom: agent\nparents:\n  - far\nsources:\n{sources}---\n{body}\n");
        std::fs::write(dir.join("pages/evidence.md"), page).unwrap();
    };
    let Some(mut r) = review_with("reader-last", page, setup) else { return };
    for (w, h) in SIZES {
        for size in [100, 160] {
            r.app.scene.resize(w, h, 1.0);
            r.app.scene.set_text_size(crate::scene::Which::Reading, size);
            r.stop(1);
            r.stop(2);
            let why = format!("{} {w}x{h} {size}%", r.view);
            let clip = r.app.scene.debrief_words_rect();
            let reader = r.app.scene.layout.notes;
            assert!(clip.h >= reader.h * 0.55, "{why}: {clip:?} for the words in {reader:?}");
            assert!(reader_words(&r).contains("Evidence of a claim"), "{why}: its title first");
            r.app.scene.debrief_scroll(99_000.0);
            r.frame();
            assert!(r.app.scene.debrief_scrolled() > 0.0, "{why}: it scrolls");
            let (last, clip) = (r.app.scene.debrief_last_piece(), r.app.scene.debrief_words_rect());
            assert!(last.y >= clip.y && last.bottom() <= clip.bottom() + 0.6, "{why}: {last:?} in {clip:?}");
            assert!(!reader_words(&r).contains("Evidence of a claim"), "{why}: the title went with the words");
            let keep = r.app.scene.button_spot("DebriefDecide(Keep)").unwrap();
            assert!(keep.y >= clip.bottom(), "{why}: the buttons stay under them");
            // Its last link, by the last line or (a short window ends with
            // the other choices) a little over it.
            let whole = |r: &Review| r.app.scene.link_spots("far").into_iter().find(|l| l.y >= clip.y && l.bottom() <= clip.bottom());
            for _ in 0..40 {
                if whole(&r).is_none() {
                    r.app.scene.debrief_scroll(-20.0);
                    r.frame();
                }
            }
            let link = whole(&r).unwrap_or_else(|| panic!("{why}: the way to its parent near the end"));
            click(&mut r.app, link.mid());
            r.frame();
            assert_eq!(r.at(), 1, "{why}: the last link works");
        }
    }
}

#[test]
fn the_last_line_is_reachable_in_map() {
    the_last_line_is_reachable(false);
}

#[test]
fn the_last_line_is_reachable_in_page() {
    the_last_line_is_reachable(true);
}

/// A short window's bar has room for Keep alone: the reader ends with what
/// Doubt and Question do. A taller one says it on the bar only.
fn a_short_window_ends_with_the_other_choices(page: bool) {
    let Some(mut r) = review_with("reader-choices", page, weakly_supported) else { return };
    for (w, h) in SIZES {
        r.app.scene.resize(w, h, 1.0);
        r.stop(2);
        let text = r.app.scene.debrief_markdown();
        for part in ["Doubt makes its label DISPUTED, yours", "Question adds \"Who first said it?\""] {
            assert_eq!(text.contains(part), h < 600.0, "{} {w}x{h}: {part:?} in the reader", r.view);
            assert_eq!(r.app.scene.drew(part), h >= 600.0, "{} {w}x{h}: {part:?} on the bar", r.view);
        }
    }
}

#[test]
fn a_short_window_ends_with_the_other_choices_in_map() {
    a_short_window_ends_with_the_other_choices(false);
}

#[test]
fn a_short_window_ends_with_the_other_choices_in_page() {
    a_short_window_ends_with_the_other_choices(true);
}
