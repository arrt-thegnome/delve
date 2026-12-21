//! Unit tests for the fuzzy Command Palette (`src/scene/commands.rs`):
//! fuzzy ranking, plugin/workflow indexing, live keymap rebindings,
//! refusal dimming parity, box geometry, and scroll/overflow invariants.

use std::path::PathBuf;
use std::time::Instant;

use delve::actions::{ActionRegistry, CoreAction};
use delve::plugin::{ActionSpec, DiscoveryReport, LoadedPlugin, PluginManifest, PluginTier};

use super::*;
use crate::scene::{Find, Mode};

fn sample_plugins() -> DiscoveryReport {
    let make = |id: &str, enabled: bool, act_id: &str, label: &str, scope: Option<&str>, req_net: bool| LoadedPlugin {
        manifest: PluginManifest {
            schema_version: None,
            id: id.into(),
            name: format!("{id} plugin"),
            version: "0.1.0".into(),
            description: String::new(),
            tier: PluginTier::Community,
            builtin: false,
            enabled,
            schema: None,
            actions: vec![ActionSpec {
                id: act_id.into(),
                label: label.into(),
                scope: scope.map(str::to_string),
                url: Some("https://example.com/{id}".into()),
                command: None,
                requires_network: req_net,
                timeout_ms: None,
            }],
            hooks: Vec::new(),
            adapters: Vec::new(),
            models: Vec::new(),
            panes: Vec::new(),
        },
        dir: PathBuf::from(format!("/fake/{id}")),
        manifest_path: PathBuf::from(format!("/fake/{id}/plugin.toml")),
        enabled,
        schema_path: None,
    };
    DiscoveryReport {
        plugins_dir: PathBuf::from("/fake"),
        plugins: vec![
            make("inventory", true, "open_po", "Open Purchase Order", Some("kind:work"), true),
            make("disabled_plug", false, "hidden_act", "Hidden Action", None, false),
        ],
        errors: Vec::new(),
    }
}

