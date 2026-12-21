use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use super::*;
use crate::graph::{Graph, Label};
use crate::serve::pages::UiFile;
use crate::serve::sse::{SseHub, MAX_SSE_SUBSCRIBERS};
use crate::session::LibraryEvent;
use crate::testdir::TestDir;

// ---- Moved phone server unit tests ----

#[test]
fn query_values_are_decoded() {
    assert_eq!(query_value("q=luis+alvarez&x=1", "q").as_deref(), Some("luis alvarez"));
    assert_eq!(query_value("id=caf%C3%A9", "id").as_deref(), Some("café"));
    assert_eq!(query_value("q=100%", "q").as_deref(), Some("100%"));
    assert_eq!(query_value("q=%4", "q").as_deref(), Some("%4"));
    assert_eq!(query_value("x=1", "q"), None);
}

#[test]
fn a_cookie_is_found_among_others() {
    assert_eq!(auth::cookie_value("a=1; delve_session=abc ; b=2"), Some("abc"));
    assert_eq!(auth::cookie_value("a=1"), None);
}

#[test]
fn a_session_must_look_like_one() {
    let state = TestDir::unmade("serve-auth");
    assert!(!auth::known(&state, "short"));
    assert!(!auth::known(&state, &"z".repeat(64)));
}

#[test]
fn addresses_are_their_own_pieces() {
    let out = body::pieces(&Graph::default(), "See https://doi.org/10.1/x. And (http://a.b/c) too");
    let urls: Vec<&str> = out.iter().filter_map(|p| p["url"].as_str()).collect();
    assert_eq!(urls, ["https://doi.org/10.1/x", "http://a.b/c"]);
    let all: String = out.iter().map(|p| p["text"].as_str().unwrap()).collect();
    assert_eq!(all, "See https://doi.org/10.1/x. And (http://a.b/c) too", "nothing lost");
}

#[test]
fn mentions_and_urls_match_core_json_shape() {
    let dir = TestDir::new("serve-body-pieces");
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Research\n").unwrap();
    fs::write(dir.join("pages/macy.md"), "---\ntitle: Macy\n---\n").unwrap();
    let graph = crate::graph::load(&dir);
    let out = body::pieces(&graph, "See [[Macy]] and [[Missing]] at https://a.b/c.");
    assert_eq!(
        out,
        vec![
            serde_json::json!({ "text": "See " }),
            serde_json::json!({ "text": "Macy", "page": "macy" }),
            serde_json::json!({ "text": " and " }),
            serde_json::json!({ "text": "Missing" }),
            serde_json::json!({ "text": " at " }),
            serde_json::json!({ "text": "https://a.b/c", "url": "https://a.b/c" }),
            serde_json::json!({ "text": "." }),
        ]
    );
}

/// A `[name.md](name.md)` page link reads as the page's title on the phone
/// too, and goes to it (polish 3c).
#[test]
fn a_page_link_is_a_page_piece_with_its_title() {
    let dir = TestDir::new("serve-body-page-links");
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Research\n").unwrap();
    fs::write(dir.join("pages/faith-and-awareness.md"), "---\ntitle: Faith and awareness\n---\n").unwrap();
    let graph = crate::graph::load(&dir);
    let out = body::pieces(&graph, "See [faith-and-awareness.md](faith-and-awareness.md).");
    assert_eq!(
        out,
        vec![
            serde_json::json!({ "text": "See " }),
            serde_json::json!({ "text": "Faith and awareness", "page": "faith-and-awareness" }),
            serde_json::json!({ "text": "." }),
        ]
    );
}

#[test]
fn a_link_is_one_web_address_alone() {
    assert_eq!(capture::link_in(" https://x.com/a/status/1 "), Some("https://x.com/a/status/1"));
    assert_eq!(capture::link_in("see https://x.com"), None);
    assert_eq!(capture::link_in("https://"), None);
    assert_eq!(capture::link_in("ftp://x"), None);
}

