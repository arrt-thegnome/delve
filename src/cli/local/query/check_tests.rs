//! Case 2 of step 10.11a-1: `delve query` with its claims checked. Each
//! test is one lettered line of the rule. A fake embedder and fake chats;
//! no test calls the real Ollama.

use super::super::tests::{arguments, closed_port, library, ollama_at, options};
use super::tests::{fake, ANSWER};
use super::*;
use crate::cli::parse;
use delve::config::Config;
use delve::local::fake::{reply, serve, FakeChat};
use delve::local::{index_path, CHECK_MODEL, REACHED};
use delve::testdir::TestDir;
use serde_json::Value;
use std::cell::RefCell;

/// b is DOCUMENTED with sources, f is FALSE, c an agent's DISPUTED; q is a
/// question b is for and c against.
fn indexed(name: &str) -> (TestDir, TestDir) {
    let page = |title: &str, label: &str, body: &str| format!("---\ntitle: {title}\nkind: claim\nlabel: {label}\nsources:\n  - A book (read: full)\n  - A site\n---\n{body}\n");
    let q = "---\ntitle: Is it so?\nkind: question\nchildren:\n  - b | for\n  - c | against\n---\nkw-p the question.\n";
    let pages = [
        ("b", page("Bee", "DOCUMENTED", "kw-b Bernays sold the war.")),
        ("c", page("Sea", "agent claude/claude-opus-5-5: DISPUTED", "kw-c It was never spin.")),
        ("far", "---\ntitle: Far\n---\nkw-far It was far away.\n".to_string()),
        ("f", page("Eff", "FALSE", "kw-c The moon is made of cheese.")),
        ("q", q.to_string()),
    ];
    let (dir, state) = library(name, &pages.iter().map(|(id, text)| (*id, text.as_str())).collect::<Vec<_>>());
    super::super::run_in(&options(&dir, &["index"]), false, &fake).unwrap();
    (dir, state)
}

fn part(part: &str, finding: &str, quote: &str) -> Value {
    json!({ "part": part, "says": finding, "quote": quote })
}

/// A fake that answers `answer` and checks claims from this table: words
/// of the claim or the note, then the claim's parts.
fn checker(answer: &str, table: &[(&str, Vec<Value>)]) -> FakeChat {
    let shaped = table.iter().map(|(k, parts)| (k.to_string(), Ok(json!({ "parts": parts }).to_string()))).collect();
    FakeChat { shaped, ..FakeChat::new("fake-chat", answer) }
}

/// ANSWER's claims: b's stated, c's opposite.
fn usual() -> FakeChat {
    checker(ANSWER, &[("Bernays", vec![part("Bernays sold the war", "stated", "bernays sold the war")]), ("Critics", vec![part("it is spin", "opposite", "It was never spin")])])
}

fn ask(dir: &TestDir, words: &[&str], read_only: bool, c: &FakeChat) -> Vec<String> {
    let mut list = vec!["query", "kw-q"];
    list.extend_from_slice(words);
    run_in(&options(dir, &list), read_only, &fake, &|_| Ok(Box::new(c.clone()))).unwrap()
}

fn as_json(lines: &[String]) -> Value {
    serde_json::from_str(&lines.join("\n")).unwrap()
}

/// The lines under a sentence, up to the next one.
fn under<'a>(out: &'a [String], sentence: &str) -> Vec<&'a str> {
    let at = out.iter().position(|l| l.starts_with(sentence)).unwrap_or_else(|| panic!("no {sentence:?}: {out:#?}"));
    out[at + 1..].iter().take_while(|l| l.starts_with("  ")).map(String::as_str).collect()
}

const TELLS: &str = "library note, not the original source · how its sources were read: 1 untagged, 1 full";

