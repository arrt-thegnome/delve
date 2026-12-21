//! `delve index`, `delve near` and `delve dupes --meaning` (step 10.1a):
//! parsing, the worded refusals, Ollama down or without the model, a
//! remote endpoint, and the read-only wall. No test calls the real Ollama.

use super::*;
use crate::cli::{parse, read_only_may, Command};
use delve::config::Config;
use delve::local::fake::{reply, serve, Fake};
use delve::local::{index_path, Embedder};
use delve::plugin::manifest::ModelBackendSpec;
use delve::testdir::TestDir;

pub(super) fn arguments(list: &[&str]) -> Vec<String> {
    list.iter().map(|a| a.to_string()).collect()
}

/// A library with these pages, and this thread's state folder in a fresh
/// folder with no user config.
pub(super) fn library(name: &str, pages: &[(&str, &str)]) -> (TestDir, TestDir) {
    let dir = TestDir::new(name);
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    let state = TestDir::new(&format!("{name}-state"));
    delve_base::state::set_home(Some(state.to_path_buf()));
    delve::config::set_override(Some(Config::default()));
    (dir, state)
}

/// The words a command line is refused with ("" when it parses).
pub(super) fn refused(list: &[&str]) -> String {
    parse(&arguments(list)).err().unwrap_or_default()
}

pub(super) fn page(title: &str, body: &str) -> String {
    format!("---\ntitle: {title}\n---\n{body}\n")
}

pub(super) fn options(dir: &TestDir, list: &[&str]) -> Options {
    let mut o = parse(&arguments(list)).unwrap();
    o.dir = dir.to_path_buf();
    o
}

fn fake(_model: &str) -> Result<Box<dyn Embedder>, String> {
    Ok(Box::new(Fake::new("bge-m3", &[("kw-a", [1.0, 0.0, 0.0]), ("kw-b", [0.9, 0.1, 0.0])])))
}

/// A config whose Ollama entries are these (id, endpoint).
pub(super) fn ollama_at(entries: &[(&str, &str)]) {
    let mut config = Config::default();
    for (id, endpoint) in entries {
        let spec = ModelBackendSpec {
            id: id.to_string(),
            label: id.to_string(),
            kind: "ollama".into(),
            endpoint: Some(endpoint.to_string()),
            model: None,
            api_key_env: None,
            argv: Vec::new(),
            paid: None,
            requires_network: false,
            timeout_secs: None,
        };
        config.models.insert(id.to_string(), spec);
    }
    delve::config::set_override(Some(config));
}

/// A loopback port nothing listens on.
pub(super) fn closed_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Case 17: the commands parse; `near` with no id and `index extra` don't.
#[test]
fn the_meaning_commands_parse() {
    let o = parse(&arguments(&["index"])).unwrap();
    assert_eq!((o.command.as_str(), o.group(), o.local.rebuild), ("index", Command::Local, false));
    assert!(parse(&arguments(&["index", "--rebuild"])).unwrap().local.rebuild);
    assert_eq!(parse(&arguments(&["index", "--model", "nomic-embed-text"])).unwrap().model.as_deref(), Some("nomic-embed-text"));
    let o = parse(&arguments(&["near", "edward-bernays"])).unwrap();
    assert_eq!((o.command.as_str(), o.id.as_deref(), o.limit, o.json), ("near", Some("edward-bernays"), 10, false));
    let o = parse(&arguments(&["near", "x", "--limit", "5", "--json"])).unwrap();
    assert_eq!((o.limit, o.json, o.group()), (5, true, Command::Local));
    let o = parse(&arguments(&["dupes", "--meaning"])).unwrap();
    assert_eq!((o.command.as_str(), o.local.meaning, o.group()), ("dupes", true, Command::Local));
    assert!(parse(&arguments(&["dupes", "--meaning", "--json"])).unwrap().json);
    let plain = parse(&arguments(&["dupes"])).unwrap();
    assert_eq!((plain.local.meaning, plain.group()), (false, Command::Health), "dupes alone is today's");
    assert!(refused(&["near"]).contains("near needs"));
    assert!(refused(&["index", "extra"]).contains("extra"));
    assert!(parse(&arguments(&["near", "a", "b"])).is_err());
    assert!(parse(&arguments(&["dupes", "--meaning", "--rebuild"])).is_err());
}

/// Case 9: `--limit` takes 1 to 100.
#[test]
fn near_takes_a_limit_from_1_to_100() {
    for n in ["1", "100"] {
        assert!(parse(&arguments(&["near", "x", "--limit", n])).is_ok(), "{n}");
    }
    for n in ["0", "101", "x"] {
        let err = refused(&["near", "x", "--limit", n]);
        assert!(err.contains("--limit needs a number from 1 to 100"), "{n}: {err}");
    }
}

