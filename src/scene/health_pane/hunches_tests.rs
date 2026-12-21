//! HEALTH › HUNCHES (step 7.7b, part 2): one test per case of its brief.

use std::time::Instant;

use winit::keyboard::NamedKey;

use super::hunches::{Part, Source};
use super::hunches_fixture::*;
use super::*;
use crate::scene::caps::Bar;
use delve::hunches::fixture::{refused, request, run};
use delve::testdir::TestDir;

/// Case 1: H opens HUNCHES; Bksp goes back to HEALTH on the row it left;
/// H again reopens HUNCHES on the row it had; Esc closes HEALTH; Shift+H
/// changes nothing.
#[test]
fn h_opens_hunches_and_bksp_goes_back() {
    let (mut scene, _dir) = scene("keys");
    assert!(scene.open_health(Instant::now()));
    key(&mut scene, named(NamedKey::ArrowDown));
    let health_row = scene.health_row();
    // Shift+H on HEALTH: nothing.
    key_with(&mut scene, letter("H"), true);
    assert_eq!(screen(&scene), Screen::Health, "Shift+H is 7.7c's");
    assert_eq!(scene.health_row(), health_row);
    key(&mut scene, letter("h"));
    assert_eq!(screen(&scene), Screen::Hunches);
    assert_eq!(scene.health_row(), Some(Row::Hunch(0)), "the first hunch is chosen");
    let one = refusal(&scene, "Idea one");
    walk_to(&mut scene, Row::Refusal(one));
    // Shift+H on HUNCHES: nothing.
    key_with(&mut scene, letter("H"), true);
    assert_eq!((screen(&scene), scene.health_row()), (Screen::Hunches, Some(Row::Refusal(one))));
    key(&mut scene, named(NamedKey::Backspace));
    assert_eq!(screen(&scene), Screen::Health);
    assert_eq!(scene.health_row(), health_row, "back on the row it left");
    key(&mut scene, letter("h"));
    assert_eq!(screen(&scene), Screen::Hunches);
    assert_eq!(scene.health_row(), Some(Row::Refusal(one)), "on the row it had");
    key(&mut scene, named(NamedKey::Escape));
    assert!(scene.health.is_none(), "Esc closes HEALTH");
}

/// Case 2: the sections in order, each refusal section newest run first;
/// each head's count matches its rows; a dropped refusal isn't listed or
/// counted; a saved fix moves one to its section.
#[test]
fn the_sections_their_order_and_counts() {
    let (mut scene, _dir) = scene("order");
    on_hunches(&mut scene);
    // Open every section.
    for part in [Part::NoRecord, Part::RuledOut] {
        walk_to(&mut scene, Row::HunchHead(part));
        key(&mut scene, letter(" "));
    }
    let rows = scene.health_rows();
    let l = list(&scene).clone();
    let words: Vec<String> = rows
        .iter()
        .map(|r| match r {
            Row::HunchHead(p) => format!("# {}", p.name()),
            Row::Hunch(i) => l.data.pages[*i].title.clone(),
            Row::Refusal(i) => l.data.refusals[*i].text.split_whitespace().take_while(|w| *w != "->" && !w.ends_with('.')).collect::<Vec<_>>().join(" "),
            other => panic!("{other:?} on HUNCHES"),
        })
        .collect();
    assert_eq!(
        words,
        [
            "# ON THE MAP",
            "Hunch A",
            "Hunch B",
            "# REFUSED · COULD BE TRUE",
            "Idea one",
            "Refused link: Idea two",
            "Refused link: Idea five",
            "# REFUSED · NO RECORD FOUND",
            "Refused tie: Idea three",
            "# REFUSED · RULED OUT",
            "Idea four",
            "Refused link: Idea moved",
        ]
    );
    // Each head's count is its rows.
    for part in Part::ALL {
        let at = rows.iter().position(|r| *r == Row::HunchHead(part)).unwrap();
        let mine = rows[at + 1..].iter().take_while(|r| !matches!(r, Row::HunchHead(_))).count();
        assert_eq!(l.count(part), mine, "{part:?}");
    }
    assert_eq!([l.count(Part::OnMap), l.count(Part::CouldBe), l.count(Part::NoRecord), l.count(Part::RuledOut)], [2, 3, 1, 2]);
    assert!(!l.data.refusals.iter().any(|r| r.text.contains("dropped")), "a drop isn't listed");
}

