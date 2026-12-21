//! Phase 5b (`delve serve`): HTTP+JSON `/api/v1/`, SSE `/api/v1/events`,
//! `--local`/`--cors`/`--ui-dir`, `?library=<slug>`, agent/chat guardrails,
//! and OpenAPI 3.1 schema.

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use delve::testdir::TestDir;
use serde_json::{json, Value};

const QUESTION: &str = "what-killed-the-dinosaurs";
const MAMMALS: &str = "mammals-recovered-within-a-million-years";
const DUST: &str = "the-dust-killed-the-plants-first";
const BIRDS: &str = "birds-are-living-dinosaurs";
const ASTEROID: &str = "an-asteroid-struck-chicxulub";
const DECCAN: &str = "deccan-traps-eruptions-were-the-main-cause";

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

struct World {
    root: TestDir,
    library: PathBuf,
    state: PathBuf,
    agents: PathBuf,
    config_home: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        let root = TestDir::new(&format!("serve-v1-{name}"));
        let library = root.join("library");
        copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("demo/library"), &library);
        let state = root.join("state");
        let agents = root.join("agents");
        let config_home = root.join("config");
        fs::create_dir_all(&state).unwrap();
        fs::create_dir_all(&agents).unwrap();
        fs::create_dir_all(&config_home).unwrap();
        World { root, library, state, agents, config_home }
    }

    fn write_config(&self, toml: &str) {
        let dir = self.config_home.join("delve");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("config.toml"), toml).unwrap();
    }

    fn make_extra_library(&self, slug: &str) -> PathBuf {
        let dir = self.root.join(format!("lib-{slug}"));
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(dir.join("README.md"), "# Store\n").unwrap();
        fs::write(
            dir.join("pages/store-root.md"),
            "---\ntitle: Store Root\nkind: topic\nparents:\n  - library\nchildren:\n  - store-item\n---\nStore root note.\n",
        )
        .unwrap();
        fs::write(
            dir.join("pages/store-item.md"),
            "---\ntitle: Store Widget\nkind: claim\nlabel: agent: DOCUMENTED\nfrom: agent\nparents:\n  - store-root\n---\nA widget claim.\n",
        )
        .unwrap();
        dir
    }

    fn seed_run(&self, id: &str) {
        let run = self.agents.join(id);
        fs::create_dir_all(&run).unwrap();
        let canonical = fs::canonicalize(&self.library).unwrap_or_else(|_| self.library.clone());
        fs::write(
            run.join("request.json"),
            json!({
                "request": "expand dinosaurs",
                "focus": QUESTION,
                "focus_title": "What killed the dinosaurs?",
                "started": 1795000000u64,
                "research": canonical,
                "mode": "expand",
                "model": "claude/claude-opus-5-5"
            })
            .to_string(),
        )
        .unwrap();
        fs::write(run.join("answer.txt"), "Finished expanding.\n").unwrap();
        fs::write(run.join("status"), "done\n").unwrap();
        let path = self.library.join("pages").join(format!("{DUST}.md"));
        let text = fs::read_to_string(&path).unwrap();
        delve::agents::keep_copies(&run, &[(path, None, Some(text))]);
    }

    fn page_text(&self, id: &str) -> Option<String> {
        fs::read_to_string(self.library.join("pages").join(format!("{id}.md"))).ok()
    }
}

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

struct ServerProc {
    child: Child,
    addr: SocketAddr,
}

impl ServerProc {
    fn spawn(world: &World, extra_args: &[&str], env: &[(&str, &str)]) -> Result<ServerProc, String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
        common::isolate(&mut command);
        command.env("XDG_CONFIG_HOME", &world.config_home);
        for (k, v) in env {
            command.env(k, v);
        }
        command
            .arg("serve")
            .arg("--listen")
            .arg("127.0.0.1:0")
            .arg("--dir")
            .arg(&world.library)
            .arg("--state")
            .arg(&world.state)
            .arg("--agents")
            .arg(&world.agents)
            .args(extra_args)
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
                    // Drain stderr in background so the server never blocks on a full pipe.
                    std::thread::spawn(move || {
                        let mut sink = String::new();
                        let _ = reader.read_to_string(&mut sink);
                    });
                    return Ok(ServerProc { child, addr });
                }
            }
        }
    }

    fn origin(&self) -> String {
        format!("http://{}", self.addr)
    }
}

impl Drop for ServerProc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Debug)]
struct Resp {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl Resp {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not JSON ({e}) [status {}]: {}", self.status, self.body))
    }
}

fn http(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> Resp {
    let mut stream = TcpStream::connect(addr).expect("connects");
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut req = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let (head, rest) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let mut lines = head.lines();
    let status = lines.next().and_then(|l| l.split_whitespace().nth(1)).and_then(|s| s.parse().ok()).unwrap_or(0);
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().to_string())).collect();
    let chunked = headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked"));
    let body = if chunked { unchunk(rest) } else { rest.to_string() };
    Resp { status, headers, body }
}

fn unchunk(mut rest: &str) -> String {
    let mut out = String::new();
    while let Some((size, after)) = rest.split_once("\r\n") {
        let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
        if n == 0 {
            break;
        }
        out.push_str(&after[..n.min(after.len())]);
        rest = after.get(n + 2..).unwrap_or("");
    }
    out
}

fn get_json(addr: SocketAddr, path: &str) -> Resp {
    http(addr, "GET", path, &[], "")
}

