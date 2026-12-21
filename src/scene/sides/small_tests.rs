//! Step 7.6b-3a's tests: the Sides view at 1440 (the compact layout) and
//! 560 (the list), built from `fixtures/sides-library` as `tests.rs` does.

use super::tests::{at, ch, gpu, key, named, open, Q};
use super::*;
use crate::theme::{contrast, Palette};

/// The sizes the brief names.
const SMALL: [(f32, f32); 4] = [(1440.0, 1100.0), (1440.0, 900.0), (1440.0, 700.0), (560.0, 480.0)];

fn name(what: &str, w: f32, h: f32) -> String {
    format!("small-{what}-{}x{}", w as i32, h as i32)
}

/// Which layout is drawn, read from the cards: none (the list), one line
/// each (compact), or the large layout's tall cards.
fn drawn_layout(scene: &mut Scene) -> &'static str {
    let cards = scene.sides_cards();
    let full: Vec<&CardShown> = cards.iter().filter(|c| c.id.is_some() && c.also.is_none()).collect();
    if cards.is_empty() {
        "list"
    } else if full.iter().all(|c| c.rect.h < 40.0) {
        "compact"
    } else {
        "large"
    }
}

use super::compact::Size;
use super::tests::CardShown;

/// The rows' area's hit rects for `row` (cards and the row's own).
fn hits_of(scene: &Scene, row: usize) -> Vec<(Option<usize>, Rect)> {
    scene.sides_view().map(|v| v.hits.iter().filter(|(r, _, _)| *r == row).map(|(_, c, r)| (*c, *r)).collect()).unwrap_or_default()
}

/// The view's rect made `h` tall, by moving the floor it reads (the board
/// and the machine panel), as a window that much shorter would.
fn set_view_h(scene: &mut Scene, h: f32) {
    let y = scene.layout.top.bottom() + h;
    scene.layout.board.y = y;
    scene.layout.panel.y = y;
}

/// Test 1: B on the fixture's question opens the view at 1440×1100,
/// 1440×900, 1440×700 and 560×480; B closes it at each.
#[test]
fn b_opens_and_closes_at_every_small_size() {
    for (w, h) in SMALL {
        let (mut scene, _dir) = at(&name("open", w, h), w, h, Q);
        assert_eq!(scene.sides_refusal(), None, "{w}x{h}");
        scene.toggle_sides(Instant::now());
        assert!(scene.sides_open(), "B opens at {w}x{h}: {:?}", scene.said_text());
        assert_eq!(scene.sides_view().unwrap().data.question, Q);
        key(&mut scene, &ch("b"));
        assert!(!scene.sides_open(), "B closes at {w}x{h}");
        assert_eq!(scene.focus, Q);
    }
}

/// Test 2: B on a plain page is refused with NO_SIDES at 1440×900 and
/// 560×480; the VIEW cap, where drawn, is dimmed with that why.
#[test]
fn b_on_a_plain_page_is_refused_at_small_sizes() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(1440.0, 900.0), (560.0, 480.0)] {
        let (mut scene, _dir) = at(&name("plain", w, h), w, h, "geraci");
        scene.set_deck_expanded(true);
        assert_eq!(scene.sides_refusal(), Some(NO_SIDES), "{w}x{h}");
        scene.toggle_sides(Instant::now());
        assert!(!scene.sides_open());
        assert_eq!(scene.said_text(), Some(NO_SIDES));
        scene.frame(&gpu, Instant::now());
        let groups = scene.bar_groups();
        let cap = groups.iter().find(|g| g.tag == "VIEW").and_then(|g| g.buttons().find(|b| b.keys == ["B"]).cloned());
        let cap = cap.unwrap_or_else(|| panic!("{w}x{h}: the VIEW bank holds a sides B cap: {groups:?}"));
        assert!(cap.dim, "{w}x{h}: dimmed on a plain page");
        assert_eq!(cap.why.as_deref(), Some(NO_SIDES), "{w}x{h}");
        if let Some(shown) = scene.bar_shown.iter().find(|g| g.tag == "VIEW").and_then(|g| g.buttons().find(|b| b.keys == ["B"]).cloned()) {
            assert!(shown.dim && shown.why.as_deref() == Some(NO_SIDES), "{w}x{h}: drawn dimmed with why");
        }
    }
}

