//! Only the window opens the welcome screen when no library is found. The
//! CLI keeps its answer: `delve scan` says the folder isn't one, as a
//! problem, and exits 1, writing nothing.

use std::process::{Command, Stdio};

use delve::testdir::TestDir;

mod common;

#[test]
fn scan_with_no_library_keeps_todays_answer() {
    let root = TestDir::new("no-library-scan");
    let missing = root.join("nowhere");
    // Named with --dir, and with nothing set (the default folder, from a
    // plain working folder).
    for args in [vec!["scan", "--dir", missing.to_str().unwrap()], vec!["scan"]] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
        command.args(&args).current_dir(root.path());
        common::isolate(&mut command);
        let out = command.stdin(Stdio::null()).output().unwrap();
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert_eq!(out.status.code(), Some(1), "{args:?}: exits 1\n{stdout}{stderr}");
        assert!(stderr.contains("is not a folder"), "{args:?}: today's words: {stderr}");
        assert!(stdout.contains("1 problems"), "{args:?}: as a problem: {stdout}");
        assert!(!stdout.contains("welcome") && !stderr.contains("welcome"), "{args:?}: no welcome screen");
    }
    assert!(!missing.exists(), "nothing made");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0, "nothing written in the working folder");
}