fn post_json(addr: SocketAddr, path: &str, body: Value) -> Resp {
    http(addr, "POST", path, &[("Content-Type", "application/json")], &body.to_string())
}

fn pair_cookie(world: &World, server: &ServerProc) -> String {
    let out = delve_run(
        &["serve", "pair", "--origin", &server.origin(), "--state", world.state.to_str().unwrap()],
        &[],
    );
    assert!(out.status.success(), "delve serve pair failed: {}", String::from_utf8_lossy(&out.stderr));
    let url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let path = url.strip_prefix(&server.origin()).expect("pair url starts with origin");
    let resp = http(server.addr, "GET", path, &[], "");
    assert_eq!(resp.status, 200, "pair redeem: {resp:?}");
    let set = resp.header("set-cookie").expect("set-cookie");
    set.split(';').next().unwrap().trim().to_string()
}

struct SseClient {
    reader: BufReader<TcpStream>,
    status: u16,
    content_type: String,
}

impl SseClient {
    fn connect(addr: SocketAddr, path: &str) -> SseClient {
        let mut stream = TcpStream::connect(addr).expect("connects sse");
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nAccept: text/event-stream\r\n\r\n");
        stream.write_all(req.as_bytes()).unwrap();
        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).unwrap();
        let status = status_line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        let mut content_type = String::new();
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).unwrap();
            if n == 0 || line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("content-type") {
                    content_type = v.trim().to_string();
                }
            }
        }
        SseClient { reader, status, content_type }
    }

    fn read_until_event(&mut self, want_event: &str, timeout: Duration) -> Option<(String, Value)> {
        let deadline = Instant::now() + timeout;
        let mut cur_event: Option<String> = None;
        let mut cur_data = String::new();
        let _ = self.reader.get_ref().set_read_timeout(Some(Duration::from_millis(250)));
        while Instant::now() < deadline {
            let mut line = String::new();
            match self.reader.read_line(&mut line) {
                Ok(0) => return None,
                Ok(_) => {
                    let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
                    // Skip chunked framing size lines (hex digits alone).
                    if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) && cur_event.is_none() && cur_data.is_empty() {
                        continue;
                    }
                    if let Some(ev) = trimmed.strip_prefix("event:") {
                        cur_event = Some(ev.trim().to_string());
                    } else if let Some(data) = trimmed.strip_prefix("data:") {
                        if !cur_data.is_empty() {
                            cur_data.push('\n');
                        }
                        cur_data.push_str(data.trim());
                    } else if trimmed.is_empty() {
                        if let Some(ev) = cur_event.take() {
                            let data_str = std::mem::take(&mut cur_data);
                            if ev == want_event {
                                let parsed: Value = serde_json::from_str(&data_str).unwrap_or_else(|e| panic!("bad sse json ({e}): {data_str}"));
                                return Some((ev, parsed));
                            }
                        } else {
                            cur_data.clear();
                        }
                    }
                }
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => continue,
                Err(_) => return None,
            }
        }
        None
    }
}

// ---- 1. CLI walls & --local loopback guard ----

