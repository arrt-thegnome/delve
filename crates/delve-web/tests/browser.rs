//! The capture box in a real browser (headless Chromium through Playwright,
//! `tests/browser/capture-ime.cjs`): a dictation's IME composition, then its
//! commit, as Gboard's voice typing sends them. Needs `playwright` on PATH
//! (mise) and a Chromium (`/usr/bin/chromium`, or $DELVE_WEB_CHROMIUM).
//! DELVE_WEB_NO_BROWSER=1 skips it, saying so, where there's no browser.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::*;

/// The node_modules folder holding Playwright, from the `playwright` on PATH.
fn playwright_modules() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|dir| dir.join("playwright")).find(|p| p.is_file()).and_then(|p| p.canonicalize().ok()).and_then(|real| real.ancestors().find(|a| a.ends_with("node_modules")).map(Path::to_path_buf))
}

#[test]
fn the_capture_box_takes_a_dictation_commit_and_keeps_its_draft() {
    if std::env::var("DELVE_WEB_NO_BROWSER").is_ok_and(|v| v == "1") {
        eprintln!("skipped: DELVE_WEB_NO_BROWSER=1");
        return;
    }
    let modules = playwright_modules().expect("playwright on PATH (mise), or DELVE_WEB_NO_BROWSER=1 to skip");
    let chromium = std::env::var("DELVE_WEB_CHROMIUM").unwrap_or_else(|_| "/usr/bin/chromium".into());
    let scratch = Scratch::new("browser-ime");
    let server = scratch.start();
    // The pairing link goes to the script through a scratch file, never the output.
    let link = delve_web::pair(&scratch.state, &server.origin()).unwrap();
    let link_file = scratch.root.join("pairing-link");
    std::fs::write(&link_file, &link).unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser/capture-ime.cjs");
    let out = Command::new("node").arg(&script).arg(server.origin()).arg(&link_file).arg(&chromium).env("NODE_PATH", &modules).output().expect("node runs");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "the browser script failed:\n{said}\n{}", String::from_utf8_lossy(&out.stderr));
    let result: serde_json::Value = serde_json::from_str(said.lines().last().unwrap_or("")).unwrap_or_else(|e| panic!("{e}: {said}"));
    assert_eq!(result["sentMidComposition"], 0, "Enter during composition doesn't send: {result}");
    assert_eq!(result["draftAfterCommit"], "Ammonites went too", "the committed text is in the draft: {result}");
    assert_eq!(result["draftAfterReload"], "Ammonites went too", "the draft survives a reload: {result}");
    assert_eq!(result["sentAfterEnter"], 0, "Enter is a new line, not Save (a phone keyboard has no Shift+Enter): {result}");
    assert_eq!(result["draftAfterEnter"], "Ammonites went too\n", "{result}");
    assert_eq!(result["sentAfterCtrlEnter"], 1, "Ctrl+Enter saves: {result}");
    assert_eq!(result["draftAfterSave"], "", "a saved note clears the draft: {result}");
    assert_eq!(result["draftAfterLink"], "He found the iridium layer", "Link it here keeps the rest of the note in the box: {result}");
    let library = delve::Library::open(&scratch.library);
    assert_eq!(library.find("Ammonites went too", 5).first().map(|f| f.title.as_str()), Some("Ammonites went too"));
    assert!(library.page("phone-inbox").unwrap().children.iter().any(|l| l.id == "luis-alvarez"), "linked under the inbox");
    server.stop();
}

#[test]
fn chrome_can_install_it_and_a_share_lands_in_the_capture_box() {
    if std::env::var("DELVE_WEB_NO_BROWSER").is_ok_and(|v| v == "1") {
        eprintln!("skipped: DELVE_WEB_NO_BROWSER=1");
        return;
    }
    let modules = playwright_modules().expect("playwright on PATH (mise), or DELVE_WEB_NO_BROWSER=1 to skip");
    let chromium = std::env::var("DELVE_WEB_CHROMIUM").unwrap_or_else(|_| "/usr/bin/chromium".into());
    let scratch = Scratch::new("browser-share");
    let server = scratch.start();
    let link = delve_web::pair(&scratch.state, &server.origin()).unwrap();
    let link_file = scratch.root.join("pairing-link");
    std::fs::write(&link_file, &link).unwrap();
    let profile = scratch.root.join("chromium-profile");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser/share.cjs");
    let out = Command::new("node").arg(&script).arg(server.origin()).arg(&link_file).arg(&chromium).arg(&profile).env("NODE_PATH", &modules).output().expect("node runs");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "the browser script failed:\n{said}\n{}", String::from_utf8_lossy(&out.stderr));
    let result: serde_json::Value = serde_json::from_str(said.lines().last().unwrap_or("")).unwrap_or_else(|e| panic!("{e}: {said}"));
    assert_eq!(result["worker"], format!("{}/sw.js", server.origin()), "the worker runs: {result}");
    assert_eq!(result["manifestErrors"], serde_json::json!([]), "{result}");
    assert_eq!(result["installErrors"], serde_json::json!([]), "Chrome would install it: {result}");
    assert_eq!(result["boxAfterShare"], "Worth a look https://x.com/someone/status/1", "the title inside the text is said once: {result}");
    assert_eq!(result["parentAfterShare"], "Inbox", "a share goes to the Inbox, not the last parent: {result}");
    assert_eq!(result["addressAfterShare"], "", "the shared words leave the address: {result}");
    assert_eq!(result["boxAfterReload"], "Worth a look https://x.com/someone/status/1", "kept, not doubled: {result}");
    assert_eq!(result["boxAfterSecondShare"], "Worth a look https://x.com/someone/status/1\n\nAn article\nhttps://example.org/a", "{result}");
    server.stop();
}
