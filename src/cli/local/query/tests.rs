//! `delve query` (step 10.1b): parsing, the nothing line, the answer with
//! its marks, Sources and Sides, Ollama down or without the chat model, a
//! remote endpoint, read only and `--json`. A fake embedder and a fake
//! chat; no test calls the real Ollama.

use super::super::tests::{arguments, closed_port, library, ollama_at, options, page, refused};
use super::*;
use crate::cli::{parse, read_only_may, Command};
use delve::config::Config;
use delve::local::fake::{reply, serve, Fake, FakeChat};
use delve::local::{index_path, Embedder, NOTHING_THRESHOLD};
use delve::testdir::TestDir;

pub(super) const ANSWER:&str = "Bernays sold the war [b]. Critics call it spin [c]. Gone [nope]. My own view.";

fn claim(title: &str, label: &str, body: &str) -> String {
    format!("---\ntitle: {title}\nkind: claim\nlabel: {label}\n---\n{body}\n")
}

/// b and c answer kw-q; near is just under the threshold for kw-u; q is a
/// question b is for and c against.
fn fixture(name: &str) -> (TestDir, TestDir) {
    let q = "---\ntitle: Is it so?\nkind: question\nchildren:\n  - b | for\n  - c | against\n---\nkw-p the question.\n";
    library(
        name,
        &[("b", &claim("Bee", "DOCUMENTED", "kw-b Bernays sold the war.")), ("c", &claim("Sea", "agent: DISPUTED", "kw-c It was spin.")), ("far", &page("Far", "kw-far")), ("near", &page("Near miss", "kw-n")), ("q", q)],
    )
}

fn embedder() -> Fake {
    let a = NOTHING_THRESHOLD - 0.02;
    let s = (1.0 - a * a).sqrt();
    Fake::new("bge-m3", &[("kw-q", [1.0, 0.0, 0.0]), ("kw-u", [0.0, 0.0, 1.0]), ("kw-b", [0.95, 0.3122, 0.0]), ("kw-c", [0.9, 0.4359, 0.0]), ("kw-far", [0.0, 1.0, 0.0]), ("kw-n", [0.0, s, a]), ("kw-p", [0.0, 1.0, 0.0])])
}

pub(super) fn fake(_model: &str) -> Result<Box<dyn Embedder>, String> {
    Ok(Box::new(embedder()))
}

/// The fixture, indexed.
fn indexed(name: &str) -> (TestDir, TestDir) {
    let (dir, state) = fixture(name);
    super::super::run_in(&options(&dir, &["index"]), false, &fake).unwrap();
    (dir, state)
}

/// A fake chat answering `answer`, and its maker.
fn chat(answer: &str) -> (FakeChat, impl Fn(&str) -> Result<Box<dyn Chat>, String>) {
    let c = FakeChat::new("fake-chat", answer);
    let handed = c.clone();
    (c, move |_: &str| Ok(Box::new(handed.clone()) as Box<dyn Chat>))
}

fn ask(dir: &TestDir, words: &[&str], read_only: bool, answer: &str) -> (Result<Vec<String>, String>, FakeChat) {
    let mut list = vec!["query"];
    list.extend_from_slice(words);
    let (c, make) = chat(answer);
    (run_in(&options(dir, &list), read_only, &fake, &make), c)
}

/// Case 12: the forms that parse, and the two that don't.
#[test]
fn query_parses_a_question_in_quotes_or_words() {
    let o = parse(&arguments(&["query", "a question"])).unwrap();
    assert_eq!((o.command.as_str(), o.words.join(" ").as_str(), o.group(), o.limit, o.json), ("query", "a question", Command::Local, 8, false));
    assert_eq!(parse(&arguments(&["query", "a", "question", "in", "words"])).unwrap().words.join(" "), "a question in words");
    let o = parse(&arguments(&["query", "q", "--chat", "qwen", "--limit", "5", "--json"])).unwrap();
    assert_eq!((o.words.join(" ").as_str(), o.local.chat.as_deref(), o.limit, o.json), ("q", Some("qwen"), 5, true));
    assert!(refused(&["query"]).contains("query needs a question"), "{}", refused(&["query"]));
    assert!(refused(&["query", "  "]).contains("query needs a question"));
    assert!(refused(&["query", "q", "--limit"]).contains("--limit needs a value"), "{}", refused(&["query", "q", "--limit"]));
    assert!(read_only_may(true, &parse(&arguments(&["query", "q"])).unwrap()).is_ok(), "it only reads");
}

