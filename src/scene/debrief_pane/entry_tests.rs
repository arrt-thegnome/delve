//! One click from the run log to its debrief, and one decision target: what
//! K, D, Q and Shift+K act on is what's shown, in the map and in page mode.
//! A module of `app/tests.rs`, so each key goes through `App::key_in` and
//! each click through the window's press and release.

use super::page_mode_tests::{key_with, named, now};
use super::*;
use crate::agents::State;
use crate::plex::Rect;
use crate::scene::debrief_tests::{by_hand, card, scene};

// The debrief's own screen, with its run map and review order.
#[path = "screen_tests.rs"]
mod screen_tests;

// What that screen covers, and what opens over it.
#[path = "cover_tests.rs"]
mod cover_tests;

// The guide over the reader, or beside it.
#[path = "cover_guide_tests.rs"]
mod cover_guide_tests;

// The decision bar under the reader.
#[path = "choice_tests.rs"]
mod choice_tests;

// The focused reader over it.
#[path = "reader_tests.rs"]
mod reader_tests;

// The review's end, and the ways on from it.
#[path = "finish_tests.rs"]
mod finish_tests;

// Every way round it by keyboard, with what has the keys ringed.
#[path = "focus_tests.rs"]
mod focus_tests;

// What a decision says, before it and after.
#[path = "words_tests.rs"]
mod words_tests;

// The selected stop, from its rows, the views and a preview.
#[path = "selection_tests.rs"]
mod selection_tests;

/// A press and release of the left button at a logical point.
fn click(app: &mut App, (x, y): (f32, f32)) {
    let s = app.scene.scale;
    app.cursor = (x * s, y * s);
    app.mouse_down();
    app.mouse_up();
}

/// An App on the debrief tests' library, with a log of 40 finished runs
/// ("r0" the oldest) and one still running, the newest.
fn log_app(name: &str) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (scene, dir) = scene(name);
    let (mut app, dir) = app_of(scene, dir);
    let mut runs: Vec<_> = (0..40u64)
        .map(|i| {
            let mut c = card(&format!("r{i}"), State::Done, Some("It rests on [[Evidence]]."));
            c.started = 1_000 + i;
            c
        })
        .collect();
    let mut going = card("going", State::Running, None);
    going.started = 2_000;
    runs.push(going);
    app.scene.toggle_run_log();
    app.scene.board.runs = runs;
    app.scene.frame(&gpu, now());
    Some((app, dir, gpu))
}

fn open_run(app: &App) -> Option<String> {
    app.scene.debrief.as_ref().map(|p| p.run().to_string())
}

#[test]
fn one_click_on_a_finished_run_opens_its_debrief() {
    let Some((mut app, _dir, gpu)) = log_app("log-click") else { return };
    // A running row can't open: it's chosen, says why, and the log stays.
    let going = app.scene.run_log_row("going").expect("drawn");
    click(&mut app, going.mid());
    assert!(app.scene.run_log_open() && !app.scene.debrief_open());
    assert!(app.scene.said_text().is_some_and(|s| s.contains("still going")), "{:?}", app.scene.said_text());
    // A finished one that isn't the chosen row: that very run.
    app.scene.frame(&gpu, now());
    let row = app.scene.run_log_row("r37").expect("drawn");
    click(&mut app, row.mid());
    assert_eq!(open_run(&app).as_deref(), Some("r37"));
    assert!(!app.scene.run_log_open(), "the log gives way");
}

#[test]
fn a_click_in_a_scrolled_log_opens_the_run_under_it() {
    let Some((mut app, _dir, gpu)) = log_app("log-scrolled") else { return };
    named(&mut app, NamedKey::PageDown);
    app.scene.frame(&gpu, now());
    assert!(app.scene.run_log_row("going").is_none(), "scrolled past the first rows");
    let area = app.scene.run_log_area().unwrap();
    let whole = |r: &Rect| r.y > area.y + 45.0 && r.bottom() < area.bottom() - 12.0;
    let (id, row) = (0..40).rev().map(|i| format!("r{i}")).find_map(|id| app.scene.run_log_row(&id).filter(whole).map(|r| (id, r))).expect("a whole row");
    click(&mut app, row.mid());
    assert_eq!(open_run(&app), Some(id));
}

/// A row scrolled partly under the log's head isn't under a click on the
/// head, and a click outside the box only closes it.
#[test]
fn the_logs_head_and_outside_open_nothing() {
    let Some((mut app, _dir, gpu)) = log_app("log-head") else { return };
    let area = app.scene.run_log_area().unwrap();
    let at = (area.x + 60.0, area.y + 30.0);
    let mut under = false;
    for _ in 0..60 {
        app.scene.run_log_scroll(7.0);
        app.scene.frame(&gpu, now());
        under |= (0..40).any(|i| app.scene.run_log_row(&format!("r{i}")).is_some_and(|r| r.contains(at.0, at.1)));
        click(&mut app, at);
        assert!(app.scene.run_log_open() && !app.scene.debrief_open(), "the head is no row");
    }
    assert!(under, "the case: a row runs on under the head");
    click(&mut app, (area.x - 10.0, area.y + 60.0));
    assert!(!app.scene.run_log_open() && !app.scene.debrief_open(), "outside closes it only");
}

