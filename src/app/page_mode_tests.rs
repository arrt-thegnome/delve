//! Page mode, the three columns, one test per case: keys through
//! `App::key_in`, what's drawn from `scene.frame()`, at 2560 x 1400 unless
//! the test says otherwise.

use super::*;
use crate::plex::Rect;

/// The test library's Claim with a when, its own label, a link to Kid and
/// to a web page, notes long enough to scroll, and two siblings.
pub(super) fn page_app(name: &str, w: f32, h: f32) -> (App, delve::testdir::TestDir) {
    let (mut app, dir) = app(&format!("pm-{name}"), w, h);
    let lines: String = (0..150).map(|i| format!("Line {i} of the notes, long enough to wrap in the window.\n\n")).collect();
    let claim = format!(
        "---\ntitle: Claim\nkind: claim\nwhen: 1946\nlabel: DISPUTED\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\nsources:\n  - A book.\n---\nSee [[Kid]] and [the archive](https://example.org/archive).\n\n{lines}"
    );
    std::fs::write(dir.join("pages/claim.md"), claim).unwrap();
    std::fs::write(dir.join("pages/sib2.md"), "---\ntitle: Second sibling\nparents:\n  - topic\n---\nAnother.\n").unwrap();
    app.scene.reload();
    (app, dir)
}

pub(super) fn now() -> Instant {
    Instant::now()
}

pub(super) fn key_with(app: &mut App, key: Key, text: Option<&str>, mods: ModifiersState) {
    app.modifiers = mods;
    app.key_in(&key, text);
    app.modifiers = ModifiersState::empty();
}

pub(super) fn named(app: &mut App, key: NamedKey) {
    key_with(app, Key::Named(key), None, ModifiersState::empty());
}

pub(super) fn typed(app: &mut App, c: &str) {
    key_with(app, Key::Character(c.into()), Some(c), ModifiersState::empty());
}

pub(super) fn ctrl(app: &mut App, c: &str) {
    key_with(app, Key::Character(c.into()), None, ModifiersState::CONTROL);
}

pub(super) fn inside(r: Rect, of: Rect) -> bool {
    r.x >= of.x - 0.5 && r.y >= of.y - 0.5 && r.right() <= of.right() + 0.5 && r.bottom() <= of.bottom() + 0.5
}

pub(super) fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

pub(super) fn mid(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// Opens page mode on Claim with Enter, and draws a frame.
pub(super) fn opened(name: &str, w: f32, h: f32) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = page_app(name, w, h);
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "Enter on the centre opens page mode: {:?}", app.scene.said_text());
    app.scene.frame(&gpu, now());
    Some((app, dir, gpu))
}

pub(super) fn order(app: &App) -> Vec<Selection> {
    app.scene.page_link_rows().into_iter().map(|(s, _)| s).collect()
}

/// `words` drawn, in capitals or as a sentence-case look sets labels
/// ("PARENTS" or "Parents"; the test library's look is sentence case).
pub(super) fn drew_label(app: &App, words: &str) -> bool {
    app.scene.drew(words) || app.scene.drew(&crate::looks::sentence_case(words))
}

/// A picture drawn at `r` (logical) in `quads`: the body's text is drawn
/// as pictures, not through the scene's words (`drew` doesn't see it).
pub(super) fn picture_at(quads: &[crate::gpu::Quad], r: Rect, s: f32) -> bool {
    quads.iter().any(|q| q.picture.is_some() && (q.rect[0] - (r.x * s).round()).abs() <= 1.0 && (q.rect[1] - (r.y * s).round()).abs() <= 1.0)
}

#[test]
fn enter_on_the_centre_opens_page_mode_with_the_links_in_groups() {
    let Some((app, _dir, _gpu)) = opened("open", 2560.0, 1400.0) else { return };
    assert_eq!(app.scene.layout.hub.w, 0.0, "the hub isn't laid out, so it isn't drawn");
    assert!(app.scene.layout.groups.iter().all(|g| g.cells.is_empty()), "no map cells");
    let want = vec![
        Selection::Cell(Group::Parents, 0),
        Selection::Cell(Group::Jumps, 0),
        Selection::Cell(Group::Children, 0),
        Selection::Cell(Group::Siblings, 0),
        Selection::Cell(Group::Siblings, 1),
    ];
    assert_eq!(order(&app), want, "every neighbour, PARENTS, JUMPS, CHILDREN, BESIDE IT, in the map's order");
    for words in ["PARENTS", "JUMPS", "CHILDREN", "BESIDE IT", "Topic", "Jump", "Kid", "Sibling", "Second sibling"] {
        assert!(drew_label(&app, words), "the links column draws {words}");
    }
    let (links, _) = app.scene.page_columns().expect("columns");
    assert!(app.scene.page_link_rows().iter().all(|(_, r)| inside(*r, links)), "rows in the links column");
}

#[test]
fn page_mode_opens_with_no_link_selected() {
    let Some((app, _dir, _gpu)) = opened("none-selected", 2560.0, 1400.0) else { return };
    assert_eq!(app.scene.selection, Selection::Center);
}

#[test]
fn down_and_up_move_through_the_list() {
    let Some((mut app, _dir, _gpu)) = opened("arrows", 2560.0, 1400.0) else { return };
    let list = order(&app);
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.selection, list[0], "↓ selects the first link");
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.selection, list[1], "↓ again the next, across groups");
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.selection, list[2]);
    named(&mut app, NamedKey::ArrowUp);
    named(&mut app, NamedKey::ArrowUp);
    assert_eq!(app.scene.selection, list[0]);
    named(&mut app, NamedKey::ArrowUp);
    assert_eq!(app.scene.selection, Selection::Center, "↑ on the first link selects none");
    assert!(app.scene.page_mode_on());
}

#[test]
fn an_empty_group_draws_its_line() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = page_app("empty", 2560.0, 1400.0);
    app.scene.go("kid", now(), true);
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on());
    app.scene.frame(&gpu, now());
    assert!(app.scene.drew("No jumps · Ctrl+← add jump"), "Kid has no jumps");
    assert!(app.scene.drew("No children · Ctrl+↓ add child"), "Kid has no children");
}

