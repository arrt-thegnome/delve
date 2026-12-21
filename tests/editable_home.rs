//! Step 10.8a-1: Editable Home 1a — `home: true` in the graph, Depth 0
//! anchoring, Health topics, `write::set_home`, archive/merge protection, and
//! `delve home` CLI.

mod common;

use std::fs;
use std::process::{Command, Output};
use std::time::SystemTime;

use delve::depth;
use delve::graph::{self, Kind};
use delve::health;
use delve::testdir::TestDir;
use delve::write;

fn delve_cmd() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_delve"));
    common::isolate(&mut cmd);
    cmd
}

fn run_delve(args: &[&str]) -> Output {
    delve_cmd().args(args).output().expect("run delve")
}

fn make_library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Truth rules\n\nFollow the sources.\n").unwrap();
    for (id, body) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), body).unwrap();
    }
    dir
}

/// Case 1: Real Home page detaches `README.md`.
#[test]
fn real_home_detaches_readme_and_scan_show_use_it() {
    let dir = make_library(
        "eh-real-home",
        &[(
            "home",
            "---\ntitle: My Library\nhome: true\n---\nWelcome home.\n",
        )],
    );
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "problems: {:?}", g.problems);
    assert!(g.get(graph::ROOT).is_none(), "synthetic root should not exist");
    assert!(!g.has_synthetic_root());
    assert_eq!(g.home_id(), "home");
    assert!(g.is_home("home"));
    assert!(g.get("home").unwrap().home);

    let scan = run_delve(&["scan", "--dir", dir.to_str().unwrap()]);
    assert!(scan.status.success(), "stderr: {}", String::from_utf8_lossy(&scan.stderr));
    let scan_out = String::from_utf8_lossy(&scan.stdout);
    assert!(scan_out.contains("0 problems"), "scan_out: {scan_out}");
    assert!(!scan_out.contains("and the root"), "scan_out should omit 'and the root': {scan_out}");

    let show = run_delve(&["show", "--dir", dir.to_str().unwrap()]);
    assert!(show.status.success(), "stderr: {}", String::from_utf8_lossy(&show.stderr));
    let show_out = String::from_utf8_lossy(&show.stdout);
    assert!(show_out.contains("My Library"), "show_out: {show_out}");
}

/// Case 2: Legacy library fallback unchanged.
#[test]
fn legacy_library_fallback_keeps_synthetic_root_depth_and_health() {
    let dir = make_library(
        "eh-legacy",
        &[
            ("topic", "---\ntitle: Topic One\nparents:\n  - library\n---\nA topic.\n"),
            ("claim", "---\ntitle: A Claim\nkind: claim\nparents:\n  - topic\n---\nDetail.\n"),
        ],
    );
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "problems: {:?}", g.problems);
    assert_eq!(g.get(graph::ROOT).map(|t| t.kind), Some(Kind::Root));
    assert!(g.has_synthetic_root());
    assert_eq!(g.home_id(), graph::ROOT);
    assert!(g.is_home(graph::ROOT));
    assert_eq!(depth::depth(&g, &["library".into(), "topic".into()]), Some(1));

    let h = health::health(&g, SystemTime::now(), None);
    let topics: Vec<(&str, usize)> = h.topics.iter().map(|t| (t.page.id.as_str(), t.pages)).collect();
    assert_eq!(topics, vec![("topic", 1)]);

    let scan = run_delve(&["scan", "--dir", dir.to_str().unwrap()]);
    assert!(scan.status.success());
    let scan_out = String::from_utf8_lossy(&scan.stdout);
    assert!(scan_out.contains("pages and the root"), "legacy scan should keep 'and the root': {scan_out}");
}

