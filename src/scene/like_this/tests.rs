//! Step 10.1c's tests: where a row sits on the map, the section's states,
//! and the list as drawn at each size (the keys are `app/like_this_tests.rs`).

use super::testlib::{build_index, indexed_scene, like_scene, ROWS};
use super::*;
use delve_render::shared_gpu::test_gpu as gpu;

/// Case 6: where on the map, one case each.
#[test]
fn where_on_the_map_names_each_place() {
    let (scene, _dir) = like_scene("where", 2560.0, 1400.0);
    let g = &scene.graph;
    assert_eq!(where_on_map(g, "claim", "topic"), Where::Parent);
    assert_eq!(where_on_map(g, "claim", "kid"), Where::Child);
    assert_eq!(where_on_map(g, "claim", "jump"), Where::Jump);
    assert_eq!(where_on_map(g, "claim", "sib"), Where::Beside);
    assert_eq!(where_on_map(g, "claim", "two"), Where::TwoSteps);
    assert_eq!(where_on_map(g, "claim", "far"), Where::Far);
    // A jump's far end is two steps (any path of two links).
    assert_eq!(where_on_map(g, "kid", "jump"), Where::TwoSteps);
}

/// Case 7: no index for this library: the section says so, and N still
/// opens it, empty.
#[test]
fn no_index_says_so_and_n_still_opens_it() {
    let (mut scene, _dir) = like_scene("none", 2560.0, 1400.0);
    assert_eq!(scene.like_rect(), None, "no index: no section until N");
    scene.toggle_like();
    assert!(scene.like_has_keys());
    assert!(scene.like_rect().is_some(), "N opens it");
    assert_eq!(scene.like_note().as_deref(), Some("No meaning index for this library yet: run delve index"));
    assert!(scene.like_ids().is_empty());
}

/// Case 8: a page not in the index says so.
#[test]
fn a_page_not_in_the_index_says_so() {
    let (mut scene, dir) = like_scene("unindexed", 2560.0, 1400.0);
    build_index(&dir);
    std::fs::write(dir.join("pages/new.md"), "---\ntitle: New\nparents:\n  - topic\n---\nkw-new\n").unwrap();
    scene.reload();
    scene.go("new", Instant::now(), true);
    assert_eq!(scene.like_note().as_deref(), Some("This page isn't in the meaning index yet: run delve index"));
    assert!(scene.like_ids().is_empty());
}

/// Case 9: a stale index shows its list under a count line, and nothing
/// updates it (its file's bytes don't change).
#[test]
fn a_stale_index_shows_its_list_and_is_never_updated() {
    let (mut scene, dir) = like_scene("stale", 2560.0, 1400.0);
    build_index(&dir);
    let file = delve::local::index_path(&dir, "fake-model");
    let bytes = std::fs::read(&file).unwrap();
    std::fs::write(dir.join("pages/kid.md"), "---\ntitle: Kid\nkind: claim\n---\nkw-kid, and more words now\n").unwrap();
    std::fs::write(dir.join("pages/jump.md"), "---\ntitle: Jump\nkind: claim\n---\nkw-jump, changed\n").unwrap();
    scene.reload();
    scene.relayout();
    scene.toggle_like();
    assert_eq!(scene.like_note().as_deref(), Some("2 pages changed since it was built"));
    assert_eq!(scene.like_ids(), ROWS);
    scene.toggle_like();
    scene.go("kid", Instant::now(), true);
    scene.toggle_like();
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "the index file is untouched");
}

/// Case 10: never the page itself, the root, a list page or a page
/// merging into it.
#[test]
fn the_list_never_names_itself_the_root_a_list_or_a_merging_page() {
    let (scene, _dir) = indexed_scene("never", 2560.0, 1400.0);
    let ids = scene.like_ids();
    assert_eq!(ids, ROWS);
    for gone in ["claim", "library", "to-read", "m"] {
        assert!(!ids.iter().any(|i| i == gone), "{gone} listed");
    }
}

/// The section's quads as `frame` drew them, and its rect.
fn drawn(scene: &mut Scene, gpu: &Gpu) -> (Rect, Vec<Quad>) {
    scene.frame(gpu, Instant::now());
    let r = scene.like_rect().expect("the section shows");
    let quads = scene.like_quads(gpu);
    (r, quads)
}

