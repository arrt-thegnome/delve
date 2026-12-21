//! Compile-dependent unit tests for Phase 5d config/plugin model backends
//! (`Backend::Custom`, `ModelId::custom`, `models::registry`, `openai`,
//! `cli_adapter`, `refusal_for_model`, `paid_for_model`, `start_with_registry`).

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use crate::config;
use crate::graph;
use crate::models::openai::{curl_args, CurlSecretConfig};
use crate::models::registry::{
    validate_endpoint, BackendSource, CustomBackend, CustomBackendKind, ModelRegistry,
};
use crate::models::{
    paid_for_model, refusal_for_model_with_local, start_with_registry, Backend, Call, Event, Mode,
    ModelId, Turn, Who,
};
use crate::navigator::{self, Action};
use crate::plugin::{self, LoadedPlugin};
use crate::testdir::TestDir;

fn collect_events(mut running: crate::models::Running, limit: Duration) -> Vec<Event> {
    let started = Instant::now();
    let mut out = Vec::new();
    while started.elapsed() < limit {
        let batch = running.poll();
        let done = batch
            .iter()
            .any(|e| matches!(e, Event::Done { .. } | Event::Error(_)));
        out.extend(batch);
        if done {
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    out
}

fn spawn_mock_http(response: Vec<u8>) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            let mut buf = [0u8; 4096];
            let mut raw = Vec::new();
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
                    if content_len.is_none_or(|cl| raw.len() >= end + cl) {
                        break;
                    }
                }
            }
            let _ = stream.write_all(&response);
            let _ = stream.flush();
        }
    });
    addr
}

fn sample_call(research: PathBuf) -> Call {
    Call {
        mode: Mode::Chat,
        instructions: "You are the Navigator.".into(),
        transcript: vec![Turn { who: Who::User, text: "Where should I go?".into() }],
        context: "Page: Macy Conferences [macy]".into(),
        research,
    }
}

fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    crate::testdir::script(dir, name, body)
}

#[test]
fn registry_merges_config_and_enabled_plugins_with_loopback_and_paid_defaults() {
    let home = Path::new("/home/alice");
    let cfg = config::parse(
        r#"
[models.ollama]
kind = "ollama"
label = "Config Ollama"
endpoint = "http://127.0.0.1:11434"
model = "qwen2.5"

[models.localhost_vllm]
kind = "openai"
endpoint = "http://localhost:8000/v1"
model = "llama3"

[models.ipv6_ollama]
kind = "ollama"
endpoint = "http://[::1]:11434"
model = "gemma2"

[models.openrouter]
kind = "openai"
endpoint = "https://openrouter.ai/api/v1"
model = "meta-llama/llama-3.3-70b"
api_key_env = "OPENROUTER_API_KEY"

[models.free_remote]
kind = "openai"
endpoint = "https://selfhosted.example.com/v1"
model = "local-override"
paid = false
"#,
        home,
    )
    .unwrap();

    assert_eq!(cfg.models.len(), 5);
    assert!(validate_endpoint("http://127.0.0.1:11434").unwrap());
    assert!(validate_endpoint("http://localhost:8000/v1").unwrap());
    assert!(validate_endpoint("http://[::1]:11434").unwrap());
    assert!(!validate_endpoint("https://openrouter.ai/api/v1").unwrap());
    assert!(validate_endpoint("https://user:pass@example.com/v1").is_err());

    let enabled_manifest = plugin::parse_manifest(
        r#"
id = "pack_a"
name = "Pack A"
enabled = true

[[models]]
id = "ollama"
label = "Plugin Ollama"
kind = "ollama"
endpoint = "http://127.0.0.1:11435"
model = "llama3"

[[models]]
id = "plugin_only"
label = "Plugin Only"
kind = "ollama"
endpoint = "http://127.0.0.1:11436"
model = "mistral"
"#,
        home,
    )
    .unwrap();

    let disabled_manifest = plugin::parse_manifest(
        r#"
id = "pack_b"
name = "Pack B"
enabled = true

[[models]]
id = "disabled_only"
kind = "ollama"
endpoint = "http://127.0.0.1:11437"
"#,
        home,
    )
    .unwrap();

    let plugins = vec![
        LoadedPlugin {
            manifest: enabled_manifest,
            dir: PathBuf::from("/tmp/pack_a"),
            manifest_path: PathBuf::from("/tmp/pack_a/plugin.toml"),
            enabled: true,
            schema_path: None,
        },
        LoadedPlugin {
            manifest: disabled_manifest,
            dir: PathBuf::from("/tmp/pack_b"),
            manifest_path: PathBuf::from("/tmp/pack_b/plugin.toml"),
            enabled: false,
            schema_path: None,
        },
    ];

    let reg = ModelRegistry::from_config_and_plugins(&cfg, &plugins);
    assert!(reg.errors.is_empty(), "{:?}", reg.errors);

    // Config wins on duplicate id 'ollama'
    let ollama = reg.get("ollama").unwrap();
    assert_eq!(ollama.label, "Config Ollama");
    assert_eq!(ollama.source, BackendSource::Config);
    assert!(!ollama.paid);
    assert!(!ollama.requires_network);
    assert_eq!(
        ollama.chat_completions_url().as_deref(),
        Some("http://127.0.0.1:11434/v1/chat/completions")
    );

    // Loopback localhost & [::1] default to paid = false, requires_network = false
    let lv = reg.get("localhost_vllm").unwrap();
    assert!(!lv.paid && !lv.requires_network);
    assert_eq!(
        lv.chat_completions_url().as_deref(),
        Some("http://localhost:8000/v1/chat/completions")
    );
    let ipv6 = reg.get("ipv6_ollama").unwrap();
    assert!(!ipv6.paid && !ipv6.requires_network);

    // Remote defaults to paid = true, requires_network = true; explicit paid = false overrides
    let or = reg.get("openrouter").unwrap();
    assert!(or.paid && or.requires_network);
    let fr = reg.get("free_remote").unwrap();
    assert!(!fr.paid && fr.requires_network);

    // Enabled plugin kept, disabled excluded
    let po = reg.get("plugin_only").unwrap();
    assert_eq!(po.source, BackendSource::Plugin { id: "pack_a".into() });
    assert!(reg.get("disabled_only").is_none());
}