#[test]
fn arrows_and_enter_open_the_chosen_run() {
    let Some((mut app, _dir, _gpu)) = log_app("log-keys") else { return };
    // Enter on the running one: it says why.
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.run_log_open() && !app.scene.debrief_open());
    for _ in 0..3 {
        named(&mut app, NamedKey::ArrowDown);
    }
    named(&mut app, NamedKey::ArrowUp);
    named(&mut app, NamedKey::Enter);
    assert_eq!(open_run(&app).as_deref(), Some("r38"));
    // Ctrl+Shift+A on a run that isn't the newest: the newest one's instead.
    key_with(&mut app, Key::Character("A".into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
    assert_eq!(open_run(&app).as_deref(), Some("r39"));
}

// ---- one decision target ----

const FAR: &str = "---\ntitle: Far away\nkind: claim\nfrom: agent\nparents:\n  - topic\njumps:\n  - evidence\n---\nFar's own words.\n";

/// A review open at its answer, on the map or in page mode (`page`), drawn
/// once. Stops: Far away (strong), Evidence (weak, a follow-up), a fix on
/// The claim, one left open. Far away and Evidence are both from an agent
/// and linked, so each is a click from the other; Topic is outside the run.
struct Review {
    app: App,
    dir: delve::testdir::TestDir,
    gpu: Gpu,
    view: &'static str,
    /// How many pages `click_page` has gone to by a link or a row.
    clicks: usize,
}

fn review_with(name: &str, page: bool, setup: impl Fn(&std::path::Path)) -> Option<Review> {
    let gpu = gpu()?;
    let view = if page { "page" } else { "map" };
    let (mut scene, dir) = scene(&format!("{name}-{view}"));
    std::fs::write(dir.join("pages/far.md"), FAR).unwrap();
    setup(dir.path());
    scene.resize(2560.0, 1440.0, 1.0);
    scene.reload();
    let (mut app, dir) = app_of(scene, dir);
    app.scene.frame(&gpu, now());
    if page {
        named(&mut app, NamedKey::Enter);
        assert!(app.scene.page_mode_on(), "page mode is open");
    }
    assert!(app.scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), now()));
    app.scene.frame(&gpu, now());
    Some(Review { app, dir, gpu, view, clicks: 0 })
}

/// `test` on a fresh review in each view.
fn in_each_view(name: &str, test: impl Fn(Review)) {
    for page in [false, true] {
        if let Some(review) = review_with(name, page, |_| {}) {
            test(review);
        }
    }
}

impl Review {
    fn frame(&mut self) {
        self.app.scene.frame(&self.gpu, now());
    }

    fn text(&self, id: &str) -> String {
        std::fs::read_to_string(self.dir.join(format!("pages/{id}.md"))).unwrap_or_default()
    }

    /// Every page's file, to see what a decision wrote.
    fn files(&self) -> Vec<(String, String)> {
        ["topic", "claim", "evidence", "far"].map(|id| (id.to_string(), self.text(id))).to_vec()
    }

    fn at(&self) -> usize {
        self.app.scene.debrief.as_ref().expect("open").at
    }

    fn said(&self) -> String {
        self.app.scene.said_text().unwrap_or_default().to_string()
    }

    /// K, D, Q; "K" with Shift.
    fn key(&mut self, c: &str) {
        let mods = if c == "K" { ModifiersState::SHIFT } else { ModifiersState::empty() };
        key_with(&mut self.app, Key::Character(c.into()), Some(c), mods);
    }

    fn undo(&mut self) {
        key_with(&mut self.app, Key::Character("z".into()), None, ModifiersState::CONTROL);
    }

    /// A link to `id` in the debrief's text, clicked.
    fn click_link(&mut self, id: &str) {
        self.frame();
        let pane = self.app.scene.layout.notes;
        let at = self.app.scene.link_spots(id).into_iter().find(|r| pane.contains(r.x + 1.0, r.y + 1.0));
        let at = at.unwrap_or_else(|| panic!("{}: a link to {id} in the pane", self.view));
        click(&mut self.app, at.mid());
        self.frame();
    }

    /// Steps straight to a stop, drawn.
    fn stop(&mut self, at: usize) {
        self.app.scene.debrief_at(at, now());
        self.frame();
    }

    /// Goes to a page as the mouse does on the debrief's screen, with one
    /// click: a link to it in the reader, else its row on the left (a page
    /// outside the run has one in the map only). With neither, through Find
    /// and a click on its row there.
    fn click_page(&mut self, id: &str) {
        self.frame();
        let scene = &self.app.scene;
        let link = scene.link_spots(id).into_iter().find(|r| scene.layout.notes.contains(r.x + 1.0, r.y + 1.0));
        let row = scene.button_spot(&format!("DebriefPage({id:?})")).or_else(|| scene.button_spot(&format!("DebriefStop({})", scene.page_stop_of(id)?)));
        if let Some(at) = link.or(row) {
            // (The same word clicked twice at once is a double-click, which
            // selects it: each click is off to the side of the last.)
            self.clicks += 1;
            let side = [0.5, 0.2, 0.8][self.clicks % 3];
            click(&mut self.app, (at.x + at.w * side, at.mid().1));
        } else {
            let title: String = scene.graph.get(id).expect("in the library").title.chars().take(30).collect();
            key_with(&mut self.app, Key::Character("k".into()), None, ModifiersState::CONTROL);
            type_str(&mut self.app, &title);
            assert_eq!(self.app.scene.find_results().first().map(|(found, _)| found.as_str()), Some(id), "{}: found", self.view);
            self.frame();
            let row = self.app.scene.found_spot(0);
            click(&mut self.app, row.mid());
        }
        self.frame();
        assert_eq!(self.app.scene.focus, id, "{}: it went there", self.view);
    }

    /// Where a key is clicked: its button on the decision bar, else its cap
    /// on the bottom bar (the smallest window's hasn't room for every one).
    fn cap_spot(&self, label: &str) -> Option<(f32, f32)> {
        let choice = match label {
            "K" => "Keep",
            "D" => "Doubt",
            "Q" => "Question",
            _ => {
                let (x, y) = self.app.scene.cap_centre(crate::scene::caps::Bar::Bottom, label)?;
                return Some((x / self.app.scene.scale, y / self.app.scene.scale));
            }
        };
        let spot = self.app.scene.button_spot(&format!("DebriefDecide({choice})"));
        Some(spot.unwrap_or_else(|| panic!("{}: no {choice} button", self.view)).mid())
    }

    /// The key's button or cap, clicked.
    fn click_cap(&mut self, label: &str) {
        self.frame();
        let at = self.cap_spot(label).unwrap_or_else(|| panic!("{}: no {label} cap", self.view));
        click(&mut self.app, at);
    }

    /// How many pages the throwaway library has.
    fn page_count(&self) -> usize {
        std::fs::read_dir(self.dir.join("pages")).unwrap().count()
    }

    /// The stop shown, the map's page and the page K, D and Q act on agree.
    fn agrees_on(&mut self, id: &str) {
        self.frame();
        let pane = self.app.scene.debrief.as_ref().expect("open");
        assert_eq!(pane.page_of(pane.stop()), Some(id), "{}: the stop", self.view);
        assert_eq!(self.app.scene.focus, id, "{}: the centre", self.view);
        let (keep, doubt, _) = self.app.scene.decisions_on();
        assert!(keep && doubt, "{}: its decisions are on", self.view);
    }
}

