//! Search by meaning (step 10.1a): pieces, the index, `near`, meaning
//! dupes and Ollama's HTTP reply, all against a fake embedder or a canned
//! loopback server; no test calls the real Ollama.

use super::fake::{chunked, reply, serve, Fake};
use super::*;
use crate::graph;
use crate::testdir::TestDir;
use delve_base::state;

/// A library with these pages (`pages/<id>.md`) and a README.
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

/// This thread's state folder, a fresh one, and no user config.
fn state_in(name: &str) -> TestDir {
    let dir = TestDir::new(name);
    state::set_home(Some(dir.to_path_buf()));
    crate::config::set_override(Some(crate::config::Config::default()));
    dir
}

fn quiet() -> impl FnMut(usize, usize) {
    |_, _| {}
}

fn up(dir: &std::path::Path, fake: &Fake, rebuild: bool) -> (Index, Update) {
    update(dir, &graph::load(dir), fake, rebuild, &mut quiet()).unwrap()
}

/// Case 1: a short page is one piece, its title then its text, with no
/// source or link lines.
#[test]
fn a_short_page_is_one_piece_without_sources_or_links() {
    let text = "---\ntitle: Alpha\nsources:\n  - A frontmatter source\nparents:\n  - beta\njumps:\n  - gamma\n---\nAlpha is about [[Beta]] and [a site](https://example.org/x).\n\n## Sources\n- A body source\n";
    let dir = library("local-short", &[("alpha", text), ("beta", &page("Beta", "B."))]);
    let all = pieces(&graph::load(&dir));
    let alpha: Vec<&Piece> = all.iter().filter(|p| p.page == "alpha").collect();
    assert_eq!(alpha.len(), 1);
    let t = &alpha[0].text;
    assert!(t.starts_with("Alpha\n"), "{t}");
    assert!(t.contains("Alpha is about Beta and a site"), "{t}");
    for gone in ["frontmatter source", "A body source", "example.org", "gamma", "Sources"] {
        assert!(!t.contains(gone), "{gone} in {t}");
    }
    assert_eq!(alpha[0].heading, "");
    assert_eq!(alpha[0].hash, text_hash(t));
}

/// Case 2: a long note with three sections is three pieces, each titled
/// and headed; with no heading it's one.
#[test]
fn a_long_note_is_a_piece_per_section() {
    let long = "---\ntitle: The Long One\nlong: true\n---\n# The Long One\n\nIntro words.\n\n## First\nOne.\n\n## Second\nTwo.\n\n## Third\nThree.\n";
    let flat = "---\ntitle: Flat\nlong: true\n---\n# Flat\n\nNo headings here.\n";
    let dir = library("local-long", &[("long", long), ("flat", flat)]);
    let all = pieces(&graph::load(&dir));
    let long: Vec<&Piece> = all.iter().filter(|p| p.page == "long").collect();
    assert_eq!(long.iter().map(|p| p.heading.as_str()).collect::<Vec<_>>(), ["First", "Second", "Third"]);
    assert_eq!(long.iter().map(|p| p.n).collect::<Vec<_>>(), [0, 1, 2]);
    for (p, words) in long.iter().zip(["One.", "Two.", "Three."]) {
        assert!(p.text.starts_with("The Long One\n"), "{}", p.text);
        assert!(p.text.contains(&format!("## {}", p.heading)) && p.text.contains(words), "{}", p.text);
    }
    let flat: Vec<&Piece> = all.iter().filter(|p| p.page == "flat").collect();
    assert_eq!(flat.len(), 1);
    assert!(flat[0].text.contains("No headings here."));
}

/// Case 3: a list page has no piece.
#[test]
fn a_list_page_has_no_piece() {
    let list = "---\ntitle: To read\nlong: true\nlist: true\n---\n# To read\n\n## Books\n- [Beta](beta.md)\n";
    let dir = library("local-list", &[("to-read", list), ("beta", &page("Beta", "B."))]);
    let all = pieces(&graph::load(&dir));
    assert!(all.iter().all(|p| p.page != "to-read"));
    assert!(all.iter().any(|p| p.page == "beta"));
}