/// Test 3: an open view resized 2560 → 1440×900 → 560×480 → 2560 stays
/// open, keeps the chosen row (crux 2) and card, keeps a valid scroll, and
/// draws the matching layout.
#[test]
fn a_resize_keeps_the_view_and_its_choice() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("small-resize", 2560.0, 1400.0);
    key(&mut scene, &named(NamedKey::ArrowDown));
    key(&mut scene, &named(NamedKey::ArrowRight));
    for ((w, h), want) in [((1440.0, 900.0), "compact"), ((560.0, 480.0), "list"), ((2560.0, 1400.0), "large")] {
        scene.resize(w, h, 1.0);
        assert!(scene.sides_open(), "{w}x{h}: the view stays open: {:?}", scene.said_text());
        scene.frame(&gpu, Instant::now());
        let view = scene.sides_view().unwrap();
        assert_eq!((view.row, view.card), (1, Some(0)), "{w}x{h}: crux 2 and its first card kept");
        assert_eq!(drawn_layout(&mut scene), want, "{w}x{h}");
        let plan = scene.sides_layout();
        let most = (plan.content_h - plan.area.h).max(0.0);
        assert!(plan.scroll >= 0.0 && plan.scroll <= most + 0.5, "{w}x{h}: scroll {} in 0..{most}", plan.scroll);
        let chosen = hits_of(&scene, 1);
        assert!(chosen.iter().any(|(_, r)| r.bottom() > plan.area.y && r.y < plan.area.bottom()), "{w}x{h}: the chosen row is in view: {chosen:?}");
    }
}

/// Test 4: compact (1440×900): one-line cards with `read N of M` and no
/// link word; crux 1's box without `Would settle it:`; the plate without
/// page labels; CHECK word for word.
#[test]
fn the_compact_layout_draws_one_line_cards() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("small-compact", 1440.0, 900.0);
    scene.frame(&gpu, Instant::now());
    let text = super::tests::drawn(&scene);
    let lh = scene.sd_line_h(LOOK_CARD);
    let cards = scene.sides_cards();
    for c in cards.iter().filter(|c| c.id.is_some() && c.also.is_none()) {
        assert!(c.rect.h < 2.0 * lh, "{:?} is one line: {:?}", c.id, c.rect);
    }
    for words in ["read 1 of 2", "read 0 of 2", "read 2 of 2", "read 1 of 3"] {
        assert!(scene.drew(words), "a card draws {words:?}: {text}");
    }
    // (The side pane's ON THIS CRUX list says "for · documented" whole; a
    // card draws its link word as a piece of its own.)
    for words in ["for · ", "against · "] {
        assert!(!scene.drew_where(|m| m == words), "no card's link word {words:?}: {text}");
    }
    assert!(text.contains("Is the apocalypse's story shape enough to make it a religion, without worship?"), "crux 1's title: {text}");
    assert_eq!(scene.drew_times(SETTLE), 1, "Would settle it: only in the side pane, not the crux box");
    for words in ["pages", "links labelled", "sources read", "weak reads", "4 of 6", "6 of 13"] {
        assert!(scene.drew(words), "the plate draws {words:?}: {text}");
    }
    assert!(!scene.drew("page labels"), "no page labels row");
    assert!(scene.drew(&scene.heading_label("CHECK")));
    assert!(scene.drew("Against's 2 links have no label yet; For has 4 of 6. Label them before weighing the sides."), "CHECK word for word: {text}");
}

/// Test 5: the list (560×480): each crux row's number, title and count
/// line, word for word; `No stance 1`; no card, wire, column head, tally
/// or CHECK.
#[test]
fn the_list_draws_each_crux_with_its_counts() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("small-list", 560.0, 480.0);
    // The rows scroll: look at each in turn. Each piece is matched whole,
    // so the strip (`Crux N · count · title`, one piece) can't stand in
    // for the row's own number, title lines and count line (review).
    for (row, (n, title, count)) in [
        ("1", "Is the apocalypse's story shape enough to make it a religion, without worship?", "for 3 · against 1"),
        ("2", "Is the religion talk its insiders' own?", "for 1 · against 2"),
        // (Crux 3's page on no side since 7.6b-3b's fixture page.)
        ("3", "Is there any practice: was Way of the Future worship, or a shell?", "for 2 · against: no page linked yet · 1 no side"),
    ]
    .into_iter()
    .enumerate()
    {
        if row > 0 {
            key(&mut scene, &named(NamedKey::ArrowDown));
        }
        scene.frame(&gpu, Instant::now());
        let all = super::tests::drawn(&scene);
        let at = scene.sides_layout().rows.into_iter().find(|r| r.row == row).expect("the row is laid out");
        assert!(at.shown, "crux {n}'s row is drawn");
        assert_eq!(at.title.join(" "), title, "crux {n}'s title, wrapped whole");
        for line in &at.title {
            assert!(scene.drew_times(line) >= 1, "crux {n}'s title line {line:?} as its own piece: {all}");
        }
        assert!(scene.drew_times(count) >= 1, "crux {n}'s count line {count:?} as its own piece: {all}");
        assert!(scene.drew_times(n) >= 1, "crux {n}'s number box: {all}");
    }
    key(&mut scene, &named(NamedKey::End));
    let quads = scene.frame(&gpu, Instant::now());
    assert!(scene.drew("No stance 1"), "{}", super::tests::drawn(&scene));
    assert!(scene.sides_cards().is_empty(), "no card");
    assert!(scene.sides_layout().rows.iter().all(|r| r.wires.is_empty()), "no wire");
    let text = super::tests::drawn(&scene);
    for words in ["left of the cruxes", "right of the cruxes", "where the sides part"] {
        assert!(!text.contains(words), "no column head {words:?}");
    }
    assert!(!scene.drew(&scene.heading_label("CHECK")), "no CHECK");
    let s = scene.scale;
    let r = scene.sides_rect();
    let tally = quads.iter().filter(|q| q.segment.is_none() && (q.rect[2] - 11.0 * s).abs() < 0.1 && (q.rect[3] - 11.0 * s).abs() < 0.1 && r.contains(q.rect[0] / s, q.rect[1] / s));
    assert_eq!(tally.count(), 0, "no tally squares");
}