/// Case 3: on opening NO RECORD FOUND and RULED OUT are folded; Space
/// folds or opens a head; ↑↓ step over a folded section's rows; the
/// settings file is the same, byte for byte.
#[test]
fn folds_live_on_the_pane() {
    let (mut scene, dir) = scene("folds");
    let settings = dir.join("state/settings");
    std::fs::write(&settings, "ripple: off\n").unwrap();
    let before = std::fs::read(&settings).unwrap();
    on_hunches(&mut scene);
    let l = list(&scene);
    assert_eq!(Part::ALL.map(|p| l.is_folded(p)), [false, false, true, true]);
    // ↑↓ step over the folded rows: NO RECORD's title, then RULED OUT's.
    walk_to(&mut scene, Row::HunchHead(Part::NoRecord));
    key(&mut scene, named(NamedKey::ArrowDown));
    assert_eq!(scene.health_row(), Some(Row::HunchHead(Part::RuledOut)));
    key(&mut scene, named(NamedKey::ArrowUp));
    // Space opens it; its row is walked; Space folds it again.
    key(&mut scene, letter(" "));
    assert!(!list(&scene).is_folded(Part::NoRecord));
    assert_eq!(scene.health_row(), Some(Row::HunchHead(Part::NoRecord)), "its title stays chosen");
    key(&mut scene, named(NamedKey::ArrowDown));
    assert!(matches!(scene.health_row(), Some(Row::Refusal(_))), "its row is walked");
    key(&mut scene, named(NamedKey::ArrowUp));
    key(&mut scene, letter(" "));
    assert!(list(&scene).is_folded(Part::NoRecord));
    // An open one folds.
    walk_to(&mut scene, Row::HunchHead(Part::OnMap));
    key(&mut scene, letter(" "));
    assert!(list(&scene).is_folded(Part::OnMap));
    assert!(!scene.health_rows().contains(&Row::Hunch(0)));
    assert_eq!(std::fs::read(&settings).unwrap(), before, "nothing written");
    // A fresh HEALTH opens with the first folds again.
    scene.close_health();
    on_hunches(&mut scene);
    let l = list(&scene);
    assert_eq!(Part::ALL.map(|p| l.is_folded(p)), [false, false, true, true]);
}

/// Case 4: the map follows the chosen row: a hunch page, a refusal's own
/// page, its run's page; with none it stays and Just changed says why.
#[test]
fn the_map_follows_the_chosen_row() {
    let (mut scene, _dir) = scene("follow");
    on_hunches(&mut scene);
    assert_eq!(scene.focus, "hunch-a", "on the first hunch");
    walk_to(&mut scene, Row::Hunch(1));
    assert_eq!(scene.focus, "hunch-b");
    let (one, two, five) = (refusal(&scene, "Idea one"), refusal(&scene, "Idea two"), refusal(&scene, "Idea five"));
    walk_to(&mut scene, Row::Refusal(one));
    assert_eq!(scene.focus, "about", "its own page");
    walk_to(&mut scene, Row::Refusal(two));
    assert_eq!(scene.focus, "focus", "its run's page");
    walk_to(&mut scene, Row::Refusal(five));
    assert_eq!(scene.focus, "focus", "no page: the map stays");
    assert!(said(&scene).starts_with("No page for this one: its run named none"), "{}", said(&scene));
}