/// Case 4: only changed and new pages re-embed; gone pages' pieces go.
#[test]
fn an_update_embeds_only_what_changed() {
    let _state = state_in("local-update-state");
    let dir = library("local-update", &[("a", &page("A", "Alpha.")), ("b", &page("B", "Bravo.")), ("c", &page("C", "Charlie."))]);
    let fake = Fake::new("m", &[]);
    let (index, done) = up(&dir, &fake, false);
    assert_eq!((done.pages, done.pieces, done.new, done.changed, done.gone), (3, 3, 3, 0, 0));
    assert_eq!(fake.sent.borrow().len(), 3);
    assert_eq!(index.entries.len(), 3);

    let fake = Fake::new("m", &[]);
    let (_, done) = up(&dir, &fake, false);
    assert_eq!((done.new, done.changed, done.gone, done.embedded), (0, 0, 0, 0));
    assert!(fake.sent.borrow().is_empty(), "an unchanged library re-embeds nothing");

    std::fs::write(dir.join("pages/b.md"), page("B", "Bravo, changed.")).unwrap();
    std::fs::remove_file(dir.join("pages/c.md")).unwrap();
    std::fs::write(dir.join("pages/d.md"), page("D", "Delta.")).unwrap();
    let fake = Fake::new("m", &[]);
    let (index, done) = up(&dir, &fake, false);
    assert_eq!((done.new, done.changed, done.gone, done.embedded), (1, 1, 1, 2));
    let sent = fake.sent.borrow();
    assert!(sent.iter().any(|t| t.contains("Bravo, changed.")) && sent.iter().any(|t| t.contains("Delta.")), "{sent:?}");
    let ids: Vec<&str> = index.entries.iter().map(|e| e.page.as_str()).collect();
    assert_eq!(ids, ["a", "b", "d"]);
    match load(&dir, "m") {
        Loaded::Found(saved) => assert_eq!(saved, index),
        other => panic!("{other:?}"),
    }
}

/// The file's bytes with its build time taken out.
fn without_time(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes).to_string();
    let start = text.find("\"built_at\":").expect("a build time");
    let end = start + text[start..].find([',', '}']).unwrap();
    let mut out = bytes[..start].to_vec();
    out.extend_from_slice(&bytes[end..]);
    out
}

/// Case 5: a full rebuild and an update from an older index give the same
/// file, build time apart.
#[test]
fn a_rebuild_and_an_update_give_the_same_file() {
    let _state = state_in("local-same-state");
    let dir = library("local-same", &[("a", &page("A", "Alpha.")), ("b", &page("B", "Bravo."))]);
    up(&dir, &Fake::new("m", &[]), false);
    std::fs::write(dir.join("pages/b.md"), page("B", "Bravo again.")).unwrap();
    std::fs::remove_file(dir.join("pages/a.md")).unwrap();
    std::fs::write(dir.join("pages/c.md"), page("C", "Charlie.")).unwrap();
    up(&dir, &Fake::new("m", &[]), false);
    let updated = std::fs::read(index_path(&dir, "m")).unwrap();
    let fake = Fake::new("m", &[]);
    up(&dir, &fake, true);
    assert_eq!(fake.sent.borrow().len(), 2, "a rebuild embeds every piece");
    let rebuilt = std::fs::read(index_path(&dir, "m")).unwrap();
    assert_eq!(without_time(&updated), without_time(&rebuilt));
}

