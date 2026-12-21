use super::*;
use crate::graph;

fn folder(name: &str) -> crate::testdir::TestDir {
    let dir = crate::testdir::TestDir::new(&format!("write-{name}"));
    fs::create_dir_all(dir.join("thoughts")).unwrap();
    fs::write(dir.join("README.md"), "# Research\n\n## Index\n\n### Things\n- [a note](a-note.md): x\n").unwrap();
    fs::write(dir.join("a-note.md"), "# A note\n\nText.\n\n## Sources\n- one\n").unwrap();
    fs::write(
        dir.join("thoughts/macy.md"),
        "---\n# kept comment\ntitle: Macy\nlabel: DOCUMENTED\nstatus: proposed\nsources:\n  - one\n  - two\nparents: [a-note]\njumps:\n  - other | DISPUTED | 1, 2\n---\nBody stays.\n",
    )
    .unwrap();
    fs::write(dir.join("thoughts/other.md"), "---\ntitle: Other\n---\n").unwrap();
    fs::write(dir.join("thoughts/third.md"), "---\ntitle: Third\n---\n").unwrap();
    dir
}

fn text(dir: &Path, id: &str) -> String {
    fs::read_to_string(graph::pages_dir(dir).join(format!("{id}.md"))).unwrap()
}

/// A library: a long page, a claim with an agent's labels, plain pages.
fn library(name: &str) -> crate::testdir::TestDir {
    let dir = crate::testdir::TestDir::new(&format!("library-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/long.md"), "---\ntitle: Long\nlong: true\n---\n# Long\n\nSee [b](b.md).\n\n## Sources\n- A book\n").unwrap();
    fs::write(
        dir.join("pages/claim.md"),
        "---\ntitle: Claim\n# why it's a claim\nkind: claim\nlabel: agent: DISPUTED\nfrom: agent\nsources:\n  - one\n\n  - two\nparents:\n  - b | for | agent: DOCUMENTED | 1\nchildren:\n  - c | DOCUMENTED\njumps:\n  - long | agent: FALSE\n---\nClaim text.\n",
    )
    .unwrap();
    fs::write(dir.join("pages/b.md"), "---\ntitle: B\ndates: 1950\n---\n").unwrap();
    fs::write(dir.join("pages/c.md"), "---\ntitle: C\nlabel: DOCUMENTED\n---\n").unwrap();
    dir
}

#[test]
fn add_link_and_undo() {
    let dir = folder("add");
    let g = graph::load(&dir);
    let (id, change) = add(&dir, &g, "  Frank   Fremont-Smith ", Some(("macy", Role::Child)), false).unwrap();
    assert_eq!(id, "frank-fremont-smith");
    assert_eq!(text(&dir, &id), "---\ntitle: Frank Fremont-Smith\nparents:\n  - macy\n---\n");
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert_eq!(g.neighbours("macy").children[0].id, id);
    // Same name again gets its own file.
    let (again, _) = add(&dir, &g, "Frank Fremont-Smith", None, true).unwrap();
    assert_eq!(again, "frank-fremont-smith-2");
    assert!(text(&dir, &again).contains("from: agent"));
    change.undo().unwrap();
    assert!(!dir.join("thoughts/frank-fremont-smith.md").exists());
}

#[test]
fn edits_keep_everything_else() {
    let dir = folder("keep");
    let g = graph::load(&dir);
    let before = text(&dir, "macy");

    assert!(link(&g, "macy", Role::Child, "other").is_err(), "already a jump");
    let change = link(&g, "macy", Role::Child, "third").unwrap();
    let after = text(&dir, "macy");
    assert!(after.starts_with("---\n# kept comment\ntitle: Macy\n") && after.ends_with("---\nBody stays.\n"), "{after}");
    assert!(after.contains("parents: [a-note]\nchildren:\n  - third\njumps:\n  - other | DISPUTED | 1, 2\n"), "{after}");
    change.undo().unwrap();
    assert_eq!(text(&dir, "macy"), before);

    set_label(&g, "macy", Label::False).unwrap();
    assert!(text(&dir, "macy").contains("\nlabel: FALSE\n"));
    set_label(&g, "macy", Label::None).unwrap();
    assert!(!text(&dir, "macy").contains("label:"));

    let g = graph::load(&dir);
    accept(&g, "macy").unwrap();
    assert!(!text(&dir, "macy").contains("status"));
    let g = graph::load(&dir);
    assert!(accept(&g, "macy").is_err(), "nothing left to accept");

    rename(&g, "macy", "[Macy] conferences").unwrap();
    let g = graph::load(&dir);
    assert_eq!(g.get("macy").unwrap().title, "[Macy] conferences");
}

#[test]
fn questions_take_no_label() {
    let dir = folder("question");
    let g = graph::load(&dir);
    // macy starts with label: DOCUMENTED.
    let change = set_question(&g, "macy", Some(Question::Open)).unwrap();
    assert!(change.what.contains("open question") && change.what.contains("label is gone"), "{}", change.what);
    let after = text(&dir, "macy");
    assert!(after.contains("\ntitle: Macy\nkind: question\nstate: open\n") && !after.contains("label:"), "{after}");
    assert!(after.ends_with("---\nBody stays.\n"), "{after}");
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert!(set_label(&g, "macy", Label::Documented).is_err(), "a question can't be labelled");
    assert!(set_label(&g, "macy", Label::None).is_ok(), "clearing is fine");

    let g = graph::load(&dir);
    let answered = set_question(&g, "macy", Some(Question::Answered)).unwrap();
    assert!(!answered.what.contains("label"), "no label left to take: {}", answered.what);
    assert!(text(&dir, "macy").contains("\nstate: answered\n"));
    let g = graph::load(&dir);
    set_question(&g, "macy", None).unwrap();
    assert!(!text(&dir, "macy").contains("question") && !text(&dir, "macy").contains("state"));
    let g = graph::load(&dir);
    set_label(&g, "macy", Label::Disputed).unwrap();
    assert!(text(&dir, "macy").contains("\nlabel: DISPUTED\n"), "a plain thought takes a label again");

    // Undo puts the label back with the question gone.
    let g = graph::load(&dir);
    let before = text(&dir, "macy");
    let change = set_question(&g, "macy", Some(Question::Open)).unwrap();
    change.undo().unwrap();
    assert_eq!(text(&dir, "macy"), before);
    assert!(set_question(&g, "a-note", Some(Question::Open)).is_err(), "notes aren't written");

    // Today's question: line turns into kind and state.
    fs::write(dir.join("thoughts/old.md"), "---\ntitle: Old\nquestion: open\n---\n").unwrap();
    let g = graph::load(&dir);
    set_question(&g, "old", Some(Question::Answered)).unwrap();
    assert_eq!(text(&dir, "old"), "---\ntitle: Old\nkind: question\nstate: answered\n---\n");
}

#[test]
fn a_claim_made_a_question_comes_back_a_claim() {
    let dir = folder("was-claim");
    fs::write(dir.join("thoughts/c.md"), "---\ntitle: C\nkind: claim\nlabel: DOCUMENTED\n---\nText.\n").unwrap();
    let g = graph::load(&dir);
    set_question(&g, "c", Some(Question::Open)).unwrap();
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nkind: question\nstate: open\nwas: claim\n---\nText.\n");
    // It survives a reload and a step to answered.
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    set_question(&g, "c", Some(Question::Answered)).unwrap();
    assert!(text(&dir, "c").contains("\nstate: answered\nwas: claim\n"), "{}", text(&dir, "c"));
    let g = graph::load(&dir);
    let change = set_question(&g, "c", None).unwrap();
    assert!(change.what.contains("a claim again"), "{}", change.what);
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nkind: claim\n---\nText.\n");
    assert_eq!(graph::load(&dir).get("c").unwrap().what, What::Claim);
    // A kind set by name drops the memory.
    let g = graph::load(&dir);
    set_question(&g, "c", Some(Question::Open)).unwrap();
    let g = graph::load(&dir);
    set_what(&g, "c", What::Hunch).unwrap();
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nkind: hunch\n---\nText.\n");
    // A plain thing made a question goes back to plain.
    let g = graph::load(&dir);
    set_question(&g, "other", Some(Question::Open)).unwrap();
    let g = graph::load(&dir);
    set_question(&g, "other", None).unwrap();
    assert_eq!(text(&dir, "other"), "---\ntitle: Other\n---\n");
}

/// Find e (learning curve 1): the label key's "Just changed" line names the
/// link's two pages, so it reads as the link's label, not a page's.
#[test]
fn a_link_label_change_names_both_pages() {
    let dir = folder("link-label-words");
    let g = graph::load(&dir);
    let change = set_link_label(&g, "macy", "other", Label::False).unwrap();
    assert_eq!(change.what, "Link between \"Macy\" and \"Other\" is now FALSE");
    let g = graph::load(&dir);
    let change = set_link_label(&g, "other", "macy", Label::None).unwrap();
    assert_eq!(change.what, "Link between \"Other\" and \"Macy\" is now no label");
}