/// Case 3: Nested Home keeps Depth 0 & Health topics unchanged.
#[test]
fn nested_home_keeps_depth_zero_and_health_topics_unchanged() {
    let mut pages: Vec<(String, String)> = vec![
        ("top".into(), "---\ntitle: Top Index\nhome: true\nkind: claim\n---\nTop.\n".into()),
        ("t1".into(), "---\ntitle: Topic Alpha\nparents:\n  - top\n---\nAlpha.\n".into()),
        ("t2".into(), "---\ntitle: Topic Beta\nparents:\n  - top\n---\nBeta.\n".into()),
        ("c1".into(), "---\ntitle: Claim One\nkind: claim\nparents:\n  - t1\n---\nC1.\n".into()),
        ("c2".into(), "---\ntitle: Claim Two\nkind: claim\nparents:\n  - t2\n---\nC2.\n".into()),
    ];
    // Give `top` > LONG_BUS children so we also verify `top` is excluded from `hot` and `biggest`.
    for i in 3..=11 {
        pages.push((
            format!("t{i}"),
            format!("---\ntitle: Extra {i}\nparents:\n  - top\n---\nExtra.\n"),
        ));
    }
    let refs: Vec<(&str, &str)> = pages.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let dir = make_library("eh-nested-home", &refs);

    let g_before = graph::load(&dir);
    assert_eq!(g_before.home_id(), "top");
    let h_before = health::health(&g_before, SystemTime::now(), None);

    write::set_home(&g_before, "t1").expect("move home to nested t1");
    let g = graph::load(&dir);
    assert_eq!(g.home_id(), "t1");
    assert_eq!(g.top_ids(), vec!["top".to_string()]);
    assert!(g.is_top("top"));
    assert!(!g.is_top("t1"));

    let p_t1 = depth::path(&g, "t1", &[]);
    assert_eq!(p_t1, vec!["top".to_string(), "t1".to_string()]);
    assert_eq!(depth::depth(&g, &p_t1), Some(1));
    let p_c1 = depth::path(&g, "c1", &[]);
    assert_eq!(depth::depth(&g, &p_c1), Some(2));

    let h = health::health(&g, SystemTime::now(), None);
    assert_eq!(h.topics, h_before.topics, "Health.topics must not change when Home moves to nested page");
    assert_eq!(h.untopiced, 0, "top must be excluded from untopiced");
    assert!(!h.orphans.iter().any(|n| n.id == "top"), "top must not be in orphans");
    assert!(!h.hot.iter().any(|b| b.page.id == "top"), "top must not be in hot buses");
    assert!(!h.biggest.iter().any(|b| b.page.id == "top"), "top must not be in biggest buses");
    assert!(!h.strays.iter().any(|n| n.id == "top"), "top must not be in strays");
}

/// Case 4: Parentless Home with 0 children vs. unlinked orphan & parent cycle.
#[test]
fn lone_home_is_depth_zero_while_orphan_and_cycle_have_no_depth() {
    let dir = make_library(
        "eh-lone-orphan-cycle",
        &[
            ("home", "---\ntitle: Home\nhome: true\n---\nHome.\n"),
            ("loner", "---\ntitle: Loner\n---\nUnlinked.\n"),
            ("a", "---\ntitle: Cycle A\nparents:\n  - b\n---\nA.\n"),
            ("b", "---\ntitle: Cycle B\nparents:\n  - a\n---\nB.\n"),
        ],
    );
    let g = graph::load(&dir);
    assert_eq!(g.home_id(), "home");
    assert_eq!(g.top_ids(), vec!["home".to_string()]);

    let p_home = depth::path(&g, "home", &[]);
    assert_eq!(depth::depth(&g, &p_home), Some(0));

    let p_loner = depth::path(&g, "loner", &[]);
    assert_eq!(depth::depth(&g, &p_loner), None);

    let p_a = depth::path(&g, "a", &[]);
    assert_eq!(depth::depth(&g, &p_a), None);
    let p_b = depth::path(&g, "b", &[]);
    assert_eq!(depth::depth(&g, &p_b), None);

    let h = health::health(&g, SystemTime::now(), None);
    assert!(!h.orphans.iter().any(|n| n.id == "home"), "home must not be an orphan");
    assert!(h.orphans.iter().any(|n| n.id == "loner"), "loner must be an orphan");
    assert_eq!(h.untopiced, 3, "only loner, a, b are untopiced; home is excluded");
}

