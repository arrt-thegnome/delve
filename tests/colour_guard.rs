//! The colour guard (retro 2026-11-30): every colour the drawing uses is a
//! theme key or a named constant. It lived in the render crate's
//! `looks/silicon_rig/tests.rs` until plan 10.5a (Dec 10 2026), with its
//! own walk and cut, and reached the window's scene two folders up. Here it
//! reads both through the shared walk and cut (`delve::source_tree`).

use std::path::Path;

use delve::source_tree::{self, code_before_tests};
use delve::testdir::TestDir;

/// Where the drawing is: the window's `src/scene.rs`, its scene folder and
/// the render crate's looks (refactor 2c), each folder at any depth.
const ROOTS: &[&str] = &["src/scene.rs", "src/scene", "crates/delve-render/src/looks"];

/// The files `drawing_code_has_no_bare_colour_literals` reads in `repo`:
/// every `.rs` file under `ROOTS` but a sibling `tests.rs` (refactor 1b),
/// which is all tests, like the inline test blocks `code_before_tests`
/// blanks. (A `*_tests.rs` file is read whole, as it always was.)
fn colour_guard_files_in(repo: &Path) -> Vec<String> {
    source_tree::rust_files_in(repo, ROOTS).into_iter().filter(|rel| !rel.ends_with("/tests.rs")).collect()
}

/// Split 1e (Dec 10 2026): the splits moved drawing code into folders
/// under `src/scene/` (`draw/`, `chat/`, `lineage/`, `debrief_pane/`), and
/// `draw.rs` declares `mod tests;` near its top. The colour guard reads
/// every non-test file under `src/scene/` and the looks, at any depth, and
/// a `mod tests;` line (a sibling file) doesn't end a file's code; only an
/// inline `mod tests {` block is cut.
#[test]
fn the_colour_guard_reads_every_drawing_file_whole() {
    let repo = source_tree::repo();
    let read = colour_guard_files_in(repo);
    assert!(read.contains(&"src/scene.rs".to_string()), "the colour guard reads src/scene.rs");
    // Every non-test file under each folder, at any depth, walked here
    // without the shared walk.
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") && path.file_name().is_some_and(|n| n != "tests.rs") {
                out.push(path);
            }
        }
    }
    let mut want = Vec::new();
    walk(&repo.join("crates/delve-render/src/looks"), &mut want);
    walk(&repo.join("src/scene"), &mut want);
    let missing: Vec<String> = want.iter().map(|p| p.strip_prefix(repo).unwrap().to_string_lossy().replace('\\', "/")).filter(|p| !read.contains(p)).collect();
    assert!(missing.is_empty(), "the colour guard skips:\n{}", missing.join("\n"));
    for name in ["src/scene/draw/map.rs", "src/scene/chat/draw.rs", "src/scene/lineage/draw.rs", "src/scene/debrief_pane/nav_row.rs"] {
        assert!(read.iter().any(|p| p == name), "the colour guard reads {name}");
    }
    let sibling = "fn a() {}\n#[cfg(test)]\nmod tests;\nfn drawn() {}\n";
    assert!(code_before_tests(sibling).contains("fn drawn()"), "`mod tests;` doesn't end a file's code");
    let inline = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n";
    assert!(!code_before_tests(inline).contains("fn t()"), "an inline `mod tests {{` is cut");
    let draw = source_tree::read_in(repo, "src/scene/draw.rs");
    assert!(code_before_tests(&draw).contains("fn draw_main("), "the guard reads draw.rs past its `mod tests;`");
}

/// 10.5a: the colour guard's cut blanks an inline test block only; code
/// after it is still drawing code.
#[test]
fn the_colour_guard_reads_code_after_an_inline_test_block() {
    let text = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\nfn drawn_after() {}\n";
    let code = code_before_tests(text);
    assert!(!code.contains("fn t()"), "the block is cut:\n{code}");
    assert!(code.contains("fn drawn_after()"), "code after the block stays:\n{code}");
}

/// Each bare colour in the drawing code of `repo`, as `file:line: line`.
fn bare_colours(repo: &Path) -> Vec<String> {
    let hex = |s: &str| s.as_bytes().windows(9).any(|w| w.starts_with(b"[0x") && w[5] == b',' && w[3].is_ascii_hexdigit() && w[4].is_ascii_hexdigit());
    // Three whole numbers in brackets, `[0, 0, 0]`; the index list
    // `[0, 1, 2]` (a colour's channels, mapped) isn't a colour.
    let decimal = |s: &str| {
        s.split('[').skip(1).any(|after| {
            let Some((inside, _)) = after.split_once(']') else { return false };
            let parts: Vec<&str> = inside.split(',').map(str::trim).collect();
            parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit())) && inside.replace(' ', "") != "0,1,2"
        })
    };
    let mut bare = Vec::new();
    for file in colour_guard_files_in(repo) {
        let code = code_before_tests(&source_tree::read_in(repo, &file));
        for (n, line) in code.lines().enumerate() {
            let l = line.trim();
            let named = l.starts_with("const ") || l.starts_with("pub const ") || l.starts_with("static ") || l.starts_with("pub static ") || l.starts_with("//");
            // A field of a palette's table: `led: [0xff, 0x5a, 0x3c],`.
            let field = l.split_once(": [0x").is_some_and(|(name, _)| name.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_'));
            if (hex(l) || decimal(l)) && !named && !field {
                bare.push(format!("{file}:{}: {l}", n + 1));
            }
        }
    }
    bare
}

/// Retro 2026-11-30: every colour the drawing uses is a theme key or a
/// named constant. A bare `[0x.., 0x.., 0x..]` or `[r, g, b]` in
/// drawing code is a colour a theme can't change (the well's light
/// shadow was one).
#[test]
fn drawing_code_has_no_bare_colour_literals() {
    let bare = bare_colours(source_tree::repo());
    assert!(bare.is_empty(), "name these colours (a theme key or a const):\n{}", bare.join("\n"));
}

/// 10.5a: a bare colour planted three folders down, after a `mod tests;`
/// line, is reported; the same colour inside an inline test block isn't.
#[test]
fn the_colour_guard_reads_nested_files_and_skips_test_blocks() {
    let dir = TestDir::new("colour-plant");
    let colour = "let c = [0x12, 0x34, 0x56];";
    let files = [
        ("src/scene/a/b/c.rs".to_string(), format!("#[cfg(test)]\nmod tests;\nfn f() {{ {colour} }}\n#[cfg(test)]\nmod more {{\n    fn t() {{ {colour} }}\n}}\n")),
        ("src/scene.rs".to_string(), String::new()),
        ("crates/delve-render/src/looks/x/y/z.rs".to_string(), format!("fn a() {{}}\n#[cfg(test)]\nmod tests {{\n    fn t() {{ {colour} }}\n}}\nfn after() {{ {colour} }}\n")),
        ("src/scene/a/b/tests.rs".to_string(), colour.to_string()),
    ];
    for (rel, text) in &files {
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(dir.join(rel), text).unwrap();
    }
    assert_eq!(bare_colours(&dir), vec![format!("crates/delve-render/src/looks/x/y/z.rs:6: fn after() {{ {colour} }}"), format!("src/scene/a/b/c.rs:3: fn f() {{ {colour} }}")]);
}