#[test]
fn link_labels_keep_their_sources() {
    let dir = folder("labels");
    let g = graph::load(&dir);
    set_link_label(&g, "other", "macy", Label::Documented).unwrap();
    assert!(text(&dir, "macy").contains("  - other | DOCUMENTED | 1, 2\n"));
    set_link_label(&g, "macy", "other", Label::None).unwrap();
    assert!(text(&dir, "macy").contains("  - other | 1, 2\n"));
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert_eq!(g.neighbours("macy").jumps[0].sources, 2);
    assert!(set_link_label(&g, "a-note", graph::ROOT, Label::False).is_err(), "notes can't take labels");
}

#[test]
fn notes_are_never_written() {
    let dir = folder("notes");
    let g = graph::load(&dir);
    let note = fs::read_to_string(dir.join("a-note.md")).unwrap();
    // A link from a note goes in the thought file at the other end.
    link(&g, "a-note", Role::Jump, "other").unwrap();
    assert_eq!(fs::read_to_string(dir.join("a-note.md")).unwrap(), note);
    assert!(text(&dir, "other").contains("jumps:\n  - a-note\n"));
    assert!(link(&g, "a-note", Role::Child, graph::ROOT).is_err());
    assert!(rename(&g, "a-note", "x").is_err());
    assert!(unlink(&g, graph::ROOT, "topic-things").is_err());
    let g = graph::load(&dir);
    assert!(link(&g, "other", Role::Child, "a-note").is_err(), "already linked");
}

#[test]
fn unlink_and_archive() {
    let dir = folder("archive");
    let g = graph::load(&dir);
    unlink(&g, "other", "macy").unwrap();
    assert!(!text(&dir, "macy").contains("jumps"));
    let g = graph::load(&dir);
    link(&g, "other", Role::Parent, "macy").unwrap();
    let g = graph::load(&dir);
    let before = text(&dir, "other");
    let change = archive(&dir, &g, "macy").unwrap();
    assert!(!dir.join("thoughts/macy.md").exists());
    assert!(dir.join("thoughts/.archive/macy.md").exists());
    assert!(!text(&dir, "other").contains("macy"));
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    change.undo().unwrap();
    assert!(dir.join("thoughts/macy.md").exists() && !dir.join("thoughts/.archive/macy.md").exists());
    assert_eq!(text(&dir, "other"), before);

    // In a library, the archive is its own archives/ folder.
    let dir = library("archive");
    let g = graph::load(&dir);
    let change = archive(&dir, &g, "c").unwrap();
    assert!(dir.join("archives/c.md").exists() && !dir.join("pages/c.md").exists());
    assert_eq!(change.what, "Archived \"C\" to archives/c.md");
    assert!(!text(&dir, "claim").contains("  - c"));
    assert!(graph::load(&dir).problems.is_empty());
}

#[test]
fn long_accented_titles_make_safe_names() {
    let dir = folder("accents");
    let g = graph::load(&dir);
    let title = "Wiener Économie de la cybernétique: Gödel, Escher et les réseaux télévisés";
    let (id, _) = add(&dir, &g, title, None, false).unwrap();
    assert!(id.len() <= 60 && id.starts_with("wiener-économie"), "{id}");
    assert_eq!(graph::load(&dir).get(&id).unwrap().title, title);
}

#[test]
fn undo_never_overwrites_later_edits() {
    let dir = folder("later");
    let g = graph::load(&dir);
    let change = set_label(&g, "other", Label::Documented).unwrap();
    // the user writes the body in his editor after the change…
    let edited = text(&dir, "other") + "My notes.\n";
    fs::write(dir.join("thoughts/other.md"), &edited).unwrap();
    // …so undo refuses, and his notes stay.
    assert!(change.undo().unwrap_err().contains("changed after this"));
    assert_eq!(text(&dir, "other"), edited);
    // An archived file that's gone from the archive can't be brought back either.
    let g = graph::load(&dir);
    let change = archive(&dir, &g, "third").unwrap();
    fs::remove_file(dir.join("thoughts/.archive/third.md")).unwrap();
    assert!(change.undo().is_err());
}

#[test]
fn lists_keep_their_comments_and_form() {
    let dir = folder("comments");
    fs::write(dir.join("thoughts/listy.md"), "---\ntitle: Listy\nparents: [macy]\njumps:\n  # weak, check\n  - other | DISPUTED\n\n  - third\n---\n").unwrap();
    let g = graph::load(&dir);
    unlink(&g, "listy", "third").unwrap();
    assert_eq!(text(&dir, "listy"), "---\ntitle: Listy\nparents: [macy]\njumps:\n  # weak, check\n  - other | DISPUTED\n\n---\n", "the inline list isn't touched; the comment stays");
    let g = graph::load(&dir);
    link(&g, "listy", Role::Parent, "third").unwrap();
    assert!(text(&dir, "listy").contains("parents:\n  - macy\n  - third\n"));
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
}

#[test]
fn put_back_restores_unless_changed_since() {
    let dir = folder("putback");
    let before = text(&dir, "other");
    let path = dir.join("thoughts/other.md");
    let agent = "---\ntitle: Other\nlabel: disputed\nstatus: proposed\n---\n";
    fs::write(&path, agent).unwrap();
    let g = graph::load(&dir);
    // Changed by hand after the agent: refused, nothing written.
    assert!(put_back(&g, "other", &before, "something else").unwrap_err().contains("changed after the agent"));
    assert_eq!(text(&dir, "other"), agent);
    let change = put_back(&g, "other", &before, agent).unwrap();
    assert_eq!(text(&dir, "other"), before);
    change.undo().unwrap();
    assert_eq!(text(&dir, "other"), agent, "Ctrl+Z brings the agent's version back");
    let (fields, body) = fields(agent).unwrap();
    assert_eq!(fields[1], ("label".to_string(), vec!["disputed".to_string()]));
    assert!(body.is_empty());
}

#[test]
fn agents_mark_what_they_make_and_label() {
    let dir = folder("propose");
    // Tests run on their own threads, so this stays in this test.
    for_review();
    let g = graph::load(&dir);
    let change = link(&g, "other", Role::Jump, "third").unwrap();
    assert_eq!(text(&dir, "other"), "---\ntitle: Other\njumps:\n  - third\n---\n", "a changed page gets no mark: the review copies show it");
    change.undo().unwrap();
    assert_eq!(text(&dir, "other"), "---\ntitle: Other\n---\n");
    // A page an agent makes says so.
    let (id, _) = add(&dir, &g, "New", Some(("other", Role::Child)), false).unwrap();
    assert_eq!(text(&dir, &id), "---\ntitle: New\nfrom: agent\nparents:\n  - other\n---\n");
    let g = graph::load(&dir);
    assert!(g.get(&id).unwrap().proposed);
    // Its labels wait for the user.
    let change = set_label(&g, "other", Label::Documented).unwrap();
    assert_eq!(change.what, "\"Other\" is now DOCUMENTED (an agent's label, until confirmed)");
    assert!(text(&dir, "other").contains("\nlabel: agent: DOCUMENTED\n"));
    set_link_label(&g, "macy", "other", Label::False).unwrap();
    assert!(text(&dir, "macy").contains("  - other | agent: FALSE | 1, 2\n"));
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert_eq!(g.review(), vec![("macy".to_string(), Some("other".to_string())), ("other".to_string(), None)]);
    // Agents can't confirm on their own by setting it plain either.
    set_link_label(&g, "macy", "other", Label::None).unwrap();
    assert!(text(&dir, "macy").contains("  - other | 1, 2\n"), "taking a label away leaves no mark");
}

/// Runs `steps` as an agent's writes by `model`, on a thread of its own
/// (so the test's own writes stay the user's).
fn as_agent(model: Option<&str>, steps: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        s.spawn(|| {
            for_review_as(model);
            steps();
        })
        .join()
        .unwrap()
    });
}

