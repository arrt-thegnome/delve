use super::*;
use winit::keyboard::SmolStr;

// Two lines leaving one mark on neighbouring lanes (7 px apart), both
// PULLED: their rings (11 px across) mustn't touch. A lone mark stays
// at its line's start; a run too short to move along keeps it there.
#[test]
fn neighbouring_start_marks_keep_apart() {
    let step = delve::lineage::Step { known: None, via: Vec::new(), push: Some(delve::graph::Push::Pulled), label: delve::graph::Label::Documented, by_agent: false };
    let wire = |x: f32, down: f32| Wire { from: "a".into(), to: "b".into(), points: vec![[x, 100.0], [x, 100.0 + down]], style: super::super::lineage::wire_style(&step), start_shown: true, step: step.clone(), lit: None };
    let wires = [wire(10.0, 200.0), wire(10.0 + LANE, 200.0), wire(300.0, 200.0), wire(300.0 + LANE, 20.0)];
    let marks = start_marks(&wires);
    let centre = |i: usize| [marks[i].1[0] + marks[i].2[0] * 9.0, marks[i].1[1] + marks[i].2[1] * 9.0];
    let gap = |i: usize, j: usize| (centre(i)[0] - centre(j)[0]).hypot(centre(i)[1] - centre(j)[1]);
    assert!(gap(0, 1) >= START_CLEAR, "neighbouring rings {} px apart", gap(0, 1));
    assert_eq!(marks[0].1, [10.0, 100.0], "the first mark stays at its start");
    assert_eq!(marks[3].1, [300.0 + LANE, 100.0], "a short run keeps its mark at its start");
}

fn at(name: &str, w: f32, h: f32, at: &str) -> (Scene, delve::testdir::TestDir) {
    let dir = delve::testdir::TestDir::unmade(&format!("timeline-view-{name}"));
    delve::timeline::write_fixture(&dir).unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.dry = Some(Default::default());
    scene.resize(w, h, 1.0);
    scene.go(at, Instant::now(), true);
    (scene, dir)
}

fn named(k: NamedKey) -> Key {
    Key::Named(k)
}

fn ch(c: &str) -> Key {
    Key::Character(SmolStr::new(c))
}

fn selected(scene: &Scene) -> Option<String> {
    scene.timeline_view().unwrap().selected.clone()
}

/// Test 6: T opens the centre's timeline; T or Backspace goes back to
/// the same centre; Esc first selects the question, then goes back. A
/// centre with no children opens its parent's, the centre selected.
#[test]
fn t_swaps_and_back_keeps_the_centre() {
    let now = Instant::now();
    let (mut scene, _dir) = at("keys", 1440.0, 900.0, "q");
    scene.toggle_timeline(now);
    assert!(scene.timeline_open());
    assert_eq!(scene.timeline_view().unwrap().data.question, "q");
    assert_eq!(selected(&scene), None);
    assert!(scene.timeline_key(&ch("t"), false, false, false, now));
    assert!(!scene.timeline_open());
    assert_eq!(scene.focus, "q");
    scene.toggle_timeline(now);
    assert!(scene.timeline_key(&named(NamedKey::Backspace), false, false, false, now));
    assert!(!scene.timeline_open(), "Backspace goes back");
    assert_eq!(scene.focus, "q");
    // Esc: a row selected → the question; then back.
    scene.toggle_timeline(now);
    scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
    assert!(selected(&scene).is_some());
    scene.timeline_key(&named(NamedKey::Escape), false, false, false, now);
    assert!(scene.timeline_open(), "Esc first selects the question");
    assert_eq!(selected(&scene), None);
    scene.timeline_key(&named(NamedKey::Escape), false, false, false, now);
    assert!(!scene.timeline_open(), "Esc on the question goes back");
    assert_eq!(scene.focus, "q");
    // No children: the parent's timeline, the centre selected.
    let (mut scene, _dir) = at("leaf", 1440.0, 900.0, "bartlett");
    scene.toggle_timeline(now);
    assert!(scene.timeline_open());
    assert_eq!(scene.timeline_view().unwrap().data.question, "q");
    assert_eq!(selected(&scene).as_deref(), Some("bartlett"));
    assert!(scene.said_text().is_some_and(|t| t.contains("Timeline")), "Just changed says what T did: {:?}", scene.said_text());
    // Just changed names whose timeline it is (review, Dec 2 2026).
    assert!(scene.said_text().is_some_and(|t| t.contains("Does the mind run on stories?")), "names the question: {:?}", scene.said_text());
    scene.timeline_key(&ch("T"), false, false, false, now);
    assert_eq!(scene.focus, "bartlett", "back on the same centre");
}

/// Test 7: Enter or a click on a row makes that page the centre and
/// goes back to the map.
#[test]
fn enter_or_a_click_centres() {
    let now = Instant::now();
    let (mut scene, _dir) = at("enter", 1440.0, 900.0, "q");
    scene.toggle_timeline(now);
    scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
    scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
    assert_eq!(selected(&scene).as_deref(), Some("bartlett"));
    scene.timeline_key(&named(NamedKey::Enter), false, false, false, now);
    assert!(!scene.timeline_open());
    assert_eq!(scene.focus, "bartlett");
    // A click on a row's title.
    scene.go("q", now, true);
    scene.toggle_timeline(now);
    let rows = scene.timeline_rows();
    let (_, r) = rows.iter().find(|(id, _)| id == "prime").expect("prime's row is laid out").clone();
    let s = scene.scale;
    scene.click((r.x + 20.0) * s, (r.y + r.h / 2.0) * s, now);
    assert!(!scene.timeline_open());
    assert_eq!(scene.focus, "prime");
}

/// Space (a character since winit 0.31) moves a page of rows, as Page Down.
#[test]
fn space_moves_a_page_of_rows_as_page_down() {
    let now = Instant::now();
    let (mut scene, _dir) = at("space", 1440.0, 900.0, "q");
    scene.toggle_timeline(now);
    let rows = scene.timeline_view().unwrap().data.rows.len();
    scene.timeline_key(&named(NamedKey::PageDown), false, false, false, now);
    let paged = selected(&scene);
    assert!(paged.is_some(), "Page Down chose a row");
    for _ in 0..rows {
        scene.timeline_key(&named(NamedKey::ArrowLeft), false, false, false, now);
    }
    assert_eq!(selected(&scene), None, "back on the question");
    scene.timeline_key(&ch(" "), false, false, false, now);
    assert_eq!(selected(&scene), paged, "Space moves as Page Down");
}

/// Test 8: ← → and ↑ ↓ walk the rows in drawn order; ← from the first
/// row selects the question; − and = are dimmed and say why; L too.
#[test]
fn arrows_walk_the_rows_and_levels_are_dimmed() {
    let now = Instant::now();
    let (mut scene, _dir) = at("walk", 1440.0, 900.0, "q");
    scene.toggle_timeline(now);
    let order: Vec<String> = scene.timeline_view().unwrap().data.rows.iter().map(|r| r.id.clone()).collect();
    let mut walked = Vec::new();
    for _ in 0..order.len() {
        scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
        walked.push(selected(&scene).unwrap());
    }
    assert_eq!(walked, order);
    scene.timeline_key(&named(NamedKey::ArrowUp), false, false, false, now);
    assert_eq!(selected(&scene).as_deref(), Some(order[order.len() - 2].as_str()));
    scene.timeline_key(&named(NamedKey::ArrowDown), false, false, false, now);
    assert_eq!(selected(&scene).as_deref(), Some(order[order.len() - 1].as_str()));
    for _ in 0..order.len() {
        scene.timeline_key(&named(NamedKey::ArrowLeft), false, false, false, now);
    }
    assert_eq!(selected(&scene), None, "← from the first row: the question");
    for key in ["-", "="] {
        assert!(scene.timeline_key(&ch(key), false, false, false, now));
        assert!(scene.timeline_open());
        assert_eq!(scene.focus, "q");
        assert_eq!(scene.said_text(), Some(data::NO_LEVELS), "{key}");
    }
    scene.timeline_key(&ch("l"), false, false, false, now);
    assert!(scene.timeline_open());
    assert_eq!(scene.said_text(), Some(data::NO_LINKS_HERE), "no influence link on q's timeline");
    // The caps: map T, − and = and L dimmed with their whys.
    let groups = scene.bar_groups();
    let caps: Vec<_> = groups.iter().flat_map(|g| g.buttons()).collect();
    let cap = |k: &str| caps.iter().find(|b| b.keys.first().map(String::as_str) == Some(k)).unwrap_or_else(|| panic!("no {k} cap: {caps:?}"));
    assert_eq!(cap("T").word, "map");
    assert!(!cap("T").dim);
    for (k, why) in [("-", data::NO_LEVELS), ("=", data::NO_LEVELS), ("L", data::NO_LINKS_HERE)] {
        assert!(cap(k).dim, "{k}");
        assert_eq!(cap(k).why.as_deref(), Some(why));
    }
    assert!(scene.refused_cap(&ch("-"), false, false, false).is_some());
    // Back on the map: the VIEW bank's T cap opens the timeline (6.7).
    scene.timeline_key(&ch("t"), false, false, false, now);
    let groups = scene.bar_groups();
    let t = groups.iter().flat_map(|g| g.buttons()).find(|b| b.keys.first().map(String::as_str) == Some("T")).expect("a T cap on the map");
    assert_eq!(t.word, "timeline");
}

// ---- the swap (step 6.7b) ----