#[test]
fn enter_on_a_link_goes_there_and_stays() {
    let Some((mut app, _dir, _gpu)) = opened("enter-link", 2560.0, 1400.0) else { return };
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.selection, Selection::Cell(Group::Jumps, 0));
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.focus, "jump");
    assert!(app.scene.page_mode_on(), "stays in page mode");
    assert_eq!(app.scene.selection, Selection::Center, "with no link selected");
}

#[test]
fn esc_selects_none_then_closes() {
    let Some((mut app, _dir, gpu)) = opened("esc", 2560.0, 1400.0) else { return };
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Escape);
    assert_eq!(app.scene.selection, Selection::Center);
    assert!(app.scene.page_mode_on(), "the first Esc selects none");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.page_mode_on(), "the second closes page mode");
    app.scene.frame(&gpu, now());
    assert!(app.scene.layout.hub.w > 0.0 && app.scene.layout.groups.iter().any(|g| !g.cells.is_empty()), "the map draws as before");
    assert_eq!(app.scene.selection, Selection::Center);
}

#[test]
fn back_and_levels_stay_in_page_mode() {
    let Some((mut app, _dir, _gpu)) = opened("back", 2560.0, 1400.0) else { return };
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.focus, "kid");
    named(&mut app, NamedKey::Backspace);
    assert_eq!(app.scene.focus, "claim", "Backspace goes back");
    assert!(app.scene.page_mode_on());
    app.scene.go("kid", now(), true);
    key_with(&mut app, Key::Named(NamedKey::ArrowLeft), None, ModifiersState::ALT);
    assert_eq!(app.scene.focus, "claim", "Alt+← goes back");
    assert!(app.scene.page_mode_on());
    typed(&mut app, "-");
    assert_eq!(app.scene.focus, "topic", "- goes up a level");
    assert!(app.scene.page_mode_on());
    typed(&mut app, "=");
    assert_eq!(app.scene.focus, "claim", "= goes down again");
    assert!(app.scene.page_mode_on());
}

#[test]
fn t_and_l_open_their_view_in_page_modes_place() {
    let Some((mut app, dir, gpu)) = opened("views", 2560.0, 1400.0) else { return };
    typed(&mut app, "t");
    assert!(app.scene.cover_open(), "T opens the timeline: {:?}", app.scene.said_text());
    assert!(!app.scene.page_mode_on(), "closing page mode");
    typed(&mut app, "t");
    assert!(!app.scene.cover_open());
    app.scene.frame(&gpu, now());
    assert!(!app.scene.page_mode_on() && app.scene.layout.hub.w > 0.0, "closing the view shows the map");
    // (L needs an influence line: Claim led to Kid, in Kid's own words.)
    let claim = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap().replacen("  - kid\n", "  - kid | influence | own-words | 1\n", 1);
    std::fs::write(dir.join("pages/claim.md"), claim).unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on());
    typed(&mut app, "l");
    assert!(app.scene.cover_open(), "L opens the lineage: {:?}", app.scene.said_text());
    assert!(!app.scene.page_mode_on(), "in page mode's place, closing it");
}

#[cfg(feature = "explainer")]
#[test]
fn enter_on_a_video_page_still_plays_it() {
    let (mut app, dir) = page_app("video", 2560.0, 1400.0);
    let sheet = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/explainers/consilience/consilience.json");
    let video = format!("---\ntitle: \"Video: explain-consilience\"\nkind: work\nformat: video\npiece: explain-consilience\nsheet: {}\nparents:\n  - topic\n---\nThe explainer.\n", sheet.display());
    std::fs::write(dir.join("pages/video.md"), video).unwrap();
    app.scene.reload();
    app.scene.videos_dir = dir.join("videos");
    app.scene.go("video", now(), true);
    assert!(app.scene.playable_sheet().is_some());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.player.is_some(), "Enter plays the video");
    assert!(!app.scene.page_mode_on(), "page mode doesn't open there");
}

#[test]
fn the_text_draws_in_the_middle_column() {
    let Some((app, _dir, _gpu)) = opened("middle", 2560.0, 1400.0) else { return };
    let (links, text) = app.scene.page_columns().expect("columns");
    assert!(text.x >= links.right(), "the text column is right of the links");
    let (bx, bw) = app.scene.test_body_column();
    assert!(bw <= 700.0 + 0.5, "at most NOTES_MAX_W wide: {bw}");
    assert!(bx >= text.x && bx + bw <= text.right(), "inside the column");
    let (left, right) = (bx - text.x, text.right() - (bx + bw));
    assert!((left - right).abs() <= 2.0, "centred: {left} left, {right} right");
    let notes = app.scene.layout.notes;
    let shown: Vec<Rect> = app.scene.test_piece_rects().into_iter().filter(|r| r.y < text.bottom() && r.bottom() > text.y).collect();
    assert!(!shown.is_empty());
    assert!(shown.iter().all(|r| r.x >= text.x && r.right() <= text.right() + 1.0), "the body's words in the middle column");
    assert!(shown.iter().all(|r| !overlaps(*r, notes)), "none of the body in the side panel");
}

#[test]
fn the_middle_column_starts_with_kind_title_and_meta() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = page_app("head", 2560.0, 1400.0);
    // (A title that isn't the kind's word, so the kind's two places count.)
    let page = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap().replacen("title: Claim", "title: The bridge held", 1);
    std::fs::write(dir.join("pages/claim.md"), page).unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "{:?}", app.scene.said_text());
    app.scene.frame(&gpu, now());
    for words in ["CLAIM", "The bridge held", "1946", "DISPUTED", "1 source"] {
        assert!(drew_label(&app, words), "the middle column's top has {words}");
    }
    let kind = app.scene.drew_times("CLAIM") + app.scene.drew_times(&crate::looks::sentence_case("CLAIM"));
    assert!(kind >= 2, "the kind in the middle column's head and in the side panel's heading: drawn {kind} times");
    let head = app.scene.layout.head.expect("a side panel heading");
    let side = app.scene.layout.side.expect("the side panel");
    assert!(head.x >= side.x - 1.0 && head.right() <= side.right() + 1.0, "the heading is the side panel's: {head:?} in {side:?}");
    assert!(head.h <= 48.0, "the heading is one line: {}", head.h);
}