#[test]
fn agents_name_their_model() {
    let dir = library("model");
    let claim = text(&dir, "claim");
    let (opus, codex) = ("claude/claude-opus-5-5", "codex/gpt-5.5");
    as_agent(Some(opus), || {
        let (id, _) = add(&dir, &graph::load(&dir), "New", Some(("b", Role::Child)), false).unwrap();
        assert_eq!(text(&dir, &id), "---\ntitle: New\nmodel: claude/claude-opus-5-5\nfrom: agent\nparents:\n  - b\n---\n");
        set_label(&graph::load(&dir), "new", Label::Documented).unwrap();
        set_link_label(&graph::load(&dir), "new", "b", Label::Disputed).unwrap();
    });
    // A second model, on a page that was already there.
    as_agent(Some(codex), || {
        link(&graph::load(&dir), "c", Role::Jump, "b").unwrap();
        set_label(&graph::load(&dir), "c", Label::False).unwrap();
        set_link_label(&graph::load(&dir), "c", "b", Label::Disputed).unwrap();
    });
    assert_eq!(text(&dir, "new"), "---\ntitle: New\nlabel: agent claude/claude-opus-5-5: DOCUMENTED\nmodel: claude/claude-opus-5-5\nfrom: agent\nparents:\n  - b | agent claude/claude-opus-5-5: DISPUTED\n---\n");
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nlabel: agent codex/gpt-5.5: FALSE\njumps:\n  - b | agent codex/gpt-5.5: DISPUTED\n---\n", "a page already there gets no model line");
    assert_eq!(text(&dir, "claim"), claim, "old labels untouched");

    // The graph reads both back, and the old marks still read.
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    let (new, c, old) = (g.get("new").unwrap(), g.get("c").unwrap(), g.get("claim").unwrap());
    assert_eq!((new.model.as_deref(), new.label_model.as_deref(), new.label_by_agent, new.proposed), (Some(opus), Some(opus), true, true));
    assert_eq!((c.model.as_deref(), c.label_model.as_deref(), c.label_by_agent), (None, Some(codex), true));
    assert_eq!((old.model.as_deref(), old.label_model.as_deref(), old.label_by_agent), (None, None, true));
    let around = g.neighbours("b");
    let child = |id: &str| around.children.iter().find(|n| n.id == id).unwrap();
    assert_eq!((child("new").label, child("new").label_model.as_deref()), (Label::Disputed, Some(opus)));
    assert_eq!((child("claim").label_by_agent, child("claim").label_model.as_deref()), (true, None));
    assert_eq!(around.jumps.iter().map(|n| (n.id.as_str(), n.label_model.as_deref())).collect::<Vec<_>>(), [("c", Some(codex)), ("long", None)]);
    assert!(["c", "new"].iter().all(|id| g.review().contains(&(id.to_string(), None)) && g.review().contains(&(id.to_string(), Some("b".into())))));

    // the user's other edits keep the agent's mark and model on the line.
    set_stance(&g, "new", "b", Stance::Against).unwrap();
    assert!(text(&dir, "new").contains("  - b | against | agent claude/claude-opus-5-5: DISPUTED\n"), "{}", text(&dir, "new"));

    // Confirming drops `agent MODEL:`; the page's own model line stays.
    let g = graph::load(&dir);
    confirm_label(&g, "new").unwrap();
    confirm_link_label(&g, "new", "b").unwrap();
    assert_eq!(text(&dir, "new"), "---\ntitle: New\nlabel: DOCUMENTED\nmodel: claude/claude-opus-5-5\nfrom: agent\nparents:\n  - b | against | DISPUTED\n---\n");
    let change = accept(&graph::load(&dir), "c").unwrap();
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nlabel: FALSE\njumps:\n  - b | DISPUTED\n---\n");
    change.undo().unwrap();
    assert!(text(&dir, "c").contains("label: agent codex/gpt-5.5: FALSE\n"), "undo brings the model back");
    let g = graph::load(&dir);
    assert_eq!((g.get("new").unwrap().label_model.clone(), g.get("new").unwrap().model.as_deref()), (None, Some(opus)));
    assert!(!g.review().iter().any(|(page, _)| page == "new"));
}

#[test]
fn without_a_model_agents_write_as_before() {
    for model in [None, Some(""), Some("two words"), Some("a:b"), Some("a|b")] {
        let dir = library("no-model");
        as_agent(model, || {
            let (id, _) = add(&dir, &graph::load(&dir), "New", Some(("b", Role::Child)), false).unwrap();
            set_label(&graph::load(&dir), &id, Label::Documented).unwrap();
            set_link_label(&graph::load(&dir), &id, "b", Label::Disputed).unwrap();
        });
        assert_eq!(text(&dir, "new"), "---\ntitle: New\nlabel: agent: DOCUMENTED\nfrom: agent\nparents:\n  - b | agent: DISPUTED\n---\n", "{model:?}");
    }
}

#[test]
fn keep_and_put_back_a_named_models_run() {
    let dir = library("model-run");
    let run = dir.with_extension("run");
    let c_before = text(&dir, "c");
    expand_b_as(&dir, &run, Some("codex/gpt-5.5"));
    let kid = text(&dir, "kid");
    assert!(kid.contains("\nmodel: codex/gpt-5.5\n") && kid.contains("label: agent codex/gpt-5.5: DOCUMENTED") && kid.contains("  - b | agent codex/gpt-5.5: DOCUMENTED\n"), "{kid}");
    let r = crate::agents::record(&run, &dir).unwrap();
    assert_eq!(r.summary(), "This Expand added 2 pages, changed 1 page already there, 3 labels waiting");
    // Keep all: marks and label models go, the page's model stays.
    let change = keep_run(&dir, &graph::load(&dir), &r).unwrap();
    let kept = text(&dir, "kid");
    assert!(!kept.contains("from: agent") && !kept.contains("agent ") && kept.contains("\nlabel: DOCUMENTED\n") && kept.contains("\nmodel: codex/gpt-5.5\n"), "{kept}");
    assert!(text(&dir, "c").contains("  - b | DISPUTED\n"));
    assert_eq!(graph::load(&dir).get("kid").unwrap().model.as_deref(), Some("codex/gpt-5.5"));
    change.undo().unwrap();
    assert_eq!(text(&dir, "kid"), kid, "undo gives the agent's marks back, models and all");
    // Put back all: its pages archived, C as it was.
    let r = crate::agents::record(&run, &dir).unwrap();
    put_back_run(&dir, &graph::load(&dir), &r).unwrap();
    assert_eq!(text(&dir, "c"), c_before);
    assert!(!graph::pages_dir(&dir).join("kid.md").exists() && dir.join("archives/kid.md").exists());
    let _ = fs::remove_dir_all(&run);
}

#[test]
fn agents_write_text_sources_and_ticks() {
    let dir = folder("agent");
    for_review();
    let g = graph::load(&dir);
    set_body(&g, "other", "First line.\n\n- **DOCUMENTED:** a claim [1].\n\n\n").unwrap();
    assert_eq!(text(&dir, "other"), "---\ntitle: Other\n---\nFirst line.\n\n- **DOCUMENTED:** a claim [1].\n");
    let g = graph::load(&dir);
    let (n, _) = add_source(&g, "macy", "Cybernetics: Transactions of the Sixth Conference (1950), p. 1").unwrap();
    assert_eq!(n, 3);
    let t = text(&dir, "macy");
    assert!(t.contains("  - two\n  - \"Cybernetics: Transactions of the Sixth Conference (1950), p. 1\"\n") || t.contains("  - two\n  - Cybernetics: Transactions"), "{t}");
    assert!(t.contains("Body stays."));
    let g = graph::load(&dir);
    assert_eq!(g.get("macy").unwrap().sources.len(), 3);
    // Ticks keep the label; numbers must be real sources.
    set_link_sources(&g, "macy", "other", "3, 1").unwrap();
    assert!(text(&dir, "macy").contains("  - other | DISPUTED | 3, 1\n"));
    assert!(set_link_sources(&g, "macy", "other", "4").unwrap_err().contains("no source 4"));
    assert!(set_link_sources(&g, "macy", "third", "1").is_err());
    assert!(set_body(&g, "a-note", "x").is_err(), "notes stay read-only");
}

#[test]
fn body_saves_keep_the_frontmatter_exactly() {
    let dir = folder("body");
    // Odd but valid: a comment, CRLF frontmatter, spaces after the closing ---.
    let front = "---\r\n# mine\r\ntitle: Odd\r\nsources: [x]\r\n---  \r\n";
    fs::write(dir.join("thoughts/odd.md"), format!("{front}Old text.\n")).unwrap();
    fs::write(dir.join("thoughts/bare.md"), "---\ntitle: Bare\n---").unwrap();
    let g = graph::load(&dir);
    let since = text(&dir, "odd");
    let change = write_body(&g, "odd", "New text.\n\n\n", Some(&since)).unwrap();
    assert_eq!(text(&dir, "odd"), format!("{front}New text.\n"));
    assert_eq!(change.what, "Saved \"Odd\"");
    change.undo().unwrap();
    assert_eq!(text(&dir, "odd"), since, "one undo puts the whole edit back");
    // A file that ends at its closing --- gets a line break before the text.
    write_body(&g, "bare", "Hi.", None).unwrap();
    assert_eq!(text(&dir, "bare"), "---\ntitle: Bare\n---\nHi.\n");
    assert_eq!(body_start("no frontmatter"), None);
    assert!(write_body(&g, "a-note", "x", None).is_err(), "notes stay read-only");
}

