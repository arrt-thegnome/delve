//! What moves page mode's centre. One test per way: keys through
//! `App::key_in`, what's drawn from `scene.frame()`. Each checks
//! that page mode is still on, its centre is the new page, and the text
//! drawn is the new page's.

use super::page_mode_tests::{ctrl, inside, key_with, named, now, page_app, picture_at, typed};
use super::*;
use crate::plex::Rect;

/// The same claim twice (the agent's copy goes), for Dupes.
const MACY: &str = "Frank Fremont-Smith chaired the Macy conferences on cybernetics from 1946 to 1953 in New York, with Warren McCulloch running the meetings.";

/// 5d's library (Claim with long notes, its links, two siblings), with
/// two pages with an agent's label waiting (Alpha, Golf: the review list's
/// rows; Golf's notes long enough to scroll), a likely duplicate (the Macy
/// pair) and 28 more siblings, so Claim's and Golf's links columns scroll.
/// Page mode opened on Claim with Enter, a frame drawn.
fn opened_at(name: &str, w: f32, h: f32) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = page_app(&format!("c-{name}"), w, h);
    let lines: String = (0..120).map(|i| format!("Golf line {i}, long enough to wrap in the window.\n\n")).collect();
    let pages = [
        ("alpha", "---\ntitle: Alpha\nkind: claim\nlabel: agent: DOCUMENTED\nparents:\n  - topic\n---\nAlpha's text.\n".to_string()),
        ("golf", format!("---\ntitle: Golf\nkind: claim\nlabel: agent: DISPUTED\nparents:\n  - topic\n---\nGolf's text.\n\n{lines}")),
        ("macy-conferences", format!("---\ntitle: The Macy conferences\nkind: claim\n---\n{MACY}\n")),
        ("macy-conference", format!("---\ntitle: Macy conference\nkind: claim\nfrom: agent\n---\n{MACY}\n")),
    ];
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    // Siblings enough that the links column scrolls.
    for i in 0..28 {
        std::fs::write(dir.join(format!("pages/s{i:02}.md")), format!("---\ntitle: Sibling {i:02}\nparents:\n  - topic\n---\nA sibling.\n")).unwrap();
    }
    app.scene.reload();
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "Enter on the centre opens page mode at {w}x{h}: {:?}", app.scene.said_text());
    app.scene.frame(&gpu, now());
    Some((app, dir, gpu))
}

fn opened(name: &str) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    opened_at(name, 2560.0, 1400.0)
}

/// Page mode on, on `id`, with `id`'s title in the middle column's head
/// and `id`'s text drawn in the text's place, after a fresh frame.
fn shows(app: &mut App, gpu: &Gpu, id: &str, what: &str) {
    assert!(app.scene.page_mode_on(), "{what}: page mode stays on: {:?}", app.scene.said_text());
    assert_eq!(app.scene.focus, id, "{what}: the new centre");
    let quads = app.scene.frame(gpu, now());
    assert!(app.scene.page_mode_on(), "{what}: still on after a frame");
    let title = app.scene.thought().title.clone();
    assert!(app.scene.drew(&title), "{what}: the head draws {title}");
    assert_eq!(app.scene.test_notes_page().as_deref(), Some(id), "{what}: the text laid out is {id}'s");
    let (_, column) = app.scene.page_columns().expect("page mode's columns");
    let text = app.scene.text_area();
    let s = app.scene.scale;
    let shown: Vec<Rect> = app.scene.test_piece_rects().into_iter().filter(|r| r.y >= text.y && r.bottom() <= text.bottom() - 20.0).collect();
    assert!(inside(text, column) && !shown.is_empty(), "{what}: text in the middle column");
    assert!(shown.iter().all(|r| inside(*r, text) && picture_at(&quads, *r, s)), "{what}: {id}'s text drawn there");
    assert_eq!(app.scene.layout.hub.w, 0.0, "{what}: no map under it");
}