/// Case 5: Multiple `home: true` pages warning & deterministic winner.
#[test]
fn multiple_homes_deterministic_winner_and_warning() {
    // Subcase A: alpha & beta -> alpha wins.
    let dir_ab = make_library(
        "eh-multi-ab",
        &[
            ("beta", "---\ntitle: Beta\nhome: true\n---\nBeta.\n"),
            ("alpha", "---\ntitle: Alpha\nhome: true\n---\nAlpha.\n"),
        ],
    );
    let g_ab = graph::load(&dir_ab);
    assert!(g_ab.problems.is_empty(), "multiple-homes is a warning, not a problem: {:?}", g_ab.problems);
    assert_eq!(g_ab.home_id(), "alpha");
    let mh: Vec<_> = g_ab.warnings.iter().filter(|w| w.kind == "multiple-homes").collect();
    assert_eq!(mh.len(), 1);
    assert_eq!(mh[0].page, "beta");
    assert_eq!(mh[0].other, "alpha");

    // Subcase B: alpha & home -> "home" wins over lexicographically earlier "alpha".
    let dir_ah = make_library(
        "eh-multi-ah",
        &[
            ("alpha", "---\ntitle: Alpha\nhome: true\n---\nAlpha.\n"),
            ("home", "---\ntitle: Home\nhome: true\n---\nHome.\n"),
        ],
    );
    let g_ah = graph::load(&dir_ah);
    assert_eq!(g_ah.home_id(), "home");
    let mh: Vec<_> = g_ah.warnings.iter().filter(|w| w.kind == "multiple-homes").collect();
    assert_eq!(mh.len(), 1);
    assert_eq!(mh[0].page, "alpha");
    assert_eq!(mh[0].other, "home");

    let scan = run_delve(&["scan", "--warnings", "--dir", dir_ah.to_str().unwrap()]);
    assert!(scan.status.success(), "scan --warnings should exit 0");
    let out = String::from_utf8_lossy(&scan.stdout);
    assert!(out.contains("multiple-homes"), "out: {out}");
}

/// Case 6: Bad `home:` value & `list: true` refusal.
#[test]
fn bad_home_value_and_list_page_home_are_problems() {
    let dir = make_library(
        "eh-bad-home",
        &[
            ("bad", "---\ntitle: Bad\nhome: maybe\n---\nText.\n"),
            ("reading", "---\ntitle: To read\nlong: true\nlist: true\nhome: true\n---\n- [bad](bad.md)\n"),
        ],
    );
    let g = graph::load(&dir);
    assert!(!g.get("bad").unwrap().home);
    assert!(!g.get("reading").unwrap().home);
    assert!(g.has_synthetic_root(), "neither invalid home should detach synthetic root");
    assert!(
        g.problems.iter().any(|p| p.contains("home 'maybe'")),
        "expected bad home problem, got: {:?}",
        g.problems
    );
    assert!(
        g.problems.iter().any(|p| p.contains("list page") && p.contains("Home")),
        "expected list-page Home problem, got: {:?}",
        g.problems
    );
}