#[test]
fn cli_walls_and_local_loopback_guard() {
    let world = World::new("walls");

    // Refused under DELVE_AGENT.
    let agent = delve_run(&["serve", "--local", "--dir", world.library.to_str().unwrap()], &[("DELVE_AGENT", world.library.to_str().unwrap())]);
    assert!(!agent.status.success());
    let err = String::from_utf8_lossy(&agent.stderr);
    assert!(err.contains("agents can't use 'serve'"), "expected agent wall error, got: {err}");

    // Refused under DELVE_READ_ONLY.
    let ro = delve_run(&["serve", "--local", "--dir", world.library.to_str().unwrap()], &[("DELVE_READ_ONLY", "1")]);
    assert!(!ro.status.success());
    let err = String::from_utf8_lossy(&ro.stderr);
    assert!(err.contains("Navigator") && err.contains("serve"), "expected read-only wall error, got: {err}");

    // --local refuses non-loopback --listen.
    let non_loop = delve_run(
        &["serve", "--local", "--listen", "0.0.0.0:8790", "--dir", world.library.to_str().unwrap(), "--state", world.state.to_str().unwrap()],
        &[],
    );
    assert!(!non_loop.status.success());
    let err = String::from_utf8_lossy(&non_loop.stderr).to_lowercase();
    assert!(err.contains("loopback"), "expected loopback refusal, got: {err}");

    // --local serves /api/v1/* without a pairing cookie.
    let local = ServerProc::spawn(&world, &["--local"], &[]).expect("local server starts");
    let health = get_json(local.addr, "/api/v1/health");
    assert_eq!(health.status, 200, "{health:?}");
    drop(local);

    // Paired mode (no --local) returns 403 without a valid session cookie on /api/v1/* and /api/*.
    let paired = ServerProc::spawn(&world, &[], &[]).expect("paired server starts");
    for path in ["/api/v1/health", "/api/v1/find?q=alvarez", "/api/v1/libraries", "/api/v1/openapi.json", "/api/find?q=alvarez"] {
        let resp = http(paired.addr, "GET", path, &[], "");
        assert_eq!(resp.status, 403, "unpaired {path} should be 403: {resp:?}");
    }
    let post_v1 = http(paired.addr, "POST", "/api/v1/pages/status", &[("Origin", &paired.origin())], r#"{"ids":["birds-are-living-dinosaurs"]}"#);
    assert_eq!(post_v1.status, 403, "unpaired POST /api/v1/pages/status should be 403");
}

// ---- 2. /api/v1/ read endpoints & batch POST /api/v1/pages/status ----

#[test]
fn v1_read_endpoints_and_batch_pages_status() {
    let world = World::new("reads");
    world.seed_run("1795000000");
    // Seed an influence link so /api/v1/lineage/:id returns 200 as well as 404 on unknown.
    fs::write(
        world.library.join("pages/lin-parent.md"),
        "---\ntitle: Early Idea\nwhen: 1970\nparents:\n  - library\nchildren:\n  - lin-child | influence | own-words\n---\n",
    )
    .unwrap();
    fs::write(
        world.library.join("pages/lin-child.md"),
        "---\ntitle: Later Idea\nwhen: 1980\nparents:\n  - lin-parent\n---\n",
    )
    .unwrap();
    let server = ServerProc::spawn(&world, &["--local"], &[]).expect("local server starts");

    // GET /api/v1/find
    let find = get_json(server.addr, "/api/v1/find?q=chicxulub");
    assert_eq!(find.status, 200, "{find:?}");
    let results = find.json()["results"].as_array().expect("results array").clone();
    assert!(!results.is_empty());
    assert_eq!(results[0]["id"], ASTEROID);

    // GET /api/v1/pages/:id (enriched PageView: where, provenance, body_pieces)
    let page = get_json(server.addr, &format!("/api/v1/pages/{QUESTION}"));
    assert_eq!(page.status, 200, "{page:?}");
    let pv = page.json();
    assert_eq!(pv["id"], QUESTION);
    assert_eq!(pv["title"], "What killed the dinosaurs?");
    assert!(pv.get("where").is_some(), "PageView has 'where': {pv}");
    assert!(pv.get("provenance").is_some(), "PageView has 'provenance': {pv}");
    assert!(pv["body_pieces"].is_array(), "PageView has 'body_pieces': {pv}");
    assert_eq!(get_json(server.addr, "/api/v1/pages/does-not-exist").status, 404);

    // POST /api/v1/pages/status (exact input order, found/waiting/label_by_agent/proposed)
    let status = post_json(server.addr, "/api/v1/pages/status", json!({ "ids": [BIRDS, MAMMALS, "missing-page"] }));
    assert_eq!(status.status, 200, "{status:?}");
    let pages = status.json()["pages"].as_array().expect("pages array").clone();
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0]["id"], BIRDS);
    assert_eq!(pages[0]["found"], true);
    assert_eq!(pages[0]["waiting"], false);
    assert_eq!(pages[0]["label_by_agent"], false);
    assert_eq!(pages[0]["proposed"], false);

    assert_eq!(pages[1]["id"], MAMMALS);
    assert_eq!(pages[1]["found"], true);
    assert_eq!(pages[1]["waiting"], true);
    assert_eq!(pages[1]["label_by_agent"], true);
    assert_eq!(pages[1]["proposed"], true);

    assert_eq!(pages[2]["id"], "missing-page");
    assert_eq!(pages[2]["found"], false);
    assert_eq!(pages[2]["waiting"], false);

    // GET /api/v1/review
    let review = get_json(server.addr, "/api/v1/review");
    assert_eq!(review.status, 200, "{review:?}");
    let rv = review.json();
    assert!(rv["rows"].is_array(), "review rows: {rv}");
    assert!(rv["rows"].as_array().unwrap().iter().any(|r| r["page"] == MAMMALS));

    // GET /api/v1/health
    let health = get_json(server.addr, "/api/v1/health");
    assert_eq!(health.status, 200, "{health:?}");
    assert!(health.json().is_object());

    // GET /api/v1/lineage/:id (200 on linked page, 404 on unknown)
    let lin_ok = get_json(server.addr, "/api/v1/lineage/lin-child");
    assert_eq!(lin_ok.status, 200, "{lin_ok:?}");
    assert!(lin_ok.json().is_object());
    let lin_404 = get_json(server.addr, "/api/v1/lineage/does-not-exist");
    assert_eq!(lin_404.status, 404);

    // GET /api/v1/timeline/:id and /api/v1/meanwhile/:id
    let tl = get_json(server.addr, &format!("/api/v1/timeline/{QUESTION}"));
    assert_eq!(tl.status, 200, "{tl:?}");
    assert!(tl.json().is_object());
    let mw = get_json(server.addr, &format!("/api/v1/meanwhile/{QUESTION}"));
    assert_eq!(mw.status, 200, "{mw:?}");
    assert!(mw.json().is_object());
    assert_eq!(get_json(server.addr, "/api/v1/timeline/does-not-exist").status, 404);
    assert_eq!(get_json(server.addr, "/api/v1/meanwhile/does-not-exist").status, 404);

    // GET /api/v1/runs and GET /api/v1/runs/:id/debrief
    let runs = get_json(server.addr, "/api/v1/runs");
    assert_eq!(runs.status, 200, "{runs:?}");
    let run_list = runs.json()["runs"].as_array().expect("runs array").clone();
    assert!(run_list.iter().any(|r| r["id"] == "1795000000"), "{run_list:?}");

    let debrief = get_json(server.addr, "/api/v1/runs/1795000000/debrief");
    assert_eq!(debrief.status, 200, "{debrief:?}");
    assert!(debrief.json().is_object());
    assert_eq!(get_json(server.addr, "/api/v1/runs/no-such-run/debrief").status, 404);

    // GET /api/v1/libraries
    let libs = get_json(server.addr, "/api/v1/libraries");
    assert_eq!(libs.status, 200, "{libs:?}");
    assert_eq!(libs.json()["default"]["loaded"], true);
}

