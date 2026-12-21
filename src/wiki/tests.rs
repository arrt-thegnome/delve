use super::*;

fn names(text: &str) -> Vec<String> {
    mentions(text).into_iter().map(|m| m.name).collect()
}

#[test]
fn mentions_are_found() {
    assert_eq!(names("See [[Macy conferences]] and [[ Wiener ]], then [[x]]."), ["Macy conferences", "Wiener", "x"]);
    let text = "a [[Macy]] b";
    let m = &mentions(text)[0];
    assert_eq!(&text[m.range.clone()], "[[Macy]]");
}

#[test]
fn odd_brackets_are_text() {
    assert!(names("an [[unclosed one").is_empty());
    assert!(names("[[]] and [[   ]]").is_empty(), "empty");
    assert_eq!(names("[[a [[b]] c]]"), ["b"], "the inner one counts");
    assert_eq!(names("[[[x]]]"), ["x"]);
    assert!(names("[[split\nover lines]]").is_empty());
    assert!(names("[single] and [[a]b]]").is_empty());
}

#[test]
fn code_is_left_alone() {
    let text = "Before [[A]].\n\n```\n[[In a block]]\n```\n\nInline `[[not this]]` but [[B]], and ``x [[c]] `` too.\n~~~\n[[tilde]]\n~~~\n[[D]]\n";
    assert_eq!(names(text), ["A", "B", "D"]);
    assert_eq!(names("an `unclosed [[E]]"), ["E"], "an unclosed backtick is plain text");
}

/// `![[name]]` names a file (10.2a), never a page: `mentions` leaves it
/// out, in prose and in code alike.
#[test]
fn an_embed_is_not_a_mention() {
    assert_eq!(names("see ![[a.png]] and [[B]]"), ["B"]);
    assert!(names("![[a.png]]").is_empty());
    assert!(names("`![[a]]`").is_empty());
}

/// `embeds` finds the files: the `!` in its range, code and empty ones
/// skipped, a bad name kept for scan to flag.
#[test]
fn embeds_name_files() {
    let files = |text: &str| embeds(text).into_iter().map(|m| m.name).collect::<Vec<_>>();
    let text = "see ![[a.png]] and [[B]]";
    let found = embeds(text);
    assert_eq!(found.len(), 1);
    assert_eq!((&text[found[0].range.clone()], found[0].name.as_str()), ("![[a.png]]", "a.png"));
    assert_eq!(files("`![[a]]`, ![[]] and ![[ c.pdf ]]"), ["c.pdf"]);
    assert_eq!(files("```\n![[in-a-fence.png]]\n```\n![[a/b.png]]"), ["a/b.png"]);
    assert!(files("[[B]] and !not [[C]]").is_empty());
}

#[test]
fn names_match_titles_or_ids() {
    let dir = crate::testdir::TestDir::unmade("wiki");
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
    std::fs::write(dir.join("a-note.md"), "# A note\n").unwrap();
    std::fs::write(dir.join("thoughts/macy.md"), "---\ntitle: Macy Conferences\n---\n").unwrap();
    let graph = crate::graph::load(&dir);
    assert_eq!(resolve(&graph, "macy conferences").unwrap().id, "macy");
    assert_eq!(resolve(&graph, "macy").unwrap().id, "macy");
    assert_eq!(resolve(&graph, "A NOTE").unwrap().id, "a-note");
    assert!(resolve(&graph, "nobody").is_none());
    assert_eq!(targets(&graph, "[[Macy]] [[macy conferences]] [[a note]] [[nobody]]"), ["macy", "a-note"]);

    let text = "[[Macy Conferences]], [[macy conferences]], [[macy]] and `[[Macy Conferences]]`";
    let renamed = rename_in(&graph, text, "macy", "Macy Conferences", "Macy (1946)").unwrap();
    assert_eq!(renamed, "[[Macy (1946)]], [[Macy (1946)]], [[macy]] and `[[Macy Conferences]]`");
    assert!(rename_in(&graph, "[[A note]]", "macy", "Macy Conferences", "x").is_none());

    // A title that wouldn't read back is written as the id.
    assert_eq!(name_for(&graph, "macy", "Macy Conferences"), "Macy Conferences");
    assert_eq!(name_for(&graph, "macy", "Macy [1946]"), "macy");
    assert_eq!(name_for(&graph, "macy", "A note"), "macy", "another thought has that name");
    assert_eq!(rename_in(&graph, "[[Macy Conferences]]", "macy", "Macy Conferences", "Macy [1946]").unwrap(), "[[macy]]");
    let _ = std::fs::remove_dir_all(dir);
}

// ---- `[text](id.md)` page links (polish 3c) ----

use crate::marks::{link_mark, DIM_CLOSE, DIM_OPEN, LINK_CLOSE, LINK_OPEN};

/// A folder with "Faith and awareness" (`faith-and-awareness`) and
/// "Other" (`other`).
fn faith() -> (crate::testdir::TestDir, Graph) {
    let dir = crate::testdir::TestDir::unmade("wiki-page-links");
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
    std::fs::write(dir.join("faith-and-awareness.md"), "# Faith and awareness\n").unwrap();
    std::fs::write(dir.join("other.md"), "# Other\n").unwrap();
    let graph = crate::graph::load(&dir);
    (dir, graph)
}

