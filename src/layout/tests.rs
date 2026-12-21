//! Unit tests for `layout.toml` parsing, validation, round-trip, and atomic save.

use std::fs;

use super::*;
use crate::testdir::TestDir;

#[test]
fn missing_file_loads_exact_defaults() {
    let dir = TestDir::new("layout-missing");
    let cfg = LayoutConfig::load_from(&dir.join("layout.toml")).unwrap();
    assert_eq!(cfg, LayoutConfig::default());
    assert_eq!(cfg.side_placement, SidePlacement::Right);
    assert_eq!(cfg.side_pane_width, 400);
    assert!(cfg.show_key_bar);
    assert!(cfg.show_top_bar);
    assert_eq!(cfg.board_mode, BoardMode::Docked);
    assert_eq!(cfg.card_density, CardDensity::Normal);
    assert_eq!(cfg.bus_fold_threshold, 9);
    assert_eq!(cfg.reduced_motion, None);
}

#[test]
fn valid_toml_with_all_fields_parses_and_round_trips() {
    let raw = r#"
side_placement = "left"
side_pane_width = 480
show_key_bar = false
show_top_bar = false
board_mode = "folded"
card_density = "roomy"
bus_fold_threshold = 24
reduced_motion = true
"#;
    let parsed = LayoutConfig::parse(raw).unwrap();
    assert_eq!(parsed.side_placement, SidePlacement::Left);
    assert_eq!(parsed.side_pane_width, 480);
    assert!(!parsed.show_key_bar);
    assert!(!parsed.show_top_bar);
    assert_eq!(parsed.board_mode, BoardMode::Folded);
    assert_eq!(parsed.card_density, CardDensity::Roomy);
    assert_eq!(parsed.bus_fold_threshold, 24);
    assert_eq!(parsed.reduced_motion, Some(true));

    let serialized = parsed.to_toml();
    let reparsed = LayoutConfig::parse(&serialized).unwrap();
    assert_eq!(reparsed, parsed);

    // Also test default round-trip (omits reduced_motion).
    let def = LayoutConfig::default();
    let def_toml = def.to_toml();
    assert!(!def_toml.contains("reduced_motion"));
    assert_eq!(LayoutConfig::parse(&def_toml).unwrap(), def);
}

#[test]
fn parse_table_works_for_theme_layout_subtable() {
    let doc: toml::Table = "[layout]\nside_placement = \"window\"\ncard_density = \"compact\"\nboard_mode = \"hidden\"\n"
        .parse()
        .unwrap();
    let sub = doc.get("layout").unwrap().as_table().unwrap();
    let cfg = LayoutConfig::parse_table(sub).unwrap();
    assert_eq!(cfg.side_placement, SidePlacement::Window);
    assert_eq!(cfg.card_density, CardDensity::Compact);
    assert_eq!(cfg.board_mode, BoardMode::Hidden);
    assert_eq!(cfg.side_pane_width, 400);
}

#[test]
fn rejects_unknown_keys_bad_enums_and_out_of_range_bounds() {
    let err = LayoutConfig::parse("bogus_key = true\n").unwrap_err();
    assert!(err.contains("unknown layout key 'bogus_key'"), "{err}");

    for bad_enum in [
        "side_placement = \"bottom\"\n",
        "board_mode = \"floating\"\n",
        "card_density = \"tiny\"\n",
    ] {
        assert!(LayoutConfig::parse(bad_enum).is_err(), "expected error for: {bad_enum}");
    }

    for bad_width in ["side_pane_width = 359\n", "side_pane_width = 561\n", "side_pane_width = \"400\"\n"] {
        assert!(LayoutConfig::parse(bad_width).is_err(), "expected error for: {bad_width}");
    }

    for bad_threshold in [
        "bus_fold_threshold = 3\n",
        "bus_fold_threshold = 101\n",
        "bus_fold_threshold = \"9\"\n",
    ] {
        assert!(LayoutConfig::parse(bad_threshold).is_err(), "expected error for: {bad_threshold}");
    }

    // Exact boundary values succeed.
    assert_eq!(LayoutConfig::parse("side_pane_width = 360\nbus_fold_threshold = 4\n").unwrap().side_pane_width, 360);
    assert_eq!(LayoutConfig::parse("side_pane_width = 560\nbus_fold_threshold = 100\n").unwrap().bus_fold_threshold, 100);
}

#[test]
fn atomic_save_writes_cleanly_without_stray_temp_files() {
    let dir = TestDir::new("layout-save");
    let path = dir.join("nested/layout.toml");
    let cfg = LayoutConfig {
        side_placement: SidePlacement::Hidden,
        side_pane_width: 440,
        show_key_bar: false,
        show_top_bar: true,
        board_mode: BoardMode::Hidden,
        card_density: CardDensity::Compact,
        bus_fold_threshold: 12,
        reduced_motion: Some(false),
    };
    cfg.save_to(&path).unwrap();
    let loaded = LayoutConfig::load_from(&path).unwrap();
    assert_eq!(loaded, cfg);

    // Overwriting keeps no leftover temp files.
    let updated = LayoutConfig { side_pane_width: 500, ..cfg };
    updated.save_to(&path).unwrap();
    assert_eq!(LayoutConfig::load_from(&path).unwrap(), updated);

    let entries: Vec<String> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["layout.toml".to_string()], "no stray temp files left behind");
}
