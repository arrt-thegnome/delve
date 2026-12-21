//! `delve pdf` run on the real `delve` (10.2c-1), and `scripts/get-pdfium`
//! refusing a download whose checksum doesn't match. `common::isolate`
//! points `XDG_DATA_HOME` nowhere, so each run that needs PDFium names the
//! one this test process finds in `DELVE_PDFIUM`.
#![cfg(feature = "pdf")]

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// The PDFium this test process finds (its own environment's lookup).
fn pdfium() -> String {
    delve::pdf::installed().unwrap_or_else(|| panic!("{}", delve::pdf::MISSING)).to_string_lossy().into_owned()
}

fn delve_in(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args).arg("--dir").arg(dir);
    common::isolate(&mut command);
    for (k, v) in env {
        command.env(k, v);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

fn library(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("pdf-cmd-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    delve::pdf::fixture::write(&dir.join("files"), "f.pdf");
    dir
}

fn text(out: &Output) -> (String, String) {
    (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Case 8: under `DELVE_READ_ONLY`, info, text and find run; render is refused
/// and writes nothing.
#[test]
fn the_navigator_reads_a_pdf_but_never_renders_one() {
    let dir = library("read-only");
    let lib = pdfium();
    let env = [("DELVE_READ_ONLY", "1"), ("DELVE_PDFIUM", lib.as_str())];
    for args in [&["pdf", "f.pdf"][..], &["pdf", "f.pdf", "text", "--page", "2"], &["pdf", "f.pdf", "find", "harbour"]] {
        let out = delve_in(&dir, args, &env);
        assert!(out.status.success(), "{args:?}: {:?}", text(&out));
    }
    let png = dir.join("out.png");
    let out = delve_in(&dir, &["pdf", "f.pdf", "render", "--page", "1", &png.to_string_lossy()], &env);
    let (_, err) = text(&out);
    assert!(!out.status.success() && err.contains("render"), "{err}");
    assert!(!png.exists(), "nothing written");
}

/// Case 3 at the command line, and a missing library: refusals in words, never
/// a panic.
#[test]
fn bad_pages_and_a_missing_pdfium_are_refused_in_words() {
    let dir = library("refusals");
    let lib = pdfium();
    for page in ["0", "4", "x"] {
        let out = delve_in(&dir, &["pdf", "f.pdf", "text", "--page", page], &[("DELVE_PDFIUM", lib.as_str())]);
        let (_, err) = text(&out);
        assert!(!out.status.success() && err.starts_with("delve: ") && !err.contains("panicked"), "{page}: {err}");
    }
    let out = delve_in(&dir, &["pdf", "f.pdf"], &[("DELVE_PDFIUM", "/nowhere")]);
    let (_, err) = text(&out);
    assert!(!out.status.success() && err.contains("/nowhere") && err.contains("DELVE_PDFIUM"), "{err}");
}

/// Case 10: `scripts/get-pdfium` stops on a download whose SHA-256 isn't the
/// pinned one, and writes nothing (a local `file://` folder stands in for
/// the release, so no network).
#[test]
fn get_pdfium_refuses_a_wrong_checksum_and_writes_nothing() {
    let release = TestDir::new("get-pdfium-release");
    for platform in ["linux-x64", "linux-arm64", "mac-x64", "mac-arm64"] {
        fs::write(release.join(format!("pdfium-{platform}.tgz")), "not the real archive").unwrap();
    }
    let data = TestDir::new("get-pdfium-data");
    let mut command = Command::new("sh");
    command.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/get-pdfium"));
    common::isolate(&mut command);
    command.env("XDG_DATA_HOME", data.path()).env("DELVE_PDFIUM_URL", format!("file://{}", release.display()));
    let out = command.stdin(Stdio::null()).output().unwrap();
    let (stdout, stderr) = text(&out);
    assert!(!out.status.success(), "{stdout}{stderr}");
    assert!(stderr.contains("checksum"), "{stderr}");
    let left: Vec<_> = fs::read_dir(data.path()).unwrap().collect();
    assert!(left.is_empty(), "nothing written under XDG_DATA_HOME: {left:?}");
}