#[test]
fn model_id_custom_parsing_and_mode_lock_and_delve_local_guardrails() {
    let cfg = config::parse(
        r#"
[models.ollama]
kind = "ollama"
endpoint = "http://127.0.0.1:11434"
model = "qwen2.5"

[models.openrouter]
kind = "openai"
endpoint = "https://openrouter.ai/api/v1"
model = "meta-llama/llama-3.3-70b"
api_key_env = "OPENROUTER_API_KEY"
"#,
        Path::new("/home/alice"),
    )
    .unwrap();
    let reg = ModelRegistry::from_config_and_plugins(&cfg, &[]);

    let parsed = ModelId::parse_with_registry("ollama/qwen2.5:7b", &reg).unwrap();
    assert_eq!(parsed.backend, Backend::Custom);
    assert_eq!(parsed.backend_word(), "ollama");
    assert_eq!(parsed.name(), "ollama/qwen2.5:7b");
    assert!(!paid_for_model(&parsed, &reg));

    let slash_model = ModelId::parse_with_registry("openrouter/meta-llama/llama-3.3-70b", &reg).unwrap();
    assert_eq!(slash_model.model, "meta-llama/llama-3.3-70b");
    assert!(paid_for_model(&slash_model, &reg));

    let bare = ModelId::parse_for_with_registry("ollama", Mode::Chat, &reg).unwrap();
    assert_eq!(bare, ModelId::custom("ollama", "qwen2.5"));

    // Chat allowed; Expand and Ask cleanly refused
    assert!(refusal_for_model_with_local(&parsed, Mode::Chat, &reg, false).is_none());
    assert!(refusal_for_model_with_local(&parsed, Mode::Expand, &reg, false).is_some());
    assert!(refusal_for_model_with_local(&parsed, Mode::Ask, &reg, false).is_some());

    // DELVE_LOCAL: remote refused, loopback Ollama allowed
    assert!(refusal_for_model_with_local(&parsed, Mode::Chat, &reg, true).is_none());
    let local_err = refusal_for_model_with_local(&slash_model, Mode::Chat, &reg, true).unwrap();
    assert!(local_err.contains("DELVE_LOCAL"), "{local_err}");
}

