//! Every test file that starts the `delve` program keeps it off the user's
//! own config and variables through `common::isolate` (retro 2026-12-06).

use delve::source_tree;

#[test]
fn every_test_that_starts_delve_isolates_it() {
    let repo = source_tree::repo();
    let mut checked = 0;
    // (The shared walk reads `tests/common/` too, which starts nothing.)
    for rel in source_tree::rust_files(&["tests"]) {
        if rel == "tests/spawn_isolation.rs" {
            continue;
        }
        let path = repo.join(&rel);
        let text = source_tree::read_in(repo, &rel);
        let starts = text.matches("Command::new(env!(\"CARGO_BIN_EXE_delve\"))").count();
        if starts == 0 {
            continue;
        }
        checked += 1;
        assert!(text.contains("mod common;"), "{}: starts delve without `mod common;`", path.display());
        assert!(
            text.matches("common::isolate(").count() >= starts,
            "{}: each Command::new(env!(\"CARGO_BIN_EXE_delve\")) needs common::isolate(&mut command)",
            path.display()
        );
    }
    assert!(checked >= 9, "found only {checked} test files that start delve");
}