#[test]
fn a_long_title_draws_whole_in_the_middle() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = page_app("long-title", 2560.0, 1400.0);
    let title = "A title long enough that the side panel's heading would cut it short, so the notes would repeat it as a heading line";
    std::fs::write(dir.join("pages/claim.md"), format!("---\ntitle: {title}\nkind: claim\nparents:\n  - topic\n---\nBody.\n")).unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    app.scene.frame(&gpu, now());
    assert!(app.scene.layout.head.expect("heading").h <= 48.0, "still one line");
    // The whole title, over its lines (each line a piece of it), and not a
    // "## title" in the body.
    assert!(app.scene.drew("A title long enough"), "the title's first words");
    assert!(app.scene.drew("heading line"), "and its last, uncut");
}

#[test]
fn tab_gives_the_text_the_keys() {
    let Some((mut app, _dir, _gpu)) = opened("tab", 2560.0, 1400.0) else { return };
    named(&mut app, NamedKey::Tab);
    assert!(app.scene.notes_have_keys(), "Tab gives the text the keys");
    named(&mut app, NamedKey::ArrowRight);
    let hints = app.scene.test_mode_hints().map(|(_, h)| h).unwrap_or_default();
    assert!(hints.contains("Enter go there"), "→ outlines the first link: {hints}");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.notes_have_keys() && app.scene.page_mode_on(), "Esc gives the keys back to the list");
    // (Tab again: the first link is still outlined.)
    named(&mut app, NamedKey::Tab);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.focus, "kid", "Enter on a link goes there");
    assert!(app.scene.page_mode_on(), "and stays in page mode");
}

#[test]
fn space_page_down_and_alt_arrows_scroll_the_text() {
    let Some((mut app, _dir, _gpu)) = opened("scroll", 2560.0, 1400.0) else { return };
    assert_eq!(app.scene.notes_scroll, 0.0);
    typed(&mut app, " ");
    let a = app.scene.notes_scroll;
    assert!(a > 0.0, "Space scrolls");
    named(&mut app, NamedKey::PageDown);
    let b = app.scene.notes_scroll;
    assert!(b > a, "PgDn scrolls");
    key_with(&mut app, Key::Named(NamedKey::ArrowDown), None, ModifiersState::ALT);
    let c = app.scene.notes_scroll;
    assert!(c > b, "Alt+↓ scrolls");
    key_with(&mut app, Key::Named(NamedKey::ArrowUp), None, ModifiersState::ALT);
    assert!(app.scene.notes_scroll < c, "Alt+↑ scrolls back: {} from {c}", app.scene.notes_scroll);
    assert!(app.scene.page_mode_on());
    let (_, text) = app.scene.page_columns().unwrap();
    assert!(b - a <= text.h, "a page is the text column's, not the side panel's");
}

#[test]
fn a_drag_in_the_middle_selects_and_ctrl_c_copies() {
    let Some((mut app, _dir, gpu)) = opened("drag", 2560.0, 1400.0) else { return };
    let (_, text) = app.scene.page_columns().unwrap();
    let piece = app.scene.test_piece_rects().into_iter().find(|r| r.y > text.y + 40.0 && r.bottom() < text.bottom()).expect("a piece in view");
    let s = app.scene.scale;
    assert!(app.scene.text_mouse_down((piece.x + 2.0) * s, (piece.y + piece.h / 2.0) * s, now()), "a press in the middle text starts a selection");
    app.scene.text_mouse_drag((piece.right() - 2.0) * s, (piece.y + piece.h / 2.0) * s);
    app.scene.text_mouse_up();
    app.scene.frame(&gpu, now());
    ctrl(&mut app, "c");
    let copied = app.scene.copied.clone().unwrap_or_default();
    assert!(copied.contains("Line") || copied.contains("See"), "Ctrl+C copies it: {copied:?}");
}

/// Step 7.7b-3b: with HEALTH open beside it, the
/// middle text still selects by drag and Ctrl+C copies it (HEALTH takes
/// every other key); with no selection Ctrl+C stays HEALTH's.
#[test]
fn with_health_open_a_drag_in_the_middle_selects_and_ctrl_c_copies() {
    let Some((mut app, _dir, gpu)) = opened("drag-health", 2560.0, 1400.0) else { return };
    ctrl(&mut app, "g");
    app.scene.frame(&gpu, now());
    assert!(app.scene.side_pane_is_open(scene::SidePane::Health), "HEALTH opens beside the text");
    ctrl(&mut app, "c");
    assert!(app.scene.copied.is_none(), "no selection: nothing copied");
    let (_, text) = app.scene.page_columns().unwrap();
    let piece = app.scene.test_piece_rects().into_iter().find(|r| r.y > text.y + 40.0 && r.bottom() < text.bottom()).expect("a piece in view");
    let s = app.scene.scale;
    assert!(app.scene.text_mouse_down((piece.x + 2.0) * s, (piece.y + piece.h / 2.0) * s, now()), "a press in the middle text starts a selection");
    app.scene.text_mouse_drag((piece.right() - 2.0) * s, (piece.y + piece.h / 2.0) * s);
    app.scene.text_mouse_up();
    app.scene.frame(&gpu, now());
    ctrl(&mut app, "c");
    // (HEALTH's chosen row took the map to its page: its text is copied.)
    let copied = app.scene.copied.clone().unwrap_or_default();
    let page = app.scene.graph.get(&app.scene.focus).and_then(|t| t.path.clone()).map(|p| std::fs::read_to_string(p).unwrap()).unwrap_or_default();
    assert!(!copied.trim().is_empty() && page.contains(copied.trim()), "Ctrl+C copies the dragged words of {}: {copied:?}", app.scene.focus);
    assert!(app.scene.side_pane_is_open(scene::SidePane::Health), "HEALTH stays open");
}