// ---- 3. /api/v1/ writes, /api/v1/undo, and review guardrails ----

#[test]
fn v1_writes_undo_and_review_guardrails() {
    let world = World::new("writes");
    world.seed_run("1795000000");
    let server = ServerProc::spawn(&world, &["--local"], &[]).expect("local server starts");

    // Empty undo stack returns 422 "Nothing to undo".
    let empty_undo = post_json(server.addr, "/api/v1/undo", json!({}));
    assert_eq!(empty_undo.status, 422, "{empty_undo:?}");
    assert!(empty_undo.json()["refused"].as_str().unwrap_or("").contains("Nothing to undo"), "{empty_undo:?}");

    // Reading an agent page never auto-confirms its label.
    let _ = get_json(server.addr, &format!("/api/v1/pages/{MAMMALS}"));
    let _ = post_json(server.addr, "/api/v1/pages/status", json!({ "ids": [MAMMALS] }));
    assert!(world.page_text(MAMMALS).unwrap().contains("label: agent: DOCUMENTED"));

    // POST /api/v1/pages (add_under)
    let added = post_json(server.addr, "/api/v1/pages", json!({ "parent": QUESTION, "title": "Ammonites vanished too" }));
    assert_eq!(added.status, 200, "{added:?}");
    let new_id = added.json()["id"].as_str().expect("new page id").to_string();
    assert!(added.json()["what"].is_string());
    assert!(world.page_text(&new_id).is_some());

    // POST /api/v1/pages/:id/kind
    let kind = post_json(server.addr, &format!("/api/v1/pages/{new_id}/kind"), json!({ "kind": "work" }));
    assert_eq!(kind.status, 200, "{kind:?}");
    assert_eq!(get_json(server.addr, &format!("/api/v1/pages/{new_id}")).json()["kind"], "WORK");

    // POST /api/v1/pages/:id/work-link
    let wlink = post_json(server.addr, &format!("/api/v1/pages/{new_id}/work-link"), json!({ "url": "https://example.org/ammonites" }));
    assert_eq!(wlink.status, 200, "{wlink:?}");
    assert!(world.page_text(&new_id).unwrap().contains("link: https://example.org/ammonites"));

    // POST /api/v1/pages/:id/note
    let note = post_json(server.addr, &format!("/api/v1/pages/{new_id}/note"), json!({ "text": "Observed across the K-Pg boundary.\n" }));
    assert_eq!(note.status, 200, "{note:?}");
    assert!(world.page_text(&new_id).unwrap().contains("Observed across the K-Pg boundary."));

    // POST /api/v1/undo reverts the note edit.
    let undone = post_json(server.addr, "/api/v1/undo", json!({}));
    assert_eq!(undone.status, 200, "{undone:?}");
    assert!(!world.page_text(&new_id).unwrap().contains("Observed across the K-Pg boundary."));

    // POST /api/v1/pages/:id/link (link_under)
    let linked = post_json(server.addr, &format!("/api/v1/pages/{new_id}/link"), json!({ "parent": "topic-earth-history" }));
    assert_eq!(linked.status, 200, "{linked:?}");

    // POST /api/v1/pages/:id/confirm-label (page label; link label stays unconfirmed)
    let conf_page = post_json(server.addr, &format!("/api/v1/pages/{MAMMALS}/confirm-label"), json!({}));
    assert_eq!(conf_page.status, 200, "{conf_page:?}");
    let mammals_text = world.page_text(MAMMALS).unwrap();
    assert!(!mammals_text.contains("label: agent: DOCUMENTED"), "{mammals_text}");
    assert!(mammals_text.contains("label: DOCUMENTED"), "{mammals_text}");

    // POST /api/v1/pages/:id/confirm-label (link label)
    let conf_link = post_json(server.addr, &format!("/api/v1/pages/{QUESTION}/confirm-label"), json!({ "other": DECCAN }));
    assert_eq!(conf_link.status, 200, "{conf_link:?}");

    // POST /api/v1/pages/:id/keep
    let kept = post_json(server.addr, &format!("/api/v1/pages/{MAMMALS}/keep"), json!({}));
    assert_eq!(kept.status, 200, "{kept:?}");
    assert!(!world.page_text(MAMMALS).unwrap().contains("from: agent"));

    // Window refusal returns 422.
    let refused = post_json(server.addr, &format!("/api/v1/pages/{BIRDS}/keep"), json!({}));
    assert_eq!(refused.status, 422, "{refused:?}");

    // POST /api/v1/pages/:id/put-back
    let put = post_json(server.addr, &format!("/api/v1/pages/{DUST}/put-back"), json!({}));
    assert_eq!(put.status, 200, "{put:?}");
    assert!(world.page_text(DUST).is_none());

    // POST /api/v1/capture
    let cap = post_json(server.addr, "/api/v1/capture", json!({ "text": "Pterosaurs vanished too", "parent": QUESTION }));
    assert_eq!(cap.status, 200, "{cap:?}");
    let cap_id = cap.json()["id"].as_str().expect("captured id").to_string();
    assert!(world.page_text(&cap_id).is_some());
}

// ---- 4. Multi-library ?library=<slug> scoping ----