/// Case 10: an unknown id is refused in words; no index says to make one.
#[test]
fn near_refuses_an_unknown_id_and_a_missing_index() {
    let (dir, _state) = library("local-cli-refuse", &[("a", &page("A", "kw-a"))]);
    let err = run_in(&options(&dir, &["near", "nope"]), false, &fake).unwrap_err();
    assert_eq!(err, "there is no thought 'nope'");
    let err = run_in(&options(&dir, &["near", "a"]), true, &fake).unwrap_err();
    assert_eq!(err, "No meaning index for this library yet: run `delve index`.");
    let err = run_in(&options(&dir, &["dupes", "--meaning"]), true, &fake).unwrap_err();
    assert_eq!(err, "No meaning index for this library yet: run `delve index`.");
}

/// A page with no vector is refused in words, never an empty list: a list
/// page (it's never indexed), and a page added since the index was built
/// while it can't be updated (read only, or Ollama down).
#[test]
fn near_on_a_page_with_no_vector_says_why() {
    let list = "---\ntitle: Reading list\nlong: true\nlist: true\n---\n- [A](a.md)\n";
    let (dir, _state) = library("local-cli-novector", &[("a", &page("A", "kw-a")), ("b", &page("Bee", "kw-b")), ("reading", list)]);
    run_in(&options(&dir, &["index"]), false, &fake).unwrap();
    let err = run_in(&options(&dir, &["near", "reading"]), false, &fake).unwrap_err();
    assert_eq!(err, "Reading list [reading] is a list page: list pages aren't searched by meaning.");
    std::fs::write(dir.join("pages/c.md"), page("Sea", "kw-a too")).unwrap();
    let err = run_in(&options(&dir, &["near", "c"]), true, &fake).unwrap_err();
    assert!(err.starts_with("Sea [c] isn't in the saved meaning index yet: run `delve index`."), "{err}");
    assert!(err.contains("Read only:"), "says why it couldn't update: {err}");
    let endpoint = format!("http://127.0.0.1:{}", closed_port());
    ollama_at(&[("x", &endpoint)]);
    let err = run_in(&options(&dir, &["near", "c"]), false, &ollama_for).unwrap_err();
    assert!(err.starts_with("Sea [c] isn't in the saved meaning index yet: run `delve index`."), "{err}");
    assert!(err.contains("Ollama isn't running"), "says why it couldn't update: {err}");
    delve::config::set_override(Some(Config::default()));
    let err = run_in(&options(&dir, &["near", "library"]), false, &fake).unwrap_err();
    assert!(err.ends_with("[library] is the library's root: it isn't searched by meaning."), "{err}");
}