/// Step 7.7b-3b's review: a text box in the side panel with the keys
/// (the chat's) copies its own selection with Ctrl+C, even with a page
/// text selection left in the middle column.
#[test]
fn a_side_panel_box_copies_its_own_selection_over_the_page_texts() {
    let Some((mut app, _dir, gpu)) = opened("drag-chat", 2560.0, 1400.0) else { return };
    let (_, text) = app.scene.page_columns().unwrap();
    let piece = app.scene.test_piece_rects().into_iter().find(|r| r.y > text.y + 40.0 && r.bottom() < text.bottom()).expect("a piece in view");
    let s = app.scene.scale;
    assert!(app.scene.text_mouse_down((piece.x + 2.0) * s, (piece.y + piece.h / 2.0) * s, now()));
    app.scene.text_mouse_drag((piece.right() - 2.0) * s, (piece.y + piece.h / 2.0) * s);
    app.scene.text_mouse_up();
    ctrl(&mut app, "j");
    assert!(app.scene.side_pane_is_open(scene::SidePane::Chat), "Ctrl+J opens the chat");
    app.scene.frame(&gpu, now());
    for c in "harbour".chars() {
        typed(&mut app, &c.to_string());
    }
    key_with(&mut app, Key::Named(NamedKey::Home), None, ModifiersState::SHIFT);
    assert_eq!(app.scene.chat.as_ref().unwrap().input.selected_text(), Some("harbour"), "the box's words selected");
    ctrl(&mut app, "c");
    assert_eq!(app.scene.copied.as_deref(), Some("harbour"), "the box copies its own");
}

#[test]
fn a_click_on_a_url_in_the_middle_opens_it() {
    let Some((mut app, _dir, _gpu)) = opened("url", 2560.0, 1400.0) else { return };
    let (_, text) = app.scene.page_columns().unwrap();
    let (r, url) = app.scene.test_url_hits().into_iter().find(|(_, u)| u.starts_with("https:")).expect("the archive link is drawn");
    assert!(inside(r, text), "in the middle column");
    let (x, y) = mid(r);
    let s = app.scene.scale;
    app.scene.click(x * s, y * s, now());
    assert_eq!(app.scene.take_open_url().as_deref(), Some(url.as_str()));
}

#[test]
fn the_scrollbar_cue_draws_at_the_middle_columns_edge() {
    let Some((mut app, _dir, gpu)) = opened("cue", 2560.0, 1400.0) else { return };
    let (_, text) = app.scene.page_columns().unwrap();
    let s = app.scene.scale;
    let quads = app.scene.frame(&gpu, now());
    let cue = quads.iter().any(|q| {
        let [x, y, w, h] = q.rect;
        q.picture.is_none() && w > 0.0 && w <= 10.0 * s && h >= 20.0 * s && x >= (text.right() - 16.0) * s && x + w <= text.right() * s + 1.0 && y >= text.y * s - 1.0 && y + h <= text.bottom() * s + 1.0
    });
    assert!(cue, "a thin bar at the text column's right edge");
}

#[test]
fn ctrl_e_writes_in_place_and_returns_to_reading() {
    let Some((mut app, _dir, gpu)) = opened("write", 2560.0, 1400.0) else { return };
    let before = app.scene.test_body_column();
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some(), "Ctrl+E writes: {:?}", app.scene.said_text());
    assert!(app.scene.page_mode_on());
    app.scene.frame(&gpu, now());
    assert_eq!(app.scene.test_body_column(), before, "in place, in the middle column");
    assert!(app.scene.drew("PROPERTIES"), "Properties stays in the side panel");
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.edit.is_none(), "Esc saves");
    assert!(app.scene.page_mode_on(), "back to reading in page mode");
    assert_eq!(app.scene.test_mode_hints().map(|(t, _)| t), Some("PAGE"));
}

#[test]
fn properties_draws_in_the_side_panel_and_the_list_keeps_the_keys() {
    let Some((mut app, _dir, _gpu)) = opened("props", 2560.0, 1400.0) else { return };
    assert!(app.scene.drew("PROPERTIES"));
    let r = app.scene.test_props_rect().expect("Properties drawn");
    assert!(inside(r, app.scene.layout.notes), "in the side panel's notes place");
    assert!(!app.scene.props_active(), "the list keeps the keys");
    let first = order(&app)[0];
    named(&mut app, NamedKey::ArrowDown);
    assert_eq!(app.scene.selection, first, "↓ moves the link selection");
}

#[test]
fn ctrl_i_gives_properties_the_keys_and_esc_gives_them_back() {
    let Some((mut app, _dir, gpu)) = opened("ctrl-i", 2560.0, 1400.0) else { return };
    ctrl(&mut app, "i");
    assert!(app.scene.props_active(), "Ctrl+I gives Properties the keys");
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.props_active() && app.scene.props_open(), "Esc gives them back, and Properties stays");
    assert!(app.scene.page_mode_on());
    app.scene.frame(&gpu, now());
    assert!(app.scene.drew("PROPERTIES"));
    // On the map, Ctrl+I toggles as today.
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.page_mode_on());
    assert!(!app.scene.props_open(), "closing page mode closes what it opened");
    ctrl(&mut app, "i");
    assert!(app.scene.props_open());
    ctrl(&mut app, "i");
    assert!(!app.scene.props_open());
}

#[test]
fn on_the_root_page_the_side_panel_says_why_not_properties() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = page_app("root", 2560.0, 1400.0);
    app.scene.go(crate::graph::ROOT, now(), true);
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "page mode opens on the root page");
    app.scene.frame(&gpu, now());
    assert!(app.scene.drew("is the root page (README)"), "Properties' refusal words in the notes place");
}

#[test]
fn this_link_and_whats_running_draw_as_today() {
    let Some((mut app, _dir, gpu)) = opened("desk", 2560.0, 1400.0) else { return };
    assert!(app.scene.drew("Select a cell"), "This link with none selected");
    assert!(drew_label(&app, "WHAT'S RUNNING"), "What's running");
    named(&mut app, NamedKey::ArrowDown);
    app.scene.frame(&gpu, now());
    assert!(drew_label(&app, "THIS LINK · PARENT") && app.scene.drew("Ctrl+L label"), "This link for the selected parent");
    assert!(drew_label(&app, "WHAT'S RUNNING"));
}

