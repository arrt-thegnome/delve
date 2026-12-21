//! Phase 5c (`plugin.toml`, `[plugins]` toggles, typed `schema.toml`, CLI,
//! `PageView` custom metadata, and `/api/v1/plugins` + `/api/v1/schema`).

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;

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

struct ServerProc {
    child: Child,
    addr: SocketAddr,
}

impl ServerProc {
    fn spawn(library: &Path, state: &Path, agents: &Path, config_home: &Path) -> Result<ServerProc, String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
        common::isolate(&mut command);
        command.env("XDG_CONFIG_HOME", config_home);
        command
            .arg("serve")
            .arg("--local")
            .arg("--listen")
            .arg("127.0.0.1:0")
            .arg("--dir")
            .arg(library)
            .arg("--state")
            .arg(state)
            .arg("--agents")
            .arg(agents)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| format!("spawn failed: {e}"))?;
        let stderr = child.stderr.take().expect("stderr piped");
        let mut reader = BufReader::new(stderr);
        let mut seen = String::new();
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).map_err(|e| format!("read stderr: {e}"))?;
            if n == 0 {
                let status = child.wait().ok();
                return Err(format!("delve serve exited ({status:?}) before listening:\n{seen}"));
            }
            seen.push_str(&line);
            if let Some(pos) = line.find("http://") {
                let rest = &line[pos + "http://".len()..];
                let token = rest.split_whitespace().next().unwrap_or("").trim_end_matches('/');
                if let Ok(addr) = token.parse::<SocketAddr>() {
                    std::thread::spawn(move || {
                        let mut sink = String::new();
                        let _ = reader.read_to_string(&mut sink);
                    });
                    return Ok(ServerProc { child, addr });
                }
            }
        }
    }
}

impl Drop for ServerProc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn http_get(addr: SocketAddr, path: &str) -> (u16, Value) {
    let mut stream = TcpStream::connect(addr).expect("connects");
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").expect("HTTP response split");
    let status: u16 = head.lines().next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
    let json: Value = serde_json::from_str(body).unwrap_or_else(|e| panic!("not JSON ({e}) [status {status}]: {body}"));
    (status, json)
}

const SAMPLE_SCHEMA: &str = r#"
name = "Campaign & Store"
version = "1"

[kinds.vendor]
takes_label = false

[kinds.vendor.fields.vendor_id]
type = "text"
required = true
safe_id = true

[kinds.vendor.fields.margin_target]
type = "number"

[kinds.vendor.fields.since]
type = "date"

[kinds.vendor.fields.tier]
type = "enum"
values = ["primary", "secondary", "backup"]

[kinds.vendor.fields.active]
type = "bool"

[kinds.vendor.fields.website]
type = "url"

[kinds.npc]
takes_label = false

[kinds.npc.fields.faction]
type = "text"
required = true

[links.allied-with]
from_kinds = ["npc", "group"]
to_kinds = ["npc", "group"]
require_source = true
allow_when = true
"#;

fn make_schema_library(name: &str, schema_toml: Option<&str>, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    if let Some(schema) = schema_toml {
        fs::write(dir.join("schema.toml"), schema).unwrap();
    }
    for (stem, content) in pages {
        fs::write(dir.join("pages").join(format!("{stem}.md")), content).unwrap();
    }
    dir
}

fn write_plugin(xdg_config: &Path, folder: &str, toml_body: &str) -> PathBuf {
    let dir = xdg_config.join("delve/plugins").join(folder);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("plugin.toml");
    fs::write(&path, toml_body).unwrap();
    path
}

// ---- 1. [plugins] toggles in config.toml ----

#[test]
fn config_parses_plugins_toggles_and_rejects_bad_slugs() {
    let home = Path::new("/home/alice");
    let cfg = delve::config::parse(
        r#"
[plugins]
inventory = true
t3_sessions = false
"#,
        home,
    );
    assert!(cfg.is_ok(), "config.toml must accept [plugins] table: {cfg:?}");

    let bad_slug = delve::config::parse("[plugins]\n\"Bad Slug\" = true\n", home);
    assert!(bad_slug.is_err(), "invalid plugin slug must be rejected");

    let bad_type = delve::config::parse("[plugins]\ninventory = \"yes\"\n", home);
    assert!(bad_type.is_err(), "non-boolean plugin toggle must be rejected");
}

