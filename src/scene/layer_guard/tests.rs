//! The helper's own tests: small fixtures, no files (but the last, which
//! reads the three layers' test sources).

use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// A layer with the fields `thing` and `other`, the predicate
/// `thing_open`, and one exception of each kind.
const LAYER: Layer = Layer {
    seam: "a `thing_` method (src/scene/seam.rs)",
    fields: &["thing", "other"],
    skipped: &[("src/scene/seam.rs", "the seam itself")],
    own_files: &[("src/scene/thing_draw.rs", "the thing's drawing")],
    own_fields: &[("src/scene/thing.rs", "thing")],
    opens: &[("thing_open", &["src/scene/thing.rs"])],
};

/// What `scan` reports for a one-line file.
fn one(file: &str, line: &str) -> Vec<String> {
    scan(&[(file.to_string(), line.to_string())], &LAYER)
}

fn fails(f: impl FnOnce()) -> bool {
    catch_unwind(AssertUnwindSafe(f)).is_err()
}

// ---- 1. each way of asking the field directly is reported ----

#[test]
fn every_direct_read_is_reported() {
    for line in [
        "self.thing.is_none()",
        "self.thing.is_some()",
        "self.thing.as_ref().is_some_and(|t| t.x)",
        "self.thing.as_ref().is_none_or(|t| t.x)",
        "if let Some(t) = &self.thing {",
        "let Some(t) = self.thing else {",
        "matches!(self.thing, Some(_))",
        "match self.thing {",
        "if self.thing_open() {",
    ] {
        assert_eq!(one("src/scene/example.rs", line).len(), 1, "`{line}` is reported once");
    }
}

#[test]
fn a_report_names_the_file_line_and_field() {
    let wrong = scan(&[("src/scene/example.rs".to_string(), "fn f() {\n    self.thing.is_none()\n}".to_string())], &LAYER);
    assert_eq!(wrong, vec!["src/scene/example.rs:2: .thing: self.thing.is_none()".to_string()]);
}

// ---- 2. what isn't the field isn't reported ----

#[test]
fn other_names_and_comments_are_not_reported() {
    for line in ["self.thing_other()", "self.things.len()", "// self.thing.is_none()", "    // self.thing.is_none()", "self.thing_open_all"] {
        assert_eq!(one("src/scene/example.rs", line), Vec::<String>::new(), "`{line}` isn't reported");
    }
}

#[test]
fn test_files_are_not_read() {
    assert!(one("src/scene/thing/tests.rs", "self.thing.is_none()").is_empty(), "a sibling tests.rs");
    assert!(one("src/api_tests.rs", "self.thing.is_none()").is_empty(), "a `_tests.rs` file");
}

// ---- 3. the exceptions ----

#[test]
fn a_whole_file_exception_is_skipped() {
    for line in ["self.thing.is_none()", "self.other.is_some()", "if self.thing_open() {"] {
        assert!(one("src/scene/seam.rs", line).is_empty(), "the seam: `{line}`");
    }
}

#[test]
fn an_own_file_exception_skips_only_that_field() {
    assert!(one("src/scene/thing.rs", "self.thing.is_none()").is_empty(), "thing.rs reads its own field");
    assert_eq!(one("src/scene/thing.rs", "self.other.is_none()").len(), 1, "but not the other one");
    assert!(one("src/scene/thing_draw.rs", "match self.other {").is_empty(), "an own whole file reads every field");
}

#[test]
fn a_predicate_is_asked_only_in_its_own_module() {
    assert!(one("src/scene/thing.rs", "if self.thing_open() {").is_empty(), "its own module");
    assert_eq!(one("src/scene/example.rs", "if self.thing_open() {").len(), 1, "anywhere else");
    assert_eq!(one("src/scene/thing_draw.rs", "if self.thing_open() {").len(), 1, "an own whole file still can't");
}

// ---- the cut: in-file test modules go, declarations don't hide code ----

#[test]
fn the_cut_removes_test_blocks_only() {
    let text = "fn a() {}\n#[cfg(test)]\nmod layer_guard;\nfn b() { self.thing.is_none() }\n#[cfg(test)]\nmod title_tests {\n    fn t() { self.thing.is_some() }\n}\nfn c() { self.other.is_none() }\n";
    let code = source_tree::code_before_tests(text);
    assert!(code.contains("fn b() { self.thing.is_none() }"), "a `mod x;` line hides nothing after it:\n{code}");
    assert!(!code.contains("self.thing.is_some()"), "the test block is cut:\n{code}");
    assert!(code.contains("fn c() { self.other.is_none() }"), "code after the block stays:\n{code}");
}

/// 10.5a: every inline test block's shape that `tests/source_layout.rs`
/// knows is cut, code after it stays, and the line count is kept.
#[test]
fn the_cut_blanks_every_shape_of_inline_test_block() {
    let blocks = [
        ("named", "#[cfg(test)]\nmod title_tests {\n    fn in_test() {}\n}\n"),
        ("pub", "#[cfg(test)]\npub mod tests {\n    fn in_test() {}\n}\n"),
        ("pub(crate)", "#[cfg(test)]\npub(crate) mod tests {\n    fn in_test() {}\n}\n"),
        ("an attribute between", "#[cfg(test)]\n#[allow(dead_code)]\nmod tests {\n    fn in_test() {}\n}\n"),
        ("a comment between", "#[cfg(test)]\n// the tests\nmod tests {\n    fn in_test() {}\n}\n"),
        ("all(test, unix)", "#[cfg(all(test, unix))]\nmod tests {\n    fn in_test() {}\n}\n"),
        ("all(unix, test)", "#[cfg(all(unix, test))]\nmod tests {\n    fn in_test() {}\n}\n"),
    ];
    for (shape, block) in blocks {
        let text = format!("fn a() {{}}\n{block}fn after() {{}}\n");
        let code = source_tree::code_before_tests(&text);
        assert!(!code.contains("fn in_test()"), "{shape}: the block is cut:\n{code}");
        assert!(code.contains("fn after()"), "{shape}: code after it stays:\n{code}");
        assert_eq!(code.lines().count(), text.lines().count(), "{shape}: line numbers kept");
    }
}