/// Each decision on `id` writes that page's and leaves `other` alone, by
/// key and by the bar's cap; one Ctrl+Z each puts it all back.
fn decides_only(r: &mut Review, id: &str, other: &str) {
    let before = r.files();
    for by_cap in [false, true] {
        for key in ["k", "d"] {
            if by_cap {
                r.click_cap(&key.to_uppercase());
            } else {
                r.key(key);
            }
            assert_ne!(r.files(), before, "{}: {key} on {id} (cap {by_cap}): {}", r.view, r.said());
            let want = if key == "k" { "from: agent" } else { "DISPUTED" };
            assert_eq!(r.text(id).contains(want), key == "d", "{}: {key} is {id}'s", r.view);
            assert!(r.text(other).contains("from: agent") && !r.text(other).contains("DISPUTED"), "{}: {other} untouched", r.view);
            r.undo();
            assert_eq!(r.files(), before, "{}: one undo", r.view);
        }
    }
}

#[test]
fn a_link_in_the_run_selects_its_stop_and_its_decisions() {
    in_each_view("in-run", |mut r| {
        r.click_link("evidence");
        assert_eq!(r.at(), 2, "{}: from the answer to Evidence's stop", r.view);
        r.agrees_on("evidence");
        decides_only(&mut r, "evidence", "far");
        // On to another of the run's pages: stop, evidence and target together.
        r.click_page("far");
        assert_eq!(r.at(), 1, "{}", r.view);
        r.agrees_on("far");
        assert!(r.app.scene.drew("STRONG"), "{}: Far away's grade is what's drawn", r.view);
        decides_only(&mut r, "far", "evidence");
    });
}

#[test]
fn a_link_to_the_page_already_there_selects_its_stop() {
    in_each_view("same-page", |mut r| {
        let t = now();
        r.app.scene.debrief_at(2, t);
        r.app.scene.debrief_at(0, t);
        assert_eq!((r.at(), r.app.scene.focus.as_str()), (0, "evidence"), "{}: the answer, Evidence still the centre", r.view);
        assert_eq!(r.app.scene.decisions_on(), (false, false, false), "{}: the answer has no target", r.view);
        r.click_link("evidence");
        assert_eq!(r.at(), 2, "{}", r.view);
        r.agrees_on("evidence");
    });
}

#[test]
fn question_makes_the_selected_stops_follow_up_only() {
    in_each_view("question", |mut r| {
        r.stop(2);
        let (before, count) = (r.files(), r.app.scene.graph.thoughts.len());
        for by_cap in [false, true] {
            if by_cap {
                r.click_cap("Q");
            } else {
                r.key("q");
            }
            assert_eq!(r.app.scene.graph.thoughts.len(), count + 1, "{}: {}", r.view, r.said());
            assert!(r.app.scene.graph.neighbours("evidence").children.iter().any(|c| r.app.scene.graph.get(&c.id).is_some_and(|p| p.title == "Who first said it?")));
            assert_eq!(r.text("far"), before[3].1, "{}", r.view);
            r.undo();
            assert_eq!((r.files(), r.app.scene.graph.thoughts.len()), (before.clone(), count), "{}", r.view);
        }
    });
}

/// Off the run's pages: a labelled preview, every decision off by key and
/// by cap, and the way back lands on the same stop.
#[test]
fn an_outside_page_is_a_preview_until_the_review_is_back() {
    in_each_view("outside", |mut r| {
        r.stop(1);
        let visited = r.app.scene.debrief.as_ref().unwrap().unvisited_count();
        for back in ["esc", "button", "backspace"] {
            r.click_page("topic");
            assert_eq!(r.at(), 1, "{}: the stop is kept", r.view);
            for words in ["PREVIEW", "RETURN TO REVIEW"] {
                assert!(r.app.scene.drew(words), "{}: {words} is drawn", r.view);
            }
            assert_eq!(r.app.scene.decisions_on(), (false, false, false), "{}: suspended", r.view);
            let before = r.files();
            for key in ["k", "d", "q", "K"] {
                r.key(key);
                assert_eq!(r.files(), before, "{}: {key} while the target is hidden", r.view);
                assert!(r.said().contains("preview"), "{}: {key} says why: {}", r.view, r.said());
            }
            for cap in ["K", "D", "Q", "Shift+K"] {
                r.click_cap(cap);
                assert_eq!(r.files(), before, "{}: the {cap} cap", r.view);
            }
            // The run's own card on the board keeps it all too: not now.
            r.app.scene.keep_run("1");
            assert!(r.said().contains("preview"), "{}: {}", r.view, r.said());
            match back {
                "esc" => named(&mut r.app, NamedKey::Escape),
                "backspace" => named(&mut r.app, NamedKey::Backspace),
                _ => {
                    r.frame();
                    let at = r.app.scene.button_spot("DebriefReturn").expect("the button");
                    click(&mut r.app, at.mid());
                }
            }
            assert_eq!(r.at(), 1, "{}: {back} doesn't advance", r.view);
            r.agrees_on("far");
            assert!(!r.app.scene.drew("RETURN TO REVIEW"), "{}: the preview is gone", r.view);
            assert_eq!(r.app.scene.debrief.as_ref().unwrap().unvisited_count(), visited, "{}: no visit made", r.view);
        }
        assert_eq!(r.app.scene.page_view(), r.view == "page", "the view is kept");
    });
}

