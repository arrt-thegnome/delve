//! Phase 5d: config- and plugin-driven model backends (OpenAI-compatible HTTP/Ollama
//! + generic CLI adapter), `delve models`, `delve chat`, and `GET /api/v1/models`.

mod common;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use delve::testdir::TestDir;
use serde_json::{json, Value};

const TEST_SECRET_ENV: &str = "DELVE_TEST_MODEL_SECRET_KEY";
const TEST_SECRET_VAL: &str = "sk-delve-super-secret-value-9942";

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

fn make_library(root: &Path) -> PathBuf {
    let lib = root.join("library");
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), "# Library\n\n- [Macy](pages/macy.md)\n").unwrap();
    fs::write(
        lib.join("pages/macy.md"),
        "---\ntitle: Macy Conferences\n---\n\nCybernetics conferences held from 1946 to 1953.\n",
    )
    .unwrap();
    lib
}

fn write_plugin(xdg_config: &Path, folder: &str, content: &str) {
    let dir = xdg_config.join("delve/plugins").join(folder);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.toml"), content).unwrap();
}

fn write_config(xdg_config: &Path, content: &str) {
    let dir = xdg_config.join("delve");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("config.toml"), content).unwrap();
}

fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    delve::testdir::script(dir, name, body)
}

struct MockHttpServer {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
}

impl MockHttpServer {
    fn start(response_bytes: Vec<u8>) -> MockHttpServer {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock OpenAI server");
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let reqs_bg = Arc::clone(&requests);
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                let mut content_len: Option<usize> = None;
                let mut header_end: Option<usize> = None;
                while let Ok(n) = stream.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&buf[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            let head = String::from_utf8_lossy(&raw[..pos]);
                            for line in head.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_len = v.trim().parse::<usize>().ok();
                                    }
                                }
                            }
                        }
                    }
                    if let Some(end) = header_end {
                        if let Some(cl) = content_len {
                            if raw.len() >= end + cl {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                reqs_bg.lock().unwrap().push(String::from_utf8_lossy(&raw).into_owned());
                let _ = stream.write_all(&response_bytes);
                let _ = stream.flush();
            }
        });
        MockHttpServer { addr, requests }
    }
}

struct ServerProc {
    child: Child,
    addr: SocketAddr,
}

