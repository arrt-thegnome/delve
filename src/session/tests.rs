use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::*;
use crate::api_tests::{agent_run, demo_copy, DUST, MAMMALS, QUESTION};
use crate::config;
use crate::graph::{self, Known, Label, Push, Question, Stance, What};
use crate::testdir::TestDir;
use crate::{agents, clock, cost, debrief, health, lineage, meanwhile, models, navigator, review, sync, timeline, wiki, write, Found, Linked, PageStatus, PageView, Provenance};

fn write_page(dir: &Path, id: &str, content: &str) {
    let pages = dir.join("pages");
    fs::create_dir_all(&pages).unwrap();
    fs::write(pages.join(format!("{id}.md")), content).unwrap();
}

/// Test 1: Every headless view-model and API type serializes cleanly via
/// `serde_json::to_value` (including under `--no-default-features`).
#[test]
fn headless_types_serialize_cleanly() {
    let dir = demo_copy("serde-all");
    let runs = TestDir::new("serde-runs");
    let before = "---\ntitle: Mammals recovered within a million years\nkind: claim\n---\n";
    agent_run(&dir, &runs, DUST, (MAMMALS, before));
    // Give the run a clean exit so Card + Record + Debrief all populate.
    let run_dir = runs.join("1795000000");
    fs::write(run_dir.join("exit"), "0\n").unwrap();

    let session = Session::open_with_agents(&dir, &runs);

    let found = Found { id: QUESTION.into(), title: "What killed the dinosaurs?".into() };
    assert!(serde_json::to_value(&found).unwrap().is_object());

    let page: PageView = session.page(QUESTION).unwrap();
    let page_json = serde_json::to_value(&page).unwrap();
    assert!(page_json.get("where").is_some(), "where_place serializes as 'where': {page_json}");
    assert!(page_json.get("where_place").is_none());

    let linked: &Linked = &page.children[0];
    assert!(serde_json::to_value(linked).unwrap().is_object());

    let statuses: Vec<PageStatus> = session.pages_status(&[QUESTION, "missing"]);
    assert_eq!(serde_json::to_value(&statuses).unwrap().as_array().unwrap().len(), 2);

    let prov_human = serde_json::to_value(Provenance::Human).unwrap();
    assert_eq!(prov_human["kind"], "human");
    let prov_agent = serde_json::to_value(Provenance::Agent { model: Some("claude/claude-opus-5-5".into()) }).unwrap();
    assert_eq!(prov_agent["kind"], "agent");
    assert_eq!(prov_agent["model"], "claude/claude-opus-5-5");
    let prov_peer = serde_json::to_value(Provenance::Peer { handle: "alice".into() }).unwrap();
    assert_eq!(prov_peer["kind"], "peer");
    assert_eq!(prov_peer["handle"], "alice");

    let piece = wiki::Piece { text: "Dinosaurs".into(), page: Some(QUESTION.into()), url: None };
    let piece_json = serde_json::to_value(&piece).unwrap();
    assert_eq!(piece_json, serde_json::json!({ "text": "Dinosaurs", "page": QUESTION }));

    let rows: Vec<review::ReviewRow> = session.review_rows();
    assert!(!rows.is_empty());
    assert!(serde_json::to_value(&rows).unwrap().is_array());

    let h: health::Health = session.health();
    assert!(serde_json::to_value(&h).unwrap().is_object());

    // Build timeline/meanwhile/lineage on their built-in fixture libraries.
    let tl_dir = TestDir::unmade("serde-tl");
    timeline::write_fixture(&tl_dir).unwrap();
    let tl_session = Session::open(&tl_dir);
    let tl: timeline::Timeline = tl_session.timeline("q").unwrap();
    assert!(serde_json::to_value(&tl).unwrap().is_object());
    let mw: meanwhile::Meanwhile = tl_session.meanwhile("q").unwrap();
    assert!(serde_json::to_value(&mw).unwrap().is_object());

    let lin_dir = TestDir::unmade("serde-lin");
    lineage::write_fixture(&lin_dir).unwrap();
    let lin_session = Session::open(&lin_dir);
    let lin: lineage::Lineage = lin_session.lineage("prop").unwrap();
    assert!(serde_json::to_value(&lin).unwrap().is_object());

    let cards: Vec<agents::Card> = session.runs();
    assert!(!cards.is_empty());
    assert!(serde_json::to_value(&cards[0]).unwrap().is_object());

    let rec: agents::Record = session.agents().record("1795000000").unwrap();
    assert!(serde_json::to_value(&rec).unwrap().is_object());

    let deb: debrief::Debrief = session.debrief("1795000000").unwrap();
    assert!(serde_json::to_value(&deb).unwrap().is_object());

    let ev = models::Event::Done { model: "claude/claude-sonnet-5-5".into() };
    assert!(serde_json::to_value(&ev).unwrap().is_object());

    let act = navigator::Action::Go(QUESTION.into());
    assert!(serde_json::to_value(&act).unwrap().is_object());

    let usage = cost::Usage { input: 10, output: 20, cache_read: 0, cache_write: 0, cost: Some(0.01) };
    assert!(serde_json::to_value(usage).unwrap().is_object());

    let events = [
        LibraryEvent::LabelConfirmed { id: MAMMALS.into(), other: None, label: Label::Documented },
        LibraryEvent::PageUpdated { id: QUESTION.into(), title: "What killed the dinosaurs?".into(), removed: false },
        LibraryEvent::RunFinished { run_id: "1795000000".into(), state: agents::State::Done, added: vec![DUST.into()] },
        LibraryEvent::SyncStatus { outcome: sync::Outcome { committed: true, pulled: false, problem: None, left: Vec::new(), files: None, trashed: Vec::new() } },
    ];
    let types: Vec<String> = events
        .iter()
        .map(|e| serde_json::to_value(e).unwrap()["type"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(types, ["label.confirmed", "page.updated", "run.finished", "sync.status"]);
}

/// Test 2: Enriched `PageView`, `Linked`, and `Provenance` fields populate
/// without breaking existing field values.
#[test]
fn enriched_page_view_linked_and_provenance() {
    let dir = TestDir::new("enriched-page");
    fs::write(dir.join("README.md"), "# Research\n").unwrap();

    write_page(
        &dir,
        "topic-a",
        "---\ntitle: Topic A\nsubjects: [history]\n---\n",
    );
    write_page(
        &dir,
        "root-hub",
        "---\ntitle: Root Hub\nkind: group\nwhen: 1920\nwhere: London\nstops: Archives stop here\nsubjects: [politics]\nparents:\n  - topic-a\n---\nEarly hub.\n",
    );
    write_page(
        &dir,
        "target-claim",
        "---\ntitle: Target Claim\nkind: claim\nlabel: agent claude/claude-opus-5-5: DOCUMENTED\nfrom: agent\nmodel: claude/claude-opus-5-5\nwhen: 1950\nwhere: New York\nsubjects: [science]\nsources:\n  - Primary source (read: full)\n  - Secondary source (read: excerpts)\nparents:\n  - root-hub | influence | own-words | via book | pushed | DOCUMENTED | 1\n---\nSee [[Root Hub]] and [[Missing Page]] at https://example.org/doc.\n",
    );
    write_page(
        &dir,
        "child-group",
        "---\ntitle: Child Group\nkind: group\nwhere: Paris\nsources:\n  - Grant ledger (read: full)\nparents:\n  - root-hub | funds | steers | when 1930-1940 | agent codex/gpt-5.5: DISPUTED | 1\n---\n",
    );
    write_page(
        &dir,
        "a-work",
        "---\ntitle: A Work\nkind: work\nformat: book\nby: Ada\nlink: https://example.org/book\n---\n",
    );
    write_page(
        &dir,
        "a-list",
        "---\ntitle: Reading List\nlong: true\nlist: true\n---\n",
    );
    write_page(
        &dir,
        "a-question",
        "---\ntitle: Open Question\nkind: question\nstate: open\nchildren:\n  - target-claim | for | DOCUMENTED\n---\n",
    );

    let lib = Library::open(&dir);

    let hub = lib.page("root-hub").unwrap();
    assert_eq!(hub.when, "1920");
    assert_eq!(hub.where_place, "London");
    assert_eq!(hub.stops, "Archives stop here");
    assert_eq!(hub.own_subjects, vec!["politics"]);
    assert!(hub.subjects.contains(&"history".to_string()) && hub.subjects.contains(&"politics".to_string()));
    assert_eq!(hub.provenance, Provenance::Human);
    assert_eq!(hub.label_raw, Label::None);
    assert_eq!(hub.label_provenance, None);
    let hub_json = serde_json::to_value(&hub).unwrap();
    assert_eq!(hub_json["where"], "London");

    let claim = lib.page("target-claim").unwrap();
    assert_eq!(claim.label.as_deref(), Some("agent says DOCUMENTED"));
    assert_eq!(claim.label_raw, Label::Documented);
    assert_eq!(claim.from_agent.as_deref(), Some("from an agent"));
    assert_eq!(claim.provenance, Provenance::Agent { model: Some("claude/claude-opus-5-5".into()) });
    assert_eq!(claim.label_provenance, Some(Provenance::Agent { model: Some("claude/claude-opus-5-5".into()) }));
    assert_eq!(claim.when, "1950");
    assert_eq!(claim.where_place, "New York");
    assert_eq!(claim.sources.len(), 2);
    assert!(claim.body_pieces.iter().any(|p| p.page.as_deref() == Some("root-hub") && p.text == "Root Hub"));
    assert!(claim.body_pieces.iter().any(|p| p.page.is_none() && p.url.is_none() && p.text == "Missing Page"));
    assert!(claim.body_pieces.iter().any(|p| p.url.as_deref() == Some("https://example.org/doc")));

    let inf_link = claim.parents.iter().find(|l| l.id == "root-hub").unwrap();
    assert!(inf_link.influence);
    assert_eq!(inf_link.known, Some(Known::OwnWords));
    assert_eq!(inf_link.via, vec!["book"]);
    assert_eq!(inf_link.push, vec![Push::Pushed]);
    assert_eq!(inf_link.sources, 1);
    assert_eq!(inf_link.cites, vec![1]);
    assert_eq!(inf_link.label_raw, Label::Documented);
    assert_eq!(inf_link.provenance, Provenance::Human);
    assert_eq!(inf_link.label_provenance, Some(Provenance::Human));

    let tie_child = hub.children.iter().find(|l| l.id == "child-group").unwrap();
    assert!(tie_child.funds && tie_child.steers);
    assert_eq!(tie_child.when.as_deref(), Some("1930-1940"));
    assert_eq!(tie_child.label_raw, Label::Disputed);
    assert_eq!(tie_child.label_provenance, Some(Provenance::Agent { model: Some("codex/gpt-5.5".into()) }));

    let work = lib.page("a-work").unwrap();
    let w = work.work.as_ref().unwrap();
    assert_eq!((w.format.as_str(), w.by.as_str(), w.link.as_str()), ("book", "Ada", "https://example.org/book"));

    let list = lib.page("a-list").unwrap();
    assert!(list.long && list.list);

    let q = lib.page("a-question").unwrap();
    assert_eq!(q.question, Some(Question::Open));
    let q_child = q.children.iter().find(|l| l.id == "target-claim").unwrap();
    assert_eq!(q_child.stance, Stance::For);
    assert_eq!(q_child.provenance, Provenance::Agent { model: Some("claude/claude-opus-5-5".into()) });
}

/// Test 3: `delve::wiki::pieces` splits plain text, resolved/unresolved
/// `[[Page]]` mentions, and URLs with trailing punctuation trimmed.
#[test]
fn wiki_pieces_splits_mentions_and_urls_preserving_text() {
    let dir = TestDir::new("wiki-pieces");
    fs::write(dir.join("README.md"), "# Research\n").unwrap();
    write_page(&dir, "macy", "---\ntitle: Macy Conferences\n---\n");
    let graph = graph::load(&dir);

    let input = "See [[Macy Conferences]] and [[Missing]] at https://doi.org/10.1/x, (http://a.b/c)!";
    let pieces = wiki::pieces(&graph, input);

    assert_eq!(
        pieces,
        vec![
            wiki::Piece { text: "See ".into(), page: None, url: None },
            wiki::Piece { text: "Macy Conferences".into(), page: Some("macy".into()), url: None },
            wiki::Piece { text: " and ".into(), page: None, url: None },
            wiki::Piece { text: "Missing".into(), page: None, url: None },
            wiki::Piece { text: " at ".into(), page: None, url: None },
            wiki::Piece { text: "https://doi.org/10.1/x".into(), page: None, url: Some("https://doi.org/10.1/x".into()) },
            wiki::Piece { text: ", (".into(), page: None, url: None },
            wiki::Piece { text: "http://a.b/c".into(), page: None, url: Some("http://a.b/c".into()) },
            wiki::Piece { text: ")!".into(), page: None, url: None },
        ]
    );

    // Every character of a plain+URL input is preserved verbatim.
    let plain = "Check https://example.org/a. Also http://b.org/c; done?";
    let joined: String = wiki::pieces(&graph, plain).into_iter().map(|p| p.text).collect();
    assert_eq!(joined, plain);

    // JSON shape matches delve-web's `{"text"}`, `{"text","page"}`, `{"text","url"}`.
    let json: Vec<Value> = pieces.iter().map(|p| serde_json::to_value(p).unwrap()).collect();
    assert_eq!(json[0], serde_json::json!({ "text": "See " }));
    assert_eq!(json[1], serde_json::json!({ "text": "Macy Conferences", "page": "macy" }));
    assert_eq!(json[3], serde_json::json!({ "text": "Missing" }));
    assert_eq!(json[5], serde_json::json!({ "text": "https://doi.org/10.1/x", "url": "https://doi.org/10.1/x" }));
}

/// Test 4: Batch `Library::pages_status` preserves exact input order and
/// flags proposed pages, agent labels, and agent link labels as `waiting`.
#[test]
fn batch_pages_status_reports_order_and_waiting_rules() {
    let dir = TestDir::new("pages-status");
    fs::write(dir.join("README.md"), "# Research\n").unwrap();
    write_page(&dir, "known-doc", "---\ntitle: Known Doc\nkind: claim\nlabel: DOCUMENTED\n---\n");
    write_page(&dir, "proposed-hunch", "---\ntitle: Proposed Hunch\nkind: hunch\nfrom: agent\n---\n");
    write_page(&dir, "agent-claim", "---\ntitle: Agent Claim\nkind: claim\nlabel: agent: DOCUMENTED\n---\n");
    write_page(&dir, "other-node", "---\ntitle: Other Node\nkind: claim\n---\n");
    write_page(
        &dir,
        "agent-link-claim",
        "---\ntitle: Agent Link Claim\nkind: claim\nlabel: DOCUMENTED\nchildren:\n  - other-node | agent: DISPUTED\n---\n",
    );

    let lib = Library::open(&dir);
    let statuses = lib.pages_status(&["known-doc", "proposed-hunch", "agent-claim", "missing-id", "agent-link-claim"]);
    let ids: Vec<&str> = statuses.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["known-doc", "proposed-hunch", "agent-claim", "missing-id", "agent-link-claim"]);

    assert!(statuses[0].found && !statuses[0].waiting && !statuses[0].proposed && !statuses[0].label_by_agent);
    assert_eq!(statuses[0].label.as_deref(), Some("DOCUMENTED"));

    assert!(statuses[1].found && statuses[1].waiting && statuses[1].proposed && !statuses[1].label_by_agent);

    assert!(statuses[2].found && statuses[2].waiting && !statuses[2].proposed && statuses[2].label_by_agent);
    assert_eq!(statuses[2].label.as_deref(), Some("agent says DOCUMENTED"));

    assert!(!statuses[3].found && !statuses[3].waiting && !statuses[3].proposed && !statuses[3].label_by_agent);
    assert_eq!((statuses[3].title.as_str(), statuses[3].kind, &statuses[3].label, statuses[3].label_raw), ("", "", &None, Label::None));
    assert_eq!((&statuses[3].provenance, &statuses[3].label_provenance), (&None, &None));

    assert!(statuses[4].found && statuses[4].waiting && !statuses[4].proposed && !statuses[4].label_by_agent);
}

/// Test 5 (API parts): `Config::libraries`, `valid_library_slug`,
/// `Config::resolve_library_slug`, and `Session::open_slug`.
#[test]
fn libraries_config_slug_resolution_and_session_open_slug() {
    assert!(config::valid_library_slug("store"));
    assert!(config::valid_library_slug("work_2"));
    assert!(config::valid_library_slug("my-lab"));
    for bad in ["", "Store", "my store", "a/b", "..", "a.b"] {
        assert!(!config::valid_library_slug(bad), "{bad:?} should be invalid");
    }

    let dir = demo_copy("slug-open");
    let toml = format!("[libraries]\nstore = \"{}\"\nalt_2 = \"~/alt-lib\"\n", dir.display());
    let cfg = config::parse(&toml, Path::new("/home/alice")).unwrap();
    assert_eq!(cfg.resolve_library_slug("store").unwrap(), dir.to_path_buf());
    assert_eq!(cfg.resolve_library_slug("alt_2").unwrap(), PathBuf::from("/home/alice/alt-lib"));
    assert!(cfg.resolve_library_slug("unknown").unwrap_err().contains("unknown library 'unknown'"));
    assert!(cfg.resolve_library_slug("Bad/Slug").unwrap_err().contains("isn't a library name"));

    let session = Session::open_slug("store", &cfg).unwrap();
    assert_eq!(session.dir(), &*dir);
    assert!(session.page(QUESTION).is_some());
    assert!(Session::open_slug("unknown", &cfg).is_err());
}

/// Test 6: `UndoStack` caps at `MAX_UNDO` (50); all `Session` mutations
/// write, push undo, reload, and return `MutationOutcome` + events;
/// `Session::undo()` reverts and returns `"Nothing to undo"` when empty;
/// reads/polls never auto-confirm agent labels.
#[test]
fn undo_stack_cap_and_session_mutations_and_undo() {
    let mut stack = UndoStack::new();
    assert!(stack.is_empty());
    assert_eq!(stack.peek_what(), None);
    for i in 1..=51 {
        stack.push(write::Change::made_up(&format!("step {i}")));
    }
    assert_eq!(stack.len(), MAX_UNDO);
    assert_eq!(stack.peek_what(), Some("step 51"));
    assert_eq!(stack.pop().unwrap().what, "step 51");
    let mut popped = Vec::new();
    while let Some(c) = stack.pop() {
        popped.push(c.what);
    }
    assert_eq!(popped.last().map(String::as_str), Some("step 2"), "step 1 was dropped on the 51st push");

    let dir = demo_copy("session-mutations");
    let runs = TestDir::new("session-mut-runs");
    let before = "---\ntitle: Mammals recovered within a million years\nkind: claim\n---\n";
    agent_run(&dir, &runs, DUST, (MAMMALS, before));

    let mut session = Session::open_with_agents(&dir, &runs);
    assert_eq!(session.undo().unwrap_err(), "Nothing to undo");

    // Guardrail: open/read/poll never auto-confirm agent labels.
    assert!(session.poll_changes().is_empty());
    assert_eq!(session.page(MAMMALS).unwrap().label.as_deref(), Some("agent says DOCUMENTED"));
    assert_eq!(session.page(DUST).unwrap().from_agent.as_deref(), Some("from an agent"));

    // 1. add_under
    let added = session.add_under(QUESTION, "Sharks survived").unwrap();
    let shark_id = added.id.clone().unwrap();
    assert_eq!(shark_id, "sharks-survived");
    assert_eq!(session.undo_stack().len(), 1);
    assert!(added.events.iter().any(|e| matches!(e, LibraryEvent::PageUpdated { id, removed: false, .. } if id == "sharks-survived")));

    // 2. set_kind
    let kind_out = session.set_kind(&shark_id, What::Work).unwrap();
    assert_eq!(session.page(&shark_id).unwrap().kind, "WORK");
    assert!(!kind_out.paths.is_empty());

    // 3. set_note
    let note_out = session.set_note(&shark_id, "Fossil teeth across the boundary.\n").unwrap();
    assert!(session.page(&shark_id).unwrap().body.contains("Fossil teeth"));
    assert!(note_out.events.iter().any(|e| matches!(e, LibraryEvent::PageUpdated { id, .. } if id == &shark_id)));

    // 4. set_work_link
    let link_out = session.set_work_link(&shark_id, "https://example.org/sharks").unwrap();
    assert_eq!(session.page(&shark_id).unwrap().work.unwrap().link, "https://example.org/sharks");
    assert!(!link_out.events.is_empty());

    // 5. link_under
    let lu = session.link_under(QUESTION, "luis-alvarez").unwrap();
    assert!(session.page(QUESTION).unwrap().children.iter().any(|l| l.id == "luis-alvarez"));
    assert!(!lu.paths.is_empty());

    // 6. undo reverts link_under
    let undone = session.undo().unwrap();
    assert!(undone.what.starts_with("Undid: "));
    assert!(!session.page(QUESTION).unwrap().children.iter().any(|l| l.id == "luis-alvarez"));

    // 7. confirm_link_label
    let cll = session.confirm_link_label(QUESTION, "deccan-traps-eruptions-were-the-main-cause").unwrap();
    assert!(cll.events.iter().any(|e| matches!(
        e,
        LibraryEvent::LabelConfirmed { id, other: Some(o), label: Label::Disputed }
            if id == QUESTION && o == "deccan-traps-eruptions-were-the-main-cause"
    )));

    // 8. confirm_label
    let cl = session.confirm_label(MAMMALS).unwrap();
    assert!(cl.events.iter().any(|e| matches!(
        e,
        LibraryEvent::LabelConfirmed { id, other: None, label: Label::Documented } if id == MAMMALS
    )));
    assert_eq!(session.page(MAMMALS).unwrap().label.as_deref(), Some("DOCUMENTED"));
    assert!(session.poll_changes().is_empty(), "mutation already advanced snapshot");

    // 9. keep
    let kept = session.keep(MAMMALS).unwrap();
    assert_eq!(session.page(MAMMALS).unwrap().from_agent, None);
    assert!(kept.events.iter().any(|e| matches!(e, LibraryEvent::LabelConfirmed { id, other: Some(_), .. } if id == MAMMALS)));

    // 10. put_back
    let pb = session.put_back(DUST).unwrap();
    assert!(session.page(DUST).is_none());
    assert!(pb.events.iter().any(|e| matches!(e, LibraryEvent::PageUpdated { id, removed: true, .. } if id == DUST)));

    // Undo put_back brings the page back!
    session.undo().unwrap();
    assert!(session.page(DUST).is_some());

    // Sync outside a git repo returns None.
    assert!(session.sync(&[], "noop").is_none());
}

/// Test 7: `Session::poll_changes()` detects on-disk edits, label
/// confirmations, and agent run transitions (`Running` -> `Done`/`Failed`/`Stopped`),
/// and returns empty when called again with no new changes.
#[test]
fn poll_changes_emits_page_updated_label_confirmed_and_run_finished() {
    let dir = demo_copy("poll-changes");
    let runs = TestDir::new("poll-runs");

    // Create three running outside runs before opening the session.
    let now = clock::wall();
    for run_id in ["1795000001", "1795000002", "1795000003"] {
        let run_dir = runs.join(run_id);
        fs::create_dir_all(&run_dir).unwrap();
        fs::write(
            run_dir.join("request.json"),
            serde_json::json!({ "request": "research", "research": &*dir, "started": now }).to_string(),
        )
        .unwrap();
        fs::write(run_dir.join(agents::OUTSIDE), "").unwrap();
    }

    let mut session = Session::open_with_agents(&dir, &runs);
    assert!(session.poll_changes().is_empty(), "initial poll with no changes is empty");

    // 1. Edit a page on disk -> PageUpdated
    let birds_path = dir.join("pages/birds-are-living-dinosaurs.md");
    let birds_orig = fs::read_to_string(&birds_path).unwrap();
    fs::write(&birds_path, format!("{birds_orig}\nEdited note line.\n")).unwrap();

    let ev1 = session.poll_changes();
    assert!(ev1.iter().any(|e| matches!(e, LibraryEvent::PageUpdated { id, removed: false, .. } if id == "birds-are-living-dinosaurs")), "{ev1:?}");
    assert!(session.poll_changes().is_empty(), "second poll is empty");

    // 2. Confirm an agent label on disk -> LabelConfirmed + PageUpdated
    let mammals_path = dir.join("pages").join(format!("{MAMMALS}.md"));
    let mammals_text = fs::read_to_string(&mammals_path).unwrap();
    fs::write(&mammals_path, mammals_text.replacen("label: agent: DOCUMENTED", "label: DOCUMENTED", 1)).unwrap();

    let ev2 = session.poll_changes();
    assert!(
        ev2.iter().any(|e| matches!(e, LibraryEvent::LabelConfirmed { id, other: None, label: Label::Documented } if id == MAMMALS)),
        "{ev2:?}"
    );
    assert!(session.poll_changes().is_empty());

    // 3. Transition runs from Running to Done, Failed, and Stopped -> RunFinished
    fs::write(runs.join("1795000001/exit"), "0\n").unwrap();
    fs::write(runs.join("1795000002/exit"), "1\n").unwrap();
    fs::write(runs.join("1795000003/stopped"), "").unwrap();
    fs::write(runs.join("1795000003/exit"), "130\n").unwrap();

    let ev3 = session.poll_changes();
    assert!(
        ev3.iter().any(|e| matches!(e, LibraryEvent::RunFinished { run_id, state: agents::State::Done, .. } if run_id == "1795000001")),
        "{ev3:?}"
    );
    assert!(
        ev3.iter().any(|e| matches!(e, LibraryEvent::RunFinished { run_id, state: agents::State::Failed(_), .. } if run_id == "1795000002")),
        "{ev3:?}"
    );
    assert!(
        ev3.iter().any(|e| matches!(e, LibraryEvent::RunFinished { run_id, state: agents::State::Stopped, .. } if run_id == "1795000003")),
        "{ev3:?}"
    );
    assert!(session.poll_changes().is_empty(), "no duplicate RunFinished on repeat poll");
}