/// Motion on, as the user's window has it, with nothing else moving (no
/// idle pulse), on `at`.
fn live(name: &str, at_page: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = at(name, 1440.0, 900.0, at_page);
    scene.motion = true;
    scene.ambient = true;
    scene.settings.idle_pulse = false;
    (scene, dir)
}

fn ms(n: u64) -> std::time::Duration {
    std::time::Duration::from_millis(n)
}

/// `x` lies from `a` to `b`, strictly inside where they differ.
fn between(x: f32, a: f32, b: f32) -> bool {
    if (a - b).abs() < 0.5 {
        (x - a).abs() < 0.5
    } else {
        x > a.min(b) && x < a.max(b)
    }
}

/// Each slide at half time sits between where it left and where it lands.
fn halfway(scene: &mut Scene, at: Instant) -> Vec<Slide> {
    let slides = scene.swap_slides(at);
    assert!(!slides.is_empty(), "pages slide at half time");
    for s in &slides {
        assert!(between(s.at.x, s.from.x, s.to.x) && between(s.at.y, s.from.y, s.to.y), "{}: {:?} between {:?} and {:?}", s.id, s.at, s.from, s.to);
        assert!(s.from != s.to, "{} moves", s.id);
    }
    slides
}

/// Swap test 1: T on the map with motion on starts the swap: for 240
/// ms each page on both views draws between its map cell and its row
/// (at half time, between the two); after it, the timeline as 6.6
/// draws it.
#[test]
fn t_slides_each_page_from_its_cell_to_its_row() {
    let t0 = Instant::now();
    let (mut scene, _dir) = live("swap-there", "q");
    let cells = scene.map_rects();
    assert!(cells.iter().any(|(id, _)| id == "q") && cells.len() > 3, "the map draws the question and its children: {cells:?}");
    scene.toggle_timeline(t0);
    assert!(scene.timeline_open(), "keys don't wait: the view is open at once");
    let titles = scene.timeline_titles();
    let slides = halfway(&mut scene, t0 + crate::motion::SWAP / 2);
    // Every page on both views slides, from its cell to its row.
    let both: Vec<&String> = titles.iter().map(|(id, _)| id).filter(|id| cells.iter().any(|(c, _)| c == *id)).collect();
    assert!(!both.is_empty());
    for id in both {
        let s = slides.iter().find(|s| &s.id == id).unwrap_or_else(|| panic!("{id} slides"));
        assert_eq!(Some(s.from), cells.iter().find(|(c, _)| c == id).map(|(_, r)| *r), "{id} leaves its cell");
        assert_eq!(Some(s.to), titles.iter().find(|(c, _)| c == id).map(|(_, r)| *r), "{id} lands on its row");
    }
    assert!(scene.cover_busy(t0 + crate::motion::SWAP / 2), "frames while it plays");
    // After 240 ms: nothing slides; the timeline as 6.6 draws it.
    assert!(scene.swap_slides(t0 + crate::motion::SWAP).is_empty());
    assert_eq!(scene.swap_fade_in(t0 + crate::motion::SWAP), None, "nothing fades either");
}

/// Swap test 2: T on the timeline plays it back (row to cell); Enter
/// on a row plays it toward that page's map, the page sliding to the
/// centre plate.
#[test]
fn t_and_enter_slide_back_to_the_map() {
    let t0 = Instant::now();
    let (mut scene, _dir) = live("swap-back", "q");
    scene.toggle_timeline(t0);
    let t1 = t0 + ms(1000);
    let titles = scene.timeline_titles();
    scene.timeline_key(&ch("t"), false, false, false, t1);
    assert!(!scene.timeline_open());
    let cells = scene.map_rects();
    let slides = halfway(&mut scene, t1 + crate::motion::SWAP / 2);
    for s in &slides {
        assert_eq!(Some(s.from), titles.iter().find(|(c, _)| *c == s.id).map(|(_, r)| *r), "{} leaves its row", s.id);
        assert_eq!(Some(s.to), cells.iter().find(|(c, _)| *c == s.id).map(|(_, r)| *r), "{} lands in its cell", s.id);
    }
    assert!(scene.swap_fade_in(t1 + crate::motion::SWAP / 2).is_some(), "the rest of the map fades in");
    assert!(scene.swap_slides(t1 + crate::motion::SWAP).is_empty());
    // Enter on a row: toward that page's map, the page to the centre plate.
    let t2 = t1 + ms(1000);
    scene.toggle_timeline(t2);
    let t3 = t2 + ms(1000);
    scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, t3);
    scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, t3);
    assert_eq!(selected(&scene).as_deref(), Some("bartlett"));
    let row = scene.timeline_titles().into_iter().find(|(id, _)| id == "bartlett").unwrap().1;
    scene.timeline_key(&named(NamedKey::Enter), false, false, false, t3);
    assert_eq!(scene.focus, "bartlett");
    let hub = scene.layout.hub;
    let slides = halfway(&mut scene, t3 + crate::motion::SWAP / 2);
    let s = slides.iter().find(|s| s.id == "bartlett").expect("the new centre slides");
    assert_eq!((s.from, s.to), (row, hub), "from its row to the centre plate");
    assert!(!scene.zooming(t3 + ms(10)), "the swap plays, not the map's zoom too");
}

/// Swap test 3: with motion off, T opens the timeline as a cut.
#[test]
fn with_motion_off_the_swap_is_a_cut() {
    let t0 = Instant::now();
    let (mut scene, _dir) = at("swap-cut", 1440.0, 900.0, "q");
    scene.toggle_timeline(t0);
    assert!(scene.timeline_open());
    assert!(scene.swap_slides(t0).is_empty(), "the first frame is the finished timeline");
    assert!(scene.swap_slides(t0 + ms(1)).is_empty());
    assert_eq!(scene.swap_fade_in(t0), None);
    assert!(!scene.cover_busy(t0));
    scene.timeline_key(&ch("t"), false, false, false, t0);
    assert!(scene.swap_slides(t0).is_empty() && scene.swap_fade_in(t0).is_none(), "and back");
    // Motion on but the window not live (ambient off): a cut too.
    scene.motion = true;
    scene.toggle_timeline(t0);
    assert!(scene.swap_slides(t0 + ms(100)).is_empty());
}

/// Swap test 4: keys don't wait. ↓ during the swap selects the next
/// row; T mid-swap swaps back, from where the pages are.
#[test]
fn keys_dont_wait_for_the_swap() {
    let t0 = Instant::now();
    let (mut scene, _dir) = live("swap-keys", "q");
    scene.toggle_timeline(t0);
    let first = scene.timeline_view().unwrap().data.rows[0].id.clone();
    scene.timeline_key(&named(NamedKey::ArrowDown), false, false, false, t0 + ms(60));
    assert_eq!(selected(&scene), Some(first), "↓ mid-swap selects the next row");
    let mid = t0 + ms(100);
    let there = scene.swap_slides(mid);
    assert!(!there.is_empty());
    scene.timeline_key(&ch("t"), false, false, false, mid);
    assert!(!scene.timeline_open(), "T mid-swap goes back");
    let back = scene.swap_slides(mid);
    for s in &there {
        let b = back.iter().find(|b| b.id == s.id).unwrap_or_else(|| panic!("{} slides back", s.id));
        assert_eq!(b.from, s.at, "{} starts back from where it was", s.id);
        assert_eq!(b.to, s.from, "{} goes back to its cell", s.id);
    }
    assert!(scene.swap_slides(mid + crate::motion::SWAP).is_empty());
}

/// Swap test 5: nothing loops: 240 ms after the last key, `cover_busy`
/// is false and no frame is asked for.
#[test]
fn nothing_loops_after_the_swap() {
    let t0 = Instant::now();
    let (mut scene, _dir) = live("swap-still", "q");
    assert_eq!(scene.next_frame(t0), None, "still before T");
    scene.toggle_timeline(t0);
    assert!(scene.cover_busy(t0 + ms(10)));
    assert!(scene.next_frame(t0 + ms(10)).is_some(), "frames while it plays");
    let end = t0 + crate::motion::SWAP;
    assert!(!scene.cover_busy(end));
    assert_eq!(scene.next_frame(end), None, "no frame after it");
    scene.timeline_key(&ch("t"), false, false, false, end);
    let end = end + crate::motion::SWAP;
    assert!(!scene.cover_busy(end));
    assert_eq!(scene.next_frame(end), None, "nor after the swap back");
}

/// The swap's half-time frame for a shot (`--timeline swap`): pinned,
/// drawn the same whatever the clock, asking no frames.
#[test]
fn a_shot_pins_the_swap_at_half_time() {
    let t0 = Instant::now();
    let (mut scene, _dir) = at("swap-shot", 1440.0, 900.0, "q");
    scene.shot_timeline("swap", t0).unwrap();
    assert!(scene.timeline_open());
    let a = scene.swap_slides(t0);
    assert!(!a.is_empty(), "motion off, the shot still pins it");
    assert_eq!(a.len(), scene.swap_slides(t0 + ms(5000)).len(), "pinned");
    assert!(!scene.cover_busy(t0));
    let (mut scene, _dir) = at("swap-shot-back", 1440.0, 900.0, "q");
    scene.shot_timeline("swap-back", t0).unwrap();
    assert!(!scene.timeline_open(), "swap-back: on the map, half way");
    assert!(!scene.swap_slides(t0).is_empty());
}