/// Test 6: the list's strip: ↓ moves it from crux 1 to crux 2; → names
/// crux 2's first page; Enter centres that page; `?` centres the crux with
/// the `?` box open.
#[test]
fn the_lists_strip_follows_the_keys() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("small-strip", 560.0, 480.0);
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew_where(|m| m.starts_with("Crux 1 · for 3 · against 1 · Is the apocalypse")), "{}", super::tests::drawn(&scene));
    key(&mut scene, &named(NamedKey::ArrowDown));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew_where(|m| m.starts_with("Crux 2 · for 1 · against 2 · Is the religion talk")), "{}", super::tests::drawn(&scene));
    key(&mut scene, &named(NamedKey::ArrowRight));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew_where(|m| m.starts_with("For · De Garis")), "{}", super::tests::drawn(&scene));
    key(&mut scene, &named(NamedKey::Enter));
    assert!(!scene.sides_open());
    assert_eq!(scene.focus, "de-garis", "centred on the strip's page");
    scene.go(Q, Instant::now(), true);
    scene.toggle_sides(Instant::now());
    key(&mut scene, &named(NamedKey::ArrowDown));
    key(&mut scene, &ch("?"));
    assert!(!scene.sides_open());
    assert_eq!(scene.focus, "crux-insiders");
    assert!(scene.find.as_ref().is_some_and(|f| f.mode == Mode::Ask), "the ? box is open");
}

/// Test 7: the VIEW cap `sides B` draws live at 1440×900 on the question,
/// is in VIEW at 560×480, and `drop_one` drops it before T and L.
#[test]
fn the_sides_cap_shows_at_small_sizes() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = at("small-cap", 1440.0, 900.0, Q);
    scene.set_deck_expanded(true);
    scene.frame(&gpu, Instant::now());
    let shown = scene.bar_shown.iter().find(|g| g.tag == "VIEW").and_then(|g| g.buttons().find(|b| b.keys == ["B"]).cloned());
    let shown = shown.unwrap_or_else(|| panic!("1440x900: sides B drawn: {:?}", scene.bar_shown));
    assert!(!shown.dim, "live on the question");
    assert!(scene.caps.iter().any(|c| c.id.label == "B" && c.rect.w > 0.0 && c.rect.right() <= 1440.0), "its cap is drawn inside");
    scene.resize(560.0, 480.0, 1.0);
    scene.frame(&gpu, Instant::now());
    // (OPEN's files cap, 10.2b-2, drops before any of them: left out here.)
    let mut groups = bar::without_files_cap(&scene.bar_groups());
    let view = groups.iter().position(|g| g.tag == "VIEW").expect("VIEW before dropping");
    let keys = |g: &bar::BarGroup| g.buttons().map(|b| b.keys[0].clone()).collect::<Vec<_>>();
    assert!(keys(&groups[view]).contains(&"B".to_string()), "B in VIEW at 560");
    assert!(!groups[view].buttons().find(|b| b.keys == ["B"]).unwrap().dim);
    // Like this (N, 10.1c) drops first, then B.
    assert!(bar::drop_one(&mut groups));
    assert!(!keys(&groups[view]).contains(&"N".to_string()) && keys(&groups[view]).contains(&"B".to_string()), "N dropped before B");
    assert!(bar::drop_one(&mut groups));
    let after = keys(&groups[view]);
    assert!(!after.contains(&"B".to_string()) && after.contains(&"T".to_string()), "B dropped first, T and L kept: {after:?}");
    if let Some(g) = scene.bar_shown.iter().find(|g| g.tag == "VIEW") {
        assert!(keys(g).contains(&"T".to_string()) || !keys(g).contains(&"B".to_string()), "B never shows without T");
    }
}