fn inside(r: Rect, q: &Quad, s: f32) -> bool {
    let [x, y, w, h] = q.rect;
    x >= r.x * s - 1.0 && y >= r.y * s - 1.0 && x + w <= r.right() * s + 1.0 && y + h <= r.bottom() * s + 1.0
}

/// Case 11: at 2560×1400 all 10 rows show, between the text and THIS
/// LINK; the last row's hit rect is inside the section.
#[test]
fn at_2560_all_ten_rows_show() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = indexed_scene("2560", 2560.0, 1400.0);
    scene.toggle_like();
    let (r, quads) = drawn(&mut scene, &gpu);
    let hits = scene.like_hits();
    assert_eq!(hits.iter().map(|(_, i)| *i).collect::<Vec<_>>(), (0..10).collect::<Vec<_>>());
    assert!(hits.iter().all(|(h, _)| h.y >= r.y && h.bottom() <= r.bottom()), "every row inside {r:?}: {hits:?}");
    let desk = scene.layout.desk.expect("THIS LINK");
    assert!(r.bottom() <= desk.y + 0.5 && r.y >= scene.layout.notes.bottom() - 0.5, "between the text and THIS LINK: {r:?}");
    assert!(quads.iter().all(|q| inside(r, q, scene.scale)));
    assert!(scene.drew("LIKE THIS") && !scene.drew("5 far"), "the head, with no far count (Dec 12 2026)");
}

/// Case 11: in a short window (1440×700; at 1440×900 all ten now fit, the
/// list having the text's place) the rows that fit and a `↓ N more` row;
/// ↓ past the last shown scrolls.
#[test]
fn at_1440_by_700_the_rest_scroll() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = indexed_scene("1440", 1440.0, 700.0);
    scene.toggle_like();
    let (r, _) = drawn(&mut scene, &gpu);
    let hits = scene.like_hits();
    let shown = hits.len();
    assert!((1..10).contains(&shown), "some rows, not all: {shown}");
    assert!(scene.drew(&format!("↓ {} more", 10 - shown)), "the more row");
    assert!(hits.last().is_some_and(|(h, _)| h.bottom() <= r.bottom()), "the last row's hit survives clipping");
    let down = Key::Named(winit::keyboard::NamedKey::ArrowDown);
    for _ in 0..shown {
        scene.like_key(&down, false, false, false, Instant::now());
    }
    drawn(&mut scene, &gpu);
    let hits = scene.like_hits();
    assert!(hits.first().is_some_and(|(_, i)| *i > 0), "scrolled: {hits:?}");
    assert!(hits.iter().any(|(_, i)| *i == shown), "the chosen row shows");
}

/// Case 11: at 560×480 there's no side pane: N opens the list in the page
/// text's place, under the map strip.
#[test]
fn at_560_the_list_takes_the_texts_place() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = indexed_scene("560", 560.0, 480.0);
    assert!(scene.layout.side.is_none());
    assert_eq!(scene.like_rect(), None, "closed, the text keeps its place");
    scene.toggle_like();
    let (r, quads) = drawn(&mut scene, &gpu);
    assert!(r.y >= scene.layout.die.bottom() - 0.5, "under the map strip: {r:?}");
    let hits = scene.like_hits();
    assert!(!hits.is_empty());
    assert!(hits.last().is_some_and(|(h, _)| h.bottom() <= r.bottom()), "the last row's hit survives clipping");
    assert!(quads.iter().all(|q| inside(r, q, scene.scale)));
    scene.toggle_like();
    assert_eq!(scene.like_rect(), None, "closed again, the text is back");
}

/// Review 1: THIS LINK on a far row with a title longer than any real
/// one keeps its score: the title is cut to a line, the rest is whole.
#[test]
fn this_link_keeps_the_score_under_a_long_title() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = indexed_scene("desk-long", 1440.0, 900.0);
    let long = "A far page whose title goes on and on, longer than any page in the library has ever been, past the edge of any window at all, and then some more words";
    std::fs::write(dir.join("pages/far.md"), format!("---\ntitle: {long}\nparents:\n  - other\n---\nkw-farone\n")).unwrap();
    scene.reload();
    scene.relayout();
    scene.toggle_like();
    assert_eq!(scene.like_chosen().as_deref(), Some("far"));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew_where(|m| m.contains("Like this 0.95")), "the score is drawn: {}", scene.drawn_text());
    assert!(scene.drew_where(|m| m.starts_with("A far page") && m.ends_with('…')), "the title cut to a line");
    assert!(scene.drew_where(|m| m.starts_with("Like this 0.95 · not linked")), "the score, then where it is: {}", scene.drawn_text());
}