#[test]
fn multi_library_slug_scoping() {
    let world = World::new("multilib");
    let store_dir = world.make_extra_library("store");
    world.write_config(&format!("[libraries]\nstore = \"{}\"\n", store_dir.display()));
    let server = ServerProc::spawn(&world, &["--local"], &[]).expect("local server starts");

    // GET /api/v1/libraries lists store.
    let libs = get_json(server.addr, "/api/v1/libraries");
    assert_eq!(libs.status, 200, "{libs:?}");
    let list = libs.json()["libraries"].as_array().unwrap().clone();
    assert!(list.iter().any(|l| l["slug"] == "store"), "{list:?}");

    // GET /api/v1/find?library=store finds only store pages, not default.
    let store_find = get_json(server.addr, "/api/v1/find?q=widget&library=store");
    assert_eq!(store_find.status, 200, "{store_find:?}");
    assert!(store_find.json()["results"].as_array().unwrap().iter().any(|r| r["id"] == "store-item"));
    let default_find = get_json(server.addr, "/api/v1/find?q=widget");
    assert!(default_find.json()["results"].as_array().unwrap().is_empty());

    // POST /api/v1/pages/status?library=store
    let st = post_json(server.addr, "/api/v1/pages/status?library=store", json!({ "ids": ["store-item", BIRDS] }));
    assert_eq!(st.status, 200, "{st:?}");
    let pages = st.json()["pages"].as_array().unwrap().clone();
    assert_eq!(pages[0]["found"], true);
    assert_eq!(pages[0]["waiting"], true);
    assert_eq!(pages[1]["found"], false);

    // Write scoped to ?library=store lands only in store.
    let add = post_json(server.addr, "/api/v1/pages?library=store", json!({ "parent": "store-root", "title": "Store Gadget" }));
    assert_eq!(add.status, 200, "{add:?}");
    assert!(store_dir.join("pages/store-gadget.md").exists());
    assert!(!world.library.join("pages/store-gadget.md").exists());

    // Invalid slugs return 400; unknown slug returns 404.
    assert_eq!(get_json(server.addr, "/api/v1/find?q=a&library=../etc").status, 400);
    assert_eq!(get_json(server.addr, "/api/v1/find?q=a&library=BAD").status, 400);
    assert_eq!(get_json(server.addr, "/api/v1/find?q=a&library=nonexistent").status, 404);
}

// ---- 5. Live SSE GET /api/v1/events ----

#[test]
fn live_sse_events_nonblocking_scoping_and_cap() {
    let world = World::new("sse");
    let store_dir = world.make_extra_library("store");
    world.write_config(&format!("[libraries]\nstore = \"{}\"\n", store_dir.display()));
    let server = ServerProc::spawn(&world, &["--local"], &[]).expect("local server starts");

    // Open an SSE stream on default library and one on ?library=store.
    let mut sse_default = SseClient::connect(server.addr, "/api/v1/events");
    assert_eq!(sse_default.status, 200);
    assert!(sse_default.content_type.contains("text/event-stream"), "{}", sse_default.content_type);

    let mut sse_store = SseClient::connect(server.addr, "/api/v1/events?library=store");
    assert_eq!(sse_store.status, 200);

    // Concurrent REST requests are NOT blocked while SSE clients are connected.
    let health = get_json(server.addr, "/api/v1/health");
    assert_eq!(health.status, 200);

    // Confirming an agent label on default library emits event: label.confirmed on default SSE.
    let conf = post_json(server.addr, &format!("/api/v1/pages/{MAMMALS}/confirm-label"), json!({}));
    assert_eq!(conf.status, 200, "{conf:?}");
    let (ev, payload) = sse_default.read_until_event("label.confirmed", Duration::from_secs(3)).expect("received label.confirmed");
    assert_eq!(ev, "label.confirmed");
    assert_eq!(payload["id"], MAMMALS);

    // Confirming an agent label in ?library=store emits on store SSE, not default SSE.
    let conf_store = post_json(server.addr, "/api/v1/pages/store-item/confirm-label?library=store", json!({}));
    assert_eq!(conf_store.status, 200, "{conf_store:?}");
    let (ev_s, payload_s) = sse_store.read_until_event("label.confirmed", Duration::from_secs(3)).expect("store received label.confirmed");
    assert_eq!(ev_s, "label.confirmed");
    assert_eq!(payload_s["id"], "store-item");
    assert!(
        sse_default.read_until_event("label.confirmed", Duration::from_millis(300)).is_none(),
        "default SSE must not receive store library events"
    );

    // Editing a page file on disk emits event: page.updated on poll.
    let birds_path = world.library.join("pages").join(format!("{BIRDS}.md"));
    let orig = fs::read_to_string(&birds_path).unwrap();
    fs::write(&birds_path, format!("{orig}\nEdited externally on disk.\n")).unwrap();
    let (ev_u, payload_u) = sse_default.read_until_event("page.updated", Duration::from_secs(4)).expect("received page.updated on disk edit");
    assert_eq!(ev_u, "page.updated");
    assert_eq!(payload_u["id"], BIRDS);

    // Subscriber cap: opening past cap returns 503 rather than unbounded threads.
    let mut extras = Vec::new();
    let mut hit_503 = false;
    for _ in 0..24 {
        let client = SseClient::connect(server.addr, "/api/v1/events");
        if client.status == 503 {
            hit_503 = true;
            break;
        }
        assert_eq!(client.status, 200);
        extras.push(client);
    }
    assert!(hit_503, "expected 503 once SSE subscriber cap is reached");
    drop(extras);
    drop(sse_default);
    drop(sse_store);
}

// ---- 6. Agent & chat guardrails ----

