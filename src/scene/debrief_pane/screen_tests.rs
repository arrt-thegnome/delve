//! The debrief's own screen, in both views: it opens on the run's answer,
//! nothing under it takes input, and its left side is the run's map or its
//! review order. On `entry_tests.rs`'s review, through its keys and clicks.

use super::*;

const SIZES: [(f32, f32); 5] = [(2560.0, 1440.0), (1440.0, 1100.0), (1440.0, 900.0), (1440.0, 700.0), (560.0, 480.0)];

fn row(app: &App, at: usize) -> Option<Rect> {
    app.scene.button_spot(&format!("DebriefStop({at})"))
}

/// The stop marked as the one being read, by the words on its row.
fn marked(r: &Review) -> Vec<usize> {
    (0..60).filter(|at| row(&r.app, *at).is_some_and(|b| r.app.scene.drew_in(b).iter().any(|w| w.contains("NOW READING")))).collect()
}

/// The header's controls, the debrief drawn, and none of the library's.
fn on_the_screen(app: &App, why: &str) {
    for button in ["DebriefSummary", "DebriefClose", "DebriefView(false)", "DebriefView(true)"] {
        assert!(app.scene.button_spot(button).is_some(), "{why}: {button}");
    }
    assert!(app.scene.drew("DEBRIEF"), "{why}: the header names the screen");
    for library in ["Lens", "Review", "Runs", "Up", "Down", "BoardFold", "Library", "MapView(Timeline)"] {
        assert!(app.scene.button_spot(library).is_none(), "{why}: {library} is a library control");
    }
    assert!(app.scene.layout.groups.is_empty(), "{why}: no map cell under it");
}

// ---- 1. one click shows the run's answer ----

fn click_opens_the_answer(page: bool) {
    let Some((mut app, _dir, gpu)) = log_app(if page { "screen-click-page" } else { "screen-click-map" }) else { return };
    if page {
        let runs = app.scene.board.runs.clone();
        app.scene.toggle_run_log();
        named(&mut app, NamedKey::Enter);
        assert!(app.scene.page_view(), "page mode is open");
        app.scene.toggle_run_log();
        app.scene.board.runs = runs;
    }
    app.scene.frame(&gpu, now());
    let r37 = app.scene.run_log_row("r37").expect("drawn");
    click(&mut app, r37.mid());
    app.scene.frame(&gpu, now());
    assert_eq!(open_run(&app).as_deref(), Some("r37"));
    on_the_screen(&app, "one click");
    assert!(app.scene.drew("What does this rest on?"), "the run's title");
    // (Prose is drawn as a picture: its link says where it is.)
    let reader = app.scene.layout.notes;
    assert!(app.scene.link_spots("evidence").iter().any(|l| reader.contains(l.x, l.y)), "the real answer");
    assert_eq!(app.scene.debrief.as_ref().unwrap().at, 0, "first entry is the answer");
    assert_eq!(app.scene.page_view(), page, "the view is kept");
}

#[test]
fn one_click_shows_the_debrief_and_its_answer_in_map() {
    click_opens_the_answer(false);
}

#[test]
fn one_click_shows_the_debrief_and_its_answer_in_page() {
    click_opens_the_answer(true);
}

// ---- 2. the keyboard opens the same screen, and resumes ----