/// Link `n`'s text between its marks.
fn linked(n: usize, words: &str) -> String {
    format!("{LINK_OPEN}{}{words}{LINK_CLOSE}", link_mark(n))
}

#[test]
fn a_file_name_link_reads_as_the_pages_title() {
    let (_dir, graph) = faith();
    let (text, ids) = marked(&graph, "See [faith-and-awareness.md](faith-and-awareness.md) now.");
    assert_eq!(text, format!("See {} now.", linked(0, "Faith and awareness")));
    assert_eq!(ids, ["faith-and-awareness"]);
}

#[test]
fn a_page_links_own_words_stay() {
    let (_dir, graph) = faith();
    let (text, ids) = marked(&graph, "Read [the essay](faith-and-awareness.md).");
    assert_eq!(text, format!("Read {}.", linked(0, "the essay")));
    assert_eq!(ids, ["faith-and-awareness"]);
}

#[test]
fn the_file_name_without_md_reads_as_the_title_too() {
    let (_dir, graph) = faith();
    let (text, ids) = marked(&graph, "[faith-and-awareness](faith-and-awareness.md)");
    assert_eq!(text, linked(0, "Faith and awareness"));
    assert_eq!(ids, ["faith-and-awareness"]);
}

#[test]
fn a_link_to_a_part_goes_to_its_page() {
    let (_dir, graph) = faith();
    let (text, ids) = marked(&graph, "[x](faith-and-awareness.md#part)");
    assert_eq!(text, linked(0, "x"));
    assert_eq!(ids, ["faith-and-awareness"]);
    let (text, ids) = marked(&graph, "[faith-and-awareness.md#part](faith-and-awareness.md#part)");
    assert_eq!(text, linked(0, "Faith and awareness"));
    assert_eq!(ids, ["faith-and-awareness"]);
}

#[test]
fn links_that_arent_page_links_stay_as_written() {
    let (_dir, graph) = faith();
    for text in [
        "[truth rules](README.md)",
        "[truth rules](readme.md)",
        "[truth rules](ReadMe.md)",
        "[x](../other.md)",
        "[x](sub/other.md)",
        "[x](https://example.com/a.md)",
        "[x](mailto:a@b.md)",
    ] {
        assert_eq!(marked(&graph, text), (text.to_string(), Vec::<String>::new()), "{text}");
        assert!(crate::graph::note_links(text).is_empty(), "the graph's jumps skip it too: {text}");
    }
}

#[test]
fn a_link_to_no_page_is_dim_as_written() {
    let (_dir, graph) = faith();
    let (text, ids) = marked(&graph, "See [nobody.md](nobody.md).");
    assert_eq!(text, format!("See {DIM_OPEN}nobody.md{DIM_CLOSE}."));
    assert!(ids.is_empty());
}

/// The README's links to FORMAT.md and AGENTS.md aren't
/// broken page links (no page id has capitals), so they draw as before 9.3c,
/// plain, not dim. A lower-case id that names nothing is still dim.
#[test]
fn a_link_to_a_capitalised_file_is_left_as_written() {
    let (_dir, graph) = faith();
    for text in ["See [FORMAT.md](FORMAT.md).", "Rules: [the agents' rules](AGENTS.md#safety)."] {
        assert_eq!(marked(&graph, text), (text.to_string(), Vec::<String>::new()), "{text}");
    }
    let (text, _) = marked(&graph, "[FORMAT.md](FORMAT.md) and [nobody.md](nobody.md)");
    assert_eq!(text, format!("[FORMAT.md](FORMAT.md) and {DIM_OPEN}nobody.md{DIM_CLOSE}"));
}

#[test]
fn a_page_link_in_code_is_plain_text() {
    let (_dir, graph) = faith();
    for text in [
        "Inline `[faith-and-awareness.md](faith-and-awareness.md)` here.",
        "```\n[faith-and-awareness.md](faith-and-awareness.md)\n```\n",
    ] {
        assert_eq!(marked(&graph, text), (text.to_string(), Vec::<String>::new()), "{text}");
    }
}

/// A title's emphasis is drawn (the library writes book titles in `*`);
/// a bracket in it can't end the link (added after the shots, polish 3c).
#[test]
fn a_titles_emphasis_stays_and_its_brackets_are_escaped() {
    let dir = crate::testdir::TestDir::unmade("wiki-page-link-title");
    std::fs::create_dir_all(dir.join("thoughts")).unwrap();
    std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
    std::fs::write(dir.join("thoughts/allegro.md"), "---\ntitle: Allegro's *The Mushroom* [1970]\n---\n").unwrap();
    let graph = crate::graph::load(&dir);
    let (text, ids) = marked(&graph, "[allegro.md](allegro.md)");
    assert_eq!(text, linked(0, "Allegro's *The Mushroom* \\[1970\\]"));
    assert_eq!(ids, ["allegro"]);
}

#[test]
fn both_kinds_of_link_are_numbered_in_reading_order() {
    let (_dir, graph) = faith();
    let (text, ids) = marked(&graph, "[[Other]], then [faith-and-awareness.md](faith-and-awareness.md), then [[Faith and awareness]].");
    assert_eq!(text, format!("{}, then {}, then {}.", linked(0, "Other"), linked(1, "Faith and awareness"), linked(2, "Faith and awareness")));
    assert_eq!(ids, ["other", "faith-and-awareness", "faith-and-awareness"]);
}
