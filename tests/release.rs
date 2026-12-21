//! The release downloads: `scripts/package-release.sh` packs the Linux
//! tarball (its `install.sh` puts Delve in the user's home folder), and
//! `.github/workflows/release.yml` runs it for every target on a pushed
//! version tag. The script is run with `--bin`, on the binary this test
//! build made, so no test starts a release build.

use std::collections::BTreeMap;
use std::path::Path;
#[cfg(target_os = "linux")]
use std::path::PathBuf;
use std::process::{Command, Output};

#[cfg(target_os = "linux")]
use delve::testdir::TestDir;

mod common;

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

/// `version = "…"` under `[package]` in `Cargo.toml`.
fn cargo_version() -> String {
    let manifest = read("Cargo.toml");
    let package = manifest.split("[package]").nth(1).expect("Cargo.toml has [package]");
    let line = package.lines().find(|l| l.trim_start().starts_with("version")).expect("[package] has a version");
    line.split('"').nth(1).expect("version = \"…\"").to_string()
}

fn ok(out: &Output, what: &str) -> String {
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{what} failed ({}):\n{stdout}\n{stderr}", out.status);
    stdout.into_owned()
}

/// Packs the Linux tarball from this test build's `delve` into `out`.
#[cfg(target_os = "linux")]
fn pack_linux(out: &Path) -> PathBuf {
    let run = Command::new("sh")
        .arg(root().join("scripts/package-release.sh"))
        .args(["--bin", env!("CARGO_BIN_EXE_delve"), "--out"])
        .arg(out)
        .arg("x86_64-unknown-linux-gnu")
        .current_dir(root())
        .output()
        .expect("runs scripts/package-release.sh");
    ok(&run, "scripts/package-release.sh");
    out.join(format!("delve-{}-x86_64-linux.tar.gz", cargo_version()))
}

#[cfg(target_os = "linux")]
#[test]
fn the_linux_tarball_holds_the_program_its_files_and_nothing_else() {
    let dir = TestDir::new("release-tarball");
    let tarball = pack_linux(dir.path());
    assert!(tarball.is_file(), "no {} (the name takes Cargo.toml's version)", tarball.display());
    let list = ok(&Command::new("tar").arg("-tzf").arg(&tarball).output().unwrap(), "tar -tzf");
    // One top folder named like the archive, so unpacking makes one folder.
    let top = format!("delve-{}-x86_64-linux/", cargo_version());
    let mut files: Vec<&str> = Vec::new();
    for entry in list.lines() {
        let rel = entry.strip_prefix(&top).unwrap_or_else(|| panic!("{entry} is outside {top}"));
        if !rel.is_empty() && !rel.ends_with('/') {
            files.push(rel);
        }
    }
    files.sort();
    // THIRD-PARTY-NOTICES.md: the program draws icons redrawn from Lucide,
    // whose ISC licence asks for its notice in every copy.
    assert_eq!(
        files,
        [
            "IBMPlexMono-OFL.txt",
            "IBMPlexSans-OFL.txt",
            "LICENSE",
            "Noto-OFL.txt",
            "README.md",
            "THIRD-PARTY-NOTICES.md",
            "delve",
            "install.sh",
            "share/delve.desktop",
            "share/delve.svg"
        ]
    );
}

#[test]
fn the_archive_version_is_cargo_toml_s_and_delve_prints_it() {
    let version = cargo_version();
    // Any MAJOR.MINOR.PATCH, so a version bump doesn't fail the release's
    // own bin/test before publication.
    let parts: Vec<&str> = version.split('.').collect();
    assert!(
        parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())),
        "Cargo.toml's version is MAJOR.MINOR.PATCH: {version:?}"
    );
    // The release workflow checks the tag against the same line.
    assert!(read(".github/workflows/release.yml").contains("Cargo.toml"), "the tag is checked against Cargo.toml");
    let mut command = Command::new(env!("CARGO_BIN_EXE_delve"));
    command.arg("--version");
    common::isolate(&mut command);
    let printed = ok(&command.output().unwrap(), "delve --version");
    assert_eq!(printed.trim(), format!("delve {version}"));
    // The script names its archives from the same line of Cargo.toml.
    let script = read("scripts/package-release.sh");
    assert!(script.contains("Cargo.toml"), "the script reads the version from Cargo.toml");
    assert!(script.contains("delve-$VERSION-x86_64-linux.tar.gz"), "the Linux archive name");
    assert!(script.contains("delve-$VERSION-macos-universal.zip"), "the macOS archive name");
}

