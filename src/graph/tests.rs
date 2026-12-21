use std::fs;
use std::path::Path;

use super::note_text::note_parts;
use super::*;

#[test]
fn every_kind_is_in_what_all() {
    // Exhaustive on purpose: a new kind stops this compiling until it's
    // handled here, and then it must be in `What::ALL`.
    for what in [What::Thing, What::Claim, What::Question, What::Hunch, What::Position, What::Work, What::Group, What::Person] {
        match what {
            What::Thing | What::Claim | What::Question | What::Hunch | What::Position | What::Work | What::Group | What::Person => assert!(What::ALL.contains(&what)),
        }
    }
}

fn folder(files: &[(&str, &str)]) -> crate::testdir::TestDir {
    let dir = crate::testdir::TestDir::new("graph");
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn n(id: &str, label: Label, sources: usize) -> Neighbour {
    Neighbour { id: id.into(), label, sources, ..Neighbour::new(id) }
}

#[test]
fn frontmatter_and_links_parse() {
    let (front, body) = split_frontmatter("---\ntitle: \"Macy conferences\"\nparents:\n  - macy-foundation\n  - cybernetics | DOCUMENTED | 1, 2\njumps: [a, b]\n---\nBody.\n").unwrap();
    let fields = parse_front(front).unwrap();
    assert_eq!(fields["title"], vec!["Macy conferences"]);
    assert_eq!(fields["parents"].len(), 2);
    assert_eq!(fields["jumps"], vec!["a", "b"]);
    assert_eq!(body, "Body.\n");
    let words = parse_link("cybernetics | DOCUMENTED | 2, 1, 2").unwrap();
    assert_eq!((words.id.as_str(), words.label, words.numbers.clone()), ("cybernetics", Label::Documented, vec![1, 2]));
    assert_eq!(words.numbers_text, "2, 1, 2");
    assert_eq!(parse_link("x.md").unwrap(), LinkWords { id: "x".into(), ..LinkWords::default() });
    assert!(parse_link("x | PROBABLY").is_err());
    assert!(parse_link("x | UNSUPPORTED").is_err(), "only the three labels");
    assert!(parse_link("x | DOCUMENTED | one").is_err());
    assert!(parse_front("- orphan").is_err());
    // Today's empty label slot still reads.
    assert_eq!(parse_link("x |  | 1, 2").unwrap().numbers, vec![1, 2]);
}

#[test]
fn link_words_in_any_order() {
    let w = parse_link("claim | 2 | agent: DISPUTED | against | influence").unwrap();
    assert_eq!((w.label, w.by_agent, w.stance, w.influence, w.numbers.clone()), (Label::Disputed, true, Stance::Against, true, vec![2]));
    assert_eq!(w.line(), "claim | against | influence | agent: DISPUTED | 2");
    let w = parse_link("x | for | DOCUMENTED").unwrap();
    assert_eq!((w.stance, w.by_agent, w.label), (Stance::For, false, Label::Documented));
    assert!(parse_link("x | Agent:documented").unwrap().by_agent);
    assert_eq!(parse_link("x | influence").unwrap().line(), "x | influence");
    assert!(parse_link("x | for | against").is_err(), "two stances");
    assert!(parse_link("x | DOCUMENTED | FALSE").is_err(), "two labels");
    assert!(parse_link("x | 1 | 2").is_err(), "numbers twice");
    assert!(parse_link("x | agent: MAYBE").is_err());
    assert_eq!(parse_label("agent: none"), Some((Label::None, false)));
}

#[test]
fn agent_labels_name_their_model() {
    let model = |m: &str| Some(m.to_string());
    assert_eq!(parse_label_by("agent claude/claude-opus-5-5: DOCUMENTED"), Some((Label::Documented, true, model("claude/claude-opus-5-5"))));
    assert_eq!(parse_label_by("Agent   codex/gpt-5.5:disputed"), Some((Label::Disputed, true, model("codex/gpt-5.5"))));
    assert_eq!(parse_label_by("agent: FALSE"), Some((Label::False, true, None)), "the old form still reads");
    assert_eq!(parse_label_by("agent codex/gpt-5.5: none"), Some((Label::None, false, None)));
    assert_eq!(parse_label_by("DOCUMENTED"), Some((Label::Documented, false, None)));
    for bad in ["agent : DOCUMENTED", "agent two words: DOCUMENTED", "agentx: DOCUMENTED", "agent codex/gpt-5.5 DOCUMENTED", "agent codex/gpt-5.5: MAYBE"] {
        assert_eq!(parse_label_by(bad), None, "{bad}");
    }
    assert_eq!(agent_label_word(Label::False, Some("grok/grok-4")), "agent grok/grok-4: FALSE");
    assert_eq!(agent_label_word(Label::False, None), "agent: FALSE");

    // Link lines: the model round-trips, and old lines come back byte for byte.
    let w = parse_link("x | for | agent gemini/gemini-3-pro: DOCUMENTED | 1, 3").unwrap();
    assert_eq!((w.by_agent, w.model.as_deref()), (true, Some("gemini/gemini-3-pro")));
    assert_eq!(w.line(), "x | for | agent gemini/gemini-3-pro: DOCUMENTED | 1, 3");
    for old in ["b | for | agent: DOCUMENTED | 1", "long | agent: FALSE", "c | DOCUMENTED", "some-counter-claim | against | agent: DISPUTED | 2"] {
        let w = parse_link(old).unwrap();
        assert_eq!((w.line().as_str(), w.model.clone()), (old, None));
    }
    // Confirming (by_agent off) drops the model with the mark.
    let mut w = parse_link("x | agent codex/gpt-5.5: FALSE").unwrap();
    w.by_agent = false;
    assert_eq!(w.line(), "x | FALSE");
}

#[test]
fn note_titles_and_parts() {
    assert_eq!(note_title("# Institutions: Rockefeller, Trilateral\n", "x"), "Institutions");
    assert_eq!(note_title("# How Christians should use AI\n", "x"), "How Christians should use AI");
    let (body, sources) = note_parts("# T\n\nIntro [a](a.md).\n\n## Sources\n- One\n- Two\n");
    assert_eq!(body, "Intro [a](a.md).\n");
    assert_eq!(sources, vec!["One", "Two"]);
    assert_eq!(note_links("[a](a.md) [w](https://x.org/b.md) [c](c.md#part) [r](../r.md)").into_iter().collect::<Vec<_>>(), vec!["a", "c"]);
}

/// The graph's jumps and the drawn links follow one rule (polish 3c):
/// every case the drawn links have, on one sample.
#[test]
fn note_links_follow_the_page_link_rule() {
    let sample = "[faith-and-awareness.md](faith-and-awareness.md), [the essay](essay.md), [part](parted.md#part), \
        [faith-and-awareness.md#part](whole.md#part), [nobody.md](nobody.md), [[Not a markdown link]], \
        [truth rules](README.md), [r](readme.md), [x](../up.md), [x](sub/down.md), [x](https://example.com/web.md), \
        [x](mailto:a@b.md), `[a.md](inline.md)`\n\n```\n[b.md](fenced.md)\n```\n";
    let found: Vec<String> = note_links(sample).into_iter().collect();
    assert_eq!(found, ["essay", "faith-and-awareness", "nobody", "parted", "whole"]);
}

#[test]
fn a_folder_becomes_a_plex() {
    let dir = folder(&[
        ("README.md", "# Research\n\n## Index\n\n### Power\n- [inst.md](inst.md): x\n- [grove.md](grove.md): y\n\n### Faith\n- [faith.md](faith.md)\n"),
        ("inst.md", "# Institutions: big\n\nSee [grove](grove.md).\n"),
        ("grove.md", "# Grove\n"),
        ("faith.md", "# Faith\n"),
        ("thoughts/macy.md", "---\ntitle: Macy conferences\nlabel: DOCUMENTED\nstatus: proposed\nsources:\n  - A source\nparents:\n  - inst | DOCUMENTED | 1\njumps:\n  - grove | DISPUTED | 1\n  - nowhere\n---\nText.\n"),
        ("thoughts/broken.md", "no frontmatter"),
    ]);
    let graph = load(&dir);
    assert!(graph.problems.iter().any(|p| p.contains("broken")), "{:?}", graph.problems);
    assert!(graph.problems.iter().any(|p| p.contains("nowhere")), "{:?}", graph.problems);
    assert_eq!(graph.get(ROOT).unwrap().title, "Research");

    let root = graph.neighbours(ROOT);
    assert_eq!(root.children.iter().map(|n| graph.get(&n.id).unwrap().title.as_str()).collect::<Vec<_>>(), vec!["Faith", "Power"]);

    let inst = graph.neighbours("inst");
    assert_eq!(inst.parents.len(), 1);
    assert_eq!(inst.siblings.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), Vec::<&str>::new(), "grove is a jump, not a sibling");
    assert_eq!(inst.jumps.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), vec!["grove"]);
    assert_eq!(inst.children.iter().map(|n| (n.id.as_str(), n.label, n.sources)).collect::<Vec<_>>(), vec![("macy", Label::Documented, 1)]);

    let macy = graph.neighbours("macy");
    assert_eq!(macy.jumps, vec![Neighbour { cites: vec![1], cites_here: true, ..n("grove", Label::Disputed, 1) }], "its tick is macy's own source 1");
    assert!(graph.get("macy").unwrap().proposed);
    assert_eq!(graph.find("macy", 5).len(), 1);
    assert_eq!(graph.find("CONF mac", 5).len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn mistakes_are_reported_not_hidden() {
    let dir = folder(&[
        ("README.md", "# Research\n"),
        ("note.md", "# Ünïcode: ümlauts everywhere — and dashes\n"),
        ("thoughts/note.md", "---\ntitle: Clash\n---\n"),
        ("thoughts/a.md", "---\ntitle: A\nsources:\n  - One\njumps:\n  - b | DOCUMENTED | 1, 9\n  - a\n---\n"),
        ("thoughts/b.md", "---\ntitle: B\nlabel: UNSUPPORTED\njumps:\n  - a | FALSE | 3\n---\n"),
    ]);
    let graph = load(&dir);
    let said = |text: &str| graph.problems.iter().any(|p| p.contains(text));
    assert!(said("same name as a note"), "{:?}", graph.problems);
    assert_eq!(graph.get("note").unwrap().kind, Kind::Note, "the note wins");
    assert_eq!(graph.get("note").unwrap().title, "Ünïcode");
    assert!(said("source 9 isn't"), "{:?}", graph.problems);
    assert!(said("source 3 isn't"), "{:?}", graph.problems);
    assert!(said("label 'UNSUPPORTED'"), "{:?}", graph.problems);
    assert!(said("different labels"), "{:?}", graph.problems);
    // The two sides disagree, so the link shows as disputed, with the valid tick only.
    let a = graph.neighbours("a");
    assert_eq!(a.jumps, vec![Neighbour { cites: vec![1], cites_here: true, ..n("b", Label::Disputed, 1) }], "and a's link to itself is left out");
    // From b, the tick is a's source 1, not one of b's.
    let b = graph.neighbours("b");
    assert_eq!((b.jumps[0].cites.clone(), b.jumps[0].cites_here), (vec![1], false));
    let _ = fs::remove_dir_all(dir);

    let dir = folder(&[
        ("README.md", "# Research\n"),
        ("thoughts/q.md", "---\ntitle: Same god?\nquestion: open\n---\n"),
        ("thoughts/qa.md", "---\ntitle: Answered one\nquestion: Answered\nlabel: DOCUMENTED\n---\n"),
        ("thoughts/qbad.md", "---\ntitle: Bad\nquestion: maybe\n---\n"),
        ("thoughts/plain.md", "---\ntitle: Plain\nlabel: DISPUTED\n---\n"),
    ]);
    let graph = load(&dir);
    let said = |text: &str| graph.problems.iter().any(|p| p.contains(text));
    assert_eq!(graph.get("q").unwrap().question, Some(Question::Open));
    assert_eq!(graph.get("q").unwrap().what, What::Question);
    assert_eq!(graph.get("q").unwrap().label, Label::None);
    assert_eq!(graph.get("qa").unwrap().question, Some(Question::Answered));
    assert_eq!(graph.get("qa").unwrap().label, Label::None, "a question's label isn't shown");
    assert!(said("qa.md is a question, so it takes no label"), "{:?}", graph.problems);
    assert_eq!(graph.get("qbad").unwrap().question, None);
    assert!(said("question 'maybe'"), "{:?}", graph.problems);
    assert_eq!(graph.get("plain").unwrap().question, None);
    assert_eq!(graph.get("plain").unwrap().label, Label::Disputed);
    let _ = fs::remove_dir_all(dir);

    let missing = load(Path::new("/nowhere/at/all"));
    assert!(missing.get(ROOT).is_some(), "the root exists even with no folder");
    assert!(missing.problems.iter().any(|p| p.contains("not a folder")));
}

/// A small library in the new layout.
fn library() -> crate::testdir::TestDir {
    folder(&[
        ("README.md", "# Library\n\nThe root.\n\n## Index\n\n### Not a topic any more\n- [x](long-note.md)\n"),
        ("pages/README.md", "# Not a page\n"),
        ("pages/topic-faith.md", "---\ntitle: Faith\nsubjects: [Religion]\nparents:\n  - library\nchildren:\n  - long-note\n  - stoicism\n---\n"),
        (
            "pages/long-note.md",
            "---\ntitle: The long one\nlong: true\nsources:\n  - Front source\n---\n# The long one: subtitle\n\nSee [the claim](claim.md) and [root](README.md).\n\n## Sources\n- Back source\n",
        ),
        (
            "pages/claim.md",
            "---\ntitle: A claim\nkind: claim\nlabel: agent: DOCUMENTED\nfrom: agent\nwhen: 1946–1953\nwhere: New York\nsubjects:\n  - history\nsources:\n  - one\n  - two\nparents:\n  - topic-faith | for | agent: DISPUTED | 1\nchildren:\n  - counter | against | DOCUMENTED | 2\n---\nText.\n",
        ),
        ("pages/counter.md", "---\ntitle: Counter\nkind: claim\n---\n"),
        ("pages/stoicism.md", "---\ntitle: Stoicism\nkind: position\nsubjects: [philosophy]\nchildren:\n  - cbt | influence\n---\n"),
        ("pages/cbt.md", "---\ntitle: CBT\nsubjects: [psychology]\n---\n"),
        ("pages/book.md", "---\ntitle: The Cybernetics Group\nkind: work\nformat: book\nby: Steve Heims\nlink: https://example.org/heims\nwhen: 1991\nparents: [claim]\n---\n"),
        ("pages/to-read.md", "---\ntitle: To read\nlong: true\nlist: true\n---\n# To read\n\n- A book. [the claim](claim.md)\n- Another. [the long one](long-note.md)\n"),
        ("pages/q.md", "---\ntitle: Same god?\nkind: question\nstate: answered\n---\n"),
        ("pages/q-old.md", "---\ntitle: Old question\nquestion: open\n---\n"),
        ("pages/q-bare.md", "---\ntitle: Bare question\nkind: question\n---\n"),
        ("pages/h.md", "---\ntitle: A hunch\nkind: hunch\n---\nUnsourced idea.\n"),
    ])
}

#[test]
fn a_library_reads_every_field() {
    let dir = library();
    let g = load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    let root = g.get(ROOT).unwrap();
    assert_eq!((root.title.as_str(), root.kind), ("Library", Kind::Root));
    assert!(g.get("README").is_none() && g.get("readme").is_none(), "pages/README.md isn't a page");
    assert!(!g.links.iter().any(|l| l.from == ROOT && l.to.starts_with("topic-not")), "the README index no longer makes topics");

    let claim = g.get("claim").unwrap();
    assert_eq!(claim.kind, Kind::Thought);
    assert_eq!((claim.what, claim.label, claim.label_by_agent, claim.proposed), (What::Claim, Label::Documented, true, true));
    assert_eq!((claim.dates.as_str(), claim.place.as_str()), ("1946–1953", "New York"));
    assert_eq!(claim.own_subjects, ["history"]);

    let book = g.get("book").unwrap();
    assert_eq!(book.what, What::Work);
    assert_eq!(book.work, Some(Work { format: "book".into(), by: "Steve Heims".into(), link: "https://example.org/heims".into(), ..Work::default() }));
    assert_eq!(book.dates, "1991");

    assert_eq!((g.get("q").unwrap().what, g.get("q").unwrap().question), (What::Question, Some(Question::Answered)));
    assert_eq!((g.get("q-old").unwrap().what, g.get("q-old").unwrap().question), (What::Question, Some(Question::Open)), "today's question: line still reads");
    assert_eq!(g.get("q-bare").unwrap().question, Some(Question::Open), "a question with no state is open");
    assert_eq!(g.get("h").unwrap().what, What::Hunch);
    assert_eq!(g.get("h").unwrap().question, None);
    assert_eq!(g.get("stoicism").unwrap().what, What::Position);
    assert_eq!(g.get("counter").unwrap().what, What::Claim);
    assert_eq!(g.get("cbt").unwrap().what, What::Thing);

    // The long page: a note, but writable; both sources lists; its links are jumps.
    let long = g.get("long-note").unwrap();
    assert_eq!((long.kind, long.long, long.title.as_str()), (Kind::Thought, true, "The long one"));
    assert_eq!(long.sources, ["Front source", "Back source"]);
    assert!(long.body.starts_with("See [the claim]") && !long.body.contains("Back source"), "{}", long.body);
    let mut jumps: Vec<String> = g.neighbours("long-note").jumps.iter().map(|n| n.id.clone()).collect();
    jumps.sort();
    assert_eq!(jumps, ["claim"], "a link to the README cites the rules; it isn't a jump to the library");

    // A list page: its links mark the pages they name and make no jumps.
    let list = g.get("to-read").unwrap();
    assert!(list.list && list.long);
    assert!(g.neighbours("to-read").jumps.is_empty(), "list entries aren't jumps");
    assert!(g.neighbours("claim").jumps.iter().all(|n| n.id != "to-read"));
    assert_eq!(g.get("claim").unwrap().on_lists, ["to-read"]);
    assert_eq!(g.get("long-note").unwrap().on_lists, ["to-read"]);
    assert!(g.get("cbt").unwrap().on_lists.is_empty());

    // Link words.
    let claim_links = g.neighbours("claim");
    let up = &claim_links.parents[0];
    assert_eq!((up.id.as_str(), up.stance, up.label, up.label_by_agent, up.sources), ("topic-faith", Stance::For, Label::Disputed, true, 1));
    let down = &claim_links.children[0];
    assert_eq!((down.id.as_str(), down.stance, down.label, down.label_by_agent), ("counter", Stance::Against, Label::Documented, false));
    assert!(g.neighbours("stoicism").children[0].influence);
    assert!(g.neighbours("cbt").parents[0].influence, "seen from either end");

    assert_eq!(g.review(), vec![("claim".to_string(), None), ("claim".to_string(), Some("topic-faith".to_string()))]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn subjects_flow_down_plain_parent_links() {
    let dir = library();
    let g = load(&dir);
    let subjects = |id: &str| g.get(id).unwrap().subjects.clone();
    assert_eq!(subjects("topic-faith"), ["religion"], "lowercased");
    assert_eq!(subjects("claim"), ["history", "religion"], "own plus inherited, sorted");
    assert_eq!(subjects("counter"), ["history", "religion"], "two levels down");
    assert_eq!(subjects("book"), ["history", "religion"]);
    assert_eq!(subjects("stoicism"), ["philosophy", "religion"]);
    assert_eq!(subjects("cbt"), ["psychology"], "an influence link passes no subjects");
    assert_eq!(subjects("long-note"), ["religion"], "a jump passes none either: claim isn't its parent");
    assert_eq!(g.get("claim").unwrap().own_subjects, ["history"]);
    assert!(subjects(ROOT).is_empty());
    assert_eq!(g.all_subjects(), ["history", "philosophy", "psychology", "religion"]);
    let _ = fs::remove_dir_all(dir);

    // A loop of parents ends.
    let dir = folder(&[
        ("README.md", "# L\n"),
        ("pages/a.md", "---\ntitle: A\nsubjects: [one]\nparents: [b]\n---\n"),
        ("pages/b.md", "---\ntitle: B\nsubjects: [two]\nparents: [c]\n---\n"),
        ("pages/c.md", "---\ntitle: C\nparents: [a]\n---\n"),
    ]);
    let g = load(&dir);
    for id in ["a", "b", "c"] {
        assert_eq!(g.get(id).unwrap().subjects, ["one", "two"], "{id}");
    }
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn scan_catches_every_new_rule() {
    let dir = folder(&[
        ("README.md", "# L\n"),
        ("pages/h.md", "---\ntitle: H\nkind: hunch\nlabel: DOCUMENTED\n---\nIdea.\n"),
        ("pages/q.md", "---\ntitle: Q\nkind: question\nlabel: agent: DISPUTED\n---\n"),
        ("pages/p.md", "---\ntitle: P\nkind: position\nlabel: FALSE\njumps:\n  - h | for\n  - q | influence\n---\n"),
        ("pages/odd.md", "---\ntitle: Odd\nkind: theory\nfrom: guest\n---\n"),
        ("pages/empty.md", "---\ntitle: Empty\nlong: true\n---\n\n\n"),
        ("pages/short-list.md", "---\ntitle: Short list\nlist: true\n---\nSee [x](empty.md).\n"),
        ("pages/a-list.md", "---\ntitle: A list\nlong: true\nlist: true\n---\n- [gone](nowhere.md)\n"),
        ("pages/state.md", "---\ntitle: S\nkind: claim\nstate: open\n---\n"),
        ("pages/library.md", "---\ntitle: Clash\n---\n"),
    ]);
    let g = load(&dir);
    let said = |text: &str| g.problems.iter().any(|p| p.contains(text));
    assert!(said("pages/h.md is a hunch, so it takes no label"), "{:?}", g.problems);
    assert!(said("pages/q.md is a question, so it takes no label"), "{:?}", g.problems);
    assert!(said("pages/p.md is a position, so it takes no label"), "{:?}", g.problems);
    assert!(said("pages/p.md jumps 'h': 'for' goes on a child link only"), "{:?}", g.problems);
    assert!(said("pages/p.md jumps 'q': 'influence'"), "{:?}", g.problems);
    assert!(said("kind 'theory' is not"), "{:?}", g.problems);
    assert!(said("from 'guest'"), "{:?}", g.problems);
    assert!(said("pages/empty.md is marked long: true but has no text"), "{:?}", g.problems);
    assert!(said("pages/short-list.md is marked list: true but isn't a long note"), "{:?}", g.problems);
    assert!(!g.get("short-list").unwrap().list);
    assert!(said("pages/state.md has a state but its kind is claim"), "{:?}", g.problems);
    assert!(said("same id as the library's root"), "{:?}", g.problems);
    assert!(said("a link points to 'nowhere'"), "a list entry to a missing page is said: {:?}", g.problems);
    assert_eq!(g.problems.len(), 12, "{:?}", g.problems);
    // None of it is shown.
    assert_eq!(g.get("h").unwrap().label, Label::None);
    assert!(g.review().is_empty(), "a label that isn't shown isn't up for review");
    assert_eq!(g.neighbours("p").jumps.iter().map(|n| (n.stance, n.influence)).collect::<Vec<_>>(), [(Stance::None, false), (Stance::None, false)]);
    assert_eq!(g.get("odd").unwrap().what, What::Thing);
    assert_eq!(g.get(ROOT).unwrap().kind, Kind::Root);
    let _ = fs::remove_dir_all(dir);
}

/// `![[nothing.png]]` names a file (10.2a), not a page: no "names no
/// thought" problem, no page link, and a long note makes no jump of it.
#[test]
fn an_embed_is_no_mention_problem_or_link() {
    let dir = folder(&[
        ("README.md", "# Library\n"),
        ("pages/a.md", "---\ntitle: A\n---\nThe scan: ![[nothing.png]].\n"),
        ("pages/n.md", "---\ntitle: N\nlong: true\n---\n# N\n\nSee ![[x.pdf]].\n"),
    ]);
    let g = load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert!(g.links.is_empty(), "{:?}", g.links);
    assert!(note_links("See ![[x.pdf]] and ![x](x.pdf).").is_empty());
}