/// Case 5: Enter on a page row goes there and closes HEALTH; on a
/// refusal with no page it says why and HEALTH stays.
#[test]
fn enter_goes_there_or_says_why() {
    let (mut scene, _dir) = scene("enter");
    on_hunches(&mut scene);
    let five = refusal(&scene, "Idea five");
    walk_to(&mut scene, Row::Refusal(five));
    key(&mut scene, named(NamedKey::Enter));
    assert!(scene.health.is_some(), "HEALTH stays");
    assert!(said(&scene).starts_with("No page for this one"), "{}", said(&scene));
    walk_to(&mut scene, Row::Hunch(1));
    key(&mut scene, named(NamedKey::Enter));
    assert!(scene.health.is_none(), "Enter closes");
    assert_eq!(scene.focus, "hunch-b");
}

/// Case 6: the rows' words, on the frame's text.
#[test]
fn the_rows_say_their_words() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let (mut scene, _dir) = scene("words");
    on_hunches(&mut scene);
    walk_to(&mut scene, Row::HunchHead(Part::NoRecord));
    key(&mut scene, letter(" "));
    drawn(&mut scene, &gpu);
    let words = put(&scene);
    let has = |w: &str| words.iter().any(|m| m == w);
    let holds = |w: &str| words.iter().any(|m| m.contains(w));
    for w in ["Hunch A", "NOT HUNTED", "settles: A papers", "Hunch B", "NO SETTLES", "no settles: line yet"] {
        assert!(has(w), "{w}: {words:?}");
    }
    // A run's own sort says its sort; the keyword rule its word.
    // (The run's day stands whole at the second line's right.)
    assert!(has("Idea one") && has("COULD BE TRUE") && has("settles: the ledger · About") && has("Dec 6"), "{words:?}");
    // An old follow-up: its idea up to its reason, the reason under it.
    assert!(has("Idea two") && has("UNREAD") && has("unread book · the run's page: Focus"), "{words:?}");
    assert!(has("Idea five") && has("SNIPPET") && has("snippet only · no page") && has("Dec 2"), "{words:?}");
    // With a `Rule:`, the arrow before it is the link refused: kept.
    assert!(has("Idea three -> About") && has("NO RECORD FOUND") && has("no record in it · the run's page: Focus"), "{words:?}");
    assert!(!holds("Refused link:") && !holds("Refused tie:") && !holds("Rule:") && !holds("-> unread"), "no start, no reason on the first line: {words:?}");
}

/// Case 7: a refusal longer than any real one, at 560×480: every quad of
/// its row is inside the row's box, and its text ends in "…".
#[test]
fn a_long_refusal_stays_in_its_row() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let dir = library("long");
    let long = format!("Idea long {}", "and a very long clause that goes on ".repeat(20));
    run(&dir.join("runs"), "1796600000-long", Some(&request("focus", DEC_6 + 40_000)), Some(&[&refused(&long, "could-be", Some("about"), Some(&"a source with a long name ".repeat(10)))]));
    let mut scene = scene_on(&dir, 560.0, 480.0);
    on_hunches(&mut scene);
    let at = refusal(&scene, "Idea long");
    walk_to(&mut scene, Row::Refusal(at));
    let quads = drawn(&mut scene, &gpu);
    let index = scene.health_rows().iter().position(|r| *r == Row::Refusal(at)).unwrap();
    let rect = scene.buttons.iter().find(|(_, b)| matches!(b, crate::scene::Button::HealthRow(n) if *n == index)).map(|(r, _)| *r).expect("the row shows");
    let s = scene.scale;
    let (l, t, r, b) = (rect.x * s, rect.y * s, rect.right() * s, rect.bottom() * s);
    let mut seen = 0;
    for q in quads.iter().filter(|q| q.picture.is_some() && q.camera == 0) {
        let [x, y, w, h] = q.rect;
        let mid = y + h / 2.0;
        // Text whose middle is in the row's band, across the row's width.
        if mid < t || mid > b || x + w < l || x > r {
            continue;
        }
        assert!(x >= l - 0.5 && x + w <= r + 0.5 && y >= t - 0.5 && y + h <= b + 0.5, "a quad {:?} outside the row {rect:?}", q.rect);
        seen += 1;
    }
    assert!(seen >= 3, "the row's words: {seen}");
    let words = put(&scene);
    assert!(words.iter().any(|w| w.starts_with("Idea long") && w.ends_with('…')), "{words:?}");
}