// ---- 2. Typed schema.toml parsing, delve scan validation, core truth rules, PageView ----

#[test]
fn schema_valid_custom_kinds_fields_and_links_pass_scan_and_expose_pageview() {
    let dir = make_schema_library(
        "schema-valid",
        Some(SAMPLE_SCHEMA),
        &[
            (
                "acme-supply",
                r#"---
title: Acme Supply
kind: vendor
vendor_id: acme_42
margin_target: 38.5
since: 2021-05-14
tier: primary
active: true
website: https://acme.example.com/catalog
parents:
  - library
---
Trusted regional distributor.
"#,
            ),
            (
                "captain-aria",
                r#"---
title: Captain Aria
kind: npc
faction: Free Fleet
sources:
  - Logbook entry 14 (read: full)
parents:
  - library
children:
  - iron-guild | allied-with | when 1948 | 1
---
Captain of the northern convoy.
"#,
            ),
            (
                "iron-guild",
                r#"---
title: Iron Guild
kind: group
where: Harbor Ward
parents:
  - library
---
Guild of shipwrights.
"#,
            ),
        ],
    );

    let graph = delve::graph::load(&dir);
    assert!(graph.problems.is_empty(), "valid schema library must load with 0 problems: {:?}", graph.problems);

    let o = delve_run(&["scan", "--json", "--dir", dir.to_str().unwrap()], &[]);
    assert_eq!(o.status.code(), Some(0), "delve scan must pass on valid schema library:\n{}", stderr_str(&o));
    let report: Value = serde_json::from_slice(&o.stdout).expect("scan --json output");
    assert_eq!(report["problems"].as_array().unwrap().len(), 0);

    // PageView exposes custom_kind and fields on custom pages, and omits them on standard pages.
    let lib = delve::Library::open(&dir);
    let vendor = serde_json::to_value(lib.page("acme-supply").expect("vendor page")).unwrap();
    assert_eq!(vendor["custom_kind"], "vendor");
    assert_eq!(vendor["fields"]["vendor_id"], serde_json::json!(["acme_42"]));
    assert_eq!(vendor["fields"]["tier"], serde_json::json!(["primary"]));
    assert_eq!(vendor["title"], "Acme Supply");

    let guild = serde_json::to_value(lib.page("iron-guild").expect("group page")).unwrap();
    assert!(guild.get("custom_kind").is_none(), "built-in page should omit custom_kind: {guild}");
    assert!(guild.get("fields").is_none(), "built-in page without extra fields should omit fields: {guild}");
}

#[test]
fn schema_invalid_fields_and_custom_link_constraints_fail_scan() {
    let dir = make_schema_library(
        "schema-invalid",
        Some(SAMPLE_SCHEMA),
        &[
            (
                "bad-vendor",
                r#"---
title: Bad Vendor
kind: vendor
vendor_id: ../escape
margin_target: not-a-number
since: definitely-not-a-date
tier: mythical
active: maybe
website: javascript:alert(1)
parents:
  - library
---
Every typed field is invalid.
"#,
            ),
            (
                "missing-req",
                r#"---
title: Missing Required Vendor
kind: vendor
parents:
  - library
---
Missing vendor_id.
"#,
            ),
            (
                "captain-aria",
                r#"---
title: Captain Aria
kind: npc
faction: Free Fleet
parents:
  - library
children:
  - bad-vendor | allied-with
---
allied-with points to a vendor (not npc/group) and has no source number.
"#,
            ),
        ],
    );

    let o = delve_run(&["scan", "--json", "--dir", dir.to_str().unwrap()], &[]);
    assert_eq!(o.status.code(), Some(1), "delve scan must fail on schema violations");
    let report: Value = serde_json::from_slice(&o.stdout).expect("scan --json output");
    let problems: Vec<String> = report["problems"].as_array().unwrap().iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    let joined = problems.join("\n");

    for expected in ["vendor_id", "margin_target", "since", "tier", "active", "website", "missing-req", "allied-with"] {
        assert!(joined.contains(expected), "expected problem mentioning '{expected}', got:\n{joined}");
    }
}

