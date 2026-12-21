//! Phase 5f: Inbound deep links (`delve open`, `delve://`, `?library=<slug>`,
//! `--dry-run`, agent/read-only walls, and Linux `.desktop` URL scheme registration).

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

fn make_library(root: &Path, name: &str) -> std::path::PathBuf {
    let lib = root.join(name);
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), format!("# {name}\n")).unwrap();
    fs::write(
        lib.join("pages/claim-a.md"),
        "---\ntitle: Claim A\nkind: claim\nparents:\n  - library\n---\nBody A.\n",
    )
    .unwrap();
    fs::write(
        lib.join("pages/claim-b.md"),
        "---\ntitle: Claim B\nkind: claim\nparents:\n  - library\n---\nBody B.\n",
    )
    .unwrap();
    lib
}

fn write_config(xdg_config: &Path, content: &str) {
    let dir = xdg_config.join("delve");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("config.toml"), content).unwrap();
}

#[test]
fn open_dry_run_resolves_deep_links_and_libraries() {
    let root = TestDir::new("deeplink-cli-dry-run");
    let xdg = root.join("xdg");
    let main_lib = make_library(&root, "main-lib");
    let studio_lib = make_library(&root, "studio-lib");
    let main_canon = fs::canonicalize(&main_lib).unwrap();
    let studio_canon = fs::canonicalize(&studio_lib).unwrap();

    write_config(
        &xdg,
        &format!(
            "[libraries]\nmain = {:?}\nstudio = {:?}\n",
            main_lib.to_str().unwrap(),
            studio_lib.to_str().unwrap()
        ),
    );
    let xdg_s = xdg.to_str().unwrap();
    let main_s = main_lib.to_str().unwrap();

    // 1. `delve open delve://page/<id>?library=<slug> --dry-run --json`
    let out = delve_run(
        &["open", "delve://page/claim-a?library=main", "--dry-run", "--json"],
        &[("XDG_CONFIG_HOME", xdg_s)],
    );
    assert!(out.status.success(), "stderr: {}", stderr_str(&out));
    let v: Value = serde_json::from_str(&stdout_str(&out)).expect("valid JSON");
    assert_eq!(v["action"], "page");
    assert_eq!(v["id"], "claim-a");
    assert_eq!(v["library"], "main");
    assert_eq!(v["dir"], main_canon.to_str().unwrap());
    assert_eq!(v["url"], "delve://page/claim-a?library=main");

    // 2. Plain text summary without `--json`
    let plain = delve_run(
        &["open", "delve://page/claim-a?library=main", "--dry-run"],
        &[("XDG_CONFIG_HOME", xdg_s)],
    );
    assert!(plain.status.success(), "stderr: {}", stderr_str(&plain));
    let txt = stdout_str(&plain);
    assert!(txt.contains("page") && txt.contains("claim-a") && txt.contains(main_canon.to_str().unwrap()), "{txt}");

    // 3. Bare `delve delve://page/<id>?library=<slug> --dry-run --json`
    let bare = delve_run(
        &["delve://page/claim-b?library=studio", "--dry-run", "--json"],
        &[("XDG_CONFIG_HOME", xdg_s)],
    );
    assert!(bare.status.success(), "stderr: {}", stderr_str(&bare));
    let bv: Value = serde_json::from_str(&stdout_str(&bare)).expect("valid JSON");
    assert_eq!(bv["action"], "page");
    assert_eq!(bv["id"], "claim-b");
    assert_eq!(bv["library"], "studio");
    assert_eq!(bv["dir"], studio_canon.to_str().unwrap());

    // 4. `delve open <id> --library <slug> --dry-run --json`
    let by_id = delve_run(
        &["open", "claim-a", "--library", "main", "--dry-run", "--json"],
        &[("XDG_CONFIG_HOME", xdg_s)],
    );
    assert!(by_id.status.success(), "stderr: {}", stderr_str(&by_id));
    let iv: Value = serde_json::from_str(&stdout_str(&by_id)).expect("valid JSON");
    assert_eq!(iv["action"], "page");
    assert_eq!(iv["id"], "claim-a");
    assert_eq!(iv["library"], "main");
    assert_eq!(iv["dir"], main_canon.to_str().unwrap());

    // 5. `delve open --review id1,id2,id1 --dry-run --json --dir <dir>` (dedups preserving order)
    let rev = delve_run(
        &["open", "--review", "claim-b,claim-a,claim-b", "--dir", main_s, "--dry-run", "--json"],
        &[("XDG_CONFIG_HOME", xdg_s)],
    );
    assert!(rev.status.success(), "stderr: {}", stderr_str(&rev));
    let rv: Value = serde_json::from_str(&stdout_str(&rev)).expect("valid JSON");
    assert_eq!(rv["action"], "review");
    assert_eq!(rv["pages"], serde_json::json!(["claim-b", "claim-a"]));
    assert_eq!(rv["dir"], main_canon.to_str().unwrap());

    // 6. `delve open delve://review?pages=claim-a,claim-b&library=studio --dry-run --json`
    let rev_url = delve_run(
        &["open", "delve://review?pages=claim-a,claim-b&library=studio", "--dry-run", "--json"],
        &[("XDG_CONFIG_HOME", xdg_s)],
    );
    assert!(rev_url.status.success(), "stderr: {}", stderr_str(&rev_url));
    let ruv: Value = serde_json::from_str(&stdout_str(&rev_url)).expect("valid JSON");
    assert_eq!(ruv["action"], "review");
    assert_eq!(ruv["pages"], serde_json::json!(["claim-a", "claim-b"]));
    assert_eq!(ruv["library"], "studio");
    assert_eq!(ruv["dir"], studio_canon.to_str().unwrap());

    // 7. Full review queue (`--review` with no page list, and `delve://review`)
    for args in [
        &["open", "--review", "--dir", main_s, "--dry-run", "--json"][..],
        &["open", "delve://review", "--dir", main_s, "--dry-run", "--json"][..],
    ] {
        let out = delve_run(args, &[("XDG_CONFIG_HOME", xdg_s)]);
        assert!(out.status.success(), "{args:?} stderr: {}", stderr_str(&out));
        let v: Value = serde_json::from_str(&stdout_str(&out)).expect("valid JSON");
        assert_eq!(v["action"], "review");
        assert_eq!(v["pages"], serde_json::json!([]));
    }
}