/// The answer and what's left open are about no page: going to one outside
/// the run from there is a preview as well, and the way back is the page
/// the map was on.
#[test]
fn an_outside_page_is_a_preview_from_the_answer_and_whats_left_open() {
    in_each_view("outside-answer", |mut r| {
        for at in [0, 4] {
            r.stop(3);
            r.stop(at);
            assert_eq!((r.at(), r.app.scene.focus.as_str()), (at, "claim"), "{}", r.view);
            // (Claim is a fix: going to it picks no stop.)
            for back in ["esc", "button", "link"] {
                r.click_page("topic");
                assert_eq!(r.at(), at, "{}: the stop is kept", r.view);
                for words in ["PREVIEW", "RETURN TO REVIEW"] {
                    assert!(r.app.scene.drew(words), "{}: {words} at stop {at}", r.view);
                }
                let before = r.files();
                r.key("K");
                assert_eq!(r.files(), before, "{}: keep all waits", r.view);
                assert!(r.said().contains("preview"), "{}: {}", r.view, r.said());
                assert!(r.app.scene.bar_why("Shift+K").is_some_and(|w| w.contains("preview")), "{}", r.view);
                match back {
                    "esc" => named(&mut r.app, NamedKey::Escape),
                    "link" => {
                        // The page it was on before is a preview too, gone
                        // to from this one.
                        r.click_page("claim");
                        assert!(r.app.scene.drew("PREVIEW · THE CLAIM"), "{}", r.view);
                        named(&mut r.app, NamedKey::Escape);
                    }
                    _ => {
                        r.frame();
                        let spot = r.app.scene.button_spot("DebriefReturn").expect("the button");
                        click(&mut r.app, spot.mid());
                    }
                }
                r.frame();
                assert!(r.app.scene.debrief_open(), "{}: {back} keeps the review", r.view);
                assert!(!r.app.scene.drew("RETURN TO REVIEW"), "{}: {back}: the preview is gone", r.view);
                assert_eq!((r.at(), r.app.scene.focus.as_str()), (at, "claim"), "{}: {back}", r.view);
            }
            // Stepping out of a preview leaves it behind for good.
            r.click_page("topic");
            r.stop(2);
            r.agrees_on("evidence");
            r.stop(at);
            assert!(!r.app.scene.drew("RETURN TO REVIEW"), "{}: entered again, it's no preview", r.view);
            // From a preview on to a page of the run: its stop, no preview.
            r.stop(3);
            r.stop(at);
            r.click_page("topic");
            r.app.scene.go("far", now(), true);
            assert_eq!(r.at(), 1, "{}", r.view);
            r.agrees_on("far");
            assert!(!r.app.scene.drew("RETURN TO REVIEW"), "{}", r.view);
        }
    });
}

/// However long the previewed page's title, what to do is readable in Just
/// changed: the title is what's cut.
#[test]
fn a_refusal_leads_with_what_to_do() {
    let long = "A page outside the run whose title goes on far longer than the panel's screen ".repeat(4);
    for page in [false, true] {
        let titled = |dir: &std::path::Path| std::fs::write(dir.join("pages/topic.md"), format!("---\ntitle: {}\nparents:\n  - library\n---\nA topic.\n", long.trim())).unwrap();
        let Some(mut r) = review_with("long-title", page, titled) else { return };
        for (w, h) in [(2548.0, 1402.0), (1440.0, 900.0)] {
            r.app.scene.resize(w, h, 1.0);
            r.stop(1);
            r.click_page("topic");
            for key in ["k", "d", "q", "K"] {
                r.key(key);
                r.frame();
                assert!(r.app.scene.drew("Esc, then decide"), "{} {w}x{h} {key}: {}", r.view, r.said());
            }
            named(&mut r.app, NamedKey::Escape);
        }
    }
}

/// The page changed on disk after it was shown: the first key reads it
/// again and writes nothing; once it's drawn, the same key decides.
#[test]
fn a_page_changed_on_disk_is_shown_again_before_a_decision() {
    for reloaded in [false, true] {
        in_each_view("changed", |mut r| {
            let newer = r.text("evidence").replace("title: Evidence", "title: Evidence, revised") + "It now says the opposite.\n";
            for key in ["k", "d", "q"] {
                r.app.scene.debrief_at(1, now());
                r.app.scene.debrief_at(2, now());
                r.frame();
                let text = format!("{newer}{key} {reloaded}\n");
                std::fs::write(r.dir.join("pages/evidence.md"), &text).unwrap();
                if reloaded {
                    // The window saw the change first, and drew it.
                    r.app.scene.reload();
                    r.frame();
                    assert!(r.app.scene.drew("CHANGED"), "{}: says it changed", r.view);
                }
                let before = r.files();
                r.key(key);
                assert_eq!(r.files(), before, "{}: {key} on what was shown before", r.view);
                assert!(r.said().contains("changed"), "{}: {}", r.view, r.said());
                // Pressed again before it's drawn: still not seen.
                r.key(key);
                assert_eq!(r.files(), before, "{}: {key} before the new text is drawn", r.view);
                r.frame();
                r.key(key);
                assert_ne!(r.app.scene.undo_count(), 0, "{}: {key} after reading it: {}", r.view, r.said());
                r.undo();
                assert_eq!(r.text("evidence"), text, "{}: undone", r.view);
            }
        });
    }
}

/// A label on a link to the page, in another page's file, changed on disk:
/// Keep would confirm a label that was never shown.
#[test]
fn a_changed_link_label_is_shown_again_before_keep() {
    in_each_view("changed-link", |mut r| {
        r.stop(2);
        let claim = r.text("claim").replace("agent: documented", "agent: disputed");
        std::fs::write(r.dir.join("pages/claim.md"), &claim).unwrap();
        let before = r.files();
        r.key("k");
        assert_eq!(r.files(), before, "{}: {}", r.view, r.said());
        r.frame();
        // The new label itself is on screen, with the page whose link it is.
        let names = |m: &str| m.contains("DISPUTED") && m.contains("The claim");
        assert!(r.app.scene.drew_where(names), "{}: the new label is shown", r.view);
        r.key("k");
        assert!(!r.text("claim").contains("agent:"), "{}: {}", r.view, r.said());
        r.frame();
        assert!(!r.app.scene.drew_where(names), "{}: kept, it's no news", r.view);
    });
}

/// Seen by the window first, in the smallest one: the new label is named
/// there too, before any key.
#[test]
fn a_changed_link_label_is_named_in_the_smallest_window() {
    in_each_view("changed-link-small", |mut r| {
        r.app.scene.resize(560.0, 480.0, 1.0);
        r.stop(2);
        let claim = r.text("claim").replace("agent: documented", "agent: disputed");
        std::fs::write(r.dir.join("pages/claim.md"), &claim).unwrap();
        r.app.scene.reload();
        r.frame();
        assert!(r.app.scene.drew_where(|m| m.contains("DISPUTED") && m.contains("The claim")), "{}: the new label is shown", r.view);
    });
}

