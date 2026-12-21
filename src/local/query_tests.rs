//! `delve query`'s library half (step 10.1b): finding the pages for a
//! question, the nothing check, the prompt within its budget, the cites
//! and their marks, the Sources and the Sides, and Ollama's chat reply.
//! A fake embedder and a canned loopback server; no real Ollama.

use super::fake::{reply, serve, Fake};
use super::*;
use crate::graph;
use crate::testdir::TestDir;
use delve_base::state;

fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(name);
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

fn page(title: &str, body: &str) -> String {
    format!("---\ntitle: {title}\n---\n{body}\n")
}

/// A claim page with this label line ("DOCUMENTED", "agent: DISPUTED").
fn claim(title: &str, label: &str, body: &str) -> String {
    format!("---\ntitle: {title}\nkind: claim\nlabel: {label}\n---\n{body}\n")
}

fn state_in(name: &str) -> TestDir {
    let dir = TestDir::new(name);
    state::set_home(Some(dir.to_path_buf()));
    crate::config::set_override(Some(crate::config::Config::default()));
    dir
}

fn found(page: &str, score: f32) -> Found {
    Found { page: page.into(), score, heading: None, text: format!("{page} text") }
}

fn ids(found: &[Found]) -> Vec<&str> {
    found.iter().map(|f| f.page.as_str()).collect()
}

/// Case 1: the question is closest to b, then c, then the long note's
/// second section; a list page, the root and an archived page are never
/// found; a long note is sent as its best section.
#[test]
fn the_pages_found_are_the_closest_best_first() {
    let _state = state_in("query-find-state");
    let long = "---\ntitle: The Long One\nlong: true\n---\n# The Long One\n\n## One\nkw-far words of section one.\n\n## Two\nkw-l words of section two.\n";
    let list = "---\ntitle: Reading list\nlong: true\nlist: true\n---\n- kw-b [B](b.md)\n";
    let dir = library(
        "query-find",
        &[("a", &page("A", "kw-a")), ("b", &page("Bee", "kw-b")), ("c", &page("Sea", "kw-c")), ("long", long), ("reading", list), ("z", &page("Zed", "kw-b gone soon"))],
    );
    let fake = Fake::new("bge-m3", &[("kw-a", [0.0, 1.0, 0.0]), ("kw-b", [0.95, 0.3122, 0.0]), ("kw-c", [0.9, 0.4359, 0.0]), ("kw-l", [0.85, 0.5268, 0.0]), ("kw-far", [0.0, 0.0, 1.0])]);
    let (index, _) = update(&dir, &graph::load(&dir), &fake, false, &mut |_, _| {}).unwrap();
    // z is archived: out of the pages folder, still in the saved index.
    std::fs::create_dir_all(dir.join("archives")).unwrap();
    std::fs::rename(dir.join("pages/z.md"), dir.join("archives/z.md")).unwrap();
    let g = graph::load(&dir);
    let all = find(&index, &g, &[1.0, 0.0, 0.0], 20);
    assert_eq!(ids(&all), ["b", "c", "long", "a"], "{all:?}");
    for never in ["reading", "library", "z"] {
        assert!(!ids(&all).contains(&never), "{never} found: {all:?}");
    }
    assert!(all[0].score > all[1].score && all[1].score > all[2].score);
    let note = &all[2];
    assert_eq!(note.heading.as_deref(), Some("Two"));
    assert!(note.text.contains("words of section two") && !note.text.contains("section one"), "{}", note.text);
    assert_eq!(ids(&find(&index, &g, &[1.0, 0.0, 0.0], 2)), ["b", "c"]);
}