#[test]
fn a_click_selects_a_link_and_a_second_goes_there() {
    let Some((mut app, _dir, gpu)) = opened("click", 2560.0, 1400.0) else { return };
    let (sel, r) = app.scene.page_link_rows()[1];
    let (x, y) = mid(r);
    let s = app.scene.scale;
    app.scene.click(x * s, y * s, now());
    assert_eq!(app.scene.selection, sel, "a click selects");
    assert_eq!(app.scene.focus, "claim");
    app.scene.frame(&gpu, now());
    let r = app.scene.page_link_rows().into_iter().find(|(s, _)| *s == sel).expect("still drawn").1;
    let (x, y) = mid(r);
    app.scene.click(x * s, y * s, now());
    assert_eq!(app.scene.focus, "jump", "a click on the selected link goes there");
    assert!(app.scene.page_mode_on());
}

#[test]
fn a_busy_page_scrolls_the_links_to_keep_the_selection_in_view() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = page_app("busy", 1180.0, 700.0);
    for i in 0..28 {
        std::fs::write(dir.join(format!("pages/s{i:02}.md")), format!("---\ntitle: Sibling {i:02}\nparents:\n  - topic\n---\nA sibling.\n")).unwrap();
    }
    let long: String = "Long ".repeat(60);
    std::fs::write(dir.join("pages/zz.md"), format!("---\ntitle: {long}end\nparents:\n  - topic\n---\nLong.\n")).unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "{:?}", app.scene.said_text());
    app.scene.frame(&gpu, now());
    // (Counted from the lists: rows out of view aren't drawn.)
    let n: usize = Group::ALL.iter().map(|g| app.scene.list(*g).len()).sum();
    assert!(n > 25, "{n} links");
    for _ in 0..n + 2 {
        named(&mut app, NamedKey::ArrowDown);
        app.scene.frame(&gpu, now());
    }
    let last = Selection::Cell(Group::Siblings, app.scene.list(Group::Siblings).len() - 1);
    assert_eq!(app.scene.selection, last, "the last link can be selected");
    let clip = app.scene.page_links_clip().expect("the column's clip");
    let r = app.scene.page_link_rows().into_iter().find(|(s, _)| *s == last).expect("drawn").1;
    // (A row's hit is cut to the clip: one scrolled to be whole ends above
    // the clip's foot, by the margin kept under the selection.)
    assert!(inside(r, clip) && r.bottom() + 4.0 <= clip.bottom() && r.y >= clip.y + 4.0, "the last link drawn whole, inside the column's clip: {r:?} in {clip:?}");
    // The long title's row: scrolled to, its title on two lines ending in "…".
    let zz = app.scene.list(Group::Siblings).iter().position(|n| n.id == "zz").expect("the long sibling");
    while app.scene.selection != Selection::Cell(Group::Siblings, zz) {
        named(&mut app, NamedKey::ArrowUp);
        app.scene.frame(&gpu, now());
    }
    assert!(!app.scene.drew(&format!("{long}end")), "the long title isn't drawn whole");
    assert!(app.scene.drew_where(|m| m.starts_with("Long Long") && m.ends_with('…')), "its second line ends in …");
}

#[test]
fn ctrl_j_opens_the_chat_over_properties_and_the_text_stays() {
    let Some((mut app, _dir, gpu)) = opened("chat", 2560.0, 1400.0) else { return };
    key_with(&mut app, Key::Character("j".into()), None, ModifiersState::CONTROL);
    assert!(app.scene.side_pane_is_open(crate::scene::SidePane::Chat));
    let quads = app.scene.frame(&gpu, now());
    assert!(!app.scene.drew("PROPERTIES"), "the chat has the notes place");
    let (_, text) = app.scene.page_columns().unwrap();
    let s = app.scene.scale;
    let shown: Vec<Rect> = app.scene.test_piece_rects().into_iter().filter(|r| r.y >= text.y && r.bottom() <= text.bottom() - 20.0).collect();
    assert!(!shown.is_empty() && shown.iter().all(|r| picture_at(&quads, *r, s)), "the middle text stays");
    assert!(app.scene.page_mode_on());
    app.scene.toggle_chat();
    app.scene.frame(&gpu, now());
    assert!(app.scene.drew("PROPERTIES"), "closing the chat shows Properties again");
}

#[test]
fn the_top_bar_keeps_its_controls() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = page_app("top", 2560.0, 1400.0);
    app.scene.frame(&gpu, now());
    let on_map: Vec<bool> = ["FIND", "REVIEW", "LENS"].iter().map(|w| drew_label(&app, w)).collect();
    named(&mut app, NamedKey::Enter);
    app.scene.frame(&gpu, now());
    let in_page: Vec<bool> = ["FIND", "REVIEW", "LENS"].iter().map(|w| drew_label(&app, w)).collect();
    assert_eq!(on_map, in_page, "Lens, Find and Review drawn as on the map");
    assert!(drew_label(&app, "FIND"));
    assert!(drew_label(&app, "PAGE"), "the top bar's mode word");
}

#[test]
fn the_bar_says_page_and_keeps_the_maps_banks() {
    let Some((app, _dir, _gpu)) = opened("bar", 2560.0, 1400.0) else { return };
    let (tag, hints) = app.scene.test_mode_hints().expect("a mode line");
    assert_eq!(tag, "PAGE");
    assert!(hints.contains("choose a link") && hints.contains("Esc"), "{hints}");
    let tags: Vec<String> = app.scene.bar_shown().iter().map(|g| g.tag.clone()).collect();
    assert!(tags.iter().any(|t| t == "MOVE"), "the map's banks: {tags:?}");
    assert!(app.scene.bar_is_map(), "typing a map key is a map key");
}

// (Polish 5e lifted the three refusals, under 1180 px, the page window
// and the side panel hidden: `page_mode_panes_tests.rs` has what page
// mode does there.)