#[test]
fn a_a_claim_then_its_finding_note_label_reach_and_quote() {
    let (dir, _state) = indexed("check-a");
    let out = ask(&dir, &[], false, &usual());
    assert_eq!(under(&out, "Bernays sold the war [b]."), [format!("  BACKED · Bee [b] · label: DOCUMENTED · {TELLS}"), "    says: “Bernays sold the war”".into()]);
    assert_eq!(under(&out, "Critics call it spin [c]."), [format!("  MAY CONFLICT, read it · Sea [c] · label: agent says DISPUTED (claude/claude-opus-5-5) · {TELLS}"), "    on “it is spin”, the note's words: “It was never spin”".into()]);
    assert_eq!(under(&out, "Gone [nope]."), ["  NOTE UNAVAILABLE · [nope] · no such page"]);
    assert!(out.iter().any(|l| l == "My own view.  (the model's own words)") && under(&out, "My own view.").is_empty(), "{out:#?}");
    let foot = out.last().unwrap();
    assert!(foot.contains(CHECK_MODEL) && foot.contains("local model") && foot.contains("can be wrong") && foot.contains("not the original source"), "{foot}");
    // Partly backed names what's missing; two halves are read together.
    let (one, two) = (vec![part("the first", "stated", "Bernays sold the war"), part("the second", "not stated", "")], vec![part("the first", "not stated", ""), part("the second", "stated", "It was never spin")]);
    let out = ask(&dir, &[], false, &checker("Two things [b][c].", &[("kw-b", one), ("kw-c", two)]));
    let lines = under(&out, "Two things [b][c].");
    assert!(lines[0].starts_with("  PARTLY BACKED · Bee [b]") && lines[2] == "    not found: the second", "{lines:#?}");
    assert_eq!(lines.last(), Some(&"  Each note backs part of this: read them together."));
}

/// "Each note" only when that's every note cited: with a third that doesn't
/// back any part, the line names the ones that do.
#[test]
fn a_read_together_names_only_the_notes_that_back_a_part() {
    let (dir, _state) = indexed("check-three");
    let halves = || vec![("kw-b", vec![part("the first", "stated", "Bernays sold the war"), part("the second", "not stated", "")]), ("kw-c", vec![part("the first", "not stated", ""), part("the second", "stated", "It was never spin")])];
    for third in [part("the first", "not stated", ""), part("the first", "opposite", "The moon is made of cheese")] {
        let mut table = halves();
        table.insert(0, ("cheese", vec![third]));
        let out = ask(&dir, &[], false, &checker("Two things [b][c][f].", &table));
        let lines = under(&out, "Two things [b][c][f].");
        assert_eq!(lines.last(), Some(&"  [b] and [c] each back part of this: read them together."), "{lines:#?}");
    }
}

/// The model misses words that are there and calls words opposite that
/// agree, so Delve never says a note contradicts a claim or lacks it: only
/// that it may, or that nothing was found, and to read the note.
#[test]
fn a_a_finding_never_claims_more_than_was_checked() {
    let (dir, _state) = indexed("check-words");
    let missing = || vec![part("it was spin", "not stated", "")];
    let c = checker("Critics call it spin [c]. Bernays had help [b].", &[("spin", vec![part("it is spin", "opposite", "It was never spin"), missing().remove(0)]), ("help", missing())]);
    let out = ask(&dir, &[], false, &c);
    assert!(under(&out, "Critics")[0].starts_with("  MAY CONFLICT, read it · Sea [c] · "), "{out:#?}");
    assert_eq!(under(&out, "Bernays had help"), [format!("  NOT FOUND, read it · Bee [b] · label: DOCUMENTED · {TELLS}")]);
    let all = out.join("\n").to_lowercase();
    for claimed in ["contradict", "not in the note", "doesn't say", "says otherwise", "opposite"] {
        assert!(!all.contains(claimed), "{claimed}: {out:#?}");
    }
    let v = as_json(&ask(&dir, &["--json"], false, &c));
    assert_eq!((v["findings"][0]["finding"].as_str(), v["findings"][1]["finding"].as_str()), (Some("may_conflict"), Some("not_found")));
}

#[test]
fn b_the_label_stands_on_the_findings_line() {
    let (dir, _state) = indexed("check-b");
    let c = checker("The moon is cheese [f]. It was not spin [c].", &[("cheese", vec![part("cheese", "stated", "made of cheese")]), ("spin", vec![part("no spin", "stated", "It was never spin")])]);
    let out = ask(&dir, &[], false, &c);
    assert!(under(&out, "The moon")[0].starts_with("  BACKED · Eff [f] · label: FALSE · "), "{out:#?}");
    assert!(under(&out, "It was not")[0].starts_with("  BACKED · Sea [c] · label: agent says DISPUTED (claude/claude-opus-5-5) · "), "{out:#?}");
}

