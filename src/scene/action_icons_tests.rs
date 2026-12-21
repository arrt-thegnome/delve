//! Tests for the action → icon mapping (`action_icons.rs`).

use super::*;

/// No two actions map to the same icon, except an action and its own menu
/// row: Set label / label, Edit properties / edit properties, Archive… /
/// Archive now / Del on the hub, Unlink / Del on a card, Copy title / copy.
#[test]
fn no_two_actions_share_an_icon_but_an_action_and_its_menu_row() {
    let mut drawn: Vec<(String, ActionIcon)> = CoreAction::ALL.iter().filter_map(|a| action_icon(*a).map(|i| (a.id().to_string(), i))).collect();
    // Del with a card chosen.
    drawn.push(("core.delete (card)".into(), ActionIcon::Unlink));
    for item in [Item::Unlink, Item::Go, Item::Label, Item::Properties, Item::OpenFile, Item::SetHome, Item::Copy, Item::Archive] {
        if let Some(i) = item_icon(item) {
            drawn.push((format!("menu {item:?}"), i));
        }
    }
    let pairs = [
        ("menu Label", "core.label"),
        ("menu Properties", "core.toggle_properties"),
        ("menu Archive", "core.delete"),
        ("menu Unlink", "core.delete (card)"),
        ("menu Copy", "core.hold"),
        // The same link, read here or in the browser (10.10b-1d).
        ("core.open_link", "core.open_link_browser"),
    ];
    for (i, (a, ia)) in drawn.iter().enumerate() {
        for (b, ib) in &drawn[i + 1..] {
            if ia == ib {
                let paired = pairs.iter().any(|(x, y)| (x == a && y == b) || (x == b && y == a));
                assert!(paired, "{a} and {b} both draw {ia:?}");
            }
        }
    }
    // Every icon is some action's.
    for icon in ActionIcon::ALL {
        assert!(drawn.iter().any(|(_, i)| *i == icon), "{icon:?} drawn by nothing");
    }
}

/// Actions with no common symbol, or a shape another action owns, draw none.
#[test]
fn actions_new_since_the_mock_up_draw_no_icon() {
    for a in [
        CoreAction::CommandPalette,
        CoreAction::LaunchFresh,
        CoreAction::LibraryHub,
        CoreAction::ToggleLikeThis,
        CoreAction::ToggleFiles,
        CoreAction::TogglePdfCover,
        CoreAction::TruthRules,
        CoreAction::ImportReferences,
        CoreAction::LookUpWork,
        CoreAction::SetAsHome,
        CoreAction::DropHeld,
        CoreAction::OpenFile,
    ] {
        assert_eq!(action_icon(a), None, "{a:?}");
    }
    assert_eq!(item_icon(Item::OpenFile), None);
    assert_eq!(item_icon(Item::SetHome), None);
}

/// Plugin and workflow actions draw none; Del draws what the bar says.
#[test]
fn plugin_rows_draw_none_and_del_follows_the_bar() {
    let (mut scene, _dir) = crate::scene::caps::test_scene("icons-rows", 1440.0, 900.0);
    assert_eq!(row_icon(&scene, "plugin.inventory.open_po"), None);
    assert_eq!(row_icon(&scene, "workflow.daily"), None);
    scene.select_centre();
    assert_eq!(scene.del_says(), ("archive", ActionIcon::Archive));
    assert_eq!(row_icon(&scene, "core.delete"), Some(ActionIcon::Archive));
    scene.selection = scene.shot_card().expect("a card");
    assert_eq!(scene.del_says(), ("unlink", ActionIcon::Unlink));
    assert_eq!(row_icon(&scene, "core.delete"), Some(ActionIcon::Unlink));
}