#[test]
fn a_file_changed_on_disk_is_not_overwritten() {
    let dir = folder("conflict");
    let g = graph::load(&dir);
    let since = text(&dir, "other");
    let theirs = format!("{since}Written by an agent meanwhile.\n");
    fs::write(dir.join("thoughts/other.md"), &theirs).unwrap();
    assert_eq!(write_body(&g, "other", "Mine.", Some(&since)).unwrap_err(), BodyError::ChangedOnDisk);
    assert_eq!(text(&dir, "other"), theirs, "nothing written");
    // Saving anyway keeps their frontmatter and puts my text under it; undo brings theirs back.
    let change = write_body(&g, "other", "Mine.", None).unwrap();
    assert_eq!(text(&dir, "other"), "---\ntitle: Other\n---\nMine.\n");
    change.undo().unwrap();
    assert_eq!(text(&dir, "other"), theirs);
    fs::remove_file(dir.join("thoughts/other.md")).unwrap();
    assert_eq!(write_body(&g, "other", "x", Some(&since)).unwrap_err(), BodyError::ChangedOnDisk, "a deleted file counts as changed");
}

#[test]
fn mentions_become_jumps_on_save() {
    let dir = folder("mentions");
    let g = graph::load(&dir);
    let before = text(&dir, "third");
    // Other: by title, any case. a-note: a long note, by id. Third itself and nobody: not linked.
    let change = write_body(&g, "third", "See [[other]] and [[A note]], [[Third]], [[nobody]], `[[macy]]`.", Some(&before)).unwrap();
    assert_eq!(change.what, "Saved \"Third\". Linked 2");
    assert_eq!(text(&dir, "third"), "---\ntitle: Third\njumps:\n  - other\n  - a-note\n---\nSee [[other]] and [[A note]], [[Third]], [[nobody]], `[[macy]]`.\n");
    let g = graph::load(&dir);
    assert!(g.problems.iter().any(|p| p.contains("[[nobody]] names no thought")), "{:?}", g.problems);
    assert_eq!(g.problems.len(), 1, "{:?}", g.problems);
    // Already linked: not again. Taking the brackets out doesn't unlink.
    let now = text(&dir, "third");
    let change = write_body(&g, "third", "See other and [[Other]] [[macy]].", Some(&now)).unwrap();
    assert_eq!(change.what, "Saved \"Third\". Linked 1");
    let after = text(&dir, "third");
    assert!(after.contains("jumps:\n  - other\n  - a-note\n  - macy\n---\n"), "{after}");
    // Macy already links to other (a jump written in macy.md): left alone.
    let g = graph::load(&dir);
    let macy = text(&dir, "macy");
    let change = write_body(&g, "macy", "[[Other]] [[third]]", Some(&macy)).unwrap();
    assert_eq!(change.what, "Saved \"Macy\"", "both are linked already");
    assert!(text(&dir, "macy").contains("  - other | DISPUTED | 1, 2\n"));
    change.undo().unwrap();
    assert_eq!(text(&dir, "macy"), macy);
}

#[test]
fn agents_bodies_link_without_a_mark() {
    let dir = folder("agentbody");
    for_review();
    let g = graph::load(&dir);
    let change = set_body(&g, "other", "Tied to [[Third]].").unwrap();
    assert!(change.what.contains("Linked 1"), "{}", change.what);
    assert_eq!(text(&dir, "other"), "---\ntitle: Other\njumps:\n  - third\n---\nTied to [[Third]].\n");
    assert_eq!(text(&dir, "third"), "---\ntitle: Third\n---\n", "the other end isn't written");
}

#[test]
fn renames_rewrite_mentions() {
    let dir = folder("renames");
    fs::write(dir.join("thoughts/other.md"), "---\ntitle: Other\n---\nOn [[Macy]] and [[macy]], not `[[Macy]]`.\n").unwrap();
    fs::write(dir.join("thoughts/third.md"), "---\r\ntitle: Third\r\n---\r\n[[MACY]] here.\n").unwrap();
    let g = graph::load(&dir);
    let (other, third, macy) = (text(&dir, "other"), text(&dir, "third"), text(&dir, "macy"));
    let change = rename(&g, "macy", "Macy conferences").unwrap();
    assert_eq!(change.what, "Renamed to \"Macy conferences\"; [[Macy conferences]] written in 2 other thoughts");
    // `[[macy]]` is the id, so it keeps working and stays; code is left alone.
    assert_eq!(text(&dir, "other"), "---\ntitle: Other\n---\nOn [[Macy conferences]] and [[macy]], not `[[Macy]]`.\n");
    assert_eq!(text(&dir, "third"), "---\r\ntitle: Third\r\n---\r\n[[Macy conferences]] here.\n", "frontmatter byte for byte");
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    change.undo().unwrap();
    assert_eq!((text(&dir, "other"), text(&dir, "third"), text(&dir, "macy")), (other, third, macy), "one undo for all three");
}

#[test]
fn values_survive_quoting() {
    for value in ["plain", "\"quoted\"", "[looks like a list]", "- dash", "it's", "a: colon"] {
        let doc = Doc::parse(&format!("---\ntitle: {}\n---\n", quote(value))).unwrap();
        let line = &doc.fields[0].1[0];
        assert_eq!(unquote(line.split_once(':').unwrap().1), value, "{line}");
    }
}

#[test]
fn kinds_are_set_and_labels_follow() {
    let dir = library("kinds");
    let g = graph::load(&dir);
    // c has a label; a hunch can't keep it.
    let change = set_what(&g, "c", What::Hunch).unwrap();
    assert_eq!(change.what, "\"C\" is now a hunch; its label is gone, since a hunch claims nothing");
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nkind: hunch\n---\n");
    let g = graph::load(&dir);
    assert!(set_label(&g, "c", Label::Documented).unwrap_err().contains("make it a claim once it's sourced"));
    set_what(&g, "c", What::Claim).unwrap();
    let g = graph::load(&dir);
    set_label(&g, "c", Label::Documented).unwrap();
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nkind: claim\nlabel: DOCUMENTED\n---\n");
    let g = graph::load(&dir);
    let q = set_what(&g, "c", What::Question).unwrap();
    assert!(q.what.contains("an open question") && q.what.contains("label is gone"), "{}", q.what);
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nkind: question\nstate: open\n---\n");
    let g = graph::load(&dir);
    set_what(&g, "c", What::Work).unwrap();
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nkind: work\n---\n", "the state goes with the question");
    let g = graph::load(&dir);
    set_what(&g, "c", What::Position).unwrap();
    let g = graph::load(&dir);
    assert_eq!(g.get("c").unwrap().what, What::Position);
    assert_eq!(set_what(&g, "c", What::Thing).unwrap().what, "\"C\" is now a plain thing");
    assert_eq!(text(&dir, "c"), "---\ntitle: C\n---\n");
    assert!(set_what(&g, graph::ROOT, What::Claim).is_err(), "the README isn't a page");
    assert!(graph::load(&dir).problems.is_empty());
}

#[test]
fn stances_go_on_child_links_only() {
    let dir = library("stance");
    let g = graph::load(&dir);
    // Written in claim's parents list, seen from b (the parent).
    let change = set_stance(&g, "b", "claim", Stance::Against).unwrap();
    assert_eq!(change.what, "Link to \"Claim\" is now against");
    assert!(text(&dir, "claim").contains("  - b | against | agent: DOCUMENTED | 1\n"), "label and ticks kept");
    let g = graph::load(&dir);
    set_stance(&g, "claim", "c", Stance::For).unwrap();
    assert!(text(&dir, "claim").contains("  - c | for | DOCUMENTED\n"));
    let g = graph::load(&dir);
    assert_eq!(g.neighbours("claim").children[0].stance, Stance::For);
    set_stance(&g, "claim", "c", Stance::None).unwrap();
    assert!(text(&dir, "claim").contains("  - c | DOCUMENTED\n"));
    assert!(set_stance(&g, "claim", "long", Stance::For).unwrap_err().contains("child link only"));
    assert!(set_stance(&g, "b", "c", Stance::For).unwrap_err().contains("aren't linked"));
    assert!(graph::load(&dir).problems.is_empty());
}

#[test]
fn subjects_when_and_where() {
    let dir = library("subjects");
    let g = graph::load(&dir);
    let change = set_subjects(&g, "b", &["History".into(), "science".into(), "history".into()]).unwrap();
    assert_eq!(change.what, "\"B\" now has history, science");
    assert!(text(&dir, "b").contains("\nsubjects: [history, science]\n"));
    let g = graph::load(&dir);
    assert_eq!(g.get("claim").unwrap().subjects, ["history", "science"], "and claim, b's child, has them too");
    set_subjects(&g, "b", &[]).unwrap();
    assert!(!text(&dir, "b").contains("subjects"));
    assert!(set_subjects(&g, "b", &["two words".into()]).is_err());
    assert!(subject_word("a,b").is_err() && subject_word(" ").is_err());
    assert_eq!(subject_word(" Computer-Science ").unwrap(), "computer-science");

    let g = graph::load(&dir);
    set_when(&g, "b", "1946–1953").unwrap();
    assert_eq!(text(&dir, "b"), "---\ntitle: B\nwhen: 1946–1953\n---\n", "today's dates: line goes");
    let g = graph::load(&dir);
    set_place(&g, "b", "  New   York ").unwrap();
    assert_eq!(text(&dir, "b"), "---\ntitle: B\nwhen: 1946–1953\nwhere: New York\n---\n");
    let g = graph::load(&dir);
    assert_eq!((g.get("b").unwrap().dates.as_str(), g.get("b").unwrap().place.as_str()), ("1946–1953", "New York"));
    set_when(&g, "b", "").unwrap();
    set_place(&graph::load(&dir), "b", "").unwrap();
    assert_eq!(text(&dir, "b"), "---\ntitle: B\n---\n");
}

