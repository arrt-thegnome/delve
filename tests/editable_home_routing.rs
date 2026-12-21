//! Step 10.8a-2: Editable Home 1b — `delve init`, `delve import`, Phone Inbox,
//! HTTP v1 `/api/v1/pages`, `delve shot`, Navigator trail & Garden dry-run.

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};

use delve::agents;
use delve::graph::{self, LinkKind};
use delve::import;
use delve::init;
use delve::models::ModelId;
use delve::navigator;
use delve::serve::capture::{self, Capture, INBOX};
use delve::testdir::TestDir;
use delve::Library;
use serde_json::{json, Value};

fn delve_cmd() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_delve"));
    common::isolate(&mut cmd);
    cmd
}

fn run_delve(args: &[&str]) -> Output {
    delve_cmd().args(args).output().expect("run delve")
}

fn make_library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Truth rules\n\nFollow the sources.\n").unwrap();
    for (id, body) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), body).unwrap();
    }
    dir
}

fn parents(g: &graph::Graph, id: &str) -> Vec<String> {
    g.links.iter().filter(|l| l.kind == LinkKind::Child && l.to == id).map(|l| l.from.clone()).collect()
}

struct ServeChild {
    child: Child,
    addr: SocketAddr,
}

impl ServeChild {
    fn spawn(lib: &Path, state: &Path, agents_dir: &Path) -> ServeChild {
        let mut cmd = delve_cmd();
        cmd.args(["serve", "--local", "--listen", "127.0.0.1:0", "--dir"])
            .arg(lib)
            .arg("--state")
            .arg(state)
            .arg("--agents")
            .arg(agents_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut srv = ServeChild { child: cmd.spawn().expect("spawn delve serve"), addr: SocketAddr::from(([127, 0, 0, 1], 0)) };
        let stderr = srv.child.stderr.take().expect("stderr piped");
        let mut reader = BufReader::new(stderr);
        let mut line = String::new();
        let mut seen = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).expect("read stderr");
            assert!(n > 0, "delve serve exited early:\n{seen}");
            seen.push_str(&line);
            if let Some(pos) = line.find("http://") {
                let token = line[pos + "http://".len()..].split_whitespace().next().unwrap_or("").trim_end_matches('/');
                if let Ok(addr) = token.parse::<SocketAddr>() {
                    std::thread::spawn(move || {
                        let mut sink = String::new();
                        let _ = reader.read_to_string(&mut sink);
                    });
                    srv.addr = addr;
                    return srv;
                }
            }
        }
    }

    fn post_json(&self, path: &str, body: &Value) -> (u16, Value) {
        let payload = body.to_string();
        let mut stream = TcpStream::connect(self.addr).expect("connect serve");
        let req = format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            self.addr,
            payload.len()
        );
        stream.write_all(req.as_bytes()).expect("write request");
        let mut raw = String::new();
        stream.read_to_string(&mut raw).expect("read response");
        let (head, body_str) = raw.split_once("\r\n\r\n").expect("http response split");
        let status: u16 = head.lines().next().unwrap_or("").split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        let json: Value = serde_json::from_str(body_str.trim()).unwrap_or_else(|e| panic!("json ({status}): {e}\n{body_str}"));
        (status, json)
    }
}