/// Ctrl+K, the words, Enter on the first result.
fn find(app: &mut App, words: &str) {
    ctrl(app, "k");
    assert!(app.scene.find.as_ref().is_some_and(|f| f.mode == Mode::Go), "Ctrl+K opens Find");
    for c in words.chars() {
        typed(app, &c.to_string());
    }
    named(app, NamedKey::Enter);
    assert!(app.scene.find.is_none(), "Enter on a result closes Find");
}

fn alt(app: &mut App, key: NamedKey) {
    key_with(app, Key::Named(key), None, ModifiersState::ALT);
}

/// History starts fresh on the page it reaches (as the map's does): no
/// link chosen, the links column and the text at their tops.
fn fresh(app: &App, what: &str) {
    assert_eq!(app.scene.selection, Selection::Center, "{what}: no link chosen");
    assert_eq!(app.scene.notes_scroll, 0.0, "{what}: the text at its top");
    assert_eq!(app.scene.test_page_links_scroll(), Some(0.0), "{what}: the links column at its top");
}

/// On the page shown: the text scrolled, and the last link chosen, which
/// scrolls the links column (not the strip under 1180 px), so the next
/// page can show what it kept.
fn stir(app: &mut App, gpu: &Gpu) {
    typed(app, " ");
    assert!(app.scene.notes_scroll > 0.0, "Space scrolls the text");
    let n: usize = Group::ALL.iter().map(|g| app.scene.list(*g).len()).sum();
    for _ in 0..n {
        named(app, NamedKey::ArrowDown);
        app.scene.frame(gpu, now());
    }
    assert_ne!(app.scene.selection, Selection::Center, "a link chosen");
    if app.scene.layout.side.is_some() {
        assert!(app.scene.test_page_links_scroll().unwrap_or(0.0) > 0.0, "the links column scrolled to it");
    }
}

#[test]
fn a_centre_chosen_in_find_keeps_page_mode() {
    let Some((mut app, _dir, gpu)) = opened("find") else { return };
    stir(&mut app, &gpu);
    find(&mut app, "Golf");
    shows(&mut app, &gpu, "golf", "Find");
    fresh(&app, "Find");
}

#[test]
fn a_chat_replys_map_move_keeps_page_mode() {
    let Some((mut app, _dir, gpu)) = opened("chat") else { return };
    ctrl(&mut app, "j");
    assert!(app.scene.side_pane_is_open(crate::scene::SidePane::Chat), "Ctrl+J opens the chat");
    for c in "Take me to Golf".chars() {
        typed(&mut app, &c.to_string());
    }
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.chat_waiting(), "the question went: {:?}", app.scene.said_text());
    app.scene.chat_feed(vec![crate::models::Event::Text("Going there.\nGO golf\n".into()), crate::models::Event::Done { model: "claude/claude-sonnet-5-5".into() }], now());
    assert!(!app.scene.chat_waiting());
    shows(&mut app, &gpu, "golf", "the chat's GO");
    assert!(app.scene.side_pane_is_open(crate::scene::SidePane::Chat), "the chat stays open beside it");
}

#[test]
fn backspace_goes_back_in_page_mode_and_starts_fresh() {
    let Some((mut app, _dir, gpu)) = opened("backspace") else { return };
    stir(&mut app, &gpu);
    find(&mut app, "Golf");
    shows(&mut app, &gpu, "golf", "Find");
    stir(&mut app, &gpu);
    named(&mut app, NamedKey::Backspace);
    shows(&mut app, &gpu, "claim", "Backspace");
    fresh(&app, "Backspace");
}

#[test]
fn alt_right_goes_forward_in_page_mode_and_starts_fresh() {
    let Some((mut app, _dir, gpu)) = opened("forward") else { return };
    find(&mut app, "Golf");
    shows(&mut app, &gpu, "golf", "Find");
    stir(&mut app, &gpu);
    named(&mut app, NamedKey::Backspace);
    shows(&mut app, &gpu, "claim", "Backspace");
    stir(&mut app, &gpu);
    alt(&mut app, NamedKey::ArrowRight);
    shows(&mut app, &gpu, "golf", "Alt+→");
    fresh(&app, "Alt+→");
}

