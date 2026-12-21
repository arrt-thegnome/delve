//! Unit tests for the headless Action Registry and `keymap.toml` / `[bar]` parser.

use std::fs;
use std::path::PathBuf;

use super::*;
use crate::plugin::{ActionSpec, DiscoveryReport, LoadedPlugin, PluginManifest, PluginTier};
use crate::testdir::TestDir;

fn empty_plugins() -> DiscoveryReport {
    DiscoveryReport { plugins_dir: PathBuf::new(), plugins: Vec::new(), errors: Vec::new() }
}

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
            make("inventory", true, "open_po", "Open PO", Some("kind:vendor"), true),
            make("disabled_one", false, "noop", "Noop", None, false),
        ],
        errors: Vec::new(),
    }
}

#[test]
fn missing_keymap_loads_all_core_defaults_without_conflicts() {
    let dir = TestDir::new("actions-missing-keymap");
    let reg = ActionRegistry::load_from(&dir.join("keymap.toml"), &empty_plugins()).unwrap();
    assert_eq!(reg.all_actions().len(), CoreAction::ALL.len());
    assert!(reg.conflicts().is_empty(), "defaults must have 0 conflicts: {:?}", reg.conflicts());
    assert!(reg.warnings().is_empty());
    assert!(!reg.bar().hidden);
    assert!(reg.bar().hide.is_empty());
    assert!(reg.bar().banks.is_empty());

    for core in CoreAction::ALL {
        match core.default_key() {
            Some(default_key) => {
                let key = reg.key_for(core.id()).expect("core action with default_key has an active key");
                assert_eq!(key, default_key, "canonical default for {}", core.id());
                let spec = KeySpec::parse(key).unwrap();
                assert_eq!(
                    reg.resolve(core.scope(), &spec),
                    Some(core.id()),
                    "default chord {} resolves to {}",
                    key,
                    core.id()
                );
            }
            None => {
                assert_eq!(reg.key_for(core.id()), None, "palette-only action {} starts unbound", core.id());
            }
        }
    }
}