/// Case 6: another version, another model or a cut vector block is
/// ignored and rebuilt, saying so; a valid file loads back the same.
#[test]
fn a_broken_index_is_ignored_and_rebuilt() {
    let _state = state_in("local-broken-state");
    let dir = library("local-broken", &[("a", &page("A", "Alpha.")), ("b", &page("B", "Bravo."))]);
    let (index, _) = up(&dir, &Fake::new("m", &[]), false);
    let path = index_path(&dir, "m");
    let good = std::fs::read(&path).unwrap();
    assert_eq!(Index::from_bytes(&good, "m", &index.library).unwrap(), index);

    let text = String::from_utf8_lossy(&good).to_string();
    let header_end = text.find('\n').unwrap() + 1;
    let other_version = String::from_utf8_lossy(&good[..header_end]).replace(&format!("\"version\":{VERSION}"), "\"version\":99");
    let other_model = String::from_utf8_lossy(&good[..header_end]).replace("\"model\":\"m\"", "\"model\":\"n\"");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("version", [other_version.as_bytes(), &good[header_end..]].concat()),
        ("model", [other_model.as_bytes(), &good[header_end..]].concat()),
        ("cut", good[..good.len() - 4].to_vec()),
    ];
    for (what, bytes) in cases {
        std::fs::write(&path, &bytes).unwrap();
        assert!(matches!(load(&dir, "m"), Loaded::Ignored(_)), "{what}");
        let fake = Fake::new("m", &[]);
        let (again, done) = up(&dir, &fake, false);
        assert!(done.ignored.as_deref().is_some_and(|w| w.contains("ignored")), "{what}: {done:?}");
        assert_eq!(fake.sent.borrow().len(), 2, "{what}: rebuilt");
        assert_eq!(again.entries, index.entries, "{what}");
        assert!(matches!(load(&dir, "m"), Loaded::Found(_)), "{what}: saved again");
    }
}

/// A header whose `dims` overflows `pieces * dims * 4` is the wrong size,
/// never a panic. 3 + 2^61 wraps to the real block's size (2 pieces of 3),
/// so a plain multiply would let it load and `vector()` panic later.
#[test]
fn an_index_whose_size_overflows_is_refused_not_a_panic() {
    let _state = state_in("local-overflow-state");
    let dir = library("local-overflow", &[("a", &page("A", "Alpha.")), ("b", &page("B", "Bravo."))]);
    let (index, _) = up(&dir, &Fake::new("m", &[]), false);
    let good = std::fs::read(index_path(&dir, "m")).unwrap();
    let end = good.iter().position(|b| *b == b'\n').unwrap();
    let mut header: serde_json::Value = serde_json::from_slice(&good[..end]).unwrap();
    for dims in [3u64 + (1 << 61), u64::MAX] {
        header["dims"] = serde_json::json!(dims);
        let bytes = [serde_json::to_vec(&header).unwrap(), good[end..].to_vec()].concat();
        let got = std::panic::catch_unwind(|| Index::from_bytes(&bytes, "m", &index.library));
        let err = got.unwrap_or_else(|_| panic!("dims {dims} panicked")).unwrap_err();
        assert_eq!(err, "cut short or the wrong size", "dims {dims}");
    }
}

/// Case 7: one library's index never answers for another.
#[test]
fn each_library_has_its_own_index() {
    let _state = state_in("local-two-state");
    let a = library("local-two-a", &[("a", &page("A", "Alpha."))]);
    let b = library("local-two-b", &[("a", &page("A", "Alpha."))]);
    up(&a, &Fake::new("m", &[]), false);
    assert_ne!(library_key(&a), library_key(&b));
    assert_ne!(index_path(&a, "m"), index_path(&b, "m"));
    assert!(index_path(&a, "m").starts_with(state::home().join("delve/index")));
    assert!(matches!(load(&b, "m"), Loaded::Missing));
    assert_eq!(last_model(&a).as_deref(), Some("m"));
    assert_eq!(last_model(&b), None);
}

