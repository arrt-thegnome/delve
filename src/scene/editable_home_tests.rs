//! Step 10.8a-2: Scene/App Home routing, `runs_hot()` Depth-0 exemption,
//! chat question-check Home offer, and local `delve query` nothing-found Home id.

use std::fs;
use std::time::Instant;

use delve::depth;
use delve::graph;
use delve::local::fake::{Fake, FakeChat};
use delve::local::{Chat, Embedder, NOTHING_THRESHOLD};
use delve::testdir::TestDir;

use super::Scene;

fn make_library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(name);
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Truth rules\n\nFollow the sources.\n").unwrap();
    for (id, body) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), body).unwrap();
    }
    dir
}

/// Case 5: Missing-focus `relayout()`, `archive_centre()`, `put_back()`, and
/// `review_remove_row()` all fall back to `home_id()` in a real-Home library
/// with nested Home (`top` -> `t1` with `home: true` -> `c1`).
#[test]
fn scene_fallbacks_and_nested_home_routing() {
    let dir = make_library(
        "eh2-scene-fallbacks",
        &[
            ("top", "---\ntitle: Top\n---\n"),
            ("t1", "---\ntitle: Workspace\nhome: true\nparents:\n  - top\n---\n"),
            ("c1", "---\ntitle: Child One\nparents:\n  - t1\n---\n"),
            ("c2", "---\ntitle: Child Two\nparents:\n  - t1\n---\n"),
            ("ag1", "---\ntitle: Agent One\nfrom: agent\nparents:\n  - t1\n---\n"),
            ("ag2", "---\ntitle: Agent Two\nfrom: agent\nparents:\n  - t1\n---\n"),
        ],
    );
    let runs = TestDir::new("eh2-scene-runs");
    let run_dir = runs.join("1796951000");
    fs::create_dir_all(&run_dir).unwrap();
    fs::write(
        run_dir.join("request.json"),
        serde_json::json!({
            "request": "expand",
            "focus": "t1",
            "focus_title": "Workspace",
            "started": 1796951000u64,
            "research": dir.to_path_buf(),
            "mode": "expand",
            "model": "claude/claude-opus-5-5"
        })
        .to_string(),
    )
    .unwrap();
    for id in ["ag1", "ag2"] {
        let p = dir.join(format!("pages/{id}.md"));
        let text = fs::read_to_string(&p).unwrap();
        delve::agents::keep_copies(&run_dir, &[(p, None, Some(text))]);
    }

    let mut scene = Scene::new(dir.to_path_buf());
    scene.board.agents = delve::agents::Agents::new(runs.to_path_buf(), dir.to_path_buf());
    scene.board.agents.poll();
    let now = Instant::now();

    assert_eq!(scene.focus, "t1", "starts on nested Home");
    assert_eq!(scene.path, vec!["top", "t1"]);
    assert_eq!(depth::depth(&scene.graph, &scene.path), Some(1));

    // Navigating away and calling go_home() returns to nested Home `t1` with path ["top", "t1"].
    scene.go("c1", now, true);
    assert_eq!(scene.focus, "c1");
    scene.go_home(now, true);
    assert_eq!(scene.focus, "t1", "go_home must land on nested Home");
    assert_eq!(scene.path, vec!["top", "t1"]);
    assert_eq!(depth::depth(&scene.graph, &scene.path), Some(1));

    // (a) Missing-focus relayout() falls back to home_id() ("t1"), not "library".
    scene.go("c1", now, false);
    assert_eq!(scene.focus, "c1");
    fs::remove_file(dir.join("pages/c1.md")).unwrap();
    scene.graph = graph::load(&dir);
    scene.relayout();
    assert_eq!(scene.focus, "t1", "relayout on missing focus must fall back to home_id()");

    // (b) Archiving focused page with empty history falls back to home_id().
    scene.history.clear();
    scene.go("c2", now, false);
    assert_eq!(scene.focus, "c2");
    scene.archive_centre(now, "Press Delete again");
    scene.archive_centre(now, "Press Delete again");
    assert_eq!(scene.focus, "t1", "archive_centre must fall back to home_id()");

    // (c) Putting back an agent page with empty history falls back to home_id().
    scene.history.clear();
    scene.go("ag1", now, false);
    assert_eq!(scene.focus, "ag1");
    scene.put_back(now);
    assert_eq!(scene.focus, "t1", "put_back must fall back to home_id()");

    // (d) Review list Delete on focused agent page falls back to home_id().
    scene.history.clear();
    scene.go("ag2", now, false);
    assert_eq!(scene.focus, "ag2");
    scene.start_review();
    scene.review_remove_row();
    assert_eq!(scene.focus, "t1", "review_remove_row must fall back to home_id()");
}