/// Case 8: the HUNCHES tile after STRAYS, counting the hunch pages and
/// the could-be-true refusals, with HUNCHES and HOT BUSES whole, in the
/// side column at 2548 and 1440 wide and in the small box.
#[test]
fn the_hunches_tile() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let dir = library("tile");
    for (w, h) in [(2548.0, 1402.0), (1440.0, 900.0), (560.0, 480.0)] {
        let mut scene = scene_on(&dir, w, h);
        assert!(scene.open_health(Instant::now()));
        assert_eq!(list(&scene).worth_hunting(), 5, "2 pages and 3 could be true");
        drawn(&mut scene, &gpu);
        let words = put(&scene);
        let at = |w: &str| words.iter().position(|m| m == w);
        let (strays, hunches) = (at("STRAYS"), at("HUNCHES"));
        assert!(at("HOT BUSES").is_some(), "{w}: HOT BUSES whole: {words:?}");
        let hunches = hunches.unwrap_or_else(|| panic!("{w}: HUNCHES whole: {words:?}"));
        assert!(strays.is_some_and(|s| s < hunches), "{w}: after STRAYS: {words:?}");
        assert_eq!(words[hunches - 1], "5", "{w}: its count");
    }
}

/// Case 9: no hunch pages and an empty runs folder: four heads at 0 and
/// the one line.
#[test]
fn empty_says_so() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let dir = TestDir::new("hunches-screen-empty");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::create_dir_all(dir.join("runs")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::write(dir.join("pages/topic.md"), "---\ntitle: Topic\nparents:\n  - library\n---\nText.\n").unwrap();
    let mut scene = scene_on(&dir, 2560.0, 1400.0);
    on_hunches(&mut scene);
    assert_eq!(scene.health_rows(), Part::ALL.map(Row::HunchHead));
    drawn(&mut scene, &gpu);
    let words = put(&scene);
    for part in Part::ALL {
        let head = format!("{} · 0", part.name());
        assert!(words.contains(&head), "{head}: {words:?}");
    }
    // (Wrapped to the pane: its lines, joined, are the one line.)
    assert!(words.join(" ").contains("No hunches yet: a hunch page, or an idea a run refused, shows here."), "{words:?}");
}

/// Case 10: the source is read when HEALTH opens and after a reload, not
/// while ↑↓ walk the rows.
#[test]
fn read_once_on_open_and_on_reload() {
    let (mut scene, _dir) = scene("reads");
    assert_eq!(scene.hunches.source.reads, 0);
    on_hunches(&mut scene);
    assert_eq!(scene.hunches.source.reads, 1, "read when HEALTH opens");
    for _ in 0..5 {
        key(&mut scene, named(NamedKey::ArrowDown));
    }
    key(&mut scene, named(NamedKey::Backspace));
    key(&mut scene, letter("h"));
    assert_eq!(scene.hunches.source.reads, 1, "not while walking or switching screens");
    scene.reload();
    assert_eq!(scene.hunches.source.reads, 2, "read again after a reload");
}

