//! `delve scan` warns when the library's FORMAT.md isn't Delve's (retro Dec 2
//! 2026: the two copies drifted both ways, and a plain copy nearly dropped
//! the `list: true` lines).

use std::fs;
use std::path::Path;
use std::process::Command;

use delve::testdir::TestDir;

mod common;

fn library(format: Option<&str>) -> TestDir {
    let dir = TestDir::new("format-copy");
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    if let Some(text) = format {
        fs::write(dir.join("FORMAT.md"), text).unwrap();
    }
    dir
}

fn format_warnings(dir: &Path) -> (usize, bool) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(["scan", "--json", "--dir"]).arg(dir);
    common::isolate(&mut command);
    let o = command.output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let n = report["warnings"].as_array().unwrap().iter().filter(|w| w["kind"] == "format-copy").count();
    (n, o.status.success())
}

#[test]
fn an_old_format_copy_is_a_warning_and_scan_still_passes() {
    assert_eq!(format_warnings(&library(Some("# The page format\n\nOld.\n"))), (1, true));
}

#[test]
fn delves_own_format_is_clean() {
    assert_eq!(format_warnings(&library(Some(include_str!("../FORMAT.md")))), (0, true));
}

#[test]
fn a_library_with_no_format_copy_is_clean() {
    assert_eq!(format_warnings(&library(None)), (0, true));
}