/// Case 7: `write::set_home` atomic move, undo, and cleanup.
#[test]
fn set_home_atomic_move_undo_and_multiple_homes_cleanup() {
    let dir = make_library(
        "eh-set-home",
        &[
            ("top", "---\ntitle: Top\nhome: true\n---\nTop.\n"),
            ("t1", "---\ntitle: Topic One\nparents:\n  - top\n---\nT1.\n"),
        ],
    );
    let g = graph::load(&dir);
    let change = write::set_home(&g, "t1").expect("set_home to t1");
    let g2 = graph::load(&dir);
    assert_eq!(g2.home_id(), "t1");
    assert!(!g2.get("top").unwrap().home);
    assert!(g2.get("t1").unwrap().home);

    change.undo().expect("undo set_home");
    let g3 = graph::load(&dir);
    assert_eq!(g3.home_id(), "top");
    assert!(g3.get("top").unwrap().home);
    assert!(!g3.get("t1").unwrap().home);

    // Multiple-homes cleanup: set_home clears extra home: true lines.
    let dir_m = make_library(
        "eh-set-home-cleanup",
        &[
            ("alpha", "---\ntitle: Alpha\nhome: true\n---\nA.\n"),
            ("beta", "---\ntitle: Beta\nhome: true\n---\nB.\n"),
        ],
    );
    let gm = graph::load(&dir_m);
    assert!(gm.warnings.iter().any(|w| w.kind == "multiple-homes"));
    write::set_home(&gm, "alpha").expect("set_home should clean up extra home: true");
    let gm2 = graph::load(&dir_m);
    assert_eq!(gm2.home_id(), "alpha");
    assert!(gm2.get("alpha").unwrap().home);
    assert!(!gm2.get("beta").unwrap().home);
    assert!(!gm2.warnings.iter().any(|w| w.kind == "multiple-homes"));
}

/// Case 8: `write::set_home` refusals.
#[test]
fn set_home_refusals() {
    let dir = make_library(
        "eh-refusals",
        &[
            ("home", "---\ntitle: Home\nhome: true\n---\nHome.\n"),
            ("other", "---\ntitle: Other\n---\nOther.\n"),
            ("reading", "---\ntitle: To read\nlong: true\nlist: true\n---\n- [other](other.md)\n"),
        ],
    );
    let g = graph::load(&dir);

    // Unknown ID.
    assert!(write::set_home(&g, "missing").is_err());
    // List page.
    assert!(write::set_home(&g, "reading").is_err());
    // Already sole Home.
    assert!(write::set_home(&g, "home").is_err());

    // Kind::Root in legacy library.
    let legacy = make_library("eh-refusal-legacy", &[("a", "---\ntitle: A\n---\nA.\n")]);
    let gl = graph::load(&legacy);
    assert!(write::set_home(&gl, graph::ROOT).is_err());

    // Agent refusal via write::for_review() on a dedicated thread so thread-local doesn't leak.
    let g_clone = g.clone();
    let agent_res = std::thread::spawn(move || {
        write::for_review();
        write::set_home(&g_clone, "other")
    })
    .join()
    .unwrap();
    assert!(agent_res.is_err(), "set_home must refuse when by_agent()");

    // Agent refusal via CLI with DELVE_AGENT set.
    let mut cmd = delve_cmd();
    cmd.current_dir(&dir)
        .env("DELVE_AGENT", dir.as_os_str())
        .args(["home", "other"]);
    let out = cmd.output().expect("run delve home under DELVE_AGENT");
    assert!(!out.status.success(), "CLI delve home ID must fail under DELVE_AGENT");
}

/// Case 9: Archive & merge protection for Home, Depth-0 top page, and top-level topic.
#[test]
fn archive_and_merge_protect_home_top_and_topics() {
    let dir = make_library(
        "eh-protect",
        &[
            ("top", "---\ntitle: Top\nhome: true\n---\nTop.\n"),
            ("topic", "---\ntitle: Topic\nparents:\n  - top\n---\nTopic.\n"),
            ("leaf", "---\ntitle: Leaf\nparents:\n  - topic\n---\nLeaf.\n"),
            ("keep", "---\ntitle: Keep\nparents:\n  - topic\n---\nKeep.\n"),
        ],
    );
    let g = graph::load(&dir);

    // Can't archive current Home.
    assert!(write::archive(&dir, &g, "top").is_err());
    // Can't merge away current Home, Depth-0 top, or top-level topic.
    assert!(write::propose_merge(&g, "top", "keep").is_err());
    assert!(write::propose_merge(&g, "topic", "keep").is_err());

    // Move Home to leaf: now leaf is protected as Home, top is still protected as Depth-0 top,
    // and top can be archived only if not Home (wait: top is no longer Home so archive allows it).
    write::set_home(&g, "leaf").expect("move home to leaf");
    let g2 = graph::load(&dir);
    assert!(write::archive(&dir, &g2, "leaf").is_err(), "new Home cannot be archived");
    assert!(write::propose_merge(&g2, "leaf", "keep").is_err(), "nested Home cannot merge away");
    assert!(write::propose_merge(&g2, "top", "keep").is_err(), "Depth-0 top cannot merge away");
    assert!(write::propose_merge(&g2, "topic", "keep").is_err(), "top-level topic cannot merge away");

    // Old Home (`top`) can now be archived once Home moved elsewhere.
    write::archive(&dir, &g2, "top").expect("old Home can be archived after moving Home");
}