#[test]
fn the_mouses_back_button_keeps_page_mode_and_starts_fresh() {
    let Some((mut app, _dir, gpu)) = opened("mouse-back") else { return };
    find(&mut app, "Golf");
    stir(&mut app, &gpu);
    app.mouse_back();
    shows(&mut app, &gpu, "claim", "the back button");
    fresh(&app, "the back button");
}

#[test]
fn the_mouses_forward_button_keeps_page_mode_and_starts_fresh() {
    let Some((mut app, _dir, gpu)) = opened("mouse-forward") else { return };
    find(&mut app, "Golf");
    app.mouse_back();
    stir(&mut app, &gpu);
    app.mouse_forward();
    shows(&mut app, &gpu, "golf", "the forward button");
    fresh(&app, "the forward button");
}

#[test]
fn a_deep_link_keeps_page_mode() {
    let Some((mut app, _dir, gpu)) = opened("deep-link") else { return };
    // (`delve://page/golf`, and the IPC open from a second `delve`: both
    // reach the window as `AppEvent::DeepLink`, then `apply_deep_link`.)
    let link = delve::deeplink::DeepLink::parse_url("delve://page/golf").expect("a page link");
    app.scene.apply_deep_link(&link, now());
    shows(&mut app, &gpu, "golf", "delve://page/golf");
}

#[test]
fn the_review_lists_arrows_move_page_modes_centre() {
    let Some((mut app, _dir, gpu)) = opened("review") else { return };
    ctrl(&mut app, "r");
    assert!(app.scene.find.as_ref().is_some_and(|f| f.mode == Mode::Review), "Ctrl+R opens the review list");
    // (Alpha's and Golf's labels, then the agent's Macy page waiting for Keep.)
    let pages: Vec<String> = app.scene.review_rows().iter().map(|r| r.page.clone()).collect();
    assert_eq!(pages[..2], ["alpha", "golf"], "the rows waiting");
    named(&mut app, NamedKey::ArrowDown);
    shows(&mut app, &gpu, "golf", "↓ in the review list");
    named(&mut app, NamedKey::ArrowUp);
    shows(&mut app, &gpu, "alpha", "↑ in the review list");
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.find.is_none(), "Esc closes the list");
    shows(&mut app, &gpu, "alpha", "the list closed");
    named(&mut app, NamedKey::Backspace);
    shows(&mut app, &gpu, "claim", "one Backspace back to where the list opened");
}

#[test]
fn the_strays_list_acts_on_page_modes_centre() {
    let Some((mut app, dir, gpu)) = opened("strays") else { return };
    let strays: Vec<String> = crate::health::strays(&crate::graph::load(&dir)).into_iter().map(|n| n.id).collect();
    assert!(strays.len() >= 3, "{strays:?}");
    ctrl(&mut app, "g");
    assert!(app.scene.health_open(), "Ctrl+G opens HEALTH");
    typed(&mut app, "s");
    shows(&mut app, &gpu, &strays[0], "S: the first stray");
    named(&mut app, NamedKey::ArrowDown);
    shows(&mut app, &gpu, &strays[1], "↓: the next stray");
    // F: fine here, written to the page; the centre goes on to the next.
    typed(&mut app, "f");
    assert!(std::fs::read_to_string(dir.join(format!("pages/{}.md", strays[1]))).unwrap().contains("stray: fine"), "F wrote it");
    shows(&mut app, &gpu, &strays[2], "F: on to the next stray");
}

#[test]
fn the_dupes_list_acts_on_page_modes_centre() {
    let Some((mut app, _dir, gpu)) = opened("dupes") else { return };
    ctrl(&mut app, "g");
    typed(&mut app, "d");
    shows(&mut app, &gpu, "macy-conference", "D: the pair's page that goes");
    named(&mut app, NamedKey::Enter);
    assert!(!app.scene.health_open(), "Enter goes there and closes HEALTH");
    shows(&mut app, &gpu, "macy-conference", "Enter on the pair");
}