/// The fixture with a crux title and a card title longer than any real one.
fn longest(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir, String, String) {
    let (mut scene, dir) = at(name, w, h, Q);
    let long = |word: &str| (0..40).map(|i| format!("{word}{i}")).collect::<Vec<_>>().join(" ");
    let (crux_title, card_title) = (long("crux"), long("card"));
    std::fs::write(dir.join("pages/crux-story-shape.md"), format!("---\ntitle: {crux_title}?\nkind: question\nfrom: agent\nsettles: {}\nchildren:\n  - geraci\n  - noble\n  - o-gieblyn\n  - max-more\n---\nText.\n", long("settles"))).unwrap();
    std::fs::write(dir.join("pages/geraci.md"), format!("---\ntitle: {card_title}\nkind: claim\nparents:\n  - is-ai-as-god-talk-a-religion | for | DOCUMENTED\n---\nText.\n")).unwrap();
    scene.reload();
    scene.go(Q, Instant::now(), true);
    scene.toggle_sides(Instant::now());
    assert!(scene.sides_open(), "{w}x{h}: {:?}", scene.said_text());
    (scene, dir, crux_title, card_title)
}

/// Test 8: at 1440×700 and 560×480, a crux title, a card title and the
/// strip's line longer than any real one stay inside their boxes.
#[test]
fn the_longest_text_stays_inside_at_small_sizes() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(1440.0, 700.0), (560.0, 480.0)] {
        let (mut scene, _dir, crux_title, card_title) = longest(&name("longest", w, h), w, h);
        // The card chosen, so the list's strip names it.
        key(&mut scene, &named(NamedKey::ArrowRight));
        let quads = scene.frame(&gpu, Instant::now());
        let s = scene.scale;
        let mut boxes: Vec<(String, Rect)> = scene.sides_rows().iter().map(|r| (format!("row {}", r.row), r.centre)).collect();
        boxes.extend(scene.sides_cards().iter().map(|c| (format!("card {:?}", c.id), c.rect)));
        let area = scene.sides_rows_rect();
        let clip = Some([area.x * s, area.y * s, area.w * s, area.h * s]);
        for (name, b) in &boxes {
            for q in quads.iter().filter(|q| q.segment.is_none() && q.clip == clip) {
                let (x, y) = (q.rect[0] / s, q.rect[1] / s);
                if b.contains(x + 0.5, y + 0.5) {
                    assert!(x + q.rect[2] / s <= b.right() + 0.5 && y + q.rect[3] / s <= b.bottom() + 0.5, "{w}x{h} {name} {b:?}: a quad runs out: {:?}", q.rect);
                }
            }
        }
        // Everything the view draws stays inside it.
        let r = scene.sides_rect();
        for q in quads.iter().filter(|q| q.segment.is_none()) {
            let (x, y) = (q.rect[0] / s, q.rect[1] / s);
            if r.contains(x + 0.5, y + 0.5) {
                assert!(x + q.rect[2] / s <= r.right() + 0.5, "{w}x{h}: a quad runs out of the view: {:?}", q.rect);
            }
        }
        // (The list draws no card: its title is the strip's, below. Its crux
        // title wraps to two lines, the second ending in "…".)
        let titles = if w < 800.0 { vec![("crux title", &crux_title)] } else { vec![("crux title", &crux_title), ("card title", &card_title)] };
        for (what, long) in titles {
            let cut = scene.drew_where(|m| m.ends_with('…') && long.contains(m.trim_end_matches('…').trim()));
            assert!(cut, "{w}x{h}: the {what} ends in …");
        }
        if w < 800.0 {
            assert!(scene.drew_where(|m| m.starts_with("For · card0") && m.ends_with('…')), "{w}x{h}: the strip's line ends in …: {}", super::tests::drawn(&scene));
            key(&mut scene, &named(NamedKey::ArrowLeft));
            scene.frame(&gpu, Instant::now());
            assert!(scene.drew_where(|m| m.starts_with("Crux 1 · for 3 · against 1 · crux0") && m.ends_with('…')), "{w}x{h}: the strip's crux line ends in …");
        }
    }
}

/// Test 9: rows that don't fit scroll, at 1440×700 and 560×480: the wheel
/// reaches the last row, whose hit rect is inside the view.
#[test]
fn the_wheel_reaches_the_last_row_at_small_sizes() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(1440.0, 700.0), (560.0, 480.0)] {
        let (mut scene, _dir) = open(&name("wheel", w, h), w, h);
        scene.frame(&gpu, Instant::now());
        let last = scene.sides_view().unwrap().rows() - 1;
        for _ in 0..60 {
            scene.cover_wheel_at(0.0, 0.0, 1.0, false);
        }
        scene.frame(&gpu, Instant::now());
        let area = scene.sides_rows_rect();
        let hits = hits_of(&scene, last);
        let row = hits.iter().find(|(c, _)| c.is_none()).unwrap_or_else(|| panic!("{w}x{h}: the last row's own hit: {hits:?}")).1;
        assert!(row.y >= area.y - 0.5 && row.bottom() <= area.bottom() + 0.5 && row.x >= area.x - 0.5 && row.right() <= area.right() + 0.5, "{w}x{h}: the last row's hit rect {row:?} inside {area:?}");
        let scrolled = scene.sides_view().unwrap().scroll;
        scene.cover_wheel_at(0.0, 0.0, 5.0, false);
        assert_eq!(scene.sides_view().unwrap().scroll, scrolled, "{w}x{h}: no further than the end");
    }
}