#[test]
fn c_the_answer_still_prints_when_the_checking_model_is_down_or_not_pulled() {
    let (dir, _state) = indexed("check-c");
    let answers = FakeChat::new("other", ANSWER);
    let make = |model: &str| if model == CHECK_MODEL { chat_for(model) } else { Ok(Box::new(answers.clone()) as Box<dyn Chat>) };
    let down = format!("http://127.0.0.1:{}", closed_port());
    let (port, _) = serve(vec![("/api/version", reply(200, r#"{"version":"0.40.7"}"#)), ("/api/tags", reply(200, r#"{"models":[{"name":"bge-m3:latest"}]}"#))]);
    for (endpoint, fix) in [(down.clone(), format!("Ollama isn't running at {down}: start it with `ollama serve` or its service.")), (format!("http://127.0.0.1:{port}"), format!("Ollama has no model {CHECK_MODEL}: run `ollama pull {CHECK_MODEL}`."))] {
        ollama_at(&[("x", &endpoint)]);
        let out = run_in(&options(&dir, &["query", "kw-q", "--chat", "other"]), false, &fake, &make).unwrap();
        assert_eq!(under(&out, "Bernays sold the war [b]."), [format!("  NOT CHECKED · Bee [b] · label: DOCUMENTED · {fix}")]);
        for line in ["My own view.  (the model's own words)", "Sources", "Sides (from the map, not the model)"] {
            assert!(out.iter().any(|l| l == line), "{line}: {out:#?}");
        }
        assert!(!out.iter().any(|l| l.contains("Checked by")), "{out:#?}");
    }
    delve::config::set_override(Some(Config::default()));
}

#[test]
fn d_no_check_prints_what_query_printed_before() {
    let (dir, _state) = indexed("check-d");
    let c = usual();
    let mut out = ask(&dir, &["--no-check"], false, &c);
    let last = out.pop().unwrap();
    let sent = out.iter().find(|l| l.starts_with("Pages sent: ")).cloned().unwrap_or_default();
    assert_eq!(
        out,
        [
            "Bernays sold the war [b].",
            "Critics call it spin [c].",
            "Gone [nope].  [nope: no such page]",
            "My own view.  (the model's own words)",
            "",
            "Sources",
            "  Bee [b] · label: DOCUMENTED",
            "  Sea [c] · label: agent says DISPUTED (claude/claude-opus-5-5)",
            "",
            "Sides (from the map, not the model)",
            "  Is it so? [q]",
            "    for: Bee [b] · label: DOCUMENTED",
            "    against: Sea [c] · label: agent says DISPUTED (claude/claude-opus-5-5)",
            "    more in the library: 0 for, 0 against",
            "",
            &sent,
        ]
    );
    assert!(last.starts_with("Answered by fake-chat from 5 pages (") && last.ends_with(" s)."), "{last}");
    assert_eq!((c.calls.borrow().len(), c.shaped_calls.borrow().len()), (1, 0));
}

#[test]
fn e_nothing_close_asks_no_model() {
    let (dir, _state) = indexed("check-e");
    let mut o = options(&dir, &["query", "kw-u", "--json"]);
    let v = as_json(&run_in(&o, false, &fake, &|m| panic!("asked {m}")).unwrap());
    assert_eq!((v["nothing"].as_bool(), v["checked"].as_bool(), v["check_model"].is_null(), v["findings"].as_array().map(Vec::len)), (Some(true), Some(false), true, Some(0)), "{v}");
    o.json = false;
    assert!(run_in(&o, false, &fake, &|m| panic!("asked {m}")).unwrap()[0].starts_with("The library has nothing on this"));
}

#[test]
fn f_chat_names_who_answers_not_who_checks() {
    let (dir, _state) = indexed("check-f");
    let (c, asked) = (usual(), RefCell::new(Vec::new()));
    let make = |model: &str| {
        asked.borrow_mut().push(model.to_string());
        Ok(Box::new(FakeChat { name: model.into(), ..c.clone() }) as Box<dyn Chat>)
    };
    let out = run_in(&options(&dir, &["query", "kw-q", "--chat", "other"]), false, &fake, &make).unwrap();
    assert_eq!(*asked.borrow(), ["other", CHECK_MODEL]);
    assert!(out.iter().any(|l| l.starts_with("Answered by other")) && out.iter().any(|l| l.starts_with(&format!("Checked by {CHECK_MODEL}"))), "{out:#?}");
}

#[test]
fn g_json_adds_the_findings_and_changes_nothing_else() {
    let (dir, _state) = indexed("check-g");
    let mut v = as_json(&ask(&dir, &["--json"], false, &usual()));
    let mut bare = as_json(&ask(&dir, &["--json", "--no-check"], false, &usual()));
    let note = |id: &str| bare["sources"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap().clone();
    assert_eq!((v["checked"].as_bool(), v["check_model"].as_str(), v["check_seconds"].is_number(), &v["read_together"]), (Some(true), Some(CHECK_MODEL), true, &json!([])));
    let reads = "1 untagged, 1 full";
    assert_eq!(
        v["findings"],
        json!([
            { "sentence": 0, "id": "b", "finding": "backed", "reason": null, "parts": [{ "part": "Bernays sold the war", "says": "stated", "quote": "Bernays sold the war" }], "note": note("b"), "reached": REACHED, "sources_read": reads, "section": null, "cut": 0 },
            { "sentence": 1, "id": "c", "finding": "may_conflict", "reason": null, "parts": [{ "part": "it is spin", "says": "opposite", "quote": "It was never spin" }], "note": note("c"), "reached": REACHED, "sources_read": reads, "section": null, "cut": 0 },
            { "sentence": 2, "id": "nope", "finding": "note_unavailable", "reason": "no such page", "parts": [], "note": null, "reached": null, "sources_read": null, "section": null, "cut": 0 },
        ])
    );
    assert_eq!((bare["checked"].as_bool(), bare["check_model"].is_null(), bare["check_seconds"].is_null(), &bare["findings"], &bare["read_together"]), (Some(false), true, true, &json!([]), &json!([])));
    for new in ["checked", "check_model", "check_seconds", "findings", "read_together", "seconds"] {
        assert!(v.as_object_mut().unwrap().remove(new).is_some() && bare.as_object_mut().unwrap().remove(new).is_some(), "{new}");
    }
    assert_eq!(v, bare, "every older field is the same");
    let old = ["answer", "ask", "chat", "closest", "dir", "model", "note", "nothing", "pages", "question", "sentences", "sides", "sources"];
    assert_eq!(bare.as_object().unwrap().keys().map(String::as_str).collect::<std::collections::BTreeSet<_>>(), old.into());
    assert_eq!(bare["sentences"][0], json!({ "text": "Bernays sold the war [b].", "cites": [{ "id": "b", "mark": "sent" }], "own_words": false }));
}

/// Every file under a folder, with its bytes.
fn files(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for path in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
        if path.is_dir() { out.extend(files(&path)) } else { out.push((path.clone(), std::fs::read(&path).unwrap())) }
    }
    out.sort();
    out
}

#[test]
fn h_a_contradiction_writes_nothing() {
    let (dir, _state) = indexed("check-h");
    let before = (files(&dir), std::fs::read(index_path(&dir, "bge-m3")).unwrap());
    for read_only in [false, true] {
        let out = ask(&dir, &[], read_only, &usual());
        assert!(out.iter().any(|l| l.contains("MAY CONFLICT")), "{out:#?}");
        assert!((files(&dir), std::fs::read(index_path(&dir, "bge-m3")).unwrap()) == before, "read only {read_only}: something was written");
    }
}

#[test]
fn i_a_long_quote_and_a_long_title_print_whole() {
    let quote = format!("The long {}end", "words go on and on ".repeat(16));
    let title = format!("Bee {}", "of a very long title ".repeat(10)).trim().to_string();
    assert!(quote.len() >= 300 && title.len() >= 200);
    let (dir, _state) = library("check-i", &[("b", &format!("---\ntitle: {title}\n---\nkw-b {quote}.\n"))]);
    super::super::run_in(&options(&dir, &["index"]), false, &fake).unwrap();
    let out = ask(&dir, &[], false, &checker("It goes on [b].", &[("It goes", vec![part("it goes on", "stated", &quote)])]));
    assert_eq!(under(&out, "It goes on"), [format!("  BACKED · {title} [b] · no label · {REACHED} · it lists no sources"), format!("    says: “{quote}”")]);
}

/// `--no-check` parses for `query` only.
#[test]
fn no_check_is_querys_flag() {
    assert!(parse(&arguments(&["query", "q", "--no-check"])).unwrap().local.no_check);
    assert!(!parse(&arguments(&["query", "q"])).unwrap().local.no_check);
    assert!(parse(&arguments(&["near", "b", "--no-check"])).is_err());
}
