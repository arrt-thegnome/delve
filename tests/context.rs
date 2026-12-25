//! `delve context ID [--tokens N] [--dir FOLDER]` (step 10.14a-1): a reader's
//! plain-text preview of a page and the claims and open questions linked to
//! it directly, cut to an estimated token budget (UTF-8 bytes / 3, rounded
//! up). Run on the real `delve` with invented pages in throwaway libraries.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;
#[path = "context/cases.rs"]
mod cases;

/// A library holding these pages: (id, the whole file).
pub fn library(name: &str, pages: &[(&str, &str)]) -> TestDir {
    let dir = TestDir::new(&format!("context-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    for (id, text) in pages {
        fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    dir
}

/// The ferry question: a claim for it (the passenger book), one against it
/// (the dockyard log, an agent's unconfirmed label), an open weather
/// question and unrelated orchard records. `from_focus`: the ferry page
/// writes the for link and the dockyard claim the against link, citing its
/// source; otherwise the other way round, the passenger claim citing.
pub fn ferry(name: &str, from_focus: bool) -> TestDir {
    let (ferry_links, crossing_up, repairs_up) = if from_focus {
        ("children:\n  - crossing | for\n  - weather\n", "", "parents:\n  - ferry | against | 1\n")
    } else {
        ("children:\n  - repairs | against\n  - weather\n", "parents:\n  - ferry | for | 1\n", "")
    };
    let ferry_page = format!("---\ntitle: Was the ferry running in March?\nkind: question\nstate: open\n{ferry_links}---\nCheck March sailings against the repair log.\n");
    let crossing = format!("---\ntitle: A March crossing\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - Passenger book, March 4 (read: full)\n{crossing_up}---\nThe purser recorded a fare on March 4.\n");
    let repairs = format!("---\ntitle: Out of service in March\nkind: claim\nlabel: agent: DISPUTED\nfrom: agent\nsources:\n  - Dockyard log, March (read: excerpts)\n{repairs_up}---\nThe landing was closed for repairs throughout March.\n");
    library(
        name,
        &[
            ("ferry", &ferry_page),
            ("crossing", &crossing),
            ("repairs", &repairs),
            ("weather", "---\ntitle: Did ice close the channel?\nkind: question\nstate: open\n---\nFind the keeper's daily notes.\n"),
            ("orchard", "---\ntitle: Apple harvest\nkind: claim\nlabel: DOCUMENTED\nsources:\n  - Packing tickets (read: full)\n---\nUnrelated harvest records.\n"),
        ],
    )
}

pub fn run(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args);
    common::isolate(&mut command);
    command.current_dir(dir);
    for (key, value) in env {
        command.env(key, value);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

pub fn out(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).expect("stdout is UTF-8")
}

pub fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

/// `delve context ID --dir DIR [more]`, which must pass; its stdout.
pub fn context(dir: &Path, id: &str, more: &[&str]) -> String {
    let d = dir.to_string_lossy().into_owned();
    let mut args = vec!["context", id, "--dir", d.as_str()];
    args.extend_from_slice(more);
    let o = run(dir, &args, &[]);
    assert_eq!(o.status.code(), Some(0), "{}{}", out(&o), err(&o));
    out(&o)
}

/// ceil(UTF-8 bytes / 3): the estimate the command promises to keep to.
pub fn tokens(text: &str) -> usize {
    text.len().div_ceil(3)
}

/// The estimate the report says it used, from its "Estimated N of M tokens" line.
pub fn said(text: &str) -> (usize, usize) {
    let line = text.lines().find(|l| l.starts_with("Estimated ")).expect("an Estimated line");
    let words: Vec<&str> = line.split(' ').collect();
    (words[1].parse().unwrap(), words[3].parse().unwrap())
}

/// Each page's block, by the id in its head line ("  Title [id] · ..."):
/// the head and the indented lines under it.
pub fn blocks(text: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if line.starts_with("  ") && !line.starts_with("   ") {
            let id = line.split_once(" [").and_then(|(_, rest)| rest.split_once(']')).map(|(id, _)| id.to_string()).expect("a head names its id");
            map.insert(id.clone(), format!("{line}\n"));
            current = Some(id);
        } else if line.starts_with("    ") {
            map.get_mut(current.as_ref().expect("a page above")).unwrap().push_str(&format!("{line}\n"));
        } else {
            current = None;
        }
    }
    map
}

/// The ids of the pages in the section headed `name` ("FOR (1)").
pub fn section(text: &str, name: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if !line.starts_with(' ') {
            inside = line.starts_with(&format!("{name} ("));
        } else if inside && !line.starts_with("   ") {
            ids.push(line.split_once(" [").unwrap().1.split_once(']').unwrap().0.to_string());
        }
    }
    ids
}