impl Drop for ServeChild {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Case 1: `delve init` scaffolds editable `pages/home.md`, points
/// `getting-started.md` at `home`, scans clean, and CLI prints `pages/home.md`.
#[test]
fn init_scaffolds_editable_home_and_cli_lists_it() {
    let root = TestDir::new("eh2-init");
    let target = root.join("fresh");
    init::init_library(&target, false).unwrap();

    assert!(target.join("README.md").is_file());
    assert!(target.join("FORMAT.md").is_file());
    assert!(target.join("pages/home.md").is_file(), "pages/home.md must be created");
    assert!(target.join("pages/getting-started.md").is_file());

    let home_text = fs::read_to_string(target.join("pages/home.md")).unwrap();
    assert!(home_text.contains("home: true"), "pages/home.md must set home: true:\n{home_text}");

    let g = graph::load(&target);
    assert!(!g.has_synthetic_root(), "real-Home init should detach synthetic root");
    assert_eq!(g.home_id(), "home");
    assert!(g.problems.is_empty(), "problems: {:?}", g.problems);
    assert!(g.warnings.is_empty(), "warnings: {:?}", g.warnings);
    assert_eq!(parents(&g, "getting-started"), vec!["home"]);

    let cli_target = root.join("cli-fresh");
    let out = run_delve(&["init", cli_target.to_str().unwrap(), "--no-git"]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("pages/home.md"), "delve init output must list pages/home.md:\n{stdout}");
}

/// Case 2: `delve import` attaches top-level folders/notes to `home` and
/// avoids clobbering `pages/home.md` when a note is titled "Home".
#[test]
fn import_attaches_to_home_and_avoids_clobbering_home() {
    let root = TestDir::new("eh2-import");
    let src = root.join("vault");
    fs::create_dir_all(src.join("Topics")).unwrap();
    fs::write(src.join("Home.md"), "My imported home note.\n").unwrap();
    fs::write(src.join("Alpha.md"), "Top-level note.\n").unwrap();
    fs::write(src.join("Topics/Beta.md"), "Nested note.\n").unwrap();

    let dest = root.join("imported");
    import::import(&src, &dest, false, false).unwrap();

    let g = graph::load(&dest);
    assert!(!g.has_synthetic_root(), "imported library should have real Home");
    assert_eq!(g.home_id(), "home");
    assert!(g.problems.is_empty(), "problems: {:?}", g.problems);
    assert!(g.get("home").unwrap().home, "pages/home.md must remain the Home page");
    assert_eq!(parents(&g, "alpha"), vec!["home"]);
    assert_eq!(parents(&g, "topics"), vec!["home"]);
    assert_eq!(parents(&g, "beta"), vec!["topics"]);
    let imported_home = g.get("home-2").expect("imported Home note saved as home-2");
    assert_eq!(imported_home.title, "Home");
    assert!(imported_home.body.contains("My imported home note."));
    assert_eq!(parents(&g, "home-2"), vec!["home"]);
}

/// Case 3: Phone Inbox attaches to top page (parentless Home, nested Home, and legacy fallback).
#[test]
fn phone_inbox_attaches_to_top_page_or_legacy_root() {
    // (a) Real-Home library with parentless `home`.
    let real = make_library("eh2-inbox-real", &[("home", "---\ntitle: Home\nhome: true\n---\n")]);
    let mut lib = Library::open(&real);
    capture::capture(&mut lib, &Capture { text: "Quick thought".into(), ..Capture::default() }).unwrap();
    let g = graph::load(&real);
    assert_eq!(parents(&g, INBOX), vec!["home"], "parentless real Home");

    // (b) Real-Home library with nested `home: true` at depth 1 (`top` -> `t1`).
    let nested = make_library(
        "eh2-inbox-nested",
        &[
            ("top", "---\ntitle: Top Index\n---\n"),
            ("t1", "---\ntitle: Workspace\nhome: true\nparents:\n  - top\n---\n"),
        ],
    );
    let mut lib = Library::open(&nested);
    capture::capture(&mut lib, &Capture { text: "Nested capture".into(), ..Capture::default() }).unwrap();
    let g = graph::load(&nested);
    assert_eq!(parents(&g, INBOX), vec!["top"], "nested Home attaches phone-inbox to Depth-0 top page");

    // (c) Legacy library fallback.
    let legacy = make_library("eh2-inbox-legacy", &[("topic", "---\ntitle: Topic\nparents:\n  - library\n---\n")]);
    let mut lib = Library::open(&legacy);
    capture::capture(&mut lib, &Capture { text: "Legacy capture".into(), ..Capture::default() }).unwrap();
    let g = graph::load(&legacy);
    assert_eq!(parents(&g, INBOX), vec![graph::ROOT], "legacy library attaches phone-inbox to library");
}

/// Case 4: HTTP v1 `POST /api/v1/pages` defaults omitted or null `parent` to `home_id()`.
#[test]
fn http_v1_pages_default_parent_uses_home_id() {
    let scratch = TestDir::new("eh2-v1");
    let state = scratch.join("state");
    let agents_dir = scratch.join("agents");
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(&agents_dir).unwrap();

    // Real-Home library.
    let real = make_library("eh2-v1-real", &[("my-home", "---\ntitle: My Home\nhome: true\n---\n")]);
    let srv = ServeChild::spawn(&real, &state, &agents_dir);
    let (s1, v1) = srv.post_json("/api/v1/pages", &json!({ "title": "Omitted Parent" }));
    assert_eq!(s1, 200, "omitted parent response: {v1}");
    let (s2, v2) = srv.post_json("/api/v1/pages", &json!({ "title": "Null Parent", "parent": null }));
    assert_eq!(s2, 200, "null parent response: {v2}");
    drop(srv);
    let g = graph::load(&real);
    assert_eq!(parents(&g, "omitted-parent"), vec!["my-home"]);
    assert_eq!(parents(&g, "null-parent"), vec!["my-home"]);

    // Legacy library.
    let legacy = make_library("eh2-v1-legacy", &[("topic", "---\ntitle: Topic\nparents:\n  - library\n---\n")]);
    let srv = ServeChild::spawn(&legacy, &state, &agents_dir);
    let (s3, v3) = srv.post_json("/api/v1/pages", &json!({ "title": "Legacy Default" }));
    assert_eq!(s3, 200, "legacy response: {v3}");
    drop(srv);
    let g = graph::load(&legacy);
    assert_eq!(parents(&g, "legacy-default"), vec![graph::ROOT]);
}

/// Case 7: `delve shot` default target uses `home_id()` without `--focus`.
#[test]
fn shot_default_target_renders_real_home_without_focus_flag() {
    let dir = make_library(
        "eh2-shot",
        &[
            ("my-home", "---\ntitle: My Home\nhome: true\n---\nHome text.\n"),
            ("child", "---\ntitle: Child Page\nparents:\n  - my-home\n---\n"),
        ],
    );
    let out_dir = TestDir::new("eh2-shot-out");
    let png = out_dir.join("home.png");
    let out = run_delve(&["shot", png.to_str().unwrap(), "--dir", dir.to_str().unwrap(), "--size", "560x480"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("there is no thought 'library'"), "must not fall back to missing 'library': {stderr}");
    if !delve_render::shared_gpu::shot_or_skip(out.status.success(), &stderr) {
        return;
    }
    assert!(out.status.success(), "delve shot failed: {stderr}");
    let bytes = fs::read(&png).expect("shot png written");
    assert!(bytes.starts_with(b"\x89PNG"), "expected PNG output");
}

/// Case 8a & 8b: Navigator trail & wording, and Garden dry-run on real-Home library.
#[test]
fn navigator_trail_and_garden_dry_run_use_real_home() {
    let dir = make_library(
        "eh2-nav-garden",
        &[
            ("top", "---\ntitle: Top\n---\n"),
            ("t1", "---\ntitle: Topic One\nhome: true\nparents:\n  - top\n---\n"),
            ("c1", "---\ntitle: Claim One\nparents:\n  - t1\n---\n"),
            ("cyc-a", "---\ntitle: Cycle A\nparents:\n  - cyc-b\n---\n"),
            ("cyc-b", "---\ntitle: Cycle B\nparents:\n  - cyc-a\n---\n"),
        ],
    );
    let g = graph::load(&dir);

    let ctx = navigator::page_context(&g, "c1", None, &[]);
    assert!(ctx.contains("Trail: Top [top] › Topic One [t1] › Claim One [c1]"), "ctx:\n{ctx}");

    let orphan_ctx = navigator::page_context(&g, "cyc-a", None, &[]);
    assert!(orphan_ctx.contains("Trail: no parent links up to the top of the library"), "orphan_ctx:\n{orphan_ctx}");

    let legacy = make_library("eh2-nav-legacy", &[("stray", "---\ntitle: Stray\n---\n")]);
    let lg = graph::load(&legacy);
    let legacy_orphan = navigator::page_context(&lg, "stray", None, &[]);
    assert!(legacy_orphan.contains("Trail: no parent links up to Library"), "legacy_orphan:\n{legacy_orphan}");

    let nav_prompt = navigator::instructions(&dir);
    assert!(!nav_prompt.contains("README.md is the root"), "navigator prompt:\n{nav_prompt}");
    let rules = agents::rules(&dir);
    assert!(!rules.contains("README.md is the root"), "agents rules:\n{rules}");

    let dry = agents::dry_run_garden(&dir, "health brief", &ModelId::research());
    assert!(dry.is_ok(), "dry_run_garden failed: {dry:?}");
}
