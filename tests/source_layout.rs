//! Refactor 1b (Dec 3 2026) + line-cap ratchet (Dec 7 2026): files stay small.
//! Production files stay under 1,200 lines (existing mega-files are pinned at
//! their current count until split), files over 300 lines keep tests in sibling
//! files, and README/PLAN stay concise.

use std::path::{Path, PathBuf};

use delve::source_tree::{self, first_test_block as first_inline_test_module};
use delve::testdir::TestDir;

/// Production-line ceiling for every non-legacy `.rs` file.
const PROD_LINES_MAX: usize = 1_200;

/// Total-line threshold above which inline `#[cfg(test)] mod ... {` blocks
/// belong in a sibling `*_tests.rs` or `tests.rs` file.
const INLINE_TESTS_MAX_LINES: usize = 300;

/// Legacy production files already above `PROD_LINES_MAX` on Dec 7 2026,
/// pinned at their exact production-line count (zero headroom). Never add new
/// files or raise a cap here; split new logic into submodules and lower or
/// remove entries as files are split. Empty since split 1i (plan 10.4i):
/// every production file is under the cap.
const PROD_LINES_LEGACY: &[(&str, usize)] = &[];

/// Files over `INLINE_TESTS_MAX_LINES` that still had an inline test module
/// on Dec 7 2026. No file joins this list; drop entries as tests move out.
const INLINE_TESTS_LEGACY: &[&str] = &[
    "crates/delve-explainer/src/canvas.rs",
    "crates/delve-explainer/src/patterns/loops.rs",
    "crates/delve-render/src/looks/mod.rs",
    "crates/delve-render/src/looks/silicon.rs",
    "crates/delve-render/src/motion.rs",
    "crates/delve-render/src/text.rs",
    "crates/delve-render/src/theme.rs",
    "crates/delve-render/src/themes.rs",
    "crates/ns-audio/src/decode.rs",
    "crates/ns-audio/src/engine.rs",
    "crates/ns-audio/src/peaks.rs",
    "crates/ns-audio/src/render.rs",
    "src/config.rs",
    "src/cost.rs",
    "src/debrief.rs",
    "src/health.rs",
    "src/lineage.rs",
    "src/matching.rs",
    "src/meanwhile.rs",
    "src/page.rs",
    "src/report.rs",
    "src/review.rs",
    "src/ripple.rs",
    "src/scene/bar.rs",
    "src/scene/caps.rs",
    "src/scene/connects.rs",
    "src/scene/cover.rs",
    "src/scene/fold.rs",
    "src/scene/line.rs",
    "src/scene/modal.rs",
    "src/scene/page_window.rs",
    "src/scene/panel.rs",
    "src/scene/player_pane.rs",
    "src/scene/reading.rs",
    "src/scene/runlog.rs",
    "src/scene/settings_pane.rs",
    "src/scene/signal.rs",
    "src/scene/sizes.rs",
    "src/scene/style.rs",
    "src/settings.rs",
    "src/sync.rs",
    "src/timeline.rs",
];

/// The heavy production files whose tests live next to them, each with the
/// line that points at that file.
const SPLIT: &[(&str, &str)] = &[
    ("src/scene.rs", "mod tests;"),
    // (src/main.rs's tests went with its code in refactor 3a.)
    ("src/app.rs", "mod tests;"),
    ("src/cli/mod.rs", "mod tests;"),
    ("src/scene/debrief_pane.rs", "mod tests;"),
    ("src/scene/health_pane.rs", "mod tests;"),
    ("src/scene/timeline.rs", "mod tests;"),
    ("src/scene/lineage.rs", "mod tests;"),
    // (src/write.rs became src/write/ in refactor 3d.)
    ("src/write/mod.rs", "mod tests;"),
    ("src/agents.rs", "mod tests;"),
    // (src/models.rs became src/models/ in phase 5d.)
    ("src/models/mod.rs", "mod tests;"),
    // Their tests moved out in the 10.4 splits.
    ("src/graph.rs", "mod tests;"),
    ("src/scene/draw.rs", "mod tests;"),
    ("src/scene/chat.rs", "mod tests;"),
    ("crates/delve-render/src/looks/silicon_rig.rs", "mod tests;"),
    ("crates/delve-render/src/plex.rs", "mod tests;"),
    ("crates/delve-render/src/gpu.rs", "mod tests;"),
];