/// Test 10: the shortest view B opens in; one px shorter refuses with the
/// new TOO_SHORT; at that height crux 1's box shows whole.
#[test]
fn the_shortest_view_b_opens_in() {
    assert!(!TOO_SHORT.contains("for now") && !TOO_SHORT.contains("come next"), "{TOO_SHORT}");
    let (mut scene, _dir) = at("small-shortest", 560.0, 480.0, Q);
    let min = (100..400).find(|&h| {
        set_view_h(&mut scene, h as f32);
        scene.sides_refusal().is_none()
    });
    let min = min.expect("B opens in a view under 400 px tall") as f32;
    set_view_h(&mut scene, min - 1.0);
    assert_eq!(scene.sides_refusal(), Some(TOO_SHORT), "one px shorter");
    scene.toggle_sides(Instant::now());
    assert!(!scene.sides_open());
    assert_eq!(scene.said_text(), Some(TOO_SHORT));
    set_view_h(&mut scene, min);
    scene.toggle_sides(Instant::now());
    assert!(scene.sides_open());
    let area = scene.sides_rows_rect();
    let crux = scene.sides_rows()[0].centre;
    assert!(crux.y >= area.y - 0.5 && crux.bottom() <= area.bottom() + 0.5, "crux 1's box {crux:?} whole in {area:?} at {min} tall");
    // The real smallest window is taller than that.
    let (scene, _dir) = at("small-shortest-window", 560.0, 480.0, Q);
    assert!(scene.sides_rect().h >= min, "the smallest window's view ({}) holds the list ({min})", scene.sides_rect().h);
}

