//! Compile-dependent unit tests for `delve::schema`: parsing, pack merging from
//! enabled user plugins, core truth-rule protection, typed field and link
//! validation, and headless `serde` serialization.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::*;
use crate::plugin::{discover_in_with_home, PluginManifest, PluginTier};
use crate::testdir::TestDir;

/// Every built-in kind word is protected: a `schema.toml` can't declare a
/// custom kind under a name `What::parse` already takes (7.5a review: `person`).
#[test]
fn every_built_in_kind_is_a_core_kind() {
    for what in What::ALL.into_iter().filter(|w| *w != What::Thing) {
        assert!(CORE_KINDS.contains(&what.word()), "CORE_KINDS is missing `{}`", what.word());
    }
}

#[test]
fn parse_valid_schema_and_serialize_headless() {
    let s = parse(
        r#"
name = "Catalog / Buying"
version = "1"
packs = ["inventory"]

[kinds.vendor]
takes_label = false
fields.inventory_vendor_id = { type = "text", required = true, safe_id = true }
fields.margin = { type = "number" }
fields.since = { type = "date" }
fields.tier = { type = "enum", values = ["a", "b"] }
fields.active = { type = "bool" }
fields.site = { type = "url" }

[links.supplies]
from_kinds = ["vendor"]
to_kinds = ["group", "vendor"]
require_source = true
allow_when = true
"#,
    )
    .unwrap();

    assert_eq!(s.name.as_deref(), Some("Catalog / Buying"));
    assert_eq!(s.packs, vec!["inventory"]);
    assert_eq!(s.kinds["vendor"].fields.len(), 6);
    assert!(s.links["supplies"].require_source);
    assert!(s.links["supplies"].allow_when);

    let json = serde_json::to_value(&s).unwrap();
    assert_eq!(json["kinds"]["vendor"]["fields"]["tier"]["type"], "enum");
    assert_eq!(json["links"]["supplies"]["allow_when"], true);
}

#[test]
fn rejects_redefining_builtin_kinds_and_link_words_and_unknown_keys() {
    for core_kind in ["claim", "question", "hunch", "position", "work", "group"] {
        let err = parse(&format!("[kinds.{core_kind}]\ntakes_label = false\n")).unwrap_err();
        assert!(err.contains("cannot redefine built-in kind"), "{core_kind}: {err}");
    }
    for core_link in ["for", "against", "influence", "funds", "steers", "own-words", "exposure", "inference", "pushed", "pulled", "via"] {
        let err = parse(&format!("[links.{core_link}]\nrequire_source = false\n")).unwrap_err();
        assert!(err.contains("cannot redefine built-in link word"), "{core_link}: {err}");
    }
    // 7.6a test 15: `crux` is built in, reserved as `served` is.
    assert!(CORE_LINK_WORDS.contains(&"crux"), "{CORE_LINK_WORDS:?}");
    let err = parse("[links.crux]\nrequire_source = false\n").unwrap_err();
    assert!(err.contains("cannot redefine built-in link word 'crux'"), "{err}");
    assert!(parse("mystery = 1\n").unwrap_err().contains("unknown key"));
    assert!(parse("[kinds.vendor]\nfields.x = { type = \"enum\" }\n").unwrap_err().contains("requires non-empty 'values'"));
    assert!(parse("[kinds.vendor]\nfields.x = { type = \"text\", values = [\"a\"] }\n").unwrap_err().contains("only allowed on enum"));
}

#[test]
fn load_for_library_merges_enabled_plugin_packs_and_rejects_disabled_packs() {
    let root = TestDir::new("schema-packs");
    let plugins_dir = root.join("plugins");
    let pack_dir = plugins_dir.join("store_pack");
    fs::create_dir_all(&pack_dir).unwrap();
    fs::write(
        pack_dir.join("plugin.toml"),
        "id = \"store_pack\"\nname = \"Store Pack\"\ntier = \"pack\"\nschema = \"schema.toml\"\n",
    )
    .unwrap();
    fs::write(
        pack_dir.join("schema.toml"),
        r#"
[kinds.vendor]
takes_label = false
fields.vendor_id = { type = "text", required = true, safe_id = true }

[links.supplies]
from_kinds = ["vendor"]
"#,
    )
    .unwrap();

    let lib_dir = root.join("library");
    fs::create_dir_all(lib_dir.join("pages")).unwrap();
    fs::write(
        lib_dir.join("schema.toml"),
        r#"
packs = ["store_pack"]

[kinds.deal]
takes_label = false
fields.cost = { type = "number", required = true }
"#,
    )
    .unwrap();

    // Enabled plugin pack merges cleanly
    let report = discover_in_with_home(&plugins_dir, &BTreeMap::new(), Path::new("/home/alice"));
    let merged = load_for_library(&lib_dir, &report.plugins).unwrap().expect("schema present");
    assert!(merged.kinds.contains_key("vendor"), "pack kind merged");
    assert!(merged.kinds.contains_key("deal"), "local kind merged");
    assert!(merged.links.contains_key("supplies"), "pack link merged");

    // Disabled plugin pack is rejected
    let mut off = BTreeMap::new();
    off.insert("store_pack".into(), false);
    let report_off = discover_in_with_home(&plugins_dir, &off, Path::new("/home/alice"));
    let err = load_for_library(&lib_dir, &report_off.plugins).unwrap_err();
    assert!(err.contains("disabled"), "{err}");

    // Missing plugin pack is rejected
    let err = load_for_library(&lib_dir, &[]).unwrap_err();
    assert!(err.contains("not installed"), "{err}");
    let _ = (PluginTier::Pack, PluginManifest::clone);
}

#[test]
fn date_and_url_helpers_validate_edge_cases() {
    assert!(valid_date("1948"));
    assert!(valid_date("Feb 2021"));
    assert!(valid_date("c. 375 BC"));
    assert!(valid_date("2024-02-29"));
    assert!(valid_date("2026-12-07"));
    assert!(!valid_date("2025-02-29"));
    assert!(!valid_date("2026-13-01"));
    assert!(!valid_date("yesterday"));

    assert!(valid_http_url("https://example.com/a?b=1#c"));
    assert!(valid_http_url("http://127.0.0.1:8790"));
    assert!(!valid_http_url("javascript:alert(1)"));
    assert!(!valid_http_url("ftp://example.com"));
    assert!(!valid_http_url("https://"));
    assert!(!valid_http_url("https://example.com/has space"));
}

#[test]
fn rejects_reserved_core_frontmatter_field_names() {
    for reserved in ["status", "where", "when", "label", "from", "state", "title", "kind", "parents", "children", "jumps"] {
        let toml = format!(
            r#"
[kinds.vendor]
takes_label = false
fields.{reserved} = {{ type = "text" }}
"#
        );
        let err = parse(&toml).expect_err(&format!("reserved core key '{reserved}' must be rejected"));
        assert!(err.contains("reserved"), "expected 'reserved' in error for '{reserved}', got: {err}");
    }
}