#[test]
fn openai_http_chunked_sse_streaming_and_navigator_actions() {
    let dir = TestDir::new("openai-sse-chunked");
    let lib = dir.join("lib");
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), "# Library\n\n- [Macy](pages/macy.md)\n- [Cybernetics](pages/cyber.md)\n").unwrap();
    fs::write(lib.join("pages/macy.md"), "---\ntitle: Macy Conferences\nchildren:\n  - cyber\n---\n\nCybernetics meetings.\n").unwrap();
    fs::write(lib.join("pages/cyber.md"), "---\ntitle: Cybernetics\n---\n\nFeedback loops.\n").unwrap();

    let c1 = "data: {\"model\":\"qwen2.5:7b\",\"choices\":[{\"delta\":{\"content\":\"Visit Macy.\"}}]}\n\n";
    let c2 = "data: {\"choices\":[{\"delta\":{\"content\":\"\\nGO macy\\nSELECT cyber\\nFIND feedback\\n\"}}]}\n\n";
    let c3 = "data: [DONE]\n\n";
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n\
         {:x}\r\n{c1}\r\n{:x}\r\n{c2}\r\n{:x}\r\n{c3}\r\n0\r\n\r\n",
        c1.len(),
        c2.len(),
        c3.len(),
    )
    .into_bytes();
    let addr = spawn_mock_http(response);

    let mut reg = ModelRegistry::default();
    reg.backends.insert(
        "ollama".into(),
        CustomBackend {
            id: "ollama".into(),
            label: "Ollama".into(),
            kind: CustomBackendKind::Ollama,
            source: BackendSource::Config,
            endpoint: Some(format!("http://{addr}")),
            model: Some("qwen2.5".into()),
            api_key_env: None,
            argv: Vec::new(),
            paid: false,
            requires_network: false,
            timeout_secs: 10,
        },
    );

    let model = ModelId::custom("ollama", "qwen2.5");
    let running = start_with_registry(sample_call(lib.clone()), &model, &reg).unwrap();
    let events = collect_events(running, Duration::from_secs(5));

    let text_events: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            Event::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(text_events.len(), 2, "expected incremental SSE chunks: {events:?}");
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Done { model } if model == "ollama/qwen2.5:7b")),
        "expected Done event with answered model: {events:?}"
    );

    let g = graph::load(&lib);
    let mut chat = navigator::Chat::with_model(lib, model);
    let reply = chat.receive(&events, &g, "library");
    assert_eq!(
        reply.actions,
        vec![
            Action::Go("macy".into()),
            Action::Select("cyber".into()),
            Action::Find("feedback".into()),
        ]
    );
}

#[test]
fn openai_http_non_streaming_json_and_http_500_error() {
    let dir = TestDir::new("openai-non-stream");

    let json_body = r#"{"model":"qwen2.5","choices":[{"message":{"role":"assistant","content":"Non-stream answer."}}]}"#;
    let ok_resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{json_body}",
        json_body.len()
    )
    .into_bytes();
    let ok_addr = spawn_mock_http(ok_resp);

    let err_body = r#"{"error":{"message":"internal boom"}}"#;
    let err_resp = format!(
        "HTTP/1.1 500 Internal Server Error\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{err_body}",
        err_body.len()
    )
    .into_bytes();
    let err_addr = spawn_mock_http(err_resp);

    let mut reg = ModelRegistry::default();
    reg.backends.insert(
        "ok_ep".into(),
        CustomBackend {
            id: "ok_ep".into(),
            label: "OK".into(),
            kind: CustomBackendKind::OpenAi,
            source: BackendSource::Config,
            endpoint: Some(format!("http://{ok_addr}")),
            model: Some("qwen2.5".into()),
            api_key_env: None,
            argv: Vec::new(),
            paid: false,
            requires_network: false,
            timeout_secs: 10,
        },
    );
    reg.backends.insert(
        "err_ep".into(),
        CustomBackend {
            id: "err_ep".into(),
            label: "Err".into(),
            kind: CustomBackendKind::OpenAi,
            source: BackendSource::Config,
            endpoint: Some(format!("http://{err_addr}")),
            model: Some("qwen2.5".into()),
            api_key_env: None,
            argv: Vec::new(),
            paid: false,
            requires_network: false,
            timeout_secs: 10,
        },
    );

    let ok_events = collect_events(
        start_with_registry(sample_call(dir.to_path_buf()), &ModelId::custom("ok_ep", "qwen2.5"), &reg).unwrap(),
        Duration::from_secs(5),
    );
    assert_eq!(
        ok_events,
        vec![
            Event::Text("Non-stream answer.".into()),
            Event::Done { model: "ok_ep/qwen2.5".into() },
        ]
    );

    let err_events = collect_events(
        start_with_registry(sample_call(dir.to_path_buf()), &ModelId::custom("err_ep", "qwen2.5"), &reg).unwrap(),
        Duration::from_secs(5),
    );
    assert!(
        err_events
            .iter()
            .any(|e| matches!(e, Event::Error(msg) if msg.contains("500") && msg.contains("internal boom"))),
        "expected HTTP 500 Event::Error: {err_events:?}"
    );
}

