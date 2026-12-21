//! The shared walk on small `TestDir` trees, and the shared cut on small
//! texts: every shape `layer_guard`, `tests/source_layout.rs` and the colour
//! guard knew between them.

use super::*;
use crate::testdir::TestDir;

/// A tree with `files` (relative path, text) written under it.
fn tree(name: &str, files: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(name);
    for (rel, text) in files {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

// ---- the walk ----

#[test]
fn the_walk_finds_a_file_three_folders_deep() {
    let dir = tree("walk-deep", &[("src/a/b/c.rs", ""), ("src/top.rs", "")]);
    assert_eq!(rust_files_in(&dir, &["src"]), vec!["src/a/b/c.rs", "src/top.rs"]);
}

#[test]
fn the_walk_skips_target_and_git_at_any_depth() {
    let dir = tree("walk-skip", &[("src/kept.rs", ""), ("src/target/t.rs", ""), ("src/a/target/t.rs", ""), ("src/.git/g.rs", ""), ("src/a/b/.git/g.rs", ""), ("src/a/targets/kept.rs", "")]);
    assert_eq!(rust_files_in(&dir, &["src"]), vec!["src/a/targets/kept.rs", "src/kept.rs"]);
}

#[test]
fn the_walk_is_sorted_with_slash_paths_relative_to_its_root() {
    let dir = tree("walk-sorted", &[("src/z.rs", ""), ("src/b/a.rs", ""), ("src/a.rs", ""), ("crates/x/src/m.rs", "")]);
    let found = rust_files_in(&dir, &["src", "crates"]);
    assert_eq!(found, vec!["crates/x/src/m.rs", "src/a.rs", "src/b/a.rs", "src/z.rs"]);
    assert!(found.iter().all(|f| !f.starts_with('/') && !f.contains('\\')), "{found:?}");
}

#[test]
fn the_walk_takes_a_single_file_as_a_root_and_reads_each_file_once() {
    let dir = tree("walk-file", &[("src/scene.rs", ""), ("src/scene/a.rs", "")]);
    assert_eq!(rust_files_in(&dir, &["src/scene.rs", "src/scene", "src"]), vec!["src/scene.rs", "src/scene/a.rs"]);
}

#[test]
fn the_walk_of_any_files_keeps_every_kind_and_rust_keeps_rs() {
    let dir = tree("walk-kinds", &[("docs/a.md", ""), ("docs/b/c.rs", ""), ("docs/target/d.md", "")]);
    assert_eq!(files_in(&dir, &["docs"]), vec!["docs/a.md", "docs/b/c.rs"]);
    assert_eq!(rust_files_in(&dir, &["docs"]), vec!["docs/b/c.rs"]);
}

#[test]
fn a_missing_root_panics() {
    let dir = tree("walk-missing", &[("src/a.rs", "")]);
    assert!(std::panic::catch_unwind(|| rust_files_in(&dir, &["crates"])).is_err());
}

#[test]
fn sources_are_cut() {
    let dir = tree("walk-sources", &[("src/a/b/c.rs", "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n")]);
    assert_eq!(sources_in(&dir, &["src"]), vec![("src/a/b/c.rs".to_string(), "fn a() {}\n\n\n\n\n".to_string())]);
}

#[test]
fn test_files_are_a_sibling_tests_rs_or_a_tests_suffix() {
    assert!(is_test_file("src/scene/tests.rs"));
    assert!(is_test_file("tests.rs"));
    assert!(is_test_file("src/api_tests.rs"));
    assert!(!is_test_file("src/scene/contests.rs"));
    assert!(!is_test_file("src/scene/tests_helper.rs"));
    assert!(!is_test_file("src/models/claude_fake.rs"), "a fake is the line caps' own skip");
}

// ---- the cut ----

/// `code_before_tests(text)` cuts the block (no `in_test`), keeps what
/// follows, and keeps the line count.
fn cuts(shape: &str, block: &str) {
    let text = format!("fn a() {{}}\n{block}fn after() {{}}\n");
    let code = code_before_tests(&text);
    assert!(!code.contains("in_test"), "{shape}: the block is cut:\n{code}");
    assert!(code.contains("fn a() {}") && code.contains("fn after()"), "{shape}: code around it stays:\n{code}");
    assert_eq!(code.lines().count(), text.lines().count(), "{shape}: line numbers kept");
    assert_eq!(first_test_block(&text), Some(1), "{shape}: found at its attribute's line");
}

/// `text` holds no test block: the cut changes nothing.
fn keeps(shape: &str, text: &str) {
    assert_eq!(code_before_tests(text), text, "{shape}: nothing cut");
    assert_eq!(first_test_block(text), None, "{shape}: no block");
}

#[test]
fn the_cut_blanks_an_inline_tests_block_to_its_brace_keeping_lines() {
    let text = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn in_test() {\n    }\n}\nfn after() {}\n";
    assert_eq!(code_before_tests(text), "fn a() {}\n\n\n\n\n\nfn after() {}\n");
}

#[test]
fn the_cut_blanks_a_block_of_any_name() {
    cuts("named", "#[cfg(test)]\nmod title_tests {\n    fn in_test() {}\n}\n");
}

#[test]
fn the_cut_blanks_a_pub_module() {
    cuts("pub", "#[cfg(test)]\npub mod tests {\n    fn in_test() {}\n}\n");
    cuts("pub(crate)", "#[cfg(test)]\npub(crate) mod tests {\n    fn in_test() {}\n}\n");
}

#[test]
fn the_cut_blanks_a_block_with_attributes_or_comments_after_the_cfg() {
    cuts("an attribute between", "#[cfg(test)]\n#[allow(dead_code)]\npub(crate) mod tests {\n    fn in_test() {}\n}\n");
    cuts("a comment between", "#[cfg(test)]\n// the tests\nmod tests {\n    fn in_test() {}\n}\n");
    cuts("a blank line between", "#[cfg(test)]\n\nmod tests {\n    fn in_test() {}\n}\n");
}

#[test]
fn the_cut_blanks_a_block_under_cfg_all_with_test_in_either_place() {
    cuts("all(test, unix)", "#[cfg(all(test, unix))]\nmod unix_tests {\n    fn in_test() {}\n}\n");
    cuts("all(unix, test)", "#[cfg(all(unix, test))]\nmod unix_tests {\n    fn in_test() {}\n}\n");
    cuts("all(feature, test)", "#[cfg(all(feature = \"gui\", test))]\nmod gui_tests {\n    fn in_test() {}\n}\n");
}

#[test]
fn the_cut_blanks_a_block_on_the_attributes_own_line() {
    cuts("same line", "#[cfg(test)] mod tests {\n    fn in_test() {}\n}\n");
}

#[test]
fn the_cut_blanks_an_indented_block_to_its_own_brace() {
    let text = "mod outer {\n    fn a() {}\n    #[cfg(test)]\n    mod tests {\n        fn in_test() {}\n    }\n    fn after() {}\n}\n";
    let code = code_before_tests(text);
    assert!(!code.contains("in_test") && code.contains("fn after()") && code.ends_with("}\n"), "{code}");
    assert_eq!(test_blocks(text), vec![(2, 5)]);
}

#[test]
fn the_cut_blanks_every_block_and_keeps_the_code_after_each() {
    let text = "fn a() {}\n#[cfg(test)]\nmod one {\n    fn in_test_one() {}\n}\nfn b() {}\n#[cfg(test)]\nmod two {\n    fn in_test_two() {}\n}\nfn c() {}\n";
    let code = code_before_tests(text);
    assert!(!code.contains("in_test"), "both blocks are cut:\n{code}");
    for kept in ["fn a()", "fn b()", "fn c()"] {
        assert!(code.contains(kept), "{kept} stays:\n{code}");
    }
    assert_eq!(test_blocks(text), vec![(1, 4), (6, 9)]);
    assert_eq!(code.lines().count(), text.lines().count());
}

#[test]
fn a_mod_tests_line_cuts_nothing() {
    keeps("mod tests;", "fn a() {}\n#[cfg(test)]\nmod tests;\nfn drawn() {}\n");
    keeps("mod layer_guard;", "#[cfg(test)]\nmod layer_guard;\nfn b() {}\n");
    // And a block after one is still found.
    let text = "#[cfg(test)]\nmod tests;\nfn b() {}\n#[cfg(test)]\nmod more {\n    fn in_test() {}\n}\n";
    assert_eq!(code_before_tests(text), "#[cfg(test)]\nmod tests;\nfn b() {}\n\n\n\n\n");
}

#[test]
fn cfgs_that_are_not_test_are_not_test_blocks() {
    keeps("all(not(test), unix)", "fn a() {}\n#[cfg(all(not(test), unix))]\nmod prod_only {\n    fn kept() {}\n}\n");
    keeps("all(testing, unix)", "fn a() {}\n#[cfg(all(testing, unix))]\nmod helper {\n    fn kept() {}\n}\n");
    keeps("a feature", "#[cfg(feature = \"test\")]\nmod helper {\n    fn kept() {}\n}\n");
    assert!(!is_cfg_test_attr("#[cfg(not(test))]"));
    assert!(!is_cfg_test_attr("#[cfg(any(test, unix))]"), "any(…) runs outside tests too");
}

#[test]
fn a_cfg_test_bare_block_in_a_function_cuts_nothing() {
    keeps("bare block", "fn a() {\n    #[cfg(test)]\n    {\n        let _ = 1;\n    }\n}\nmod unix_impl {\n}\n");
    keeps("a field", "struct S {\n    #[cfg(test)] words: String,\n}\n");
}

#[test]
fn an_unclosed_block_is_cut_to_the_end() {
    let text = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn in_test() {}\n";
    assert_eq!(code_before_tests(text), "fn a() {}\n\n\n\n");
}