#[test]
fn a_page_renamed_under_page_mode_stays_open_on_it() {
    let Some((mut app, dir, gpu)) = opened("renamed") else { return };
    // An agent's write: the same page, a new title.
    let path = dir.join("pages/claim.md");
    let text = std::fs::read_to_string(&path).unwrap().replacen("title: Claim\n", "title: Claim, renamed\n", 1);
    std::fs::write(&path, text).unwrap();
    assert!(app.scene.reload_if_changed(), "the folder changed");
    shows(&mut app, &gpu, "claim", "renamed");
    assert!(app.scene.drew("Claim, renamed"), "the head has the new title");
}

#[test]
fn a_page_deleted_under_page_mode_closes_it_saying_why() {
    let Some((mut app, dir, gpu)) = opened("deleted") else { return };
    std::fs::remove_file(dir.join("pages/claim.md")).unwrap();
    assert!(app.scene.reload_if_changed(), "the folder changed");
    assert!(!app.scene.page_mode_on(), "page mode closes");
    let said = app.scene.said_text().unwrap_or_default().to_string();
    assert!(said.starts_with("Page mode closed") && said.contains("gone"), "saying why: {said:?}");
    app.scene.frame(&gpu, now());
    assert!(app.scene.layout.hub.w > 0.0 && app.scene.page_columns().is_none(), "the map shows");
    assert!(app.scene.graph.get(&app.scene.focus).is_some(), "on a page that's there");
}

#[test]
fn under_1180_find_and_backspace_keep_page_mode() {
    let Some((mut app, _dir, gpu)) = opened_at("narrow", 1100.0, 800.0) else { return };
    assert!(app.scene.layout.side.is_none(), "no side panel under 1180 px");
    stir(&mut app, &gpu);
    find(&mut app, "Golf");
    shows(&mut app, &gpu, "golf", "Find at 1100");
    named(&mut app, NamedKey::Backspace);
    shows(&mut app, &gpu, "claim", "Backspace at 1100");
    fresh(&app, "Backspace at 1100");
    let (strip, _) = app.scene.page_columns().unwrap();
    assert!(strip.h <= 40.0, "still the links strip: {strip:?}");
}

#[test]
fn a_click_where_the_map_was_never_moves_the_centre() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = page_app("c-map-click", 2560.0, 1400.0);
    app.scene.frame(&gpu, now());
    // Where the map's hub and cells were, before page mode opened.
    let mut spots: Vec<Rect> = app.scene.layout.groups.iter().flat_map(|g| g.cells.iter().map(|(_, r)| *r)).collect();
    spots.push(app.scene.layout.hub);
    assert!(spots.len() > 3);
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on());
    app.scene.frame(&gpu, now());
    let (links, _) = app.scene.page_columns().unwrap();
    let words = app.scene.test_url_hits();
    let s = app.scene.scale;
    for r in spots {
        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        // (The links column and the text's own links are page mode's.)
        if links.contains(x, y) || words.iter().any(|(w, _)| w.contains(x, y)) {
            continue;
        }
        for _ in 0..2 {
            app.scene.click(x * s, y * s, now());
            app.scene.frame(&gpu, now());
        }
        assert_eq!(app.scene.focus, "claim", "a click at {x},{y} moved nothing");
        assert!(app.scene.page_mode_on());
    }
}

// ---- the other ways the centre moves (after the red commit) ----

#[test]
fn a_pinned_page_in_find_keeps_page_mode() {
    let Some((mut app, dir, gpu)) = opened("pins") else { return };
    app.scene.set_pins_path(dir.join("state/pins"));
    assert!(app.scene.pin_in_memory("golf"));
    ctrl(&mut app, "k");
    // (Ctrl+K with nothing typed: the pins first.)
    named(&mut app, NamedKey::Enter);
    shows(&mut app, &gpu, "golf", "Enter on a pinned page");
}

#[test]
fn the_command_palettes_moves_keep_page_mode() {
    let Some((mut app, _dir, gpu)) = opened("palette") else { return };
    app.run_palette_action("core.level_up", now());
    shows(&mut app, &gpu, "topic", "the palette's level up");
    app.run_palette_action("core.back", now());
    shows(&mut app, &gpu, "claim", "the palette's back");
    app.run_palette_action("core.home", now());
    shows(&mut app, &gpu, crate::graph::ROOT, "the palette's home");
}