#[test]
fn curl_secret_config_is_0600_never_in_argv_and_deleted_on_drop() {
    let dir = TestDir::new("curl-secret-cfg");
    let secret = "sk-test-\"quoted\"\\slash-999";
    let cfg_path;
    {
        let cfg = CurlSecretConfig::create(dir.path(), secret).unwrap();
        cfg_path = cfg.path().to_path_buf();
        let mode = fs::metadata(&cfg_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "curl auth config must be 0600");
        let content = fs::read_to_string(&cfg_path).unwrap();
        assert!(content.contains("Authorization: Bearer sk-test-\\\"quoted\\\"\\\\slash-999"), "{content}");

        let args = curl_args("https://api.example.com/v1/chat/completions", 60, Some(&cfg_path));
        assert!(args.iter().all(|a| !a.contains("sk-test")), "secret must never appear in curl argv: {args:?}");
        assert!(args.windows(2).any(|w| w[0] == "--config" && w[1] == cfg_path.to_string_lossy()));
        assert!(args.windows(2).any(|w| w[0] == "--data-binary" && w[1] == "@-"));
    }
    assert!(!cfg_path.exists(), "RAII Drop must delete temporary curl auth config file");
}

#[test]
fn cli_adapter_runs_argv_only_sets_read_only_and_enforces_timeout() {
    let dir = TestDir::new("cli-adapter-unit");
    let ok_script = write_script(
        dir.path(),
        "ok.sh",
        "#!/bin/sh\n[ \"$DELVE_READ_ONLY\" = \"1\" ] || exit 42\nPROMPT=$(cat)\nprintf 'arg=%s\\n' \"$1\"\nprintf 'got=%s\\n' \"$(printf '%s' \"$PROMPT\" | head -n 1)\"\n",
    );
    let fail_script = write_script(dir.path(), "fail.sh", "#!/bin/sh\necho 'bad args' >&2\nexit 7\n");
    let slow_script = write_script(dir.path(), "slow.sh", "#!/bin/sh\nsleep 10\n");

    let mut reg = ModelRegistry::default();
    reg.backends.insert(
        "ok".into(),
        CustomBackend {
            id: "ok".into(),
            label: "OK CLI".into(),
            kind: CustomBackendKind::Cli,
            source: BackendSource::Config,
            endpoint: None,
            model: Some("default-m".into()),
            api_key_env: None,
            argv: vec![ok_script.to_string_lossy().into_owned(), "{model}".into()],
            paid: false,
            requires_network: false,
            timeout_secs: 10,
        },
    );
    reg.backends.insert(
        "fail".into(),
        CustomBackend {
            id: "fail".into(),
            label: "Fail CLI".into(),
            kind: CustomBackendKind::Cli,
            source: BackendSource::Config,
            endpoint: None,
            model: None,
            api_key_env: None,
            argv: vec![fail_script.to_string_lossy().into_owned()],
            paid: false,
            requires_network: false,
            timeout_secs: 10,
        },
    );
    reg.backends.insert(
        "slow".into(),
        CustomBackend {
            id: "slow".into(),
            label: "Slow CLI".into(),
            kind: CustomBackendKind::Cli,
            source: BackendSource::Config,
            endpoint: None,
            model: None,
            api_key_env: None,
            argv: vec![slow_script.to_string_lossy().into_owned()],
            paid: false,
            requires_network: false,
            timeout_secs: 1,
        },
    );

    // 1. Success with DELVE_READ_ONLY=1, {model} substitution (no shell expansion!), and stdin prompt
    let events = collect_events(
        start_with_registry(sample_call(dir.to_path_buf()), &ModelId::custom("ok", "qwen$(echo-nope)"), &reg).unwrap(),
        Duration::from_secs(5),
    );
    let joined: String = events
        .iter()
        .filter_map(|e| match e {
            Event::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert!(joined.contains("arg=qwen$(echo-nope)"), "argv must not go through a shell: {joined}");
    assert!(joined.contains("got=You are the Navigator."), "stdin prompt must be delivered: {joined}");
    assert!(events.iter().any(|e| matches!(e, Event::Done { .. })), "{events:?}");

    // 2. Non-zero exit -> Event::Error with stderr detail
    let fail_events = collect_events(
        start_with_registry(sample_call(dir.to_path_buf()), &ModelId::custom("fail", "default"), &reg).unwrap(),
        Duration::from_secs(5),
    );
    assert!(
        fail_events
            .iter()
            .any(|e| matches!(e, Event::Error(msg) if msg.contains("exit 7") && msg.contains("bad args"))),
        "{fail_events:?}"
    );

    // 3. Timeout -> Event::Error
    let slow_events = collect_events(
        start_with_registry(sample_call(dir.to_path_buf()), &ModelId::custom("slow", "default"), &reg).unwrap(),
        Duration::from_secs(5),
    );
    assert!(
        slow_events
            .iter()
            .any(|e| matches!(e, Event::Error(msg) if msg.contains("timed out"))),
        "{slow_events:?}"
    );
}

// ---- Review regression tests (findings 1–4) ----

#[test]
fn api_key_env_validation_error_never_echoes_pasted_secret() {
    let secret = "sk-live-supersecret-9999";
    let bad_toml = format!(
        r#"
[models.openai]
kind = "openai"
endpoint = "https://api.openai.com/v1/chat/completions"
api_key_env = "{secret}"
"#
    );
    let err = config::parse(&bad_toml, Path::new("/home/alice")).unwrap_err();
    assert!(
        !err.contains(secret),
        "config api_key_env error must never echo the invalid value: {err}"
    );

    let spec = crate::plugin::manifest::ModelBackendSpec {
        id: "openai".into(),
        label: "OpenAI".into(),
        kind: "openai".into(),
        endpoint: Some("https://api.openai.com/v1/chat/completions".into()),
        model: Some("gpt-4o".into()),
        api_key_env: Some(secret.into()),
        argv: Vec::new(),
        paid: None,
        requires_network: true,
        timeout_secs: None,
    };
    let reg_err = CustomBackend::from_spec(&spec, BackendSource::Config).unwrap_err();
    assert!(
        !reg_err.contains(secret),
        "registry api_key_env error must never echo the invalid value: {reg_err}"
    );
}

#[test]
fn http_mixed_case_scheme_and_delayed_eof_and_split_chunk_header() {
    let dir = TestDir::new("openai-http-review-regressions");

    // 1. Mixed-case `Http://` + non-streaming JSON without trailing newline whose EOF arrives > 250ms late.
    let listener1 = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr1 = listener1.local_addr().unwrap();
    let srv1 = thread::spawn(move || {
        let (mut sock, _) = listener1.accept().unwrap();
        let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
        let mut req_buf = [0u8; 4096];
        while let Ok(n) = sock.read(&mut req_buf) {
            if n == 0 || n < req_buf.len() {
                break;
            }
        }
        let body = r#"{"model":"qwen-local","choices":[{"message":{"content":"delayed-eof-ok"}}]}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        sock.write_all(resp.as_bytes()).unwrap();
        sock.flush().unwrap();
        thread::sleep(Duration::from_millis(350));
        let _ = sock.shutdown(std::net::Shutdown::Write);
    });

    // 2. Chunked SSE where the 2-hex-digit chunk size is split across a >250ms pause.
    let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr2 = listener2.local_addr().unwrap();
    let srv2 = thread::spawn(move || {
        let (mut sock, _) = listener2.accept().unwrap();
        let _ = sock.set_read_timeout(Some(Duration::from_millis(200)));
        let mut req_buf = [0u8; 4096];
        while let Ok(n) = sock.read(&mut req_buf) {
            if n == 0 || n < req_buf.len() {
                break;
            }
        }
        let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
        sock.write_all(head.as_bytes()).unwrap();
        let payload = "data: {\"choices\":[{\"delta\":{\"content\":\"split-chunk-ok\"}}]}\n\ndata: [DONE]\n\n";
        let hex = format!("{:x}", payload.len());
        assert!(hex.len() >= 2, "chunk hex must be at least 2 chars");
        sock.write_all(&hex.as_bytes()[..1]).unwrap();
        sock.flush().unwrap();
        thread::sleep(Duration::from_millis(350));
        sock.write_all(&hex.as_bytes()[1..]).unwrap();
        sock.write_all(b"\r\n").unwrap();
        sock.write_all(payload.as_bytes()).unwrap();
        sock.write_all(b"\r\n0\r\n\r\n").unwrap();
        sock.flush().unwrap();
        let _ = sock.shutdown(std::net::Shutdown::Write);
    });

    let mut reg = ModelRegistry::default();
    reg.backends.insert(
        "mixed".into(),
        CustomBackend {
            id: "mixed".into(),
            label: "Mixed Case".into(),
            kind: CustomBackendKind::Ollama,
            source: BackendSource::Config,
            endpoint: Some(format!("Http://{addr1}/v1/chat/completions")),
            model: Some("qwen-local".into()),
            api_key_env: None,
            argv: Vec::new(),
            paid: false,
            requires_network: false,
            timeout_secs: 5,
        },
    );
    reg.backends.insert(
        "split".into(),
        CustomBackend {
            id: "split".into(),
            label: "Split Chunk".into(),
            kind: CustomBackendKind::Ollama,
            source: BackendSource::Config,
            endpoint: Some(format!("http://{addr2}/v1/chat/completions")),
            model: Some("qwen-local".into()),
            api_key_env: None,
            argv: Vec::new(),
            paid: false,
            requires_network: false,
            timeout_secs: 5,
        },
    );

    let events1 = collect_events(
        start_with_registry(sample_call(dir.to_path_buf()), &ModelId::custom("mixed", "qwen-local"), &reg).unwrap(),
        Duration::from_secs(5),
    );
    assert!(
        events1.iter().any(|e| matches!(e, Event::Text(t) if t == "delayed-eof-ok")),
        "mixed-case Http:// + delayed EOF without newline failed: {events1:?}"
    );
    assert!(events1.iter().any(|e| matches!(e, Event::Done { .. })), "{events1:?}");
    srv1.join().unwrap();

    let events2 = collect_events(
        start_with_registry(sample_call(dir.to_path_buf()), &ModelId::custom("split", "qwen-local"), &reg).unwrap(),
        Duration::from_secs(5),
    );
    assert!(
        events2.iter().any(|e| matches!(e, Event::Text(t) if t == "split-chunk-ok")),
        "chunk header split across 250ms timeout failed: {events2:?}"
    );
    assert!(events2.iter().any(|e| matches!(e, Event::Done { .. })), "{events2:?}");
    srv2.join().unwrap();
}

#[test]
fn https_curl_early_return_does_not_deadlock_or_clobber_result() {
    let dir = TestDir::new("openai-curl-early-return");
    let fake_curl_done = write_script(
        &dir,
        "fake-curl-done.sh",
        "#!/bin/sh\n\
         cat >/dev/null\n\
         printf 'HTTP/1.1 200 OK\\r\\nContent-Type: text/event-stream\\r\\n\\r\\n'\n\
         printf 'data: {\"choices\":[{\"delta\":{\"content\":\"curl-ok\"}}]}\\n\\ndata: [DONE]\\n\\n'\n\
         dd if=/dev/zero bs=4096 count=80 2>/dev/null | tr '\\0' 'x'\n\
         echo 'curl: (23) Failed writing body' >&2\n\
         exit 23\n",
    );

    let fake_curl_500 = write_script(
        &dir,
        "fake-curl-500.sh",
        "#!/bin/sh\n\
         cat >/dev/null\n\
         printf 'HTTP/1.1 500 Internal Server Error\\r\\nContent-Type: application/json\\r\\n\\r\\n'\n\
         printf '{\"error\":{\"message\":\"upstream exploded\"}}\\n'\n\
         dd if=/dev/zero bs=4096 count=80 2>/dev/null | tr '\\0' 'y'\n\
         echo 'curl: (23) Failed writing body' >&2\n\
         exit 23\n",
    );

    let backend = CustomBackend {
        id: "remote".into(),
        label: "Remote API".into(),
        kind: CustomBackendKind::OpenAi,
        source: BackendSource::Config,
        endpoint: Some("https://api.example.invalid/v1/chat/completions".into()),
        model: Some("gpt-4o".into()),
        api_key_env: None,
        argv: Vec::new(),
        paid: true,
        requires_network: true,
        timeout_secs: 5,
    };
    let model = ModelId::custom("remote", "gpt-4o");

    // Case 1: Completed [DONE] SSE stream with >256 KiB trailing output and curl exit 23.
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let child_pid = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let ctx1 = super::openai::CallCtx {
        backend: &backend,
        model: &model,
        api_key: None,
        tx: &tx,
        deadline: Instant::now() + Duration::from_secs(5),
        cancel: &cancel,
    };
    let t0 = Instant::now();
    let res = super::openai::run_https_curl_with(
        fake_curl_done.to_str().unwrap(),
        &ctx1,
        "https://api.example.invalid/v1/chat/completions",
        b"{}",
        dir.as_ref(),
        &child_pid,
    );
    assert!(t0.elapsed() < Duration::from_secs(3), "curl early return deadlocked: {:?}", t0.elapsed());
    assert!(res.is_ok(), "completed [DONE] stream must not be clobbered by curl exit 23: {res:?}");
    let evs: Vec<Event> = rx.try_iter().collect();
    assert!(evs.iter().any(|e| matches!(e, Event::Text(t) if t == "curl-ok")), "{evs:?}");
    assert!(evs.iter().any(|e| matches!(e, Event::Done { .. })), "{evs:?}");

    // Case 2: HTTP 500 with >256 KiB error body + curl exit 23 stderr must keep the HTTP 500 error.
    let (tx2, _rx2) = std::sync::mpsc::channel();
    let ctx2 = super::openai::CallCtx {
        backend: &backend,
        model: &model,
        api_key: None,
        tx: &tx2,
        deadline: Instant::now() + Duration::from_secs(5),
        cancel: &cancel,
    };
    let t1 = Instant::now();
    let err = super::openai::run_https_curl_with(
        fake_curl_500.to_str().unwrap(),
        &ctx2,
        "https://api.example.invalid/v1/chat/completions",
        b"{}",
        dir.as_ref(),
        &child_pid,
    )
    .unwrap_err();
    assert!(t1.elapsed() < Duration::from_secs(3), "curl 500 early return deadlocked: {:?}", t1.elapsed());
    assert!(err.contains("HTTP 500") && err.contains("upstream exploded"), "HTTP 500 error was clobbered: {err}");
}

#[test]
fn validate_endpoint_never_echoes_embedded_credentials() {
    let secret = "sk-secret-999";
    for bad in [
        format!("https://user:{secret}@api.example.com/v1"),
        format!("https://user:{secret}@api.example.com/v1 with space"),
        format!("ftp://user:{secret}@api.example.com/v1"),
        format!("https:///user:{secret}@api.example.com/v1"),
        format!("https://user:sk/{secret}@api.example.com/v1"),
        format!("https://[user:sk/{secret}@api.example.com]/v1"),
        format!("https://api.example.com:0/v1?api_key={secret}"),
    ] {
        let err = validate_endpoint(&bad).unwrap_err();
        assert!(!err.contains(secret), "validate_endpoint leaked secret for '{bad}': {err}");
    }
}