/// Test 11: contrast from the theme keys in every installed theme pair:
/// the crux title, the count line and the strip's text 4.5:1 on their
/// fills (the chosen crux's too); card and crux borders 3:1 on the ground.
#[test]
fn the_small_layouts_meet_contrast_in_every_theme() {
    let reg = crate::themes::Registry::built_in();
    let mut themes = vec![("default-dark".to_string(), crate::themes::built_in_obsidian(Palette::Dark)), ("default-light".to_string(), crate::themes::built_in_obsidian(Palette::Light))];
    for name in ["obsidian-dark", "obsidian-light", "silicon-rig-dark", "silicon-rig-light"] {
        themes.push((name.to_string(), reg.get(name).unwrap_or_else(|| panic!("{name} installed")).theme.clone().unwrap()));
    }
    let mut failed = Vec::new();
    for (name, t) in &themes {
        let text = [
            ("crux title", t.ink, t.hub),
            ("chosen crux title", t.selected_ink, t.selected),
            ("count line", t.ink2, t.hub),
            ("chosen count line", t.selected_ink2, t.selected),
            ("strip text", t.ink, t.die),
            ("strip rest", t.ink2, t.die),
        ];
        let marks = [("card border", t.cell_edge, t.die), ("crux border", t.hub_edge, t.die), ("waiting crux border", t.new_ink, t.die), ("chosen crux fill", t.selected, t.die), ("empty side border", t.dim, t.die)];
        for (what, a, b) in text {
            let c = contrast(a, b);
            if c < 4.5 {
                failed.push(format!("{name}: {what} {c:.2} < 4.5"));
            }
        }
        for (what, a, b) in marks {
            let c = contrast(a, b);
            if c < 3.0 {
                failed.push(format!("{name}: {what} {c:.2} < 3"));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Review fix (7.6b-3a): a relayout at the same size (an agent poll, Stop
/// or Close in What's running) keeps the wheel's scroll; only a new size
/// or a moved view scrolls the chosen row back into view.
#[test]
fn a_relayout_at_the_same_size_keeps_the_scroll() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = open("relayout-scroll", 560.0, 480.0);
    scene.frame(&gpu, Instant::now());
    for _ in 0..60 {
        scene.cover_wheel_at(0.0, 0.0, 1.0, false);
    }
    scene.frame(&gpu, Instant::now());
    let end = scene.sides_view().unwrap().scroll;
    assert!(end > 0.0, "the fixture scrolls at 560x480");
    for _ in 0..3 {
        scene.relayout();
        scene.frame(&gpu, Instant::now());
        assert_eq!(scene.sides_view().unwrap().scroll, end, "a relayout at the same size keeps the scroll");
    }
    // A reload (an agent run writing a page) keeps it too, its choice whole.
    scene.reload();
    scene.frame(&gpu, Instant::now());
    assert!(scene.sides_open());
    assert_eq!(scene.sides_view().unwrap().scroll, end, "a reload keeps the scroll");
    // A new size still brings the chosen row (crux 1) back into view.
    scene.resize(560.0, 520.0, 1.0);
    scene.frame(&gpu, Instant::now());
    let area = scene.sides_rows_rect();
    let crux = scene.sides_rows()[0].centre;
    assert!(crux.y >= area.y - 0.5 && crux.bottom() <= area.bottom() + 0.5, "after a resize crux 1 {crux:?} shows in {area:?}");
}

/// Review check (7.6b-3a): every layout's least height holds at the text
/// sizes. At the shortest view each layout opens in, at reading 100% and
/// 160% and UI 160%, crux 1's box shows whole, and in compact so does each
/// of its one-line cards, each tall enough for its line of text.
#[test]
fn each_layouts_least_height_holds_at_every_text_size() {
    use crate::scene::sizes::Which;
    // The view's text is UI text (no `Look::reading`): the UI size scales
    // the whole layout with it, and the reading size leaves it alone.
    for (which, reading) in [(Which::Reading, 100), (Which::Reading, 160), (Which::Ui, 160)] {
        for (w, want) in [(2560.0, Size::Large), (1440.0, Size::Compact), (560.0, Size::List)] {
            let (mut scene, _dir) = at(&format!("small-least-{which:?}-{reading}-{}", w as i32), w, 1400.0, Q);
            scene.set_text_size(which, reading);
            let reading = format!("{which:?} {reading}%");
            let min = (100..1400).find(|&h| {
                set_view_h(&mut scene, h as f32);
                scene.sides_size() == Some(want)
            });
            let min = min.unwrap_or_else(|| panic!("{want:?} at {w} wide, reading {reading}: some height takes it")) as f32;
            set_view_h(&mut scene, min);
            scene.toggle_sides(Instant::now());
            assert!(scene.sides_open(), "{want:?} at reading {reading}: B opens at {min} tall: {:?}", scene.said_text());
            // (Opening may lay the window out again: the view's height
            // set once more, and the layout checked to be the one wanted.)
            set_view_h(&mut scene, min);
            assert_eq!(scene.sides_size(), Some(want), "reading {reading}, {min} tall");
            assert_eq!(scene.sides_rect().h, min, "the view is {min} tall");
            let area = scene.sides_rows_rect();
            let whole = |r: Rect| r.y >= area.y - 0.5 && r.bottom() <= area.bottom() + 0.5;
            let crux = scene.sides_rows()[0].centre;
            // (The large layout's least height holds 170 px of rows, by
            // 7.6b-2's design: where its cards stack, crux 1's box sits
            // lower in its row, and the wheel reaches it, as test 15 there.)
            assert!(want == Size::Large || whole(crux), "{want:?} at reading {reading}, {min} tall: crux 1's box {crux:?} whole in {area:?}");
            if want == Size::Compact {
                let line = scene.sd_line_h(LOOK_CARD);
                for c in scene.sides_cards().iter().filter(|c| c.row == 0) {
                    assert!(whole(c.rect), "compact at reading {reading}, {min} tall: card {:?} {:?} whole in {area:?}", c.id, c.rect);
                    assert!(c.rect.h >= line + 4.0, "compact at reading {reading}: card {:?} is {} tall for a {line} px line", c.id, c.rect.h);
                }
            }
        }
    }
}

// ---- 7.6b-3b: no-side pages, and the badges clear of the rows ----

/// The fixture's page under crux 3 with no for or against link to the
/// question (`delve scan` warns `crux-no-side` on it).
const NO_SIDE: &str = "wotf-filings";
const NO_SIDE_TITLE: &str = "Way of the Future's filings list no services before it closed in 2020";

/// The view open on crux 3 (↓ ↓), so its row is in view.
fn on_crux_3(name: &str, w: f32, h: f32) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = open(name, w, h);
    key(&mut scene, &named(NamedKey::ArrowDown));
    key(&mut scene, &named(NamedKey::ArrowDown));
    assert_eq!(scene.sides_view().unwrap().row, 2);
    (scene, dir)
}

/// Test 5: crux 3's no-side page draws as one dotted `no side · TITLE`
/// card inside crux 3's column, under its box, at 2560×1400 and 1440×900,
/// and nothing for it in the Against column; at 560×480 crux 3's count
/// line ends `· 1 no side`.
#[test]
fn a_no_side_page_draws_in_the_crux_column() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0)] {
        let (mut scene, _dir) = on_crux_3(&name("no-side", w, h), w, h);
        let quads = scene.frame(&gpu, Instant::now());
        let crux = scene.sides_rows()[2].centre;
        let cards = scene.sides_cards();
        let mine: Vec<&CardShown> = cards.iter().filter(|c| c.id.as_deref() == Some(NO_SIDE)).collect();
        assert_eq!(mine.len(), 1, "{w}x{h}: drawn once: {cards:?}");
        let c = mine[0];
        assert_eq!((c.row, c.side), (2, Side::Neither), "{w}x{h}");
        assert!(c.rect.x >= crux.x - 0.5 && c.rect.right() <= crux.right() + 0.5, "{w}x{h}: inside crux 3's column {crux:?}: {:?}", c.rect);
        assert!(c.rect.y >= crux.bottom() - 0.5, "{w}x{h}: under crux 3's box {crux:?}: {:?}", c.rect);
        assert!(c.rect.h < 40.0, "{w}x{h}: one line: {:?}", c.rect);
        let dashes = super::tests::outlines_round(&quads, c.rect, scene.scale);
        assert!(dashes.iter().any(|d| *d > 0.0 && *d <= 3.0), "{w}x{h}: its edge is dotted: {dashes:?}");
        assert!(scene.drew_where(|m| m.starts_with("no side · Way of the Future")), "{w}x{h}: says no side · TITLE: {}", super::tests::drawn(&scene));
        assert!(!cards.iter().any(|c| c.row == 2 && c.side == Side::Neither && c.rect.x >= crux.right()), "{w}x{h}: nothing in the Against column");
        // Against's only card on crux 3 is the empty side's.
        let against: Vec<&CardShown> = cards.iter().filter(|c| c.row == 2 && c.rect.x >= crux.right()).collect();
        assert!(against.len() == 1 && against[0].id.is_none(), "{w}x{h}: Against draws only its own (the empty side's): {against:?}");
    }
    let (mut scene, _dir) = on_crux_3("no-side-list", 560.0, 480.0);
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew_where(|m| m == "for 2 · against: no page linked yet · 1 no side"), "560x480: crux 3's count line: {}", super::tests::drawn(&scene));
    assert!(scene.drew_where(|m| m == "for 3 · against 1"), "crux 1's count line has no no-side part");
}