#[test]
fn the_keyboard_opens_the_same_screen_at_the_stop_skipped() {
    in_each_view("screen-keys", |mut r| {
        r.app.scene.close_debrief();
        let mut run = card("2", State::Done, Some("It rests on [[Evidence]]."));
        run.added = vec!["far".into(), "evidence".into()];
        r.app.scene.board.agents.cards = vec![run];
        let toggle = |r: &mut Review| {
            key_with(&mut r.app, Key::Character("A".into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
            r.frame();
        };
        toggle(&mut r);
        on_the_screen(&r.app, r.view);
        assert_eq!(r.at(), 0, "{}: the answer first", r.view);
        // Past every stop without a decision, and out.
        for _ in 0..5 {
            named(&mut r.app, NamedKey::ArrowRight);
        }
        assert!(r.at() > 1, "{}", r.view);
        named(&mut r.app, NamedKey::Escape);
        r.frame();
        assert!(!r.app.scene.debrief_open() && r.app.scene.button_spot("DebriefClose").is_none(), "{}: Esc leaves", r.view);
        assert_eq!(r.app.scene.page_view(), r.view == "page", "{}: back in the same view", r.view);
        assert!(r.view == "page" || !r.app.scene.layout.groups.is_empty(), "the map is back");
        toggle(&mut r);
        on_the_screen(&r.app, r.view);
        assert_eq!(r.at(), 1, "{}: the first stop skipped", r.view);
        assert_eq!(marked(&r), [1], "{}", r.view);
    });
}

// ---- 3. nothing under it takes input ----

#[test]
fn the_librarys_keys_do_nothing_under_the_debrief() {
    in_each_view("screen-library-keys", |mut r| {
        for at in [0, 1] {
            r.stop(at);
            let (files, focus) = (r.files(), r.app.scene.focus.clone());
            let plain = ["l", "t", "b", "n", "=", "-", "/", "?", "a", "x", "o", "f", "1", "2", "0"];
            let with_ctrl = ["n", "/", "i", "x"];
            let presses = plain.map(|c| (c, ModifiersState::empty())).into_iter().chain(with_ctrl.map(|c| (c, ModifiersState::CONTROL)));
            for (c, mods) in presses {
                key_with(&mut r.app, Key::Character(c.into()), mods.is_empty().then_some(c), mods);
                r.frame();
                let scene = &r.app.scene;
                assert!(scene.debrief_open() && !scene.cover_open() && scene.find.is_none() && scene.edit.is_none(), "{} stop {at}: {mods:?} {c}", r.view);
                assert_eq!((scene.focus.as_str(), scene.page_view()), (focus.as_str(), r.view == "page"), "{} stop {at}: {mods:?} {c}", r.view);
            }
            for key in [NamedKey::Delete, NamedKey::Delete, NamedKey::Enter, NamedKey::Tab, NamedKey::Home, NamedKey::ContextMenu] {
                named(&mut r.app, key);
                r.frame();
                assert_eq!(r.app.scene.focus, focus, "{} stop {at}: {key:?}", r.view);
                assert!(r.app.scene.debrief_open() && !r.app.scene.modal_is_open(crate::scene::Modal::Menu), "{} stop {at}: {key:?}", r.view);
            }
            assert_eq!((r.files(), r.app.scene.undo_count()), (files, 0), "{} stop {at}: nothing written", r.view);
        }
    });
}

#[test]
fn the_librarys_controls_take_no_click_under_the_debrief() {
    in_each_view("screen-library-mouse", |mut r| {
        for (w, h) in SIZES {
            r.app.scene.close_debrief();
            r.app.scene.resize(w, h, 1.0);
            r.app.scene.go("claim", now(), true);
            r.frame();
            let scene = &r.app.scene;
            let mut spots: Vec<(f32, f32)> = scene.layout.groups.iter().flat_map(|g| g.cells.iter().map(|(_, c)| c.mid())).collect();
            spots.extend(scene.page_link_rows().into_iter().map(|(_, c)| c.mid()));
            spots.extend([scene.layout.hub.mid(), scene.layout.board.mid(), scene.layout.notes.mid()]);
            let t = now();
            assert!(r.app.scene.open_debrief_with(card("1", State::Done, Some("x")), by_hand(), t));
            r.app.scene.debrief_at(1, t);
            for spot in spots {
                r.frame();
                let scene = &r.app.scene;
                // Where the debrief has something of its own, that answers.
                if scene.pointing(spot.0, spot.1) && scene.button_spot("DebriefClose").is_some() || spot.1 >= scene.layout.panel.y {
                    continue;
                }
                let at = r.at();
                click(&mut r.app, spot);
                r.app.scene.right_click(spot.0, spot.1, now());
                r.app.scene.depth_wheel(spot.0, spot.1, 3.0, now());
                let scene = &r.app.scene;
                assert_eq!((scene.focus.as_str(), r.at()), ("far", at), "{} {w}x{h} at {spot:?}", r.view);
                assert!(!scene.modal_is_open(crate::scene::Modal::Menu) && scene.debrief_open(), "{} {w}x{h}", r.view);
            }
        }
    });
}

// ---- 4. the run's map ----

/// Far away is under Evidence, and nothing links the third page.
fn branched(dir: &std::path::Path) {
    std::fs::write(dir.join("pages/far.md"), "---\ntitle: Far away\nkind: claim\nfrom: agent\nparents:\n  - evidence\n---\nFar's own words.\n").unwrap();
    std::fs::write(dir.join("pages/alone.md"), "---\ntitle: On its own\nkind: claim\nfrom: agent\n---\nNothing links it.\n").unwrap();
}

/// Stops: Far away, Evidence, On its own, a fix, one left open.
fn branched_run(r: &mut Review) {
    let mut run = by_hand();
    let mut alone = run.stops[0].clone();
    (alone.id, alone.title) = ("alone".into(), "On its own".into());
    run.stops.push(alone);
    r.app.scene.close_debrief();
    assert!(r.app.scene.open_debrief_with(card("2", State::Done, Some("x")), run, now()));
    r.frame();
}

#[test]
fn the_map_shows_the_runs_branches_and_each_is_a_stop() {
    let Some(mut r) = review_with("screen-map", false, branched) else { return };
    branched_run(&mut r);
    assert!(r.app.scene.drew("RUN MAP"));
    assert!(!r.app.scene.drew("REVIEW ORDER"));
    assert_eq!(marked(&r), [0], "the answer is where it starts");
    // Far away (1) hangs under Evidence (2), which hangs under The claim.
    let (far, evidence, alone) = (row(&r.app, 1).unwrap(), row(&r.app, 2).unwrap(), row(&r.app, 3).unwrap());
    assert!(far.y >= evidence.bottom() && far.x > evidence.x, "a child is under its parent, set in");
    let claim = r.app.scene.button_spot("DebriefPage(\"claim\")").expect("the page outside the run it hangs from");
    assert!(claim.bottom() <= evidence.y && claim.x < evidence.x);
    assert!(r.app.scene.drew("NOT IN THIS RUN"), "which says it isn't a stop");
    // No branch is made up for a page nothing links, nor for a hand task.
    assert!(r.app.scene.drew("NOT LINKED TO ANOTHER STOP"));
    assert_eq!(alone.x, row(&r.app, 4).unwrap().x, "on its own, at the edge, as the fix is");
    for at in [3, 2, 1, 4, 5, 0] {
        let b = row(&r.app, at).unwrap_or_else(|| panic!("stop {at} is on the map"));
        click(&mut r.app, b.mid());
        r.frame();
        assert_eq!((r.at(), marked(&r)), (at, vec![at]), "a click goes to it and marks it");
    }
}

// ---- 5. the review order ----

#[test]
fn the_page_lists_the_stops_in_order_and_each_can_be_chosen() {
    let Some(mut r) = review_with("screen-page", true, branched) else { return };
    branched_run(&mut r);
    assert!(r.app.scene.drew("REVIEW ORDER"));
    assert!(!r.app.scene.drew("RUN MAP"));
    let rows: Vec<Rect> = (0..6).map(|at| row(&r.app, at).unwrap_or_else(|| panic!("stop {at} is listed"))).collect();
    for (at, pair) in rows.windows(2).enumerate() {
        assert!(pair[1].y >= pair[0].bottom() && pair[1].x == pair[0].x, "stop {} follows {at}", at + 1);
    }
    for (at, want) in [(1, "1"), (2, "2"), (3, "3"), (4, "4"), (5, "5")] {
        assert!(r.app.scene.drew_in(rows[at]).iter().any(|w| w == want), "stop {at} is numbered");
    }
    assert!(r.app.scene.drew_in(rows[2]).iter().any(|w| w.contains("WAITING")), "{:?}", r.app.scene.drew_in(rows[2]));
    assert!(r.app.scene.drew_in(rows[4]).iter().any(|w| w.contains("BY HAND")), "a fix is no decision");
    for at in [2, 5, 1, 4, 3, 0] {
        let b = row(&r.app, at).expect("listed");
        click(&mut r.app, b.mid());
        r.frame();
        assert_eq!((r.at(), marked(&r)), (at, vec![at]));
    }
    // A decision shows on its row, and the count follows.
    r.stop(2);
    assert!(r.app.scene.drew("0 decided · 3 waiting"));
    r.key("d");
    r.frame();
    let words = r.app.scene.drew_in(row(&r.app, 2).unwrap());
    assert!(words.iter().any(|w| w.contains("DOUBTED")), "{words:?}");
    assert!(r.app.scene.drew("1 decided · 2 waiting"));
}

// ---- in both: the view, the summary, long runs, narrow windows ----

#[test]
fn the_header_switches_the_view_and_the_summary_and_closes() {
    in_each_view("screen-header", |mut r| {
        r.stop(2);
        let page = r.view == "page";
        for (by_key, want) in [(false, !page), (true, page), (false, !page)] {
            if by_key {
                key_with(&mut r.app, Key::Character("v".into()), Some("v"), ModifiersState::empty());
            } else {
                let b = r.app.scene.button_spot(&format!("DebriefView({want})")).expect("the view's button");
                click(&mut r.app, b.mid());
            }
            r.frame();
            assert_eq!((r.app.scene.page_view(), r.at()), (want, 2), "{}: the stop is kept", r.view);
            assert!(r.app.scene.drew(if want { "REVIEW ORDER" } else { "RUN MAP" }));
        }
        for by_key in [false, true] {
            r.stop(2);
            if by_key {
                key_with(&mut r.app, Key::Character("s".into()), Some("s"), ModifiersState::empty());
            } else {
                let b = r.app.scene.button_spot("DebriefSummary").unwrap();
                click(&mut r.app, b.mid());
            }
            r.frame();
            assert_eq!((r.at(), marked(&r)), (0, vec![0]), "{}", r.view);
        }
        let b = r.app.scene.button_spot("DebriefClose").unwrap();
        click(&mut r.app, b.mid());
        r.frame();
        assert!(!r.app.scene.debrief_open(), "{}", r.view);
        assert_eq!(r.app.scene.page_view(), !page, "{}: the view chosen stays", r.view);
    });
}

#[test]
fn the_stop_being_read_stays_in_view_in_a_long_run() {
    in_each_view("screen-long", |mut r| {
        let mut run = by_hand();
        run.followups = (0..45).map(|n| crate::debrief::FollowUp::open(format!("Check archive {n}, and everything it says about where the story started"))).collect();
        r.app.scene.close_debrief();
        assert!(r.app.scene.open_debrief_with(card("2", State::Done, Some("x")), run, now()));
        for (w, h) in &SIZES[..4] {
            r.app.scene.resize(*w, *h, 1.0);
            for at in [48, 0, 20, 47] {
                r.stop(at);
                assert_eq!(marked(&r), [at], "{} {w}x{h}: its row is drawn", r.view);
                let b = row(&r.app, at).unwrap();
                assert!(b.h > 30.0 && b.bottom() <= r.app.scene.layout.panel.y, "{} {w}x{h}: and whole: {b:?}", r.view);
            }
        }
        // The wheel over the list moves it, not the text.
        r.stop(1);
        let b = row(&r.app, 1).unwrap().mid();
        r.app.scene.scroll_at(b.0, b.1, 5.0);
        r.frame();
        assert_eq!(r.app.scene.debrief_scrolled(), 0.0);
        assert!(row(&r.app, 1).is_none_or(|now| now.mid().1 < b.1), "{}: the list moved", r.view);
    });
}

#[test]
fn a_narrow_window_opens_the_list_on_demand() {
    in_each_view("screen-narrow", |mut r| {
        r.app.scene.resize(560.0, 480.0, 1.0);
        r.stop(1);
        on_the_screen(&r.app, r.view);
        assert!(row(&r.app, 2).is_none(), "{}: the reader has the room", r.view);
        let name = if r.view == "page" { "REVIEW ORDER" } else { "RUN MAP" };
        assert!(r.app.scene.drew(name), "{}: its button is named", r.view);
        for open_by_key in [false, true] {
            for back in ["esc", "button", "l", "pick", "enter"] {
                r.stop(1);
                if open_by_key {
                    r.key("l");
                } else {
                    let b = r.app.scene.button_spot("DebriefList").expect("the button");
                    click(&mut r.app, b.mid());
                }
                r.frame();
                assert_eq!(marked(&r), [1], "{}: the list, where it was", r.view);
                assert!(r.app.scene.drew("BACK TO STOP"), "{}: a visible way back", r.view);
                // The claim is covered, so nothing is decided.
                let files = r.files();
                for key in ["k", "d", "q", "K"] {
                    r.key(key);
                    assert_eq!(r.files(), files, "{}: {key} under the list", r.view);
                }
                assert_eq!(r.app.scene.decisions_on(), (false, false, false), "{}", r.view);
                match back {
                    "esc" => named(&mut r.app, NamedKey::Escape),
                    "l" => r.key("l"),
                    "pick" => {
                        // (The map has the pages outside the run too, so
                        // Evidence may be under the fold: the wheel gets there.)
                        for _ in 0..20 {
                            if row(&r.app, 2).is_some_and(|b| b.h > 40.0) {
                                break;
                            }
                            assert!(r.app.scene.drew("MORE BELOW"), "{}: the list says there's more", r.view);
                            let over = r.app.scene.debrief_rows_area().mid();
                            // (A little a turn, so it isn't scrolled past.)
                            r.app.scene.scroll_at(over.0, over.1, 1.0);
                            r.frame();
                        }
                        let b = row(&r.app, 2).expect("listed");
                        click(&mut r.app, b.mid());
                    }
                    "enter" => {
                        // (Down the list as it's drawn: the map's order is its own.)
                        while r.app.scene.debrief_chosen() != Some(2) {
                            let was = r.app.scene.debrief_chosen();
                            named(&mut r.app, NamedKey::ArrowDown);
                            assert_ne!(r.app.scene.debrief_chosen(), was, "{}: Evidence is in the list", r.view);
                        }
                        assert_eq!(r.at(), 1, "{}: choosing isn't going", r.view);
                        named(&mut r.app, NamedKey::Enter);
                    }
                    _ => {
                        let b = r.app.scene.button_spot("DebriefList").expect("the way back");
                        click(&mut r.app, b.mid());
                    }
                }
                r.frame();
                assert!(r.app.scene.debrief_open(), "{}: {back} keeps the debrief", r.view);
                assert_eq!(r.at(), if ["pick", "enter"].contains(&back) { 2 } else { 1 }, "{}: {back}", r.view);
                assert!(row(&r.app, 2).is_none() && r.app.scene.decisions_on().0, "{}: {back}: the reader is back", r.view);
            }
        }
    });
}

// ---- what it says ----

/// Every piece of text drawn, the bottom panel's too.
fn all_words(app: &App) -> Vec<String> {
    let (w, h) = app.scene.layout.size;
    app.scene.drew_in(Rect::new(0.0, 0.0, w, h))
}

/// A title's emphasis, code marks and links are its words alone: on the
/// left, in the header, over the reader, in the links line and a preview.
/// A star that is no mark stays.
#[test]
fn titles_show_no_raw_markdown() {
    let titled = |dir: &std::path::Path| {
        for (id, title) in [("far", "Allegro's *The Sacred Mushroom and the Cross*"), ("evidence", "The **A*** search in `plex`, by [[Evidence]]"), ("claim", "_Faith_ and snake_case_names")] {
            let path = dir.join(format!("pages/{id}.md"));
            let text = std::fs::read_to_string(&path).unwrap();
            let old = text.lines().nth(1).unwrap();
            std::fs::write(path, text.replace(old, &format!("title: {title}"))).unwrap();
        }
        std::fs::write(dir.join("pages/topic.md"), "---\ntitle: On *Golden Boughs*\nparents:\n  - library\n---\nA topic.\n").unwrap();
    };
    for page in [false, true] {
        let Some(mut r) = review_with("screen-titles", page, titled) else { return };
        r.app.scene.close_debrief();
        let mut run = by_hand();
        run.stops[0].title = "Allegro's *The Sacred Mushroom and the Cross*".into();
        run.stops[1].title = "The **A*** search in `plex`, by [[Evidence]]".into();
        run.fixes[0].title = "_Faith_ and snake_case_names".into();
        run.followups[0] = crate::debrief::FollowUp::open("Find the first *Golden Bough* on file.");
        run.followups[0].about = Some(crate::debrief::About { id: "topic".into(), title: "On *Golden Boughs*".into() });
        run.links.centre = "topic".into();
        run.links.made = [("far".to_string(), "topic".to_string())].into_iter().collect();
        run.links.copied = true;
        let mut asked = card("2", State::Done, Some("x"));
        asked.request = "Read *The Golden Bough*".into();
        assert!(r.app.scene.open_debrief_with(asked, run, now()));
        for at in 0..5 {
            r.stop(at);
            let raw: Vec<String> = all_words(&r.app).into_iter().filter(|w| w.replace("A* search", "").contains(['*', '`']) || w.contains("[[") || w.contains("_Faith_")).collect();
            assert!(raw.is_empty(), "{} stop {at}: {raw:?}", r.view);
            for words in ["Read The Golden Bough", "Allegro's The Sacred Mushroom and the Cross", "The A* search in plex, by Evidence", "Fix: Faith and snake_case_names", "Find the first Golden Bough on file."] {
                assert!(r.app.scene.drew(words), "{} stop {at}: {words}", r.view);
            }
        }
        r.stop(1);
        // (Its links are Markdown: the title's marks are set, not shown.)
        let links = r.app.scene.debrief_plain_words();
        assert!(links.contains("Under On Golden Boughs"), "{}: its links: {links}", r.view);
        assert!(!links.contains("*Golden Boughs*"), "{}: {links}", r.view);
        r.app.scene.go("topic", now(), true);
        r.frame();
        assert!(r.app.scene.drew("PREVIEW · ON GOLDEN BOUGHS"), "{}", r.view);
        r.key("k");
        r.frame();
        assert!(r.app.scene.drew("this is a preview"), "{}: {}", r.view, r.said());
        assert!(!all_words(&r.app).iter().any(|w| w.replace("A* search", "").contains('*')), "{}: {:?}", r.view, all_words(&r.app));
    }
}

#[test]
fn reread_gone_stop_uses_plain_recorded_title() {
    in_each_view("gone-title", |mut r| {
        r.app.scene.debrief.as_mut().unwrap().debrief.stops[0].title = "Allegro's *The Sacred Mushroom and the Cross*".into();
        std::fs::remove_file(r.dir.join("pages/far.md")).unwrap();
        r.app.scene.reload();
        r.stop(1);
        assert!(r.app.scene.drew("The Sacred Mushroom and the Cross\" is gone"));
        assert!(!all_words(&r.app).iter().any(|s| s.contains("*The Sacred")));
    });
}

#[test]
fn reread_link_news_uses_plain_titles_before_and_after_acknowledgement() {
    in_each_view("link-title", |mut r| {
        r.stop(2);
        let claim = r.text("claim").replace("The claim", "A *revised* claim").replace("agent: documented", "agent: disputed");
        std::fs::write(r.dir.join("pages/claim.md"), claim).unwrap();
        r.app.scene.reload();
        for press in [false, true] {
            if press {
                r.key("k");
            }
            r.frame();
            let lines = r.app.scene.drew_in(r.app.scene.layout.notes);
            assert!(lines.iter().any(|s| s.contains("DISPUTED") && s.contains("A revised claim")), "{} {lines:?}", r.view);
            assert!(!lines.iter().any(|s| s.contains("*revised*")));
        }
    });
}

#[test]
fn reread_fix_uses_the_live_title_until_the_page_is_gone() {
    in_each_view("fix-title", |mut r| {
        r.stop(3);
        let path = r.dir.join("pages/claim.md");
        std::fs::write(&path, r.text("claim").replace("The claim", "A *new* claim")).unwrap();
        for expected in ["A new claim", "The claim"] {
            r.app.scene.reload();
            r.frame();
            let row = row(&r.app, 3).unwrap();
            for area in [row, r.app.scene.layout.notes] {
                let lines = r.app.scene.drew_in(area);
                assert!(lines.contains(&format!("Fix: {expected}")), "{} {lines:?}", r.view);
            }
            assert!(r.app.scene.debrief_plain_words().contains(expected));
            if path.exists() {
                std::fs::remove_file(&path).unwrap();
            }
        }
    });
}

#[test]
fn reread_chat_notes_follow_the_current_page_and_fix_titles() {
    in_each_view("chat-titles", |mut r| {
        for (id, old, new) in [("far", "Far away", "A *new* page"), ("claim", "The claim", "A *new* fix")] {
            std::fs::write(r.dir.join(format!("pages/{id}.md")), r.text(id).replace(old, new)).unwrap();
        }
        r.app.scene.reload();
        r.stop(1);
        r.key("r");
        assert!(r.app.scene.last_debrief_note().contains("Strong · A new page"));
        r.stop(3);
        assert_eq!(r.app.scene.last_debrief_note(), "Now at stop 3: Fix · A new fix");
        r.stop(1);
        assert_eq!(r.app.scene.last_debrief_note(), "Now at stop 1: Strong · A new page");
    });
}

/// The bottom panel says the debrief's own status in both views: never
/// page mode's, whose Esc isn't what Esc does here.
#[test]
fn the_panel_says_the_debriefs_status_in_both_views() {
    in_each_view("screen-panel", |mut r| {
        assert!(!r.app.scene.drew("Page mode"), "{}: on opening: {}", r.view, r.said());
        for at in [0, 1, 2, 3, 4, 1] {
            r.stop(at);
            assert!(!r.app.scene.drew("Page mode"), "{} stop {at}: {}", r.view, r.said());
            if matches!(at, 1 | 2) {
                assert!(r.said().starts_with(&format!("Debrief · stop {at} of 4")), "{} stop {at}: {}", r.view, r.said());
                assert!(r.app.scene.drew(&format!("Debrief · stop {at} of 4")), "{} stop {at}: drawn", r.view);
            }
        }
        // Switching the view keeps it too.
        r.key("v");
        r.frame();
        assert!(!r.app.scene.drew("Page mode") && r.said().starts_with("Debrief · stop 1 of 4"), "{}: {}", r.view, r.said());
    });
}

/// What page mode said as it opened is never left in the panel, by any way
/// a person has into the debrief's Page view: page mode opened just before
/// it, V there and back (on opening, at a stop, in a preview), Enter, and
/// closing and opening it again.
#[test]
fn no_way_into_page_leaves_page_modes_message() {
    in_each_view("screen-panel-ways", |mut r| {
        let quiet = |r: &mut Review, way: &str| {
            r.frame();
            assert!(r.app.scene.debrief_screen_on(), "{} {way}: the debrief is up", r.view);
            assert!(!r.said().contains("Page mode") && !r.app.scene.drew("Page mode"), "{} {way}: {}", r.view, r.said());
        };
        quiet(&mut r, "just opened");
        for way in ["V at the answer", "V back", "V again", "V back again"] {
            r.key("v");
            quiet(&mut r, way);
        }
        for at in 0..5 {
            r.stop(at);
            named(&mut r.app, NamedKey::Enter);
            quiet(&mut r, &format!("Enter at stop {at}"));
            let said = r.said();
            for _ in 0..2 {
                r.key("v");
                quiet(&mut r, &format!("V at stop {at}"));
                assert_eq!(r.said(), said, "{} stop {at}: the status stays across the views", r.view);
            }
        }
        r.stop(2);
        r.click_page("topic");
        for _ in 0..2 {
            r.key("v");
            quiet(&mut r, "V in a preview");
        }
        // Closed, page mode opened afresh (its message is new), and back.
        let mut run = card("2", State::Done, Some("It rests on [[Evidence]]."));
        run.added = vec!["far".into(), "evidence".into()];
        r.app.scene.board.agents.cards = vec![run];
        r.app.scene.close_debrief();
        if r.app.scene.page_view() {
            r.app.scene.close_page_mode();
        }
        named(&mut r.app, NamedKey::Enter);
        assert_eq!(r.said(), "Page mode · Esc closes", "{}: page mode's own, outside a debrief", r.view);
        key_with(&mut r.app, Key::Character("A".into()), None, ModifiersState::CONTROL | ModifiersState::SHIFT);
        quiet(&mut r, "opened again from page mode");
        assert!(r.app.scene.page_view(), "{}: in Page", r.view);
    });
}

/// The shot harness (`--debrief STOP --page-mode none`) shows the Page view
/// as V does: the debrief's status, not page mode's message.
#[cfg(feature = "shot-harness")]
#[test]
fn a_shot_of_page_says_the_debriefs_status() {
    in_each_view("screen-panel-shot", |mut r| {
        r.stop(1);
        r.app.scene.shot_page_mode(&r.gpu, "none", now()).unwrap();
        r.frame();
        assert!(r.app.scene.page_view(), "{}", r.view);
        assert!(r.said().starts_with("Debrief · stop 1 of 4"), "{}: {}", r.view, r.said());
    });
}

/// Which stop this is, once: in the reader, over its title.
#[test]
fn the_stop_number_shows_once() {
    in_each_view("screen-number", |mut r| {
        for (w, h) in SIZES {
            r.app.scene.resize(w, h, 1.0);
            for at in 0..5 {
                r.stop(at);
                let number = if at == 0 { "4 STOPS".to_string() } else { format!("{at} OF 4") };
                let said: Vec<String> = all_words(&r.app).into_iter().filter(|w| w.contains(&number)).collect();
                assert_eq!(said.len(), 1, "{} {w}x{h} stop {at}: {said:?}", r.view);
                let reader = r.app.scene.layout.notes;
                assert!(r.app.scene.drew_in(reader).iter().any(|w| w.contains(&number)), "{} {w}x{h} stop {at}: in the reader", r.view);
            }
        }
    });
}

/// At every size the reader, its side and the header are inside the window
/// and off each other.
#[test]
fn the_screens_parts_fit_every_window() {
    in_each_view("screen-fit", |mut r| {
        for (w, h) in SIZES {
            r.app.scene.resize(w, h, 1.0);
            for at in 0..5 {
                r.stop(at);
                let scene = &r.app.scene;
                let reader = scene.layout.notes;
                assert!(reader.w >= 300.0 && reader.h >= 120.0, "{} {w}x{h}: {reader:?}", r.view);
                assert!(reader.x >= 0.0 && reader.right() <= w && reader.bottom() <= scene.layout.panel.y, "{} {w}x{h}: {reader:?}", r.view);
                let close = scene.button_spot("DebriefClose").expect("the header");
                assert!(close.right() <= w && close.bottom() <= reader.y, "{} {w}x{h}: {close:?}", r.view);
                if let Some(b) = row(&r.app, at) {
                    assert!(b.right() <= reader.x, "{} {w}x{h}: the list is beside the text", r.view);
                }
            }
        }
    });
}