/// Test 9: T refuses, saying why, where the timeline would have no rows.
#[test]
fn t_refuses_where_there_are_no_rows() {
    let now = Instant::now();
    let (mut scene, _dir) = at("none", 1440.0, 900.0, "orphan");
    assert_eq!(scene.timeline_refusal(), Some(data::NO_ROWS));
    scene.toggle_timeline(now);
    assert!(!scene.timeline_open());
    assert_eq!(scene.said_text(), Some(data::NO_ROWS));
    scene.go("q", now, true);
    assert_eq!(scene.timeline_refusal(), None);
}

/// Test 10: rows past the room scroll, the selected row is always in
/// view, and the view says which rows show.
#[test]
fn rows_past_the_room_scroll_and_follow_the_selection() {
    let now = Instant::now();
    let (mut scene, _dir) = at("scroll", 1440.0, 700.0, "big");
    scene.toggle_timeline(now);
    let shown = scene.timeline_rows();
    assert!(!shown.is_empty() && shown.len() < 24, "{}", shown.len());
    let more = scene.timeline_more().expect("rows past the room");
    assert_eq!(more, format!("ROWS 1–{} OF 24 · ↓ FOR MORE", shown.len()));
    let r = scene.timeline_rect();
    for _ in 0..24 {
        scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
        let sel = selected(&scene).unwrap();
        let rows = scene.timeline_rows();
        let (_, at) = rows.iter().find(|(id, _)| *id == sel).unwrap_or_else(|| panic!("{sel} not in view"));
        assert!(at.y >= r.y && at.bottom() <= r.bottom(), "{sel} in the view");
    }
    assert_eq!(selected(&scene).as_deref(), Some("b24"));
    // Home and End: the first and the last row, as README says (review, Dec 2 2026).
    scene.timeline_key(&named(NamedKey::Home), false, false, false, now);
    assert_eq!(selected(&scene).as_deref(), Some("b01"), "Home: the first row");
    scene.timeline_key(&named(NamedKey::End), false, false, false, now);
    assert_eq!(selected(&scene).as_deref(), Some("b24"), "End: the last row");
    // The wheel scrolls back up, and the selection moves with the
    // rows, so it stays in view (review, Dec 2 2026).
    scene.timeline_scroll(-30.0);
    let rows = scene.timeline_rows();
    assert!(rows.iter().any(|(id, _)| id == "b01"));
    let sel = selected(&scene).unwrap();
    assert!(rows.iter().any(|(id, _)| *id == sel), "{sel} scrolled out of view");
    // A touchpad's small steps add up to a row; none jumps one alone.
    let first = scene.timeline_view().unwrap().first;
    for _ in 0..10 {
        scene.timeline_scroll(0.05);
    }
    scene.timeline_rows();
    assert_eq!(scene.timeline_view().unwrap().first, first, "half a row in small steps: no move");
    for _ in 0..10 {
        scene.timeline_scroll(0.05);
    }
    scene.timeline_rows();
    assert_eq!(scene.timeline_view().unwrap().first, first + 1, "a whole row: one row");
    // A click on What's running goes to its buttons, not the view.
    let board = scene.layout.board;
    let s = scene.scale;
    scene.click((board.x + 4.0) * s, (board.y + 4.0) * s, now);
    assert!(scene.timeline_open(), "a click on the board leaves the view open");
    assert!(!scene.timeline_rect().contains(board.x + 4.0, board.y + 4.0), "the board is outside the view");
    assert!(scene.timeline_board_click(board.x + 4.0, board.y + 4.0), "the board's click passes on");
    // A big window fits the whole question.
    let (mut wide, _dir) = at("scroll-wide", 2548.0, 1402.0, "q");
    wide.toggle_timeline(now);
    assert_eq!(wide.timeline_rows().len(), 9);
    assert_eq!(wide.timeline_more(), None);
}