#[test]
fn user_confirms_and_accepts() {
    let dir = library("confirm");
    let g = graph::load(&dir);
    assert_eq!(g.review().len(), 3, "{:?}", g.review());
    let change = confirm_label(&g, "claim").unwrap();
    assert_eq!(change.what, "Confirmed \"Claim\" is DISPUTED");
    assert!(text(&dir, "claim").contains("\nlabel: DISPUTED\n"));
    let g = graph::load(&dir);
    assert!(confirm_label(&g, "claim").is_err(), "nothing left to confirm");
    assert!(confirm_label(&g, "c").is_err(), "user's own label");
    // A link label, confirmed from either end.
    confirm_link_label(&g, "b", "claim").unwrap();
    assert!(text(&dir, "claim").contains("  - b | for | DOCUMENTED | 1\n"));
    let g = graph::load(&dir);
    assert!(confirm_link_label(&g, "claim", "c").is_err());
    assert_eq!(g.review(), vec![("claim".to_string(), Some("long".to_string()))]);

    // the user's own label drops the agent's mark.
    let g = graph::load(&dir);
    set_link_label(&g, "claim", "long", Label::Disputed).unwrap();
    assert!(text(&dir, "claim").contains("  - long | DISPUTED\n"));

    // Accept clears every mark in the page at once.
    let dir = library("accept");
    let g = graph::load(&dir);
    let before = text(&dir, "claim");
    accept(&g, "claim").unwrap();
    let after = text(&dir, "claim");
    assert_eq!(after, before.replace("agent: ", "").replace("from: agent\n", ""), "comments and blank lines stay");
    let g = graph::load(&dir);
    assert!(g.review().is_empty() && !g.get("claim").unwrap().proposed);
    assert!(accept(&g, "claim").is_err());
    // the user's own label on claim drops its mark too.
    let dir = library("relabel");
    let g = graph::load(&dir);
    set_label(&g, "claim", Label::Documented).unwrap();
    assert!(text(&dir, "claim").contains("\nlabel: DOCUMENTED\n"));
}

#[test]
fn user_writes_long_pages() {
    let dir = library("long-user");
    let g = graph::load(&dir);
    let before = text(&dir, "long");
    let body = &before[body_start(&before).unwrap()..];
    let change = write_body(&g, "long", &body.replace("See", "Read"), Some(&before)).unwrap();
    assert_eq!(text(&dir, "long"), before.replace("See", "Read"));
    change.undo().unwrap();
    set_label(&g, "long", Label::Documented).unwrap();
    let g = graph::load(&dir);
    link(&g, "long", Role::Child, "c").unwrap();
    assert!(text(&dir, "long").contains("children:\n  - c\n"), "user links can go in the long page");
}

#[test]
fn agents_never_change_long_pages() {
    let dir = library("long-agent");
    for_review();
    let g = graph::load(&dir);
    let long = text(&dir, "long");
    assert!(set_body(&g, "long", "Gone.").unwrap_err().contains("long page"));
    assert!(set_label(&g, "long", Label::False).unwrap_err().contains("long page"));
    assert!(add_source(&g, "long", "x").is_err());
    assert!(rename(&g, "long", "New").is_err());
    assert!(set_what(&g, "long", What::Claim).is_err());
    assert!(set_subjects(&g, "long", &["history".into()]).is_err());
    // A link to a long page is written in the page at the other end.
    link(&g, "long", Role::Child, "c").unwrap();
    assert!(text(&dir, "c").contains("parents:\n  - long\n"));
    // The long page's own link line can't be taken out or labelled by an agent.
    let g = graph::load(&dir);
    assert!(unlink(&g, "b", "long").is_err(), "the jump is in long's text");
    // Renaming c would rewrite [[C]] in long's text: refused as a whole.
    fs::write(dir.join("pages/long.md"), long.replace("See", "See [[C]] and")).unwrap();
    let long = text(&dir, "long");
    let g = graph::load(&dir);
    assert!(rename(&g, "c", "C2").unwrap_err().contains("long page"));
    assert_eq!(text(&dir, "long"), long, "nothing written");
    assert_eq!(text(&dir, "c"), "---\ntitle: C\nlabel: DOCUMENTED\nparents:\n  - long\n---\n");
}

/// A fake agent run on `dir`, in the folder `run`: `steps` are the
/// agent's writes (on a thread of their own, so the test's stay the user's),
/// logged and copied the way `delve` does under an agent.
fn fake_run(dir: &Path, run: &Path, meta: serde_json::Value, steps: impl FnOnce(&Path) -> Vec<(Option<String>, Change)> + Send) {
    fake_run_as(dir, run, meta, None, steps)
}

/// `fake_run`, by a named model (as `DELVE_MODEL` would give it).
fn fake_run_as(dir: &Path, run: &Path, meta: serde_json::Value, model: Option<&str>, steps: impl FnOnce(&Path) -> Vec<(Option<String>, Change)> + Send) {
    let _ = fs::remove_dir_all(run);
    fs::create_dir_all(run).unwrap();
    fs::write(run.join("request.json"), meta.to_string()).unwrap();
    let changes = std::thread::scope(|s| {
        s.spawn(|| {
            for_review_as(model);
            steps(dir)
        })
        .join()
        .unwrap()
    });
    let mut log = String::new();
    for (added, change) in &changes {
        if let Some(id) = added {
            log.push_str(&format!("added\t{id}\n"));
        }
        for path in change.paths() {
            log.push_str(&format!("wrote\t{}\n", path.display()));
        }
        crate::agents::keep_copies(run, change.files());
    }
    fs::write(run.join("written.log"), log).unwrap();
    fs::write(run.join("exit"), "0").unwrap();
}

/// An Expand on B: two new children (one labelled, one jumping to the
/// long page), and a labelled jump written in the existing page C.
fn expand_b(dir: &Path, run: &Path) {
    expand_b_as(dir, run, None)
}

/// `expand_b`, by a named model.
fn expand_b_as(dir: &Path, run: &Path, model: Option<&str>) {
    let meta = serde_json::json!({ "request": "Expand \"B\"", "mode": "expand", "focus": "b", "focus_title": "B", "research": dir.to_path_buf(), "started": 1 });
    fake_run_as(dir, run, meta, model, |dir| {
        let mut out = Vec::new();
        let (kid, change) = add(dir, &graph::load(dir), "Kid", Some(("b", Role::Child)), true).unwrap();
        out.push((Some(kid.clone()), change));
        out.push((None, set_link_label(&graph::load(dir), &kid, "b", Label::Documented).unwrap()));
        out.push((None, set_label(&graph::load(dir), &kid, Label::Documented).unwrap()));
        let (two, change) = add(dir, &graph::load(dir), "Kid two", Some(("b", Role::Child)), true).unwrap();
        out.push((Some(two.clone()), change));
        out.push((None, link(&graph::load(dir), &two, Role::Jump, "long").unwrap()));
        out.push((None, link(&graph::load(dir), "c", Role::Jump, "b").unwrap()));
        out.push((None, set_link_label(&graph::load(dir), "c", "b", Label::Disputed).unwrap()));
        out
    });
}

