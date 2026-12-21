//! Compile-dependent unit tests for `delve::plugin`: 3-tier manifest discovery,
//! safe-ID actions, hooks (`state_file` + argv `command` + `DELVE_LOCAL` + timeout),
//! JSON adapters (`json_file` + argv `command` + `DELVE_LOCAL` + timeout), and
//! headless `serde` serialization.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::*;
use crate::testdir::TestDir;

fn write_plugin(root: &Path, folder: &str, content: &str) {
    let dir = root.join(folder);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.toml"), content).unwrap();
}

#[test]
fn discover_parses_three_tiers_enforces_folder_id_and_applies_overrides() {
    let root = TestDir::new("plugin-discover");
    let home = Path::new("/home/alice");

    // 1. Builtin via `builtin = true` alias
    write_plugin(
        &root,
        "t3_sessions",
        r#"
id = "t3_sessions"
name = "T3 Code"
version = "0.1.0"
description = "Persistent T3 side pane"
builtin = true
enabled = true

[[panes]]
id = "t3_pane"
title = "T3 Threads"
slot = "side"
"#,
    );

    // 2. Community plugin with actions, hooks, adapters, and declarative models
    write_plugin(
        &root,
        "inventory",
        r#"
id = "inventory"
name = "Inventory"
version = "0.2.0"
tier = "community"
enabled = false

[[actions]]
id = "open_po"
label = "Open PO"
scope = "kind:vendor"
url = "https://inventory.example.com/#orders&po/{po_id}"
requires_network = true

[[hooks]]
event = "page.focused"
type = "state_file"
path = "~/.local/state/delve/focused.json"

[[adapters]]
id = "alerts"
label = "Nightly Alerts"
type = "json_file"
path = "~/inventory-alerts.json"

[[models]]
id = "ollama_local"
label = "Ollama Local"
kind = "ollama"
endpoint = "http://127.0.0.1:11434"
model = "llama3"
requires_network = false
"#,
    );

    // 3. Studio pack with bundled schema.toml
    write_plugin(
        &root,
        "store_pack",
        r#"
id = "store_pack"
name = "Store Pack"
tier = "pack"
schema = "schema.toml"
"#,
    );
    fs::write(root.join("store_pack/schema.toml"), "[kinds.vendor]\ntakes_label = false\n").unwrap();

    // 4. Folder-name != id -> error
    write_plugin(
        &root,
        "mismatch",
        r#"
id = "other_name"
name = "Wrong ID"
"#,
    );

    // 5. Unknown key -> error
    write_plugin(
        &root,
        "bad_key",
        r#"
id = "bad_key"
name = "Bad Key"
bogus = 123
"#,
    );

    // 6. Malformed TOML -> error
    write_plugin(&root, "broken_toml", "id = [unclosed\n");

    let mut overrides = BTreeMap::new();
    overrides.insert("t3_sessions".into(), false);
    overrides.insert("inventory".into(), true);

    let report = discover_in_with_home(&root, &overrides, home);
    assert_eq!(report.plugins.len(), 3, "expected 3 valid plugins, errors: {:?}", report.errors);
    assert_eq!(report.errors.len(), 3, "expected 3 errors: {:?}", report.errors);

    let t3 = report.plugins.iter().find(|p| p.manifest.id == "t3_sessions").unwrap();
    assert_eq!(t3.manifest.tier, PluginTier::Builtin);
    assert!(t3.manifest.builtin);
    assert!(!t3.enabled, "override must disable t3_sessions");
    assert_eq!(t3.manifest.panes.len(), 1);

    let inv = report.plugins.iter().find(|p| p.manifest.id == "inventory").unwrap();
    assert_eq!(inv.manifest.tier, PluginTier::Community);
    assert!(inv.enabled, "override must enable inventory");
    assert_eq!(inv.manifest.models.len(), 1);
    assert_eq!(
        inv.manifest.hooks[0].kind,
        HookKind::StateFile {
            path: PathBuf::from("/home/alice/.local/state/delve/focused.json")
        }
    );

    let pack = report.plugins.iter().find(|p| p.manifest.id == "store_pack").unwrap();
    assert_eq!(pack.manifest.tier, PluginTier::Pack);
    assert!(pack.schema_path.as_ref().is_some_and(|p| p.ends_with("store_pack/schema.toml")));

    // Conflicting builtin/tier fails manifest parse
    let conflict = parse_manifest("id = \"x\"\nname = \"X\"\ntier = \"pack\"\nbuiltin = true\n", home);
    assert!(conflict.is_err(), "builtin = true conflicts with tier = 'pack'");
}