/// What's running beside the view: a button that acts on the board
/// (fold, stop, keep, put back) leaves the view open; one that opens
/// something on the map (a card's debrief, the run log, the review
/// list) goes back to the map first, so it shows (review, Dec 2 2026).
#[test]
fn a_board_button_that_opens_something_goes_back_to_the_map_first() {
    let now = Instant::now();
    let (mut scene, dir) = at("board-buttons", 1440.0, 900.0, "q");
    scene.board.agents.cards.clear();
    scene.fake_card("ask-done").unwrap();
    let done = scene.board.agents.cards[0].id.clone();
    scene.toggle_timeline(now);
    scene.timeline_press(Button::BoardFold, now);
    assert!(scene.timeline_open(), "the fold stays beside the view");
    scene.timeline_press(Button::Keep(done.clone()), now);
    assert!(scene.timeline_open(), "keep all stays beside the view");
    scene.timeline_press(Button::Runs, now);
    assert!(!scene.timeline_open(), "the Done row: back on the map");
    assert!(scene.run_log_open(), "the run log shows on the map");
    scene.toggle_run_log();
    scene.toggle_timeline(now);
    scene.timeline_press(Button::Card(done.clone()), now);
    assert!(!scene.timeline_open(), "a finished run's card: back on the map");
    assert!(scene.debrief_open(), "its debrief shows on the map");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A view covering the map: no menu under the view, no ripple, a reload rebuilds
/// it and closes it when its question is gone.
#[test]
fn the_view_keeps_the_map_hidden_and_follows_the_library() {
    let now = Instant::now();
    let (mut scene, dir) = at("panes", 1440.0, 900.0, "q");
    scene.toggle_timeline(now);
    let r = scene.timeline_rect();
    let s = scene.scale;
    scene.right_click((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s, now);
    assert!(scene.menu.is_none(), "no menu for a page under the view");
    scene.motion = true;
    scene.ambient = true;
    scene.settings.ripple = crate::settings::Style::Ripple;
    assert!(!scene.ripple_on(now), "no ripple under the timeline");
    scene.motion = false;
    scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
    scene.reload();
    assert_eq!(scene.timeline_view().map(|v| v.data.rows.len()), Some(9));
    assert_eq!(selected(&scene).as_deref(), Some("cave"), "the selection kept");
    std::fs::remove_file(dir.join("pages/q.md")).unwrap();
    scene.reload();
    assert!(!scene.timeline_open(), "its question gone: back on the map");
}

fn end_then_down(scene: &mut Scene, now: Instant) {
    scene.timeline_key(&named(NamedKey::End), false, false, false, now);
    scene.timeline_key(&named(NamedKey::ArrowDown), false, false, false, now);
}

/// Meanwhile test 7: ↓ from the last row opens the strip on its first
/// top page; ↑ from there is the last row, closed; Esc the question,
/// closed; ← → walk the top pages; Enter or a click on one centres it;
/// a click on the closed strip opens it. Visits never reorder it.
#[test]
fn meanwhile_keys_and_clicks() {
    let now = Instant::now();
    let (mut scene, _dir) = at("mw-keys", 1440.0, 900.0, "q");
    scene.toggle_timeline(now);
    assert!(!scene.timeline_strip_open(), "it opens closed");
    let last = scene.timeline_view().unwrap().data.rows.last().unwrap().id.clone();
    end_then_down(&mut scene, now);
    assert!(scene.timeline_strip_open(), "↓ from the last row opens it");
    assert_eq!(scene.timeline_mw_selected().as_deref(), Some("mw-hub"), "its first top page");
    // ↑ from the first top page: the last row, closed.
    scene.timeline_key(&named(NamedKey::ArrowUp), false, false, false, now);
    assert!(!scene.timeline_strip_open());
    assert_eq!(scene.timeline_mw_selected(), None);
    assert_eq!(selected(&scene).as_deref(), Some(last.as_str()));
    // → ← walk the top pages; ← from the first closes it.
    scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
    assert!(scene.timeline_strip_open(), "→ from the last row opens it too");
    scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
    assert_eq!(scene.timeline_mw_selected().as_deref(), Some("q2"));
    scene.timeline_key(&named(NamedKey::ArrowDown), false, false, false, now);
    assert_eq!(scene.timeline_mw_selected().as_deref(), Some("mw-linked"));
    scene.timeline_key(&named(NamedKey::ArrowLeft), false, false, false, now);
    scene.timeline_key(&named(NamedKey::ArrowLeft), false, false, false, now);
    assert_eq!(scene.timeline_mw_selected().as_deref(), Some("mw-hub"));
    scene.timeline_key(&named(NamedKey::ArrowLeft), false, false, false, now);
    assert!(!scene.timeline_strip_open(), "← from the first top page closes it");
    assert_eq!(selected(&scene).as_deref(), Some(last.as_str()));
    // Esc: the question, closed; the timeline stays.
    scene.timeline_key(&named(NamedKey::ArrowDown), false, false, false, now);
    scene.timeline_key(&named(NamedKey::Escape), false, false, false, now);
    assert!(scene.timeline_open());
    assert!(!scene.timeline_strip_open());
    assert_eq!(selected(&scene), None, "Esc selects the question");
    // Just changed counts Meanwhile.
    let lines: Vec<String> = scene.timeline_screen_lines(400.0, 6).unwrap().into_iter().map(|l| l.text).collect();
    assert!(lines.iter().any(|l| l == "MEANWHILE 36 PAGES"), "{lines:?}");
    // Enter on a top page: the centre, on the map.
    end_then_down(&mut scene, now);
    scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
    scene.timeline_key(&named(NamedKey::Enter), false, false, false, now);
    assert!(!scene.timeline_open());
    assert_eq!(scene.focus, "q2");
    // A click on the closed strip opens it; a click on a top page centres it.
    scene.go("q", now, true);
    scene.toggle_timeline(now);
    let strip = scene.timeline_strip();
    let s = scene.scale;
    scene.click((strip.rect.x + 30.0) * s, (strip.rect.y + 10.0) * s, now);
    assert!(scene.timeline_open());
    assert!(scene.timeline_strip_open(), "a click on the closed strip opens it");
    assert_eq!(scene.timeline_mw_selected().as_deref(), Some("mw-hub"));
    let strip = scene.timeline_strip();
    let (id, r) = strip.top[2].clone();
    assert_eq!(id, "mw-linked");
    scene.click((r.x + 20.0) * s, (r.y + r.h / 2.0) * s, now);
    assert!(!scene.timeline_open());
    assert_eq!(scene.focus, "mw-linked");
    // Visiting pages never reorders it.
    let before: Vec<String> = {
        scene.go("q", now, true);
        scene.toggle_timeline(now);
        scene.timeline_strip().top.into_iter().map(|(id, _)| id).collect()
    };
    scene.toggle_timeline(now);
    for id in ["orphan", "mw-bc", "orphan", "mw-tech", "q"] {
        scene.go(id, now, true);
    }
    scene.toggle_timeline(now);
    let after: Vec<String> = scene.timeline_strip().top.into_iter().map(|(id, _)| id).collect();
    assert_eq!(before, after);
    // The wheel over the strip leaves the rows where they are.
    let (mut big, _dir) = at("mw-wheel", 1440.0, 700.0, "big");
    big.toggle_timeline(now);
    let strip = big.timeline_strip();
    big.point_at((strip.rect.x + 40.0) * big.scale, (strip.rect.y + 40.0) * big.scale);
    let first = big.timeline_view().unwrap().first;
    big.timeline_scroll(3.0);
    big.timeline_rows();
    assert_eq!(big.timeline_view().unwrap().first, first, "the wheel over the strip doesn't scroll the rows");
    let rows = big.timeline_rows();
    big.point_at((rows[0].1.x + 40.0) * big.scale, (rows[0].1.y + 4.0) * big.scale);
    big.timeline_scroll(3.0);
    big.timeline_rows();
    assert_eq!(big.timeline_view().unwrap().first, first + 3, "over the rows it does");
    // The hand on the closed strip and its top pages.
    let strip = big.timeline_strip();
    assert_eq!(big.timeline_pointing(strip.rect.x + 30.0, strip.rect.y + 10.0), Some(true));
}

/// Meanwhile test 8: the side pane shows the selected Meanwhile page,
/// with how its date was read.
#[test]
fn meanwhile_side_pane() {
    let now = Instant::now();
    let (mut scene, _dir) = at("mw-side", 1440.0, 900.0, "q");
    scene.toggle_timeline(now);
    end_then_down(&mut scene, now);
    let words = scene.timeline_side_words();
    let get = |k: &str| words.iter().find(|(w, _)| w == k).map(|(_, v)| v.clone());
    assert_eq!(get("EYEBROW").as_deref(), Some("MEANWHILE · CLAIM"));
    assert_eq!(get("TITLE").as_deref(), Some("Hub: the page with the most links"));
    assert_eq!(get("WHEN").as_deref(), Some("1990"));
    assert_eq!(get("READ AS").as_deref(), Some("one year, 1990"));
    assert_eq!(get("SUBJECT").as_deref(), Some("TECHNOLOGY"));
    assert_eq!(get("LINKS").as_deref(), Some("3, parents, children and jumps"));
}

/// Meanwhile test 9 and the room: at 560×480 the closed strip is one
/// line; open, it shows the top pages only. At every size the rows end
/// above the strip and its top pages sit inside it, closed and open.
#[test]
fn meanwhile_in_small_windows() {
    let now = Instant::now();
    let (mut scene, _dir) = at("mw-small", 560.0, 480.0, "q");
    scene.toggle_timeline(now);
    let strip = scene.timeline_strip();
    assert_eq!(strip.head, "MEANWHILE 36 · by subject · ↓ opens it");
    assert_eq!(strip.lanes, 0);
    assert!(strip.top.is_empty());
    assert!(strip.rect.h <= 30.0, "one line: {:?}", strip.rect);
    end_then_down(&mut scene, now);
    let strip = scene.timeline_strip();
    assert_eq!(strip.lanes, 0, "open: top pages only");
    assert!(!strip.top.is_empty());
    for (w, h, q) in [(560.0, 480.0, "q"), (1440.0, 700.0, "big"), (1440.0, 900.0, "q"), (2548.0, 1402.0, "q"), (2548.0, 1402.0, "big")] {
        let (mut scene, _dir) = at("mw-room", w, h, q);
        scene.toggle_timeline(now);
        for open in [false, true] {
            if open {
                end_then_down(&mut scene, now);
            }
            let strip = scene.timeline_strip();
            let view = scene.timeline_rect();
            assert!(strip.rect.y >= view.y && strip.rect.bottom() <= view.bottom() + 0.5, "{w}x{h} open {open}: {:?} in {view:?}", strip.rect);
            for (id, r) in scene.timeline_rows() {
                assert!(r.bottom() <= strip.rect.y, "{w}x{h} open {open}: row {id} {r:?} under the strip {:?}", strip.rect);
            }
            for (id, r) in &strip.top {
                assert!(r.y >= strip.rect.y && r.bottom() <= strip.rect.bottom() + 0.5, "{w}x{h} open {open}: top page {id} {r:?} cut off {:?}", strip.rect);
            }
        }
    }
    // Wide desktop window: 4 lanes, then the rest; 3 top pages closed, 5 open.
    let (mut wide, _dir) = at("mw-wide", 2548.0, 1402.0, "q");
    wide.toggle_timeline(now);
    let strip = wide.timeline_strip();
    assert_eq!((strip.lanes, strip.top.len()), (5, 3), "4 subjects and 1 OTHER SUBJECT; 3 top");
    end_then_down(&mut wide, now);
    let strip = wide.timeline_strip();
    assert_eq!(strip.top.len(), 5);
    // 1440: 2 lanes and the rest, 1 top page, closed.
    let (mut mid, _dir) = at("mw-mid", 1440.0, 900.0, "q");
    mid.toggle_timeline(now);
    let strip = mid.timeline_strip();
    assert_eq!((strip.lanes, strip.top.len()), (3, 1));
}

/// 6.7a review: in a short window the open strip draws fewer than 5
/// top pages; the arrows stop at the last one drawn, so the side pane
/// and Enter never act on a page nobody can see.
#[test]
fn meanwhile_arrows_stop_at_the_last_top_page_drawn() {
    let now = Instant::now();
    let mut short = 0;
    for w in [560.0, 1440.0, 2548.0] {
        for h in (200..=560).step_by(10) {
            let h = h as f32;
            let (mut scene, _dir) = at("mw-short", w, h, "q");
            scene.toggle_timeline(now);
            end_then_down(&mut scene, now);
            let drawn: Vec<String> = scene.timeline_strip().top.into_iter().map(|(id, _)| id).collect();
            if drawn.is_empty() || drawn.len() >= TOP_OPEN {
                continue;
            }
            short += 1;
            check_arrows(&mut scene, &drawn, w, h, now);
        }
    }
    assert!(short > 0, "some short window draws fewer than {TOP_OPEN} top pages");
    fn check_arrows(scene: &mut Scene, drawn: &[String], w: f32, h: f32, now: Instant) {
        for _ in 0..TOP_OPEN + 2 {
            scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
            let sel = scene.timeline_mw_selected().expect("still on the strip");
            assert!(drawn.contains(&sel), "{w}x{h}: → selected {sel}, not drawn ({drawn:?})");
        }
    }
}

// ---- the lineage layer (step 6.8a) ----

/// The lineage fixture plus "Did feedback come from war work?" (`fq`),
/// on `at`, the timeline open.
fn layer_at(name: &str, w: f32, h: f32, at_page: &str) -> (Scene, delve::testdir::TestDir) {
    layer_with(name, w, h, at_page, &[])
}

/// `layer_at`, with a `stops:` line (step 6.9) on each (page, reason).
fn layer_with(name: &str, w: f32, h: f32, at_page: &str, stops: &[(&str, &str)]) -> (Scene, delve::testdir::TestDir) {
    let dir = delve::testdir::TestDir::unmade(&format!("timeline-layer-{name}"));
    delve::timeline::write_lineage_fixture(&dir).unwrap();
    for (id, reason) in stops {
        add_stops(&dir, id, reason);
    }
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.dry = Some(Default::default());
    scene.resize(w, h, 1.0);
    scene.go(at_page, Instant::now(), true);
    scene.toggle_timeline(Instant::now());
    assert!(scene.timeline_open(), "{at_page} has a timeline");
    (scene, dir)
}

fn cap_l(scene: &Scene) -> super::super::bar::Btn {
    let groups = scene.bar_groups();
    let caps: Vec<&super::super::bar::Btn> =groups.iter().flat_map(|g| g.buttons()).collect();
    caps.iter().find(|b| b.keys.first().map(String::as_str) == Some("L")).map(|b| (*b).clone()).unwrap_or_else(|| panic!("no L cap: {caps:?}"))
}

fn pairs(wires: &[Wire]) -> Vec<(String, String)> {
    let mut p: Vec<(String, String)> = wires.iter().map(|w| (w.from.clone(), w.to.clone())).collect();
    p.sort();
    p
}

/// 6.8a test 1: on a timeline with influence links, L turns the layer
/// on: every link of the rows' lineages, once; L again turns it off.
/// The VIEW cap reads `lineage L`, live.
#[test]
fn l_turns_the_lineage_layer_on_and_off() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("l", 1440.0, 900.0, "fq");
    assert!(!scene.timeline_lines_on());
    let cap = cap_l(&scene);
    assert_eq!(cap.word, "lineage");
    assert!(!cap.dim, "live, not dimmed: {cap:?}");
    assert!(scene.timeline_key(&ch("l"), false, false, false, now));
    assert!(scene.timeline_lines_on(), "L turns it on");
    let (wires, _) = scene.timeline_wires();
    assert_eq!(pairs(&wires), [("gov".to_string(), "wiener".to_string()), ("teleo".into(), "wiener".into())], "every link once");
    assert!(scene.said_text().is_some_and(|t| t.contains("2 influence links")), "Just changed says it: {:?}", scene.said_text());
    assert!(!cap_l(&scene).dim);
    assert!(scene.timeline_key(&ch("L"), false, false, false, now));
    assert!(!scene.timeline_lines_on(), "L again turns it off");
    assert!(scene.timeline_wires().0.is_empty());
    assert!(scene.timeline_open(), "the timeline stays");
    // The hub's timeline: its whole cluster, each link once.
    let (mut scene, _dir) = layer_at("l-hub", 1440.0, 900.0, "hub");
    scene.timeline_key(&ch("l"), false, false, false, now);
    // Each once in every frame; all of them on the way down the rows
    // (they grow for their plates, 6.8b, and scroll).
    let mut p: Vec<(String, String)> = Vec::new();
    for _ in 0..=scene.timeline_view().unwrap().data.rows.len() {
        let frame = pairs(&scene.timeline_wires().0);
        let mut d = frame.clone();
        d.dedup();
        assert_eq!(frame, d, "each once");
        p.extend(frame.into_iter().filter(|x| !p.contains(x)).collect::<Vec<_>>());
        scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
    }
    let influence = delve::lineage::Influence::of(&scene.graph);
    let cluster = delve::lineage::Lineage::build(&scene.graph, &influence, "hub").unwrap();
    assert!(cluster.links.iter().all(|(a, b, _)| p.contains(&(a.clone(), b.clone()))), "the hub's cluster");
}

/// Review of 6.8a: a link with an undated end isn't drawn, so the
/// counts say only the drawn lines and name the rest: Just changed and
/// the side pane's LINEAGE fact.
#[test]
fn counts_say_only_the_drawn_lines() {
    let now = Instant::now();
    let dir = delve::testdir::TestDir::unmade("timeline-layer-undated");
    delve::timeline::write_lineage_fixture(&dir).unwrap();
    std::fs::write(dir.join("pages/fq-nodate.md"), "---\ntitle: A war story with no date\nkind: claim\nparents:\n  - gov | influence | exposure | DISPUTED\n---\nText.\n").unwrap();
    let mut scene = Scene::new(dir.to_path_buf());
    scene.lens = None;
    scene.motion = false;
    scene.settings_file = dir.join("state/settings");
    scene.pulse_file = dir.join("state/pulse");
    scene.dry = Some(Default::default());
    scene.resize(1440.0, 900.0, 1.0);
    scene.go("fq", now, true);
    scene.toggle_timeline(now);
    assert!(scene.timeline_key(&ch("l"), false, false, false, now));
    let (wires, _) = scene.timeline_wires();
    assert_eq!(wires.len(), 2, "the undated page's link isn't drawn");
    let said = scene.said_text().unwrap_or_default().to_string();
    assert!(said.contains("2 influence links") && said.contains("1 not drawn: no date"), "Just changed: {said}");
    let side = scene.timeline_side_words();
    let lineage = side.iter().find(|(k, _)| k == "LINEAGE").map(|(_, v)| v.clone()).unwrap_or_default();
    assert_eq!(lineage, "2 links · 1 not drawn: no date · 2 pages under LINEAGE", "side pane");
}

/// 6.8a test 2: with no influence link, L is dimmed with its why, and
/// pressing it changes nothing but Just changed.
#[test]
fn l_is_dimmed_where_no_row_has_an_influence_link() {
    let now = Instant::now();
    let (mut scene, _dir) = at("no-lines", 1440.0, 900.0, "q");
    scene.toggle_timeline(now);
    let cap = cap_l(&scene);
    assert!(cap.dim);
    assert_eq!(cap.why.as_deref(), Some(data::NO_LINKS_HERE));
    let rows: Vec<String> = scene.timeline_view().unwrap().data.rows.iter().map(|r| r.id.clone()).collect();
    let sel = selected(&scene);
    assert!(scene.timeline_key(&ch("l"), false, false, false, now));
    assert!(!scene.timeline_lines_on());
    assert_eq!(scene.said_text(), Some(data::NO_LINKS_HERE));
    let after: Vec<String> = scene.timeline_view().unwrap().data.rows.iter().map(|r| r.id.clone()).collect();
    assert_eq!(after, rows, "the rows stay");
    assert_eq!(selected(&scene), sel);
    assert!(scene.timeline_open());
}

/// 6.8a test 3 (the view): the LINEAGE rows come and go with the layer.
#[test]
fn lineage_rows_come_and_go_with_the_layer() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("rows", 1440.0, 900.0, "fq");
    let ids = |scene: &Scene| scene.timeline_view().unwrap().data.rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&scene), ["wiener", "fq-1960", "fq-nodate"]);
    scene.timeline_key(&ch("l"), false, false, false, now);
    assert_eq!(ids(&scene), ["wiener", "fq-1960", "fq-nodate", "teleo", "gov"]);
    // (Rows grow for their plates, 6.8b, so they may scroll: each is
    // drawn once selected.)
    for id in ["teleo", "gov"] {
        scene.timeline_select(Some(id.into()));
        let shown: Vec<String> = scene.timeline_rows().into_iter().map(|(id, _)| id).collect();
        assert!(shown.contains(&id.to_string()), "{id} drawn: {shown:?}");
    }
    scene.timeline_key(&ch("l"), false, false, false, now);
    assert_eq!(ids(&scene), ["wiener", "fq-1960", "fq-nodate"]);
}