/// Case 2: `--limit` takes 1 to 20.
#[test]
fn query_takes_a_limit_from_1_to_20() {
    for n in ["1", "20"] {
        assert_eq!(parse(&arguments(&["query", "q", "--limit", n])).unwrap().limit.to_string(), n);
    }
    for n in ["0", "21", "x"] {
        let err = refused(&["query", "q", "--limit", n]);
        assert!(err.contains("--limit needs a number from 1 to 20"), "{n}: {err}");
    }
}

/// Case 3: a best score just under the threshold prints the nothing line
/// and the `delve ask` offer, and asks no chat; one over it asks.
#[test]
fn nothing_close_says_so_and_asks_no_model() {
    let (dir, _state) = indexed("query-nothing");
    let (out, c) = ask(&dir, &["kw-u", "sourdough?"], false, ANSWER);
    let out = out.unwrap();
    assert!(out[0].starts_with("The library has nothing on this (closest: Near miss (near), ") && out[0].ends_with(")."), "{out:?}");
    assert_eq!(out[1], "Ask it as a research run: delve ask library 'kw-u sourdough?' --start");
    assert!(c.calls.borrow().is_empty(), "no chat call");
    // A dictated question with $, a backtick and quotes pastes into a
    // shell as typed: single quotes, a ' inside written '\''.
    let (out, _) = ask(&dir, &["kw-u", "earn $1 `x` \"y\" it's?"], false, ANSWER);
    assert_eq!(out.unwrap()[1], "Ask it as a research run: delve ask library 'kw-u earn $1 `x` \"y\" it'\\''s?' --start");
    let (out, c) = ask(&dir, &["kw-q", "what was sold?"], false, ANSWER);
    assert!(out.unwrap().iter().all(|l| !l.contains("nothing on this")));
    assert_eq!(c.calls.borrow().len(), 1);
}

/// Cases 5-7 in the printed answer: each sentence with its marks, the
/// Sources, and the Sides from the map even when the answer names one side.
#[test]
fn the_answer_prints_marks_sources_and_both_sides() {
    let (dir, _state) = indexed("query-answer");
    let (out, c) = ask(&dir, &["kw-q", "what was sold?"], false, ANSWER);
    let out = out.unwrap();
    let has = |line: &str| out.iter().any(|l| l == line);
    assert!(has("Bernays sold the war [b]."), "{out:?}");
    assert!(out.iter().any(|l| l.starts_with("Gone [nope].") && l.contains("[nope: no such page]")), "{out:?}");
    assert!(out.iter().any(|l| l.starts_with("My own view.") && l.contains("(the model's own words)")), "{out:?}");
    assert!(has("Sources") && has("  Bee [b] · label: DOCUMENTED") && has("  Sea [c] · label: agent says DISPUTED"), "{out:?}");
    let prompt = &c.calls.borrow()[0].1;
    assert!(prompt.contains("[b]") && prompt.contains("[c]") && prompt.contains("kw-q what was sold?"), "{prompt}");
    // The answer names only the for side; the Sides block shows both.
    let (out, _) = ask(&dir, &["kw-q", "what was sold?"], false, "Only the for side is right [b].");
    let out = out.unwrap();
    let at = out.iter().position(|l| l == "Sides (from the map, not the model)").unwrap_or_else(|| panic!("no Sides: {out:?}"));
    assert_eq!(out[at + 1], "  Is it so? [q]");
    assert!(out[at + 2..].iter().any(|l| l == "    for: Bee [b] · label: DOCUMENTED"), "{out:?}");
    assert!(out[at + 2..].iter().any(|l| l == "    against: Sea [c] · label: agent says DISPUTED"), "{out:?}");
}