#[test]
fn the_ferry_question_fits_at_600_from_either_end() {
    for from_focus in [true, false] {
        let dir = ferry(&format!("ends-{from_focus}"), from_focus);
        let text = context(&dir, "ferry", &["--tokens", "600"]);
        assert!(tokens(&text) <= 600, "{} tokens:\n{text}", tokens(&text));
        assert_eq!(said(&text), (tokens(&text), 600), "{text}");
        assert!(text.starts_with("Context for ferry"), "{text}");
        assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
        assert_eq!(section(&text, "FOCUS"), ["ferry"], "{text}");
        assert_eq!(section(&text, "FOR"), ["crossing"], "{text}");
        assert_eq!(section(&text, "AGAINST"), ["repairs"], "{text}");
        assert_eq!(section(&text, "OPEN QUESTIONS"), ["weather"], "{text}");
        let pages = blocks(&text);
        let (crossing, repairs) = (&pages["crossing"], &pages["repairs"]);
        assert!(crossing.contains("A March crossing [crossing] · claim · DOCUMENTED"), "{crossing}");
        assert!(crossing.contains("page source 1: Passenger book, March 4 (read: full)") && !crossing.contains("Dockyard"), "{crossing}");
        assert!(repairs.contains("· claim · agent says DISPUTED (no model named) · from an agent"), "{repairs}");
        assert!(repairs.contains("page source 1: Dockyard log, March (read: excerpts)") && !repairs.contains("Passenger"), "{repairs}");
        assert!(repairs.contains("link: child of the focus · against the focus"), "{repairs}");
        assert!(crossing.contains("link: child of the focus · for the focus"), "{crossing}");
        let (cited, plain) = if from_focus { (repairs, crossing) } else { (crossing, repairs) };
        let writer = if from_focus { "repairs" } else { "crossing" };
        assert!(cited.contains(&format!("written on {writer} · cites source 1 of {writer}")), "a link citation names its page: {cited}");
        assert!(plain.contains("written on ferry · no source cited"), "{plain}");
        assert!(pages["ferry"].contains("text: Check March sailings against the repair log."), "{text}");
        assert!(pages["weather"].contains("Did ice close the channel? [weather] · question · open"), "{text}");
        for unrelated in ["orchard", "Apple harvest", "Packing tickets", "harvest records"] {
            assert!(!text.contains(unrelated), "{unrelated} leaked:\n{text}");
        }
        assert!(text.contains("Left out to fit: nothing."), "{text}");
        assert!(text.contains("delve show ID") && text.contains("delve context ID"), "{text}");
    }
}

#[test]
fn the_focus_reads_alone() {
    let dir = ferry("alone", true);
    let text = context(&dir, "orchard", &[]);
    assert_eq!(section(&text, "FOCUS"), ["orchard"], "{text}");
    assert!(text.contains("No claims or open questions are linked to it directly."), "{text}");
    assert!(blocks(&text)["orchard"].contains("page source 1: Packing tickets (read: full)"), "{text}");
    assert!(!text.contains("ferry") && !text.contains("Passenger"), "{text}");
    assert_eq!(said(&text), (tokens(&text), 2000), "the default budget is 2,000:\n{text}");
}

#[test]
fn the_default_budget_is_2000_and_runs_repeat_exactly() {
    let dir = ferry("default", false);
    let plain = context(&dir, "ferry", &[]);
    assert_eq!(plain, context(&dir, "ferry", &["--tokens", "2000"]));
    assert_eq!(plain, context(&dir, "ferry", &[]), "the same call prints the same bytes");
    let short = context(&dir, "ferry", &["--tokens", "150"]);
    assert_eq!(short, context(&dir, "ferry", &["--tokens", "150"]));
}

#[test]
fn byte_counts_hold_on_stdout_at_small_boundary_and_large_budgets() {
    let dir = ferry("budgets", true);
    let d = dir.to_string_lossy().into_owned();
    let refused = run(&dir, &["context", "ferry", "--tokens", "1", "--dir", &d], &[]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty(), "nothing printed on a refusal");
    let e = err(&refused);
    let need: usize = e.split("needs about ").nth(1).and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("says what it needs: {e}"));
    let below = run(&dir, &["context", "ferry", "--tokens", &(need - 1).to_string(), "--dir", &d], &[]);
    assert_eq!(below.status.code(), Some(1), "{}", out(&below));
    assert!(below.stdout.is_empty());
    let mut seen: Vec<Vec<String>> = Vec::new();
    for budget in [need, need + 1, need + 7, 150, 600, 2000, 1_000_000] {
        let text = context(&dir, "ferry", &["--tokens", &budget.to_string()]);
        assert!(tokens(&text) <= budget, "{budget}: {} tokens\n{text}", tokens(&text));
        assert_eq!(said(&text), (tokens(&text), budget), "{text}");
        assert_eq!(section(&text, "FOCUS"), ["ferry"], "the focus comes first at {budget}");
        for line in text.lines().filter(|l| l.contains("page source ")) {
            let whole = ["page source 1: Passenger book, March 4 (read: full)", "page source 1: Dockyard log, March (read: excerpts)"];
            assert!(whole.iter().any(|w| line.trim() == *w), "a source is whole or absent: {line}");
        }
        seen.push(blocks(&text).into_keys().collect());
    }
    assert!(seen.windows(2).all(|w| w[0].iter().all(|id| w[1].contains(id))), "a bigger budget keeps what a smaller one showed: {seen:?}");
    assert_eq!(seen.last().unwrap().len(), 4, "{seen:?}");
    let at_need = context(&dir, "ferry", &["--tokens", &need.to_string()]);
    assert!(at_need.contains("Left out to fit: ") && !at_need.contains("Left out to fit: nothing"), "{at_need}");
    let large = context(&dir, "ferry", &["--tokens", "1000000"]);
    assert!(large.len() < 4_000, "no padding toward a large budget: {} bytes", large.len());
}

#[test]
fn nothing_is_written() {
    let dir = ferry("writes", true);
    let before = tree(&dir);
    for budget in ["1", "150", "600", "2000"] {
        let d = dir.to_string_lossy().into_owned();
        let _ = run(&dir, &["context", "ferry", "--tokens", budget, "--dir", &d], &[]);
    }
    let _ = run(&dir, &["context", "ferry"], &[("DELVE_DIR", &dir.to_string_lossy())]);
    assert_eq!(before, tree(&dir));
}

/// Every file under `dir`, with its bytes.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut map = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                map.insert(path.to_string_lossy().into_owned(), fs::read(&path).unwrap());
            }
        }
    }
    map
}