/// Case 8: `near` ranks by cosine, never lists the page itself, a list
/// page or a page marked to merge into it, and scores a long note by its
/// best section.
#[test]
fn near_ranks_by_cosine_and_names_a_long_notes_section() {
    let _state = state_in("local-near-state");
    let long = "---\ntitle: Long\nlong: true\n---\n# Long\n\n## Far\nkw-far\n\n## Mid\nkw-mid\n";
    let list = "---\ntitle: To read\nlong: true\nlist: true\n---\n# To read\n\nkw-a [B](b.md)\n";
    let merged = "---\ntitle: M\nmerge: agent: a\nfrom: agent\n---\nkw-a again\n";
    let dir = library("local-near", &[("a", &page("A", "kw-a")), ("b", &page("B", "kw-b")), ("c", &page("C", "kw-c")), ("long", long), ("to-read", list), ("m", merged)]);
    let table = [("kw-a", [1.0, 0.0, 0.0]), ("kw-b", [0.9, 0.1, 0.0]), ("kw-c", [0.5, 0.5, 0.0]), ("kw-far", [0.0, 0.0, 1.0]), ("kw-mid", [0.6, 0.8, 0.0])];
    let (index, _) = up(&dir, &Fake::new("m", &table), false);
    let list = near(&index, &graph::load(&dir), "a", 10);
    let ids: Vec<&str> = list.iter().map(|n| n.page.as_str()).collect();
    assert_eq!(ids, ["b", "c", "long"]);
    assert!((list[0].score - 0.9939).abs() < 0.001, "{list:?}");
    assert_eq!(list[2].heading.as_deref(), Some("Mid"));
    assert!((list[2].score - 0.6).abs() < 0.001);
    assert_eq!(list[0].heading, None);
    assert_eq!(near(&index, &graph::load(&dir), "a", 1).len(), 1);
}

