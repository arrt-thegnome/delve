//! The layer guards' one source scan (refactor 4a, Dec 4 2026). The scene
//! has three layers that each own "is it open, and what does it do": the
//! cover (`cover.rs`), the overlays (`modal.rs`) and the side panes
//! (`side_pane.rs`). Each layer's tests hand `scan` a `Layer` (its fields,
//! its exceptions and why), and `scan` runs every check on every line: a
//! layer can't leave a check out, only list an exception with a reason.
//! (The three copies this replaced had drifted: 3b's missed `if let Some(`,
//! 3c's missed the `*_open()` calls.) Test-only (`#[cfg(test)] mod
//! layer_guard` in `scene.rs`). Needles are built with `concat!`, so this
//! file's own words don't count.

use delve::source_tree;

/// What one layer guards, and where its state may be read directly.
pub struct Layer {
    /// What the failure points at: "a `modal_` method (src/scene/modal.rs)".
    pub seam: &'static str,
    /// The `Scene` fields the layer owns.
    pub fields: &'static [&'static str],
    /// (file, why): whole files no check reads (the seam itself, the shots).
    pub skipped: &'static [(&'static str, &'static str)],
    /// (file, why): whole files that may read the fields (a member's own
    /// module); their `*_open()` calls are still checked.
    pub own_files: &'static [(&'static str, &'static str)],
    /// (file, field): one file that may read one field.
    pub own_fields: &'static [(&'static str, &'static str)],
    /// (predicate, the modules that may call it): `.chat_open()` and the
    /// like, asked anywhere else through the seam.
    pub opens: &'static [(&'static str, &'static [&'static str])],
}

/// A sibling `tests.rs` or a `*_tests.rs` file: tests set and read every
/// layer's state freely.
pub use delve::source_tree::is_test_file;

/// Every `.rs` file under `src`, as (path from the crate, code), each
/// in-file test module cut out, sorted by path: the shared walk and cut
/// (`delve::source_tree`, plan 10.5a).
pub fn sources() -> Vec<(String, String)> {
    source_tree::sources_in(source_tree::repo(), &["src"])
}

/// The code of one file (`src/scene/modal.rs`), its test modules cut out.
pub fn file_code(rel: &str) -> String {
    source_tree::code_before_tests(&source_tree::read_in(source_tree::repo(), rel))
}

/// Where `sources` breaks `layer`'s rules, one `file:line: what: line`
/// each. On every non-comment line outside a test file and `skipped`:
/// each field asked `.is_none()`, `.is_some()`, `.as_ref().is_some_and(`
/// or `.as_ref().is_none_or(`, or named (`names_field`) on an
/// `if let Some(`, `let Some(`, `matches!(` or `match` line, unless the
/// file is in `own_files` or the (file, field) in `own_fields`; and each
/// predicate in `opens` called outside its own modules.
pub fn scan(sources: &[(String, String)], layer: &Layer) -> Vec<String> {
    let checks = [concat!(".is_", "none()"), concat!(".is_", "some()"), concat!(".as_ref().is_", "some_and("), concat!(".as_ref().is_", "none_or(")];
    let reads = [concat!("if let ", "Some("), concat!("let ", "Some("), concat!("matches", "!("), concat!("match", " ")];
    let mut wrong = Vec::new();
    for (file, text) in sources {
        let file = file.as_str();
        if is_test_file(file) || layer.skipped.iter().any(|s| s.0 == file) {
            continue;
        }
        let own_file = layer.own_files.iter().any(|s| s.0 == file);
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            for field in layer.fields {
                if own_file || layer.own_fields.contains(&(file, field)) {
                    continue;
                }
                let checked = checks.iter().any(|c| line.contains(&format!(".{field}{c}")));
                let read = reads.iter().any(|r| line.contains(r)) && names_field(line, field);
                if checked || read {
                    wrong.push(format!("{file}:{}: .{field}: {}", n + 1, line.trim()));
                }
            }
            for (call, own) in layer.opens {
                if line.contains(&format!(".{call}()")) && !own.contains(&file) {
                    wrong.push(format!("{file}:{}: .{call}(): {}", n + 1, line.trim()));
                }
            }
        }
    }
    wrong
}

/// `scan` over every source file finds nothing, or says where.
pub fn assert_guarded(layer: &Layer) {
    let wrong = scan(&sources(), layer);
    assert!(wrong.is_empty(), "these go through {}:\n{}", layer.seam, wrong.join("\n"));
}

/// `line` reads the field `field` (`.chat`, not `.chat_open(` or `.chatter`).
pub fn names_field(line: &str, field: &str) -> bool {
    let needle = format!(".{field}");
    line.match_indices(&needle).any(|(at, _)| !line[at + needle.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '('))
}

/// How often `needle` stands in `text` as a whole name (not the start of
/// a longer one: `.chat` isn't `.chat_open`).
pub fn count(text: &str, needle: &str) -> usize {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(needle).filter(|(i, _)| !needle.ends_with(word) || !text[i + needle.len()..].starts_with(word)).count()
}

/// The variants of `pub enum NAME {` in `code`.
pub fn enum_variants<'a>(code: &'a str, name: &str) -> Vec<&'a str> {
    let start = code.find(&format!("pub enum {name} {{")).unwrap_or_else(|| panic!("no `pub enum {name}`"));
    let body = &code[start..start + code[start..].find('}').unwrap()];
    body.lines().skip(1).map(str::trim).filter(|l| !l.starts_with("//") && !l.is_empty()).filter_map(|l| l.split(['(', ',', ' ']).next()).collect()
}

/// No wildcard arm (`_ =>`, `Some(_) =>`) in `code`, the code of `file`.
pub fn assert_no_wildcard_arms(code: &str, file: &str) {
    for wild in [concat!("_ ", "=>"), concat!("Some(_) ", "=>")] {
        assert_eq!(code.matches(wild).count(), 0, "{file} has a wildcard arm `{wild}`");
    }
}

/// Each `fn PREFIX…` method in `code` names every variant as
/// `ENUM::Variant`, read up to the method's closing brace (four spaces
/// in), so a variant named in the next method doesn't count. Returns how
/// many methods it read.
pub fn assert_hooks_name_every_variant(code: &str, prefix: &str, enum_name: &str, variants: &[&str]) -> usize {
    let hooks: Vec<&str> = code.split(&format!("fn {prefix}")).skip(1).collect();
    for hook in &hooks {
        let name = hook.split('(').next().unwrap();
        let body = hook.split("\n    }\n").next().unwrap();
        for v in variants {
            assert!(body.contains(&format!("{enum_name}::{v}")), "{prefix}{name} doesn't name {enum_name}::{v}");
        }
    }
    hooks.len()
}

/// `slots` (each list entry's place, from an exhaustive `slot` match)
/// names each of the `n` places exactly once.
pub fn assert_each_once(slots: &[usize], n: usize, what: &str) {
    let mut sorted = slots.to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..n).collect::<Vec<_>>(), "{what} must name each of the {n} variants once");
}

mod tests;