/// 6.8a test 5: each line's drawing follows its words, one assertion
/// per case, on the Bernays hub's timeline.
#[test]
fn each_lines_drawing_follows_its_words() {
    use super::super::lineage::Start;
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("style", 2560.0, 1400.0, "hub");
    scene.timeline_key(&ch("l"), false, false, false, now);
    // Every line and stop sign drawn on the way down the rows (they
    // grow for their plates, 6.8b, and scroll); then back to the top.
    let (mut wires, mut grounds) = scene.timeline_wires();
    let n = scene.timeline_view().unwrap().data.rows.len();
    for _ in 0..n {
        scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
        let (more, gs) = scene.timeline_wires();
        for w in more {
            if !wires.iter().any(|x| x.from == w.from && x.to == w.to) {
                wires.push(w);
            }
        }
        grounds.extend(gs.into_iter().filter(|g| !grounds.contains(g)).collect::<Vec<_>>());
    }
    scene.timeline_select(Some("eng".into()));
    let w = |a: &str, b: &str| wires.iter().find(|w| w.from == a && w.to == b).cloned().unwrap_or_else(|| panic!("no line {a} → {b}: {:?}", pairs(&wires)));
    // herd → eng: own-words; herd → manuf: exposure; hidden → torch: inference.
    assert!(w("herd", "eng").style.weight > w("herd", "manuf").style.weight, "own-words heavier than exposure");
    assert!(w("herd", "manuf").style.weight > w("hidden", "torch").style.weight, "exposure heavier than inference");
    assert!(w("herd", "manuf").style.zigzag && w("herd", "manuf").points.len() > 4, "DISPUTED zigzags, in its route");
    assert!(!w("herd", "eng").style.zigzag, "DOCUMENTED is plain");
    assert_eq!(w("war", "cpi").style.start, Start::Triangle, "PUSHED: a filled triangle");
    assert_eq!(w("crowd", "herd").style.start, Start::Ring, "PULLED: a ring");
    assert_eq!(w("war", "eng").style.start, Start::Plain, "unsaid: nothing");
    assert!(w("eng", "torch").style.agent, "an agent's label: hollow violet");
    for root in ["crowd", "hidden", "war"] {
        assert!(grounds.contains(&root.to_string()), "{root} is a root: the stop sign at its mark");
    }
    assert!(!grounds.contains(&"herd".to_string()), "herd has an earlier line");
    // Each line runs from the earlier page's mark to the later's: its
    // start on the earlier row, its end on the later (crowd → herd, both
    // drawn at the top).
    scene.timeline_select(Some("crowd".into()));
    let rows = scene.timeline_rows();
    let row = |id: &str| rows.iter().find(|(r, _)| r == id).map(|(_, r)| *r).unwrap();
    let (wires, _) = scene.timeline_wires();
    let line = wires.iter().find(|w| w.from == "crowd" && w.to == "herd").unwrap();
    let (a, b) = (line.points[0], *line.points.last().unwrap());
    assert!(row("crowd").contains(a[0], a[1]), "starts on crowd's row: {a:?} {:?}", row("crowd"));
    assert!(row("herd").contains(b[0], b[1]), "ends on herd's row: {b:?} {:?}", row("herd"));
}