/// Review 2: a stale index in a short window still shows a row while the
/// list is open (the count line counts).
#[test]
fn a_stale_list_in_a_short_window_shows_a_row() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = like_scene("stale-short", 1440.0, 700.0);
    build_index(&dir);
    std::fs::write(dir.join("pages/kid.md"), "---\ntitle: Kid\nkind: claim\n---\nkw-kid, and more words now\n").unwrap();
    scene.reload();
    scene.relayout();
    scene.toggle_like();
    assert!(scene.like_note().is_some_and(|n| n.contains("changed since")));
    drawn(&mut scene, &gpu);
    assert!(!scene.like_hits().is_empty(), "at least one row shows");
}

/// The owner's pick ("Take the text's place"): while the list has the
/// keys it takes the page text's whole place in the side panel, so all 10
/// rows show; closed, the text has its place back.
#[test]
fn open_the_list_takes_the_texts_place_in_the_side_panel() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(2560.0, 1400.0), (1440.0, 900.0)] {
        let (mut scene, _dir) = indexed_scene(&format!("whole-{w}"), w, h);
        let text_top = scene.layout.notes.y;
        scene.toggle_like();
        let (r, _) = drawn(&mut scene, &gpu);
        assert!(scene.layout.notes.h <= 0.5, "{w}: the text gives its place: {:?}", scene.layout.notes);
        assert!((r.y - text_top).abs() <= 0.5, "{w}: from the text's top: {r:?}");
        assert_eq!(scene.like_hits().len(), 10, "{w}: all ten rows");
        scene.toggle_like();
        assert!(scene.layout.notes.h > 50.0, "{w}: closed, the text is back");
    }
}

/// Review 3: rows drawn before the page window took the side panel
/// never catch a click on the main window's map.
#[test]
fn old_rows_never_catch_a_click_once_the_page_window_has_the_panel() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = indexed_scene("page-window", 2560.0, 1400.0);
    scene.toggle_like();
    drawn(&mut scene, &gpu);
    let (row, _) = scene.like_hits()[3];
    scene.open_page_window(500.0, 1200.0, 1.0);
    assert!(scene.page_open());
    let chosen = scene.like.chosen;
    assert!(!scene.like_click(row.x + 5.0, row.y + 5.0), "a main-window point isn't a row now");
    assert_eq!(scene.like.chosen, chosen);
}

/// Review 4: when the centre moves another way (Back) while the list is
/// open, its first row is chosen again, with its card selected. Topic's
/// closest page here is its own child (same words), so its card is lit.
#[test]
fn moving_the_centre_another_way_chooses_the_first_row_again() {
    let (mut scene, dir) = like_scene("moved", 2560.0, 1400.0);
    std::fs::write(dir.join("pages/twin.md"), "---\ntitle: Topic's twin\nparents:\n  - topic\n---\nkw-topic\n").unwrap();
    build_index(&dir);
    scene.reload();
    scene.relayout();
    scene.toggle_like();
    scene.like_choose(3);
    scene.back(Instant::now());
    assert_eq!(scene.focus, "topic");
    scene.relayout();
    assert_eq!(scene.like_chosen().as_deref(), Some("twin"), "the first row: {:?}", scene.like_ids());
    assert!(matches!(scene.selection, Selection::Cell(Group::Children, _)), "its card is selected: {:?}", scene.selection);
}

/// Review round 2: the `↓ N more` row never takes the last slot from a
/// row: two slots under a state line still show one row.
#[test]
fn the_more_row_never_pushes_out_the_last_row() {
    let h = draw::height(2);
    assert_eq!(draw::fits(h, 10, true), 1, "a state line and one row (no more row)");
    assert_eq!(draw::fits(h, 10, false), 1, "one row and the more row");
    assert_eq!(draw::fits(draw::height(1), 10, false), 1, "one slot: the row, no more row");
    assert_eq!(draw::fits(draw::height(3), 2, false), 2, "all fit: no more row");
}

/// Review round 2: in the owner's window size THIS LINK says how far a
/// far row is, whole, on the line after its title.
#[test]
fn this_link_says_how_far_whole_at_2560() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = indexed_scene("desk-2560", 2548.0, 1402.0);
    scene.toggle_like();
    assert_eq!(scene.like_chosen().as_deref(), Some("far"));
    scene.frame(&gpu, Instant::now());
    assert!(scene.drawn_text().contains("Like this 0.95 · not linked · far on the map (over 2 steps)"), "score and distance whole: {}", scene.drawn_text());
}

