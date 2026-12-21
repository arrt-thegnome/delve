//! Icons in the right-click menu and the command palette: drawn from each
//! row's action (`action_icons.rs`) in the Default look, in the row's own ink, 28 px before the words; Silicon rig
//! draws exactly as before.

use std::time::Instant;

use delve::actions::CoreAction;
use delve_render::shared_gpu::test_gpu as gpu;

use super::*;
use crate::looks::Style;
use crate::scene::text_input::TextInput;
use crate::theme::{Palette, Rgb, Theme};

/// The icon's square and the room it takes before the words (Default).
const ICON: f32 = 18.0;
const ROOM: f32 = 28.0;
/// From a menu row's left to its icon (and, without one, its words).
const MENU_IN: f32 = 12.0;
/// From the palette's left to a row's icon (and, without one, its label).
const PALETTE_IN: f32 = 20.0;

/// Every palette row that draws an icon ("copy" takes Copy title's).
const WITH_ICON: [&str; 28] = [
    "core.quit",
    "core.toggle_page_window",
    "core.toggle_palette",
    "core.reading_size_up",
    "core.reading_size_down",
    "core.toggle_runs",
    "core.toggle_settings",
    "core.toggle_health",
    "core.open_find",
    "core.open_review",
    "core.open_lens",
    "core.agent",
    "core.delete",
    "core.rename",
    "core.label",
    "core.write",
    "core.hold",
    "core.add",
    "core.undo",
    "core.back",
    "core.forward",
    "core.level_up",
    "core.level_down",
    "core.home",
    "core.toggle_pin",
    "core.open_link",
    "core.open_link_browser",
    "core.toggle_properties",
];

/// Later actions with no icon of their own: all blank.
const NEW_SINCE: [&str; 10] = [
    "core.launch_fresh",
    "core.library_hub",
    "core.toggle_like_this",
    "core.toggle_files",
    "core.toggle_pdf_cover",
    "core.truth_rules",
    "core.import_references",
    "core.look_up_work",
    "core.set_as_home",
    "core.drop_held",
];

fn scene(name: &str, style: Style, palette: Palette) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = crate::scene::caps::test_scene(name, 2548.0, 1402.0);
    scene.set_style(style);
    scene.set_palette(palette);
    (scene, dir)
}

fn is(q: &Quad, rgb: Rgb) -> bool {
    (0..3).all(|i| (q.tint[i] - rgb[i] as f32 / 255.0).abs() < 0.004)
}

/// The shapes (not words) drawn inside the icon square at `x` in `row`.
fn icon_quads(quads: &[Quad], x: f32, row: Rect) -> Vec<Quad> {
    let (top, bottom) = (row.y + (row.h - ICON) / 2.0 - 1.5, row.y + (row.h + ICON) / 2.0 + 1.5);
    quads
        .iter()
        .filter(|q| q.picture.is_none() && q.rect[0] >= x - 1.5 && q.rect[0] + q.rect[2] <= x + ICON + 1.5 && q.rect[1] >= top && q.rect[1] + q.rect[3] <= bottom)
        .cloned()
        .collect()
}

/// An icon's quads from its square's middle: two icons draw the same shape
/// when these match.
fn shape(quads: &[Quad], x: f32, row: Rect) -> Vec<[f32; 4]> {
    let (cx, cy) = (x + ICON / 2.0, row.y + row.h / 2.0);
    icon_quads(quads, x, row).iter().map(|q| [q.rect[0] - cx, q.rect[1] - cy, q.rect[2], q.rect[3]]).collect()
}

fn same_shape(a: &[[f32; 4]], b: &[[f32; 4]]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (0..4).all(|i| (p[i] - q[i]).abs() < 0.75))
}

/// The left of the leftmost words in `row`.
fn words_x(quads: &[Quad], row: Rect) -> f32 {
    quads
        .iter()
        .filter(|q| q.picture.is_some() && q.rect[1] >= row.y - 1.0 && q.rect[1] < row.bottom() && q.rect[0] >= row.x && q.rect[0] < row.right())
        .map(|q| q.rect[0])
        .fold(f32::MAX, f32::min)
}

/// The open menu's quads, its rows and their rects.
fn menu_drawn(scene: &mut Scene, gpu: &Gpu, what: &str) -> (Vec<Quad>, Vec<Row>, Vec<Rect>) {
    scene.menu = None;
    scene.shot_menu(what, Instant::now()).unwrap_or_else(|e| panic!("{what}: {e}"));
    let quads = scene.menu_quads(gpu);
    let rows = scene.menu_rows();
    let rects = scene.menu_placed().expect("placed").rows;
    (quads, rows, rects)
}