/// A saved index older than the note (read only, or Ollama down): the
/// section sent is the one the index matched, found by its heading, not
/// by its old place; a note now short is sent whole.
#[test]
fn a_stale_index_sends_the_matched_section_by_heading() {
    let _state = state_in("query-stale-state");
    let long = "---\ntitle: The Long One\nlong: true\n---\n# The Long One\n\n## One\nkw-far words of section one.\n\n## Two\nkw-l words of section two.\n";
    let dir = library("query-stale", &[("long", long), ("b", &page("Bee", "kw-b"))]);
    let fake = Fake::new("bge-m3", &[("kw-b", [0.0, 1.0, 0.0]), ("kw-l", [1.0, 0.0, 0.0]), ("kw-far", [0.0, 0.0, 1.0])]);
    let (index, _) = update(&dir, &graph::load(&dir), &fake, false, &mut |_, _| {}).unwrap();
    // A new first section moves Two from second place to third.
    let moved = "---\ntitle: The Long One\nlong: true\n---\n# The Long One\n\n## Zero\nnew words first.\n\n## One\nkw-far words of section one.\n\n## Two\nkw-l words of section two.\n";
    std::fs::write(dir.join("pages/long.md"), moved).unwrap();
    let g = graph::load(&dir);
    let top = &find(&index, &g, &[1.0, 0.0, 0.0], 1)[0];
    assert_eq!((top.page.as_str(), top.heading.as_deref()), ("long", Some("Two")));
    assert!(top.text.contains("words of section two") && !top.text.contains("section one") && !top.text.contains("new words"), "{}", top.text);
    // Two's heading is gone: its old place is sent, as before.
    let renamed = "---\ntitle: The Long One\nlong: true\n---\n# The Long One\n\n## One\nkw-far words of section one.\n\n## Second\nkw-l other words now.\n";
    std::fs::write(dir.join("pages/long.md"), renamed).unwrap();
    let top = &find(&index, &graph::load(&dir), &[1.0, 0.0, 0.0], 1)[0];
    assert!(top.text.contains("other words now"), "{}", top.text);
    // The heading is the sent section's, not the stale index's.
    assert_eq!(top.heading.as_deref(), Some("Second"));
    // The note is short now: one piece, sent whole, no heading.
    std::fs::write(dir.join("pages/long.md"), page("The Long One", "kw-l all in one now.")).unwrap();
    let top = &find(&index, &graph::load(&dir), &[1.0, 0.0, 0.0], 1)[0];
    assert_eq!(top.heading, None);
    assert!(top.text.contains("all in one now"), "{}", top.text);
}

/// Case 3, the rule: under the threshold is nothing; at it is something.
#[test]
fn nothing_is_a_best_score_under_the_threshold() {
    assert!(nothing(&[]), "no page at all");
    assert!(nothing(&[found("a", NOTHING_THRESHOLD - 0.001), found("b", 0.1)]));
    assert!(!nothing(&[found("a", NOTHING_THRESHOLD)]), "at the threshold the chat is asked");
    assert!(!nothing(&[found("a", NOTHING_THRESHOLD + 0.2)]));
}

/// Case 4: every page sent is in the prompt with its id in square
/// brackets; a page longer than the budget is cut, not dropped, and the
/// prompt says so.
#[test]
fn the_prompt_holds_every_page_within_the_budget() {
    let huge = format!("{} the end", "word ".repeat(1_000));
    let dir = library("query-prompt", &[("b", &claim("Bee", "DOCUMENTED", "kw-b")), ("huge", &page("Huge", &huge))]);
    let g = graph::load(&dir);
    let sent = vec![Found { page: "b".into(), score: 0.9, heading: None, text: "Bee\n\nBernays wrote Propaganda.".into() }, Found { page: "huge".into(), score: 0.8, heading: None, text: format!("Huge\n\n{huge}") }];
    let p = prompt(&g, "What did Bernays write?", &sent, 1_000);
    assert!(p.system.contains("[page-id]") && p.system == RULES, "{}", p.system);
    assert!(p.user.contains("What did Bernays write?"), "{}", p.user);
    for f in &sent {
        assert!(p.user.contains(&format!("[{}]", f.page)), "{} missing: {}", f.page, p.user);
    }
    assert!(p.user.contains("Bernays wrote Propaganda."), "{}", p.user);
    assert!(p.user.contains("DOCUMENTED"), "the label word goes with the page: {}", p.user);
    assert!(p.user.contains("word word"), "the long page is cut, not dropped: {}", p.user);
    assert!(!p.user.contains("the end"), "its tail is cut");
    assert!(p.user.contains("cut"), "the cut is said: {}", p.user);
    assert!(p.user.len() < 1_000 + 800, "{} characters", p.user.len());
}

fn cite_library() -> (TestDir, graph::Graph) {
    let dir = library("query-cites", &[("b", &claim("Bee", "DOCUMENTED", "kw-b")), ("c", &claim("Sea", "agent: DISPUTED", "kw-c")), ("d", &page("Dee", "kw-d"))]);
    let g = graph::load(&dir);
    (dir, g)
}