#[test]
fn only_an_x_post_link_is_cleaned() {
    let post = |u: &str| capture::x_post(u).map(|(link, _)| link);
    assert_eq!(post("https://x.com/a_b/status/123?s=09#m"), Some("https://x.com/a_b/status/123".into()));
    assert_eq!(post("https://mobile.twitter.com/a/status/9"), Some("https://x.com/a/status/9".into()));
    assert_eq!(capture::x_post("https://x.com/a/status/12345678901").unwrap().1, "X post by @a (…5678901)");
    assert_eq!(post("https://x.com/a/status/12/photo/1"), Some("https://x.com/a/status/12".into()));
    assert_eq!(post("https://x.com/heydamir"), None);
    assert_eq!(post("https://x.com/i/status/notdigits"), None);
    assert_eq!(capture::x_post("https://x.com/i/status/2127852614994075657?s=09"), Some(("https://x.com/i/status/2127852614994075657".into(), "X post (…4075657)".into())));
    assert_eq!(capture::x_post("https://x.com/i/web/status/2127852614994075657?s=09"), Some(("https://x.com/i/status/2127852614994075657".into(), "X post (…4075657)".into())));
    assert_eq!(post("https://xx.com/a/status/1"), None);
    assert_eq!(post("https://example.org/a/status/1"), None);
}

#[test]
fn the_title_is_the_first_line_and_the_note_keeps_the_rest() {
    assert_eq!(capture::title_and_note("Sharks  came through"), ("Sharks came through".into(), None));
    let (title, note) = capture::title_and_note("Crocodiles survived\nThey eat little.");
    assert_eq!(title, "Crocodiles survived");
    assert_eq!(note.as_deref(), Some("They eat little."));
    assert_eq!(capture::title_and_note("\n  First\n\nSecond").1.as_deref(), Some("Second"));
    let long = "word ".repeat(40);
    let (title, note) = capture::title_and_note(&long);
    assert!(title.chars().count() <= capture::TITLE_MAX + 1 && title.ends_with('…'), "{title}");
    assert!(note.is_some());
}

#[test]
fn draft_values_are_escaped() {
    let page = pages::draft(&serde_json::json!({ "action": "capture", "text": "<script>x</script> & more", "why": "a \"clash\"" }));
    assert!(page.contains("&lt;script&gt;x&lt;/script&gt; &amp; more"));
    assert!(!page.contains("<script>x"));
    assert!(page.contains(save::COULDNT_SAVE));
}

// ---- Phase 5b compile-dependent unit tests (delve::serve::*) ----

#[test]
fn openapi_covers_every_v1_route() {
    let doc = openapi::document();
    assert_eq!(doc["openapi"], "3.1.0");
    let paths = doc["paths"].as_object().expect("paths object");
    for (method, path) in openapi::V1_ROUTES {
        let entry = paths.get(*path).unwrap_or_else(|| panic!("missing OpenAPI path {path}"));
        let key = method.to_ascii_lowercase();
        assert!(entry.get(&key).is_some(), "missing method {method} on OpenAPI path {path}");
    }
    assert_eq!(paths.len(), openapi::V1_ROUTES.len(), "no undocumented or stale paths");
}

#[test]
fn cors_origin_validation_rejects_wildcards_and_bad_schemes() {
    assert_eq!(validate_cors_origin("http://localhost:5173/").unwrap(), "http://localhost:5173");
    assert_eq!(validate_cors_origin("https://app.example.com").unwrap(), "https://app.example.com");
    assert!(validate_cors_origin("*").is_err());
    assert!(validate_cors_origin("http://*").is_err());
    assert!(validate_cors_origin("ftp://localhost").is_err());
    assert!(validate_cors_origin("http://localhost:5173/path").is_err());
}

#[test]
fn sse_hub_scoping_and_subscriber_cap() {
    let hub = Arc::new(SseHub::new());
    let mut streams = Vec::new();
    for _ in 0..MAX_SSE_SUBSCRIBERS {
        streams.push(hub.subscribe(None, Duration::from_secs(5)).expect("within cap"));
    }
    assert!(hub.subscribe(None, Duration::from_secs(5)).is_none(), "past cap must be refused");
    assert_eq!(hub.subscriber_count(), MAX_SSE_SUBSCRIBERS);

    // Dropping one subscriber frees its slot immediately.
    streams.pop();
    assert_eq!(hub.subscriber_count(), MAX_SSE_SUBSCRIBERS - 1);
    let mut store_stream = hub.subscribe(Some("store".into()), Duration::from_secs(5)).expect("slot freed");
    let mut default_stream = streams.pop().unwrap();

    // Drain initial ": ok\n\n" comment on both.
    let mut buf = [0u8; 64];
    let n = store_stream.read(&mut buf).unwrap();
    assert!(String::from_utf8_lossy(&buf[..n]).contains(": ok"));
    let n = default_stream.read(&mut buf).unwrap();
    assert!(String::from_utf8_lossy(&buf[..n]).contains(": ok"));

    // Broadcast to "store" only reaches store_stream.
    hub.broadcast(
        Some("store"),
        &[LibraryEvent::LabelConfirmed { id: "store-item".into(), other: None, label: Label::Documented }],
    );
    let mut ev_buf = [0u8; 256];
    let n = store_stream.read(&mut ev_buf).unwrap();
    let text = String::from_utf8_lossy(&ev_buf[..n]);
    assert!(text.contains("event: label.confirmed"), "{text}");
    assert!(text.contains("store-item"), "{text}");

    // Shutdown cleanly closes streams with EOF (0 bytes).
    hub.shutdown();
    assert_eq!(default_stream.read(&mut ev_buf).unwrap(), 0);
}