/// Review 5: with no side panel, a click on the map while the list is
/// open only gives the map the keys: it never lands on the map as laid
/// out after the list closes.
#[test]
fn a_map_click_with_the_list_open_in_a_narrow_window_only_closes_it() {
    let (mut scene, _dir) = indexed_scene("narrow-click", 560.0, 480.0);
    scene.toggle_like();
    let die_open = scene.layout.die;
    scene.toggle_like();
    // A cell that, with the list closed, sits where the open map strip was.
    let spot = scene.layout.groups.iter().flat_map(|g| g.cells.iter().map(|(_, r)| *r)).map(|r| (r.x + r.w / 2.0, r.y + r.h / 2.0)).find(|(x, y)| die_open.contains(*x, *y) && !scene.layout.hub.contains(*x, *y));
    let Some((x, y)) = spot else { panic!("a cell under the strip: {:?}", scene.layout.groups) };
    scene.toggle_like();
    scene.selection = Selection::Center;
    scene.click(x, y, Instant::now());
    assert!(!scene.like.open, "the list gave the keys back");
    assert_eq!(scene.selection, Selection::Center, "the click landed nowhere");
    assert_eq!(scene.focus, "claim");
}

/// Case 12: a title longer than any real one, at 560×480, ends in "…"
/// inside the row, every quad inside the section.
#[test]
fn a_long_title_is_cut_inside_its_row() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = indexed_scene("long", 560.0, 480.0);
    let long = "A far page whose title goes on and on, longer than any page in the library has ever been, past the edge of any window at all";
    std::fs::write(dir.join("pages/far.md"), format!("---\ntitle: {long}\nparents:\n  - other\n---\nkw-farone\n")).unwrap();
    scene.reload();
    scene.relayout();
    scene.toggle_like();
    let (r, quads) = drawn(&mut scene, &gpu);
    assert!(scene.drew_where(|m| m.starts_with("A far page") && m.ends_with('…')), "cut with …");
    assert!(quads.iter().all(|q| inside(r, q, scene.scale)), "every quad inside {r:?}");
}

/// The owner, Dec 12 2026: the page's text keeps a least height to read in,
/// however busy What's running is. Shut, LIKE THIS takes only what's past
/// `TEXT_KEEPS` (or nothing, and N still opens it).
#[test]
fn a_shut_list_leaves_the_text_room_to_read() {
    let Some(gpu) = gpu() else { return };
    for (w, h) in [(2548.0, 1402.0), (2560.0, 1400.0), (1920.0, 1080.0), (1440.0, 900.0), (1440.0, 700.0)] {
        for busy in [false, true] {
            let (mut scene, _dir) = indexed_scene(&format!("keeps-{w}-{h}-{busy}"), w, h);
            if busy {
                scene.shot_busy().unwrap();
            }
            scene.relayout();
            scene.frame(&gpu, Instant::now());
            let text = scene.layout.notes.h;
            let place = text + scene.like_rect().map_or(0.0, |r| r.h);
            assert!(text + 0.5 >= draw::TEXT_KEEPS.min(place), "{w}x{h} busy {busy}: the text keeps {text} of {place}");
            if let Some(r) = scene.like_rect() {
                assert!(r.h >= draw::FOLDED_H - 0.5, "{w}x{h} busy {busy}: at least its head line: {r:?}");
            }
        }
    }
}

/// The owner, Dec 12 2026 ("too busy"): shut, the list is its titles and
/// where each is, at most `SHUT_ROWS` of them: no scores, no boxes, no
/// keys line, the far count gone from the head. Open (N), the scores
/// and the keys come back.
#[test]
fn a_shut_list_is_titles_and_where_only() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = indexed_scene("quiet", 2560.0, 1400.0);
    scene.frame(&gpu, Instant::now());
    let hits = scene.like_hits();
    assert!(!hits.is_empty() && hits.len() <= draw::SHUT_ROWS, "shut: 1 to {} rows: {hits:?}", draw::SHUT_ROWS);
    assert!(scene.drew("Far page") && scene.drew_times("far") >= 1, "a far row says far: {}", scene.drawn_text());
    assert!(!scene.drew("0.95") && !scene.drew("far on the map"), "no score, no long far: {}", scene.drawn_text());
    assert!(!scene.drew("choose one here") && !scene.drew("2 far"), "no keys line, no far count: {}", scene.drawn_text());
    assert!(scene.drew(&format!("↓ {} more", 10 - hits.len())), "the rest are counted: {}", scene.drawn_text());
    scene.toggle_like();
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("0.95"), "open: the scores: {}", scene.drawn_text());
    assert!(scene.drew("Enter goes"), "open: the keys: {}", scene.drawn_text());
}