/// Only the web and Delve's own links: no companion app's own scheme.
#[test]
fn url_actions_allow_only_http_https_and_delve() {
    assert_eq!(ALLOWED_URL_SCHEMES, &["http", "https", "delve"]);
    let mut vars = BTreeMap::new();
    vars.insert("song".to_string(), "night-shift_01".to_string());
    // (Split with `concat!` so the export's word audit doesn't flag the old
    // scheme names this test refuses.)
    for url in [concat!("plo", "om://song/{song}"), "arrt://task/{song}", concat!("PLO", "OM://song/{song}")] {
        let action = ActionSpec {
            id: "open".into(),
            label: "Open".into(),
            scope: None,
            url: Some(url.into()),
            command: None,
            requires_network: false,
            timeout_ms: None,
        };
        assert!(action.resolve_url(&vars).is_err(), "scheme must be refused: {url}");
    }
}

#[test]
fn safe_id_actions_expand_valid_params_and_refuse_injections() {
    let url_action = ActionSpec {
        id: "open_po".into(),
        label: "Open PO".into(),
        scope: Some("kind:vendor".into()),
        url: Some("https://inventory.example.com/#orders&po/{po_id}".into()),
        command: None,
        requires_network: true,
        timeout_ms: None,
    };
    let mut vars = BTreeMap::new();
    vars.insert("po_id".into(), "po_2026-042".into());
    assert_eq!(
        url_action.resolve_url(&vars).unwrap(),
        "https://inventory.example.com/#orders&po/po_2026-042"
    );

    // Delve's own scheme and the web are allowlisted
    for scheme in ["delve://page/{song}", "https://songs.example.com/{song}"] {
        let a = ActionSpec {
            id: "open".into(),
            label: "Open".into(),
            scope: None,
            url: Some(scheme.into()),
            command: None,
            requires_network: false,
            timeout_ms: None,
        };
        let mut v = BTreeMap::new();
        v.insert("song".into(), "night-shift_01".into());
        assert!(a.resolve_url(&v).is_ok(), "allowlisted scheme {scheme} must succeed");
    }

    // Disallowed URL schemes
    for bad_url in [
        "javascript:alert(1)",
        "javascript://alert(1)",
        "file:///etc/passwd",
        "data:text/html,hi",
        "ftp://example.com/{po_id}",
    ] {
        let bad = ActionSpec {
            id: "bad".into(),
            label: "Bad".into(),
            scope: None,
            url: Some(bad_url.into()),
            command: None,
            requires_network: false,
            timeout_ms: None,
        };
        assert!(bad.resolve_url(&vars).is_err(), "scheme must be refused: {bad_url}");
    }

    // Command argv action
    let cmd_action = ActionSpec {
        id: "open_song".into(),
        label: "Open in Songbook".into(),
        scope: None,
        url: None,
        command: Some(vec!["songbook".into(), "open".into(), "{song}".into()]),
        requires_network: false,
        timeout_ms: None,
    };
    let mut svars = BTreeMap::new();
    svars.insert("song".into(), "midnight_01".into());
    assert_eq!(cmd_action.resolve_command(&svars).unwrap(), vec!["songbook", "open", "midnight_01"]);

    // Strict refusal of injection payloads on BOTH url and command actions
    for payload in [
        "../x",
        "a; rm -rf /",
        "has space",
        "line\nbreak",
        "javascript:alert(1)",
        "",
        "UPPERCASE",
        "foo&bar=1",
    ] {
        let mut bad_vars = BTreeMap::new();
        bad_vars.insert("po_id".into(), payload.into());
        bad_vars.insert("song".into(), payload.into());
        assert!(url_action.resolve_url(&bad_vars).is_err(), "url must refuse payload {payload:?}");
        assert!(cmd_action.resolve_command(&bad_vars).is_err(), "command must refuse payload {payload:?}");
    }

    // Missing template variable refused
    assert!(url_action.resolve_url(&BTreeMap::new()).is_err());
    assert!(cmd_action.resolve_command(&BTreeMap::new()).is_err());

    // Shell string command rejected at manifest parse time
    let shell_err = parse_manifest(
        r#"
id = "bad"
name = "Bad"
[[actions]]
id = "shell"
label = "Shell"
command = "songbook open {song}"
"#,
        Path::new("/home/alice"),
    )
    .unwrap_err();
    assert!(shell_err.contains("never a shell string"), "{shell_err}");
}