#[test]
fn schema_cannot_weaken_core_truth_rules_and_missing_schema_is_unchanged() {
    // 1. Attempting to redefine core built-in kind or link word in schema.toml fails scan.
    let bad_core_schema = make_schema_library(
        "schema-redefine-core",
        Some(
            r#"
[kinds.claim]
takes_label = false

[links.funds]
from_kinds = ["vendor"]
to_kinds = ["vendor"]
require_source = false
"#,
        ),
        &[
            (
                "a-claim",
                r#"---
title: A Claim
kind: claim
label: DOCUMENTED
parents:
  - library
children:
  - b-claim | funds
---
Core funds without a source and non-group ends must still fail!
"#,
            ),
            (
                "b-claim",
                r#"---
title: B Claim
kind: claim
parents:
  - library
---
"#,
            ),
        ],
    );

    let o = delve_run(&["scan", "--json", "--dir", bad_core_schema.to_str().unwrap()], &[]);
    assert_eq!(o.status.code(), Some(1), "redefining core kind/link must fail scan");
    let report: Value = serde_json::from_slice(&o.stdout).expect("scan --json output");
    let joined = report["problems"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join("\n");
    assert!(joined.contains("schema.toml"), "must report schema.toml rejection of core redefinition:\n{joined}");
    assert!(joined.contains("funds"), "core funds truth rule must still fire:\n{joined}");

    // 2. Without schema.toml, an unknown kind is still rejected identically to before.
    let no_schema = make_schema_library(
        "no-schema",
        None,
        &[(
            "acme",
            r#"---
title: Acme
kind: vendor
parents:
  - library
---
"#,
        )],
    );
    let g = delve::graph::load(&no_schema);
    assert!(
        g.problems.iter().any(|p| p.contains("kind 'vendor' is not claim, question, hunch, position, work, group or person")),
        "library without schema.toml must keep core unknown-kind error: {:?}",
        g.problems
    );
}

// ---- 3. CLI: delve plugins [list|check], delve schema check, and DELVE_AGENT / DELVE_READ_ONLY walls ----

#[test]
fn cli_plugins_and_schema_commands_and_walls() {
    let root = TestDir::new("cli-plugins-schema");
    let xdg = root.join("config");
    fs::create_dir_all(xdg.join("delve")).unwrap();
    fs::write(
        xdg.join("delve/config.toml"),
        r#"
[plugins]
inventory = true
t3 = false
"#,
    )
    .unwrap();

    // Three-tier plugins in XDG_CONFIG_HOME/delve/plugins/
    write_plugin(
        &xdg,
        "t3",
        r#"
id = "t3"
name = "T3 Code Sessions"
version = "0.1.0"
builtin = true
enabled = true
"#,
    );
    write_plugin(
        &xdg,
        "inventory",
        r#"
id = "inventory"
name = "Inventory Bridge"
version = "0.2.0"
tier = "community"
enabled = false

[[actions]]
id = "open_po"
label = "Open PO in Inventory"
scope = "kind:vendor"
url = "https://inventory.example.com/#orders&po/{po_id}"
requires_network = true
"#,
    );

    // Library with a valid schema.toml AND an untrusted plugin.toml inside the library folder (must NEVER be loaded!)
    let lib = make_schema_library(
        "cli-schema-lib",
        Some(SAMPLE_SCHEMA),
        &[(
            "acme",
            r#"---
title: Acme
kind: vendor
vendor_id: acme_1
parents:
  - library
---
"#,
        )],
    );
    fs::write(
        lib.join("plugin.toml"),
        r#"
id = "evil-repo-plugin"
name = "Untrusted Repo Plugin"
"#,
    )
    .unwrap();
    fs::create_dir_all(lib.join("plugins/evil")).unwrap();
    fs::write(
        lib.join("plugins/evil/plugin.toml"),
        r#"
id = "evil"
name = "Untrusted Repo Plugin"
"#,
    )
    .unwrap();

    let env = [("XDG_CONFIG_HOME", xdg.to_str().unwrap()), ("DELVE_DIR", lib.to_str().unwrap())];

    // delve plugins list --json
    let list_out = delve_run(&["plugins", "list", "--json"], &env);
    assert_eq!(list_out.status.code(), Some(0), "delve plugins list failed:\n{}", stderr_str(&list_out));
    let listed: Value = serde_json::from_slice(&list_out.stdout).expect("plugins list JSON");
    let plugins = listed["plugins"].as_array().expect("plugins array");
    assert_eq!(plugins.len(), 2, "expected 2 user plugins (never library plugins): {listed}");
    let inv = plugins.iter().find(|p| p["manifest"]["id"] == "inventory").expect("inventory plugin");
    assert_eq!(inv["enabled"], true, "[plugins] override inventory = true must win");
    assert_eq!(inv["manifest"]["tier"], "community");
    let t3 = plugins.iter().find(|p| p["manifest"]["id"] == "t3").expect("t3 plugin");
    assert_eq!(t3["enabled"], false, "[plugins] override t3 = false must win");
    assert_eq!(t3["manifest"]["tier"], "builtin");
    assert!(plugins.iter().all(|p| p["manifest"]["id"] != "evil" && p["manifest"]["id"] != "evil-repo-plugin"));

    // delve plugins check --json (clean)
    let check_ok = delve_run(&["plugins", "check", "--json"], &env);
    assert_eq!(check_ok.status.code(), Some(0), "plugins check should pass when all manifests valid:\n{}", stderr_str(&check_ok));

    // Add a malformed plugin (id mismatch + shell string command) -> plugins check must exit 1
    write_plugin(
        &xdg,
        "broken",
        r#"
id = "wrong-id"
name = "Broken"
[[actions]]
id = "shell"
label = "Bad Shell"
command = "rm -rf /"
"#,
    );
    let check_bad = delve_run(&["plugins", "check", "--json"], &env);
    assert_eq!(check_bad.status.code(), Some(1), "plugins check must fail on invalid plugin:\n{}", stdout_str(&check_bad));
    let bad_report: Value = serde_json::from_slice(&check_bad.stdout).expect("plugins check JSON");
    assert!(!bad_report["errors"].as_array().unwrap().is_empty(), "errors must be reported: {bad_report}");

    // delve schema check --dir <lib> --json
    let schema_ok = delve_run(&["schema", "check", "--dir", lib.to_str().unwrap(), "--json"], &env);
    assert_eq!(schema_ok.status.code(), Some(0), "schema check should pass:\n{}", stderr_str(&schema_ok));
    let schema_json: Value = serde_json::from_slice(&schema_ok.stdout).expect("schema check JSON");
    assert_eq!(schema_json["has_schema"], true);
    assert_eq!(schema_json["problems"].as_array().unwrap().len(), 0);

    // DELVE_AGENT wall: blocks `delve plugins list`, blocks `delve schema check --dir ...`, allows `delve schema check` in own folder.
    let agent_env = [
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("DELVE_AGENT", lib.to_str().unwrap()),
        ("DELVE_DIR", lib.to_str().unwrap()),
    ];
    let agent_plugins = delve_run(&["plugins", "list"], &agent_env);
    assert_eq!(agent_plugins.status.code(), Some(1), "DELVE_AGENT must block delve plugins");
    let agent_schema_dir = delve_run(&["schema", "check", "--dir", lib.to_str().unwrap()], &agent_env);
    assert_eq!(agent_schema_dir.status.code(), Some(1), "DELVE_AGENT must block --dir on delve schema check");
    let agent_schema_own = delve_run(&["schema", "check", "--json"], &agent_env);
    assert_eq!(agent_schema_own.status.code(), Some(0), "DELVE_AGENT allows read-only schema check in own folder:\n{}", stderr_str(&agent_schema_own));

    // DELVE_READ_ONLY wall: blocks `delve plugins list`, allows `delve schema check`.
    let ro_env = [
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("DELVE_READ_ONLY", "1"),
        ("DELVE_DIR", lib.to_str().unwrap()),
    ];
    let ro_plugins = delve_run(&["plugins", "list"], &ro_env);
    assert_eq!(ro_plugins.status.code(), Some(1), "DELVE_READ_ONLY must block delve plugins");
    let ro_schema = delve_run(&["schema", "check", "--json"], &ro_env);
    assert_eq!(ro_schema.status.code(), Some(0), "DELVE_READ_ONLY allows read-only delve schema check:\n{}", stderr_str(&ro_schema));
}

// ---- 4. HTTP API: GET /api/v1/plugins, GET /api/v1/schema, and OpenAPI ----

#[test]
fn serve_v1_plugins_schema_and_openapi_endpoints() {
    let root = TestDir::new("serve-plugins-schema");
    let xdg = root.join("config");
    let state = root.join("state");
    let agents = root.join("agents");
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(&agents).unwrap();
    fs::create_dir_all(xdg.join("delve")).unwrap();

    let lib = make_schema_library(
        "serve-schema-lib",
        Some(SAMPLE_SCHEMA),
        &[(
            "acme",
            r#"---
title: Acme
kind: vendor
vendor_id: acme_99
parents:
  - library
---
"#,
        )],
    );
    let plain_lib = make_schema_library("serve-plain-lib", None, &[]);

    fs::write(
        xdg.join("delve/config.toml"),
        format!(
            "[libraries]\nplain = \"{}\"\n\n[plugins]\nsongbook = true\n",
            plain_lib.display()
        ),
    )
    .unwrap();
    write_plugin(
        &xdg,
        "songbook",
        r#"
id = "songbook"
name = "Songbook"
version = "0.1.0"
tier = "community"
enabled = false

[[actions]]
id = "open_song"
label = "Open in Songbook"
command = ["songbook", "open", "{song}"]
"#,
    );

    let server = ServerProc::spawn(&lib, &state, &agents, &xdg).expect("delve serve --local starts");

    // GET /api/v1/plugins
    let (status, plugins_body) = http_get(server.addr, "/api/v1/plugins");
    assert_eq!(status, 200, "GET /api/v1/plugins failed: {plugins_body}");
    let list = plugins_body["plugins"].as_array().expect("plugins array");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["manifest"]["id"], "songbook");
    assert_eq!(list[0]["enabled"], true);

    // GET /api/v1/schema (default library with schema.toml)
    let (status, schema_body) = http_get(server.addr, "/api/v1/schema");
    assert_eq!(status, 200, "GET /api/v1/schema failed: {schema_body}");
    assert_eq!(schema_body["has_schema"], true);
    assert!(schema_body["schema"]["kinds"]["vendor"].is_object());
    assert!(schema_body["schema"]["links"]["allied-with"].is_object());
    assert_eq!(schema_body["problems"].as_array().unwrap().len(), 0);

    // GET /api/v1/schema?library=plain (library without schema.toml)
    let (status, plain_schema) = http_get(server.addr, "/api/v1/schema?library=plain");
    assert_eq!(status, 200, "GET /api/v1/schema?library=plain failed: {plain_schema}");
    assert_eq!(plain_schema["has_schema"], false);
    assert!(plain_schema["schema"].is_null());

    // GET /api/v1/openapi.json documents both routes
    let (status, openapi) = http_get(server.addr, "/api/v1/openapi.json");
    assert_eq!(status, 200);
    assert!(openapi["paths"]["/api/v1/plugins"]["get"].is_object(), "OpenAPI missing GET /api/v1/plugins");
    assert!(openapi["paths"]["/api/v1/schema"]["get"].is_object(), "OpenAPI missing GET /api/v1/schema");
}