/// An Ollama endpoint written for chat (`…/v1`, `…/v1/chat/completions`)
/// is the same Ollama: meaning search uses its root, not `…/v1/api/…`.
#[test]
fn a_chat_style_ollama_endpoint_is_the_same_ollama() {
    for written in ["http://127.0.0.1:11434", "http://127.0.0.1:11434/", "http://127.0.0.1:11434/v1", "http://127.0.0.1:11434/v1/", "http://127.0.0.1:11434/v1/chat/completions"] {
        ollama_at(&[("x", written)]);
        assert_eq!(delve::local::endpoint(&delve::config::load()), "http://127.0.0.1:11434", "{written}");
    }
    let (port, _) = serve(vec![("/api/version", reply(200, r#"{"version":"0.40.7"}"#)), ("/api/tags", reply(200, r#"{"models":[{"name":"bge-m3:latest"}]}"#))]);
    ollama_at(&[("x", &format!("http://127.0.0.1:{port}/v1"))]);
    assert!(ollama_for("bge-m3").unwrap().ready().is_ok(), "the /v1 endpoint's Ollama is up");
    delve::config::set_override(Some(Config::default()));
}

/// `delve index` says what it did; `near` then lists the closest page.
#[test]
fn index_then_near_print_their_lines() {
    let (dir, _state) = library("local-cli-near", &[("a", &page("A", "kw-a")), ("b", &page("Bee", "kw-b"))]);
    let out = run_in(&options(&dir, &["index"]), false, &fake).unwrap();
    assert!(out.last().unwrap().starts_with("Indexed 2 pages (2 pieces) with bge-m3: 2 new, 0 changed, 0 gone ("), "{out:?}");
    let out = run_in(&options(&dir, &["near", "a"]), false, &fake).unwrap();
    assert!(out[0].starts_with("0.99  Bee [b]"), "{out:?}");
    let json = run_in(&options(&dir, &["near", "a", "--json"]), false, &fake).unwrap().join("\n");
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["near"][0]["id"], "b");
}

/// Case 6, in words: a broken file is ignored and rebuilt, and `index`
/// says so.
#[test]
fn index_says_when_it_ignored_a_broken_file() {
    let (dir, _state) = library("local-cli-broken", &[("a", &page("A", "kw-a"))]);
    run_in(&options(&dir, &["index"]), false, &fake).unwrap();
    std::fs::write(index_path(&dir, "bge-m3"), b"not an index").unwrap();
    let out = run_in(&options(&dir, &["index"]), false, &fake).unwrap().join("\n");
    assert!(out.contains("ignored") && out.contains("1 new"), "{out}");
}

/// Case 11: Ollama down: `index` fails with the sentence; `near` answers
/// from the saved index and counts the pages changed since.
#[test]
fn with_ollama_down_index_fails_and_near_uses_the_saved_index() {
    let (dir, _state) = library("local-cli-down", &[("a", &page("A", "kw-a")), ("b", &page("Bee", "kw-b"))]);
    run_in(&options(&dir, &["index"]), false, &fake).unwrap();
    std::fs::write(dir.join("pages/b.md"), page("Bee", "kw-b, changed")).unwrap();
    let endpoint = format!("http://127.0.0.1:{}", closed_port());
    ollama_at(&[("x", &endpoint)]);
    let err = run_in(&options(&dir, &["index"]), false, &ollama_for).unwrap_err();
    assert_eq!(err, format!("Ollama isn't running at {endpoint}: start it with `ollama serve` or its service."));
    let out = run_in(&options(&dir, &["near", "a"]), false, &ollama_for).unwrap();
    assert!(out.iter().any(|l| l.starts_with("0.99  Bee [b]")), "{out:?}");
    assert!(out.iter().any(|l| l.contains("1 page changed since it was built")), "{out:?}");
}

/// Case 12: the model not pulled: the pull sentence, with its name.
#[test]
fn a_model_not_pulled_says_to_pull_it() {
    let (dir, _state) = library("local-cli-pull", &[("a", &page("A", "kw-a"))]);
    let (port, _) = serve(vec![("/api/version", reply(200, r#"{"version":"0.40.7"}"#)), ("/api/tags", reply(200, r#"{"models":[{"name":"nomic-embed-text:latest"}]}"#))]);
    ollama_at(&[("x", &format!("http://127.0.0.1:{port}"))]);
    let err = run_in(&options(&dir, &["index"]), false, &ollama_for).unwrap_err();
    assert_eq!(err, "Ollama has no model bge-m3: run `ollama pull bge-m3`.");
    // `name:latest` counts as the bare name.
    assert!(ollama_for("nomic-embed-text").unwrap().ready().is_ok());
}

/// Case 13: an endpoint off this machine is refused before any request.
#[test]
fn a_remote_endpoint_is_refused_and_nothing_is_sent() {
    let (dir, _state) = library("local-cli-remote", &[("a", &page("A", "kw-a"))]);
    let (port, seen) = serve(vec![]);
    // The first entry (by id) is the remote one; the loopback one after it
    // is never tried in its place.
    ollama_at(&[("a-remote", "http://10.0.0.5:11434"), ("b-local", &format!("http://127.0.0.1:{port}"))]);
    let err = run_in(&options(&dir, &["index"]), false, &ollama_for).unwrap_err();
    assert!(err.contains("http://10.0.0.5:11434") && err.contains("only") && err.contains("this machine"), "{err}");
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(seen.lock().unwrap().is_empty(), "no request: {:?}", seen.lock().unwrap());
}

/// Case 16: under `DELVE_READ_ONLY`, `index` is refused, and `near` and
/// `dupes --meaning` read the saved index without writing it.
#[test]
fn read_only_reads_the_saved_index_and_never_writes() {
    let (dir, _state) = library("local-cli-readonly", &[("a", &page("A", "kw-a")), ("b", &page("Bee", "kw-b"))]);
    assert!(read_only_may(true, &options(&dir, &["index"])).unwrap_err().contains("'index'"));
    assert!(read_only_may(true, &options(&dir, &["near", "a"])).is_ok());
    assert!(read_only_may(true, &options(&dir, &["dupes", "--meaning"])).is_ok());
    run_in(&options(&dir, &["index"]), false, &fake).unwrap();
    let path = index_path(&dir, "bge-m3");
    let before = std::fs::read(&path).unwrap();
    std::fs::write(dir.join("pages/c.md"), page("C", "kw-a too")).unwrap();
    let out = run_in(&options(&dir, &["near", "a"]), true, &fake).unwrap();
    assert!(out.iter().any(|l| l.contains("1 page changed since it was built")), "{out:?}");
    run_in(&options(&dir, &["dupes", "--meaning"]), true, &fake).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "the file's bytes don't change");
}