#[test]
fn a_deleted_page_takes_no_decision() {
    in_each_view("deleted", |mut r| {
        for key in ["k", "d", "q"] {
            r.app.scene.debrief_at(2, now());
            r.frame();
            let evidence = r.text("evidence");
            std::fs::remove_file(r.dir.join("pages/evidence.md")).unwrap();
            r.key(key);
            assert!(!r.dir.join("pages/evidence.md").exists(), "{}: {key} doesn't write it back", r.view);
            assert!(r.said().contains("gone"), "{}: {key}: {}", r.view, r.said());
            r.frame();
            assert_eq!(r.app.scene.decisions_on(), (false, false, false), "{}", r.view);
            assert_eq!(r.app.scene.undo_count(), 0,"{}: nothing written", r.view);
            std::fs::write(r.dir.join("pages/evidence.md"), evidence).unwrap();
            r.app.scene.reload();
            r.app.scene.debrief_at(0, now());
        }
    });
}

/// Keep all leaves a page that changed since the review opened, until its
/// stop has been looked at.
#[test]
fn keep_all_leaves_a_page_that_changed_unseen() {
    in_each_view("changed-all", |mut r| {
        std::fs::write(r.dir.join("pages/far.md"), FAR.replace("own words", "other words")).unwrap();
        let before = r.files();
        r.key("K");
        assert_eq!(r.files(), before, "{}: {}", r.view, r.said());
        assert!(r.said().contains("changed"), "{}: {}", r.view, r.said());
        r.app.scene.debrief_at(1, now());
        r.frame();
        r.key("K");
        assert!(!r.text("far").contains("from: agent"), "{}: seen, it's kept: {}", r.view, r.said());
        assert_eq!(r.text("evidence"), before[2].1, "{}: the weak one waits", r.view);
        r.undo();
        assert_eq!(r.files(), before, "{}", r.view);
    });
}

#[test]
fn undo_reveals_the_card_under_a_preview_or_list() {
    in_each_view("undo-covered", |mut r| {
        r.stop(1);
        r.key("k");
        r.stop(1);
        r.click_page("topic");
        r.undo();
        r.agrees_on("far");
        r.app.scene.resize(560.0, 480.0, 1.0);
        r.key("k");
        r.frame();
        r.key("l");
        r.frame();
        assert_eq!(r.app.scene.debrief_chosen(), Some(2));
        r.undo();
        r.agrees_on("far");
        assert!(r.app.scene.debrief_chosen().is_none());
    });
}

/// The app's own writes and undos never ask for another look.
#[test]
fn own_edits_and_undo_leave_the_decisions_on() {
    in_each_view("own", |mut r| {
        r.stop(2);
        let before = r.files();
        for key in ["d", "k", "q", "k", "d"] {
            r.key(key);
            assert!(!r.said().contains("changed"), "{}: {key}: {}", r.view, r.said());
            assert_ne!(r.app.scene.undo_count(), 0, "{}: {key} acted: {}", r.view, r.said());
            r.undo();
            assert_eq!(r.files(), before, "{}: {key}", r.view);
        }
        // Revisit the doubted page to keep it, then keep the linked page.
        r.key("d");
        r.agrees_on("far");
        r.click_page("evidence");
        r.key("k");
        assert!(!r.text("evidence").contains("from: agent"), "{}: {}", r.view, r.said());
        r.agrees_on("far");
        r.key("k");
        assert!(!r.text("far").contains("from: agent"), "{}: {}", r.view, r.said());
        for _ in 0..3 {
            r.undo();
        }
        assert_eq!(r.files(), before, "{}", r.view);
        r.agrees_on("evidence");
    });
}

/// Only a held mark waits (DOCUMENTED on an exposure link): Keep is off
/// and says why. With the page itself waiting too, Keep takes that and
/// leaves the mark.
#[test]
fn keep_is_off_when_only_held_marks_wait() {
    const HELD: &str = "---\ntitle: The claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - evidence | influence | exposure | agent: documented\n---\nThe claim's own notes.\n";
    for page in [false, true] {
        let only = |dir: &std::path::Path| {
            std::fs::write(dir.join("pages/claim.md"), HELD).unwrap();
            std::fs::write(dir.join("pages/evidence.md"), "---\ntitle: Evidence\nkind: claim\nparents:\n  - claim\n---\nMine.\n").unwrap();
        };
        let Some(mut r) = review_with("held-only", page, only) else { return };
        r.stop(2);
        assert!(!r.app.scene.decisions_on().0, "{}: nothing can be kept", r.view);
        let before = r.files();
        r.key("k");
        assert_eq!(r.files(), before);
        assert!(r.said().contains("exposure"), "{}: {}", r.view, r.said());
        assert!(r.app.scene.decision_why("K").is_some_and(|w| w.contains("exposure")), "{}: the cap's reason", r.view);
        let mixed = |dir: &std::path::Path| std::fs::write(dir.join("pages/claim.md"), HELD).unwrap();
        let mut r = review_with("held-mixed", page, mixed).expect("a GPU");
        r.stop(2);
        assert!(r.app.scene.decisions_on().0, "{}", r.view);
        let claim = r.text("claim");
        r.key("k");
        assert!(!r.text("evidence").contains("agent"), "{}: the page is kept", r.view);
        assert_eq!(r.text("claim"), claim, "{}: the held mark waits", r.view);
        assert!(!r.app.scene.decisions_on().0, "{}: only the held mark is left", r.view);
    }
}

/// Follow Far away in Ctrl+R, browse past it to the claim (outside the
/// page stops), then click Far away while the claim is still centred.
fn click_back_row(page: bool, answer: bool) {
    let Some(mut r) = review_with("click-back", page, |_| {}) else { return };
    if answer {
        r.stop(1);
        r.stop(0);
    } else {
        r.stop(2);
    }
    let before = r.files();
    let left = |r: &Review| r.app.scene.debrief.as_ref().unwrap().unvisited_count();
    let pending = left(&r);
    key_with(&mut r.app, Key::Character("r".into()), None, ModifiersState::CONTROL);
    named(&mut r.app, NamedKey::ArrowDown);
    r.frame();
    assert_eq!(r.app.scene.focus, "far");
    let far = r.app.scene.chosen_review_rect();
    named(&mut r.app, NamedKey::ArrowDown);
    r.frame();
    assert_eq!(r.app.scene.focus, "claim");
    assert_eq!(r.at(), if answer { 0 } else { 1 });
    assert_eq!(left(&r), pending, "browsing must not count");
    assert_eq!(r.app.scene.decisions_on(), (false, false, false));
    click(&mut r.app, far.mid());
    r.agrees_on("far");
    assert_eq!(left(&r), pending - usize::from(!answer), "{}: visit the clicked stop exactly once", r.view);
    assert!(!r.app.scene.drew("RETURN TO REVIEW"));
    assert!(!r.said().starts_with("Preview · "));
    assert_eq!(r.files(), before);
}

