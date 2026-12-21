//! The one walk over Delve's own source tree, and the one cut of its test
//! code, for every test that reads the source and fails on a rule (the
//! layer guards, the line caps, the temp-folder and clock guards, the
//! render crate's no-`scene::` rule, the colour guard). Plan 10.5a, Dec 10
//! 2026: each guard had its own `read_dir` loop and its own test cut, and
//! the copies drifted. The colour guard's read `src/scene/` one level deep
//! and stopped at `draw.rs`'s `mod tests;` line, so three 10.4 merges went
//! unchecked. Now a guard names its roots and its own skips; how a folder
//! is walked and what counts as an inline test block are decided here.
//!
//! `pub` (not `#[cfg(test)]`), like `testdir`, because the program's tests
//! and the integration tests use it from outside the library's own test
//! build. Built without features, so `--lib --no-default-features` has it.

use std::path::Path;

/// The repo root (the `delve` crate's folder), which every guard's roots
/// are relative to.
pub fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Every file under `roots` (folders at any depth, or single files, each
/// relative to `repo`), skipping `target/` and `.git/` folders at any
/// depth. Sorted, as `/` paths relative to `repo`. A root that isn't there
/// panics, so a moved folder can't leave a guard reading nothing.
pub fn files_in(repo: &Path, roots: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    for root in roots {
        let start = repo.join(root);
        if start.is_file() {
            found.push(relative(repo, &start));
            continue;
        }
        assert!(start.is_dir(), "{root}: no such file or folder under {}", repo.display());
        let mut dirs = vec![start];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
                let path = entry.unwrap_or_else(|e| panic!("{}: {e}", dir.display())).path();
                if path.is_dir() {
                    if !path.file_name().is_some_and(|n| n == "target" || n == ".git") {
                        dirs.push(path);
                    }
                } else {
                    found.push(relative(repo, &path));
                }
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// The `.rs` files of [`files_in`].
pub fn rust_files_in(repo: &Path, roots: &[&str]) -> Vec<String> {
    files_in(repo, roots).into_iter().filter(|f| f.ends_with(".rs")).collect()
}

/// The `.rs` files under `roots` in this repo.
pub fn rust_files(roots: &[&str]) -> Vec<String> {
    rust_files_in(repo(), roots)
}

/// A file of `repo`, by its relative path; panics naming it.
pub fn read_in(repo: &Path, rel: &str) -> String {
    std::fs::read_to_string(repo.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// Every `.rs` file under `roots` in `repo`, as (path, code), each inline
/// test block blanked ([`code_before_tests`]). Test files are kept: each
/// guard says whether it reads them ([`is_test_file`]).
pub fn sources_in(repo: &Path, roots: &[&str]) -> Vec<(String, String)> {
    rust_files_in(repo, roots)
        .into_iter()
        .map(|rel| {
            let code = code_before_tests(&read_in(repo, &rel));
            (rel, code)
        })
        .collect()
}

fn relative(repo: &Path, path: &Path) -> String {
    path.strip_prefix(repo).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// All tests: a sibling `tests.rs` (refactor 1b) or a `*_tests.rs` file.
/// (`*_fake.rs` stays the line caps' own skip: a fake is test support,
/// but the layer guards have always read it.)
pub fn is_test_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name == "tests.rs" || name.ends_with("_tests.rs")
}

/// `trimmed` is `#[cfg(test)]`, or `#[cfg(all(…))]` with `test` as one of
/// its terms (`all(test, unix)`, `all(unix, test)`), and nothing else:
/// `all(not(test), unix)` and `all(testing, unix)` aren't.
pub fn is_cfg_test_attr(trimmed: &str) -> bool {
    let Some(inner) = trimmed.strip_prefix("#[cfg(").and_then(|s| s.strip_suffix(")]")) else {
        return false;
    };
    let inner = inner.trim();
    if inner == "test" {
        return true;
    }
    let Some(all_inner) = inner.strip_prefix("all(").and_then(|s| s.strip_suffix(')')) else {
        return false;
    };
    let mut depth = 0usize;
    let mut in_str = false;
    let mut start = 0usize;
    for (idx, ch) in all_inner.char_indices() {
        match ch {
            '"' => in_str = !in_str,
            '(' if !in_str => depth += 1,
            ')' if !in_str => depth = depth.saturating_sub(1),
            ',' if !in_str && depth == 0 => {
                if all_inner[start..idx].trim() == "test" {
                    return true;
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    all_inner[start..].trim() == "test"
}

/// The line (0-based) of a module that opens a block (`mod NAME {`,
/// `pub mod`, `pub(crate) mod`, `pub(super) mod`), at or after `from`,
/// with only blank lines, attributes and comments between; or `None` when
/// the next code line is anything else (`mod tests;`, a bare `{`, a `fn`).
fn opening_module(lines: &[&str], from: usize, same_line: &str) -> Option<usize> {
    let opens = |candidate: &str| {
        let module = ["pub(crate) ", "pub(super) ", "pub "].iter().find_map(|p| candidate.strip_prefix(p)).unwrap_or(candidate);
        module.starts_with("mod ") && module.trim_end().ends_with('{')
    };
    if !same_line.is_empty() {
        return opens(same_line).then_some(from - 1);
    }
    for (at, line) in lines.iter().enumerate().skip(from) {
        let candidate = line.trim();
        if candidate.is_empty() || candidate.starts_with("#[") || candidate.starts_with("//") {
            continue;
        }
        return opens(candidate).then_some(at);
    }
    None
}

/// Each inline test block in `text`, as (first line, last line), 0-based
/// and inclusive: from its `#[cfg(test)]` (or `#[cfg(all(test, …))]`)
/// line to the `}` that closes its `mod … {` at the `mod` line's own
/// indent (or the file's end, if none does). A `mod tests;` line declares
/// a sibling file and is no block.
pub fn test_blocks(text: &str) -> Vec<(usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let trimmed = lines[at].trim();
        // The attribute alone on its line, or with the module after it
        // (`#[cfg(test)] mod tests {`).
        let (attr, rest) = match trimmed.find(")]") {
            Some(end) if trimmed.starts_with("#[cfg(") => (&trimmed[..end + 2], trimmed[end + 2..].trim()),
            _ => (trimmed, ""),
        };
        let module = if is_cfg_test_attr(attr) { opening_module(&lines, at + 1, rest) } else { None };
        let Some(module) = module else {
            at += 1;
            continue;
        };
        let indent = &lines[module][..lines[module].len() - lines[module].trim_start().len()];
        let close = (module + 1..lines.len())
            .find(|&n| lines[n].trim_end().strip_prefix(indent).is_some_and(|l| l == "}"))
            .unwrap_or(lines.len() - 1);
        blocks.push((at, close));
        at = close + 1;
    }
    blocks
}

/// The line (0-based) where `text`'s first inline test block starts.
pub fn first_test_block(text: &str) -> Option<usize> {
    test_blocks(text).first().map(|b| b.0)
}

/// `text`'s code: every inline test block ([`test_blocks`]) blanked, line
/// numbers kept, so a guard's `file:line` stays right. Code after a block,
/// and after a `mod tests;` line, stays.
pub fn code_before_tests(text: &str) -> String {
    let blocks = test_blocks(text);
    let mut out = String::with_capacity(text.len());
    for (n, piece) in text.split_inclusive('\n').enumerate() {
        if blocks.iter().any(|&(first, last)| (first..=last).contains(&n)) {
            out.push_str(if piece.ends_with('\n') { "\n" } else { "" });
        } else {
            out.push_str(piece);
        }
    }
    out
}

#[cfg(test)]
mod tests;