/// The palette for `query`, scrolled to `scroll`: its quads, its box, and
/// each drawn row's rect and action.
fn palette_drawn(scene: &mut Scene, gpu: &Gpu, query: &str, chosen: usize, scroll: usize) -> (Vec<Quad>, Rect, Vec<(Rect, String)>) {
    scene.found.clear();
    let mut input = TextInput::new();
    input.set_text(query);
    let (quads, _, _) = scene.commands_quads(gpu, &mut input, chosen, scroll);
    (quads, scene.find_box.expect("palette box"), scene.found.clone())
}

/// Every palette row, drawn once (scrolled through), with the box: (quads,
/// box, row rect, action, dimmed).
fn every_palette_row(scene: &mut Scene, gpu: &Gpu) -> Vec<(Vec<Quad>, Rect, Rect, String, bool)> {
    let rows = scene.command_rows("");
    let fit = scene.commands_fit();
    let mut out: Vec<(Vec<Quad>, Rect, Rect, String, bool)> = Vec::new();
    let mut first = 0;
    while first < rows.len() {
        let (quads, b, found) = palette_drawn(scene, gpu, "", usize::MAX, first);
        for (r, id) in found {
            if !out.iter().any(|o| o.3 == id) {
                let dim = rows.iter().find(|c| c.id == id).is_some_and(|c| c.dimmed);
                out.push((quads.clone(), b, r, id, dim));
            }
        }
        first += fit;
    }
    assert_eq!(out.len(), rows.len(), "every palette row drawn");
    out
}

/// Each action the mapping gives an icon draws it in its palette row, in
/// the label's ink; every blank row (each of `NEW_SINCE` among them) draws
/// none, and its label still starts after the empty column.
#[test]
fn palette_rows_draw_their_icon_and_blank_rows_draw_none() {
    let Some(gpu) = gpu() else { return };
    for palette in [Palette::Dark, Palette::Light] {
        let (mut scene, _dir) = scene("icons-palette", Style::Default, palette);
        let t = scene.theme.clone();
        for (quads, b, r, id, dim) in every_palette_row(&mut scene, &gpu) {
            let icon = icon_quads(&quads, b.x + PALETTE_IN, r);
            let ink = if dim { t.fg_dim } else { t.fg };
            if WITH_ICON.contains(&id.as_str()) {
                assert!(!icon.is_empty(), "{palette:?} {id}: draws its icon");
                assert!(icon.iter().all(|q| is(q, ink)), "{palette:?} {id}: the icon in the label's ink");
            } else {
                assert!(icon.is_empty(), "{palette:?} {id}: blank, draws no icon");
            }
            if NEW_SINCE.contains(&id.as_str()) {
                assert!(icon.is_empty(), "{id} has no icon of its own: blank");
            }
            let x = words_x(&quads, r);
            assert!((x - (b.x + PALETTE_IN + ROOM)).abs() < 1.0, "{palette:?} {id}: label at the column's right ({x})");
        }
    }
}

/// The chosen palette row's icon takes the chosen label's ink.
#[test]
fn the_chosen_palette_rows_icon_is_bright() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("icons-palette-lit", Style::Default, Palette::Dark);
    let t = scene.theme.clone();
    let (quads, b, found) = palette_drawn(&mut scene, &gpu, "quit", 0, 0);
    let (r, id) = &found[0];
    assert_eq!(id, "core.quit");
    let icon = icon_quads(&quads, b.x + PALETTE_IN, *r);
    assert!(!icon.is_empty() && icon.iter().all(|q| is(q, t.fg_bright)), "the chosen row's icon in fg_bright");
}

/// No two palette actions draw the same icon (each row once, scrolled
/// through), but the two link rows: the same link, read here or in the
/// browser (10.10b-1d).
#[test]
fn no_two_palette_actions_draw_the_same_icon() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("icons-unique", Style::Default, Palette::Dark);
    let shapes: Vec<(String, Vec<[f32; 4]>)> = every_palette_row(&mut scene, &gpu)
        .into_iter()
        .map(|(quads, b, r, id, _)| (id, shape(&quads, b.x + PALETTE_IN, r)))
        .filter(|(_, s)| !s.is_empty())
        .collect();
    assert_eq!(shapes.len(), WITH_ICON.len());
    for (i, (a, sa)) in shapes.iter().enumerate() {
        for (b, sb) in &shapes[i + 1..] {
            let links = [a.as_str(), b.as_str()] == ["core.open_link", "core.open_link_browser"] || [b.as_str(), a.as_str()] == ["core.open_link", "core.open_link_browser"];
            assert_eq!(same_shape(sa, sb), links, "{a} and {b}: the same icon only for the two link rows");
        }
    }
}