/// Case 10: `delve home` CLI (read, set, `--json`, `--fresh` rejection).
#[test]
fn delve_home_cli_read_set_json_and_fresh_rejection() {
    let real = make_library(
        "eh-cli-real",
        &[
            ("top", "---\ntitle: Top Page\nhome: true\n---\nTop.\n"),
            ("t1", "---\ntitle: Topic One\nparents:\n  - top\n---\nT1.\n"),
        ],
    );
    let legacy = make_library("eh-cli-legacy", &[("a", "---\ntitle: A\n---\nA.\n")]);

    // Read real Home (text).
    let out = run_delve(&["home", "--dir", real.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "Top Page [top]");

    // Read legacy Home (text).
    let out = run_delve(&["home", "--dir", legacy.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "Library [library] (legacy README root)"
    );

    // Read real Home (--json).
    let out = run_delve(&["home", "--json", "--dir", real.to_str().unwrap()]);
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert_eq!(v["id"], "top");
    assert_eq!(v["title"], "Top Page");
    assert_eq!(v["legacy_root"], false);

    // Read legacy Home (--json).
    let out = run_delve(&["home", "--json", "--dir", legacy.to_str().unwrap()]);
    assert!(out.status.success());
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert_eq!(v["id"], "library");
    assert_eq!(v["title"], "Library");
    assert_eq!(v["legacy_root"], true);

    // Set Home (text).
    let out = run_delve(&["home", "t1", "--dir", real.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert!(!String::from_utf8_lossy(&out.stdout).trim().is_empty());
    assert_eq!(graph::load(&real).home_id(), "t1");

    // Set Home (--json).
    let out = run_delve(&["home", "top", "--json", "--dir", real.to_str().unwrap()]);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert_eq!(v["id"], "top");
    assert_eq!(v["title"], "Top Page");
    assert!(v["what"].as_str().is_some_and(|s| !s.is_empty()));

    // --fresh rejection.
    let out = run_delve(&["--fresh", "home"]);
    assert!(!out.status.success(), "delve --fresh home must be rejected");
}

/// Case 11: `pages/library.md` allowed when real Home exists.
#[test]
fn pages_library_md_allowed_when_real_home_exists() {
    let dir = make_library(
        "eh-library-page",
        &[
            ("home", "---\ntitle: Home\nhome: true\n---\nHome.\n"),
            ("library", "---\ntitle: Library of Alexandria\n---\nAncient library.\n"),
        ],
    );
    let g = graph::load(&dir);
    assert!(g.problems.is_empty(), "problems: {:?}", g.problems);
    let lib = g.get("library").expect("pages/library.md should load");
    assert_eq!(lib.kind, Kind::Thought);
    assert_eq!(lib.title, "Library of Alexandria");

    // `write::add` (via `new_id`) does not block "library" when `!has_synthetic_root()`.
    let dir2 = make_library("eh-new-id-library", &[("home", "---\ntitle: Home\nhome: true\n---\nHome.\n")]);
    let g2 = graph::load(&dir2);
    let (id, _change) = write::add(&dir2, &g2, "Library", None, false).expect("add Library page");
    assert_eq!(id, "library");
}

/// Case 12 (part): `multiple-homes` is registered in `WARNING_KINDS`.
#[test]
fn multiple_homes_warning_kind_is_registered() {
    assert!(
        graph::WARNING_KINDS.iter().any(|(k, _)| *k == "multiple-homes"),
        "multiple-homes must be in WARNING_KINDS"
    );
}
