//! Refactor 2a (Dec 3 2026): the explainer kit is its own workspace crate,
//! `crates/delve-explainer`, so it compiles and tests apart from the
//! window. It can't depend on the `delve` library at run time: the `delve`
//! program depends on it, and cargo refuses a package cycle. So `delve` is
//! only a dev-dependency (its tests' scratch folders and graph), and the
//! parts that write library pages (`delve explainer new` and `sheet`, and
//! the check's page lookup) stay in the program.

use std::path::Path;

fn read(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The lines of a TOML file's `[name]` section, comments dropped.
fn section(toml: &str, name: &str) -> Vec<String> {
    let head = format!("[{name}]");
    let mut inside = false;
    let mut out = Vec::new();
    for line in toml.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            inside = line == head;
            continue;
        }
        if inside && !line.is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

fn names(lines: &[String]) -> Vec<String> {
    lines.iter().filter_map(|l| l.split_once('=')).map(|(k, _)| k.trim().to_string()).collect()
}

#[test]
fn the_explainer_crate_is_a_workspace_member_without_the_window() {
    let root = read("Cargo.toml");
    let members = section(&root, "workspace").join(" ");
    assert!(members.contains("\"crates/delve-explainer\""), "[workspace] members lists crates/delve-explainer: {members}");
    let own = read("crates/delve-explainer/Cargo.toml");
    let deps = names(&section(&own, "dependencies"));
    // The window, GPU and the program's own crates stay out. (cosmic-text
    // stays in: the kit's fonts.rs shapes its type with it.)
    for gui in ["wgpu", "winit", "pollster", "bytemuck", "pulldown-cmark", "toml"] {
        assert!(!deps.iter().any(|d| d == gui), "delve-explainer doesn't depend on {gui}: {deps:?}");
    }
    for needed in ["tiny-skia", "ns-audio", "serde_json"] {
        assert!(deps.iter().any(|d| d == needed), "delve-explainer depends on {needed}: {deps:?}");
    }
    // Only a dev-dependency on the library: a normal one is a package cycle.
    assert!(!deps.iter().any(|d| d == "delve"), "delve-explainer's [dependencies] can't name delve (cargo refuses the cycle): {deps:?}");
    let dev = section(&own, "dev-dependencies");
    assert!(dev.iter().any(|l| l.starts_with("delve ") && l.contains("default-features = false")), "delve is a dev-dependency, without gui: {dev:?}");
    // The kit's files moved; the program keeps only what writes pages.
    assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/delve-explainer/src/lib.rs").is_file(), "crates/delve-explainer/src/lib.rs");
    for gone in ["mod.rs", "canvas.rs", "fonts.rs", "sheet.rs", "sound.rs", "patterns"] {
        assert!(!Path::new(env!("CARGO_MANIFEST_DIR")).join("src/explainer").join(gone).exists(), "src/explainer/{gone} moved to the crate");
    }
}

#[test]
fn the_library_alone_pulls_no_drawing_or_sound_crates() {
    let root = read("Cargo.toml");
    let deps = section(&root, "dependencies");
    for moved in ["tiny-skia", "ns-audio"] {
        assert!(!names(&deps).iter().any(|d| d == moved), "{moved} moved to crates/delve-explainer: {deps:?}");
    }
    let explainer = deps.iter().find(|l| l.starts_with("delve-explainer ")).expect("the program depends on delve-explainer");
    assert!(explainer.contains("optional = true"), "only with the explainer feature: {explainer}");
    let features = section(&root, "features");
    let gui = features.iter().find(|l| l.starts_with("gui ")).expect("a gui feature");
    assert!(!gui.contains("tiny-skia") && !gui.contains("ns-audio"), "{gui}");
    // The explainer is its own feature (Dec 6 2026), on by default, and needs the window.
    let feature = features.iter().find(|l| l.starts_with("explainer ")).expect("an explainer feature");
    assert!(feature.contains("\"dep:delve-explainer\"") && feature.contains("\"gui\""), "explainer brings the crate and the window: {feature}");
    let default = features.iter().find(|l| l.starts_with("default ")).expect("a default feature list");
    assert!(default.contains("\"explainer\""), "the explainer is on by default: {default}");
}

#[test]
fn bin_test_tests_and_lints_the_explainer_crate() {
    let script = read("bin/test");
    assert!(script.contains("test --locked -p delve-explainer"), "bin/test runs the crate's tests");
    assert!(script.contains("clippy --locked -p delve-explainer --all-targets -- -D warnings"), "bin/test lints the crate");
}