/// 6.8a test 6: ← → and Enter walk and centre LINEAGE rows like the
/// others; Esc and T still go back.
#[test]
fn arrows_and_enter_reach_lineage_rows() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("walk", 1440.0, 900.0, "fq");
    scene.timeline_key(&ch("l"), false, false, false, now);
    let mut walked = Vec::new();
    for _ in 0..5 {
        scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
        walked.push(selected(&scene).unwrap());
    }
    assert_eq!(walked, ["wiener", "fq-1960", "fq-nodate", "teleo", "gov"]);
    scene.timeline_key(&named(NamedKey::ArrowLeft), false, false, false, now);
    assert_eq!(selected(&scene).as_deref(), Some("teleo"));
    scene.timeline_key(&named(NamedKey::Escape), false, false, false, now);
    assert_eq!(selected(&scene), None, "Esc: the question");
    assert!(scene.timeline_open() && scene.timeline_lines_on(), "the layer stays as set");
    scene.timeline_key(&named(NamedKey::End), false, false, false, now);
    assert_eq!(selected(&scene).as_deref(), Some("gov"));
    scene.timeline_key(&named(NamedKey::Enter), false, false, false, now);
    assert!(!scene.timeline_open(), "Enter centres it on the map");
    assert_eq!(scene.focus, "gov");
    let (mut scene, _dir) = layer_at("walk-t", 1440.0, 900.0, "fq");
    scene.timeline_key(&ch("l"), false, false, false, now);
    scene.timeline_key(&ch("t"), false, false, false, now);
    assert!(!scene.timeline_open(), "T goes back");
    assert_eq!(scene.focus, "fq");
}

/// 6.8a test 7: the timeline opens with the layer off, every time.
#[test]
fn the_timeline_opens_with_the_layer_off() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("off", 1440.0, 900.0, "fq");
    assert!(!scene.timeline_lines_on());
    scene.timeline_key(&ch("l"), false, false, false, now);
    assert!(scene.timeline_lines_on());
    scene.timeline_key(&ch("t"), false, false, false, now);
    scene.toggle_timeline(now);
    assert!(!scene.timeline_lines_on(), "off again after T and T");
    assert_eq!(scene.timeline_view().unwrap().data.count(Group::Lineage), 0, "and no LINEAGE rows");
}

/// 6.8a test 8: nothing loops: with the layer on and no key pressed,
/// `cover_busy` is false and no frame is asked for.
#[test]
fn nothing_loops_with_the_layer_on() {
    let t0 = Instant::now();
    let (mut scene, _dir) = layer_at("still", 1440.0, 900.0, "fq");
    scene.motion = true;
    scene.ambient = true;
    scene.settings.idle_pulse = false;
    scene.timeline_key(&ch("l"), false, false, false, t0);
    assert!(scene.timeline_lines_on());
    let end = t0 + crate::motion::SWAP;
    assert!(!scene.cover_busy(end), "no frames after its one fade");
    assert_eq!(scene.next_frame(end), None);
    assert_eq!(scene.next_frame(end + ms(5000)), None, "nor later");
}

/// 6.8a test 10: a frame copies no rows: `timeline_quads` doesn't
/// clone the view or its rows.
#[test]
fn timeline_quads_copies_no_rows() {
    let src = include_str!("rows.rs");
    let body = src.split("pub(in crate::scene) fn timeline_quads(").nth(1).and_then(|s| s.split("\n    }\n").next()).expect("timeline_quads");
    for banned in ["timeline_view().cloned()", "view.clone()", ".data.clone()", ".rows.clone()", "].clone()"] {
        assert!(!body.contains(banned), "timeline_quads copies with `{banned}`");
    }
}

// ---- the lineage layer's words (step 6.8b) ----

/// `words` appear in `text` in that order (any case: the plates write
/// PUSHED and PULLED in capitals, as the lineage view does).
fn in_order(text: &str, words: &[String]) -> bool {
    let text = text.to_lowercase();
    let words: Vec<String> = words.iter().map(|w| w.to_lowercase()).collect();
    let mut at = 0;
    for w in words {
        match text[at..].find(w.as_str()) {
            Some(i) => at += i + w.len(),
            None => return false,
        }
    }
    true
}

/// Every plate drawn on the way down the rows, row by row (the rows
/// scroll), each once: (its row, its earlier page or None for a stop
/// plate) → the plate.
fn all_plates(scene: &mut Scene) -> Vec<PlateShown> {
    let now = Instant::now();
    let n = scene.timeline_view().unwrap().data.rows.len();
    let mut out: Vec<PlateShown> = Vec::new();
    let take = |scene: &mut Scene, out: &mut Vec<PlateShown>| {
        for p in scene.timeline_plates() {
            if !out.iter().any(|q| q.row == p.row && q.from == p.from) {
                out.push(p);
            }
        }
    };
    take(scene, &mut out);
    for _ in 0..n {
        scene.timeline_key(&named(NamedKey::ArrowRight), false, false, false, now);
        take(scene, &mut out);
    }
    out
}

/// The layer's links with both ends dated: the ones drawn.
fn drawn_links(scene: &Scene) -> Vec<(String, String, delve::lineage::Step)> {
    let view = scene.timeline_view().unwrap();
    let layer = view.layer.as_ref().unwrap();
    let dated = |id: &str| view.data.rows.iter().find(|r| r.id == id).is_some_and(|r| r.mark().is_some());
    layer.links.iter().filter(|(a, b, _)| dated(a) && dated(b)).cloned().collect()
}

/// 6.8b test 1: with the layer on, each line has a plate at its later
/// page's row saying its four words in `Step::words`'s order; a missing
/// word says so.
#[test]
fn each_line_has_a_plate_with_its_four_words() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("plates", 2560.0, 1400.0, "hub");
    assert!(scene.timeline_plates().is_empty(), "no plates with the layer off");
    scene.timeline_key(&ch("l"), false, false, false, now);
    let links = drawn_links(&scene);
    assert!(links.len() >= 10, "the hub's cluster: {}", links.len());
    let plates = all_plates(&mut scene);
    for (a, b, step) in &links {
        let p = plates.iter().find(|p| p.row == *b && p.from.as_deref() == Some(a.as_str())).unwrap_or_else(|| panic!("no plate for {a} → {b}"));
        assert!(in_order(&p.text, &step.words()), "{a} → {b}: {:?} not in {:?}", step.words(), p.text);
    }
    // eng → prop has no carrier and no push word: both said.
    let p = plates.iter().find(|p| p.row == "prop" && p.from.as_deref() == Some("eng")).expect("eng → prop's plate");
    assert!(p.text.contains(delve::lineage::CARRIER_UNSAID) && p.text.contains(delve::lineage::PUSH_UNSAID), "{:?}", p.text);
    // Each plate names its earlier page.
    let title = |id: &str| scene.graph.get(id).map(|t| delve::lineage::short(&t.title).to_string()).unwrap();
    assert!(p.head.contains(&title("eng")), "{:?}", p.head);
}

/// 6.8b test 2: an agent's label reads "AGENT SAYS …" on its plate.
#[test]
fn an_agents_label_says_agent_says_on_its_plate() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("agent-plate", 2560.0, 1400.0, "hub");
    scene.timeline_key(&ch("l"), false, false, false, now);
    let plates = all_plates(&mut scene);
    let p = plates.iter().find(|p| p.row == "torch" && p.from.as_deref() == Some("eng")).expect("eng → torch's plate");
    assert!(p.text.contains("AGENT SAYS DISPUTED"), "{:?}", p.text);
    let q = plates.iter().find(|p| p.row == "torch" && p.from.as_deref() == Some("hidden")).unwrap();
    assert!(!q.text.contains("AGENT SAYS"), "user label says no agent: {:?}", q.text);
}

/// 6.8b test 3: a page with several lines in stacks a plate per line,
/// oldest parent first, and its row holds them all: no plate overlaps
/// another, or the next row.
#[test]
fn plates_stack_oldest_parent_first_inside_their_row() {
    let now = Instant::now();
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (1440.0, 700.0)] {
        let (mut scene, _dir) = layer_at("stack", w, h, "hub");
        scene.timeline_key(&ch("l"), false, false, false, now);
        // eng: hidden (1900), herd (1908), war (1917), manuf (1922).
        scene.timeline_select(Some("eng".into()));
        let rows = scene.timeline_rows();
        let row = |id: &str| rows.iter().find(|(r, _)| r == id).map(|(_, r)| *r).unwrap_or_else(|| panic!("{w}x{h}: {id} not drawn"));
        // (A tall stack wraps into columns: read column by column.)
        let mut eng: Vec<PlateShown> = scene.timeline_plates().into_iter().filter(|p| p.row == "eng").collect();
        eng.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x).then(a.rect.y.total_cmp(&b.rect.y)));
        let from: Vec<&str> = eng.iter().filter_map(|p| p.from.as_deref()).collect();
        assert_eq!(from, ["hidden", "herd", "war", "manuf"], "{w}x{h}: oldest parent first");
        let all = scene.timeline_plates();
        for p in &all {
            let own = row(&p.row);
            assert!(p.rect.y >= own.y - 0.5 && p.rect.bottom() <= own.bottom() + 0.5, "{w}x{h}: {}'s plate from {:?} {:?} outside its row {own:?}", p.row, p.from, p.rect);
            for (id, r) in &rows {
                if *id != p.row {
                    assert!(p.rect.bottom() <= r.y + 0.5 || p.rect.y >= r.bottom() - 0.5, "{w}x{h}: {}'s plate {:?} runs into row {id} {r:?}", p.row, p.rect);
                }
            }
            for q in &all {
                if (q.row.as_str(), q.from.as_deref()) != (p.row.as_str(), p.from.as_deref()) {
                    assert!(!p.rect.overlaps(&q.rect), "{w}x{h}: plates overlap: {} {:?} and {} {:?}", p.row, p.from, q.row, q.from);
                }
            }
        }
        // The rows don't overlap each other either.
        for pair in rows.windows(2) {
            assert!(pair[0].1.bottom() <= pair[1].1.y + 0.5, "{w}x{h}: {:?} over {:?}", pair[0], pair[1]);
        }
    }
}