/// Every file under `dir`, with its bytes and modified time.
#[cfg(target_os = "linux")]
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, std::time::SystemTime)> {
    let mut files = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let meta = std::fs::symlink_metadata(&path).unwrap();
                files.insert(path.clone(), (std::fs::read(&path).unwrap_or_default(), meta.modified().unwrap()));
            }
        }
    }
    files
}

#[cfg(target_os = "linux")]
#[test]
fn install_sh_puts_delve_in_the_home_folder_and_a_second_run_changes_nothing() {
    let dir = TestDir::new("release-install");
    let tarball = pack_linux(&dir.join("dist"));
    let unpacked = dir.join("unpacked");
    std::fs::create_dir_all(&unpacked).unwrap();
    ok(&Command::new("tar").arg("-xzf").arg(&tarball).arg("-C").arg(&unpacked).output().unwrap(), "tar -xzf");
    let folder = unpacked.join(format!("delve-{}-x86_64-linux", cargo_version()));
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let install = || {
        let out = Command::new("sh")
            .arg(folder.join("install.sh"))
            .current_dir(&folder)
            .env("HOME", &home)
            .env_remove("XDG_BIN_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .output()
            .unwrap();
        ok(&out, "install.sh")
    };
    install();
    let bin = home.join(".local/bin/delve");
    let desktop = home.join(".local/share/applications/delve.desktop");
    let icon = home.join(".local/share/icons/hicolor/scalable/apps/delve.svg");
    assert_eq!(std::fs::read(&bin).unwrap(), std::fs::read(folder.join("delve")).unwrap(), "the program");
    let entry = std::fs::read_to_string(&desktop).unwrap();
    assert!(entry.contains(&format!("Exec=\"{}\" %u", bin.display())), "the launcher runs the installed program:\n{entry}");
    assert!(entry.contains("MimeType=x-scheme-handler/delve;"), "{entry}");
    assert_eq!(std::fs::read(&icon).unwrap(), std::fs::read(root().join("share/delve.svg")).unwrap(), "the icon");
    let version = ok(&Command::new(&bin).arg("--version").output().unwrap(), "installed delve --version");
    assert_eq!(version.trim(), format!("delve {}", cargo_version()));

    let before = snapshot(&home);
    install();
    assert_eq!(snapshot(&home), before, "the second run changed a file in the home folder");
}

/// A home folder with a space, `&` and `|` in its path: the launcher entry
/// still runs the installed program (quoted, as the desktop entry spec
/// wants), where an unquoted sed replacement broke the line. A path with a
/// character the spec makes awkward to quote (`"`, `` ` ``, `$`, `\`) is
/// refused in words, writing nothing.
#[cfg(target_os = "linux")]
#[test]
fn install_sh_quotes_a_home_folder_with_a_space_and_symbols() {
    let dir = TestDir::new("release-install-odd-home");
    let tarball = pack_linux(&dir.join("dist"));
    let unpacked = dir.join("unpacked");
    std::fs::create_dir_all(&unpacked).unwrap();
    ok(&Command::new("tar").arg("-xzf").arg(&tarball).arg("-C").arg(&unpacked).output().unwrap(), "tar -xzf");
    let folder = unpacked.join(format!("delve-{}-x86_64-linux", cargo_version()));
    let run = |home: &Path| {
        std::fs::create_dir_all(home).unwrap();
        Command::new("sh")
            .arg(folder.join("install.sh"))
            .current_dir(&folder)
            .env("HOME", home)
            .env_remove("XDG_BIN_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .output()
            .unwrap()
    };

    let home = dir.join("my home & mine|2");
    ok(&run(&home), "install.sh");
    let bin = home.join(".local/bin/delve");
    let entry = std::fs::read_to_string(home.join(".local/share/applications/delve.desktop")).unwrap();
    let exec: Vec<&str> = entry.lines().filter(|l| l.starts_with("Exec=")).collect();
    assert_eq!(exec, [format!("Exec=\"{}\" %u", bin.display()), format!("Exec=\"{}\" --fresh", bin.display())], "{entry}");

    let odd = dir.join("cost $5");
    let out = run(&odd);
    assert!(!out.status.success(), "a home path with $ is refused");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("can't write a launcher entry"), "says why: {stderr}");
    assert!(!odd.join(".local").exists(), "nothing written for a refused path");
}

/// `.github/workflows/release.yml` as JSON, through Python's YAML reader,
/// or `None` where that isn't installed (the text checks below still run).
fn workflow_json(text: &str) -> Option<serde_json::Value> {
    use std::io::Write;
    let mut python = Command::new("python3")
        .args(["-c", "import sys, json, yaml; json.dump(yaml.safe_load(sys.stdin), sys.stdout)"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    python.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    let out = python.wait_with_output().unwrap();
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("No module named 'yaml'"), "release.yml doesn't parse as YAML:\n{stderr}");
        eprintln!("release.yml: PyYAML isn't installed; skipped the YAML parse");
        return None;
    }
    Some(serde_json::from_slice(&out.stdout).expect("JSON from python"))
}

#[test]
fn the_release_workflow_runs_on_version_tags_and_packs_every_target() {
    let text = read(".github/workflows/release.yml");
    for target in ["x86_64-unknown-linux-gnu", "universal-apple-darwin"] {
        assert!(
            text.lines().any(|l| l.trim_start().starts_with(&format!("scripts/package-release.sh {target}"))
                || l.trim_start().starts_with(&format!("run: scripts/package-release.sh {target}"))),
            "release.yml runs scripts/package-release.sh {target}"
        );
    }
    // Actions pinned to a full commit, and no secret but the workflow's own token.
    for line in text.lines().filter(|l| l.trim_start().trim_start_matches("- ").starts_with("uses:")) {
        let at = line.split('@').nth(1).unwrap_or("");
        let sha: String = at.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        assert_eq!(sha.len(), 40, "not pinned to a full commit: {line}");
        assert!(line.contains('#'), "the version in a comment: {line}");
    }
    for (i, _) in text.match_indices("secrets.") {
        assert!(text[i..].starts_with("secrets.GITHUB_TOKEN"), "a secret other than GITHUB_TOKEN: {}", &text[i..i + 40]);
    }
    assert!(text.contains("gh release create"), "the release step uses gh");

    let Some(yaml) = workflow_json(&text) else { return };
    // PyYAML reads the key `on` as true.
    let on = yaml.get("on").or_else(|| yaml.get("true")).expect("release.yml has `on:`");
    let triggers = on.as_object().expect("`on:` is a map");
    assert_eq!(triggers.keys().collect::<Vec<_>>(), ["push", "workflow_dispatch"]);
    assert_eq!(triggers["workflow_dispatch"]["inputs"]["tag"]["required"], true);
    let push = triggers["push"].as_object().expect("push: is a map");
    assert_eq!(push.keys().collect::<Vec<_>>(), ["tags"], "a push of tags only, no branches");
    assert_eq!(push["tags"], serde_json::json!(["v*"]));
    let jobs = yaml["jobs"].as_object().expect("jobs");
    let runs_on: BTreeMap<_, _> = jobs.iter().map(|(name, job)| (name.as_str(), job["runs-on"].as_str().unwrap_or(""))).collect();
    assert_eq!(runs_on.get("linux"), Some(&"ubuntu-22.04"), "{runs_on:?}");
    assert_eq!(runs_on.get("macos"), Some(&"macos-latest"), "{runs_on:?}");
    assert_eq!(jobs["linux"]["needs"], "linux_test");
    assert_eq!(jobs["linux_test"]["runs-on"], "ubuntu-latest");
    // Linux packages against the older glibc after the test runner passes.
    for name in ["linux", "macos"] {
        let test_job = if name == "linux" { "linux_test" } else { name };
        let steps = jobs[test_job]["steps"].as_array().expect("steps");
        let run_of = |s: &serde_json::Value| s.get("run").and_then(|r| r.as_str()).unwrap_or("").trim().to_string();
        let test = steps.iter().position(|s| run_of(s) == "bin/test");
        let pdfium = steps.iter().position(|s| run_of(s) == "scripts/get-pdfium");
        assert!(matches!((pdfium, test), (Some(p), Some(t)) if p < t), "{name}: install PDFium before testing");
        let pack = jobs[name]["steps"].as_array().unwrap().iter().position(|s| run_of(s).starts_with("scripts/package-release.sh ")).expect("package step");
        if name == test_job {
            assert!(test.unwrap() < pack, "{name}: bin/test before the script");
        }
    }
    let release = jobs.get("release").expect("a release job");
    assert!(release["if"].as_str().unwrap().contains("refs/heads/main"));
    assert!(text.contains("git/refs") && text.contains("sha=\"$GITHUB_SHA\""));
    assert_eq!(release["needs"], serde_json::json!(["linux", "macos"]));
    assert_eq!(release["permissions"]["contents"], "write", "gh release create needs contents: write");
}

/// The token that can write the release reaches only the steps that call
/// `gh`: not the whole workflow or a job (where every build script, test
/// and crate's build.rs could read it), and no checkout leaves it in
/// `.git/config`.
#[test]
fn the_release_token_reaches_only_the_steps_that_call_gh() {
    let text = read(".github/workflows/release.yml");
    // Without PyYAML, the text: one `persist-credentials: false` per checkout.
    let checkouts = text.lines().filter(|l| l.contains("uses: actions/checkout@")).count();
    let unpersisted = text.lines().filter(|l| l.trim() == "persist-credentials: false").count();
    assert!(checkouts > 0, "release.yml checks out the repo");
    assert_eq!(unpersisted, checkouts, "every checkout says persist-credentials: false");

    let Some(yaml) = workflow_json(&text) else { return };
    assert!(yaml.get("env").and_then(|e| e.get("GH_TOKEN")).is_none(), "GH_TOKEN is set for the whole workflow");
    let jobs = yaml["jobs"].as_object().expect("jobs");
    assert_eq!(yaml["permissions"]["contents"], "read");
    let mut gh_steps = 0;
    for (name, job) in jobs {
        if name != "release" {
            assert_ne!(job["permissions"]["contents"], "write", "{name} must be read-only");
        }
        assert!(job.get("env").and_then(|e| e.get("GH_TOKEN")).is_none(), "{name}: GH_TOKEN is set for the whole job");
        for step in job["steps"].as_array().expect("steps") {
            let label = step.get("name").or_else(|| step.get("uses")).and_then(|v| v.as_str()).unwrap_or("?");
            let run = step.get("run").and_then(|r| r.as_str()).unwrap_or("");
            let calls_gh = run.lines().any(|l| l.trim_start().starts_with("gh ") || l.contains("$(gh "));
            let token = step.get("env").and_then(|e| e.get("GH_TOKEN")).and_then(|t| t.as_str());
            if calls_gh {
                gh_steps += 1;
                assert_eq!(token, Some("${{ secrets.GITHUB_TOKEN }}"), "{name} / {label}: calls gh without its own GH_TOKEN");
            } else {
                assert!(token.is_none(), "{name} / {label}: has GH_TOKEN but doesn't call gh");
            }
            if step.get("uses").and_then(|u| u.as_str()).is_some_and(|u| u.starts_with("actions/checkout@")) {
                assert_eq!(step["with"]["persist-credentials"], serde_json::json!(false), "{name}: a checkout keeps its credentials");
            }
        }
    }
    assert_eq!(gh_steps, 1, "only the final release step calls gh");
}