#[test]
fn the_hidden_map_gives_no_ripple_hand_menu_or_tip() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = page_app("hidden-map", 2560.0, 1400.0);
    app.scene.frame(&gpu, now());
    let mut spots: Vec<Rect> = app.scene.layout.groups.iter().flat_map(|g| g.cells.iter().map(|(_, r)| *r)).collect();
    spots.push(app.scene.layout.hub);
    named(&mut app, NamedKey::Enter);
    app.scene.frame(&gpu, now());
    assert!(!app.scene.test_ripple_on(), "no ripple in page mode");
    let rows: Vec<Rect> = app.scene.page_link_rows().into_iter().map(|(_, r)| r).collect();
    let s = app.scene.scale;
    for spot in spots {
        let (x, y) = mid(spot);
        if rows.iter().any(|r| r.contains(x, y)) {
            continue;
        }
        app.scene.point_at(x * s, y * s);
        app.scene.frame(&gpu, now());
        assert!(app.scene.test_tip().is_none(), "no tooltip from a hidden cell at {spot:?}");
        assert!(!app.scene.pointing(x * s, y * s) || app.scene.test_url_hits().iter().any(|(r, _)| r.contains(x, y)), "no hand over a hidden cell at {spot:?}");
        app.scene.right_click(x * s, y * s, now());
        assert!(app.scene.menu.is_none(), "no menu from a hidden cell at {spot:?}");
    }
}

/// The walk (Dec 9 2026): with the text or Properties holding the keys in
/// page mode, the bar says Esc goes back to the list, not the map or closes.
#[test]
fn the_bar_says_esc_goes_back_to_the_list() {
    let Some((mut app, _dir, gpu)) = opened("esc-words", 2560.0, 1400.0) else { return };
    named(&mut app, NamedKey::Tab);
    let (tag, hints) = app.scene.test_mode_hints().expect("a mode line");
    assert_eq!(tag, "NOTES");
    assert!(hints.contains("the list") && !hints.contains("the map"), "the text's line: {hints}");
    named(&mut app, NamedKey::Escape);
    ctrl(&mut app, "i");
    let (tag, hints) = app.scene.test_mode_hints().expect("a mode line");
    assert_eq!(tag, "PROPERTIES");
    assert!(hints.contains("Esc back to the list") && !hints.contains("Esc closes"), "Properties' line: {hints}");
    app.scene.frame(&gpu, now());
    // (The opening toast's "Page mode · Esc closes" is right: from the list
    // Esc closes page mode.)
    let closes = app.scene.test_drawn_with("Esc closes · Enter saves");
    assert!(closes.is_empty(), "nor Properties' heading: {closes:?}");
    let heading = app.scene.test_drawn_with("Ctrl+I / Esc");
    assert!(heading.iter().any(|h| h.contains("Esc to the list")), "Properties' heading says where Esc goes: {heading:?}");
}

/// Page mode's words read 4.5:1 and its marks 3:1, in both palettes.
#[test]
fn page_modes_words_and_marks_read_in_both_palettes() {
    for t in [crate::theme::Theme::dark(), crate::theme::Theme::light()] {
        let list = crate::scene::page_mode::contrasts(&t);
        assert!(list.len() >= 30, "every ink is checked");
        let low: Vec<String> = list.iter().filter(|(_, r, need)| r < need).map(|(what, r, need)| format!("{what}: {r:.2} < {need}")).collect();
        assert!(low.is_empty(), "{:?}: {low:#?}", t.palette);
    }
}

// ---- The first build's known gaps (Dec 9 2026: each test-first) ----

/// Gap 1: writing in page mode, the frame is round the text only, under
/// the kind, title and meta line.
#[test]
fn the_writing_frame_starts_under_the_head() {
    let Some((mut app, _dir, gpu)) = opened("write-frame", 2560.0, 1400.0) else { return };
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some());
    // At the text's start (Ctrl+E puts the caret at its end).
    key_with(&mut app, Key::Named(NamedKey::Home), None, ModifiersState::CONTROL);
    assert_eq!(app.scene.notes_scroll, 0.0, "Ctrl+Home scrolls to the start");
    app.scene.frame(&gpu, now());
    let head = app.scene.test_page_head().expect("the head");
    assert!(head.h > 0.0, "the head is drawn while writing");
    let frame = app.scene.test_edit_frame();
    assert!(frame.y >= head.bottom(), "the frame {frame:?} starts under the head {head:?}");
    let (_, text) = app.scene.page_columns().unwrap();
    assert!(frame.bottom() <= text.bottom(), "and ends in the column");
}

/// Gap 2: `--notes-keys link` in page mode under a tall head: the link
/// shows outlined, whole, under the head and in the text column.
#[test]
fn the_notes_keys_shot_shows_its_link_under_a_tall_head() {
    let Some(gpu) = gpu() else { return };
    let (mut app, dir) = page_app("tall-head", 1180.0, 700.0);
    let title = "A very long title ".repeat(24);
    let before: String = (0..30).map(|i| format!("Line {i} of the notes.\n\n")).collect();
    let after: String = (30..130).map(|i| format!("Line {i} of the notes.\n\n")).collect();
    std::fs::write(dir.join("pages/claim.md"), format!("---\ntitle: {title}\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\n---\n{before}See [[Kid]].\n\n{after}")).unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on(), "{:?}", app.scene.said_text());
    app.scene.frame(&gpu, now());
    app.scene.shot_notes_keys("link", now()).expect("the link outlined");
    app.scene.frame(&gpu, now());
    let r = app.scene.test_outlined().expect("outlined");
    let head = app.scene.test_page_head().expect("the head");
    let (_, text) = app.scene.page_columns().unwrap();
    assert!(r.y >= head.bottom() && r.bottom() <= text.bottom() - 8.0, "the link {r:?} whole, under the head {head:?}, in {text:?}");
    // The shot's lead: 40 px under the text's first line where it shows
    // (under the head, or the column's top where the head is gone).
    let top = head.bottom().max(text.y) + 22.0;
    assert!(r.y <= top + 40.5, "the link {r:?} 40 px under the text's top {top}, not further");
}