impl ServerProc {
    fn spawn(library: &Path, state: &Path, agents: &Path, config_home: &Path, extra_env: &[(&str, &str)]) -> Result<ServerProc, String> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
        common::isolate(&mut command);
        command.env("XDG_CONFIG_HOME", config_home);
        for (k, v) in extra_env {
            command.env(k, v);
        }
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
                    thread::spawn(move || {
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

fn http_request(addr: SocketAddr, method: &str, path: &str, body: Option<&str>) -> (u16, String) {
    let mut stream = TcpStream::connect(addr).expect("connects");
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let req = match body {
        Some(b) => format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
            b.len()
        ),
        None => format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"),
    };
    stream.write_all(req.as_bytes()).unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let (head, resp_body) = raw.split_once("\r\n\r\n").expect("HTTP response split");
    let status: u16 = head.lines().next().unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, resp_body.to_string())
}

// ---- 1. [models.<id>] config & plugin parsing + secret refusal ----

#[test]
fn config_and_plugin_models_parse_and_refuse_raw_api_key_and_builtins() {
    let home = Path::new("/home/alice");

    // Valid [models.<id>] entries in config.toml
    let cfg = delve::config::parse(
        r#"
[models.ollama]
kind = "ollama"
label = "Local Ollama"
endpoint = "http://127.0.0.1:11434"
model = "qwen2.5"
paid = false
requires_network = false
timeout_secs = 60

[models.openrouter]
kind = "openai"
label = "OpenRouter"
endpoint = "https://openrouter.ai/api/v1"
model = "meta-llama/llama-3.3-70b"
api_key_env = "OPENROUTER_API_KEY"

[models.mycli]
kind = "cli"
label = "Local CLI"
argv = ["my-llm", "--model", "{model}"]
timeout_secs = 30
"#,
        home,
    );
    assert!(cfg.is_ok(), "valid [models.<id>] tables must parse: {cfg:?}");

    // Raw api_key in config.toml MUST be refused with guidance pointing to api_key_env
    let err = delve::config::parse(
        r#"
[models.openai_bad]
kind = "openai"
endpoint = "https://api.openai.com/v1"
api_key = "sk-plaintext-nope"
"#,
        home,
    )
    .unwrap_err();
    assert!(err.contains("api_key_env"), "raw api_key error must point to api_key_env: {err}");

    // Shadowing built-ins MUST be refused
    for builtin in ["claude", "codex", "gemini", "grok"] {
        let err = delve::config::parse(
            &format!("[models.{builtin}]\nkind = \"ollama\"\nendpoint = \"http://127.0.0.1:11434\"\n"),
            home,
        )
        .unwrap_err();
        assert!(
            err.to_lowercase().contains("built-in") || err.to_lowercase().contains("reserved"),
            "shadowing built-in '{builtin}' must be rejected clearly: {err}"
        );
    }

    // Invalid IDs and non-http(s) endpoints MUST be refused
    let bad_id = delve::config::parse("[models.\"Bad Name\"]\nkind = \"ollama\"\nendpoint = \"http://127.0.0.1:11434\"\n", home);
    assert!(bad_id.is_err(), "invalid backend ID must fail");

    let bad_ep = delve::config::parse("[models.badep]\nkind = \"openai\"\nendpoint = \"ftp://example.com/v1\"\n", home).unwrap_err();
    assert!(bad_ep.contains("http"), "non-http(s) endpoint must fail: {bad_ep}");

    // Invalid api_key_env (e.g. accidental sk- key or whitespace) MUST be refused
    let bad_env = delve::config::parse(
        "[models.badenv]\nkind = \"openai\"\nendpoint = \"https://api.openai.com/v1\"\napi_key_env = \"sk-not-an-env-var\"\n",
        home,
    );
    assert!(bad_env.is_err(), "invalid api_key_env name must fail");

    // Plugin [[models]] accepts api_key_env, paid, timeout_secs and refuses raw api_key & built-ins
    let plugin_ok = delve::plugin::parse_manifest(
        r#"
id = "custom_models"
name = "Custom Models"

[[models]]
id = "openrouter"
label = "OpenRouter"
kind = "openai"
endpoint = "https://openrouter.ai/api/v1"
model = "anthropic/claude-3.5-sonnet"
api_key_env = "OPENROUTER_API_KEY"
paid = true
timeout_secs = 90
"#,
        home,
    );
    assert!(plugin_ok.is_ok(), "plugin [[models]] with api_key_env/paid/timeout_secs must parse: {plugin_ok:?}");

    let plugin_raw_key = delve::plugin::parse_manifest(
        r#"
id = "bad_plugin"
name = "Bad Plugin"

[[models]]
id = "oops"
kind = "openai"
endpoint = "https://api.openai.com/v1"
api_key = "sk-plaintext"
"#,
        home,
    )
    .unwrap_err();
    assert!(plugin_raw_key.contains("api_key_env"), "plugin raw api_key must point to api_key_env: {plugin_raw_key}");

    let plugin_builtin = delve::plugin::parse_manifest(
        r#"
id = "shadow_plugin"
name = "Shadow Plugin"

[[models]]
id = "claude"
kind = "ollama"
endpoint = "http://127.0.0.1:11434"
"#,
        home,
    );
    assert!(plugin_builtin.is_err(), "plugin shadowing built-in 'claude' must fail");
}

// ---- 2. CLI `delve models`, config-wins-over-plugin merge, secret hiding, and agent/read-only walls ----

#[test]
fn cli_delve_models_lists_backends_merges_config_over_plugins_and_obeys_walls() {
    let root = TestDir::new("phase5d-cli-models");
    let lib = make_library(&root);
    let xdg = root.join("xdg");

    write_config(
        &xdg,
        &format!(
            r#"
[plugins]
enabled_pack = true
disabled_pack = false

[models.ollama]
kind = "ollama"
label = "Config Ollama"
endpoint = "http://127.0.0.1:11434"
model = "qwen2.5"

[models.remote_ai]
kind = "openai"
label = "Remote OpenAI"
endpoint = "https://api.example.com/v1"
model = "gpt-4o"
api_key_env = "{TEST_SECRET_ENV}"
"#
        ),
    );

    write_plugin(
        &xdg,
        "enabled_pack",
        r#"
id = "enabled_pack"
name = "Enabled Pack"
enabled = true

[[models]]
id = "ollama"
label = "Plugin Ollama Should Lose"
kind = "ollama"
endpoint = "http://127.0.0.1:11435"
model = "llama3"

[[models]]
id = "plugin_llm"
label = "Plugin Local LLM"
kind = "ollama"
endpoint = "http://127.0.0.1:11436"
model = "mistral"
"#,
    );

    write_plugin(
        &xdg,
        "disabled_pack",
        r#"
id = "disabled_pack"
name = "Disabled Pack"
enabled = true

[[models]]
id = "hidden_llm"
label = "Hidden LLM"
kind = "ollama"
endpoint = "http://127.0.0.1:11437"
model = "phi3"
"#,
    );

    let env = [
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("DELVE_DIR", lib.to_str().unwrap()),
        (TEST_SECRET_ENV, TEST_SECRET_VAL),
    ];

    // `delve models --json`
    let json_out = delve_run(&["models", "--json"], &env);
    assert_eq!(json_out.status.code(), Some(0), "delve models --json failed:\n{}", stderr_str(&json_out));
    let stdout = stdout_str(&json_out);
    assert!(!stdout.contains(TEST_SECRET_VAL), "secret value must never appear in stdout");
    assert!(!stderr_str(&json_out).contains(TEST_SECRET_VAL), "secret value must never appear in stderr");

    let doc: Value = serde_json::from_str(&stdout).expect("valid JSON from delve models --json");
    let models = doc["models"].as_array().expect("models array");

    // Built-ins present
    for b in ["claude", "codex", "gemini", "grok"] {
        assert!(models.iter().any(|m| m["id"] == b), "missing built-in '{b}': {doc}");
    }
    // Config wins on duplicate ID 'ollama'
    let ollama = models.iter().find(|m| m["id"] == "ollama").expect("ollama present");
    assert_eq!(ollama["label"], "Config Ollama", "config must win over plugin on duplicate id: {ollama}");
    assert_eq!(ollama["paid"], false, "loopback ollama defaults to paid=false: {ollama}");
    assert_eq!(ollama["requires_network"], false, "loopback ollama defaults to requires_network=false: {ollama}");

    // Remote backend shows env var name and api_key_set=true, never the secret value
    let remote = models.iter().find(|m| m["id"] == "remote_ai").expect("remote_ai present");
    assert_eq!(remote["api_key_env"], TEST_SECRET_ENV);
    assert_eq!(remote["api_key_set"], true);
    assert_eq!(remote["paid"], true, "remote endpoint defaults to paid=true");
    assert_eq!(remote["requires_network"], true, "remote endpoint defaults to requires_network=true");

    // Enabled plugin backend included; disabled plugin backend excluded
    assert!(models.iter().any(|m| m["id"] == "plugin_llm"), "enabled plugin backend missing: {doc}");
    assert!(models.iter().all(|m| m["id"] != "hidden_llm"), "disabled plugin backend must be excluded: {doc}");

    // Plain text `delve models` and `delve models list`
    let text_out = delve_run(&["models"], &env);
    assert_eq!(text_out.status.code(), Some(0), "delve models failed:\n{}", stderr_str(&text_out));
    let text = stdout_str(&text_out);
    assert!(text.contains("ollama") && text.contains("remote_ai") && text.contains("plugin_llm"), "{text}");
    assert!(!text.contains(TEST_SECRET_VAL), "plain output must never print secret value");

    let list_out = delve_run(&["models", "list"], &env);
    assert_eq!(list_out.status.code(), Some(0), "delve models list failed:\n{}", stderr_str(&list_out));

    // DELVE_READ_ONLY=1 allows `delve models`
    let ro_env = [
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("DELVE_DIR", lib.to_str().unwrap()),
        ("DELVE_READ_ONLY", "1"),
        (TEST_SECRET_ENV, TEST_SECRET_VAL),
    ];
    let ro_out = delve_run(&["models", "--json"], &ro_env);
    assert_eq!(ro_out.status.code(), Some(0), "DELVE_READ_ONLY must allow delve models:\n{}", stderr_str(&ro_out));
    assert!(!stdout_str(&ro_out).contains(TEST_SECRET_VAL));

    // DELVE_AGENT blocks `delve models`
    let agent_env = [
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("DELVE_DIR", lib.to_str().unwrap()),
        ("DELVE_AGENT", lib.to_str().unwrap()),
    ];
    let agent_out = delve_run(&["models"], &agent_env);
    assert_eq!(agent_out.status.code(), Some(1), "DELVE_AGENT must block delve models");
}

// ---- 3. Live `delve chat` (HTTP SSE mock + CLI adapter), `--dry-run`, `DELVE_LOCAL`, and mode-lock ----

#[test]
fn cli_chat_http_mock_cli_adapter_dry_run_and_guardrails() {
    let root = TestDir::new("phase5d-cli-chat");
    let lib = make_library(&root);
    let xdg = root.join("xdg");
    let scripts = root.join("scripts");
    fs::create_dir_all(&scripts).unwrap();

    // Local SSE mock server for Ollama (loopback -> requires_network = false, paid = false)
    let sse_resp = concat!(
        "HTTP/1.1 200 OK\r\n",
        "Content-Type: text/event-stream\r\n",
        "Connection: close\r\n\r\n",
        "data: {\"model\":\"qwen2.5\",\"choices\":[{\"delta\":{\"content\":\"Cybernetics started \"}}]}\n\n",
        "data: {\"model\":\"qwen2.5\",\"choices\":[{\"delta\":{\"content\":\"at Macy.\\nGO macy\\n\"}}]}\n\n",
        "data: [DONE]\n\n"
    )
    .as_bytes()
    .to_vec();
    let ok_server = MockHttpServer::start(sse_resp);

    // Local error server returning 401 echoing back the secret (must be scrubbed!)
    let err_body = format!("{{\"error\":{{\"message\":\"bad key {TEST_SECRET_VAL}\"}}}}");
    let err_resp = format!(
        "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err_body}",
        err_body.len()
    )
    .into_bytes();
    let err_server = MockHttpServer::start(err_resp);

    // CLI adapter scripts: ok (verifies DELVE_READ_ONLY=1 and stdin), failing, and slow timeout
    let cli_ok = write_script(
        &scripts,
        "cli-ok.sh",
        "#!/bin/sh\nif [ \"$DELVE_READ_ONLY\" != \"1\" ]; then echo 'missing DELVE_READ_ONLY=1' >&2; exit 9; fi\nPROMPT=$(cat)\nif [ -z \"$PROMPT\" ]; then echo 'empty stdin' >&2; exit 8; fi\necho \"CLI reply for $1\"\necho \"GO macy\"\n",
    );
    let cli_fail = write_script(&scripts, "cli-fail.sh", "#!/bin/sh\necho 'adapter boom' >&2\nexit 3\n");
    let cli_slow = write_script(&scripts, "cli-slow.sh", "#!/bin/sh\nsleep 10\n");

    write_config(
        &xdg,
        &format!(
            r#"
[models.ollama]
kind = "ollama"
label = "Local Ollama"
endpoint = "http://{}"
model = "qwen2.5"

[models.err_http]
kind = "openai"
label = "Error HTTP"
endpoint = "http://{}"
model = "gpt-4o"
api_key_env = "{TEST_SECRET_ENV}"

[models.remote_ai]
kind = "openai"
label = "Remote AI"
endpoint = "https://api.example.com/v1"
model = "gpt-4o"
api_key_env = "{TEST_SECRET_ENV}"

[models.mycli]
kind = "cli"
label = "My CLI"
argv = ["{}", "{{model}}"]

[models.badcli]
kind = "cli"
label = "Bad CLI"
argv = ["{}"]

[models.slowcli]
kind = "cli"
label = "Slow CLI"
argv = ["{}"]
timeout_secs = 1
"#,
            ok_server.addr,
            err_server.addr,
            cli_ok.display(),
            cli_fail.display(),
            cli_slow.display(),
        ),
    );

    let env = [
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("DELVE_DIR", lib.to_str().unwrap()),
        (TEST_SECRET_ENV, TEST_SECRET_VAL),
    ];

    // 1. `delve chat --dry-run --model ollama/qwen2.5` succeeds and never leaks secrets
    let dry = delve_run(&["chat", "hi", "--at", "macy", "--model", "ollama/qwen2.5", "--dry-run"], &env);
    assert_eq!(dry.status.code(), Some(0), "chat --dry-run failed:\n{}", stderr_str(&dry));
    let dry_out = stdout_str(&dry);
    assert!(dry_out.contains("ollama/qwen2.5"), "{dry_out}");
    assert!(dry_out.contains(&ok_server.addr.to_string()), "dry-run should show endpoint: {dry_out}");
    assert!(!dry_out.contains(TEST_SECRET_VAL));

    let dry_remote = delve_run(&["chat", "hi", "--at", "macy", "--model", "remote_ai/gpt-4o", "--dry-run"], &env);
    assert_eq!(dry_remote.status.code(), Some(0), "remote chat --dry-run failed:\n{}", stderr_str(&dry_remote));
    assert!(!stdout_str(&dry_remote).contains(TEST_SECRET_VAL), "remote dry-run must never leak secret");

    // 2. Live HTTP SSE chat on loopback Ollama SUCCEEDS even with DELVE_LOCAL=1
    let local_env = [
        ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
        ("DELVE_DIR", lib.to_str().unwrap()),
        ("DELVE_LOCAL", "1"),
        (TEST_SECRET_ENV, TEST_SECRET_VAL),
    ];
    let live_ollama = delve_run(&["chat", "Tell me about Macy", "--at", "macy", "--model", "ollama/qwen2.5"], &local_env);
    assert_eq!(live_ollama.status.code(), Some(0), "loopback ollama chat under DELVE_LOCAL=1 failed:\n{}", stderr_str(&live_ollama));
    let live_out = stdout_str(&live_ollama);
    assert!(live_out.contains("Cybernetics started at Macy."), "expected streamed text: {live_out}");
    assert!(live_out.contains("→ GO macy"), "expected parsed Navigator GO action: {live_out}");
    assert_eq!(ok_server.requests.lock().unwrap().len(), 1, "mock server should receive 1 request");

    // 3. Remote backend (requires_network = true) REFUSED under DELVE_LOCAL=1
    let blocked_remote = delve_run(&["chat", "hi", "--at", "macy", "--model", "remote_ai/gpt-4o"], &local_env);
    assert_eq!(blocked_remote.status.code(), Some(1), "remote backend must be refused under DELVE_LOCAL=1");
    assert!(stderr_str(&blocked_remote).contains("DELVE_LOCAL"), "refusal should mention DELVE_LOCAL: {}", stderr_str(&blocked_remote));

    // 4. HTTP 401 error never leaks the secret value
    let err_chat = delve_run(&["chat", "hi", "--at", "macy", "--model", "err_http/gpt-4o"], &env);
    let err_combined = format!("{}\n{}", stdout_str(&err_chat), stderr_str(&err_chat));
    assert!(err_combined.contains("401"), "expected HTTP 401 reported: {err_combined}");
    assert!(!err_combined.contains(TEST_SECRET_VAL), "HTTP error output leaked secret value: {err_combined}");

    // 5. Generic CLI adapter: DELVE_READ_ONLY=1, stdin prompt, {model} substitution, stdout streaming, error, timeout
    let cli_chat = delve_run(&["chat", "hi", "--at", "macy", "--model", "mycli/llama3"], &local_env);
    assert_eq!(cli_chat.status.code(), Some(0), "CLI adapter chat failed:\n{}", stderr_str(&cli_chat));
    let cli_out = stdout_str(&cli_chat);
    assert!(cli_out.contains("CLI reply for llama3"), "expected substituted model in reply: {cli_out}");
    assert!(cli_out.contains("→ GO macy"), "expected Navigator action from CLI stdout: {cli_out}");

    let bad_cli = delve_run(&["chat", "hi", "--at", "macy", "--model", "badcli"], &env);
    let bad_cli_text = format!("{}\n{}", stdout_str(&bad_cli), stderr_str(&bad_cli));
    assert!(bad_cli_text.contains("adapter boom") || bad_cli_text.contains("exit"), "expected CLI error surfaced: {bad_cli_text}");

    let slow_cli = delve_run(&["chat", "hi", "--at", "macy", "--model", "slowcli"], &env);
    let slow_cli_text = format!("{}\n{}", stdout_str(&slow_cli), stderr_str(&slow_cli));
    assert!(slow_cli_text.to_lowercase().contains("timed out") || slow_cli_text.to_lowercase().contains("timeout"), "expected CLI timeout error: {slow_cli_text}");

    // 6. Mode-lock: custom backends refused for expand, ask, and garden
    for args in [
        &["expand", "macy", "--model", "ollama/qwen2.5", "--dry-run"][..],
        &["ask", "macy", "why?", "--model", "ollama/qwen2.5", "--dry-run"][..],
        &["garden", "--model", "ollama/qwen2.5", "--dry-run"][..],
    ] {
        let out = delve_run(args, &env);
        assert_eq!(out.status.code(), Some(1), "{args:?} must refuse custom backend");
        let err = stderr_str(&out);
        assert!(err.to_lowercase().contains("chat"), "refusal for {args:?} should explain Chat-only: {err}");
    }
}

// ---- 4. HTTP API: GET /api/v1/models, POST /api/v1/chat --dry-run, and OpenAPI 1:1 ----

#[test]
fn serve_v1_models_endpoint_and_openapi_1_to_1() {
    let root = TestDir::new("phase5d-serve-models");
    let lib = make_library(&root);
    let state = root.join("state");
    let agents = root.join("agents");
    let xdg = root.join("xdg");
    fs::create_dir_all(&state).unwrap();
    fs::create_dir_all(&agents).unwrap();

    write_config(
        &xdg,
        &format!(
            r#"
[models.ollama]
kind = "ollama"
label = "Local Ollama"
endpoint = "http://127.0.0.1:11434"
model = "qwen2.5"

[models.remote_ai]
kind = "openai"
label = "Remote AI"
endpoint = "https://api.example.com/v1"
model = "gpt-4o"
api_key_env = "{TEST_SECRET_ENV}"
"#
        ),
    );

    let server = ServerProc::spawn(&lib, &state, &agents, &xdg, &[(TEST_SECRET_ENV, TEST_SECRET_VAL)]).expect("delve serve starts");

    // GET /api/v1/models
    let (status, raw_body) = http_request(server.addr, "GET", "/api/v1/models", None);
    assert_eq!(status, 200, "GET /api/v1/models failed: {raw_body}");
    assert!(!raw_body.contains(TEST_SECRET_VAL), "HTTP response must never contain secret value");
    let body: Value = serde_json::from_str(&raw_body).expect("JSON from /api/v1/models");
    let models = body["models"].as_array().expect("models array");
    assert!(models.iter().any(|m| m["id"] == "claude"), "built-in claude missing: {body}");
    let ollama = models.iter().find(|m| m["id"] == "ollama").expect("ollama missing");
    assert_eq!(ollama["paid"], false);
    assert_eq!(ollama["requires_network"], false);
    let remote = models.iter().find(|m| m["id"] == "remote_ai").expect("remote_ai missing");
    assert_eq!(remote["api_key_env"], TEST_SECRET_ENV);
    assert_eq!(remote["api_key_set"], true);
    assert_eq!(remote["paid"], true);

    // GET /api/v1/openapi.json documents GET /api/v1/models 1:1
    let (status, openapi_raw) = http_request(server.addr, "GET", "/api/v1/openapi.json", None);
    assert_eq!(status, 200);
    let openapi: Value = serde_json::from_str(&openapi_raw).expect("OpenAPI JSON");
    assert!(openapi["paths"]["/api/v1/models"]["get"].is_object(), "OpenAPI missing GET /api/v1/models");

    // POST /api/v1/chat dry_run with custom model works
    let chat_req = json!({ "at": "macy", "message": "Hi", "model": "ollama/qwen2.5", "dry_run": true }).to_string();
    let (status, chat_raw) = http_request(server.addr, "POST", "/api/v1/chat", Some(&chat_req));
    assert_eq!(status, 200, "POST /api/v1/chat dry_run with ollama failed: {chat_raw}");
    let chat_json: Value = serde_json::from_str(&chat_raw).expect("chat dry_run JSON");
    assert_eq!(chat_json["model"], "ollama/qwen2.5");

    // POST /api/v1/agents/expand dry_run with custom model is refused (Chat-only)
    let expand_req = json!({ "id": "macy", "model": "ollama/qwen2.5", "dry_run": true }).to_string();
    let (status, expand_raw) = http_request(server.addr, "POST", "/api/v1/agents/expand", Some(&expand_req));
    assert_eq!(status, 400, "POST /api/v1/agents/expand must refuse custom backend: {expand_raw}");
}