#[test]
fn valid_global_map_shorthand_unbind_and_bar_overrides() {
    let toml = r#"
[keys]
"core.toggle_timeline" = "F6"
"core.expand" = ""
"core.open_lens" = "none"

[keys.global]
"core.open_find" = "Ctrl+F"
"core.toggle_line" = "Ctrl+Alt+O"

[keys.map]
"plugin.inventory.open_po" = "Y"

[bar]
hidden = true
hide = ["core.expand", "core.rename"]

[bar.banks]
page = ["core.ask", "plugin.inventory.open_po"]
view = ["core.toggle_timeline", "core.toggle_lineage"]
"#;
    let reg = ActionRegistry::from_keymap_str(toml, &sample_plugins()).unwrap();
    assert!(reg.conflicts().is_empty(), "{:?}", reg.conflicts());
    assert!(reg.warnings().is_empty(), "{:?}", reg.warnings());

    assert_eq!(reg.key_for("core.toggle_timeline"), Some("F6"));
    assert_eq!(reg.resolve(ActionScope::Map, &KeySpec::parse("F6").unwrap()), Some("core.toggle_timeline"));
    assert_eq!(reg.resolve(ActionScope::Map, &KeySpec::parse("T").unwrap()), None, "old key freed");

    assert_eq!(reg.key_for("core.expand"), None);
    assert_eq!(reg.key_for("core.open_lens"), None);
    assert_eq!(reg.key_for("core.open_find"), Some("Ctrl+F"));
    assert_eq!(reg.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+F").unwrap()), Some("core.open_find"));
    assert_eq!(reg.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+K").unwrap()), None);
    assert_eq!(reg.key_for("core.toggle_line"), Some("Ctrl+Alt+O"));

    assert_eq!(reg.key_for("plugin.inventory.open_po"), Some("Y"));
    assert_eq!(reg.resolve(ActionScope::Map, &KeySpec::parse("Y").unwrap()), Some("plugin.inventory.open_po"));
    assert!(reg.plugin_action("plugin.inventory.open_po").is_some());
    assert!(reg.plugin_action("plugin.disabled_one.noop").is_none());

    assert!(reg.bar().hidden);
    assert_eq!(reg.bar().hide, vec!["core.expand", "core.rename"]);
    assert_eq!(reg.bar().banks.get("page").unwrap(), &vec!["core.ask", "plugin.inventory.open_po"]);
}

#[test]
fn rejects_unknown_keys_invalid_chords_unknown_core_unbind_rails_and_global_primitives() {
    let cases = [
        ("[bogus]\nx = \"1\"\n", "unknown keymap section"),
        ("[keys.other]\n\"core.ask\" = \"F6\"\n", "unknown [keys] subsection"),
        ("[bar]\nextra = 1\n", "unknown [bar] key"),
        ("[bar.banks]\nbogus = [\"core.ask\"]\n", "unknown [bar.banks] bank"),
        ("[keys]\n\"core.ask\" = \"NotAKey\"\n", "invalid key chord"),
        ("[keys]\n\"core.ask\" = \"Ctrl+\"\n", "missing key after modifier"),
        ("[keys]\n\"core.bogus\" = \"F6\"\n", "unknown core action"),
        ("[keys]\n\"weird.action\" = \"F6\"\n", "unknown action id"),
        ("[keys.global]\n\"core.guide\" = \"\"\n", "cannot unbind 'core.guide'"),
        ("[keys.global]\n\"core.guide\" = \"none\"\n", "cannot unbind 'core.guide'"),
        ("[keys.global]\n\"core.toggle_settings\" = \"\"\n", "cannot unbind 'core.toggle_settings'"),
        ("[keys.global]\n\"core.toggle_settings\" = \"NONE\"\n", "cannot unbind 'core.toggle_settings'"),
        ("[keys.global]\n\"core.open_find\" = \"Enter\"\n", "global scope"),
        ("[keys.global]\n\"core.open_find\" = \"Esc\"\n", "global scope"),
        ("[keys.global]\n\"core.open_find\" = \"↑\"\n", "global scope"),
        ("[keys.global]\n\"core.open_find\" = \"↓\"\n", "global scope"),
        ("[keys.global]\n\"core.open_find\" = \"←\"\n", "global scope"),
        ("[keys.global]\n\"core.open_find\" = \"→\"\n", "global scope"),
        ("[keys.global]\n\"core.open_find\" = \"a\"\n", "global scope"),
        ("[keys.map]\n\"core.toggle_timeline\" = \"Enter\"\n", "fixed navigation primitive"),
        ("[keys.map]\n\"core.open_find\" = \"Ctrl+F\"\n", "belongs to 'global' scope"),
        ("[keys.global]\n\"core.toggle_timeline\" = \"Ctrl+F\"\n", "belongs to 'map' scope"),
    ];
    for (toml, expect) in cases {
        let err = ActionRegistry::from_keymap_str(toml, &empty_plugins()).unwrap_err();
        assert!(err.contains(expect), "input:\n{toml}\nexpected '{expect}', got '{err}'");
    }
}

#[test]
fn duplicate_chords_in_same_scope_record_conflict_without_clobbering_first() {
    // 1. Two user overrides binding the same chord in map scope: first in canonical order wins.
    let toml = r#"
[keys.map]
"core.toggle_lineage" = "F6"
"core.toggle_timeline" = "F6"
"#;
    let reg = ActionRegistry::from_keymap_str(toml, &empty_plugins()).unwrap();
    assert_eq!(reg.conflicts().len(), 1);
    let c = &reg.conflicts()[0];
    assert_eq!(c.scope, ActionScope::Map);
    assert_eq!(c.key, "F6");
    assert_eq!(c.kept_action, "core.toggle_lineage");
    assert_eq!(c.dropped_action, "core.toggle_timeline");
    assert_eq!(reg.resolve(ActionScope::Map, &KeySpec::parse("F6").unwrap()), Some("core.toggle_lineage"));

    // 2. Override colliding with an unchanged default: unchanged default is kept, not clobbered.
    let toml2 = r#"
[keys.map]
"core.ask" = "T"
"#;
    let reg2 = ActionRegistry::from_keymap_str(toml2, &empty_plugins()).unwrap();
    assert_eq!(reg2.conflicts().len(), 1);
    assert_eq!(reg2.conflicts()[0].kept_action, "core.toggle_timeline");
    assert_eq!(reg2.conflicts()[0].dropped_action, "core.ask");
    assert_eq!(reg2.resolve(ActionScope::Map, &KeySpec::parse("T").unwrap()), Some("core.toggle_timeline"));

    // 3. Clean swap produces zero conflicts.
    let swap = r#"
[keys.map]
"core.toggle_timeline" = "L"
"core.toggle_lineage" = "T"
"#;
    let reg3 = ActionRegistry::from_keymap_str(swap, &empty_plugins()).unwrap();
    assert!(reg3.conflicts().is_empty(), "{:?}", reg3.conflicts());
    assert_eq!(reg3.resolve(ActionScope::Map, &KeySpec::parse("L").unwrap()), Some("core.toggle_timeline"));
    assert_eq!(reg3.resolve(ActionScope::Map, &KeySpec::parse("T").unwrap()), Some("core.toggle_lineage"));
}

#[test]
fn unknown_or_disabled_plugin_and_workflow_ids_warn_nonfatally() {
    let toml = r#"
[keys.map]
"plugin.disabled_one.noop" = "F7"
"plugin.missing.act" = "F8"
"workflow.morning_brief" = "F9"

[bar.banks]
view = ["core.toggle_timeline", "plugin.missing.act", "workflow.evening_wrap"]
"#;
    let reg = ActionRegistry::from_keymap_str(toml, &sample_plugins()).unwrap();
    assert!(reg.warnings().iter().any(|w| w.contains("plugin.disabled_one.noop") && w.contains("disabled")));
    assert!(reg.warnings().iter().any(|w| w.contains("plugin.missing.act")));
    assert!(reg.warnings().iter().any(|w| w.contains("workflow.morning_brief")));
    assert!(reg.warnings().iter().any(|w| w.contains("workflow.evening_wrap")));
    // Workflow binding resolves so dispatch can report the placeholder message cleanly.
    assert_eq!(reg.resolve(ActionScope::Map, &KeySpec::parse("F9").unwrap()), Some("workflow.morning_brief"));
}

#[test]
fn us_keyboard_layout_fallbacks_preserve_size_and_punctuation_keys() {
    let reg = ActionRegistry::default_only();
    // `?` delivered with Shift=true on US keyboards.
    let q = KeySpec { ctrl: false, shift: true, alt: false, key: KeyCodeSpec::Char('?') };
    assert_eq!(reg.resolve(ActionScope::Map, &q), Some("core.ask"));
    // Ctrl+Shift++ on US keyboards resolves to core.ui_size_up (Ctrl+Shift+=).
    let ui_up = KeySpec { ctrl: true, shift: true, alt: false, key: KeyCodeSpec::Char('+') };
    assert_eq!(reg.resolve(ActionScope::Global, &ui_up), Some("core.ui_size_up"));
    // Ctrl+Shift+_ resolves to core.ui_size_down (Ctrl+Shift+-).
    let ui_down = KeySpec { ctrl: true, shift: true, alt: false, key: KeyCodeSpec::Char('_') };
    assert_eq!(reg.resolve(ActionScope::Global, &ui_down), Some("core.ui_size_down"));
    // Keypad Ctrl++ resolves to core.reading_size_up (Ctrl+=).
    let read_up = KeySpec { ctrl: true, shift: false, alt: false, key: KeyCodeSpec::Char('+') };
    assert_eq!(reg.resolve(ActionScope::Global, &read_up), Some("core.reading_size_up"));
    // Plain + resolves to core.level_down (=).
    let level_down = KeySpec { ctrl: false, shift: true, alt: false, key: KeyCodeSpec::Char('+') };
    assert_eq!(reg.resolve(ActionScope::Map, &level_down), Some("core.level_down"));
}

#[test]
fn load_from_reads_file_on_disk_and_config_keymap_file_is_in_config_dir() {
    let dir = TestDir::new("actions-load-disk");
    let path = dir.join("keymap.toml");
    fs::write(&path, "[keys]\n\"core.toggle_timeline\" = \"F6\"\n").unwrap();
    let reg = ActionRegistry::load_from(&path, &empty_plugins()).unwrap();
    assert_eq!(reg.key_for("core.toggle_timeline"), Some("F6"));
    assert_eq!(crate::config::keymap_file().file_name().and_then(|n| n.to_str()), Some("keymap.toml"));
}

#[test]
fn dropped_conflict_clears_active_key_and_specs_and_keeps_protected_actions_reachable() {
    let assert_consistent = |reg: &ActionRegistry| {
        for act in reg.all_actions() {
            match (&act.active_key, reg.key_spec_for(&act.id)) {
                (Some(k), Some(spec)) => {
                    assert_eq!(spec.canonical(), *k, "active_key matches canonical spec for {}", act.id);
                    assert_eq!(
                        reg.resolve(act.scope, spec),
                        Some(act.id.as_str()),
                        "every active_key must resolve back to its own action ({})",
                        act.id
                    );
                }
                (None, None) => {}
                other => panic!("inconsistent active_key/spec for {}: {other:?}", act.id),
            }
        }
    };

    // 1. Two colliding map overrides: dropped action has active_key == None and no spec.
    let reg1 = ActionRegistry::from_keymap_str(
        "[keys.map]\n\"core.toggle_lineage\" = \"F6\"\n\"core.toggle_timeline\" = \"F6\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(reg1.conflicts().len(), 1);
    assert_eq!(reg1.key_for("core.toggle_lineage"), Some("F6"));
    assert_eq!(reg1.key_for("core.toggle_timeline"), None);
    assert_eq!(reg1.key_spec_for("core.toggle_timeline"), None);
    assert_consistent(&reg1);

    // 2. Override colliding with unchanged default: dropped override has no stale active_key/spec.
    let reg2 = ActionRegistry::from_keymap_str("[keys.map]\n\"core.ask\" = \"T\"\n", &empty_plugins()).unwrap();
    assert_eq!(reg2.conflicts().len(), 1);
    assert_eq!(reg2.key_for("core.toggle_timeline"), Some("T"));
    assert_eq!(reg2.key_for("core.ask"), None);
    assert_eq!(reg2.key_spec_for("core.ask"), None);
    assert_consistent(&reg2);

    // 3. Protected core.guide colliding with unchanged default restores F1 so it stays reachable.
    let reg3 = ActionRegistry::from_keymap_str("[keys.global]\n\"core.guide\" = \"Ctrl+K\"\n", &empty_plugins()).unwrap();
    assert_eq!(reg3.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(reg3.key_for("core.guide"), Some("F1"));
    assert_eq!(reg3.resolve(ActionScope::Global, &KeySpec::parse("F1").unwrap()), Some("core.guide"));
    assert_consistent(&reg3);

    // 4. Protected core.guide colliding with Ctrl+K while another override tries to steal F1:
    //    core.guide still reclaims F1 and the stealer is dropped cleanly.
    let reg4 = ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.guide\" = \"Ctrl+K\"\n\"core.toggle_chat\" = \"F1\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(reg4.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(reg4.key_for("core.guide"), Some("F1"));
    assert_eq!(reg4.resolve(ActionScope::Global, &KeySpec::parse("F1").unwrap()), Some("core.guide"));
    assert_eq!(reg4.key_for("core.toggle_chat"), None);
    assert_eq!(reg4.key_spec_for("core.toggle_chat"), None);
    assert_consistent(&reg4);

    // 5. Same protection for core.toggle_settings (Ctrl+,).
    let reg5 = ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.toggle_settings\" = \"Ctrl+K\"\n\"core.toggle_chat\" = \"Ctrl+,\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(reg5.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(reg5.key_for("core.toggle_settings"), Some("Ctrl+,"));
    assert_eq!(reg5.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+,").unwrap()), Some("core.toggle_settings"));
    assert_eq!(reg5.key_for("core.toggle_chat"), None);
    assert_eq!(reg5.key_spec_for("core.toggle_chat"), None);
    assert_consistent(&reg5);

    // 6. Chain eviction: toggle_settings collides with Ctrl+K while guide takes Ctrl+,
    //    (with and without toggle_chat taking F1): both protected actions stay reachable.
    for toml in [
        "[keys.global]\n\"core.toggle_settings\" = \"Ctrl+K\"\n\"core.guide\" = \"Ctrl+,\"\n",
        "[keys.global]\n\"core.toggle_settings\" = \"Ctrl+K\"\n\"core.guide\" = \"Ctrl+,\"\n\"core.toggle_chat\" = \"F1\"\n",
    ] {
        let reg6 = ActionRegistry::from_keymap_str(toml, &empty_plugins()).unwrap();
        assert_eq!(reg6.key_for("core.open_find"), Some("Ctrl+K"), "{toml}");
        assert_eq!(reg6.key_for("core.toggle_settings"), Some("Ctrl+,"), "{toml}");
        assert_eq!(reg6.key_for("core.guide"), Some("F1"), "{toml}");
        assert_eq!(reg6.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+,").unwrap()), Some("core.toggle_settings"));
        assert_eq!(reg6.resolve(ActionScope::Global, &KeySpec::parse("F1").unwrap()), Some("core.guide"));
        assert_consistent(&reg6);
    }
}

#[test]
fn writer_mutations_and_to_toml_round_trip() {
    let plugins = sample_plugins();
    let mut reg = ActionRegistry::from_keymap_str("", &plugins).unwrap();

    // Mutate bindings, bar visibility, hide list, and bank ordering.
    assert!(reg.set_binding("core.open_find", "Ctrl+F").unwrap().is_empty());
    assert!(reg.set_binding("plugin.inventory.open_po", "Y").unwrap().is_empty());
    reg.unbind("core.expand").unwrap();
    reg.set_bar_hidden(true);
    assert!(reg.toggle_bar_hide("core.write").unwrap());
    assert!(!reg.toggle_bar_hide("core.write").unwrap());
    reg.set_bar_action_hidden("core.ask", true).unwrap();
    reg.reorder_bar_bank(
        "page",
        vec!["core.ask".into(), "plugin.inventory.open_po".into(), "core.add".into()],
    )
    .unwrap();

    assert_eq!(reg.key_for("core.open_find"), Some("Ctrl+F"));
    assert_eq!(reg.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+F").unwrap()), Some("core.open_find"));
    assert_eq!(reg.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+K").unwrap()), None);
    assert_eq!(reg.key_for("plugin.inventory.open_po"), Some("Y"));
    assert_eq!(reg.key_for("core.expand"), None);
    assert!(reg.bar().hidden);
    assert_eq!(reg.bar().hide, vec!["core.ask".to_string()]);
    assert_eq!(
        reg.bar().banks.get("page").cloned(),
        Some(vec!["core.ask".into(), "plugin.inventory.open_po".into(), "core.add".into()])
    );

    // Round-trip through to_toml() -> from_keymap_str().
    let toml_text = reg.to_toml();
    let round = ActionRegistry::from_keymap_str(&toml_text, &plugins).unwrap();
    assert_eq!(round.key_for("core.open_find"), Some("Ctrl+F"));
    assert_eq!(round.key_for("plugin.inventory.open_po"), Some("Y"));
    assert_eq!(round.key_for("core.expand"), None);
    assert_eq!(round.bar(), reg.bar());
    assert!(round.conflicts().is_empty());
    assert!(round.warnings().is_empty());

    // Atomic save_to writes cleanly with no stray temp files.
    let dir = TestDir::new("keymap-save");
    let path = dir.join("keymap.toml");
    reg.save_to(&path).unwrap();
    let loaded = ActionRegistry::load_from(&path, &plugins).unwrap();
    assert_eq!(loaded.key_for("core.open_find"), Some("Ctrl+F"));
    assert_eq!(loaded.bar(), reg.bar());
    let entries: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec!["keymap.toml".to_string()]);

    // Reset restores defaults cleanly.
    reg.reset_to_defaults();
    assert_eq!(reg.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(reg.key_for("core.expand"), Some("Ctrl+Shift+E"));
    assert_eq!(reg.key_for("plugin.inventory.open_po"), None);
    assert_eq!(reg.bar(), &BarConfig::default());
    assert!(reg.conflicts().is_empty());
    assert_eq!(ActionRegistry::from_keymap_str(&reg.to_toml(), &plugins).unwrap().key_for("core.open_find"), Some("Ctrl+K"));
}

#[test]
fn writer_enforces_protected_actions_fixed_primitives_and_invalid_ids() {
    let mut reg = ActionRegistry::default_only();

    // Protected actions cannot be unbound.
    assert!(reg.unbind("core.guide").unwrap_err().contains("cannot unbind"));
    assert!(reg.unbind("core.toggle_settings").unwrap_err().contains("cannot unbind"));
    assert_eq!(reg.key_for("core.guide"), Some("F1"));
    assert_eq!(reg.key_for("core.toggle_settings"), Some("Ctrl+,"));

    // Fixed global primitives cannot be bound in Global scope.
    for bad in ["Enter", "Esc", "Up", "Down", "Left", "Right", "a", "Shift+A"] {
        let err = reg.set_binding("core.open_find", bad).unwrap_err();
        assert!(err.contains("cannot bind fixed"), "{bad}: {err}");
    }
    // Fixed map navigation primitives cannot be bound in Map scope.
    for bad in ["Enter", "Esc", "Up", "Down", "Left", "Right"] {
        let err = reg.set_binding("core.ask", bad).unwrap_err();
        assert!(err.contains("cannot bind fixed"), "{bad}: {err}");
    }

    // Unknown action IDs and invalid bank names are refused.
    assert!(reg.set_binding("core.does_not_exist", "Ctrl+F").is_err());
    assert!(reg.unbind("bogus").is_err());
    assert!(reg.swap_bindings("core.open_find", "core.bogus").is_err());
    assert!(reg.swap_bindings("core.open_find", "core.ask").is_err(), "cross-scope swap refused");
    assert!(reg.toggle_bar_hide("core.nope").is_err());
    assert!(reg.reorder_bar_bank("invalid_bank", vec!["core.ask".into()]).is_err());
    assert!(reg.reorder_bar_bank("page", vec!["not_an_action".into()]).is_err());
}

#[test]
fn writer_records_conflict_and_swap_bindings_clears_it() {
    let mut reg = ActionRegistry::default_only();
    assert_eq!(reg.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(reg.key_for("core.toggle_runs"), Some("Ctrl+H"));

    // Assigning an already-bound chord in Global scope records conflict without clobbering.
    let conflicts = reg.set_binding("core.toggle_runs", "Ctrl+K").unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].scope, ActionScope::Global);
    assert_eq!(conflicts[0].key, "Ctrl+K");
    assert_eq!(conflicts[0].kept_action, "core.open_find");
    assert_eq!(conflicts[0].dropped_action, "core.toggle_runs");
    assert_eq!(reg.conflicts().len(), 1);
    assert_eq!(reg.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(reg.key_for("core.toggle_runs"), Some("Ctrl+H"));

    // Swapping exchanges their chords and clears the conflict cleanly.
    reg.swap_bindings("core.open_find", "core.toggle_runs").unwrap();
    assert!(reg.conflicts().is_empty(), "swap clears conflict");
    assert_eq!(reg.key_for("core.open_find"), Some("Ctrl+H"));
    assert_eq!(reg.key_for("core.toggle_runs"), Some("Ctrl+K"));
    assert_eq!(reg.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+H").unwrap()), Some("core.open_find"));
    assert_eq!(reg.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+K").unwrap()), Some("core.toggle_runs"));

    // Round-trip swapped bindings through to_toml().
    let reparsed = ActionRegistry::from_keymap_str(&reg.to_toml(), &empty_plugins()).unwrap();
    assert!(reparsed.conflicts().is_empty());
    assert_eq!(reparsed.key_for("core.open_find"), Some("Ctrl+H"));
    assert_eq!(reparsed.key_for("core.toggle_runs"), Some("Ctrl+K"));
}

#[test]
fn toggle_studio_action_is_registered_and_protected() {
    let assert_consistent = |reg: &ActionRegistry| {
        for act in reg.all_actions() {
            match (&act.active_key, reg.key_spec_for(&act.id)) {
                (Some(k), Some(spec)) => {
                    assert_eq!(spec.canonical(), *k, "active_key matches canonical spec for {}", act.id);
                    assert_eq!(
                        reg.resolve(act.scope, spec),
                        Some(act.id.as_str()),
                        "every active_key must resolve back to its own action ({})",
                        act.id
                    );
                }
                (None, None) => {}
                other => panic!("inconsistent active_key/spec for {}: {other:?}", act.id),
            }
        }
    };

    let mut reg = ActionRegistry::default_only();
    let chord = KeySpec::parse("Ctrl+Shift+D").unwrap();
    assert_eq!(reg.resolve(ActionScope::Global, &chord), Some("core.toggle_studio"));
    assert_eq!(reg.key_for("core.toggle_studio"), Some("Ctrl+Shift+D"));
    let def = reg.action("core.toggle_studio").expect("core.toggle_studio registered");
    assert_eq!(def.scope, ActionScope::Global);
    assert_eq!(def.label, "Studio");
    assert_eq!(def.bank, None, "core.toggle_studio is not pinned to a map bar bank by default");
    assert_consistent(&reg);

    // Unbinding via keymap.toml ("", "none") is refused.
    for (toml, needle) in [
        ("[keys.global]\n\"core.toggle_studio\" = \"\"\n", "cannot unbind 'core.toggle_studio'"),
        ("[keys.global]\n\"core.toggle_studio\" = \"none\"\n", "cannot unbind 'core.toggle_studio'"),
    ] {
        let err = ActionRegistry::from_keymap_str(toml, &empty_plugins()).unwrap_err();
        assert!(err.contains(needle), "expected '{needle}' in '{err}'");
    }

    // Unbinding via ActionRegistry::unbind is refused and leaves Ctrl+Shift+D intact.
    assert!(reg.unbind("core.toggle_studio").unwrap_err().contains("cannot unbind"));
    assert_eq!(reg.key_for("core.toggle_studio"), Some("Ctrl+Shift+D"));

    // Colliding override restores Ctrl+Shift+D even when another override tries to steal it.
    let reg_coll = ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.toggle_studio\" = \"Ctrl+K\"\n\"core.toggle_chat\" = \"Ctrl+Shift+D\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(reg_coll.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(reg_coll.key_for("core.toggle_studio"), Some("Ctrl+Shift+D"));
    assert_eq!(reg_coll.resolve(ActionScope::Global, &chord), Some("core.toggle_studio"));
    assert_eq!(reg_coll.key_for("core.toggle_chat"), None);
    assert_consistent(&reg_coll);

    // Chain eviction across all three protected actions restores all three cleanly.
    let reg_chain = ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.toggle_studio\" = \"Ctrl+K\"\n\"core.toggle_settings\" = \"Ctrl+Shift+D\"\n\"core.guide\" = \"Ctrl+,\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(reg_chain.key_for("core.toggle_studio"), Some("Ctrl+Shift+D"));
    assert_eq!(reg_chain.key_for("core.toggle_settings"), Some("Ctrl+,"));
    assert_eq!(reg_chain.key_for("core.guide"), Some("F1"));
    assert_consistent(&reg_chain);
}

#[test]
fn command_palette_action_registered_and_unbind_protected() {
    assert_eq!(CoreAction::ALL.len(), 65, "65 core actions including CommandPalette, LaunchFresh, LibraryHub, TruthRules, SetAsHome, ImportReferences, LookUpWork, Forward, TogglePin, ToggleProperties, ToggleLikeThis, ToggleFiles, TogglePdfCover and OpenLinkBrowser");
    assert_eq!(CoreAction::CommandPalette.id(), "core.command_palette");
    assert_eq!(CoreAction::CommandPalette.default_key(), Some("Ctrl+P"));
    assert_eq!(CoreAction::CommandPalette.scope(), ActionScope::Global);
    assert_eq!(CoreAction::CommandPalette.label(), "command palette");
    assert_eq!(CoreAction::CommandPalette.default_bank(), None);
    assert!(CoreAction::CommandPalette.unbind_protected());

    let mut reg = ActionRegistry::default_only();
    let chord = KeySpec::parse("Ctrl+P").unwrap();
    assert_eq!(reg.resolve(ActionScope::Global, &chord), Some("core.command_palette"));
    assert_eq!(reg.key_for("core.command_palette"), Some("Ctrl+P"));

    // Unbinding via keymap.toml ("", "none") or ActionRegistry::unbind is refused.
    for (toml, needle) in [
        ("[keys.global]\n\"core.command_palette\" = \"\"\n", "cannot unbind 'core.command_palette'"),
        ("[keys.global]\n\"core.command_palette\" = \"none\"\n", "cannot unbind 'core.command_palette'"),
    ] {
        let err = ActionRegistry::from_keymap_str(toml, &empty_plugins()).unwrap_err();
        assert!(err.contains(needle), "expected '{needle}' in '{err}'");
    }
    assert!(reg.unbind("core.command_palette").unwrap_err().contains("cannot unbind"));
    assert_eq!(reg.key_for("core.command_palette"), Some("Ctrl+P"));

    // Colliding override restores Ctrl+P even when another override tries to steal it.
    let reg_coll = ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.command_palette\" = \"Ctrl+K\"\n\"core.toggle_chat\" = \"Ctrl+P\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(reg_coll.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(reg_coll.key_for("core.command_palette"), Some("Ctrl+P"));
    assert_eq!(reg_coll.resolve(ActionScope::Global, &chord), Some("core.command_palette"));
    assert_eq!(reg_coll.key_for("core.toggle_chat"), None);
}

#[test]
fn forward_and_toggle_pin_actions_registered_and_rebindable() {
    assert_eq!(CoreAction::Forward.id(), "core.forward");
    assert_eq!(CoreAction::Forward.default_key(), Some("Alt+→"));
    assert_eq!(CoreAction::Forward.scope(), ActionScope::Map);
    assert_eq!(CoreAction::Forward.label(), "forward");
    assert_eq!(CoreAction::Forward.default_bank(), None);

    assert_eq!(CoreAction::TogglePin.id(), "core.toggle_pin");
    assert_eq!(CoreAction::TogglePin.default_key(), Some("Ctrl+D"));
    assert_eq!(CoreAction::TogglePin.scope(), ActionScope::Map);
    assert_eq!(CoreAction::TogglePin.label(), "pin / unpin page");
    assert_eq!(CoreAction::TogglePin.default_bank(), None);

    let reg = ActionRegistry::default_only();
    let alt_right = KeySpec::parse("Alt+Right").unwrap();
    let ctrl_d = KeySpec::parse("Ctrl+D").unwrap();
    assert_eq!(reg.resolve(ActionScope::Map, &alt_right), Some("core.forward"));
    assert_eq!(reg.resolve(ActionScope::Map, &ctrl_d), Some("core.toggle_pin"));

    let rebound = ActionRegistry::from_keymap_str(
        "[keys.map]\n\"core.forward\" = \"Alt+F\"\n\"core.toggle_pin\" = \"Ctrl+Shift+B\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(rebound.key_for("core.forward"), Some("Alt+F"));
    assert_eq!(rebound.key_for("core.toggle_pin"), Some("Ctrl+Shift+B"));
}

#[test]
fn toggle_properties_action_is_registered_and_rebindable() {
    let reg = ActionRegistry::default_only();
    assert_eq!(CoreAction::ALL.len(), 65, "65 built-in core actions including core.open_link_browser, core.toggle_properties, core.toggle_pdf_cover, core.launch_fresh, core.library_hub, core.truth_rules, core.set_as_home, core.import_references and core.look_up_work");
    let act = reg.action("core.toggle_properties").expect("core.toggle_properties registered");
    assert_eq!(act.scope, ActionScope::Map);
    assert_eq!(act.label, "edit properties");
    assert_eq!(act.default_key.as_deref(), Some("Ctrl+I"));
    assert_eq!(act.active_key.as_deref(), Some("Ctrl+I"));
    assert_eq!(act.bank, None);

    let ctrl_i = KeySpec::parse("Ctrl+I").unwrap();
    assert_eq!(reg.resolve(ActionScope::Map, &ctrl_i), Some("core.toggle_properties"));

    let rebound = ActionRegistry::from_keymap_str(
        "[keys.map]\n\"core.toggle_properties\" = \"F7\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert!(rebound.conflicts().is_empty(), "{:?}", rebound.conflicts());
    assert_eq!(rebound.key_for("core.toggle_properties"), Some("F7"));
    assert_eq!(rebound.resolve(ActionScope::Map, &KeySpec::parse("F7").unwrap()), Some("core.toggle_properties"));
    assert_eq!(rebound.resolve(ActionScope::Map, &ctrl_i), None);
}

#[test]
fn launch_fresh_is_registered_palette_only() {
    let reg = ActionRegistry::default_only();
    let core = CoreAction::from_id("core.launch_fresh").expect("core.launch_fresh exists");
    assert_eq!(core.scope(), ActionScope::Global);
    assert_eq!(core.label(), "launch new-user test window");
    assert_eq!(core.default_bank(), None);

    let act = reg.action("core.launch_fresh").expect("core.launch_fresh in default_only()");
    assert_eq!(act.kind, ActionKind::Core);
    assert_eq!(act.scope, ActionScope::Global);
    assert_eq!(act.label, "launch new-user test window");
    assert_eq!(act.default_key, None, "palette-only core action has no default key");
    assert_eq!(act.active_key, None, "palette-only core action starts unbound");
    assert_eq!(act.bank, None);
    assert_eq!(reg.key_for("core.launch_fresh"), None);
    assert!(!reg.to_toml().contains("core.launch_fresh"), "unbound palette-only action omitted from keymap.toml");

    // User can still bind it via keymap.toml, round-trip to_toml(), and reset_to_defaults returns it to None.
    let mut rebound = ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.launch_fresh\" = \"Ctrl+Shift+N\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(rebound.key_for("core.launch_fresh"), Some("Ctrl+Shift+N"));
    assert_eq!(
        rebound.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+Shift+N").unwrap()),
        Some("core.launch_fresh")
    );
    let toml_out = rebound.to_toml();
    assert!(toml_out.contains("\"core.launch_fresh\" = \"Ctrl+Shift+N\""), "bound override emitted: {toml_out}");
    let reloaded = ActionRegistry::from_keymap_str(&toml_out, &empty_plugins()).unwrap();
    assert_eq!(reloaded.key_for("core.launch_fresh"), Some("Ctrl+Shift+N"));
    rebound.reset_to_defaults();
    assert_eq!(rebound.key_for("core.launch_fresh"), None);
    assert!(!rebound.to_toml().contains("core.launch_fresh"), "reset action omitted from keymap.toml");
}

#[test]
fn k3_ctrl_o_find_alias_respects_keymap_overrides() {
    let ctrl_o = KeySpec::parse("Ctrl+O").unwrap();
    let ctrl_k = KeySpec::parse("Ctrl+K").unwrap();
    let ctrl_alt_o = KeySpec::parse("Ctrl+Alt+O").unwrap();

    // Default: Ctrl+K and Ctrl+O both resolve to core.open_find in Global;
    // core.open_find's active_key stays Ctrl+K; core.open_file is Ctrl+Alt+O in Map.
    let reg = ActionRegistry::default_only();
    assert!(reg.conflicts().is_empty(), "{:?}", reg.conflicts());
    assert_eq!(reg.key_for("core.open_find"), Some("Ctrl+K"));
    assert_eq!(reg.key_for("core.open_file"), Some("Ctrl+Alt+O"));
    assert_eq!(reg.resolve(ActionScope::Global, &ctrl_k), Some("core.open_find"));
    assert_eq!(reg.resolve(ActionScope::Global, &ctrl_o), Some("core.open_find"));
    assert_eq!(reg.resolve(ActionScope::Map, &ctrl_alt_o), Some("core.open_file"));

    // User rebinds core.open_file = "Ctrl+O" in map scope: override wins, Global Ctrl+O stops opening Find.
    let map_override = ActionRegistry::from_keymap_str(
        "[keys.map]\n\"core.open_file\" = \"Ctrl+O\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert!(map_override.conflicts().is_empty(), "{:?}", map_override.conflicts());
    assert_eq!(map_override.resolve(ActionScope::Global, &ctrl_o), None);
    assert_eq!(map_override.resolve(ActionScope::Map, &ctrl_o), Some("core.open_file"));

    // User binds another action to Ctrl+O in global scope: override wins.
    let global_override = ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.toggle_health\" = \"Ctrl+O\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert!(global_override.conflicts().is_empty(), "{:?}", global_override.conflicts());
    assert_eq!(global_override.resolve(ActionScope::Global, &ctrl_o), Some("core.toggle_health"));

    // User rebinds core.open_find: Ctrl+O does not stay hard-wired to Find.
    let rebound_find = ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.open_find\" = \"Ctrl+F\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(rebound_find.resolve(ActionScope::Global, &ctrl_o), None);
    assert_eq!(rebound_find.resolve(ActionScope::Global, &KeySpec::parse("Ctrl+F").unwrap()), Some("core.open_find"));

    // User unbinds core.open_find: Ctrl+O does not stay hard-wired to Find.
    let unbound_find = ActionRegistry::from_keymap_str(
        "[keys.global]\n\"core.open_find\" = \"\"\n",
        &empty_plugins(),
    )
    .unwrap();
    assert_eq!(unbound_find.resolve(ActionScope::Global, &ctrl_o), None);
}

#[test]
fn k4_bank_names_and_default_banks() {
    assert_eq!(BANK_NAMES, &["page", "move", "ai", "open", "view"]);

    // PAGE holds editing actions only (no AI actions).
    for act in [
        CoreAction::Delete,
        CoreAction::Rename,
        CoreAction::Add,
        CoreAction::Write,
        CoreAction::Label,
        CoreAction::Stance,
        CoreAction::Question,
        CoreAction::Hold,
        CoreAction::DropHeld,
    ] {
        assert_eq!(act.default_bank(), Some("page"), "{act:?} belongs in page");
    }

    // AI holds ask, agent, expand, chat, debrief, runs, review, accept, put_back.
    for act in [
        CoreAction::Ask,
        CoreAction::Agent,
        CoreAction::Expand,
        CoreAction::ToggleChat,
        CoreAction::ToggleDebrief,
        CoreAction::ToggleRuns,
        CoreAction::OpenReview,
        CoreAction::Accept,
        CoreAction::PutBack,
    ] {
        assert_eq!(act.default_bank(), Some("ai"), "{act:?} belongs in ai");
        assert_ne!(act.default_bank(), Some("page"), "{act:?} must not be in page");
        assert_ne!(act.default_bank(), Some("open"), "{act:?} must not be in open");
    }

    // OPEN holds guide, health, settings, files.
    for act in [
        CoreAction::Guide,
        CoreAction::ToggleHealth,
        CoreAction::ToggleSettings,
        CoreAction::ToggleFiles,
    ] {
        assert_eq!(act.default_bank(), Some("open"), "{act:?} belongs in open");
    }
}

#[test]
fn k4_keymap_supports_ai_bank_roundtrip() {
    let raw = "[bar.banks]\nai = [\"core.ask\", \"core.open_review\"]\n";
    let mut reg = ActionRegistry::from_keymap_str(raw, &empty_plugins()).expect("ai bank parses");
    assert!(reg.warnings().is_empty(), "expected 0 warnings, got {:?}", reg.warnings());
    assert_eq!(
        reg.bar().banks.get("ai").map(Vec::as_slice),
        Some(&["core.ask".to_string(), "core.open_review".to_string()][..])
    );

    reg.reorder_bar_bank("ai", vec!["core.open_review".into(), "core.ask".into()])
        .expect("reorder_bar_bank accepts ai");
    let toml_out = reg.to_toml();
    assert!(toml_out.contains("ai = [\"core.open_review\", \"core.ask\"]"), "writer emits ai bank:\n{toml_out}");

    let reloaded = ActionRegistry::from_keymap_str(&toml_out, &empty_plugins()).expect("reloaded ai bank parses");
    assert!(reloaded.warnings().is_empty(), "expected 0 warnings after roundtrip, got {:?}", reloaded.warnings());
    assert_eq!(
        reloaded.bar().banks.get("ai").map(Vec::as_slice),
        Some(&["core.open_review".to_string(), "core.ask".to_string()][..])
    );
}