/// 6.8b test 4: a root's row has a stop plate saying `ROOT_STOP`; a page
/// with an earlier line has none.
#[test]
fn a_roots_row_has_a_stop_plate() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("stop-plate", 2560.0, 1400.0, "hub");
    scene.timeline_key(&ch("l"), false, false, false, now);
    let plates = all_plates(&mut scene);
    for root in ["crowd", "hidden", "war"] {
        let p = plates.iter().find(|p| p.row == root && p.from.is_none()).unwrap_or_else(|| panic!("{root}: no stop plate"));
        assert!(p.text.contains(delve::lineage::ROOT_STOP), "{root}: {:?}", p.text);
    }
    assert!(!plates.iter().any(|p| p.row == "herd" && p.from.is_none()), "herd has an earlier line");
}

// ---- why a line stops (step 6.9) ----

/// Writes `stops: REASON` into a fixture page's frontmatter, after its
/// `when:` line, as the user's library would have it.
fn add_stops(dir: &std::path::Path, id: &str, reason: &str) {
    let path = dir.join(format!("pages/{id}.md"));
    let text = std::fs::read_to_string(&path).unwrap();
    let at = text.find("\nwhen: ").unwrap_or_else(|| panic!("{id} has no when:"));
    let end = at + 1 + text[at + 1..].find('\n').unwrap() + 1;
    std::fs::write(&path, format!("{}stops: {reason}\n{}", &text[..end], &text[end..])).unwrap();
}

const LE_BON: &str = "Le Bon names no source";

/// What the side pane says for a selected row's STOPS fact, if any.
fn stops_fact(scene: &mut Scene, id: &str) -> Option<String> {
    scene.timeline_select(Some(id.into()));
    scene.timeline_side_words().into_iter().find(|(k, _)| k == "STOPS").map(|(_, v)| v)
}

/// 6.9 test 5: a root with its own `stops:` says it on its stop plate
/// and in the side pane's STOPS fact.
#[test]
fn a_roots_stop_plate_and_stops_fact_say_its_reason() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_with("stops-own", 2560.0, 1400.0, "hub", &[("crowd", LE_BON)]);
    scene.timeline_key(&ch("l"), false, false, false, now);
    let plates = all_plates(&mut scene);
    let p = plates.iter().find(|p| p.row == "crowd" && p.from.is_none()).expect("crowd's stop plate");
    assert_eq!(p.text, LE_BON, "the plate says the page's reason");
    assert!(!p.text.contains(delve::lineage::ROOT_STOP));
    assert_eq!(stops_fact(&mut scene, "crowd").as_deref(), Some(LE_BON), "the side pane's STOPS");
}

/// 6.9 test 6 (timeline): a root with no `stops:` still says `ROOT_STOP`
/// on its plate and in STOPS.
#[test]
fn a_root_with_no_reason_still_says_the_general_sentence() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_with("stops-none", 2560.0, 1400.0, "hub", &[("crowd", LE_BON)]);
    scene.timeline_key(&ch("l"), false, false, false, now);
    let plates = all_plates(&mut scene);
    for root in ["hidden", "war"] {
        let p = plates.iter().find(|p| p.row == root && p.from.is_none()).unwrap_or_else(|| panic!("{root}: no stop plate"));
        assert_eq!(p.text, delve::lineage::ROOT_STOP, "{root}");
        assert_eq!(stops_fact(&mut scene, root).as_deref(), Some(delve::lineage::ROOT_STOP), "{root}");
    }
}

/// 6.9 test 9 (timeline): a reason longer than the stop plate's three
/// lines ends there in "…"; the side pane draws it whole.
#[test]
fn a_long_reason_is_cut_on_the_plate_and_whole_in_the_side_pane() {
    let long = "at Le Bon. He names no source for the hypnosis findings he leans on; Lippmann's claim that he \"elaborates\" Hobbes is an inference, and Hobbes is a plain root, so the line traced here stops at the crowd book itself and at nothing it read.";
    let now = Instant::now();
    let (mut scene, _dir) = layer_with("stops-long", 2560.0, 1400.0, "hub", &[("crowd", long)]);
    scene.timeline_key(&ch("l"), false, false, false, now);
    let plates = all_plates(&mut scene);
    let p = plates.iter().find(|p| p.row == "crowd" && p.from.is_none()).expect("crowd's stop plate");
    assert!(p.text.ends_with('…'), "cut on the plate: {:?}", p.text);
    assert!(long.starts_with(p.text.trim_end_matches('…').trim_end()), "the reason's start: {:?}", p.text);
    assert_eq!(stops_fact(&mut scene, "crowd").as_deref(), Some(long));
    let Some(gpu) = side_gpu() else { return };
    let (_, drawn) = scene.timeline_side_drawn(&gpu);
    let shown = drawn.words.iter().find(|(k, _)| k == "STOPS").map(|(_, v)| v.clone());
    assert_eq!(shown.as_deref(), Some(long), "the side pane draws it whole: {:?}", drawn.words);
}

/// Review of 6.9: a root's long reason in STOPS (up to 8 lines) never
/// draws past the side pane's bottom, at any size; where it doesn't fit
/// it ends in "…", and the lines in and out after it are still drawn
/// or counted.
#[test]
fn a_long_reason_in_stops_stays_inside_the_side_pane() {
    let long = "at Le Bon. He names no source for the hypnosis findings he leans on; Lippmann's claim that he \"elaborates\" Hobbes is an inference, and Hobbes is a plain root, so the line traced here stops at the crowd book itself and at nothing it read.";
    let Some(gpu) = side_gpu() else { return };
    let now = Instant::now();
    for (w, h) in [(1440.0, 700.0), (1440.0, 560.0), (1440.0, 480.0), (2560.0, 1400.0)] {
        let (mut scene, _dir) = layer_with("stops-room", w, h, "hub", &[("crowd", long)]);
        scene.timeline_key(&ch("l"), false, false, false, now);
        scene.timeline_select(Some("crowd".into()));
        let all = scene.timeline_side_words().iter().filter(|(k, _)| k == "IN" || k == "OUT").count();
        let (quads, drawn) = scene.timeline_side_drawn(&gpu);
        for q in &quads {
            assert!(q.rect[1] + q.rect[3] <= drawn.bottom + 0.5, "{w}x{h}: {:?} runs past the pane's bottom {}", q.rect, drawn.bottom);
        }
        let shown = drawn.words.iter().find(|(k, _)| k == "STOPS").map(|(_, v)| v.clone()).expect("STOPS drawn");
        assert!(shown == long || (shown.ends_with('…') && long.starts_with(shown.trim_end_matches('…').trim_end())), "{w}x{h}: whole or cut with …: {shown:?}");
        assert_eq!(drawn.lines + drawn.more, all, "{w}x{h}: every line drawn or counted: {:?}", drawn.words);
    }
}

/// 6.8b test 5: selecting a row lights its lines in and out and dims
/// the rest; the side pane lists those lines, each with its words and
/// the page at its other end.
#[test]
fn a_selected_rows_lines_are_lit_and_listed() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("lit", 2560.0, 1400.0, "hub");
    scene.timeline_key(&ch("l"), false, false, false, now);
    let (wires, _) = scene.timeline_wires();
    assert!(wires.iter().all(|w| w.lit.is_none()), "the question selected: none lit, none dimmed");
    scene.timeline_select(Some("eng".into()));
    let (wires, _) = scene.timeline_wires();
    for w in &wires {
        let mine = w.from == "eng" || w.to == "eng";
        assert_eq!(w.lit, Some(mine), "{} → {}", w.from, w.to);
    }
    assert!(wires.iter().any(|w| w.lit == Some(true)) && wires.iter().any(|w| w.lit == Some(false)));
    let side = scene.timeline_side_words();
    let title = |id: &str| scene.graph.get(id).map(|t| delve::lineage::short(&t.title).to_string()).unwrap();
    let links = drawn_links(&scene);
    let ins: Vec<&String> = side.iter().filter(|(k, _)| k == "IN").map(|(_, v)| v).collect();
    let outs: Vec<&String> = side.iter().filter(|(k, _)| k == "OUT").map(|(_, v)| v).collect();
    let want_in: Vec<_> = links.iter().filter(|(_, b, _)| b == "eng").collect();
    let want_out: Vec<_> = links.iter().filter(|(a, _, _)| a == "eng").collect();
    assert_eq!((ins.len(), outs.len()), (want_in.len(), want_out.len()), "side pane: {side:?}");
    for (a, _, step) in want_in {
        assert!(ins.iter().any(|v| v.contains(&title(a)) && in_order(v, &step.words())), "IN from {a}: {ins:?}");
    }
    for (_, b, step) in want_out {
        assert!(outs.iter().any(|v| v.contains(&title(b)) && in_order(v, &step.words())), "OUT to {b}: {outs:?}");
    }
    // The layer off: no IN or OUT, nothing lit.
    scene.timeline_key(&ch("l"), false, false, false, now);
    assert!(!scene.timeline_side_words().iter().any(|(k, _)| k == "IN" || k == "OUT"));
}

