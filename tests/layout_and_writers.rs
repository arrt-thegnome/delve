//! Integration tests for Starter Station Pack export (`delve::studio_pack`)
//! and headless layout/keymap config round-tripping.

use std::fs;
use std::path::Path;

use delve::actions::ActionRegistry;
use delve::layout::{BoardMode, CardDensity, LayoutConfig, SidePlacement};
use delve::plugin::{manifest, PluginTier};
use delve::studio_pack::{export_pack, PackExportSpec, BUILT_IN_THEME_NAMES};
use delve::testdir::TestDir;

#[test]
fn starter_station_pack_exports_valid_declarative_bundle() {
    let root = TestDir::new("studio-pack-export");
    let layout_cfg = LayoutConfig {
        side_placement: SidePlacement::Left,
        side_pane_width: 440,
        show_key_bar: true,
        show_top_bar: true,
        board_mode: BoardMode::Folded,
        card_density: CardDensity::Compact,
        bus_fold_threshold: 12,
        reduced_motion: Some(false),
    };
    let mut actions = ActionRegistry::default_only();
    actions.set_binding("core.open_find", "Ctrl+F").unwrap();

    let theme_toml = r##"name = "midnight-bench"
look = "default"
based-on = "obsidian-dark"
palette = "dark"

[colours]
hub_edge = "#8295f5"
"##;

    let spec = PackExportSpec {
        slug: "midnight_station".into(),
        name: "Midnight Station".into(),
        description: "Compact left-pane research station".into(),
        theme_toml: Some(theme_toml.into()),
        layout_toml: Some(layout_cfg.to_toml()),
        keymap_toml: Some(actions.to_toml()),
    };

    let result = export_pack(&root, &spec).unwrap();
    assert_eq!(result.pack_dir, root.join("midnight_station"));
    assert_eq!(result.files.len(), 4);
    assert!(result.total_bytes > 0);

    // Exported plugin.toml parses cleanly via plugin::manifest::parse_manifest as tier = "pack"
    // with zero executable sections.
    let manifest_text = fs::read_to_string(result.pack_dir.join("plugin.toml")).unwrap();
    assert!(manifest_text.contains("schema_version = 1"), "{manifest_text}");
    assert!(manifest_text.contains("tier = \"pack\""), "{manifest_text}");
    let parsed_manifest = manifest::parse_manifest(&manifest_text, Path::new("/home/alice")).unwrap();
    assert_eq!(parsed_manifest.schema_version, Some(1));
    assert_eq!(parsed_manifest.id, "midnight_station");
    assert_eq!(parsed_manifest.name, "Midnight Station");
    assert_eq!(parsed_manifest.tier, PluginTier::Pack);
    assert!(parsed_manifest.actions.is_empty());
    assert!(parsed_manifest.hooks.is_empty());
    assert!(parsed_manifest.adapters.is_empty());
    assert!(parsed_manifest.models.is_empty());

    // Bundled layout.toml and keymap.toml parse cleanly back to equivalent configs.
    let saved_layout = LayoutConfig::load_from(&result.pack_dir.join("layout.toml")).unwrap();
    assert_eq!(saved_layout, layout_cfg);
    let saved_keymap = fs::read_to_string(result.pack_dir.join("keymap.toml")).unwrap();
    let empty_plugins = delve::plugin::DiscoveryReport::default();
    let reparsed_actions = ActionRegistry::from_keymap_str(&saved_keymap, &empty_plugins).unwrap();
    assert_eq!(reparsed_actions.key_for("core.open_find"), Some("Ctrl+F"));
    assert_eq!(reparsed_actions.key_for("core.guide"), Some("F1"));
    assert_eq!(reparsed_actions.key_for("core.toggle_settings"), Some("Ctrl+,"));

    // No stray temporary files in the exported pack directory.
    let mut names: Vec<String> = fs::read_dir(&result.pack_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["keymap.toml", "layout.toml", "plugin.toml", "theme.toml"]);
}

#[test]
fn starter_station_pack_rejects_invalid_slugs_and_built_in_theme_names() {
    let root = TestDir::new("studio-pack-reject");

    for bad_slug in ["", "../escape", "has space", "UpperCase", "a/b"] {
        let spec = PackExportSpec {
            slug: bad_slug.into(),
            name: "Bad".into(),
            description: String::new(),
            theme_toml: None,
            layout_toml: None,
            keymap_toml: None,
        };
        assert!(export_pack(&root, &spec).is_err(), "slug '{bad_slug}' must be rejected");
    }

    for built_in in BUILT_IN_THEME_NAMES {
        let slug_spec = PackExportSpec {
            slug: (*built_in).into(),
            name: "Built-in collision".into(),
            description: String::new(),
            theme_toml: None,
            layout_toml: None,
            keymap_toml: None,
        };
        let err = export_pack(&root, &slug_spec).unwrap_err();
        assert!(err.contains("built-in"), "{built_in} slug: {err}");

        let theme_spec = PackExportSpec {
            slug: "safe_pack".into(),
            name: "Theme collision".into(),
            description: String::new(),
            theme_toml: Some(format!("name = \"{built_in}\"\nlook = \"default\"\n")),
            layout_toml: None,
            keymap_toml: None,
        };
        let err = export_pack(&root, &theme_spec).unwrap_err();
        assert!(err.contains("built-in"), "{built_in} theme: {err}");
    }
}