/// Test 6: ← → on crux 3 reach the no-side card after For's (Against has
/// none); the side pane lists it with `no side`; Enter centres its page.
#[test]
fn arrows_reach_the_no_side_card_last() {
    let (mut scene, _dir) = on_crux_3("no-side-keys", 2560.0, 1400.0);
    let mut seen = Vec::new();
    for _ in 0..3 {
        key(&mut scene, &named(NamedKey::ArrowRight));
        seen.push(scene.sides_view().unwrap().card_page().map(|c| c.id.clone()).unwrap_or_default());
    }
    assert_eq!(seen, ["singler", "way-of-the-future", NO_SIDE], "For's, then the no-side page");
    key(&mut scene, &named(NamedKey::ArrowRight));
    assert_eq!(scene.sides_view().unwrap().card, Some(2), "the last stays");
    let words = scene.sides_side_words();
    let on: Vec<&String> = words.iter().filter(|(k, _)| k == "ON").map(|(_, v)| v).collect();
    assert_eq!(on.last().map(|s| s.as_str()), Some(format!("{NO_SIDE_TITLE} · no side · set one on the map").as_str()), "ON THIS CRUX: {on:?}");
    key(&mut scene, &named(NamedKey::Enter));
    assert!(!scene.sides_open());
    assert_eq!(scene.focus, NO_SIDE, "Enter centres the no-side page");
}

/// The badge's box, from where its words are drawn (the box is the words'
/// with 8 px each side and 3 above and below; `draw.rs`).
fn badge_rects(scene: &mut Scene, gpu: &crate::gpu::Gpu, quads: &[Quad]) -> Vec<(&'static str, Rect)> {
    let s = scene.scale;
    let mut out = Vec::new();
    for words in ["MORE BELOW · THE WHEEL", "MORE ABOVE · THE WHEEL"] {
        let shown = scene.text(gpu, &scene.label(words), LOOK_DATA_BOLD);
        for q in quads.iter().filter(|q| q.picture.as_ref().is_some_and(|p| p.bind == shown.picture.bind)) {
            let [x, y, w, h] = q.rect;
            out.push((words, Rect::new(x / s - 8.0, y / s - 3.0, w / s + 16.0, h / s + 6.0)));
        }
    }
    out
}

/// Test 7: at every height the view opens in, at 2560 and 1440 wide,
/// scrolled to the top and to the end, neither badge overlaps a drawn card
/// or crux box.
#[test]
fn the_more_badges_never_cover_a_card_or_crux() {
    let Some(gpu) = gpu() else { return };
    for w in [2560.0, 1440.0] {
        let (mut scene, _dir) = open(&name("badges", w, 1400.0), w, 1400.0);
        let mut found = 0;
        for h in (300..=2400).step_by(2) {
            scene.resize(w, h as f32, 1.0);
            if !scene.sides_open() || scene.sides_size() == Some(Size::List) {
                continue;
            }
            for end in [false, true] {
                scene.cover_wheel_at(0.0, 0.0, if end { 100.0 } else { -100.0 }, false);
                let quads = scene.frame(&gpu, Instant::now());
                let area = scene.sides_rows_rect();
                let plan = scene.sides_layout();
                let drawn: Vec<Rect> = plan.rows.iter().filter(|r| r.shown).flat_map(|r| r.cards.iter().map(|c| c.rect).chain(std::iter::once(r.centre))).collect();
                for (words, b) in badge_rects(&mut scene, &gpu, &quads) {
                    found += 1;
                    // Whole inside the view: room was made for it (review).
                    let v = scene.sides_rect();
                    assert!(b.x >= v.x - 0.5 && b.y >= v.y - 0.5 && b.right() <= v.right() + 0.5 && b.bottom() <= v.bottom() + 0.5, "{w}x{h} (end {end}): {words:?} {b:?} inside the view {v:?}");
                    for d in &drawn {
                        // Only what shows: the part inside the rows' area.
                        let (x0, y0) = (d.x.max(area.x).max(b.x), d.y.max(area.y).max(b.y));
                        let (x1, y1) = (d.right().min(area.right()).min(b.right()), d.bottom().min(area.bottom()).min(b.bottom()));
                        assert!(x1 - x0 <= 0.5 || y1 - y0 <= 0.5, "{w}x{h} (end {end}): {words:?} {b:?} covers {d:?}");
                    }
                }
            }
        }
        assert!(found > 0, "{w}: some height shows a badge");
    }
}