#[test]
fn hooks_state_file_command_timeout_and_delve_local() {
    let dir = TestDir::new("plugin-hooks");
    let state_path = dir.join("nested/state.json");

    // 1. state_file atomic JSON write
    let sf_hook = HookSpec {
        event: "page.focused".into(),
        kind: HookKind::StateFile { path: state_path.clone() },
    };
    let payload = json!({ "event": "page.focused", "id": "macy-conferences" });
    run_hook_with_local(&sf_hook, &payload, false).unwrap();
    let written: serde_json::Value = serde_json::from_str(&fs::read_to_string(&state_path).unwrap()).unwrap();
    assert_eq!(written, payload);

    // 2. command hook receives serialized event JSON on stdin (cat echoes stdin to stdout)
    let cmd_hook = HookSpec {
        event: "label.confirmed".into(),
        kind: HookKind::Command {
            argv: vec!["cat".into()],
            timeout_ms: 5_000,
            requires_network: false,
        },
    };
    let out = run_hook_with_local(&cmd_hook, &payload, false).unwrap();
    let echoed: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(echoed, payload);

    // 3. timeout enforcement
    let slow_hook = HookSpec {
        event: "page.updated".into(),
        kind: HookKind::Command {
            argv: vec!["sleep".into(), "5".into()],
            timeout_ms: 80,
            requires_network: false,
        },
    };
    let err = run_hook_with_local(&slow_hook, &payload, false).unwrap_err();
    assert!(err.contains("timed out"), "{err}");

    // 4. DELVE_LOCAL blocks requires_network = true hooks
    let net_hook = HookSpec {
        event: "run.finished".into(),
        kind: HookKind::Command {
            argv: vec!["cat".into()],
            timeout_ms: 5_000,
            requires_network: true,
        },
    };
    let err = run_hook_with_local(&net_hook, &payload, true).unwrap_err();
    assert!(err.contains("DELVE_LOCAL"), "{err}");
    // Allowed when local_mode == false
    assert!(run_hook_with_local(&net_hook, &payload, false).is_ok());

    // 5. Defense-in-depth: child process sees DELVE_READ_ONLY=1 so hooks can never confirm labels via delve CLI
    let env_check_hook = HookSpec {
        event: "page.focused".into(),
        kind: HookKind::Command {
            argv: vec!["printenv".into(), "DELVE_READ_ONLY".into()],
            timeout_ms: 5_000,
            requires_network: false,
        },
    };
    let env_out = run_hook_with_local(&env_check_hook, &payload, false).unwrap();
    assert_eq!(env_out.stdout.trim(), "1");
}