#[test]
fn click_back_row_from_answer_in_map() { click_back_row(false, true); }
#[test]
fn click_back_row_from_answer_in_page() { click_back_row(true, true); }
#[test]
fn click_back_row_counts_the_visit_in_map() { click_back_row(false, false); }
#[test]
fn click_back_row_counts_the_visit_in_page() { click_back_row(true, false); }

#[test]
fn click_back_from_a_preview_enters_the_run_page() {
    // (A preview shows its page alone, so the link back is in its text.)
    let linked = |dir: &std::path::Path| {
        let path = dir.join("pages/claim.md");
        let claim = std::fs::read_to_string(&path).unwrap();
        std::fs::write(path, claim.trim_end().to_owned() + "\n\nIt rests on [[Evidence]].\n").unwrap();
    };
    for page in [false, true] {
        let Some(mut r) = review_with("click-back-link", page, linked) else { return };
        for at in [0, 4] {
            r.stop(2);
            r.stop(at);
            r.click_page("claim");
            assert!(r.app.scene.drew("RETURN TO REVIEW"));
            if at == 0 {
                r.click_link("evidence");
            } else {
                let row = r.app.scene.button_spot("DebriefStop(2)").expect("Evidence's row on the left");
                click(&mut r.app, row.mid());
                r.frame();
            }
            r.agrees_on("evidence");
            assert!(r.app.scene.decisions_on().2);
            assert!(!r.app.scene.drew("RETURN TO REVIEW"));
        }
    }
}

#[test]
fn click_back_controls_restore_the_answer_without_entering_a_page() {
    in_each_view("passive-return", |mut r| {
        r.stop(1);
        r.stop(0);
        let left = r.app.scene.debrief.as_ref().unwrap().unvisited_count();
        for back in ["escape", "button", "history", "browse"] {
            r.click_page("topic");
            match back {
                "escape" => named(&mut r.app, NamedKey::Escape),
                "history" => named(&mut r.app, NamedKey::Backspace),
                "browse" => {
                    // The list remembers its first move in history, but
                    // dismissing it without choosing a row is not a visit.
                    key_with(&mut r.app, Key::Character("r".into()), None, ModifiersState::CONTROL);
                    named(&mut r.app, NamedKey::ArrowDown);
                    named(&mut r.app, NamedKey::Escape);
                }
                _ => {
                    let button = r.app.scene.button_spot("DebriefReturn").unwrap();
                    click(&mut r.app, button.mid());
                }
            }
            r.frame();
            assert_eq!((r.at(), r.app.scene.focus.as_str()), (0, "far"), "{}: {back}", r.view);
            assert!(!r.app.scene.drew("RETURN TO REVIEW"));
            assert_eq!(r.app.scene.decisions_on(), (false, false, false));
            assert_eq!(r.app.scene.debrief.as_ref().unwrap().unvisited_count(), left);
        }
    });
}

fn accept_followed_row(page: bool, start: usize, mouse: bool) {
    let Some(mut r) = review_with("accept-row", page, |_| {}) else { return };
    r.stop(start);
    let before = r.files();
    let left = r.app.scene.debrief.as_ref().unwrap().unvisited_count();
    key_with(&mut r.app, Key::Character("r".into()), None, ModifiersState::CONTROL);
    for _ in 0..5 {
        named(&mut r.app, NamedKey::ArrowDown);
        if r.app.scene.focus == "far" {
            break;
        }
    }
    r.frame();
    assert_eq!(r.app.scene.focus, "far", "follow a different run page");
    assert_eq!(r.app.scene.debrief.as_ref().unwrap().unvisited_count(), left);
    if mouse {
        let row = r.app.scene.chosen_review_rect();
        click(&mut r.app, row.mid());
    } else {
        named(&mut r.app, NamedKey::Tab);
    }
    r.agrees_on("far");
    assert!(!r.said().starts_with("Preview · "), "{}: stale instructions after a visit: {}", r.view, r.said());
    assert_eq!(r.app.scene.debrief.as_ref().unwrap().unvisited_count(), left - 1, "{} from {start}, mouse={mouse}", r.view);
    assert_eq!(r.files(), before, "opening the row never confirms it");
}

#[test]
fn tab_accepts_the_followed_run_page() {
    for page in [false, true] {
        for start in [0, 2, 3, 4] {
            accept_followed_row(page, start, false);
        }
    }
}

#[test]
fn clicking_a_followed_row_counts_the_visit() {
    for page in [true, false] {
        for start in [2, 0, 3, 4] {
            accept_followed_row(page, start, true);
        }
    }
}

fn reread_after_scroll(page: bool) {
    let Some(mut r) = review_with("scroll-change", page, |dir| {
        let long = FAR.to_owned() + &"More about this claim.\n\n".repeat(60);
        std::fs::write(dir.join("pages/far.md"), long).unwrap();
    }) else { return };
    r.app.scene.resize(560.0, 480.0, 1.0);
    r.stop(1);
    // The reader has the claim's whole text in both views: scroll that.
    r.app.scene.debrief_scroll(5000.0);
    r.frame();
    assert!(r.app.scene.debrief_scrolled() > 200.0, "start well below the first line");
    let revised = r.text("far").replace("Far's own words.", "[[Topic]] contradicts this claim.\n");
    std::fs::write(r.dir.join("pages/far.md"), revised).unwrap();
    let before = r.files();
    r.key("k");
    assert_eq!(r.files(), before);
    assert!(!r.app.scene.decisions_on().0);
    r.frame();
    assert_eq!(r.app.scene.debrief_scrolled(), 0.0, "{}: the new claim must be in view", r.view);
    assert!(r.app.scene.debrief_first_piece_visible());
    let claim = r.app.scene.layout.notes;
    assert!(r.app.scene.link_spots("topic").iter().any(|hit| hit.y >= claim.y && hit.bottom() <= claim.bottom()),
        "the revised opening link is visible in the claim");
    assert!(r.app.scene.decisions_on().0);
    r.key("k");
    assert!(!r.text("far").contains("from: agent"));
}