/// 10.5a: a layer read planted three folders down, after a `mod tests;`
/// line, is reported; the same read in an inline test block isn't.
#[test]
fn a_read_three_folders_down_is_reported_and_one_in_a_test_block_isnt() {
    let dir = delve::testdir::TestDir::new("layer-guard-plant");
    std::fs::create_dir_all(dir.join("src/scene/a/b")).unwrap();
    let text = "#[cfg(test)]\nmod tests;\nfn f() { self.thing.is_none() }\n#[cfg(test)]\nmod more {\n    fn t() { self.thing.is_some() }\n}\n";
    std::fs::write(dir.join("src/scene/a/b/c.rs"), text).unwrap();
    let wrong = scan(&source_tree::sources_in(&dir, &["src"]), &LAYER);
    assert_eq!(wrong, vec!["src/scene/a/b/c.rs:3: .thing: fn f() { self.thing.is_none() }".to_string()]);
}

#[test]
fn count_finds_whole_names_only() {
    // (Not a real view's name: the cover's scan reads this file too.)
    assert_eq!(count("self.thing; self.thing_view; self.thing", "self.thing"), 2);
    assert_eq!(count("thing_open() thing_open()", "thing_open()"), 2);
}

// ---- 4. the enum checks ----

const HOOKS: &str = "pub enum Kind {
    // a comment
    A,
    B(u8),
    C,
}

impl X {
    fn kind_one(&self) -> u8 {
        match self.k {
            Kind::A => 1,
            Kind::B(n) => n,
        }
    }

    fn after(&self) -> bool {
        matches!(self.k, Kind::C)
    }

    fn kind_two(&self) -> u8 {
        match self.k {
            Kind::A | Kind::B(_) | Kind::C => 0,
        }
    }
}
";

#[test]
fn enum_variants_lists_the_variants() {
    assert_eq!(enum_variants(HOOKS, "Kind"), vec!["A", "B", "C"]);
}

#[test]
fn a_hook_naming_two_of_three_variants_fails() {
    let variants = enum_variants(HOOKS, "Kind");
    // kind_one names A and B; Kind::C stands in `after`, the next method
    // without the prefix, past kind_one's closing brace: read past the
    // brace, kind_one would pass.
    assert!(fails(|| {
        assert_hooks_name_every_variant(HOOKS, "kind_", "Kind", &variants);
    }));
    let all = HOOKS.replace("Kind::B(n) => n,", "Kind::B(n) => n,\n            Kind::C => 3,");
    assert_eq!(assert_hooks_name_every_variant(&all, "kind_", "Kind", &variants), 2, "both hooks name all three");
}

#[test]
fn a_wildcard_arm_fails() {
    assert!(fails(|| assert_no_wildcard_arms(concat!("match k {\n    Kind::A => 1,\n    _ ", "=> 0,\n}"), "x.rs")));
    assert!(fails(|| assert_no_wildcard_arms(concat!("match k {\n    None => 1,\n    Some(_) ", "=> 0,\n}"), "x.rs")));
    assert_no_wildcard_arms(HOOKS, "x.rs");
}

#[test]
fn each_once_fails_on_a_missing_or_repeated_slot() {
    assert!(fails(|| assert_each_once(&[0, 2], 3, "LIST")), "a missing slot");
    assert!(fails(|| assert_each_once(&[0, 1, 1, 2], 3, "LIST")), "a repeated slot");
    assert_each_once(&[2, 0, 1], 3, "LIST");
}

// ---- 5. the real layers stay covered ----

/// Each layer's guard tests still stand, by name, as `#[test]`s.
#[test]
fn the_three_layers_keep_their_guard_tests() {
    const GUARDS: &[(&str, &[&str])] = &[
        ("src/scene/modal.rs", &["every_overlay_check_goes_through_modal", "every_match_names_every_overlay", "stack_names_every_overlay_once"]),
        (
            "src/scene/side_pane/tests.rs",
            &["every_side_pane_check_goes_through_side_pane", "a_pane_is_asked_if_it_is_open_only_through_the_seam", "every_match_names_every_side_pane", "each_list_of_panes_names_every_pane_once"],
        ),
        ("src/scene/cover.rs", &["every_spot_goes_through_the_cover", "every_match_names_every_view"]),
    ];
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = 0;
    for (file, names) in GUARDS {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        for name in *names {
            let head = format!("fn {name}() {{");
            let n = lines.windows(2).filter(|w| w[0] == "#[test]" && w[1] == head).count();
            assert_eq!(n, 1, "{file} has the test `{name}`");
            found += n;
        }
    }
    assert_eq!(found, 9, "nine guard tests across the three layers");
}
