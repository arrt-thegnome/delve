//! Step 7.7c-1: what a hunt run (`mode: hunt`) may and may not write.
//! Every test runs the `delve` binary against a throwaway library in
//! `TestDir` with no model call and no live library data.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

const BIN: &str = env!("CARGO_BIN_EXE_delve");

struct World {
    dir: TestDir,
    run: TestDir,
    log: PathBuf,
}

impl World {
    fn new(name: &str, request: Option<&str>) -> Self {
        let dir = TestDir::new(&format!("hunt-lib-{name}"));
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::create_dir_all(dir.join("files")).unwrap();
        fs::write(dir.join("README.md"), "# Library\n").unwrap();
        fs::write(dir.join("pages/parent.md"), "---\ntitle: Did Vell trade all year?\nkind: question\nstate: open\n---\nQuestion text.\n").unwrap();
        fs::write(
            dir.join("pages/hunch.md"),
            "---\ntitle: The harbour ledger was kept in two hands\naka: Two hands\nkind: hunch\nsubjects: [history]\nwhen: 1950\nwhere: Vell\nstops: at the ledger\nsettles: The original ledger volumes\nsources:\n  - \"Old summary entry (read: summary)\"\nparents:\n  - parent\n---\nOriginal hunch text.\nSecond line.\n",
        )
        .unwrap();
        fs::write(
            dir.join("pages/other.md"),
            "---\ntitle: The harbour office\nkind: claim\nsources:\n  - \"Office catalogue (read: full)\"\nparents:\n  - parent\njumps:\n  - hunch\n---\nOther page text.\n",
        )
        .unwrap();
        fs::write(dir.join("pages/peer.md"), "---\ntitle: The winter pier\nkind: claim\nparents:\n  - parent\n---\nPeer page text.\n").unwrap();
        fs::write(dir.join("files/existing.pdf"), "existing").unwrap();
        fs::write(dir.join("files-gone.txt"), "back.pdf\t2026-12-01\n").unwrap();

        let run = TestDir::new(&format!("hunt-run-{name}"));
        if let Some(json) = request {
            fs::write(run.join("request.json"), json).unwrap();
        }
        let log = run.join("written.log");
        Self { dir, run, log }
    }

    fn hunt(name: &str) -> Self {
        Self::new(name, Some(r#"{"mode":"hunt","focus":"hunch","request":"Hunt \"The harbour ledger was kept in two hands\""}"#))
    }

    /// Runs `delve` as a Delve-launched agent (`DELVE_DIR`, `DELVE_AGENT`, `DELVE_AGENT_LOG`).
    fn agent(&self, args: &[&str], stdin: Option<&str>) -> Output {
        run_bin(args, &[("DELVE_DIR", self.dir.as_os_str()), ("DELVE_AGENT", self.dir.as_os_str()), ("DELVE_AGENT_LOG", self.log.as_os_str())], stdin)
    }

    /// Runs `delve` with `--dir` and only `DELVE_AGENT_LOG` (outside-run style).
    fn logged(&self, args: &[&str], stdin: Option<&str>) -> Output {
        let mut full = Vec::with_capacity(args.len() + 2);
        full.extend_from_slice(args);
        let dir_s = self.dir.to_string_lossy().into_owned();
        full.push("--dir");
        full.push(&dir_s);
        run_bin(&full, &[("DELVE_AGENT_LOG", self.log.as_os_str())], stdin)
    }

    /// Runs `delve` by hand (no agent env at all).
    fn by_hand(&self, args: &[&str], stdin: Option<&str>) -> Output {
        let mut full = Vec::with_capacity(args.len() + 2);
        full.extend_from_slice(args);
        let dir_s = self.dir.to_string_lossy().into_owned();
        full.push("--dir");
        full.push(&dir_s);
        run_bin(&full, &[], stdin)
    }

    fn log_bytes(&self) -> Option<Vec<u8>> {
        fs::read(&self.log).ok()
    }
}

fn run_bin(args: &[&str], env: &[(&str, &std::ffi::OsStr)], stdin: Option<&str>) -> Output {
    let mut cmd = Command::new(BIN);
    cmd.args(args)
        .env_remove("DELVE_DIR")
        .env_remove("DELVE_AGENT")
        .env_remove("DELVE_AGENT_LOG")
        .env_remove("DELVE_READ_ONLY")
        .env_remove("DELVE_MODEL")
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("spawn delve");
    if let Some(input) = stdin {
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    }
    child.wait_with_output().expect("wait delve")
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    collect(root, root, &mut out);
    out
}

fn collect(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, out);
        } else if path.is_file() {
            let rel = path.strip_prefix(root).unwrap().to_path_buf();
            out.insert(rel, fs::read(&path).unwrap());
        }
    }
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn assert_refused(w: &World, before: &BTreeMap<PathBuf, Vec<u8>>, log_before: &Option<Vec<u8>>, o: &Output, label: &str) -> String {
    assert!(!o.status.success(), "{label} should be refused; stdout: {}", stdout(o));
    assert_eq!(snapshot(&w.dir), *before, "{label} changed library files");
    assert_eq!(w.log_bytes(), *log_before, "{label} appended to written.log");
    stderr(o)
}