#[test]
fn a_runs_record_comes_from_its_folder() {
    let dir = library("record");
    let run = dir.with_extension("run");
    expand_b(&dir, &run);
    let r = crate::agents::record(&run, &dir).unwrap();
    assert_eq!((r.mode.clone(), r.focus.as_str(), r.running), (RunMode::Expand, "b", false));
    assert_eq!(r.pages, ["kid", "kid-two"]);
    assert_eq!(r.changed, ["c"]);
    let links: Vec<(&str, Role, &str)> = r.links.iter().map(|l| (l.page.as_str(), l.role, l.other.as_str())).collect();
    assert_eq!(links, [("kid", Role::Parent, "b"), ("kid-two", Role::Parent, "b"), ("kid-two", Role::Jump, "long"), ("c", Role::Jump, "b")]);
    let labels: Vec<(&str, Option<&str>, Label, bool)> = r.labels.iter().map(|l| (l.page.as_str(), l.other.as_deref(), l.label, l.waiting)).collect();
    assert_eq!(labels, [("kid", None, Label::Documented, true), ("kid", Some("b"), Label::Documented, true), ("c", Some("b"), Label::Disputed, true)]);
    assert_eq!(r.summary(), "This Expand added 2 pages, changed 1 page already there, 3 labels waiting");
    assert!(r.files.iter().all(|f| f.now == crate::agents::FileNow::Stands));
    // Confirmed by hand since: no longer waiting.
    confirm_label(&graph::load(&dir), "kid").unwrap();
    let r = crate::agents::record(&run, &dir).unwrap();
    assert_eq!(r.waiting(), 2);
    assert!(r.summary().ends_with("2 labels waiting, 1 changed since"), "{}", r.summary());
    // Through `Agents`, by name; a path isn't a run.
    let agents = crate::agents::Agents::new(run.parent().unwrap().to_path_buf(), dir.to_path_buf());
    assert_eq!(agents.record(run.file_name().unwrap().to_str().unwrap()).unwrap().pages.len(), 2);
    assert!(agents.record("../x").is_err() && agents.record("no-such-run").is_err());
    let _ = fs::remove_dir_all(&run);
}

#[test]
fn keep_all_confirms_one_runs_labels_and_pages() {
    let dir = library("keep");
    let run = dir.with_extension("run");
    let (readme, long, claim) = (fs::read_to_string(dir.join("README.md")).unwrap(), text(&dir, "long"), text(&dir, "claim"));
    expand_b(&dir, &run);
    let c_after = text(&dir, "c");
    // the user changes one of its pages after the run: that one is left alone.
    link(&graph::load(&dir), "kid-two", Role::Jump, "c").unwrap();
    let two = text(&dir, "kid-two");
    let r = crate::agents::record(&run, &dir).unwrap();
    let change = keep_run(&dir, &graph::load(&dir), &r).unwrap();
    assert_eq!(change.what, "Kept the Expand on \"B\": 1 page accepted, 3 labels confirmed; left alone: \"Kid two\" (changed since)");
    let kid = text(&dir, "kid");
    assert!(!kid.contains("from: agent") && kid.contains("\nlabel: DOCUMENTED\n") && kid.contains("  - b | DOCUMENTED\n"), "{kid}");
    assert!(text(&dir, "c").contains("  - b | DISPUTED\n"));
    assert_eq!(text(&dir, "kid-two"), two, "changed since: untouched");
    assert_eq!(text(&dir, "claim"), claim, "another run's agent labels stay");
    assert_eq!((fs::read_to_string(dir.join("README.md")).unwrap(), text(&dir, "long")), (readme, long));
    assert!(graph::load(&dir).review().iter().all(|(page, _)| page == "claim"));
    // One undo step.
    change.undo().unwrap();
    assert_eq!(text(&dir, "c"), c_after);
    assert!(text(&dir, "kid").contains("from: agent"));
    // Nothing left to keep says so.
    let r = crate::agents::record(&run, &dir).unwrap();
    keep_run(&dir, &graph::load(&dir), &r).unwrap();
    let r = crate::agents::record(&run, &dir).unwrap();
    assert!(keep_run(&dir, &graph::load(&dir), &r).unwrap_err().starts_with("nothing from the Expand on \"B\" is waiting"));
    let _ = fs::remove_dir_all(&run);
}

#[test]
fn put_back_all_undoes_one_run() {
    let dir = library("putback");
    let run = dir.with_extension("run");
    let (readme, long, c_before, b_before) = (fs::read_to_string(dir.join("README.md")).unwrap(), text(&dir, "long"), text(&dir, "c"), text(&dir, "b"));
    expand_b(&dir, &run);
    let after: Vec<(String, String)> = ["kid", "kid-two", "c"].iter().map(|id| (id.to_string(), text(&dir, id))).collect();
    let r = crate::agents::record(&run, &dir).unwrap();
    let change = put_back_run(&dir, &graph::load(&dir), &r).unwrap();
    assert_eq!(change.what, "Put back the Expand on \"B\": archived 2 pages it made, put back 1 page it changed");
    assert_eq!(text(&dir, "c"), c_before, "C as it was before the run");
    assert_eq!(text(&dir, "b"), b_before);
    assert!(!graph::pages_dir(&dir).join("kid.md").exists() && dir.join("archives/kid.md").exists() && dir.join("archives/kid-two.md").exists());
    assert_eq!((fs::read_to_string(dir.join("README.md")).unwrap(), text(&dir, "long")), (readme.clone(), long.clone()));
    let g = graph::load(&dir);
    assert!(g.get("kid").is_none() && g.problems.is_empty(), "{:?}", g.problems);
    // One undo step brings it all back.
    change.undo().unwrap();
    for (id, was) in &after {
        assert_eq!(&text(&dir, id), was);
    }
    assert!(!dir.join("archives/kid.md").exists());
    // the user links Kid two to Kid after the run: Kid two is left alone,
    // and so is Kid, which it now links to.
    link(&graph::load(&dir), "kid-two", Role::Jump, "kid").unwrap();
    let r = crate::agents::record(&run, &dir).unwrap();
    let change = put_back_run(&dir, &graph::load(&dir), &r).unwrap();
    assert_eq!(change.what, "Put back the Expand on \"B\": put back 1 page it changed; left alone: \"Kid two\" (changed since), \"Kid\" (\"Kid two\" links to it now)");
    assert!(graph::pages_dir(&dir).join("kid.md").exists() && graph::load(&dir).problems.is_empty());
    assert_eq!(text(&dir, "c"), c_before);
    assert_eq!((fs::read_to_string(dir.join("README.md")).unwrap(), text(&dir, "long")), (readme, long));
    let _ = fs::remove_dir_all(&run);
}

#[test]
fn a_page_someone_else_wrote_during_the_run_is_left_alone() {
    let dir = library("gap");
    let run = dir.with_extension("run");
    let meta = serde_json::json!({ "request": "Expand \"B\"", "mode": "expand", "focus": "b", "focus_title": "B", "research": dir.to_path_buf(), "started": 1 });
    fake_run(&dir, &run, meta, |dir| {
        let mut out = Vec::new();
        out.push((None, link(&graph::load(dir), "c", Role::Jump, "b").unwrap()));
        // the user (or another agent) writes C while the run is going.
        let path = graph::pages_dir(dir).join("c.md");
        let mid = fs::read_to_string(&path).unwrap() + "\nUser's line, written during the run.\n";
        fs::write(&path, mid).unwrap();
        out.push((None, set_link_label(&graph::load(dir), "c", "b", Label::Disputed).unwrap()));
        out
    });
    let c_now = text(&dir, "c");
    assert!(c_now.contains("User's line"));
    let r = crate::agents::record(&run, &dir).unwrap();
    assert!(r.files.iter().all(|f| f.now == crate::agents::FileNow::During));
    assert!(r.summary().contains("1 also written by someone else during the run") && !r.summary().contains("changed since"), "{}", r.summary());
    let refused = put_back_run(&dir, &graph::load(&dir), &r);
    assert!(refused.as_ref().map(|c| c.what.contains("changed during the run")).unwrap_or_else(|e| e.contains("changed during the run")), "{refused:?}");
    assert_eq!(text(&dir, "c"), c_now, "User's line survives");
    let kept = keep_run(&dir, &graph::load(&dir), &r);
    assert!(kept.as_ref().map(|c| c.what.contains("changed during the run")).unwrap_or_else(|e| e.contains("changed during the run") || e.starts_with("nothing")), "{kept:?}");
    assert_eq!(text(&dir, "c"), c_now);
    let _ = fs::remove_dir_all(&run);
}

#[test]
fn keeping_and_putting_back_are_user_only() {
    let dir = library("user-only");
    let run = dir.with_extension("run");
    expand_b(&dir, &run);
    let r = crate::agents::record(&run, &dir).unwrap();
    let refused = std::thread::scope(|s| {
        s.spawn(|| {
            for_review();
            let g = graph::load(&dir);
            (keep_run(&dir, &g, &r).unwrap_err(), put_back_run(&dir, &g, &r).unwrap_err())
        })
        .join()
        .unwrap()
    });
    assert!(refused.0.contains("user-only") && refused.1.contains("user-only"), "{refused:?}");
    let running = Record { running: true, ..r.clone() };
    assert!(keep_run(&dir, &graph::load(&dir), &running).unwrap_err().contains("still running"));
    assert!(put_back_run(&dir, &graph::load(&dir), &running).unwrap_err().contains("still running"));
    assert!(text(&dir, "kid").contains("from: agent"), "nothing written");
    let _ = fs::remove_dir_all(&run);
}

// ---- merge proposals (a mark, nothing more, until the user confirms) ----