/// Case 5: each cite is a page sent, a page not sent, or no page; a
/// sentence with none is the model's own words; two cites are both read; a
/// bracket with spaces or a link is no cite.
#[test]
fn every_cite_is_checked_against_the_pages_and_the_library() {
    let (_dir, g) = cite_library();
    let sent = vec!["b".to_string(), "c".to_string()];
    let answer = "Bernays wrote Propaganda [b]. He also ran campaigns [d]. Some say otherwise [nope]. This is my own view. Both agree [b][c]. Others too [b, c]. See [some words] and [a link](https://example.org) here.";
    let s = check(answer, &sent, &g);
    assert_eq!(s.len(), 7, "{s:?}");
    let marks = |i: usize| s[i].cites.iter().map(|c| (c.id.as_str(), c.mark)).collect::<Vec<_>>();
    assert_eq!(marks(0), [("b", Mark::Sent)]);
    assert_eq!(marks(1), [("d", Mark::NotSent)]);
    assert_eq!(Mark::NotSent.words(), "not among the pages found");
    assert_eq!(marks(2), [("nope", Mark::NoPage)]);
    assert_eq!(Mark::NoPage.words(), "no such page");
    assert!(s[3].own_words && s[3].cites.is_empty(), "{:?}", s[3]);
    assert!(!s[0].own_words);
    assert_eq!(marks(4), [("b", Mark::Sent), ("c", Mark::Sent)]);
    assert_eq!(marks(5), [("b", Mark::Sent), ("c", Mark::Sent)]);
    assert!(s[6].cites.is_empty() && s[6].own_words, "{:?}", s[6]);
    assert!(cites_in("see [some words] or [a link](https://x.org)").is_empty());
    let s = check("A mangled id [bee's-page].", &sent, &g);
    assert_eq!(s[0].cites.iter().map(|c| (c.id.as_str(), c.mark)).collect::<Vec<_>>(), [("bee's-page", Mark::NoPage)]);
}

/// A cite after the full stop goes with the sentence before it.
#[test]
fn a_cite_after_the_full_stop_is_its_sentences() {
    let (_dir, g) = cite_library();
    let s = check("He lived in New York. [b] Then he left.\n- A list item [c]\n2. A numbered item, e.g. this one, by E. Bernays [b].", &["b".into(), "c".into()], &g);
    let text: Vec<&str> = s.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(text, ["He lived in New York. [b]", "Then he left.", "- A list item [c]", "2. A numbered item, e.g. this one, by E. Bernays [b]."], "{s:?}");
    assert_eq!(s[0].cites[0].id, "b");
    assert!(s[1].own_words);
    // "no." ends a sentence unless a number follows ("No. 5"); a cite
    // straight after the stop, with no space, still goes with it.
    let s = check("The short answer is no. Bernays wrote Propaganda [b].\nBernays sold the war.[b] Then he left.\nSee No. 5 of the list [c].", &["b".into(), "c".into()], &g);
    let text: Vec<&str> = s.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(text, ["The short answer is no.", "Bernays wrote Propaganda [b].", "Bernays sold the war.[b]", "Then he left.", "See No. 5 of the list [c]."], "{s:?}");
    let own: Vec<bool> = s.iter().map(|s| s.own_words).collect();
    assert_eq!(own, [true, false, false, true, false]);
    assert_eq!(s[2].cites[0].id, "b");
}

/// Case 6: each cited page once, with its label as `delve show` says it;
/// an agent's label and the user's read differently; no page, no source.
#[test]
fn sources_list_each_cited_page_once_with_its_label() {
    let (_dir, g) = cite_library();
    let s = check("One [b]. Two [c]. Three [b]. Four [nope]. Five [d].", &["b".into(), "c".into()], &g);
    let list = sources(&s, &g);
    assert_eq!(list.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["b", "c", "d"]);
    assert_eq!((list[0].title.as_str(), list[0].label, list[0].label_by_agent), ("Bee", "DOCUMENTED", false));
    assert_eq!(list[0].words, "label: DOCUMENTED");
    assert_eq!((list[1].label, list[1].label_by_agent), ("DISPUTED", true));
    assert_eq!(list[1].words, "label: agent says DISPUTED");
    assert_eq!(list[2].words, "no label");
}

/// Case 7, the library half: a question's For and Against pages among
/// those found, with their labels, and how many more each side has.
#[test]
fn sides_come_from_the_map() {
    let q = "---\ntitle: Is it so?\nkind: question\nchildren:\n  - f | for\n  - f2 | for\n  - g | against\n  - x\n---\nThe question.\n";
    let dir = library("query-sides", &[("q", q), ("f", &claim("Eff", "DOCUMENTED", "for")), ("f2", &claim("Eff two", "DOCUMENTED", "for too")), ("g", &claim("Gee", "agent: FALSE", "against")), ("x", &page("Ex", "none"))]);
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    for found in [vec!["f".to_string(), "g".to_string()], vec!["q".to_string(), "f".to_string(), "g".to_string()]] {
        let blocks = sides(&g, &found);
        assert_eq!(blocks.len(), 1, "{found:?}: {blocks:?}");
        let b = &blocks[0];
        assert_eq!((b.question.as_str(), b.title.as_str()), ("q", "Is it so?"));
        assert_eq!(b.for_.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["f"]);
        assert_eq!(b.against.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["g"]);
        assert_eq!(b.against[0].words, "label: agent says FALSE");
        assert_eq!((b.more_for, b.more_against), (1, 0));
    }
    assert!(sides(&g, &["x".to_string()]).is_empty(), "a page with no stance bears on no side");
}