/// Case 6: `runs_hot()` exempts Depth-0 top page and legacy `Kind::Root`,
/// but flags a nested Home page with >9 children.
#[test]
fn runs_hot_exempts_depth_zero_top_and_flags_nested_home() {
    let mut pages: Vec<(String, String)> = vec![("top".into(), "---\ntitle: Top\nhome: true\n---\n".into())];
    for i in 1..=12 {
        pages.push((format!("k{i}"), format!("---\ntitle: Kid {i}\nparents:\n  - top\n---\n")));
    }
    let refs: Vec<(&str, &str)> = pages.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let dir = make_library("eh2-runs-hot", &refs);

    let mut scene = Scene::new(dir.to_path_buf());
    assert_eq!(scene.focus, "top");
    assert_eq!(scene.runs_hot(), None, "Depth-0 top page with 12 children is exempt");

    // Move home: true onto nested k1 and give k1 12 children.
    delve::write::set_home(&scene.graph, "k1").unwrap();
    for i in 1..=12 {
        fs::write(dir.join(format!("pages/sub{i}.md")), format!("---\ntitle: Sub {i}\nparents:\n  - k1\n---\n")).unwrap();
    }
    scene.reload();
    let now = Instant::now();
    scene.go("top", now, false);
    assert_eq!(scene.runs_hot(), None, "Depth-0 top page stays exempt even when Home moved");
    scene.go("k1", now, false);
    assert_eq!(scene.runs_hot(), Some(12), "nested Home with 12 children must run hot");

    // Legacy library with Kind::Root and 12 children stays exempt.
    let mut legacy_pages: Vec<(String, String)> = Vec::new();
    for i in 1..=12 {
        legacy_pages.push((format!("lk{i}"), format!("---\ntitle: Legacy {i}\nparents:\n  - library\n---\n")));
    }
    let lrefs: Vec<(&str, &str)> = legacy_pages.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let legacy_dir = make_library("eh2-runs-hot-legacy", &lrefs);
    let legacy_scene = Scene::new(legacy_dir.to_path_buf());
    assert_eq!(legacy_scene.focus, graph::ROOT);
    assert_eq!(legacy_scene.runs_hot(), None, "legacy Kind::Root stays exempt");
}

/// Case 8c: `delve query` nothing-found command prints `delve ask <home_id> '...' --start`.
#[test]
fn local_query_nothing_found_suggests_home_id() {
    let dir = make_library(
        "eh2-query-home",
        &[
            ("my-home", "---\ntitle: My Home\nhome: true\n---\nkw-home welcome.\n"),
            ("near", "---\ntitle: Near miss\nparents:\n  - my-home\n---\nkw-n almost.\n"),
        ],
    );
    let state = TestDir::new("eh2-query-state");
    struct StateGuard;
    impl Drop for StateGuard {
        fn drop(&mut self) {
            delve::state::set_home(None);
        }
    }
    delve::state::set_home(Some(state.to_path_buf()));
    let _guard = StateGuard;

    let a = NOTHING_THRESHOLD - 0.02;
    let s = (1.0 - a * a).sqrt();
    let make_embed = move |_model: &str| -> Result<Box<dyn Embedder>, String> {
        Ok(Box::new(Fake::new("bge-m3", &[("kw-home", [0.0, 1.0, 0.0]), ("kw-n", [0.0, s, a]), ("kw-u", [0.0, 0.0, 1.0])])))
    };
    let idx_args: Vec<String> = ["index", "--dir", dir.to_str().unwrap()].iter().map(|x| x.to_string()).collect();
    let idx_opts = crate::cli::parse(&idx_args).unwrap();
    crate::cli::local::run_in(&idx_opts, false, &make_embed).unwrap();

    let q_args: Vec<String> = ["query", "kw-u", "sourdough?", "--dir", dir.to_str().unwrap()].iter().map(|x| x.to_string()).collect();
    let q_opts = crate::cli::parse(&q_args).unwrap();
    let chat = FakeChat::new("fake-chat", "unused");
    let make_chat = |_: &str| -> Result<Box<dyn Chat>, String> { Ok(Box::new(chat.clone())) };
    let out = crate::cli::local::query::run_in(&q_opts, false, &make_embed, &make_chat).unwrap();
    assert_eq!(out[1], "Ask it as a research run: delve ask my-home 'kw-u sourdough?' --start");
}