/// A library for merges: DROP (an agent's) and KEEP under a topic,
/// with a shared source, a shared child (labelled differently), a jump
/// to KEEP itself, its own child and jump citing its sources, and a
/// page elsewhere that links DROP.
fn merge_library(name: &str) -> crate::testdir::TestDir {
    let dir = crate::testdir::TestDir::new(&format!("merge-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    let pages = [
        ("topic", "---\ntitle: Topic\nparents:\n  - library\nchildren:\n  - drop\n  - keep\n---\n"),
        ("keep", "---\ntitle: Keep\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - Keep's own book, p. 1\n  - The shared record, 1950\nchildren:\n  - shared-kid | DOCUMENTED | 2\n---\nKeep's text.\n"),
        (
            "drop",
            "---\ntitle: Drop\nkind: claim\nlabel: agent: DOCUMENTED\nfrom: agent\nsources:\n  - The shared record, 1950\n  - Drop's own paper, 2001\nparents:\n  - topic\nchildren:\n  - shared-kid | agent: FALSE | 1\n  - own-kid | DOCUMENTED | 2\njumps:\n  - keep | DISPUTED\n  - far | 1, 2\n---\nDrop's text.\n",
        ),
        ("shared-kid", "---\ntitle: Shared kid\n---\n"),
        ("own-kid", "---\ntitle: Own kid\n---\n"),
        ("far", "---\ntitle: Far\n---\n"),
        ("elsewhere", "---\ntitle: Elsewhere\njumps:\n  - drop | DISPUTED\n---\n"),
        ("long", "---\ntitle: Long\nlong: true\n---\n# Long\n\nText.\n"),
    ];
    for (id, text) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

fn all_pages(dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = fs::read_dir(dir.join("pages")).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read_to_string(e.path()).unwrap())).collect();
    out.sort();
    out
}