fn read(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn the_heavy_files_keep_no_inline_test_block() {
    let mut wrong = Vec::new();
    for (file, line) in SPLIT {
        let text = read(file);
        if text.contains(concat!("mod tests ", "{")) {
            wrong.push(format!("{file}: an inline `mod tests {{` block"));
        }
        if !text.lines().any(|l| l.trim().ends_with(line)) {
            wrong.push(format!("{file}: no `{line}` pointing at its sibling test file"));
        }
    }
    assert!(wrong.is_empty(), "move these tests to a sibling file:\n{}", wrong.join("\n"));
}

#[test]
fn the_readme_is_under_20_kb() {
    let size = read("README.md").len();
    assert!(size < 20 * 1024, "README.md is {size} bytes: move detail to docs/reference/");
}

#[test]
fn the_readme_links_its_reference_pages() {
    let readme = read("README.md");
    for page in ["docs/reference/ui-and-views.md", "docs/reference/agents-and-cli.md", "docs/reference/explainers-and-phone.md"] {
        assert!(readme.contains(page), "README.md links {page}");
        assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join(page).is_file(), "{page} exists");
    }
}

#[test]
fn the_plan_is_valid_and_under_30_kb() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let plan_md = root.join("PLAN.md");
    if plan_md.is_file() {
        let size = std::fs::metadata(&plan_md).expect("PLAN.md metadata").len();
        assert!(size <= 30 * 1024, "PLAN.md is {size} bytes (cap 30 KB): archive old sections to docs/archive/");
    }
    let plan_json = root.join("docs/plan.json");
    if !plan_json.is_file() {
        return; // stripped on public OSS exports
    }
    let text = std::fs::read_to_string(&plan_json).expect("read docs/plan.json");
    let v: serde_json::Value = serde_json::from_str(&text).expect("docs/plan.json must be valid JSON");
    assert_eq!(v.get("version").and_then(|x| x.as_u64()), Some(1), "plan.json version must be 1");
    let steps = v.get("steps").and_then(|x| x.as_array()).expect("plan.json steps must be an array");
    assert!(!steps.is_empty(), "plan.json steps must not be empty");

    let mut known = std::collections::HashSet::new();
    if let Some(done) = v.get("completedIds").and_then(|x| x.as_array()) {
        for id in done {
            let s = id.as_str().expect("completedIds entries must be strings");
            assert!(known.insert(s.to_string()), "duplicate completedId: {s}");
        }
    }
    let mut step_ids = std::collections::HashSet::new();
    for s in steps {
        let id = s.get("id").and_then(|x| x.as_str()).expect("each step needs string id");
        assert!(step_ids.insert(id.to_string()), "duplicate step id: {id}");
        assert!(known.insert(id.to_string()), "step id collides with completedIds: {id}");
        let title = s.get("title").and_then(|x| x.as_str()).unwrap_or("").trim();
        assert!(!title.is_empty(), "step {id} needs non-empty title");
        if let Some(brief) = s.get("brief").and_then(|x| x.as_str()) {
            assert!(root.join(brief).is_file(), "step {id}: brief file not found ({brief})");
        }
    }
    for s in steps {
        let id = s.get("id").and_then(|x| x.as_str()).unwrap_or("");
        if let Some(after) = s.get("after").and_then(|x| x.as_array()) {
            for dep in after {
                let d = dep.as_str().expect("after entries must be strings");
                assert_ne!(d, id, "step {id} cannot depend on itself");
                assert!(known.contains(d), "step {id}: after references unknown step {d}");
            }
        }
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Production `.rs` files under `src/` and `crates/` of `repo`, through the
/// shared walk (`delve::source_tree`), skipping `tests/` folders as well as
/// sibling `tests.rs` / `*_tests.rs` (`source_tree::is_test_file`) and this
/// rule's own `*_fake.rs`.
fn production_files_in(repo: &Path) -> Vec<String> {
    source_tree::rust_files_in(repo, &["src", "crates"])
        .into_iter()
        .filter(|rel| !rel.split('/').rev().skip(1).any(|folder| folder == "tests"))
        .filter(|rel| !source_tree::is_test_file(rel) && !rel.ends_with("_fake.rs"))
        .collect()
}

fn all_production_files() -> Vec<String> {
    production_files_in(&root())
}

/// Lines before the first inline test block (`source_tree::first_test_block`).
fn production_lines(text: &str) -> usize {
    first_inline_test_module(text).unwrap_or_else(|| text.lines().count())
}

/// Each production file of `repo` over its cap, one line each.
fn over_the_cap(repo: &Path) -> Vec<String> {
    let mut over = Vec::new();
    for rel in production_files_in(repo) {
        let lines = production_lines(&source_tree::read_in(repo, &rel));
        let limit = PROD_LINES_LEGACY.iter().find(|(name, _)| *name == rel).map_or(PROD_LINES_MAX, |(_, cap)| *cap);
        if lines > limit {
            over.push(format!("{rel}: {lines} production lines (cap {limit}); split new code into a submodule"));
        }
    }
    over
}

#[test]
fn production_files_stay_under_the_line_cap() {
    let files = all_production_files();
    assert!(files.len() > 100, "found only {} production files", files.len());
    let over = over_the_cap(&root());
    assert!(over.is_empty(), "production file line-cap ratchet failed:\n{}", over.join("\n"));
}

/// 10.5a: a file over the cap three folders down, after a `mod tests;`
/// line, is reported; the same lines inside an inline test block aren't
/// counted. And the walk still skips `tests/` folders and test files.
#[test]
fn the_line_cap_reads_nested_files_and_skips_test_blocks() {
    let dir = TestDir::new("line-cap-plant");
    let long = "fn f() {}\n".repeat(PROD_LINES_MAX);
    let files = [
        ("src/a/b/c.rs", format!("#[cfg(test)]\nmod tests;\n{long}")),
        ("crates/x/src/d.rs", format!("fn a() {{}}\n#[cfg(test)]\nmod tests {{\n{long}}}\n")),
        ("crates/x/tests/e.rs", long.clone()),
        ("src/a/b/tests.rs", long.clone()),
        ("src/a/b/c_fake.rs", long.clone()),
    ];
    for (rel, text) in &files {
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(dir.join(rel), text).unwrap();
    }
    assert_eq!(production_files_in(&dir), vec!["crates/x/src/d.rs", "src/a/b/c.rs"]);
    assert_eq!(over_the_cap(&dir), vec![format!("src/a/b/c.rs: {} production lines (cap {PROD_LINES_MAX}); split new code into a submodule", PROD_LINES_MAX + 2)]);
}

#[test]
fn legacy_line_caps_are_current_and_unique() {
    let mut seen = std::collections::HashSet::new();
    let mut stale = Vec::new();
    for (name, cap) in PROD_LINES_LEGACY {
        assert!(seen.insert(*name), "duplicate PROD_LINES_LEGACY entry: {name}");
        assert!(*cap > PROD_LINES_MAX, "{name} cap ({cap}) <= {PROD_LINES_MAX}: drop it from PROD_LINES_LEGACY");
        let path = root().join(name);
        if !path.is_file() {
            stale.push(format!("{name}: file no longer exists; drop it from PROD_LINES_LEGACY"));
            continue;
        }
        let lines = production_lines(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}")));
        if lines <= PROD_LINES_MAX {
            stale.push(format!("{name}: now {lines} lines (<= {PROD_LINES_MAX}); drop it from PROD_LINES_LEGACY"));
        }
    }
    assert!(stale.is_empty(), "update PROD_LINES_LEGACY:\n{}", stale.join("\n"));
}

#[test]
fn files_over_300_lines_keep_inline_tests_out() {
    let files = all_production_files();
    let mut seen = std::collections::HashSet::new();
    let mut stale = Vec::new();
    for name in INLINE_TESTS_LEGACY {
        assert!(seen.insert(*name), "duplicate INLINE_TESTS_LEGACY entry: {name}");
        let path = root().join(name);
        if !path.is_file() {
            stale.push(format!("{name}: file no longer exists; drop it from INLINE_TESTS_LEGACY"));
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let total = text.lines().count();
        if total <= INLINE_TESTS_MAX_LINES || first_inline_test_module(&text).is_none() {
            stale.push(format!("{name}: no longer has inline tests over {INLINE_TESTS_MAX_LINES} lines; drop it from INLINE_TESTS_LEGACY"));
        }
    }
    assert!(stale.is_empty(), "update INLINE_TESTS_LEGACY:\n{}", stale.join("\n"));

    let mut wrong = Vec::new();
    for rel in files {
        if seen.contains(rel.as_str()) {
            continue;
        }
        let text = source_tree::read_in(&root(), &rel);
        let total = text.lines().count();
        if total > INLINE_TESTS_MAX_LINES && first_inline_test_module(&text).is_some() {
            wrong.push(format!("{rel}: {total} lines with inline test module; move tests to a sibling *_tests.rs or tests.rs file"));
        }
    }
    assert!(wrong.is_empty(), "inline tests in files over {INLINE_TESTS_MAX_LINES} lines:\n{}", wrong.join("\n"));
}

#[test]
fn inline_test_detector_handles_variants() {
    let plain = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n";
    assert_eq!(first_inline_test_module(plain), Some(1));
    assert_eq!(production_lines(plain), 1);

    let named = "fn a() {}\nfn b() {}\n#[cfg(test)]\nmod title_tests {\n}\n";
    assert_eq!(first_inline_test_module(named), Some(2));
    assert_eq!(production_lines(named), 2);

    let with_attr = "fn a() {}\n#[cfg(test)]\n#[allow(dead_code)]\npub(crate) mod tests {\n}\n";
    assert_eq!(first_inline_test_module(with_attr), Some(1));

    let cfg_all = "fn a() {}\n#[cfg(all(test, unix))]\nmod unix_tests {\n}\n";
    assert_eq!(first_inline_test_module(cfg_all), Some(1));

    let cfg_all_second = "fn a() {}\n#[cfg(all(unix, test))]\nmod unix_tests {\n}\n";
    assert_eq!(first_inline_test_module(cfg_all_second), Some(1));

    let cfg_all_feature = "fn a() {}\n#[cfg(all(feature = \"gui\", test))]\nmod gui_tests {\n}\n";
    assert_eq!(first_inline_test_module(cfg_all_feature), Some(1));

    let cfg_all_prefix_only = "fn a() {}\n#[cfg(all(testing, unix))]\nmod helper {\n}\n";
    assert_eq!(first_inline_test_module(cfg_all_prefix_only), None);

    let cfg_not_test = "fn a() {}\n#[cfg(all(not(test), unix))]\nmod prod_only {\n}\n";
    assert_eq!(first_inline_test_module(cfg_not_test), None);

    let non_test_mod = "fn a() {\n    #[cfg(test)]\n    {\n        let _ = 1;\n    }\n}\nmod unix_impl {\n}\n";
    assert_eq!(first_inline_test_module(non_test_mod), None);
    assert_eq!(production_lines(non_test_mod), 8);

    let external_mod = "fn a() {}\n#[cfg(test)]\nmod tests;\n";
    assert_eq!(first_inline_test_module(external_mod), None);
    assert_eq!(production_lines(external_mod), 3);
}
