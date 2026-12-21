//! `delve web URL|PAGE` run on the real `delve` (10.10b-1a): the cases
//! that end before any fetch (a link that isn't a web link, LOCAL, a page
//! with no link, an unknown id) and who may run it. Every run that could
//! reach a site has `DELVE_LOCAL` set, so no test here touches the
//! network; the reading itself is `src/web/tests.rs`'s, on a fake fetcher.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use delve::testdir::TestDir;

mod common;

/// A library with a work that has a link, and one that has none.
fn library(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("web-cmd-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/keepers.md"), "---\ntitle: How the keepers kept time\nkind: work\nformat: article\nlink: https://harbour.example/keepers\n---\nAn article.\n").unwrap();
    fs::write(dir.join("pages/unlinked.md"), "---\ntitle: The Station Log\nkind: work\nformat: book\n---\nA book.\n").unwrap();
    dir
}

/// `delve` with `--dir` and `env`, or under an agent (`agent`: DELVE_AGENT
/// and DELVE_DIR on the library, no `--dir` unless `args` gives one).
fn run(dir: &Path, args: &[&str], env: &[(&str, &str)], agent: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.args(args);
    common::isolate(&mut command);
    if agent {
        command.env("DELVE_AGENT", dir).env("DELVE_DIR", dir);
    } else {
        command.arg("--dir").arg(dir);
    }
    for (k, v) in env {
        command.env(k, v);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.output().unwrap()
}

fn said(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

const LOCAL: [(&str, &str); 1] = [("DELVE_LOCAL", "1")];

/// Case 9: only http and https, refused before any fetch (LOCAL off, so a
/// fetch would have been tried had the check not come first).
#[test]
fn only_web_links_are_read() {
    let dir = library("links");
    for link in ["ftp://x", "file:///etc/passwd", "javascript:alert(1)", "example.org"] {
        let out = run(&dir, &["web", link], &[], false);
        assert!(!out.status.success(), "{link}");
        assert!(said(&out).contains(&format!("Only web links open from here (http or https), not \"{link}\"")), "{link}: {}", said(&out));
    }
}

/// Case 10: LOCAL refuses a URL and a page's link, before any fetch.
#[test]
fn local_refuses_a_url_and_a_page() {
    let dir = library("local");
    for (target, url) in [("https://example.org/a", "https://example.org/a"), ("keepers", "https://harbour.example/keepers")] {
        let out = run(&dir, &["web", target], &LOCAL, false);
        assert!(!out.status.success(), "{target}");
        let text = said(&out);
        assert!(text.contains(&format!("LOCAL is on (no network): can't read {url} (turn LOCAL off, or open it in your browser)")), "{target}: {text}");
    }
}

/// Case 11: a work with no link, and an id the library hasn't, in the
/// library's own words.
#[test]
fn a_page_without_a_link_or_not_in_the_library_is_said() {
    let dir = library("ids");
    let out = run(&dir, &["web", "unlinked"], &LOCAL, false);
    assert!(!out.status.success());
    assert!(said(&out).contains("\"The Station Log\" has no link to read (a work's link: line)"), "{}", said(&out));

    let out = run(&dir, &["web", "nope"], &LOCAL, false);
    let show = run(&dir, &["show", "nope"], &[], false);
    assert!(!out.status.success() && !show.status.success());
    let words = String::from_utf8_lossy(&show.stderr).trim().to_string();
    assert!(!words.is_empty() && said(&out).trim() == words, "web: {} show: {words}", said(&out));
}

/// It reads one target: none, or two, is refused.
#[test]
fn it_takes_one_target() {
    let dir = library("one");
    let out = run(&dir, &["web", "https://a.example/", "https://b.example/"], &LOCAL, false);
    assert!(!out.status.success());
    assert!(said(&out).contains("one"), "{}", said(&out));
    let out = run(&dir, &["web"], &LOCAL, false);
    assert!(!out.status.success());
}

/// Case 13: an agent may, in its own folder only; the Navigator may not;
/// `--help` lists it.
#[test]
fn agents_may_and_the_navigator_may_not() {
    let dir = library("who");
    // Past the agent's wall it reaches LOCAL's refusal: no network.
    let out = run(&dir, &["web", "keepers"], &LOCAL, true);
    assert!(said(&out).contains("LOCAL is on (no network): can't read https://harbour.example/keepers"), "{}", said(&out));

    let other = TestDir::new("web-cmd-other");
    let out = run(&dir, &["web", "keepers", "--dir", &other.to_string_lossy()], &LOCAL, true);
    assert!(!out.status.success());
    assert!(said(&out).contains("agents work only in their own research folder (no --dir)"), "{}", said(&out));

    let out = run(&dir, &["web", "keepers"], &[("DELVE_LOCAL", "1"), ("DELVE_READ_ONLY", "1")], false);
    assert!(!out.status.success());
    assert!(said(&out).contains("the Navigator only reads the library: 'web' isn't allowed here"), "{}", said(&out));

    let out = run(&dir, &["--help"], &[], false);
    assert!(String::from_utf8_lossy(&out.stdout).contains("delve web URL|PAGE"), "{}", said(&out));
}