/// Review (Dec 12 2026): a click on a shut row opens the list in the
/// text's whole place, as N does, laid out again: with a stale index its
/// line and the keys' line fit, and no row is drawn over the keys' line.
#[test]
fn a_click_on_a_shut_row_opens_the_list_in_the_texts_place() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = like_scene("click-shut", 2560.0, 1400.0);
    build_index(&dir);
    std::fs::write(dir.join("pages/kid.md"), "---\ntitle: Kid\nkind: claim\n---\nkw-kid, and more words now\n").unwrap();
    scene.reload();
    scene.relayout();
    scene.frame(&gpu, Instant::now());
    let (row, _) = scene.like_hits()[1];
    assert!(scene.like_click(row.x + 4.0, row.y + row.h / 2.0));
    let (r, quads) = drawn(&mut scene, &gpu);
    assert!(scene.layout.notes.h <= 0.5, "the text gives its place: {:?}", scene.layout.notes);
    assert!(quads.iter().all(|q| inside(r, q, scene.scale)), "every quad inside {r:?}");
    let keys_top = r.bottom() - draw::BOTTOM - draw::FOOT;
    assert!(scene.like_hits().iter().all(|(h, _)| h.bottom() <= keys_top + 0.5), "no row over the keys' line: {:?}", scene.like_hits());
    assert_eq!(scene.like_chosen().as_deref(), Some(ROWS[1]), "the clicked row is chosen");
}

/// Review (Dec 12 2026): a list scrolled while open shows its first rows
/// again once shut (nothing above them is hidden with no sign).
#[test]
fn closing_a_scrolled_list_shows_its_first_rows_shut() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = indexed_scene("scrolled", 1440.0, 1090.0);
    scene.shot_busy().unwrap();
    scene.toggle_like();
    let down = Key::Named(winit::keyboard::NamedKey::ArrowDown);
    for _ in 0..9 {
        scene.like_key(&down, false, false, false, Instant::now());
    }
    drawn(&mut scene, &gpu);
    assert!(scene.like_hits().first().is_some_and(|(_, i)| *i > 0), "open, scrolled past the first row: {:?}", scene.like_hits());
    scene.toggle_like();
    drawn(&mut scene, &gpu);
    assert_eq!(scene.like_hits().first().map(|(_, i)| *i), Some(0), "shut, from the first row: {:?}", scene.like_hits());
}

/// Review (Dec 12 2026): with room for its head line but no row, the shut
/// list folds to the head, which says how many pages it holds.
#[test]
fn a_folded_list_says_how_many_pages_it_holds() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = indexed_scene("folded", 1440.0, 900.0);
    scene.shot_busy().unwrap();
    // The window height where the text's floor leaves only the head line.
    let folded = (560..1800).step_by(2).find(|h| {
        scene.resize(1440.0, *h as f32, 1.0);
        scene.like_rect().is_some_and(|r| (r.h - draw::FOLDED_H).abs() < 0.5)
    });
    assert!(folded.is_some(), "some height folds it");
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("10 pages · N"), "the head: {}", scene.drawn_text());
    assert!(scene.like_hits().is_empty(), "no row");
}

/// The owner, Dec 12 2026: a stale index says how stale in the head while the
/// list is shut (no line of its own); open, the whole sentence is back.
#[test]
fn a_stale_shut_list_says_so_in_its_head() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, dir) = like_scene("stale-head", 2560.0, 1400.0);
    build_index(&dir);
    std::fs::write(dir.join("pages/kid.md"), "---\ntitle: Kid\nkind: claim\n---\nkw-kid, and more words now\n").unwrap();
    scene.reload();
    scene.relayout();
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("1 changed · N"), "the head: {}", scene.drawn_text());
    assert!(!scene.drew("changed since it was built"), "no line of its own: {}", scene.drawn_text());
    scene.toggle_like();
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("1 page changed since it was built"), "open, the sentence: {}", scene.drawn_text());
}