#[test]
fn map_rereads_a_scrolled_claim_from_the_start() {
    reread_after_scroll(false);
}

#[test]
fn page_rereads_a_scrolled_claim_from_the_start() {
    reread_after_scroll(true);
}

/// A wheel event can arrive between the refusal and the redraw. A frame
/// showing only the end of the revised page cannot unlock Keep.
#[test]
fn scrolling_before_the_redraw_cannot_acknowledge_a_change() {
    in_each_view("wheel-before-frame", |mut r| {
        r.app.scene.resize(560.0, 480.0, 1.0);
        r.stop(1);
        let long = FAR.replace("Far's own words.", "Revised.") + &"More detail.\n\n".repeat(50);
        std::fs::write(r.dir.join("pages/far.md"), long).unwrap();
        r.app.scene.reload();
        r.frame();
        let before = r.files();
        r.key("k");
        r.app.scene.scroll_notes(1000.0);
        r.frame();
        assert!(r.app.scene.notes_scroll > 0.0 || r.app.scene.debrief_scrolled() > 0.0);
        assert!(!r.app.scene.decisions_on().0, "{}", r.view);
        r.key("k");
        assert_eq!(r.files(), before);
        r.frame();
        assert!(r.app.scene.decisions_on().0);
    });
}

/// The review list (Ctrl+R) follows its rows on the map: over the answer
/// that picks no stop, and its own keys keep working over a debrief.
#[test]
fn the_review_list_following_its_rows_picks_no_stop() {
    in_each_view("listed", |mut r| {
        let left = r.app.scene.debrief.as_ref().unwrap().unvisited_count();
        key_with(&mut r.app, Key::Character("r".into()), None, ModifiersState::CONTROL);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..4 {
            named(&mut r.app, NamedKey::ArrowDown);
            seen.insert(r.app.scene.focus.clone());
            assert_eq!(r.at(), 0, "{}: still the answer on {}", r.view, r.app.scene.focus);
        }
        assert!(seen.contains("far") || seen.contains("evidence"), "{}: the list went to a page of the run: {seen:?}", r.view);
        named(&mut r.app, NamedKey::Escape);
        assert_eq!(r.app.scene.debrief.as_ref().expect("Esc closes the list only").unvisited_count(), left, "{}", r.view);
    });
}

#[test]
fn a_real_move_counts_even_with_chat_or_guide_in_the_pane() {
    for (start, kind) in [(0, "answer"), (1, "page"), (3, "fix")] {
        in_each_view("chat-follow", |mut r| {
            r.stop(start);
            let left = r.app.scene.debrief.as_ref().unwrap().unvisited_count();
            r.key("r");
            r.click_page("evidence");
            assert_eq!(r.at(), 2, "{} from {kind}", r.view);
            assert_eq!(r.app.scene.debrief.as_ref().unwrap().unvisited_count(), left - 1);
        });
    }
    in_each_view("guide-follow", |mut r| {
        named(&mut r.app, NamedKey::F1);
        r.app.scene.go("evidence", now(), true);
        assert_eq!(r.at(), 2, "{}", r.view);
    });
}

#[test]
fn leaving_an_overlay_on_an_outside_page_cannot_keep_the_run() {
    for overlay in ["chat", "guide", "review"] {
        in_each_view("covered-answer", |mut r| {
            if overlay == "chat" {
                r.app.scene.resize(1440.0, 700.0, 1.0);
                r.key("r");
            } else if overlay == "guide" {
                named(&mut r.app, NamedKey::F1);
            } else {
                key_with(&mut r.app, Key::Character("r".into()), None, ModifiersState::CONTROL);
                named(&mut r.app, NamedKey::ArrowDown);
            }
            r.app.scene.go("topic", now(), overlay != "review");
            named(&mut r.app, NamedKey::Escape);
            r.frame();
            let before = r.files();
            r.key("K");
            assert_eq!(r.files(), before, "{} {overlay}", r.view);
            assert!(r.app.scene.button_spot("DebriefReturn").is_some());
            for k in ["k", "d", "q"] {
                r.key(k);
                assert!(r.said().contains("preview"), "{overlay} {k}: {}", r.said());
            }
            named(&mut r.app, NamedKey::Escape);
            assert_eq!(r.app.scene.focus, "claim");
            assert_eq!(r.at(), 0);
        });
    }
}

#[test]
fn a_changed_stance_cannot_be_kept_without_review() {
    for action in ["k", "K"] {
        for page in [false, true] {
            let setup = |dir: &std::path::Path| {
                let claim = "---\ntitle: The claim\nkind: claim\nchildren:\n  - far | for | agent: documented\n---\n";
                std::fs::write(dir.join("pages/claim.md"), claim).unwrap();
            };
            let Some(mut r) = review_with("stance", page, setup) else { return };
            r.stop(1);
            std::fs::write(r.dir.join("pages/claim.md"), r.text("claim").replace("| for |", "| against |")).unwrap();
            let before = r.files();
            r.key(action);
            assert_eq!(r.files(), before, "{}: {action}", r.view);
            r.frame();
            assert!(r.app.scene.drew_where(|m| m.contains("against") && m.contains("The claim")));
        }
    }
}

#[test]
fn a_second_incoming_link_is_a_change_even_with_the_same_label() {
    in_each_view("second-link", |mut r| {
        r.stop(2);
        let claim = r.text("claim").replace("agent: documented", "agent: documented\n  - evidence | agent: documented");
        std::fs::write(r.dir.join("pages/claim.md"), claim).unwrap();
        let before = r.files();
        r.key("k");
        assert_eq!(r.files(), before);
        r.frame();
        assert!(r.app.scene.drew_where(|m| m.contains("DOCUMENTED") && m.contains("The claim")));
    });
}