/// Case 10: no index says to make one; an empty question is refused.
#[test]
fn no_index_and_an_empty_question_are_refused_in_words() {
    let (dir, _state) = fixture("query-noindex");
    let (out, c) = ask(&dir, &["kw-q", "anything"], false, ANSWER);
    assert_eq!(out.unwrap_err(), "No meaning index for this library yet: run `delve index`.");
    assert!(c.calls.borrow().is_empty());
    let mut o = options(&dir, &["query", "x"]);
    o.words = vec![" ".into()];
    assert!(run_in(&o, false, &fake, &chat(ANSWER).1).unwrap_err().contains("query needs a question"));
}

/// Case 8: Ollama down is the not-running sentence; the chat model not
/// pulled is the pull sentence with its name; a remote endpoint is refused
/// and sees no request.
#[test]
fn ollama_down_a_missing_chat_model_and_a_remote_endpoint_say_so() {
    let (dir, _state) = indexed("query-down");
    let endpoint = format!("http://127.0.0.1:{}", closed_port());
    ollama_at(&[("x", &endpoint)]);
    let err = run_in(&options(&dir, &["query", "kw-q"]), false, &super::super::ollama_for, &chat(ANSWER).1).unwrap_err();
    assert_eq!(err, format!("Ollama isn't running at {endpoint}: start it with `ollama serve` or its service."));
    let (port, _) = serve(vec![("/api/version", reply(200, r#"{"version":"0.40.7"}"#)), ("/api/tags", reply(200, r#"{"models":[{"name":"bge-m3:latest"}]}"#))]);
    ollama_at(&[("x", &format!("http://127.0.0.1:{port}"))]);
    let err = run_in(&options(&dir, &["query", "kw-q", "--chat", "qwen-x"]), false, &fake, &chat_for).unwrap_err();
    assert_eq!(err, "Ollama has no model qwen-x: run `ollama pull qwen-x`.");
    let (port, seen) = serve(vec![]);
    ollama_at(&[("a-remote", "http://10.0.0.5:11434"), ("b-local", &format!("http://127.0.0.1:{port}"))]);
    let err = run_in(&options(&dir, &["query", "kw-q"]), false, &fake, &chat_for).unwrap_err();
    assert!(err.contains("http://10.0.0.5:11434") && err.contains("only"), "{err}");
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(seen.lock().unwrap().is_empty(), "no request: {:?}", seen.lock().unwrap());
    delve::config::set_override(Some(Config::default()));
}

/// The files under a folder and their bytes.
fn files(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().to_string(), std::fs::read(e.path()).unwrap_or_default())).collect();
    out.sort();
    out
}

/// Case 11: under `DELVE_READ_ONLY` it answers from the saved index, whose
/// bytes don't change, and writes no page.
#[test]
fn read_only_answers_from_the_saved_index_and_writes_nothing() {
    let (dir, _state) = indexed("query-readonly");
    std::fs::write(dir.join("pages/e.md"), page("Eee", "kw-b again")).unwrap();
    let index = index_path(&dir, "bge-m3");
    let (before, pages) = (std::fs::read(&index).unwrap(), files(&dir.join("pages")));
    let (out, c) = ask(&dir, &["kw-q", "what was sold?"], true, ANSWER);
    let out = out.unwrap();
    assert!(out.iter().any(|l| l == "Bernays sold the war [b]."), "{out:?}");
    assert!(out.iter().any(|l| l.contains("1 page changed since it was built")), "{out:?}");
    assert_eq!(c.calls.borrow().len(), 1);
    assert_eq!(std::fs::read(&index).unwrap(), before, "the index's bytes don't change");
    assert_eq!(files(&dir.join("pages")), pages, "no page written");
}

/// Case 13: `--json` holds every part, and the nothing case says so.
#[test]
fn json_holds_pages_sentences_sources_and_sides() {
    let (dir, _state) = indexed("query-json");
    let (out, _) = ask(&dir, &["kw-q", "what was sold?", "--json"], false, ANSWER);
    let v: serde_json::Value = serde_json::from_str(&out.unwrap().join("\n")).unwrap();
    assert_eq!(v["question"], "kw-q what was sold?");
    assert_eq!(v["dir"].as_str(), Some(dir.to_str().unwrap()));
    assert_eq!((v["model"].as_str(), v["chat"].as_str(), v["nothing"].as_bool()), (Some("bge-m3"), Some("fake-chat"), Some(false)));
    // With an answer, closest and ask are there and null (not left out).
    assert_eq!((v.get("closest"), v.get("ask")), (Some(&serde_json::Value::Null), Some(&serde_json::Value::Null)), "{v}");
    let first = &v["pages"][0];
    assert_eq!((first["id"].as_str(), first["title"].as_str(), first["label"].as_str(), first["score"].as_f64()), (Some("b"), Some("Bee"), Some("DOCUMENTED"), Some(0.95)));
    assert_eq!(first.get("heading"), Some(&serde_json::Value::Null), "a short page's heading is null: {first}");
    let s0 = &v["sources"][0];
    assert_eq!((s0["title"].as_str(), s0["label"].as_str(), s0["label_by_agent"].as_bool()), (Some("Bee"), Some("DOCUMENTED"), Some(false)));
    assert_eq!((v["sources"][1]["title"].as_str(), v["sources"][1]["label"].as_str()), (Some("Sea"), Some("DISPUTED")));
    assert_eq!(v["sides"][0]["title"].as_str(), Some("Is it so?"));
    assert_eq!((v["sides"][0]["for"][0]["title"].as_str(), v["sides"][0]["against"][0]["label"].as_str()), (Some("Bee"), Some("DISPUTED")));
    assert_eq!(v["pages"][1]["id"], "c");
    assert_eq!(v["answer"], ANSWER);
    let s = &v["sentences"];
    assert_eq!((s[0]["text"].as_str(), s[0]["cites"][0]["id"].as_str(), s[0]["cites"][0]["mark"].as_str(), s[0]["own_words"].as_bool()), (Some("Bernays sold the war [b]."), Some("b"), Some("sent"), Some(false)));
    assert_eq!(s[2]["cites"][0]["mark"], "no_page");
    assert_eq!(s[3]["own_words"], true);
    assert_eq!((v["sources"][0]["id"].as_str(), v["sources"][0]["words"].as_str()), (Some("b"), Some("label: DOCUMENTED")));
    assert_eq!((v["sources"][1]["id"].as_str(), v["sources"][1]["label_by_agent"].as_bool()), (Some("c"), Some(true)));
    let side = &v["sides"][0];
    assert_eq!((side["question"].as_str(), side["for"][0]["id"].as_str(), side["against"][0]["id"].as_str()), (Some("q"), Some("b"), Some("c")));
    assert_eq!((side["more_for"].as_u64(), side["more_against"].as_u64()), (Some(0), Some(0)));
    assert!(v["seconds"].is_number() && v["note"].is_null(), "{v}");
    let (out, _) = ask(&dir, &["kw-u", "sourdough?", "--json"], false, ANSWER);
    let v: serde_json::Value = serde_json::from_str(&out.unwrap().join("\n")).unwrap();
    assert_eq!((v["nothing"].as_bool(), v["answer"].is_null(), v["closest"]["id"].as_str()), (Some(true), true, Some("near")));
    assert_eq!(v["ask"], "delve ask library 'kw-u sourdough?' --start");
    assert_eq!((v["closest"]["title"].as_str(), v["dir"].as_str()), (Some("Near miss"), Some(dir.to_str().unwrap())));
}