/// Gap 3: a click on the text takes the keys back from Properties.
#[test]
fn a_click_on_the_text_takes_the_keys_back_from_properties() {
    let Some((mut app, _dir, _gpu)) = opened("click-text", 2560.0, 1400.0) else { return };
    ctrl(&mut app, "i");
    assert!(app.scene.props_active(), "Ctrl+I gave Properties the keys");
    let (_, text) = app.scene.page_columns().unwrap();
    let piece = app.scene.test_piece_rects().into_iter().find(|r| r.y > text.y + 300.0 && r.bottom() < text.bottom()).expect("a line in view");
    let (x, y) = mid(piece);
    let s = app.scene.scale;
    app.scene.click(x * s, y * s, now());
    assert!(!app.scene.props_active(), "a click on the text takes the keys back");
    assert!(app.scene.notes_have_keys(), "the text has them");
    named(&mut app, NamedKey::Escape);
    assert!(app.scene.page_mode_on() && app.scene.props_open(), "Esc gives them to the list; Properties stays");
}

/// Gap 4: Properties' × in page mode closes it for the rest of page mode
/// (another page doesn't bring it back); Ctrl+I opens it again, and the
/// next page mode opens it as ever.
#[test]
fn the_cross_on_properties_closes_it_for_the_rest_of_page_mode() {
    let Some((mut app, _dir, gpu)) = opened("props-x", 2560.0, 1400.0) else { return };
    let cross = app.scene.test_props_close().expect("Properties' ×");
    let (x, y) = mid(cross);
    let s = app.scene.scale;
    app.scene.click(x * s, y * s, now());
    assert!(!app.scene.props_open(), "× closes Properties");
    app.scene.frame(&gpu, now());
    assert!(app.scene.drew("Ctrl+I opens Properties"), "the side panel says how to get it back");
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::ArrowDown);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.focus, "jump");
    app.scene.frame(&gpu, now());
    assert!(!app.scene.props_open(), "it stays closed on the next page");
    ctrl(&mut app, "i");
    assert!(app.scene.props_open() && app.scene.props_active(), "Ctrl+I opens it, with the keys");
    named(&mut app, NamedKey::Escape);
    named(&mut app, NamedKey::Escape);
    assert!(!app.scene.page_mode_on() && !app.scene.props_open());
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on() && app.scene.props_open(), "the next page mode opens it as ever");
}

/// Gap 5: the top bar's PAGE word sits after the depth line, as mock-up A
/// ("DELVE · 3 levels in · Backspace back to … · PAGE").
#[test]
fn the_page_word_sits_after_the_depth_line() {
    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = page_app("word", 2560.0, 1400.0);
    app.scene.go("topic", now(), true);
    app.scene.go("claim", now(), true);
    app.scene.frame(&gpu, now());
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on());
    app.scene.frame(&gpu, now());
    let word = app.scene.test_page_word().expect("PAGE drawn");
    let depth = app.scene.test_depth_line().expect("the depth line, with a page to go back to");
    assert!(word.x >= depth.right(), "PAGE {word:?} after the depth line {depth:?}");
}

/// Gap 6: the middle column's kind, title and meta line stay put while
/// the text scrolls under them.
#[test]
fn the_head_stays_while_the_text_scrolls() {
    let Some((mut app, _dir, gpu)) = opened("head-stays", 2560.0, 1400.0) else { return };
    let head = app.scene.test_page_head().expect("the head");
    typed(&mut app, " ");
    assert!(app.scene.notes_scroll > 0.0, "Space scrolled");
    let quads = app.scene.frame(&gpu, now());
    assert_eq!(app.scene.test_page_head(), Some(head), "the kind, title and meta line stay put");
    let s = app.scene.scale;
    // What shows of each picture: its box cut at its clip (the GPU's cut).
    let head_px = Rect::new(head.x * s, head.y * s, head.w * s, head.h * s);
    let over: Vec<[f32; 4]> = quads
        .iter()
        .filter(|q| q.picture.is_some() && app.scene.test_piece_rects().iter().any(|r| picture_at(std::slice::from_ref(*q), *r, s)))
        .filter_map(|q| {
            let [x, y, w, h] = q.rect;
            let [_, cy, _, ch] = q.clip.unwrap_or([x, y, w, h]);
            let (top, bottom) = (y.max(cy), (y + h).min(cy + ch));
            (bottom > top && overlaps(Rect::new(x, top, w, bottom - top), head_px)).then_some(q.rect)
        })
        .collect();
    assert!(over.is_empty(), "no body text shows over the head: {over:?}");
}

// ---- the review's findings (Dec 9 2026) ----

/// Properties left open under the chat takes no clicks: its × and its
/// Kind chips from the last frame it was drawn are dead, and the page's
/// kind isn't written.
#[test]
fn properties_under_the_chat_takes_no_clicks() {
    let Some((mut app, dir, gpu)) = opened("props-under", 2560.0, 1400.0) else { return };
    let cross = app.scene.test_props_close().expect("Properties' ×");
    let chip = app.scene.test_props_kind_chips().last().copied().expect("a Kind chip");
    let before = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    key_with(&mut app, Key::Character("j".into()), None, ModifiersState::CONTROL);
    app.scene.frame(&gpu, now());
    assert!(app.scene.props_open(), "Properties stays open under the chat");
    let s = app.scene.scale;
    for r in [chip, cross] {
        let (x, y) = mid(r);
        app.scene.click(x * s, y * s, now());
        app.scene.frame(&gpu, now());
    }
    let after = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    assert!(after == before, "no kind written through the chat: {:?}", after.lines().find(|l| l.starts_with("kind:")));
    assert!(app.scene.props_open(), "its × under the chat isn't pressed");
    app.scene.toggle_chat();
    app.scene.frame(&gpu, now());
    assert!(app.scene.drew("PROPERTIES"), "closing the chat shows it again");
}

/// Ctrl+I with the chat over Properties says so, and the list keeps the keys.
#[test]
fn ctrl_i_under_the_chat_says_what_covers_properties() {
    let Some((mut app, _dir, gpu)) = opened("props-ctrl-i", 2560.0, 1400.0) else { return };
    key_with(&mut app, Key::Character("j".into()), None, ModifiersState::CONTROL);
    app.scene.frame(&gpu, now());
    ctrl(&mut app, "i");
    assert!(app.scene.side_pane_is_open(crate::scene::SidePane::Chat), "the chat stays");
    assert!(!app.scene.props_active(), "Properties doesn't take the keys unseen");
    assert!(app.scene.said_text().is_some_and(|s| s.contains("the chat")), "{:?}", app.scene.said_text());
}

