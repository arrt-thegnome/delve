//! `delve hunches` (step 7.7b, part 1): the hunch pages and the refused
//! ideas, read only. Each test runs the real `delve` on a throwaway
//! library with its own runs folder and state folder.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use delve::testdir::TestDir;

mod common;

/// A library, a runs folder and a state folder in one scratch folder.
fn scratch(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("hunches-cli-{name}"));
    fs::create_dir_all(dir.join("library/pages")).unwrap();
    fs::create_dir_all(dir.join("runs")).unwrap();
    fs::create_dir_all(dir.join("state/delve")).unwrap();
    fs::write(dir.join("library/README.md"), "# Library\n").unwrap();
    dir
}

fn page(dir: &Path, id: &str, lines: &str) {
    fs::write(dir.join(format!("library/pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
}

fn run(dir: &Path, name: &str, focus: &str, lines: &[serde_json::Value]) {
    let folder = dir.join("runs").join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("request.json"), serde_json::json!({ "focus": focus, "started": name.parse::<u64>().unwrap() }).to_string()).unwrap();
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::write(folder.join("report.jsonl"), text).unwrap();
}

fn delve(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args);
    common::isolate(&mut command);
    command.env("DELVE_AGENTS", dir.join("runs"));
    command.env("XDG_STATE_HOME", dir.join("state"));
    command.output().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn fixture(name: &str) -> TestDir {
    let dir = scratch(name);
    page(&dir, "settled", "title: Settled hunch\nkind: hunch\nsettles: Alan Clark's diaries\n");
    page(&dir, "bare", "title: Bare hunch\nkind: hunch\n");
    page(&dir, "p", "title: P\n");
    run(&dir, "100", "p", &[
        serde_json::json!({ "t": "followup", "text": "Refused link: the CIA -> Le Cercle. Rule: unread source.", "id": "p" }),
        serde_json::json!({ "t": "followup", "text": "Refused tie: A -> B. Rule: no record." }),
    ]);
    fs::write(dir.join("state/delve/hunches"), "100:2 sort ruled-out\n").unwrap();
    dir
}

/// Case 13: a heading per section with its count, then one line per row.
#[test]
fn hunches_prints_each_section_and_row() {
    let dir = fixture("plain");
    let o = delve(&dir, &["hunches", "--dir", dir.join("library").to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let text = out(&o);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "HUNCH PAGES (2)", "{text}");
    assert!(lines[1].starts_with("NO SETTLES") && lines[1].contains("Bare hunch") && lines[1].contains("[bare]"), "{text}");
    assert!(lines[2].starts_with("NOT HUNTED") && lines[2].contains("Settled hunch") && lines[2].contains("[settled]"), "{text}");
    assert_eq!(lines[3], "COULD BE TRUE (1)", "{text}");
    assert!(lines[4].contains("could be true") && lines[4].contains("Le Cercle") && lines[4].contains("[p]") && lines[4].contains("100:1") && lines[4].contains("sorted by the keyword rule"), "{text}");
    assert_eq!(lines[5], "NO RECORD FOUND (0)", "an empty section still prints its heading: {text}");
    assert_eq!(lines[6], "RULED OUT (1)", "{text}");
    assert!(lines[7].contains("ruled out") && lines[7].contains("100:2") && lines[7].contains("[p, the run's]") && lines[7].contains("sorted by you"), "{text}");
    assert_eq!(lines.len(), 8, "{text}");
}

/// Case 13: `--json` prints the same as one JSON object.
#[test]
fn hunches_json_is_one_object() {
    let dir = fixture("json");
    let o = delve(&dir, &["hunches", "--json", "--dir", dir.join("library").to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let v: serde_json::Value = serde_json::from_str(&out(&o)).unwrap_or_else(|e| panic!("{e}: {}", out(&o)));
    assert_eq!(v["pages"].as_array().unwrap().len(), 2);
    assert_eq!(v["pages"][0]["state"], "NO SETTLES");
    assert_eq!(v["counts"]["could-be"], 1);
    assert_eq!(v["counts"]["no-record"], 0);
    assert_eq!(v["counts"]["ruled-out"], 1);
    let refusals = v["refusals"].as_array().unwrap();
    assert_eq!(refusals[1]["key"], "100:2");
    assert_eq!(refusals[1]["sort"], "ruled-out");
    assert_eq!(refusals[1]["sorted_by"], "you");
    assert_eq!(refusals[1]["page"], "p");
    assert_eq!(refusals[1]["page_is_runs"], true);
}

/// Case 13: `--dir` reads another library, and an empty one prints every
/// heading with 0; nothing is written.
#[test]
fn hunches_reads_another_library_and_writes_nothing() {
    let dir = scratch("empty");
    let o = delve(&dir, &["hunches", "--dir", dir.join("library").to_str().unwrap()]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(out(&o), "HUNCH PAGES (0)\nCOULD BE TRUE (0)\nNO RECORD FOUND (0)\nRULED OUT (0)\n");
    assert!(!dir.join("state/delve/hunches").exists());
}

/// It's in the help.
#[test]
fn hunches_is_in_the_help() {
    let dir = scratch("help");
    let o = delve(&dir, &["--help"]);
    assert!(out(&o).contains("delve hunches [--json] [--dir FOLDER]"), "{}", out(&o));
}