/// The smallest window the compact columns take: by width, then height.
fn smallest_compact() -> (f32, f32) {
    let (mut scene, _dir) = at("smallest-compact", 1440.0, 1400.0, Q);
    let compact = |scene: &Scene| scene.sides_size() == Some(Size::Compact);
    let w = (600..1440).step_by(10).map(|w| w as f32).find(|&w| {
        scene.resize(w, 1400.0, 1.0);
        compact(&scene)
    });
    let w = w.expect("compact below 1440 wide");
    let h = (300..1400).step_by(10).map(|h| h as f32).find(|&h| {
        scene.resize(w, h, 1.0);
        compact(&scene)
    });
    (w, h.expect("compact below 1400 tall"))
}

/// Test 8: a no-side card's title longer than any real one, at the
/// smallest compact window, stays inside the crux column: every quad
/// inside the card, its line ending in "…".
#[test]
fn the_longest_no_side_title_stays_inside_the_crux_column() {
    let Some(gpu) = gpu() else { return };
    let (w, h) = smallest_compact();
    let (mut scene, dir) = at("no-side-longest", w, h, Q);
    let long = (0..40).map(|i| format!("card{i}")).collect::<Vec<_>>().join(" ");
    std::fs::write(dir.join(format!("pages/{NO_SIDE}.md")), format!("---\ntitle: {long}\nkind: claim\n---\nText.\n")).unwrap();
    scene.reload();
    scene.go(Q, Instant::now(), true);
    scene.toggle_sides(Instant::now());
    assert!(scene.sides_open() && scene.sides_size() == Some(Size::Compact), "{w}x{h}: {:?}", scene.said_text());
    key(&mut scene, &named(NamedKey::ArrowDown));
    key(&mut scene, &named(NamedKey::ArrowDown));
    let quads = scene.frame(&gpu, Instant::now());
    let s = scene.scale;
    let crux = scene.sides_rows()[2].centre;
    let c = scene.sides_cards().into_iter().find(|c| c.id.as_deref() == Some(NO_SIDE)).expect("the no-side card");
    assert!(c.rect.x >= crux.x - 0.5 && c.rect.right() <= crux.right() + 0.5, "{w}x{h}: inside the crux column {crux:?}: {:?}", c.rect);
    for q in quads.iter().filter(|q| q.segment.is_none()) {
        let (x, y) = (q.rect[0] / s, q.rect[1] / s);
        if c.rect.contains(x + 0.5, y + 0.5) {
            assert!(x + q.rect[2] / s <= c.rect.right() + 0.5 && y + q.rect[3] / s <= c.rect.bottom() + 0.5, "{w}x{h}: a quad runs out of the card {:?}: {:?}", c.rect, q.rect);
        }
    }
    assert!(scene.drew_where(|m| m.starts_with("no side · card0") && m.ends_with('…')), "{w}x{h}: the line ends in …: {}", super::tests::drawn(&scene));
}

/// The no-side card's colours in every installed theme pair: its line
/// 4.5:1 on its fill, its dotted edge 3:1 on the ground and on its fill.
#[test]
fn the_no_side_card_meets_contrast_in_every_theme() {
    let reg = crate::themes::Registry::built_in();
    let mut themes = vec![("default-dark".to_string(), crate::themes::built_in_obsidian(Palette::Dark)), ("default-light".to_string(), crate::themes::built_in_obsidian(Palette::Light))];
    for name in ["obsidian-dark", "obsidian-light", "silicon-rig-dark", "silicon-rig-light"] {
        themes.push((name.to_string(), reg.get(name).unwrap_or_else(|| panic!("{name} installed")).theme.clone().unwrap()));
    }
    let mut failed = Vec::new();
    for (name, t) in &themes {
        for (what, a, b, least) in [("line", t.ink, t.die_fill, 4.5), ("edge on the ground", t.cell_edge, t.die, 3.0), ("edge on its fill", t.cell_edge, t.die_fill, 3.0)] {
            let c = contrast(a, b);
            if c < least {
                failed.push(format!("{name}: {what} {c:.2} < {least}"));
            }
        }
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