/// The card menu draws unlink, go there, tag and copy, the hub menu copy,
/// sliders and archive, in the row's ink: ink at rest and on the lit row,
/// dim on a grey sibling row. Open file and Set as Home are blank. The
/// words move right by the column.
#[test]
fn the_menus_draw_their_icons_in_the_rows_ink() {
    let Some(gpu) = gpu() else { return };
    for palette in [Palette::Dark, Palette::Light] {
        let (mut scene, _dir) = scene("icons-menu", Style::Default, palette);
        let t = scene.theme.clone();
        for what in ["card", "hub", "sibling"] {
            let (quads, rows, rects) = menu_drawn(&mut scene, &gpu, what);
            for (i, (row, r)) in rows.iter().zip(&rects).enumerate() {
                let icon = icon_quads(&quads, r.x + MENU_IN, *r);
                let blank = matches!(row.item, Item::OpenFile | Item::SetHome);
                assert_eq!(icon.is_empty(), blank, "{palette:?} {what} {:?}: icon drawn unless blank", row.item);
                let ink = if row.why.is_some() { t.dim } else { t.ink };
                assert!(icon.iter().all(|q| is(q, ink)), "{palette:?} {what} {:?} (row {i}): the icon in the row's ink", row.item);
                let x = words_x(&quads, *r);
                assert!((x - (r.x + MENU_IN + ROOM)).abs() < 1.0, "{palette:?} {what} {:?}: words after the column ({x})", row.item);
            }
        }
        // A grey sibling row's icon is dim.
        let (_, rows, _) = menu_drawn(&mut scene, &gpu, "sibling");
        assert!(rows.iter().any(|r| r.item == Item::Unlink && r.why.is_some()), "the sibling's Unlink is grey");
    }
}

/// An action has one icon everywhere: the palette's label, edit
/// properties and copy rows draw the menu's Set label, Edit properties and
/// Copy title icons; the menu's four card icons and three hub icons differ.
#[test]
fn an_action_and_its_menu_row_share_one_icon() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("icons-shared", Style::Default, Palette::Dark);
    let menu_shape = |scene: &mut Scene, what: &str, item: Item| {
        let (quads, rows, rects) = menu_drawn(scene, &gpu, what);
        let at = rows.iter().position(|r| r.item == item).unwrap_or_else(|| panic!("{what} has {item:?}"));
        shape(&quads, rects[at].x + MENU_IN, rects[at])
    };
    let palette_shape = |scene: &mut Scene, id: &str| {
        scene.menu = None;
        let label = CoreAction::from_id(id).map(|a| a.label()).unwrap_or_default();
        let (quads, b, found) = palette_drawn(scene, &gpu, label, usize::MAX, 0);
        let (r, _) = found.iter().find(|(_, f)| f == id).unwrap_or_else(|| panic!("{id} found by '{label}'"));
        shape(&quads, b.x + PALETTE_IN, *r)
    };
    let card: Vec<_> = [Item::Unlink, Item::Go, Item::Label, Item::Copy].into_iter().map(|i| menu_shape(&mut scene, "card", i)).collect();
    let hub: Vec<_> = [Item::Copy, Item::Properties, Item::Archive].into_iter().map(|i| menu_shape(&mut scene, "hub", i)).collect();
    for (i, a) in card.iter().enumerate() {
        assert!(!a.is_empty());
        for b in &card[i + 1..] {
            assert!(!same_shape(a, b), "two card rows draw the same icon");
        }
    }
    assert!(same_shape(&card[3], &hub[0]), "Copy title is one icon on a card and the hub");
    assert!(!same_shape(&hub[1], &hub[2]) && !same_shape(&hub[0], &hub[2]));
    assert!(same_shape(&palette_shape(&mut scene, "core.label"), &card[2]), "label = Set label");
    assert!(same_shape(&palette_shape(&mut scene, "core.hold"), &card[3]), "copy = Copy title");
    assert!(same_shape(&palette_shape(&mut scene, "core.toggle_properties"), &hub[1]), "edit properties = Edit properties");
    // No other palette action draws a menu row's icon.
    for (quads, b, r, id, _) in every_palette_row(&mut scene, &gpu) {
        if matches!(id.as_str(), "core.label" | "core.hold" | "core.toggle_properties" | "core.delete") {
            continue;
        }
        let s = shape(&quads, b.x + PALETTE_IN, r);
        for m in card.iter().chain(&hub) {
            assert!(s.is_empty() || !same_shape(&s, m), "{id} draws a menu row's icon");
        }
    }
}

