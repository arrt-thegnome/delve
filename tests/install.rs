//! `bin/install` installs the program its build just made. The build
//! follows `CARGO_TARGET_DIR`, so the install must too: with the variable
//! set it once copied an old program left in the checkout's own `target/`
//! and still said "Installed".
//! Each test runs the real script in a throwaway checkout, with a stand-in
//! `bin/build` and every folder it writes to (program, data, config, home)
//! inside the test's own folder.

use std::path::Path;
use std::process::Command;

use delve::testdir::{script, TestDir};

/// A plain file (the stand-in programs are only copied, never run).
fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A checkout holding the real `bin/install`, a `bin/build` that writes
/// `built` where cargo would (or nothing, for None), and an old program in
/// the checkout's own `target/`.
fn checkout(name: &str, built: Option<&str>) -> TestDir {
    let dir = TestDir::new(&format!("install-{name}"));
    let real = Path::new(env!("CARGO_MANIFEST_DIR"));
    let bin = dir.join("root/bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(&bin, "install", &std::fs::read_to_string(real.join("bin/install")).unwrap());
    let build = match built {
        Some(text) => format!("#!/bin/sh\nset -eu\nROOT=\"$(CDPATH= cd -- \"$(dirname -- \"$0\")/..\" && pwd)\"\ncd \"$ROOT\"\nmkdir -p \"${{CARGO_TARGET_DIR:-target}}/release\"\nprintf '%s' '{text}' > \"${{CARGO_TARGET_DIR:-target}}/release/delve\"\n"),
        None => "#!/bin/sh\nexit 0\n".to_string(),
    };
    script(&bin, "build", &build);
    write(&dir.join("root/share/delve.svg"), "<svg/>\n");
    write(&dir.join("root/share/delve.desktop"), "[Desktop Entry]\nExec=delve %u\n");
    dir
}

/// Runs the install; its exit, and the program it left installed.
fn install(dir: &Path, target: Option<&str>) -> (bool, Option<String>, String) {
    let mut command = Command::new(dir.join("root/bin/install"));
    command.current_dir(dir).env("HOME", dir.join("home")).env("XDG_BIN_HOME", dir.join("out/bin")).env("XDG_DATA_HOME", dir.join("out/data")).env("XDG_CONFIG_HOME", dir.join("out/config")).env_remove("CARGO_TARGET_DIR");
    if let Some(target) = target {
        command.env("CARGO_TARGET_DIR", target);
    }
    let out = command.output().unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), std::fs::read_to_string(dir.join("out/bin/delve")).ok(), said)
}

#[test]
fn the_build_s_own_folder_is_the_one_installed_from() {
    // With no variable, the checkout's own target/.
    let dir = checkout("plain", Some("new"));
    write(&dir.join("root/target/release/delve"), "old");
    let (ok, installed, said) = install(&dir, None);
    assert!(ok && installed.as_deref() == Some("new"), "{said}");

    // An absolute CARGO_TARGET_DIR: the old program in target/ is left alone.
    let dir = checkout("absolute", Some("new"));
    write(&dir.join("root/target/release/delve"), "old");
    let custom = dir.join("custom");
    let (ok, installed, said) = install(&dir, Some(&custom.to_string_lossy()));
    assert!(ok && installed.as_deref() == Some("new"), "the build's folder, not the checkout's old program: {installed:?}\n{said}");

    // A relative one is read from the checkout's top folder, as the build reads it.
    let dir = checkout("relative", Some("new"));
    write(&dir.join("root/target/release/delve"), "old");
    let (ok, installed, said) = install(&dir, Some("elsewhere"));
    assert!(ok && installed.as_deref() == Some("new"), "{installed:?}\n{said}");
    assert!(dir.join("root/elsewhere/release/delve").exists());
}

#[test]
fn no_program_where_the_build_writes_is_refused_and_nothing_is_replaced() {
    let dir = checkout("missing", None);
    write(&dir.join("root/target/release/delve"), "old");
    write(&dir.join("out/bin/delve"), "installed before");
    let custom = dir.join("custom");
    let (ok, installed, said) = install(&dir, Some(&custom.to_string_lossy()));
    assert!(!ok, "{said}");
    assert_eq!(installed.as_deref(), Some("installed before"), "{said}");
    assert!(said.contains("custom/release/delve") && !said.contains("Installed "), "it names the missing file: {said}");
}