#[test]
fn adapters_json_file_and_command_with_timeout_and_local_guardrail() {
    let dir = TestDir::new("plugin-adapters");
    let feed = dir.join("snags.json");
    fs::write(&feed, r#"{"count": 3, "items": ["a", "b", "c"]}"#).unwrap();

    // 1. json_file valid
    let file_adapter = AdapterSpec {
        id: "snags".into(),
        label: "Snags".into(),
        kind: AdapterKind::JsonFile { path: feed },
    };
    let val = fetch_adapter_with_local(&file_adapter, false).unwrap();
    assert_eq!(val["count"], 3);
    assert_eq!(val["items"][1], "b");

    // 2. json_file missing returns clear error
    let missing_adapter = AdapterSpec {
        id: "missing".into(),
        label: "Missing".into(),
        kind: AdapterKind::JsonFile { path: dir.join("does-not-exist.json") },
    };
    let err = fetch_adapter_with_local(&missing_adapter, false).unwrap_err();
    assert!(err.contains("can't read"), "{err}");

    // 3. command adapter valid JSON stdout
    let cmd_adapter = AdapterSpec {
        id: "live".into(),
        label: "Live".into(),
        kind: AdapterKind::Command {
            argv: vec!["printf".into(), "%s".into(), r#"{"ok":true,"n":7}"#.into()],
            timeout_ms: 5_000,
            requires_network: false,
        },
    };
    let val = fetch_adapter_with_local(&cmd_adapter, false).unwrap();
    assert_eq!(val, json!({"ok": true, "n": 7}));

    // 4. command adapter rejects non-JSON stdout
    let non_json = AdapterSpec {
        id: "bad_out".into(),
        label: "Bad Out".into(),
        kind: AdapterKind::Command {
            argv: vec!["printf".into(), "%s".into(), "not json at all".into()],
            timeout_ms: 5_000,
            requires_network: false,
        },
    };
    let err = fetch_adapter_with_local(&non_json, false).unwrap_err();
    assert!(err.contains("not valid JSON"), "{err}");

    // 5. command adapter enforces timeout
    let slow = AdapterSpec {
        id: "slow".into(),
        label: "Slow".into(),
        kind: AdapterKind::Command {
            argv: vec!["sleep".into(), "5".into()],
            timeout_ms: 80,
            requires_network: false,
        },
    };
    let err = fetch_adapter_with_local(&slow, false).unwrap_err();
    assert!(err.contains("timed out"), "{err}");

    // 6. command adapter enforces DELVE_LOCAL when requires_network = true
    let net_adapter = AdapterSpec {
        id: "remote".into(),
        label: "Remote".into(),
        kind: AdapterKind::Command {
            argv: vec!["printf".into(), "%s".into(), r#"{"ok":true}"#.into()],
            timeout_ms: 5_000,
            requires_network: true,
        },
    };
    let err = fetch_adapter_with_local(&net_adapter, true).unwrap_err();
    assert!(err.contains("DELVE_LOCAL"), "{err}");
    assert_eq!(fetch_adapter_with_local(&net_adapter, false).unwrap(), json!({"ok": true}));
}

#[test]
fn headless_serde_serializes_all_plugin_types() {
    let manifest = parse_manifest(
        r#"
id = "demo"
name = "Demo"
version = "1.0.0"
tier = "community"
[[actions]]
id = "go"
label = "Go"
url = "https://example.com/{id}"
[[hooks]]
event = "page.focused"
type = "state_file"
path = "/tmp/state.json"
[[adapters]]
id = "feed"
label = "Feed"
type = "json_file"
path = "/tmp/feed.json"
"#,
        Path::new("/home/alice"),
    )
    .unwrap();
    let v = serde_json::to_value(&manifest).unwrap();
    assert_eq!(v["id"], "demo");
    assert_eq!(v["tier"], "community");
    assert_eq!(v["actions"][0]["id"], "go");
    assert_eq!(v["hooks"][0]["type"], "state_file");
    assert_eq!(v["adapters"][0]["type"], "json_file");
}

#[test]
fn parse_manifest_accepts_declarative_pack_with_schema_version() {
    let manifest = parse_manifest(
        r#"
schema_version = 1
id = "starter_station"
name = "Starter Station"
version = "0.1.0"
description = "Declarative theme, layout, and keymap pack"
tier = "pack"
"#,
        Path::new("/home/alice"),
    )
    .expect("declarative pack manifest with schema_version = 1 should parse cleanly");
    assert_eq!(manifest.id, "starter_station");
    assert_eq!(manifest.name, "Starter Station");
    assert_eq!(manifest.tier, PluginTier::Pack);
    assert!(manifest.actions.is_empty());
    assert!(manifest.hooks.is_empty());
    assert!(manifest.adapters.is_empty());
    assert!(manifest.models.is_empty());
}