/// Review 2: a press in a Properties field gives Properties the keys, as a
/// press on the text gives them back: typed letters and a dictated commit
/// go in the field, not to the map's keys (L would open the lineage).
#[test]
fn a_click_in_a_properties_field_gives_it_the_keys() {
    let Some((mut app, _dir, gpu)) = opened("props-field", 2560.0, 1400.0) else { return };
    let field = app.scene.test_props_where().expect("the Where field");
    let (x, y) = mid(field);
    let s = app.scene.scale;
    app.scene.input_mouse_down(x * s, y * s);
    app.scene.input_mouse_up();
    app.scene.click(x * s, y * s, now());
    assert!(app.scene.props_active(), "the press gave Properties the keys");
    typed(&mut app, "l");
    app.ime_commit("ondon");
    assert!(!app.scene.cover_open() && app.scene.page_mode_on(), "L didn't open the lineage: {:?}", app.scene.said_text());
    assert_eq!(app.scene.test_props_where_text().as_deref(), Some("london"));
    app.scene.frame(&gpu, now());
    assert!(!app.scene.bar_is_map(), "the bar is Properties', not the PAGE line");
}

/// Review 2: writing and Properties together. A press on Properties ends
/// the writing first (saved, so the chip's own write isn't taken for a
/// change on disk), and Ctrl+I does the same.
#[test]
fn a_press_on_properties_while_writing_saves_the_writing_first() {
    let Some((mut app, dir, gpu)) = opened("props-write", 2560.0, 1400.0) else { return };
    ctrl(&mut app, "e");
    assert!(app.scene.edit.is_some(), "writing: {:?}", app.scene.said_text());
    typed(&mut app, "Q");
    app.scene.frame(&gpu, now());
    let chip = app.scene.test_props_kind_chips().last().copied().expect("a Kind chip");
    let (x, y) = mid(chip);
    let s = app.scene.scale;
    // (A real click: press, release, click.)
    app.scene.input_mouse_down(x * s, y * s);
    app.scene.input_mouse_up();
    app.scene.click(x * s, y * s, now());
    assert!(app.scene.edit.is_none(), "the writing ended");
    let page = std::fs::read_to_string(dir.join("pages/claim.md")).unwrap();
    assert!(page.contains('Q'), "the writing was saved");
    assert!(!page.contains("kind: claim"), "the chip's kind was written too");
    assert!(!app.scene.said_text().is_some_and(|w| w.contains("changed on disk")), "{:?}", app.scene.said_text());
    // Ctrl+I while writing: the writing ends, Properties has the keys.
    ctrl(&mut app, "e");
    typed(&mut app, "R");
    ctrl(&mut app, "i");
    assert!(app.scene.edit.is_none() && app.scene.props_active(), "Ctrl+I ended the writing and took the keys");
    assert!(std::fs::read_to_string(dir.join("pages/claim.md")).unwrap().contains('R'));
}

/// Review 3: a click on Properties while writing tries the save once. When
/// it can't work (here the page's file can't be read), writing stays open with
/// the text, as after one Esc; the copy outside the library is the
/// writer's second Esc, not the click's release.
#[test]
fn one_click_on_properties_tries_a_failing_save_once() {
    let Some((mut app, dir, gpu)) = opened("props-fail", 2560.0, 1400.0) else { return };
    ctrl(&mut app, "e");
    typed(&mut app, "Q");
    app.scene.frame(&gpu, now());
    let chip = app.scene.test_props_kind_chips().last().copied().expect("a Kind chip");
    use std::os::unix::fs::PermissionsExt;
    let page = dir.join("pages/claim.md");
    std::fs::set_permissions(&page, std::fs::Permissions::from_mode(0o000)).unwrap();
    let (x, y) = mid(chip);
    let s = app.scene.scale;
    app.scene.input_mouse_down(x * s, y * s);
    app.scene.input_mouse_up();
    app.scene.click(x * s, y * s, now());
    let (open, said) = (app.scene.edit.is_some(), app.scene.said_text().map(str::to_string));
    std::fs::set_permissions(&page, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(open, "writing stays open, its text kept: {said:?}");
    assert!(said.as_deref().is_some_and(|w| w.contains("Not saved")), "{said:?}");
}

// ---- `[text](id.md)` page links drawn as links (polish 3c) ----

/// The test library with Claim's text linking Kid by its file name only,
/// drawn once on the map.
fn page_link_app(name: &str) -> Option<(App, delve::testdir::TestDir, Gpu)> {
    let gpu = gpu()?;
    let (mut app, dir) = app(&format!("pm-{name}"), 2560.0, 1400.0);
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nSee [kid.md](kid.md) for more.\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, now());
    Some((app, dir, gpu))
}

#[test]
fn page_mode_draws_a_page_link_as_a_link() {
    let Some((mut app, _dir, gpu)) = page_link_app("page-link") else { return };
    named(&mut app, NamedKey::Enter);
    assert!(app.scene.page_mode_on());
    app.scene.frame(&gpu, now());
    let (_, text) = app.scene.page_columns().expect("columns");
    let (r, _) = app.scene.test_url_hits().into_iter().find(|(_, id)| id == "kid").expect("the page link to Kid is drawn as a link");
    assert!(inside(r, text), "in the middle column");
    let (x, y) = mid(r);
    let s = app.scene.scale;
    app.scene.click(x * s, y * s, now());
    assert_eq!(app.scene.focus, "kid", "a click on it goes to its page");
}

#[test]
fn the_reading_pane_steps_to_a_page_link() {
    let Some((mut app, _dir, _gpu)) = page_link_app("reading-page-link") else { return };
    named(&mut app, NamedKey::Tab);
    assert!(app.scene.notes_have_keys(), "Tab gives the notes the keys");
    named(&mut app, NamedKey::ArrowRight);
    named(&mut app, NamedKey::Enter);
    assert_eq!(app.scene.focus, "kid", "→ outlines the page link and Enter goes there");
}