#[test]
fn agent_and_chat_guardrails() {
    let world = World::new("agents");

    // Paired/remote mode: every /api/v1/agents/* and /api/v1/chat returns 403 even when paired.
    let paired = ServerProc::spawn(&world, &[], &[]).expect("paired server starts");
    let cookie = pair_cookie(&world, &paired);
    let origin = paired.origin();
    for (path, body) in [
        ("/api/v1/agents/expand", json!({ "id": QUESTION, "dry_run": true })),
        ("/api/v1/agents/ask", json!({ "id": QUESTION, "question": "Why?", "dry_run": true })),
        ("/api/v1/agents/garden", json!({ "dry_run": true })),
        ("/api/v1/chat", json!({ "at": QUESTION, "message": "Hi", "dry_run": true })),
    ] {
        let resp = http(paired.addr, "POST", path, &[("Cookie", &cookie), ("Origin", &origin), ("Content-Type", "application/json")], &body.to_string());
        assert_eq!(resp.status, 403, "paired {path} must return 403: {resp:?}");
    }
    drop(paired);

    // --local WITHOUT --allow-agents: dry_run succeeds, live returns 403 explaining --allow-agents.
    let local = ServerProc::spawn(&world, &["--local"], &[]).expect("local server starts");
    let dry_exp = post_json(local.addr, "/api/v1/agents/expand", json!({ "id": QUESTION, "dry_run": true }));
    assert_eq!(dry_exp.status, 200, "{dry_exp:?}");
    assert!(dry_exp.json()["preview"].as_str().is_some_and(|s| !s.is_empty()));

    let dry_ask = post_json(local.addr, "/api/v1/agents/ask", json!({ "id": QUESTION, "question": "What evidence?", "dry_run": true }));
    assert_eq!(dry_ask.status, 200, "{dry_ask:?}");
    assert!(dry_ask.json()["preview"].as_str().is_some_and(|s| !s.is_empty()));

    let dry_garden = post_json(local.addr, "/api/v1/agents/garden", json!({ "dry_run": true }));
    assert_eq!(dry_garden.status, 200, "{dry_garden:?}");
    assert!(dry_garden.json()["preview"].as_str().is_some_and(|s| !s.is_empty()));

    let dry_chat = post_json(local.addr, "/api/v1/chat", json!({ "at": QUESTION, "message": "Summarize this", "dry_run": true }));
    assert_eq!(dry_chat.status, 200, "{dry_chat:?}");
    assert!(dry_chat.json()["preview"].as_str().is_some_and(|s| !s.is_empty()));

    // Live calls refused with 403 mentioning --allow-agents.
    for (path, body) in [
        ("/api/v1/agents/expand", json!({ "id": QUESTION, "confirm": true })),
        ("/api/v1/agents/ask", json!({ "id": QUESTION, "question": "Why?", "confirm": true })),
        ("/api/v1/agents/garden", json!({ "confirm": true })),
        ("/api/v1/chat", json!({ "at": QUESTION, "message": "Hi" })),
    ] {
        let resp = post_json(local.addr, path, body);
        assert_eq!(resp.status, 403, "{path} without --allow-agents: {resp:?}");
        assert!(resp.json()["refused"].as_str().unwrap_or("").contains("--allow-agents"), "{resp:?}");
    }
    assert_eq!(fs::read_dir(&world.agents).unwrap().count(), 0, "no agent run spawned");
    drop(local);

    // --local WITH --allow-agents: missing confirm: true -> 400; DELVE_LOCAL=1 -> 403.
    let allow = ServerProc::spawn(&world, &["--local", "--allow-agents"], &[]).expect("allow-agents server starts");
    let no_confirm = post_json(allow.addr, "/api/v1/agents/expand", json!({ "id": QUESTION }));
    assert_eq!(no_confirm.status, 400, "missing confirm: true must be 400: {no_confirm:?}");
    drop(allow);

    let local_env = ServerProc::spawn(&world, &["--local", "--allow-agents"], &[("DELVE_LOCAL", "1")]).expect("DELVE_LOCAL server starts");
    let blocked_agent = post_json(local_env.addr, "/api/v1/agents/expand", json!({ "id": QUESTION, "confirm": true }));
    assert_eq!(blocked_agent.status, 403, "DELVE_LOCAL=1 must block live agent: {blocked_agent:?}");
    let blocked_chat = post_json(local_env.addr, "/api/v1/chat", json!({ "at": QUESTION, "message": "Hi" }));
    assert_eq!(blocked_chat.status, 403, "DELVE_LOCAL=1 must block live chat: {blocked_chat:?}");
    assert_eq!(fs::read_dir(&world.agents).unwrap().count(), 0, "still no agent run spawned");
}

// ---- 7. --cors, --ui-dir, and OpenAPI 3.1 schema ----