/// Case 9: `/api/chat`'s reply is its message's text; an error body is
/// its words; a reply with no message is refused in words.
#[test]
fn the_chat_reply_parses_to_its_text() {
    let ok = r#"{"model":"qwen","message":{"role":"assistant","content":"Bernays wrote it [b]."},"done":true}"#;
    assert_eq!(parse_chat_reply(ok).unwrap(), "Bernays wrote it [b].");
    let err = parse_chat_reply(r#"{"error":"model 'qwen' not found"}"#).unwrap_err();
    assert!(err.contains("model 'qwen' not found"), "{err}");
    let err = parse_chat_reply(r#"{"done":true}"#).unwrap_err();
    assert!(err.contains("no message"), "{err}");
    assert!(parse_chat_reply("not json").unwrap_err().contains("not JSON"));
}

/// Case 9, over HTTP: the chat posts to `/api/chat` and reads the reply;
/// an error status gives Ollama's words; `ready` names the chat model in
/// the pull sentence.
#[test]
fn the_chat_call_goes_to_api_chat() {
    let ok = r#"{"message":{"role":"assistant","content":"An answer [b]."},"done":true}"#;
    let (port, seen) = serve(vec![("/api/chat", reply(200, ok)), ("/api/version", reply(200, r#"{"version":"0.40.7"}"#)), ("/api/tags", reply(200, r#"{"models":[{"name":"bge-m3:latest"}]}"#))]);
    let chat = Ollama::new(&format!("http://127.0.0.1:{port}"), "qwen-x").unwrap();
    assert_eq!(Chat::answer(&chat, "rules", "question").unwrap(), "An answer [b].");
    assert!(seen.lock().unwrap().iter().any(|l| l.starts_with("POST /api/chat")), "{:?}", seen.lock().unwrap());
    assert_eq!(Chat::ready(&chat).unwrap_err(), "Ollama has no model qwen-x: run `ollama pull qwen-x`.");
    let (port, _) = serve(vec![("/api/chat", reply(404, r#"{"error":"model \"qwen-x\" not found, try pulling it first"}"#))]);
    let chat = Ollama::new(&format!("http://127.0.0.1:{port}"), "qwen-x").unwrap();
    let err = Chat::answer(&chat, "rules", "question").unwrap_err();
    assert!(err.contains("not found, try pulling it first") && err.contains("qwen-x"), "{err}");
}

/// Step 10.11a-1: `shaped` asks the same way as `answer`, with the schema
/// as Ollama's `format` and a reply of bounded length; `answer`'s body is
/// what it was.
#[test]
fn a_shaped_call_sends_the_schema() {
    use serde_json::json;
    let (port, seen) = serve(vec![("/api/chat", reply(200, r#"{"message":{"content":"{\"parts\":[]}"}}"#))]);
    let chat = Ollama::new(&format!("http://127.0.0.1:{port}"), "qwen-x").unwrap();
    assert_eq!(chat.shaped("rules", "claim", &json!({ "type": "object" })).unwrap(), "{\"parts\":[]}");
    assert!(seen.lock().unwrap()[0].starts_with("POST /api/chat"));
    let messages = json!([{ "role": "system", "content": "rules" }, { "role": "user", "content": "claim" }]);
    let plain = json!({ "model": "qwen-x", "messages": messages, "stream": false, "think": false, "options": { "num_ctx": NUM_CTX, "temperature": 0 } });
    assert_eq!(chat::chat_body("qwen-x", "rules", "claim", None), plain);
    let mut shaped = plain;
    shaped["format"] = json!({ "type": "object" });
    shaped["options"]["num_predict"] = json!(chat::SHAPED_TOKENS);
    assert_eq!(chat::chat_body("qwen-x", "rules", "claim", Some(&json!({ "type": "object" }))), shaped);
}

/// `![[x.pdf]]` (a file, 10.2a) is no cite, and the cite after it still is.
#[test]
fn an_embed_is_no_cite() {
    assert_eq!(cites_in("see ![[x.pdf]] and [b]"), ["b"]);
    assert!(cites_in("![[x.pdf]]").is_empty());
}