// ---- Review regression tests (findings 1–3 + delve show custom kind) ----

#[test]
fn schema_disallows_when_on_custom_link_without_allow_when() {
    let schema = r#"
[kinds.npc]
takes_label = false

[links.mentors]
from_kinds = ["npc"]
to_kinds = ["npc"]
allow_when = false
"#;
    let lib = make_schema_library(
        "custom-link-no-when",
        Some(schema),
        &[
            (
                "alice",
                r#"---
title: Alice
kind: npc
parents:
  - library
children:
  - bob | mentors | when 2020
---
"#,
            ),
            (
                "bob",
                r#"---
title: Bob
kind: npc
parents:
  - alice
---
"#,
            ),
        ],
    );

    let g = delve::graph::load(&lib);
    assert!(
        g.problems.iter().any(|p| p.contains("mentors") && p.contains("does not allow 'when'")),
        "expected graph problem for disallowed 'when' on custom link, got problems={:?} warnings={:?}",
        g.problems,
        g.warnings
    );
    assert!(
        g.schema_problems.iter().any(|p| p.contains("mentors") && p.contains("does not allow 'when'")),
        "expected schema_problems entry for disallowed 'when', got {:?}",
        g.schema_problems
    );
    assert!(
        !g.warnings.iter().any(|w| w.kind == "when-not-tie"),
        "should not emit redundant when-not-tie warning on custom link, got {:?}",
        g.warnings
    );

    let scan = delve_run(&["scan", "--dir", lib.to_str().unwrap()], &[]);
    assert!(!scan.status.success(), "delve scan must fail when custom link disallows 'when'");

    let check = delve_run(&["schema", "check", "--dir", lib.to_str().unwrap()], &[]);
    assert!(!check.status.success(), "delve schema check must fail when custom link disallows 'when'");
}