#[test]
fn cors_ui_dir_and_openapi_schema() {
    let world = World::new("cors-ui-openapi");

    // Reject --cors '*' on startup.
    let star = delve_run(
        &["serve", "--local", "--cors", "*", "--dir", world.library.to_str().unwrap(), "--state", world.state.to_str().unwrap()],
        &[],
    );
    assert!(!star.status.success(), "--cors '*' must be rejected");

    // Build a custom UI dist folder and a secret file outside it.
    let ui_dir = world.root.join("dist");
    fs::create_dir_all(ui_dir.join("assets")).unwrap();
    fs::write(ui_dir.join("index.html"), "<!doctype html><html><body>Custom Delve UI</body></html>").unwrap();
    fs::write(ui_dir.join("assets/app.js"), "console.log('custom');").unwrap();
    fs::write(world.root.join("secret.txt"), "TOP SECRET").unwrap();

    let server = ServerProc::spawn(
        &world,
        &["--local", "--cors", "http://localhost:5173", "--ui-dir", ui_dir.to_str().unwrap()],
        &[],
    )
    .expect("server starts with cors and ui-dir");

    // Matching CORS origin gets ACAO header.
    let cors_ok = http(server.addr, "GET", "/api/v1/health", &[("Origin", "http://localhost:5173")], "");
    assert_eq!(cors_ok.status, 200);
    assert_eq!(cors_ok.header("access-control-allow-origin"), Some("http://localhost:5173"));

    // OPTIONS preflight gets 204 + ACAO.
    let preflight = http(server.addr, "OPTIONS", "/api/v1/pages/status", &[("Origin", "http://localhost:5173")], "");
    assert_eq!(preflight.status, 204, "{preflight:?}");
    assert_eq!(preflight.header("access-control-allow-origin"), Some("http://localhost:5173"));

    // Unlisted origin omits ACAO header.
    let cors_no = http(server.addr, "GET", "/api/v1/health", &[("Origin", "http://evil.example")], "");
    assert_eq!(cors_no.status, 200);
    assert_eq!(cors_no.header("access-control-allow-origin"), None);

    // --ui-dir serves custom index.html and assets.
    let idx = http(server.addr, "GET", "/", &[], "");
    assert_eq!(idx.status, 200);
    assert!(idx.body.contains("Custom Delve UI"));
    let js = http(server.addr, "GET", "/assets/app.js", &[], "");
    assert_eq!(js.status, 200);
    assert!(js.body.contains("console.log('custom')"));

    // Path traversal blocked with 403 or 404, never leaks secret.txt.
    for bad in ["/../secret.txt", "/%2e%2e/secret.txt", "/assets/../../secret.txt"] {
        let resp = http(server.addr, "GET", bad, &[], "");
        assert!(resp.status == 403 || resp.status == 404, "{bad}: {resp:?}");
        assert!(!resp.body.contains("TOP SECRET"), "{bad} leaked secret");
    }

    // GET /api/v1/openapi.json returns OpenAPI 3.1 JSON listing every /api/v1/ path.
    let spec_resp = get_json(server.addr, "/api/v1/openapi.json");
    assert_eq!(spec_resp.status, 200, "{spec_resp:?}");
    let spec = spec_resp.json();
    assert!(spec["openapi"].as_str().is_some_and(|v| v.starts_with("3.1")), "{spec}");
    let paths = spec["paths"].as_object().expect("openapi paths object");
    for required in [
        "/api/v1/libraries",
        "/api/v1/find",
        "/api/v1/pages",
        "/api/v1/pages/{id}",
        "/api/v1/pages/status",
        "/api/v1/pages/{id}/link",
        "/api/v1/pages/{id}/kind",
        "/api/v1/pages/{id}/note",
        "/api/v1/pages/{id}/work-link",
        "/api/v1/pages/{id}/keep",
        "/api/v1/pages/{id}/put-back",
        "/api/v1/pages/{id}/confirm-label",
        "/api/v1/capture",
        "/api/v1/undo",
        "/api/v1/review",
        "/api/v1/health",
        "/api/v1/lineage/{id}",
        "/api/v1/timeline/{id}",
        "/api/v1/meanwhile/{id}",
        "/api/v1/runs",
        "/api/v1/runs/{id}/debrief",
        "/api/v1/events",
        "/api/v1/agents/expand",
        "/api/v1/agents/ask",
        "/api/v1/agents/garden",
        "/api/v1/chat",
        "/api/v1/openapi.json",
    ] {
        assert!(paths.contains_key(required), "openapi.json missing path {required}");
    }
}

// ---- Review regression tests (findings 1–4) ----

#[test]
fn external_disk_edits_refresh_reads_and_writes_without_sse() {
    let world = World::new("disk-refresh-no-sse");
    let server = ServerProc::spawn(&world, &["--local"], &[]).expect("local server starts");

    // Warm the in-memory graph before any external edit (no SSE client connected).
    let before = get_json(server.addr, &format!("/api/v1/pages/{ASTEROID}"));
    assert_eq!(before.status, 200);
    let before_status = post_json(server.addr, "/api/v1/pages/status", json!({ "ids": [MAMMALS] }));
    assert_eq!(before_status.status, 200);
    assert_eq!(before_status.json()["pages"][0]["label_by_agent"], true);

    // Edit an existing page body, confirm MAMMALS's page label, and add a new page on disk outside delve serve.
    let asteroid_path = world.library.join("pages").join(format!("{ASTEROID}.md"));
    let updated_asteroid = format!("{}\nExternal edit line.\n", fs::read_to_string(&asteroid_path).unwrap());
    fs::write(&asteroid_path, updated_asteroid).unwrap();

    let mammals_path = world.library.join("pages").join(format!("{MAMMALS}.md"));
    let updated_mammals = fs::read_to_string(&mammals_path)
        .unwrap()
        .replace("label: agent: DOCUMENTED", "label: DOCUMENTED");
    fs::write(&mammals_path, updated_mammals).unwrap();

    let ext_path = world.library.join("pages/external-note.md");
    fs::write(
        &ext_path,
        "---\ntitle: External Note\nkind: claim\nparents:\n  - library\n---\nCreated on disk.\n",
    )
    .unwrap();

    // v1 GET, v1 POST pages/status, v1 POST write, and legacy GET /api/page must all see the disk edits immediately.
    let after = get_json(server.addr, &format!("/api/v1/pages/{ASTEROID}"));
    assert_eq!(after.status, 200);
    assert!(
        after.json()["body"].as_str().unwrap_or("").contains("External edit line."),
        "v1 GET page did not reload external edit: {}",
        after.body
    );

    let after_status = post_json(server.addr, "/api/v1/pages/status", json!({ "ids": [MAMMALS] }));
    assert_eq!(after_status.status, 200);
    assert_eq!(
        after_status.json()["pages"][0]["label_by_agent"], false,
        "v1 POST pages/status did not see external label confirmation: {}",
        after_status.body
    );

    let legacy_page = get_json(server.addr, &format!("/api/page?id={ASTEROID}"));
    assert_eq!(legacy_page.status, 200);
    assert!(
        legacy_page.body.contains("External edit line."),
        "legacy GET /api/page did not reload external edit: {}",
        legacy_page.body
    );

    let write_ext = post_json(server.addr, "/api/v1/pages/external-note/note", json!({ "text": "Updated via API.\n" }));
    assert_eq!(
        write_ext.status, 200,
        "v1 POST write did not reload externally added page: {write_ext:?}"
    );
}