#[test]
fn hunt_checks_implicit_jumps_before_writing_any_page() {
    let w = World::hunt("mentions");
    for child in ["First", "Second"] {
        assert!(w.agent(&["add", child, "--child-of", "hunch"], None).status.success());
    }
    let before = snapshot(&w.dir);
    let log = w.log_bytes();
    let original = "Original hunch text.\nSecond line.\n";
    for (id, prefix, outside) in [("hunch", original, "The winter pier"), ("first", "", "other")] {
        let body = format!("{prefix}See [[second]] and [[{outside}]].\n");
        let page = format!("id: {id}\n---\n{body}");
        for o in [w.agent(&["body", id], Some(&body)), w.logged(&["page"], Some(&page))] {
            let err = assert_refused(&w, &before, &log, &o, id);
            assert!(err.contains("hunt") && err.contains("followup"), "{err}");
        }
    }
    let new = "title: Third\nchild-of: hunch\n---\nSee [[other]].\n";
    assert_refused(&w, &before, &log, &w.agent(&["page"], Some(new)), "new page");
    // Self, existing links in either direction and links inside the run remain legal.
    let body = format!("{original}[[hunch]] [[parent]] [[other]] [[first]]\n");
    let o = w.agent(&["body", "hunch"], Some(&body));
    assert!(o.status.success(), "{}", stderr(&o));
    let o = w.agent(&["body", "first"], Some("See [[Second]]."));
    assert!(o.status.success(), "{}", stderr(&o));
    assert!(fs::read_to_string(w.dir.join("pages/first.md")).unwrap().contains("jumps:\n  - second"));
}

#[test]
fn hunt_children_cannot_be_detached_from_the_hunch() {
    let w = World::hunt("keep-parent");
    assert!(w.agent(&["add", "Child", "--child-of", "hunch"], None).status.success());
    let before = snapshot(&w.dir);
    let log = w.log_bytes();
    for (a, b) in [("child", "hunch"), ("hunch", "child")] {
        assert_refused(&w, &before, &log, &w.agent(&["unlink", a, b], None), "detach");
    }
}