/// The palette's Del row follows the bar: "archive" with the archive box
/// on the hub, "unlink" with the broken chain when a card is chosen; each
/// word finds it in its state.
#[test]
fn the_palettes_del_row_follows_the_bar() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("icons-del", Style::Default, Palette::Dark);
    let menu_shape = |scene: &mut Scene, what: &str, item: Item| {
        let (quads, rows, rects) = menu_drawn(scene, &gpu, what);
        let at = rows.iter().position(|r| r.item == item).expect("row");
        scene.menu = None;
        shape(&quads, rects[at].x + MENU_IN, rects[at])
    };
    let archive = menu_shape(&mut scene, "hub", Item::Archive);
    let unlink = menu_shape(&mut scene, "card", Item::Unlink);

    // The hub.
    scene.select_centre();
    let row = scene.command_rows("archive").into_iter().find(|r| r.id == "core.delete").expect("'archive' finds Del on the hub");
    assert_eq!(row.label, "archive");
    let (quads, b, found) = palette_drawn(&mut scene, &gpu, "archive", usize::MAX, 0);
    let (r, _) = found.iter().find(|(_, id)| id == "core.delete").expect("drawn");
    assert!(same_shape(&shape(&quads, b.x + PALETTE_IN, *r), &archive), "the archive box on the hub");

    // A card chosen.
    scene.selection = scene.shot_card().expect("a card");
    let row = scene.command_rows("unlink").into_iter().find(|r| r.id == "core.delete").expect("'unlink' finds Del with a card chosen");
    assert_eq!(row.label, "unlink");
    assert_eq!(scene.command_rows("unlink").first().map(|r| r.id.as_str()), Some("core.delete"), "and ranks it first");
    let (quads, b, found) = palette_drawn(&mut scene, &gpu, "unlink", usize::MAX, 0);
    let (r, _) = found.iter().find(|(_, id)| id == "core.delete").expect("drawn");
    assert!(same_shape(&shape(&quads, b.x + PALETTE_IN, *r), &unlink), "the broken chain with a card chosen");
}

/// Silicon rig draws the menus and the palette as before: no icon, the
/// words where they were.
#[test]
fn silicon_rig_draws_no_icons_and_moves_no_words() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = scene("icons-rig", Style::SiliconRig, Palette::Dark);
    for what in ["card", "hub", "sibling"] {
        let (quads, rows, rects) = menu_drawn(&mut scene, &gpu, what);
        for (row, r) in rows.iter().zip(&rects) {
            assert!(icon_quads(&quads, r.x + MENU_IN, *r).is_empty(), "{what} {:?}: no icon", row.item);
            assert!((words_x(&quads, *r) - (r.x + MENU_IN)).abs() < 1.0, "{what} {:?}: words unmoved", row.item);
        }
    }
    scene.menu = None;
    for (quads, b, r, id, _) in every_palette_row(&mut scene, &gpu) {
        assert!(icon_quads(&quads, b.x + PALETTE_IN, r).is_empty(), "{id}: no icon");
        assert!((words_x(&quads, r) - (b.x + PALETTE_IN)).abs() < 1.0, "{id}: label unmoved");
    }
}

/// Every ink an icon takes clears 3:1 on the menu's bench and the lit
/// row's raised, in both Obsidian palettes.
#[test]
fn icon_inks_clear_three_to_one() {
    for palette in [Palette::Dark, Palette::Light] {
        let (scene, _dir) = scene("icons-contrast", Style::Default, palette);
        let t: Theme = scene.theme.clone();
        for (name, ink) in [("ink", t.ink), ("dim", t.dim), ("fg", t.fg), ("fg_bright", t.fg_bright), ("fg_dim", t.fg_dim)] {
            for (ground, bg) in [("bench", t.bench), ("raised", t.raised)] {
                let c = crate::theme::contrast(ink, bg);
                assert!(c >= 3.0, "{palette:?}: {name} on {ground} is {c:.2}:1");
            }
        }
    }
}