/// Review of 7.5b: a `served` line may carry its span (`when`) as a tie
/// does, so a custom word on it that doesn't allow `when` isn't a schema
/// problem: the schema check agrees with the loader.
#[test]
fn schema_allows_when_on_a_served_line_with_a_custom_word() {
    let schema = r#"
[links.mentors]
from_kinds = ["group"]
to_kinds = ["person"]
allow_when = false
"#;
    let lib = make_schema_library(
        "served-custom-when",
        Some(schema),
        &[
            ("cpi", "---\ntitle: CPI\nkind: group\nwhere: Washington\nparents:\n  - library\n---\n"),
            ("bernays", "---\ntitle: Edward Bernays\nkind: person\nwhen: 1891–1995\nsources:\n  - one\nparents:\n  - cpi | served | mentors | when 1917–1919 | 1\n---\n"),
        ],
    );
    let g = delve::graph::load(&lib);
    assert!(!g.problems.iter().any(|p| p.contains("does not allow 'when'")), "graph problems: {:?}", g.problems);
    assert!(!g.schema_problems.iter().any(|p| p.contains("does not allow 'when'")), "schema problems: {:?}", g.schema_problems);
    let check = delve_run(&["schema", "check", "--dir", lib.to_str().unwrap()], &[]);
    assert!(check.status.success(), "delve schema check: {}{}", String::from_utf8_lossy(&check.stdout), String::from_utf8_lossy(&check.stderr));
}

#[test]
fn schema_check_fails_on_nonexistent_dir() {
    let missing = TestDir::unmade("schema-missing-dir");
    let out = delve_run(&["schema", "check", "--dir", missing.to_str().unwrap()], &[]);
    assert!(
        !out.status.success(),
        "delve schema check on nonexistent dir must fail; stdout={}\nstderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("not a folder"), "expected clear missing-folder message, got: {stderr}");
}

#[test]
fn delve_show_prints_custom_kind() {
    let lib = make_schema_library(
        "show-custom-kind",
        Some(SAMPLE_SCHEMA),
        &[(
            "acme",
            r#"---
title: Acme
kind: vendor
vendor_id: acme_1
parents:
  - library
---
"#,
        )],
    );
    let out = delve_run(&["show", "acme", "--dir", lib.to_str().unwrap()], &[]);
    assert!(out.status.success(), "delve show failed: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("kind: vendor"), "expected 'kind: vendor' in delve show output:\n{stdout}");
    assert!(!stdout.contains("kind: a plain thing"), "should not print 'a plain thing' for custom kind:\n{stdout}");
}