#[test]
fn a_click_on_the_depth_line_goes_back_in_page_mode() {
    let Some((mut app, _dir, gpu)) = opened("depth-line") else { return };
    find(&mut app, "Golf");
    app.scene.frame(&gpu, now());
    let r = app.scene.test_depth_line().expect("the depth line, with a page to go back to");
    let s = app.scene.scale;
    app.scene.click((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s, now());
    shows(&mut app, &gpu, "claim", "a click on the depth line");
}

#[test]
fn a_strays_del_goes_on_to_the_next_in_page_mode() {
    let Some((mut app, dir, gpu)) = opened("stray-del") else { return };
    let strays: Vec<String> = crate::health::strays(&crate::graph::load(&dir)).into_iter().map(|n| n.id).collect();
    ctrl(&mut app, "g");
    typed(&mut app, "s");
    named(&mut app, NamedKey::ArrowDown);
    shows(&mut app, &gpu, &strays[1], "↓: the next stray");
    named(&mut app, NamedKey::Delete);
    named(&mut app, NamedKey::Delete);
    assert!(!dir.join(format!("pages/{}.md", strays[1])).exists(), "the second Del archived it");
    shows(&mut app, &gpu, &strays[2], "Del: on to the next stray");
}

#[test]
fn a_right_click_in_page_mode_opens_no_menu_to_go_from() {
    let Some((mut app, _dir, _gpu)) = opened("menu") else { return };
    let rows = app.scene.page_link_rows();
    let (links, text) = app.scene.page_columns().unwrap();
    let s = app.scene.scale;
    for r in rows.iter().map(|(_, r)| *r).chain([links, text]) {
        app.scene.right_click((r.x + r.w / 2.0) * s, (r.y + r.h / 2.0) * s, now());
        assert!(app.scene.menu.is_none(), "no menu at {r:?}");
    }
}

// ---- review (Dec 9 2026): the app's own writes, and Ctrl+Z ----

/// Del twice with strays marked, the centre among them: page mode stays
/// on, going on to a page that's there, and the archive's line shows.
#[test]
fn a_batch_del_with_the_centre_marked_keeps_page_mode() {
    let Some((mut app, dir, gpu)) = opened("batch-del") else { return };
    let strays: Vec<String> = crate::health::strays(&crate::graph::load(&dir)).into_iter().map(|n| n.id).collect();
    ctrl(&mut app, "g");
    typed(&mut app, "s");
    typed(&mut app, " ");
    named(&mut app, NamedKey::ArrowDown);
    typed(&mut app, " ");
    shows(&mut app, &gpu, &strays[1], "the second stray marked, in the centre");
    named(&mut app, NamedKey::Delete);
    named(&mut app, NamedKey::Delete);
    for id in &strays[..2] {
        assert!(!dir.join(format!("pages/{id}.md")).exists(), "the second Del archived {id}");
    }
    let said = app.scene.said_text().unwrap_or_default().to_string();
    assert!(said.starts_with("Archived 2") && !said.contains("Page mode closed"), "the archive's line: {said:?}");
    let focus = app.scene.focus.clone();
    shows(&mut app, &gpu, &focus, "after the batch Del");
}

/// A Ctrl+Z that takes the centre away (undoing the page's add) closes
/// page mode, and the close adds to "Undid: …" rather than hiding it.
#[test]
fn a_ctrl_z_that_takes_the_centre_away_keeps_its_line() {
    let Some((mut app, _dir, gpu)) = opened("undo-add") else { return };
    app.scene.start_add(Some(crate::write::Role::Child));
    for c in "Brandnew".chars() {
        typed(&mut app, &c.to_string());
    }
    named(&mut app, NamedKey::Enter);
    let id = app.scene.selected_id(app.scene.selection).expect("the new child is chosen");
    app.scene.go(&id, now(), true);
    shows(&mut app, &gpu, &id, "on the new page");
    ctrl(&mut app, "z");
    assert!(!app.scene.page_mode_on(), "page mode closes: {:?}", app.scene.said_text());
    let said = app.scene.said_text().unwrap_or_default().to_string();
    assert!(said.starts_with("Undid:") && said.contains("Page mode closed"), "both lines: {said:?}");
}