#[test]
fn ui_dir_serves_files_and_blocks_traversal() {
    let root = TestDir::new("serve-ui-dir");
    let dist = root.join("dist");
    fs::create_dir_all(dist.join("assets")).unwrap();
    fs::write(dist.join("index.html"), "<h1>Hi</h1>").unwrap();
    fs::write(dist.join("assets/main.js"), "export {};").unwrap();
    fs::write(root.join("outside.txt"), "secret").unwrap();
    let canon_dist = fs::canonicalize(&dist).unwrap();

    match pages::serve_ui_file(&canon_dist, "/") {
        UiFile::Found { content_type, body } => {
            assert_eq!(content_type, "text/html; charset=utf-8");
            assert_eq!(body, b"<h1>Hi</h1>");
        }
        _ => panic!("expected index.html"),
    }
    match pages::serve_ui_file(&canon_dist, "/assets/main.js") {
        UiFile::Found { content_type, .. } => assert_eq!(content_type, "text/javascript; charset=utf-8"),
        _ => panic!("expected main.js"),
    }
    assert!(matches!(pages::serve_ui_file(&canon_dist, "/../outside.txt"), UiFile::Forbidden));
    assert!(matches!(pages::serve_ui_file(&canon_dist, "/%2e%2e/outside.txt"), UiFile::Forbidden));
    assert!(matches!(pages::serve_ui_file(&canon_dist, "/missing.js"), UiFile::NotFound));
}

#[test]
fn serve_start_refuses_non_loopback_in_local_mode() {
    let dir = TestDir::new("serve-loopback-unit");
    let lib = dir.join("lib");
    let state = dir.join("state");
    let agents = dir.join("agents");
    fs::create_dir_all(lib.join("pages")).unwrap();
    fs::write(lib.join("README.md"), "# Lib\n").unwrap();
    let cfg = Config {
        listen: "0.0.0.0:8790".into(),
        origins: Vec::new(),
        cors: Vec::new(),
        library: lib,
        libraries: BTreeMap::new(),
        state,
        agents,
        local: true,
        ui_dir: None,
        allow_agents: false,
    };
    let err = match start(cfg) {
        Ok(running) => {
            running.stop();
            panic!("must refuse non-loopback");
        }
        Err(err) => err,
    };
    assert!(err.to_lowercase().contains("loopback"), "{err}");
}

#[test]
fn decode_path_preserves_plus_while_decoding_percent_escapes() {
    assert_eq!(decode_path("chunk+abc.js"), "chunk+abc.js");
    assert_eq!(decode_path("caf%C3%A9+1%202"), "café+1 2");
    assert_eq!(decode_path("100%"), "100%");

    let root = TestDir::new("serve-ui-plus");
    let dist = root.join("dist");
    fs::create_dir_all(dist.join("assets")).unwrap();
    fs::write(dist.join("assets/chunk+abc.js"), "export const x = 1;").unwrap();
    let canon_dist = fs::canonicalize(&dist).unwrap();
    match pages::serve_ui_file(&canon_dist, "/assets/chunk+abc.js") {
        UiFile::Found { content_type, body } => {
            assert_eq!(content_type, "text/javascript; charset=utf-8");
            assert_eq!(body, b"export const x = 1;");
        }
        _ => panic!("expected chunk+abc.js to be found"),
    }
}

#[test]
fn cli_default_listen_uses_loopback() {
    assert_eq!(cli::resolved_listen(&["--local".into()]).unwrap(), "127.0.0.1:8790");
    assert_eq!(cli::resolved_listen(&[]).unwrap(), "127.0.0.1:8790");
    assert_eq!(cli::resolved_listen(&["--local".into(), "--listen".into(), "127.0.0.1:9000".into()]).unwrap(), "127.0.0.1:9000");
}