/// Case 11: more rows than fit at 560×480: ↓ to the last row scrolls it
/// into view, and it's a button (its hit rect survives the clipping).
#[test]
fn the_last_row_is_reachable_in_the_small_box() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let dir = library("reach");
    let lines: Vec<String> = (0..20).map(|i| refused(&format!("Many idea {i:02}"), "ruled-out", Some("about"), None)).collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    run(&dir.join("runs"), "1796000000-many", Some(&request("focus", DEC_2 - 300_000)), Some(&lines));
    let mut scene = scene_on(&dir, 560.0, 480.0);
    on_hunches(&mut scene);
    walk_to(&mut scene, Row::HunchHead(Part::RuledOut));
    key(&mut scene, letter(" "));
    let last = scene.health_rows().len() - 1;
    for _ in 0..last {
        key(&mut scene, named(NamedKey::ArrowDown));
    }
    let rows = scene.health_rows();
    assert_eq!(scene.health_row(), rows.last().copied());
    assert!(matches!(rows[last], Row::Refusal(_)));
    drawn(&mut scene, &gpu);
    let pane = scene.health.as_ref().unwrap();
    assert!(pane.scroll > 0.0, "it scrolled");
    let shown_to = pane.shown_to;
    let hit = scene.buttons.iter().find(|(_, b)| matches!(b, crate::scene::Button::HealthRow(n) if *n == last)).map(|(r, _)| *r);
    let hit = hit.expect("the last row is a button");
    assert!(hit.bottom() <= shown_to + 0.5, "whole: {hit:?} under {shown_to}");
}

/// Case 12: the keys bar: on HUNCHES exactly its hint line's keys; on
/// HEALTH, `H hunches` after `S strays`.
#[test]
fn the_keys_bar() {
    let Some(gpu) = crate::scene::tests::gpu() else { return };
    let (mut scene, _dir) = scene("bar");
    assert!(scene.open_health(Instant::now()));
    drawn(&mut scene, &gpu);
    let (tag, hints) = scene.side_pane_hints().expect("HEALTH's hints");
    assert_eq!(tag, "HEALTH");
    let (s, h) = (hints.find("S strays").expect("S strays"), hints.find("H hunches").expect("H hunches"));
    assert!(s < h && hints[s..h].matches(" · ").count() == 1, "right after S strays: {hints}");
    assert!(scene.cap_labels(Bar::Bottom).iter().any(|l| l == "H"), "{:?}", scene.cap_labels(Bar::Bottom));
    key(&mut scene, letter("h"));
    drawn(&mut scene, &gpu);
    let (tag, hints) = scene.side_pane_hints().expect("HUNCHES' hints");
    assert_eq!(tag, "HUNCHES");
    // (7.7b-3a: the keys that change things joined it; 7.7b-3b, Ctrl+I.)
    assert_eq!(hints, "↑↓ choose · H make it a hunch · Del drop or archive · 1 2 3 sort · Ctrl+I settles · Space folds a title · Enter go there · Backspace health · Esc closes · Ctrl+Z undo");
    let mut want: Vec<String> = crate::scene::bar::mode_group(tag, &hints).buttons().flat_map(|b| b.keys.clone()).collect();
    let mut have = scene.cap_labels(Bar::Bottom);
    want.sort();
    have.sort();
    assert_eq!(have, want, "the bar shows its hint line's keys");
    for k in ["H", "Del", "1", "2", "3", "Ctrl+Z"] {
        assert!(have.iter().any(|h| h == k), "{k}: {have:?}");
    }
}

/// No shot reads this machine's runs folder or fixes: the committed
/// fixture's, unless `DELVE_AGENTS` names a runs folder.
#[test]
fn shots_read_the_fixture() {
    let shot = Source::for_shots_with(None);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(shot.runs, root.join("fixtures/hunches-runs"));
    assert_eq!(shot.saved, root.join("fixtures/hunches-saved"));
    assert!(shot.runs.is_dir() && shot.saved.is_file(), "committed");
    let mut scene = Scene::new(root.join("fixtures/fold-library"));
    scene.resize(2560.0, 1400.0, 1.0);
    scene.dry = Some(Default::default());
    scene.shot_health("hunches", Instant::now(), |s| s.health_scan()).unwrap();
    assert_eq!(scene.hunches.source.runs, shot.runs, "a shot reads the fixture");
    let l = list(&scene);
    assert!(l.count(Part::CouldBe) > 0 && l.count(Part::NoRecord) > 0 && l.count(Part::RuledOut) > 0, "every sort");
}
