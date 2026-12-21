//! Phase 5e: Action Registry + `keymap.toml` / `[bar]` config seam and `delve actions` CLI.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;
use serde_json::Value;

fn delve_run(args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args);
    common::isolate(&mut command);
    for (k, v) in env {
        command.env(k, v);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

fn stdout_str(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr_str(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn write_keymap(xdg_config: &Path, content: &str) {
    let dir = xdg_config.join("delve");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("keymap.toml"), content).unwrap();
}

fn write_plugin(xdg_config: &Path, folder: &str, content: &str) {
    let dir = xdg_config.join("delve/plugins").join(folder);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.toml"), content).unwrap();
}

#[test]
fn actions_cli_defaults_json_and_text() {
    let dir = TestDir::new("actions-defaults");
    let xdg = dir.join("xdg");
    fs::create_dir_all(&xdg).unwrap();
    let xdg_s = xdg.to_str().unwrap();

    let out = delve_run(&["actions", "--json"], &[("XDG_CONFIG_HOME", xdg_s)]);
    assert!(out.status.success(), "delve actions --json failed: {}", stderr_str(&out));

    let v: Value = serde_json::from_str(&stdout_str(&out)).expect("valid JSON");
    let actions = v["actions"].as_array().expect("actions array");
    assert!(actions.len() >= 49, "expected all built-in core actions, got {}", actions.len());

    let find_action = |id: &str| -> &Value {
        actions
            .iter()
            .find(|a| a["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("missing action '{id}'"))
    };

    assert_eq!(find_action("core.quit")["active_key"], "Ctrl+Q");
    assert_eq!(find_action("core.quit")["scope"], "global");
    assert_eq!(find_action("core.open_find")["active_key"], "Ctrl+K");
    assert_eq!(find_action("core.open_find")["scope"], "global");
    assert_eq!(find_action("core.toggle_line")["active_key"], "Ctrl+Shift+O");
    assert_eq!(find_action("core.toggle_line")["scope"], "global");
    assert_eq!(find_action("core.guide")["active_key"], "F1");
    assert_eq!(find_action("core.toggle_settings")["active_key"], "Ctrl+,");
    assert_eq!(find_action("core.toggle_timeline")["active_key"], "T");
    assert_eq!(find_action("core.toggle_timeline")["scope"], "map");
    assert_eq!(find_action("core.ask")["active_key"], "?");
    assert_eq!(find_action("core.agent")["active_key"], "/");
    assert_eq!(find_action("core.expand")["active_key"], "Ctrl+Shift+E");
    assert_eq!(find_action("core.label")["active_key"], "Ctrl+L");
    assert_eq!(find_action("core.open_review")["active_key"], "Ctrl+R");

    assert_eq!(v["bar"]["hidden"], false);
    assert_eq!(v["bar"]["hide"].as_array().unwrap().len(), 0);
    assert_eq!(v["conflicts"].as_array().unwrap().len(), 0);
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0);

    // Human-readable forms `delve actions` and `delve actions list`.
    for args in [&["actions"][..], &["actions", "list"][..]] {
        let txt = delve_run(args, &[("XDG_CONFIG_HOME", xdg_s)]);
        assert!(txt.status.success(), "{args:?} failed: {}", stderr_str(&txt));
        let s = stdout_str(&txt);
        assert!(s.contains("core.toggle_timeline"), "{s}");
        assert!(s.contains("core.open_find"), "{s}");
        assert!(s.contains("core.guide"), "{s}");
    }
}

#[test]
fn actions_cli_keymap_overrides_and_bar_config() {
    let dir = TestDir::new("actions-overrides");
    let xdg = dir.join("xdg");
    write_plugin(
        &xdg,
        "inventory",
        r#"
id = "inventory"
name = "Inventory Bridge"
enabled = true

[[actions]]
id = "open_po"
label = "Open PO"
scope = "kind:vendor"
url = "https://inventory.example.com/po/{po_id}"
requires_network = true
"#,
    );
    write_keymap(
        &xdg,
        r#"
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
hidden = false
hide = ["core.expand"]

[bar.banks]
view = ["core.toggle_timeline", "core.toggle_lineage", "plugin.inventory.open_po"]
"#,
    );
    let xdg_s = xdg.to_str().unwrap();

    let out = delve_run(&["actions", "--json"], &[("XDG_CONFIG_HOME", xdg_s)]);
    assert!(out.status.success(), "delve actions --json failed: {}", stderr_str(&out));

    let v: Value = serde_json::from_str(&stdout_str(&out)).expect("valid JSON");
    let actions = v["actions"].as_array().expect("actions array");
    let find_action = |id: &str| -> &Value {
        actions
            .iter()
            .find(|a| a["id"].as_str() == Some(id))
            .unwrap_or_else(|| panic!("missing action '{id}'"))
    };

    assert_eq!(find_action("core.toggle_timeline")["active_key"], "F6");
    assert_eq!(find_action("core.open_find")["active_key"], "Ctrl+F");
    assert_eq!(find_action("core.toggle_line")["active_key"], "Ctrl+Alt+O");
    assert!(find_action("core.expand")["active_key"].is_null(), "empty string unbinds");
    assert!(find_action("core.open_lens")["active_key"].is_null(), "none unbinds");
    assert_eq!(find_action("plugin.inventory.open_po")["active_key"], "Y");
    assert_eq!(find_action("plugin.inventory.open_po")["kind"], "plugin");

    assert_eq!(v["bar"]["hidden"], false);
    assert_eq!(v["bar"]["hide"], serde_json::json!(["core.expand"]));
    assert_eq!(
        v["bar"]["banks"]["view"],
        serde_json::json!(["core.toggle_timeline", "core.toggle_lineage", "plugin.inventory.open_po"])
    );
    assert_eq!(v["conflicts"].as_array().unwrap().len(), 0);
    assert_eq!(v["warnings"].as_array().unwrap().len(), 0);
}

#[test]
fn actions_cli_rejects_invalid_keymap_and_safety_rails() {
    let bad_cases = [
        ("unknown-top", "[bogus]\nx = \"y\"\n", "unknown"),
        ("unknown-bar-key", "[bar]\nbogus = true\n", "unknown"),
        ("unknown-keys-sub", "[keys.bogus]\n\"core.ask\" = \"F6\"\n", "unknown"),
        ("invalid-chord", "[keys]\n\"core.toggle_timeline\" = \"NotAKey\"\n", "NotAKey"),
        ("unknown-core", "[keys]\n\"core.does_not_exist\" = \"F6\"\n", "core.does_not_exist"),
        ("unbind-guide-empty", "[keys.global]\n\"core.guide\" = \"\"\n", "core.guide"),
        ("unbind-guide-none", "[keys.global]\n\"core.guide\" = \"none\"\n", "core.guide"),
        ("unbind-settings-empty", "[keys.global]\n\"core.toggle_settings\" = \"\"\n", "core.toggle_settings"),
        ("unbind-settings-none", "[keys.global]\n\"core.toggle_settings\" = \"none\"\n", "core.toggle_settings"),
        ("global-enter", "[keys.global]\n\"core.open_find\" = \"Enter\"\n", "global"),
        ("global-esc", "[keys.global]\n\"core.open_find\" = \"Esc\"\n", "global"),
        ("global-up", "[keys.global]\n\"core.open_find\" = \"↑\"\n", "global"),
        ("global-down", "[keys.global]\n\"core.open_find\" = \"↓\"\n", "global"),
        ("global-left", "[keys.global]\n\"core.open_find\" = \"←\"\n", "global"),
        ("global-right", "[keys.global]\n\"core.open_find\" = \"→\"\n", "global"),
    ];

    for (name, content, expect_err) in bad_cases {
        let dir = TestDir::new(&format!("actions-bad-{name}"));
        let xdg = dir.join("xdg");
        write_keymap(&xdg, content);
        let out = delve_run(&["actions", "--json"], &[("XDG_CONFIG_HOME", xdg.to_str().unwrap())]);
        assert!(
            !out.status.success(),
            "case '{name}' should have been rejected, got stdout: {}",
            stdout_str(&out)
        );
        let err = stderr_str(&out);
        assert!(
            err.contains("keymap.toml") && err.contains(expect_err),
            "case '{name}' expected keymap error mentioning '{expect_err}', got: {err}"
        );
    }
}

#[test]
fn actions_cli_records_conflicts_and_nonfatal_warnings() {
    let dir = TestDir::new("actions-conflicts-warnings");
    let xdg = dir.join("xdg");
    write_plugin(
        &xdg,
        "disabled_plug",
        r#"
id = "disabled_plug"
name = "Disabled Plugin"
enabled = false

[[actions]]
id = "run_it"
label = "Run It"
url = "https://example.com/{id}"
"#,
    );
    write_keymap(
        &xdg,
        r#"
[keys.map]
"core.toggle_timeline" = "F6"
"core.toggle_lineage" = "F6"
"plugin.disabled_plug.run_it" = "F7"
"plugin.missing.act" = "F8"
"workflow.morning_brief" = "F9"
"#,
    );

    let out = delve_run(&["actions", "--json"], &[("XDG_CONFIG_HOME", xdg.to_str().unwrap())]);
    assert!(out.status.success(), "conflicts and unknown plugins must be non-fatal: {}", stderr_str(&out));

    let v: Value = serde_json::from_str(&stdout_str(&out)).expect("valid JSON");
    let conflicts = v["conflicts"].as_array().expect("conflicts array");
    assert_eq!(conflicts.len(), 1, "expected 1 F6 conflict: {conflicts:?}");
    assert_eq!(conflicts[0]["key"], "F6");
    assert_eq!(conflicts[0]["scope"], "map");

    let warnings = v["warnings"].as_array().expect("warnings array");
    let joined: String = warnings
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(joined.contains("plugin.disabled_plug.run_it"), "missing disabled plugin warning: {joined}");
    assert!(joined.contains("plugin.missing.act"), "missing unknown plugin warning: {joined}");
    assert!(joined.contains("workflow.morning_brief"), "missing workflow warning: {joined}");
}

#[test]
fn actions_cli_respects_read_only_and_agent_walls() {
    let dir = TestDir::new("actions-walls");
    let xdg = dir.join("xdg");
    let lib = dir.join("lib");
    fs::create_dir_all(&xdg).unwrap();
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), "# Library\n").unwrap();
    let xdg_s = xdg.to_str().unwrap();
    let lib_s = lib.to_str().unwrap();

    // Allowed under DELVE_READ_ONLY.
    let ro = delve_run(&["actions", "--json"], &[("XDG_CONFIG_HOME", xdg_s), ("DELVE_READ_ONLY", "1")]);
    assert!(ro.status.success(), "DELVE_READ_ONLY should allow delve actions: {}", stderr_str(&ro));

    // Refused under DELVE_AGENT.
    let agent = delve_run(
        &["actions", "--json"],
        &[("XDG_CONFIG_HOME", xdg_s), ("DELVE_AGENT", lib_s), ("DELVE_DIR", lib_s)],
    );
    assert!(!agent.status.success(), "DELVE_AGENT must refuse delve actions");
    assert!(
        stderr_str(&agent).contains("agents can't use 'actions'"),
        "unexpected stderr under DELVE_AGENT: {}",
        stderr_str(&agent)
    );
}