fn change_links(r: &Review, count: usize) {
    for n in 0..count {
        let page = format!("---\ntitle: Source {n}\nkind: claim\nchildren:\n  - evidence | agent: disputed\n---\n");
        std::fs::write(r.dir.join(format!("pages/source-{n}.md")), page).unwrap();
    }
}

#[test]
fn five_changed_links_name_three_count_two_and_wait_for_keep() {
    in_each_view("five-links", |mut r| {
        r.stop(2);
        change_links(&r, 5);
        r.key("k");
        r.frame();
        let named = (0..5).filter(|n| r.app.scene.drew_where(|line| line.contains("DISPUTED") && line.contains(&format!("Source {n}")))).count();
        assert_eq!(named, 3);
        assert!(r.app.scene.drew("and 2 more new link labels"));
        let pending = |r: &Review| (0..5).filter(|n| r.text(&format!("source-{n}")).contains("agent: disputed")).count();
        assert_eq!(pending(&r), 5);
        r.key("k");
        assert_eq!(pending(&r), 0);
        r.undo();
        assert_eq!(pending(&r), 5);
    });
}

#[test]
fn changed_links_leave_the_actual_claim_visible_in_a_short_pane() {
    for count in [1, 5] {
        for size in [100, 160] {
            let Some(mut r) = review_with("short-body", false, |dir| {
                let f = dir.join("pages/evidence.md");
                std::fs::write(&f, std::fs::read_to_string(&f).unwrap() + "[[Topic]] supports this claim.\n").unwrap();
            }) else { return };
            r.app.scene.resize(560.0, 480.0, 1.0);
            r.app.scene.set_text_size(crate::scene::Which::Reading, size);
            r.stop(2);
            change_links(&r, count);
            r.key("k");
            r.frame();
            let area = r.app.scene.layout.notes;
            assert!(r.app.scene.link_spots("topic").iter().any(|s| s.y >= area.y && s.bottom() <= area.bottom()),
                "{count} labels, {size}%: body link must fit in the pane");
            assert!(r.app.scene.drew_where(|line| line.contains("DISPUTED") && line.contains("Source ")), "the change is visible too");
            r.key("k");
            assert!(!r.text("source-0").contains("agent: disputed"));
        }
    }
}

#[test]
fn five_changes_still_leave_the_page_note_and_the_decision_reachable() {
    let Some(mut r) = review_with("short-note", true, |_| {}) else { return };
    r.app.scene.resize(560.0, 480.0, 1.0);
    r.app.scene.set_text_size(crate::scene::Which::Reading, 160);
    r.stop(2);
    change_links(&r, 5);
    r.key("k");
    r.frame();
    assert!(r.app.scene.drew("and 2 more new link labels"));
    assert!(r.app.scene.debrief_first_piece_visible(), "the note heading must fit inside the scroll area");
    r.key("k");
    assert!(!r.text("source-0").contains("agent: disputed"));
}

/// Entering a changed stop queues a draw. Until that draw, a second key
/// (including a held shortcut) must not be able to approve unseen edits.
#[test]
fn reentering_a_changed_stop_waits_for_its_body() {
    in_each_view("changed-return", |mut r| {
        r.stop(2);
        change_links(&r, 1);
        r.key("k");
        r.app.scene.debrief_at(1, now());
        r.app.scene.debrief_at(2, now());
        r.key("k");
        assert!(r.text("source-0").contains("agent: disputed"));
        r.frame();
        assert!(r.app.scene.drew_where(|m| m.contains("DISPUTED") && m.contains("Source 0")));
        r.key("k");
        assert!(!r.text("source-0").contains("agent: disputed"));
    });
}

/// The tour's own moves and the map's: the answer, a fix and a left-open
/// stop stay themselves whatever page is the centre, and going back never
/// counts as a visit.
#[test]
fn the_centre_moving_never_makes_a_stop_or_a_visit() {
    in_each_view("no-loops", |mut r| {
        let t = now();
        let left = |r: &Review| r.app.scene.debrief.as_ref().unwrap().unvisited_count();
        // Back in the history from a page stop to a page of the run that
        // was never a stop: shown with its own stop, not counted as visited.
        r.app.scene.close_debrief();
        r.app.scene.go("far", t, true);
        r.app.scene.go("claim", t, true);
        r.app.scene.open_debrief_with(card("2", State::Done, Some("x")), by_hand(), t);
        r.app.scene.debrief_at(2, t);
        let before = left(&r);
        named(&mut r.app, NamedKey::Backspace);
        assert_eq!((r.app.scene.focus.as_str(), r.at()), ("claim", 2), "{}: outside, the stop is kept", r.view);
        named(&mut r.app, NamedKey::Backspace);
        assert_eq!(left(&r), before, "{}: no visit by going back", r.view);
        r.agrees_on("far");
        // Entering the stop itself is a visit.
        r.app.scene.debrief_at(0, t);
        r.app.scene.debrief_at(1, t);
        assert_eq!(left(&r), before - 1, "{}", r.view);
        // The answer again, its page still the centre: no target, nothing moves.
        named(&mut r.app, NamedKey::ArrowLeft);
        assert_eq!((r.at(), r.app.scene.focus.as_str()), (0, "far"), "{}", r.view);
        assert_eq!(r.app.scene.decisions_on(), (false, false, false), "{}", r.view);
        let files = r.files();
        for key in ["k", "d", "q"] {
            r.key(key);
        }
        assert_eq!(r.files(), files, "{}: the answer decides nothing", r.view);
        // Back over the history at the answer: still the answer.
        named(&mut r.app, NamedKey::Backspace);
        assert_eq!(r.at(), 0, "{}", r.view);
        // A fix on a page that is a stop too stays the fix.
        r.app.scene.debrief.as_mut().unwrap().debrief.fixes[0].id = "evidence".into();
        r.app.scene.debrief_at(3, t);
        assert_eq!((r.at(), r.app.scene.focus.as_str()), (3, "evidence"), "{}", r.view);
        assert_eq!(r.app.scene.decisions_on(), (false, false, false), "{}", r.view);
        // Left open, then back to it from a page elsewhere.
        named(&mut r.app, NamedKey::ArrowRight);
        assert_eq!(r.at(), 4, "{}", r.view);
        named(&mut r.app, NamedKey::Backspace);
        assert_eq!(r.at(), 4, "{}: a manual stop stays", r.view);
    });
}