#[test]
fn open_dry_run_rejects_bad_urls_unknown_libraries_and_conflicts() {
    let root = TestDir::new("deeplink-cli-rejects");
    let xdg = root.join("xdg");
    let main_lib = make_library(&root, "main-lib");
    let studio_lib = make_library(&root, "studio-lib");
    write_config(
        &xdg,
        &format!(
            "[libraries]\nmain = {:?}\nstudio = {:?}\n",
            main_lib.to_str().unwrap(),
            studio_lib.to_str().unwrap()
        ),
    );
    let xdg_s = xdg.to_str().unwrap();
    let main_s = main_lib.to_str().unwrap();

    // Unknown `?library=<slug>` must fail and list configured slugs.
    let unknown = delve_run(
        &["open", "delve://page/claim-a?library=missing", "--dry-run"],
        &[("XDG_CONFIG_HOME", xdg_s)],
    );
    assert!(!unknown.status.success(), "unknown library must fail");
    let err = stderr_str(&unknown);
    assert!(
        err.contains("missing") && err.contains("main") && err.contains("studio"),
        "expected error naming 'missing' and configured slugs 'main', 'studio', got: {err}"
    );

    // Conflicting `--dir` + `?library=<slug>` or `--library <slug>` must fail.
    for args in [
        &["open", "delve://page/claim-a?library=main", "--dir", main_s, "--dry-run"][..],
        &["open", "claim-a", "--library", "main", "--dir", main_s, "--dry-run"][..],
    ] {
        let conflict = delve_run(args, &[("XDG_CONFIG_HOME", xdg_s)]);
        assert!(!conflict.status.success(), "{args:?} must fail on --dir + library conflict");
        assert!(stderr_str(&conflict).contains("--dir"), "{}", stderr_str(&conflict));
    }

    // Invalid schemes, unknown routes, unsafe IDs, unknown params, > 256 pages.
    let too_many = (0..257).map(|i| format!("p{i}")).collect::<Vec<_>>().join(",");
    let too_many_url = format!("delve://review?pages={too_many}");
    let bad_urls = [
        "http://example.com/page/claim-a",
        "file:///etc/passwd",
        "delve://confirm/claim-a",
        "delve://exec/bar",
        "delve://page/../etc",
        "delve://page/BadUpper",
        "delve://page/claim-a?bogus=1",
        "delve://review?pages=a,,b",
        too_many_url.as_str(),
    ];
    for url in bad_urls {
        let out = delve_run(&["open", url, "--dir", main_s, "--dry-run"], &[("XDG_CONFIG_HOME", xdg_s)]);
        assert!(!out.status.success(), "invalid URL '{url}' should fail");
    }
}