/// Case 14: Ollama's reply, plain and chunked, parses; its error body
/// becomes its words; a wrong count or mixed lengths are refused.
#[test]
fn the_embed_reply_parses_and_bad_ones_are_refused() {
    let body = r#"{"model":"m","embeddings":[[0.1,0.2,0.3],[0.4,0.5,0.6]]}"#;
    let want = vec![vec![0.1f32, 0.2, 0.3], vec![0.4, 0.5, 0.6]];
    for bytes in [reply(200, body), chunked(200, body)] {
        let (port, seen) = serve(vec![("/api/embed", bytes)]);
        let ollama = Ollama::new(&format!("http://127.0.0.1:{port}"), "m").unwrap();
        assert_eq!(ollama.embed(&["x", "y"]).unwrap(), want);
        assert_eq!(seen.lock().unwrap().as_slice(), ["POST /api/embed HTTP/1.1"]);
    }
    let (port, _) = serve(vec![("/api/embed", reply(500, r#"{"error":"the model ran out of memory"}"#))]);
    let err = Ollama::new(&format!("http://127.0.0.1:{port}"), "m").unwrap().embed(&["x"]).unwrap_err();
    assert!(err.contains("the model ran out of memory"), "{err}");
    assert!(parse_embed_reply(body, 3).unwrap_err().contains("2"), "a wrong count");
    let mixed = parse_embed_reply(r#"{"embeddings":[[0.1,0.2],[0.3]]}"#, 2).unwrap_err();
    assert!(mixed.contains("length"), "{mixed}");
    assert!(parse_embed_reply(r#"{"error":"no such model"}"#, 1).unwrap_err().contains("no such model"));
    assert_eq!(parse_embed_reply(body, 2).unwrap(), want);
}

/// Case 15: two short pages over the threshold pair, the user's kept and
/// the agent's dropped; long, list, root and topic pages never pair; a
/// pair `delve dupes` also finds says so; under the threshold, nothing.
#[test]
fn meaning_dupes_pair_short_pages_with_the_keep_rule() {
    let _state = state_in("local-dupes-state");
    let agent = "---\ntitle: Agent's take\nfrom: agent\n---\nkw-d agent words\n";
    let long = "---\ntitle: Long\nlong: true\n---\n# Long\n\n## S\nkw-d long\n";
    let list = "---\ntitle: To read\nlong: true\nlist: true\n---\n# To read\n\nkw-d\n";
    let topic = "---\ntitle: Topic\nparents:\n  - library\n---\nkw-d topic\n";
    let same = "---\ntitle: The very same title here\n---\nkw-s one\n";
    let same2 = "---\ntitle: The very same title here\nfrom: agent\n---\nkw-s two\n";
    let dir = library(
        "local-dupes",
        &[("user", &page("User's own", "kw-d user words")), ("agent", agent), ("long", long), ("to-read", list), ("topic", topic), ("same", same), ("same2", same2), ("far", &page("Far", "kw-far"))],
    );
    let table = [("kw-d", [1.0, 0.0, 0.0]), ("kw-s", [0.0, 1.0, 0.0]), ("kw-far", [0.0, 0.0, 1.0])];
    let (index, _) = up(&dir, &Fake::new("m", &table), false);
    let g = graph::load(&dir);
    let pairs = meaning_dupes(&index, &g, DUPES_THRESHOLD);
    let named: Vec<(&str, &str)> = pairs.iter().map(|d| (d.keep.id.as_str(), d.drop.id.as_str())).collect();
    assert_eq!(named.len(), 2, "{named:?}");
    assert!(named.contains(&("user", "agent")), "{named:?}");
    assert!(named.contains(&("same", "same2")), "{named:?}");
    let same = pairs.iter().find(|d| d.keep.id == "same").unwrap();
    assert!(same.why.iter().any(|w| w == "also in delve dupes"), "{:?}", same.why);
    let user = pairs.iter().find(|d| d.keep.id == "user").unwrap();
    assert!(!user.why.iter().any(|w| w == "also in delve dupes"), "{:?}", user.why);
    assert!(meaning_dupes(&index, &g, 1.01).is_empty(), "under the threshold, no pair");
}

/// A saved index read as it is (read only, Ollama down) can hold several
/// pieces of a page that was long and is short now: it never pairs with
/// itself, and each other pair is listed once.
#[test]
fn a_stale_index_never_pairs_a_page_with_itself() {
    let _state = state_in("local-dupes-self-state");
    let long = "---\ntitle: Was long\nlong: true\n---\n# Was long\n\n## One\nkw-d one\n\n## Two\nkw-d two\n";
    let dir = library("local-dupes-self", &[("was-long", long), ("other", &page("Other", "kw-d other"))]);
    let table = [("kw-d", [1.0, 0.0, 0.0])];
    let (index, _) = up(&dir, &Fake::new("m", &table), false);
    assert_eq!(index.entries.iter().filter(|e| e.page == "was-long").count(), 2);
    std::fs::write(dir.join("pages/was-long.md"), page("Was long", "kw-d now short")).unwrap();
    let pairs = meaning_dupes(&index, &graph::load(&dir), DUPES_THRESHOLD);
    let named: Vec<(&str, &str)> = pairs.iter().map(|d| (d.keep.id.as_str(), d.drop.id.as_str())).collect();
    assert!(named.iter().all(|(a, b)| a != b), "no self pair: {named:?}");
    assert_eq!(named.len(), 1, "the two pages once: {named:?}");
}

/// `![[x.pdf]]` names a file (10.2a): its piece keeps the name, not the
/// `!` or the brackets.
#[test]
fn an_embed_keeps_only_its_name() {
    let dir = library("local-embed", &[("alpha", "---\ntitle: Alpha\n---\nThe scan ![[x.pdf]] here.\n")]);
    let all = pieces(&graph::load(&dir));
    let t = &all.iter().find(|p| p.page == "alpha").unwrap().text;
    assert!(t.contains("The scan x.pdf here."), "{t}");
}