#[test]
fn hunt_log_alone_blocks_untracked_library_writes() {
    let w = World::hunt("log-only");
    let bib = w.dir.join("papers.bib");
    fs::write(&bib, "@book{abc, title={The Harbour}, year={1950}, author={A. Dock}}\n").unwrap();
    let bib = bib.to_str().unwrap();
    let music = w.dir.join("music");
    fs::create_dir(&music).unwrap();
    let before = snapshot(&w.dir);
    for expected in ["hunt", "request.json"] {
        for args in [
            &["ingest", bib, "--under", "parent"][..],
            &["explainer", "new", "ledger", "--parent", "parent", "--music", music.to_str().unwrap()],
            &["explainer", "sheet", "other", "ledger.json"],
            &["putback", "missing"],
        ] {
            let out = w.logged(args, None);
            let err = assert_refused(&w, &before, &None, &out, args[0]);
            assert!(err.contains(expected), "{args:?}: {err}");
        }
        let dry = w.logged(&["ingest", bib, "--under", "parent", "--dry-run"], None);
        assert!(dry.status.success(), "{}", stderr(&dry));
        assert_eq!(snapshot(&w.dir), before);
        fs::write(w.run.join("request.json"), "{").unwrap();
    }
    fs::write(w.run.join("request.json"), r#"{"mode":"free"}"#).unwrap();
    let out = w.logged(&["ingest", bib, "--under", "parent"], None);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_ne!(snapshot(&w.dir), before);
}

#[test]
fn hunt_refuses_changes_to_other_existing_pages() {
    let w = World::hunt("walls-other");
    // Give `other` a pending merge mark on disk for the `confirm --merge` check.
    let other_path = w.dir.join("pages/other.md");
    let other_with_merge = fs::read_to_string(&other_path).unwrap().replace("kind: claim\n", "kind: claim\nlabel: agent: DOCUMENTED\nmerge: agent: peer\n");
    fs::write(&other_path, other_with_merge).unwrap();

    let before = snapshot(&w.dir);
    let log_before = w.log_bytes();

    let cases: &[(&str, &[&str], Option<&str>)] = &[
        ("body other", &["body", "other"], Some("Replaced other.\n")),
        ("source add other", &["source", "other", "New book (1951)", "--read", "full"], None),
        ("source retag other", &["source", "other", "1", "--read", "excerpts"], None),
        ("label other", &["label", "other", "disputed"], None),
        ("label other->hunch", &["label", "other", "hunch", "documented"], None),
        ("label hunch->other", &["label", "hunch", "other", "documented"], None),
        ("link other child-of hunch", &["link", "other", "--child-of", "hunch"], None),
        ("link hunch child-of other", &["link", "hunch", "--child-of", "other"], None),
        ("link other parent-of hunch", &["link", "other", "--parent-of", "hunch"], None),
        ("link hunch parent-of other", &["link", "hunch", "--parent-of", "other"], None),
        ("link hunch jump-to peer", &["link", "hunch", "--jump-to", "peer"], None),
        ("link peer jump-to hunch", &["link", "peer", "--jump-to", "hunch"], None),
        ("link other jump-to peer", &["link", "other", "--jump-to", "peer"], None),
        ("unlink other hunch", &["unlink", "other", "hunch"], None),
        ("unlink hunch parent", &["unlink", "hunch", "parent"], None),
        ("stance parent hunch", &["stance", "parent", "hunch", "for"], None),
        ("stance hunch parent", &["stance", "hunch", "parent", "for"], None),
        ("cite other hunch", &["cite", "other", "hunch", "1"], None),
        ("rename other", &["rename", "other", "Renamed Office"], None),
        ("kind other", &["kind", "other", "hunch"], None),
        ("question other", &["question", "other", "open"], None),
        ("subject other", &["subject", "other", "add", "trade"], None),
        ("when other", &["when", "other", "1951"], None),
        ("where other", &["where", "other", "Vell"], None),
        ("stops other", &["stops", "other", "here"], None),
        ("settles other", &["settles", "other", "proof"], None),
        ("aka other", &["aka", "other", "Office"], None),
        ("merge other peer", &["merge", "other", "peer"], None),
        ("merge hunch peer", &["merge", "hunch", "peer"], None),
        ("page id other", &["page"], Some("id: other\nlabel: disputed\n")),
        ("page id other same title", &["page"], Some("id: other\ntitle: The harbour office\n")),
        ("page id hunch link peer", &["page"], Some("id: hunch\njump-to: peer\n")),
        ("page id hunch child-of peer", &["page"], Some("id: hunch\nchild-of: peer\n")),
        ("page new linked to other", &["page"], Some("title: Good Child\nchild-of: hunch\njump-to: other\n---\nText.\n")),
    ];

    for &(name, args, stdin) in cases {
        let o = w.agent(args, stdin);
        let err = assert_refused(&w, &before, &log_before, &o, name);
        assert!(err.to_lowercase().contains("hunt") || err.to_lowercase().contains("followup"), "{name}: unexpected error: {err}");
    }

    // Confirm (label and --merge) refused even with only DELVE_AGENT_LOG (no DELVE_AGENT).
    for (name, args) in [("confirm label logged", &["confirm", "other"][..]), ("confirm merge logged", &["confirm", "other", "--merge"][..])] {
        let o = w.logged(args, None);
        assert_refused(&w, &before, &log_before, &o, name);
    }
}

#[test]
fn hunt_refuses_new_pages_not_under_hunch_and_the_sixth_new_page() {
    let w = World::hunt("cap-and-parent");
    let before = snapshot(&w.dir);
    let log_before = w.log_bytes();

    let bad_adds: &[(&str, &[&str], Option<&str>)] = &[
        ("add orphan", &["add", "Orphan"], None),
        ("add child-of other", &["add", "Under Other", "--child-of", "other"], None),
        ("add parent-of hunch", &["add", "Above Hunch", "--parent-of", "hunch"], None),
        ("add jump-to hunch", &["add", "Beside Hunch", "--jump-to", "hunch"], None),
        ("page orphan", &["page"], Some("title: Orphan\n---\nText.\n")),
        ("page child-of other", &["page"], Some("title: Under Other\nchild-of: other\n---\nText.\n")),
        ("page parent-of hunch", &["page"], Some("title: Above Hunch\nparent-of: hunch\n---\nText.\n")),
    ];
    for &(name, args, stdin) in bad_adds {
        let o = w.agent(args, stdin);
        assert_refused(&w, &before, &log_before, &o, name);
    }

    // Five new pages under the hunch succeed (mixing `add` and `page`).
    for i in 1..=3 {
        let title = format!("Evidence {i}");
        let o = w.agent(&["add", &title, "--child-of", "hunch"], None);
        assert!(o.status.success(), "add {i} failed: {}", stderr(&o));
    }
    for i in 4..=5 {
        let doc = format!("title: Evidence {i}\nchild-of: hunch\nkind: claim\nsource: Charter {i} (1950) --read full\nlabel: documented\n---\nBody {i}.\n");
        let o = w.agent(&["page"], Some(&doc));
        assert!(o.status.success(), "page {i} failed: {}", stderr(&o));
    }

    let at_five = snapshot(&w.dir);
    let log_at_five = w.log_bytes();

    // A new page under one of the hunt's own pages is still not under the hunch.
    let o = w.agent(&["add", "Grandchild", "--child-of", "evidence-1"], None);
    assert_refused(&w, &at_five, &log_at_five, &o, "child of own page");

    // The sixth new page is refused via both `add` and `page`.
    let o = w.agent(&["add", "Evidence 6", "--child-of", "hunch"], None);
    let err = assert_refused(&w, &at_five, &log_at_five, &o, "sixth via add");
    assert!(err.contains("5") && err.to_lowercase().contains("followup"), "sixth add error: {err}");

    let o = w.agent(&["page"], Some("title: Evidence 6\nchild-of: hunch\n---\nToo many.\n"));
    let err = assert_refused(&w, &at_five, &log_at_five, &o, "sixth via page");
    assert!(err.contains("5") && err.to_lowercase().contains("followup"), "sixth page error: {err}");
}

#[test]
fn hunt_enforces_hunch_field_rules_and_allows_permitted_writes() {
    let w = World::hunt("hunch-fields");
    // Add one own new page first so we can test hunch <-> own interactions.
    let own_doc = "title: Charter Evidence\nchild-of: hunch\nlink-label: documented\nstance: for\nkind: claim\nwhen: 1950\nwhere: Vell\nsubject: history\nsource: Harbour Charter (1950) --read full\nlabel: documented\ncite: 1\n---\nInitial evidence.\n";
    let o = w.agent(&["page"], Some(own_doc));
    assert!(o.status.success(), "create own page: {}", stderr(&o));

    let before = snapshot(&w.dir);
    let log_before = w.log_bytes();

    // Disallowed fields on the hunch (both single commands and `delve page`).
    let bad: &[(&str, &[&str], Option<&str>)] = &[
        ("rename hunch", &["rename", "hunch", "Changed Title"], None),
        ("page rename hunch", &["page"], Some("id: hunch\ntitle: Changed Title\n")),
        ("kind question", &["kind", "hunch", "question"], None),
        ("kind position", &["kind", "hunch", "position"], None),
        ("kind work", &["kind", "hunch", "work"], None),
        ("kind group", &["kind", "hunch", "group"], None),
        ("kind person", &["kind", "hunch", "person"], None),
        ("kind none", &["kind", "hunch", "none"], None),
        ("question open", &["question", "hunch", "open"], None),
        ("settles hunch", &["settles", "hunch", "Other proof"], None),
        ("when hunch", &["when", "hunch", "1951"], None),
        ("where hunch", &["where", "hunch", "Port"], None),
        ("stops hunch", &["stops", "hunch", "later"], None),
        ("subject add hunch", &["subject", "hunch", "add", "trade"], None),
        ("subject remove hunch", &["subject", "hunch", "remove", "history"], None),
        ("aka hunch", &["aka", "hunch", "Ledger"], None),
        ("merge hunch own", &["merge", "hunch", "charter-evidence"], None),
        ("merge own hunch", &["merge", "charter-evidence", "hunch"], None),
        ("link hunch child-of own", &["link", "hunch", "--child-of", "charter-evidence"], None),
        ("link own parent-of hunch", &["link", "charter-evidence", "--parent-of", "hunch"], None),
        ("page settles hunch", &["page"], Some("id: hunch\nsettles: Other\n")),
        ("page when hunch", &["page"], Some("id: hunch\nwhen: 1951\n")),
        ("page where hunch", &["page"], Some("id: hunch\nwhere: Port\n")),
        ("page stops hunch", &["page"], Some("id: hunch\nstops: later\n")),
        ("page subject hunch", &["page"], Some("id: hunch\nsubject: trade\n")),
        ("page aka hunch", &["page"], Some("id: hunch\naka: Ledger\n")),
        ("page kind work hunch", &["page"], Some("id: hunch\nkind: work\n")),
    ];
    for &(name, args, stdin) in bad {
        let o = w.agent(args, stdin);
        assert_refused(&w, &before, &log_before, &o, name);
    }

    // Allowed writes on the hunch: source add, source re-tag, cite on existing
    // link, kind -> claim (even before label), label, kind -> hunch -> claim,
    // link words to its own new page.
    let parent_before = fs::read(w.dir.join("pages/parent.md")).unwrap();
    for (name, args, stdin) in [
        ("source add hunch", &["source", "hunch", "Harbour Charter (1950), f. 4", "--read", "full"][..], None),
        ("source retag hunch", &["source", "hunch", "1", "--read", "excerpts"][..], None),
        ("cite hunch parent", &["cite", "hunch", "parent", "2"][..], None),
        ("kind hunch claim", &["kind", "hunch", "claim"][..], None),
        ("label hunch documented", &["label", "hunch", "documented"][..], None),
        ("kind hunch back", &["kind", "hunch", "hunch"][..], None),
        ("kind hunch claim again", &["kind", "hunch", "claim"][..], None),
        ("label hunch false", &["label", "hunch", "false"][..], None),
        ("link label hunch own", &["label", "hunch", "charter-evidence", "disputed"][..], None),
        ("stance hunch own", &["stance", "hunch", "charter-evidence", "against"][..], None),
        ("page update hunch", &["page"][..], Some("id: hunch\nchild-of: parent\ncite: 1, 2\nkind: claim\nlabel: documented\nsource: Second Ledger (1950) --read abstract\n")),
    ] {
        let o = w.agent(args, stdin);
        assert!(o.status.success(), "{name} should be allowed: {}", stderr(&o));
    }
    assert_eq!(fs::read(w.dir.join("pages/parent.md")).unwrap(), parent_before, "parent.md untouched by hunch cite");
    let hunch_text = fs::read_to_string(w.dir.join("pages/hunch.md")).unwrap();
    assert!(hunch_text.contains("Old summary entry (read: excerpts)"), "source 1 re-tagged only:\n{hunch_text}");
    assert!(hunch_text.contains("Harbour Charter (1950), f. 4 (read: full)"), "source 2 added:\n{hunch_text}");
    assert!(hunch_text.contains("label: agent: DOCUMENTED"), "label stays agent-marked:\n{hunch_text}");

    // Allowed later changes to the hunt's own new page: fields + rename.
    for (name, args) in [
        ("own when", &["when", "charter-evidence", "1951"][..]),
        ("own where", &["where", "charter-evidence", "Harbour"][..]),
        ("own aka", &["aka", "charter-evidence", "Charter 1950"][..]),
        ("own subject", &["subject", "charter-evidence", "add", "trade"][..]),
        ("own rename", &["rename", "charter-evidence", "Harbour Charter Evidence"][..]),
    ] {
        let o = w.agent(args, None);
        assert!(o.status.success(), "{name} should be allowed: {}", stderr(&o));
    }

    // Renaming an own page that an existing outside page mentions via [[Title]]
    // would rewrite that outside page, so it must be refused.
    let o = w.agent(&["add", "Office Note", "--child-of", "hunch"], None);
    assert!(o.status.success(), "add own page: {}", stderr(&o));
    let other_path = w.dir.join("pages/other.md");
    let other_text = fs::read_to_string(&other_path).unwrap();
    fs::write(&other_path, format!("{other_text}See [[Office Note]].\n")).unwrap();
    let snap = snapshot(&w.dir);
    let log_snap = w.log_bytes();
    let o = w.agent(&["rename", "office-note", "Renamed Office Note"], None);
    assert_refused(&w, &snap, &log_snap, &o, "rename own mentioned in other page");
}

#[test]
fn hunt_preserves_hunch_words_and_allows_rewriting_new_page_body() {
    let w = World::hunt("words-stay");
    let o = w.agent(&["add", "Own Finding", "--child-of", "hunch"], None);
    assert!(o.status.success(), "add own: {}", stderr(&o));
    let o = w.agent(&["body", "own-finding"], Some("First draft.\n"));
    assert!(o.status.success(), "body own 1: {}", stderr(&o));

    // Add trailing blank lines on disk to verify they don't block appending.
    let hunch_path = w.dir.join("pages/hunch.md");
    let padded = format!("{}\n\n", fs::read_to_string(&hunch_path).unwrap());
    fs::write(&hunch_path, padded).unwrap();

    let before = snapshot(&w.dir);
    let log_before = w.log_bytes();

    for (name, args, stdin) in [
        ("replace body", &["body", "hunch"][..], "Completely new text.\n"),
        ("prepend body", &["body", "hunch"][..], "Before.\nOriginal hunch text.\nSecond line.\n"),
        ("edit first line", &["body", "hunch"][..], "Original hunch text edited.\nSecond line.\n"),
        ("append same line", &["body", "hunch"][..], "Original hunch text.\nSecond line. And more inline.\n"),
        ("clear body", &["body", "hunch"][..], ""),
        ("page replace body", &["page"][..], "id: hunch\n---\nReplaced via page.\n"),
    ] {
        let o = w.agent(args, Some(stdin));
        let err = assert_refused(&w, &before, &log_before, &o, name);
        assert!(err.to_lowercase().contains("below") || err.to_lowercase().contains("start"), "{name} should say what to do: {err}");
    }

    // Appending below via `body` succeeds.
    let o = w.agent(&["body", "hunch"], Some("Original hunch text.\nSecond line.\n\nAdded below.\n"));
    assert!(o.status.success(), "append body: {}", stderr(&o));
    assert!(fs::read_to_string(&hunch_path).unwrap().contains("Original hunch text.\nSecond line.\n\nAdded below.\n"));

    // Appending below via `delve page` with `id:` succeeds.
    let o = w.agent(&["page"], Some("id: hunch\n---\nOriginal hunch text.\nSecond line.\n\nAdded below.\n\nMore via page.\n"));
    assert!(o.status.success(), "append via page: {}", stderr(&o));
    assert!(fs::read_to_string(&hunch_path).unwrap().contains("More via page.\n"));

    // A new page's text can be rewritten freely.
    let o = w.agent(&["body", "own-finding"], Some("Completely rewritten.\n"));
    assert!(o.status.success(), "rewrite own body: {}", stderr(&o));
    assert!(fs::read_to_string(w.dir.join("pages/own-finding.md")).unwrap().ends_with("Completely rewritten.\n"));
}

#[test]
fn hunt_files_add_refused_and_list_allowed_while_ordinary_runs_keep_permissions() {
    let w = World::hunt("files");
    let src = TestDir::new("hunt-files-src");
    fs::write(src.join("back.pdf"), "back bytes").unwrap();
    fs::write(src.join("fresh.pdf"), "fresh bytes").unwrap();

    // A hunt may list files.
    let o = w.agent(&["files"], None);
    assert!(o.status.success(), "hunt files list: {}", stderr(&o));
    assert!(stdout(&o).contains("existing.pdf"), "{}", stdout(&o));

    // A hunt refuses `files add` before copying anything or touching files-gone.txt.
    let before = snapshot(&w.dir);
    let log_before = w.log_bytes();
    for file in ["back.pdf", "fresh.pdf"] {
        let p = src.join(file);
        let o = w.agent(&["files", "add", p.to_str().unwrap()], None);
        assert_refused(&w, &before, &log_before, &o, file);
    }

    // Ordinary runs (`mode: free`) still add files and unlist them from files-gone.txt.
    let free = World::new("files-free", Some(r#"{"mode":"free","focus":"hunch"}"#));
    let p = src.join("back.pdf");
    let o = free.agent(&["files", "add", p.to_str().unwrap()], None);
    assert!(o.status.success(), "free files add: {}", stderr(&o));
    assert_eq!(fs::read(free.dir.join("files/back.pdf")).unwrap(), b"back bytes");
    assert_eq!(fs::read_to_string(free.dir.join("files-gone.txt")).unwrap(), "");
}

#[test]
fn hunt_and_runs_require_valid_request_json_and_hunt_requires_focus() {
    let src = TestDir::new("hunt-req-src");
    fs::write(src.join("fresh.pdf"), "fresh").unwrap();

    let bad_requests: &[(&str, Option<&str>, bool)] = &[
        ("missing request", None, false),
        ("broken json", Some("{not json"), false),
        ("non-object json", Some("[]"), false),
        ("unreadable dir", None, true),
        ("hunt missing focus", Some(r#"{"mode":"hunt"}"#), false),
        ("hunt empty focus", Some(r#"{"mode":"hunt","focus":"   "}"#), false),
    ];

    for &(label, json, make_dir) in bad_requests {
        let w = World::new(label.replace(' ', "-").as_str(), json);
        if make_dir {
            fs::create_dir_all(w.run.join("request.json")).unwrap();
        }
        let before = snapshot(&w.dir);
        let log_before = w.log_bytes();
        let fresh = src.join("fresh.pdf");
        let fresh_s = fresh.to_str().unwrap();

        for (cmd, args, stdin) in [
            ("body", &["body", "hunch"][..], Some("Original hunch text.\nSecond line.\n\nMore.\n")),
            ("source", &["source", "hunch", "Book (1950)", "--read", "full"][..], None),
            ("add", &["add", "Child", "--child-of", "hunch"][..], None),
            ("page", &["page"][..], Some("title: Child\nchild-of: hunch\n---\nText.\n")),
            ("files add", &["files", "add", fresh_s][..], None),
        ] {
            let o = w.logged(args, stdin);
            assert_refused(&w, &before, &log_before, &o, &format!("{label} / {cmd}"));
        }
    }

    // A valid legacy request without a `mode` field stays allowed as a free run.
    let legacy = World::new("legacy-req", Some(r#"{"request":"old free run","focus":"hunch"}"#));
    let o = legacy.agent(&["source", "other", "Legacy Book (1950)", "--read", "full"], None);
    assert!(o.status.success(), "legacy request should write other: {}", stderr(&o));
    let fresh = src.join("fresh.pdf");
    let o = legacy.agent(&["files", "add", fresh.to_str().unwrap()], None);
    assert!(o.status.success(), "legacy request should allow files add: {}", stderr(&o));
}

#[test]
fn outside_a_hunt_writing_commands_behave_as_today() {
    let w = World::new("outside-free", Some(r#"{"mode":"free","focus":"hunch"}"#));
    // Free run can edit `other`, rewrite `hunch` body, change `hunch`'s fields, and add 6 pages.
    let o = w.agent(&["body", "hunch"], Some("Rewritten freely.\n"));
    assert!(o.status.success(), "free body: {}", stderr(&o));
    let o = w.agent(&["settles", "hunch", "Updated settles"], None);
    assert!(o.status.success(), "free settles: {}", stderr(&o));
    let o = w.agent(&["rename", "other", "Renamed Office"], None);
    assert!(o.status.success(), "free rename other: {}", stderr(&o));
    for i in 1..=6 {
        let title = format!("Free Page {i}");
        let o = w.agent(&["add", &title, "--child-of", "parent"], None);
        assert!(o.status.success(), "free add {i}: {}", stderr(&o));
    }

    // By hand (no DELVE_AGENT_LOG): no cap and no hunt walls.
    let hand = World::new("by-hand", None);
    let o = hand.by_hand(&["body", "hunch"], Some("Hand edit.\n"));
    assert!(o.status.success(), "hand body: {}", stderr(&o));
    let o = hand.by_hand(&["merge", "other", "peer"], None);
    assert!(o.status.success(), "hand merge: {}", stderr(&o));
}