use delve_render::shared_gpu::test_gpu as side_gpu;

/// Review of 6.8b: where the side pane is the only place a line's words
/// are (1440×700, plates gone), nothing it draws runs past its bottom,
/// no line in or out starts that can't end inside it, and the ones left
/// over are counted ("+2 more lines"), so none goes unsaid.
#[test]
fn the_side_pane_counts_the_lines_it_has_no_room_for() {
    let Some(gpu) = side_gpu() else { return };
    let now = Instant::now();
    for (w, h) in [(1440.0, 700.0), (1440.0, 560.0), (1440.0, 480.0), (1000.0, 480.0), (2560.0, 1400.0)] {
        let (mut scene, _dir) = layer_at("side-more", w, h, "hub");
        scene.timeline_key(&ch("l"), false, false, false, now);
        scene.timeline_select(Some("eng".into()));
        let all = scene.timeline_side_words().iter().filter(|(k, _)| k == "IN" || k == "OUT").count();
        if scene.layout.side.is_none() {
            assert!(w < 1440.0, "{w}x{h}: no side pane");
            continue;
        }
        let (quads, drawn) = scene.timeline_side_drawn(&gpu);
        for q in &quads {
            assert!(q.rect[1] + q.rect[3] <= drawn.bottom + 0.5, "{w}x{h}: {:?} runs past the pane's bottom {}", q.rect, drawn.bottom);
        }
        assert!(drawn.end <= drawn.bottom - 8.0 + 0.5, "{w}x{h}: the last line ends at {}, pane {}", drawn.end, drawn.bottom);
        assert_eq!(drawn.lines + drawn.more, all, "{w}x{h}: every line drawn or counted: {:?}", drawn.words);
        let said = drawn.words.iter().find(|(k, _)| k == "MORE").map(|(_, v)| v.clone());
        if drawn.more > 0 {
            assert!(said.as_deref().is_some_and(|s| s.starts_with(&format!("+{} more line", drawn.more))), "{w}x{h}: {said:?}");
        } else {
            assert_eq!(said, None, "{w}x{h}");
        }
        if (w, h) == (1440.0, 560.0) {
            assert!(drawn.more > 0, "{w}x{h}: this short pane can't hold all {all}: {:?}", drawn.words);
        }
    }
}

/// The top bar's words as drawn now.
fn top(scene: &Scene) -> (String, String, Option<[usize; 3]>) {
    match scene.cover_top_words() {
        Some(super::super::cover::TopWords::Timeline { title, counts, push }) => (title, counts, push),
        _ => panic!("not the timeline's top bar"),
    }
}

/// The layer's tally, counted here by hand from its drawn links.
fn push_counts(links: &[(String, String, delve::lineage::Step)]) -> [usize; 3] {
    use delve::graph::Push;
    let n = |p: Option<Push>| links.iter().filter(|(_, _, s)| s.push == p).count();
    [n(Some(Push::Pushed)), n(Some(Push::Pulled)), n(None)]
}

/// 6.8b test 6: with the layer on the top bar says pushed, pulled and
/// unsaid for the rows' lineages; off, it's as before.
#[test]
fn the_top_bar_counts_pushed_and_pulled_with_the_layer_on() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("top", 1440.0, 900.0, "hub");
    let before = top(&scene);
    assert_eq!(before.2, None, "off: no push counts");
    scene.timeline_key(&ch("l"), false, false, false, now);
    let links = drawn_links(&scene);
    let on = top(&scene);
    assert_eq!(on.2, Some(push_counts(&links)), "on: the layer's tally");
    assert_eq!((on.0.as_str(), on.1.as_str()), (before.0.as_str(), before.1.as_str()), "the title and counts stay");
    scene.timeline_key(&ch("l"), false, false, false, now);
    assert_eq!(top(&scene), before, "off again: as before");
}

/// Just changed's text, line by line.
fn screen(scene: &mut Scene) -> Vec<String> {
    scene.cover_screen_lines(1400.0, 6).unwrap().into_iter().map(|l| l.text).collect()
}

/// 6.8b test 7: Just changed says the how-known and carrier tally when
/// the layer turns on.
#[test]
fn just_changed_says_the_tally_when_the_layer_turns_on() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("tally", 1440.0, 900.0, "hub");
    scene.timeline_key(&ch("l"), false, false, false, now);
    let links = drawn_links(&scene);
    let tally = delve::lineage::Tally::of(links.iter().map(|(_, _, s)| s));
    let lines = screen(&mut scene).join(" ");
    assert!(lines.contains(&tally.known_line()), "{lines:?} lacks {:?}", tally.known_line());
    assert!(lines.contains(&format!("own-words {}", tally.own_words)));
}

/// The small window's list as laid out: its area, and each line's
/// earlier page, later page, place and words.
fn list_lines(scene: &mut Scene) -> (Rect, Vec<ListShown>) {
    scene.timeline_list()
}

/// 6.8b test 8: at 560×480 the layer reads as the list, oldest page
/// first; every line's words can be scrolled into view.
#[test]
fn small_windows_read_the_layer_as_the_list() {
    let now = Instant::now();
    let (mut scene, _dir) = layer_at("list", 560.0, 480.0, "hub");
    scene.timeline_key(&ch("l"), false, false, false, now);
    let links: Vec<(String, String, delve::lineage::Step)> = scene.timeline_view().unwrap().layer.as_ref().unwrap().links.clone();
    let (area, first) = list_lines(&mut scene);
    assert!(area.h > 60.0, "the list has room: {area:?}");
    assert!(!first.is_empty(), "the list is drawn");
    assert!(scene.timeline_plates().is_empty(), "no plates this narrow");
    // The rows stay, above the list.
    for (id, r) in scene.timeline_rows() {
        assert!(r.bottom() <= area.y + 0.5, "row {id} {r:?} over the list {area:?}");
    }
    // Scrolled with the wheel over it, every line comes into view whole.
    scene.pointer = (area.x + 20.0, area.y + 20.0);
    let mut seen: Vec<(String, String)> = Vec::new();
    for _ in 0..200 {
        let (area, lines) = list_lines(&mut scene);
        for l in lines {
            if l.rect.y >= area.y - 0.5 && l.rect.bottom() <= area.bottom() + 0.5 {
                let step = &links.iter().find(|(a, b, _)| *a == l.from && *b == l.to).unwrap_or_else(|| panic!("{} → {} isn't a link", l.from, l.to)).2;
                assert!(in_order(&l.words, &step.words()), "{} → {}: {:?}", l.from, l.to, l.words);
                if !seen.contains(&(l.from.clone(), l.to.clone())) {
                    seen.push((l.from, l.to));
                }
            }
        }
        scene.timeline_scroll(1.0);
    }
    for (a, b, _) in &links {
        assert!(seen.contains(&(a.clone(), b.clone())), "{a} → {b} never in view");
    }
    // Oldest page first: the first line's later page is the oldest one with a line in.
    let start = |id: &str| delve::lineage::start_of(&scene.graph, id);
    let order: Vec<(i32, u8)> = first.iter().map(|l| start(&l.to)).collect();
    assert!(order.windows(2).all(|p| p[0] <= p[1]), "oldest first: {order:?}");
}

/// Everything the layer may touch, as drawn now.
type Snapshot = (Vec<(String, Rect)>, Vec<(String, String)>, (String, String, Option<[usize; 3]>), Vec<String>, Option<String>);

fn snapshot(scene: &mut Scene) -> Snapshot {
    scene.said = None;
    (scene.timeline_rows(), scene.timeline_side_words(), top(scene), screen(scene), scene.timeline_more())
}

/// 6.8b test 9: with the layer off, the rows, side pane, top bar and
/// Just changed are exactly as before it was ever on.
#[test]
fn with_the_layer_off_everything_is_as_before() {
    let now = Instant::now();
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0), (560.0, 480.0)] {
        let (mut scene, _dir) = layer_at("off-same", w, h, "hub");
        scene.timeline_select(Some("eng".into()));
        let before = snapshot(&mut scene);
        scene.timeline_key(&ch("l"), false, false, false, now);
        assert_ne!(snapshot(&mut scene), before, "{w}x{h}: the layer changes something");
        scene.timeline_key(&ch("l"), false, false, false, now);
        assert_eq!(snapshot(&mut scene), before, "{w}x{h}: off is as before");
    }
}

/// The view's text reads 4.5:1 and its marks 3:1 in both palettes.
#[test]
fn the_views_words_and_marks_read_in_both_palettes() {
    let mut short = Vec::new();
    for t in [Theme::dark(), Theme::light()] {
        let list = contrasts(&t);
        assert!(list.len() >= 10, "every ink is checked");
        for (what, ratio, need) in list {
            if ratio < need {
                short.push(format!("{:?} {what}: {ratio:.2} < {need}", t.palette));
            }
        }
    }
    assert!(short.is_empty(), "too faint:\n{}", short.join("\n"));
}

/// The side pane's plain words show a file-name page link as the page's
/// title (polish 3c).
#[test]
fn the_side_panes_words_show_a_page_links_title() {
    let (scene, _dir) = crate::scene::caps::test_scene("tl-page-link", 1440.0, 900.0);
    assert_eq!(plain(&scene.graph, "See [kid.md](kid.md) and [the jump](jump.md)."), "See Kid and the jump.");
    // `![[x.pdf]]` (a file, 10.2a) reads as its name.
    assert_eq!(plain(&scene.graph, "See ![[x.pdf]] and [[Kid]]."), "See x.pdf and Kid.");
}