#[test]
fn symlinked_library_dir_matches_canonical_agent_runs() {
    let world = World::new("symlink-runs");
    world.seed_run("1796999002");

    let link_dir = world.root.join("lib-symlink");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&world.library, &link_dir).unwrap();

    let server = ServerProc::spawn(&world, &["--local", "--dir", link_dir.to_str().unwrap()], &[])
        .expect("server starts on symlinked dir");

    let runs = get_json(server.addr, "/api/v1/runs");
    assert_eq!(runs.status, 200, "{runs:?}");
    let list = runs.json()["runs"].as_array().cloned().unwrap_or_default();
    assert!(
        list.iter().any(|r| r["id"] == "1796999002"),
        "expected seeded run 1796999002 via symlinked --dir, got: {list:?}"
    );

    let debrief = get_json(server.addr, "/api/v1/runs/1796999002/debrief");
    assert_eq!(debrief.status, 200, "expected 200 debrief via symlinked --dir: {debrief:?}");
}

#[test]
fn confirm_label_rejects_non_string_other() {
    let world = World::new("confirm-bad-other");
    let server = ServerProc::spawn(&world, &["--local"], &[]).expect("local server starts");

    for bad in [json!({ "other": 123 }), json!({ "other": true }), json!({ "other": [] })] {
        let resp = post_json(server.addr, &format!("/api/v1/pages/{MAMMALS}/confirm-label"), bad.clone());
        assert_eq!(resp.status, 400, "non-string 'other' ({bad}) must be rejected with 400: {resp:?}");
    }

    let text = world.page_text(MAMMALS).unwrap();
    assert!(
        text.contains("label: agent: DOCUMENTED"),
        "page label must not be confirmed by malformed 'other':\n{text}"
    );
}

/// Step 7.7a: capture makes a plain page from plain text (no `kind:`
/// line; the user picks hunch), a question when asked, and a work
/// from a pasted link.
#[test]
fn capture_makes_a_plain_page_a_question_or_a_work() {
    let world = World::new("capture-kinds");
    let server = ServerProc::spawn(&world, &["--local"], &[]).expect("local server starts");
    let capture = |body: Value| {
        let resp = post_json(server.addr, "/api/v1/capture", body);
        assert_eq!(resp.status, 200, "{resp:?}");
        let id = resp.json()["id"].as_str().expect("captured id").to_string();
        world.page_text(&id).expect("captured page")
    };
    let plain = capture(json!({ "text": "Pterosaurs vanished too", "parent": QUESTION }));
    assert!(!plain.contains("kind:"), "plain text makes a plain page:\n{plain}");
    let question = capture(json!({ "text": "Did the ferns come back first?", "parent": QUESTION, "question": true }));
    assert!(question.contains("kind: question"), "{question}");
    let work = capture(json!({ "text": "https://example.org/impact-paper", "parent": QUESTION }));
    assert!(work.contains("kind: work") && work.contains("link: https://example.org/impact-paper"), "{work}");
}

#[test]
fn ui_dir_and_path_segments_preserve_plus_character() {
    let world = World::new("plus-path");
    let ui_dir = world.root.join("dist");
    fs::create_dir_all(ui_dir.join("assets")).unwrap();
    fs::write(ui_dir.join("index.html"), "<h1>Plus Test</h1>").unwrap();
    fs::write(ui_dir.join("assets/chunk+abc.js"), "export const ok = 1;").unwrap();

    // Also place a page whose ID contains '+' on disk to verify /api/v1/pages/:id preserves '+'.
    fs::write(
        world.library.join("pages/c++guide.md"),
        "---\ntitle: C++ Guide\nkind: claim\nparents:\n  - library\n---\nPlus in id.\n",
    )
    .unwrap();

    let server = ServerProc::spawn(&world, &["--local", "--ui-dir", ui_dir.to_str().unwrap()], &[])
        .expect("server starts with ui-dir");

    let asset = http(server.addr, "GET", "/assets/chunk+abc.js", &[], "");
    assert_eq!(asset.status, 200, "asset with '+' in filename must return 200: {asset:?}");
    assert!(asset.body.contains("export const ok = 1;"));

    let page = get_json(server.addr, "/api/v1/pages/c++guide");
    assert_eq!(page.status, 200, "page ID with '+' must not decode '+' to space: {page:?}");
    assert_eq!(page.json()["id"], "c++guide");
}