#[test]
fn open_obeys_agent_and_read_only_walls() {
    let root = TestDir::new("deeplink-cli-walls");
    let xdg = root.join("xdg");
    fs::create_dir_all(&xdg).unwrap();
    let lib = make_library(&root, "lib");
    let xdg_s = xdg.to_str().unwrap();
    let lib_s = lib.to_str().unwrap();

    // DELVE_AGENT cannot launch `delve open` (URL or bare or ID).
    for args in [
        &["open", "delve://page/claim-a", "--dry-run"][..],
        &["delve://page/claim-a", "--dry-run"][..],
        &["open", "claim-a", "--dry-run"][..],
    ] {
        let out = delve_run(
            args,
            &[("XDG_CONFIG_HOME", xdg_s), ("DELVE_AGENT", lib_s), ("DELVE_DIR", lib_s)],
        );
        assert!(!out.status.success(), "DELVE_AGENT must block {args:?}");
        assert!(stderr_str(&out).contains("agents can't use 'open'"), "{}", stderr_str(&out));
    }

    // DELVE_READ_ONLY refuses `delve open`.
    for args in [
        &["open", "delve://page/claim-a", "--dir", lib_s, "--dry-run"][..],
        &["delve://page/claim-a", "--dir", lib_s, "--dry-run"][..],
    ] {
        let out = delve_run(args, &[("XDG_CONFIG_HOME", xdg_s), ("DELVE_READ_ONLY", "1")]);
        assert!(!out.status.success(), "DELVE_READ_ONLY must block {args:?}");
        assert!(stderr_str(&out).contains("'open'"), "{}", stderr_str(&out));
    }
}

#[test]
fn desktop_entry_and_install_register_delve_scheme() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let desktop = fs::read_to_string(manifest_dir.join("share/delve.desktop")).unwrap();
    assert!(desktop.lines().any(|l| l.trim() == "Exec=delve %u"), "share/delve.desktop must have Exec=delve %u:\n{desktop}");
    assert!(
        desktop.lines().any(|l| l.trim() == "MimeType=x-scheme-handler/delve;"),
        "share/delve.desktop must register x-scheme-handler/delve:\n{desktop}"
    );

    let install = fs::read_to_string(manifest_dir.join("bin/install")).unwrap();
    assert!(
        install.contains("Exec=$BIN/delve %u"),
        "bin/install must substitute Exec=$BIN/delve %u:\n{install}"
    );
    assert!(
        install.contains("xdg-mime default delve.desktop x-scheme-handler/delve"),
        "bin/install must register x-scheme-handler/delve via xdg-mime:\n{install}"
    );
}