#[test]
fn a_merge_mark_alone_changes_nothing_else() {
    let dir = merge_library("mark");
    let before = all_pages(&dir);
    for_review_as(Some("claude/claude-opus-5-5"));
    let change = propose_merge(&graph::load(&dir), "drop", "keep").unwrap();
    assert_eq!(change.paths(), [dir.join("pages/drop.md")], "one file");
    let after = all_pages(&dir);
    for ((name, old), (_, new)) in before.iter().zip(&after) {
        if name == "drop.md" {
            assert_eq!(new.replace("merge: agent claude/claude-opus-5-5: keep\n", ""), *old, "only the mark line");
            assert!(new.contains("merge: agent claude/claude-opus-5-5: keep\n"), "{new}");
        } else {
            assert_eq!(new, old, "{name} untouched");
        }
    }
    let g = graph::load(&dir);
    let mark = graph::MergeMark { keep: "keep".into(), by_agent: true, model: Some("claude/claude-opus-5-5".into()) };
    assert_eq!(g.merges(), [("drop".to_string(), mark)]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_merge_mark_without_a_model_reads_agent_colon() {
    let dir = merge_library("plain-mark");
    for_review_as(None);
    propose_merge(&graph::load(&dir), "drop", "keep").unwrap();
    assert!(text(&dir, "drop").contains("merge: agent: keep\n"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn merge_marks_are_refused_where_they_make_no_sense() {
    let dir = merge_library("refused");
    for_review_as(None);
    let g = graph::load(&dir);
    let refused = |drop: &str, keep: &str| propose_merge(&g, drop, keep).unwrap_err();
    assert!(refused(graph::ROOT, "keep").contains("root"), "the root");
    assert!(refused("topic", "keep").contains("topic"), "a topic");
    assert!(refused("long", "keep").contains("long"), "a long page");
    assert!(refused("keep", "keep").contains("itself"), "DROP = KEEP");
    assert!(refused("nope", "keep").contains("no page 'nope'"), "a missing DROP");
    assert!(refused("drop", "nope").contains("no page 'nope'"), "a missing KEEP");
    assert!(refused("drop", graph::ROOT).contains("root"), "into the root");
    assert!(refused("drop", "long").contains("long"), "into a long page: its sources live in its text");
    let before = all_pages(&dir);
    propose_merge(&g, "drop", "keep").unwrap();
    assert!(propose_merge(&graph::load(&dir), "drop", "far").unwrap_err().contains("already"), "a second mark");
    assert_eq!(all_pages(&dir).iter().filter(|(n, _)| n != "drop.md").count(), before.len() - 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn confirming_a_merge_moves_sources_and_links_and_archives_drop() {
    let dir = merge_library("confirm");
    for_review_as(None);
    propose_merge(&graph::load(&dir), "drop", "keep").unwrap();
    // the user confirms: his write, not an agent's.
    FOR_REVIEW.set(false);
    let before = all_pages(&dir);
    let change = confirm_merge(&dir, &graph::load(&dir), "drop").unwrap();
    let keep = text(&dir, "keep");
    // Sources: the shared one once, DROP's own added after KEEP's.
    assert!(keep.contains("sources:\n  - Keep's own book, p. 1\n  - The shared record, 1950\n  - Drop's own paper, 2001\n"), "{keep}");
    // Links: renumbered (DROP's 1 is KEEP's 2, its 2 is KEEP's 3).
    assert!(keep.contains("  - own-kid | DOCUMENTED | 3\n"), "{keep}");
    assert!(keep.contains("jumps:\n  - far | 2, 3\n"), "{keep}");
    assert!(keep.contains("parents:\n  - topic\n") || !keep.contains("parents:"), "{keep}");
    // A link to KEEP itself drops.
    assert!(!keep.contains("  - keep"), "{keep}");
    // DROP is archived, the way the user's archive does it.
    assert!(!dir.join("pages/drop.md").exists());
    assert_eq!(fs::read_to_string(dir.join("archives/drop.md")).unwrap(), before.iter().find(|(n, _)| n == "drop.md").unwrap().1);
    // Links to DROP elsewhere now go to KEEP; one already there drops.
    assert_eq!(text(&dir, "elsewhere"), "---\ntitle: Elsewhere\njumps:\n  - keep | DISPUTED\n---\n");
    assert_eq!(text(&dir, "topic"), "---\ntitle: Topic\nparents:\n  - library\nchildren:\n  - keep\n---\n");
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert!(g.merges().is_empty());
    // One undo step puts it all back.
    change.undo().unwrap();
    assert_eq!(all_pages(&dir), before);
    assert!(!dir.join("archives/drop.md").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_link_keep_already_has_keeps_keeps_label() {
    let dir = merge_library("shared");
    for_review_as(None);
    propose_merge(&graph::load(&dir), "drop", "keep").unwrap();
    FOR_REVIEW.set(false);
    confirm_merge(&dir, &graph::load(&dir), "drop").unwrap();
    let keep = text(&dir, "keep");
    assert!(keep.contains("  - shared-kid | DOCUMENTED | 2\n"), "{keep}");
    assert_eq!(keep.matches("shared-kid").count(), 1, "{keep}");
    assert!(!keep.contains("FALSE"), "DROP's label for it doesn't come: {keep}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn marks_and_names_that_point_at_drop_follow_it_to_keep() {
    let dir = merge_library("chain");
    fs::write(dir.join("pages/third.md"), "---\ntitle: Third\nkind: claim\n---\nSee [[Drop]] and [[drop]], not `[[Drop]]`.\n").unwrap();
    for_review_as(Some("m/one"));
    propose_merge(&graph::load(&dir), "drop", "keep").unwrap();
    propose_merge(&graph::load(&dir), "third", "drop").unwrap();
    // The other way round would be a loop.
    assert!(propose_merge(&graph::load(&dir), "keep", "drop").unwrap_err().contains("already marked"));
    FOR_REVIEW.set(false);
    let before = all_pages(&dir);
    let change = confirm_merge(&dir, &graph::load(&dir), "drop").unwrap();
    let third = text(&dir, "third");
    assert!(third.contains("merge: agent m/one: keep\n"), "the mark into DROP now names KEEP: {third}");
    assert!(third.contains("See [[Keep]] and [[Keep]], not `[[Drop]]`."), "{third}");
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    assert_eq!(g.merges().len(), 1, "still in the review list");
    change.undo().unwrap();
    assert_eq!(all_pages(&dir), before);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_same_title_pair_keeps_names_readable_and_long_pages_free() {
    // DROP's id sorts first, so "Wiener" resolves to it while both are here.
    let dir = merge_library("same-title");
    fs::write(dir.join("pages/a-wiener.md"), "---\ntitle: Wiener\nkind: claim\nfrom: agent\n---\n").unwrap();
    fs::write(dir.join("pages/wiener.md"), "---\ntitle: Wiener\nkind: claim\n---\n").unwrap();
    fs::write(dir.join("pages/long.md"), "---\ntitle: Long\nlong: true\n---\n# Long\n\nSee [[Wiener]].\n").unwrap();
    fs::write(dir.join("pages/third.md"), "---\ntitle: Third\n---\nOn [[Wiener]] and [[a-wiener]].\n").unwrap();
    for_review_as(None);
    propose_merge(&graph::load(&dir), "a-wiener", "wiener").unwrap();
    FOR_REVIEW.set(false);
    let long = text(&dir, "long");
    confirm_merge(&dir, &graph::load(&dir), "a-wiener").expect("[[Wiener]] in the long page will name KEEP by itself");
    assert_eq!(text(&dir, "long"), long, "untouched");
    assert_eq!(text(&dir, "third"), "---\ntitle: Third\n---\nOn [[Wiener]] and [[Wiener]].\n", "the title, not the id");
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn keeps_own_mark_into_drop_goes_with_the_merge() {
    let dir = merge_library("mutual");
    // Written by hand (two runs at once): propose_merge refuses the
    // second of a pair.
    for_review_as(None);
    propose_merge(&graph::load(&dir), "drop", "keep").unwrap();
    let keep = text(&dir, "keep").replace("label: DOCUMENTED\n", "label: DOCUMENTED\nmerge: agent: drop\n");
    fs::write(dir.join("pages/keep.md"), keep).unwrap();
    FOR_REVIEW.set(false);
    confirm_merge(&dir, &graph::load(&dir), "drop").unwrap();
    assert!(!text(&dir, "keep").contains("merge:"));
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_long_page_linking_drop_in_its_text_holds_the_merge() {
    for (name, text_link) in [("md", "See [it](drop.md)."), ("wiki", "See [[Drop]].")] {
        let dir = merge_library(&format!("long-{name}"));
        fs::write(dir.join("pages/long.md"), format!("---\ntitle: Long\nlong: true\n---\n# Long\n\n{text_link}\n")).unwrap();
        for_review_as(None);
        propose_merge(&graph::load(&dir), "drop", "keep").unwrap();
        FOR_REVIEW.set(false);
        let before = all_pages(&dir);
        let refused = confirm_merge(&dir, &graph::load(&dir), "drop").unwrap_err();
        assert!(refused.contains("\"Long\" (a long page)") && refused.contains("by hand"), "{refused}");
        assert_eq!(all_pages(&dir), before, "nothing written");
        let _ = fs::remove_dir_all(&dir);
    }
}

#[test]
fn confirming_needs_a_mark_and_is_user_only() {
    let dir = merge_library("unmarked");
    FOR_REVIEW.set(false);
    assert!(confirm_merge(&dir, &graph::load(&dir), "drop").unwrap_err().contains("no merge mark"));
    for_review_as(None);
    propose_merge(&graph::load(&dir), "drop", "keep").unwrap();
    assert!(confirm_merge(&dir, &graph::load(&dir), "drop").unwrap_err().contains("user-only"), "never an agent's");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn taking_a_merge_mark_away_removes_only_the_mark() {
    let dir = merge_library("remove");
    let before = all_pages(&dir);
    for_review_as(None);
    propose_merge(&graph::load(&dir), "drop", "keep").unwrap();
    FOR_REVIEW.set(false);
    let change = remove_merge(&graph::load(&dir), "drop").unwrap();
    assert_eq!(all_pages(&dir), before);
    assert!(remove_merge(&graph::load(&dir), "drop").unwrap_err().contains("no merge mark"));
    change.undo().unwrap();
    assert!(text(&dir, "drop").contains("merge: agent: keep\n"));
    let _ = fs::remove_dir_all(&dir);
}

/// Refactor 3d: `write` is a folder, `write/mod.rs` re-exports, and no
/// file in it but the tests holds more than 900 lines of code (its
/// in-file test module, if any, not counted).
#[test]
fn write_is_split_into_files_of_at_most_900_lines() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(!root.join("src/write.rs").exists(), "src/write.rs moves to src/write/mod.rs");
    assert!(root.join("src/write/mod.rs").exists(), "src/write/mod.rs re-exports the module");
    let mut seen = 0;
    // The shared walk and cut (`source_tree`): code past the last inline
    // test block still counts, and a blanked block doesn't.
    for rel in crate::source_tree::rust_files(&["src/write"]) {
        if crate::source_tree::is_test_file(&rel) {
            continue;
        }
        let code = crate::source_tree::code_before_tests(&crate::source_tree::read_in(root, &rel));
        let lines = code.trim_end().lines().count();
        assert!(lines <= 900, "{rel} has {lines} lines of code; at most 900");
        seen += 1;
    }
    assert!(seen >= 4, "mod.rs, doc.rs, ops.rs and runs.rs: {seen} files");
}

/// Refactor 3d: every public name of `delve::write` before the split is
/// still there, at the same path (a missing one fails to compile).
#[test]
fn the_public_api_keeps_its_paths() {
    #[allow(unused_imports)]
    use crate::write::{
        accept, add, add_source, archive, body_start, by_agent, carrier_word, check_link, confirm_label, confirm_link_label, confirm_merge, fields, for_review, for_review_as, keep_run, likely_same, link, link_id, link_influence,
        mark_stray_fine, only_kept_since, propose_merge, put_back, put_back_page, put_back_run, quote, remove_merge, rename, role_between, same_source, save, set_body, set_label, set_link_label, set_link_sources, set_place,
        set_question, set_stance, set_subjects, set_what, set_when, set_work, shared_sources, subject_word, taken_here, taken_words, unlink, unquote, write_body, BodyError, Change, Doc, Fields, Influence, Role, WORK_KEYS,
    };
}

/// Step 7.5g: a person `p` with other names, a page `q`, a page whose title
/// holds a name ("Bernays posters"), a centre the add box is on, and a
/// page `p` is already a child of.
fn aka_library(name: &str) -> crate::testdir::TestDir {
    let dir = crate::testdir::TestDir::new(&format!("aka-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/p.md"), "---\ntitle: Edward Bernays\naka: Eddie Bernays, Bernays, Propaganda\nkind: person\n---\n").unwrap();
    fs::write(dir.join("pages/q.md"), "---\ntitle: Propaganda\n---\n").unwrap();
    fs::write(dir.join("pages/posters.md"), "---\ntitle: Bernays posters\n---\n").unwrap();
    fs::write(dir.join("pages/centre.md"), "---\ntitle: Public relations\n---\n").unwrap();
    fs::write(dir.join("pages/linked.md"), "---\ntitle: Spin\nchildren:\n  - p\n---\n").unwrap();
    dir
}

/// Step 7.5g: the add box's likely duplicate reads `aka:` names too.
#[test]
fn likely_same_matches_an_aka_name() {
    let dir = aka_library("likely");
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    let same = |name: &str| likely_same(&g, "centre", name).map(|t| t.id.clone());
    assert_eq!(same("Eddie Bernays").as_deref(), Some("p"), "an exact aka name, no title match");
    assert_eq!(same("eddie  BERNAYS").as_deref(), Some("p"), "case and spacing don't count");
    assert_eq!(same("Bernays").as_deref(), Some("p"), "an exact aka makes it close, though other titles hold the name");
    assert_eq!(same("Propaganda").as_deref(), Some("q"), "an exact title wins over an aka name");
    assert_eq!(same("Eddie"), None, "part of an aka name isn't close");
    assert_eq!(likely_same(&g, "linked", "Eddie Bernays").map(|t| t.id.clone()), None, "already linked there");
}

/// Step 7.5g: a page linked here under another name is taken, in the
/// existing words.
#[test]
fn taken_here_matches_an_aka_name() {
    let dir = aka_library("taken");
    let g = graph::load(&dir);
    assert_eq!(taken_here(&g, "linked", "Eddie Bernays").as_deref(), Some("\"Edward Bernays\" is already a child here"));
    assert_eq!(taken_here(&g, "linked", " eddie   bernays ").as_deref(), Some("\"Edward Bernays\" is already a child here"), "case and spacing don't count");
    assert_eq!(taken_here(&g, "p", "Eddie Bernays").as_deref(), Some("\"Edward Bernays\" is the thought you're on"));
    assert_eq!(taken_here(&g, "centre", "Eddie Bernays"), None, "not linked to the centre");
    assert_eq!(taken_here(&g, "linked", "Eddie"), None, "part of a name isn't taken");
}

/// 7.6a test 8: `settles:` goes right after `stops:` (`ORDER`), before a
/// work's fields, whichever is written first.
#[test]
fn settles_is_written_right_after_stops() {
    let mut doc = Doc::parse("---\ntitle: C?\nkind: question\nwhere: Rome\nstops: here\nformat: book\nparents:\n  - q | crux\n---\n").unwrap();
    doc.set_value("settles", Some("a dated record"));
    assert_eq!(doc.render(), "---\ntitle: C?\nkind: question\nwhere: Rome\nstops: here\nsettles: a dated record\nformat: book\nparents:\n  - q | crux\n---\n");
    let mut doc = Doc::parse("---\ntitle: C?\nwhere: Rome\nformat: book\n---\n").unwrap();
    doc.set_value("settles", Some("x"));
    doc.set_value("stops", Some("y"));
    assert_eq!(doc.render(), "---\ntitle: C?\nwhere: Rome\nstops: y\nsettles: x\nformat: book\n---\n");
}