#[test]
fn fuzzy_ranking_matches_label_id_key_and_subsequence_in_order() {
    let (scene, dir) = crate::scene::caps::test_scene("cmd-rank", 1440.0, 900.0);

    // Excludes core.command_palette itself; indexes all other 50 built-in core actions.
    let all = scene.command_rows("");
    assert_eq!(all.len(), CoreAction::ALL.len() - 1);
    assert!(!all.iter().any(|r| r.id == "core.command_palette"));

    // Label match: "studio" -> core.toggle_studio first.
    let studio = scene.command_rows("studio");
    assert_eq!(studio.first().map(|r| r.id.as_str()), Some("core.toggle_studio"));

    // Canonical ID match: "toggle_palette" -> core.toggle_palette first.
    let pal = scene.command_rows("toggle_palette");
    assert_eq!(pal.first().map(|r| r.id.as_str()), Some("core.toggle_palette"));

    // Key string match: "F1" -> core.guide first (ahead of Shift+F1).
    let f1 = scene.command_rows("F1");
    assert_eq!(f1.first().map(|r| r.id.as_str()), Some("core.guide"));

    // Fuzzy subsequence matches: "pgw" -> core.toggle_page_window, "tpl" -> core.toggle_palette.
    let pgw = scene.command_rows("pgw");
    assert_eq!(
        pgw.first().map(|r| r.id.as_str()),
        Some("core.toggle_page_window"),
        "pgw subsequence must rank core.toggle_page_window first: {pgw:?}"
    );
    let tpl = scene.command_rows("tpl");
    assert_eq!(
        tpl.first().map(|r| r.id.as_str()),
        Some("core.toggle_palette"),
        "tpl subsequence must rank core.toggle_palette first: {tpl:?}"
    );

    // Exact/prefix beats loose subsequence: "open" ranks "open link in browser" / "open file" /
    // "core.open_*" strictly ahead of OPEN-bank category matches like "health". (10.10b-1d:
    // `core.open_link` reads "read link here"; its id still starts "core.open_".)
    let open = scene.command_rows("open");
    let first_open = open.first().unwrap();
    assert!(
        first_open.label.to_ascii_lowercase().starts_with("open") || first_open.id.contains("open_"),
        "prefix hit must outrank category/subsequence: {first_open:?}"
    );
    let health_pos = open.iter().position(|r| r.id == "core.toggle_health").expect("OPEN bank action present");
    let link_pos = open.iter().position(|r| r.id == "core.open_link_browser").expect("open link in browser present");
    assert!(link_pos < health_pos, "label prefix must outrank category match");
    let here_pos = open.iter().position(|r| r.id == "core.open_link").expect("read link here present");
    assert!(here_pos < health_pos, "an id prefix must outrank category match");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn enabled_plugins_workflows_and_live_keymap_rebindings_appear_in_palette() {
    let plugins = sample_plugins();
    let reg = ActionRegistry::from_keymap_str(
        r#"
[keys.global]
"core.toggle_studio" = "F8"

[keys.map]
"core.expand" = ""
"plugin.inventory.open_po" = "F9"
"workflow.morning_brief" = "F10"
"#,
        &plugins,
    )
    .unwrap();

    let (scene, dir) = crate::scene::caps::test_scene("cmd-plugins", 1440.0, 900.0);
    let scene = scene.with_actions(reg);
    let all = scene.command_rows("");

    // Live keymap rebinding reflected for Studio and searchable by new key "F8".
    let studio = all.iter().find(|r| r.id == "core.toggle_studio").expect("studio row");
    assert_eq!(studio.key, "F8");
    assert_eq!(studio.category, "GLOBAL");
    let by_f8 = scene.command_rows("F8");
    assert_eq!(by_f8.first().map(|r| r.id.as_str()), Some("core.toggle_studio"));

    // Unbound action shows em-dash "—".
    let expand = all.iter().find(|r| r.id == "core.expand").expect("expand row");
    assert_eq!(expand.key, "—");

    // Enabled plugin action appears with label, PLUGIN tag, active key, and dimmed on non-work page.
    let po = all.iter().find(|r| r.id == "plugin.inventory.open_po").expect("enabled plugin action");
    assert_eq!(po.label, "Open Purchase Order");
    assert_eq!(po.category, "PLUGIN");
    assert_eq!(po.key, "F9");
    assert!(po.dimmed, "scope=kind:work dims on claim page");

    // Disabled plugin action is excluded.
    assert!(!all.iter().any(|r| r.id == "plugin.disabled_plug.hidden_act"));

    // Referenced workflow appears with WORKFLOW tag and active key.
    let wf = all.iter().find(|r| r.id == "workflow.morning_brief").expect("workflow action");
    assert_eq!(wf.category, "WORKFLOW");
    assert_eq!(wf.key, "F10");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn command_palette_box_width_and_scrolled_last_row_fit_all_sizes() {
    for (w, expect) in [(2548.0, 760.0), (1440.0, 1440.0 * 0.42), (560.0, 520.0)] {
        let got = Scene::find_box_w(Mode::Commands { from_find: false }, w);
        assert!((got - expect).abs() < 0.01, "width at {w}: got {got}, expected {expect}");
    }

    let Some(gpu) = delve_render::shared_gpu::test_gpu() else { return };

    let (mut scene, dir) = crate::scene::caps::test_scene("cmd-layout", 1440.0, 900.0);
    for (w, h, ui_pct) in [(2548.0, 1402.0, 100), (1440.0, 900.0, 100), (1440.0, 700.0, 100), (560.0, 480.0, 100), (2548.0, 1402.0, 160)] {
        scene.resize(w, h, 1.0);
        scene.set_text_size(crate::scene::Which::Ui, ui_pct);
        let total = scene.command_rows("").len();
        let mut find = Find::new(Mode::Commands { from_find: false });
        find.chosen = total - 1;
        find.scroll = total;
        scene.find = Some(find);
        scene.frame(&gpu, Instant::now());
        let b = scene.find_box.expect("find_box drawn");
        assert!(b.bottom() <= scene.layout.panel.y, "{w}x{h} u{ui_pct}: palette overlaps panel");
        let last = scene.found.last().expect("rows drawn");
        assert_eq!(last.1, scene.command_rows("")[total - 1].id, "{w}x{h} u{ui_pct}: last row visible when scrolled to end");
        assert!(last.0.bottom() <= b.bottom(), "{w}x{h} u{ui_pct}: last row fits inside box");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fuzzy_score_handles_multibyte_utf8_without_panicking() {
    // Non-boundary multi-byte matches must advance by full UTF-8 char length, never idx + 1.
    assert!(fuzzy_score("é", "café").is_some(), "café must match é without panicking");
    assert!(fuzzy_score("→", "open→url").is_some(), "open→url must match → without panicking");
    assert!(fuzzy_score("é", "café édit").is_some(), "later word-boundary multi-byte match must succeed");
    assert!(fuzzy_score("ñ", "piñata ñ").is_some(), "later word-boundary ñ must succeed");
    let word_boundary = fuzzy_score("é", "café édit").unwrap();
    let mid_word = fuzzy_score("é", "café").unwrap();
    assert!(word_boundary > mid_word, "word-boundary UTF-8 hit ({word_boundary}) must outrank mid-word hit ({mid_word})");

    // Unicode case folding in score_action.
    let act = delve::actions::ActionDef {
        id: "plugin.notes.cafe".into(),
        kind: delve::actions::ActionKind::Plugin,
        scope: delve::actions::ActionScope::Map,
        label: "Café → Notes".into(),
        default_key: None,
        active_key: None,
        bank: None,
    };
    assert!(score_action("CAFÉ", &act, "PLUGIN").is_some(), "Unicode uppercase query must match lowercase label");
    assert!(score_action("→", &act, "PLUGIN").is_some(), "arrow glyph query must match without panicking");
}

#[test]
fn ai_bank_actions_get_ai_category_for_both_map_and_global_scopes() {
    let (scene, dir) = crate::scene::caps::test_scene("cmd-ai-cat", 1440.0, 900.0);
    let rows = scene.command_rows("");
    for id in [
        // Map-scoped AI actions
        "core.ask",
        "core.agent",
        "core.expand",
        "core.accept",
        "core.put_back",
        // Global-scoped AI actions
        "core.toggle_chat",
        "core.toggle_debrief",
        "core.toggle_runs",
        "core.open_review",
    ] {
        let row = rows.iter().find(|r| r.id == id).unwrap_or_else(|| panic!("missing command palette row for {id}"));
        assert_eq!(row.category, "AI", "{id} must show AI category in Command Palette");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
