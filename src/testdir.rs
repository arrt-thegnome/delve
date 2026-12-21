//! Tests' scratch folders (Dec 3 2026, the 6.7 retro): every test folder
//! is made here and removed when its guard drops, panics included. Before
//! this, tests named folders `delve-…-{pid}` under the temp folder and left
//! them: 20,760 of them filled /tmp's quota and failed `bin/test`.
//!
//! `pub` (not `#[cfg(test)]`) because the program's tests and
//! `crates/delve-web`'s use it from outside the library's own test build.
//! The source check below keeps every other file off `temp_dir()`.

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A test's folder, `temp_dir()/delve-{name}-{pid}-{n}`: made empty by
/// [`TestDir::new`], removed with everything in it when this drops.
#[doc(hidden)]
#[derive(Debug)]
pub struct TestDir(PathBuf);

impl TestDir {
    /// A fresh, empty folder named after `name`.
    pub fn new(name: &str) -> TestDir {
        let dir = TestDir::unmade(name);
        std::fs::create_dir_all(&dir.0).unwrap_or_else(|e| panic!("can't make {}: {e}", dir.0.display()));
        dir
    }

    /// The same name, not made yet (for a test that checks something makes
    /// it, or never does); still removed on drop.
    pub fn unmade(name: &str) -> TestDir {
        // Tests run on parallel threads of one process: the pid alone
        // isn't unique, so a process-wide count follows it.
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let n = MADE.fetch_add(1, Ordering::Relaxed);
        let base = std::env::temp_dir();
        let base = std::fs::canonicalize(&base).unwrap_or(base);
        let dir = base.join(format!("delve-{name}-{}-{n}", std::process::id()));
        // (A folder left by an earlier process with this pid.)
        let _ = std::fs::remove_dir_all(&dir);
        TestDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    /// Removes the folder, and the folders tests make beside it with
    /// `dir.with_extension("run")` (a library's run or agents folder):
    /// every `{name}.*` next to it.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
        let (Some(parent), Some(name)) = (self.0.parent(), self.0.file_name()) else { return };
        let prefix = format!("{}.", name.to_string_lossy());
        let Ok(entries) = std::fs::read_dir(parent) else { return };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&prefix) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

impl Deref for TestDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for TestDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

/// An executable script `dir/name` holding `body`, for a test to run (a
/// fake `curl`, a stub agent). A child process (`install -m 755`) makes
/// it, so this process never holds it open for writing: tests run on
/// threads of one process, and a thread forking while a script is open
/// for writing carries that handle into its child, so running the script
/// fails "Text file busy" until the child execs (retro Dec 10 2026: twice
/// in two days). The body goes through a file beside it, removed after.
#[doc(hidden)]
pub fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    let staged = dir.join(format!(".{name}.body"));
    std::fs::write(&staged, body).unwrap_or_else(|e| panic!("can't write {}: {e}", staged.display()));
    let made = std::process::Command::new("install").arg("-m").arg("755").arg(&staged).arg(&path).status();
    let _ = std::fs::remove_file(&staged);
    assert!(made.as_ref().is_ok_and(|s| s.success()), "install couldn't make {}: {made:?}", path.display());
    path
}

#[cfg(test)]
mod tests {
    use super::TestDir;
    use std::path::PathBuf;

    #[test]
    fn a_test_folder_is_gone_when_its_guard_drops() {
        let dir = TestDir::new("testdir-drop");
        let path = dir.to_path_buf();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        // A run folder beside it, the way the page and write tests make one.
        let beside = dir.with_extension("run");
        std::fs::create_dir_all(&beside).unwrap();
        assert!(path.is_dir(), "there while held");
        drop(dir);
        assert!(!path.exists(), "gone after the drop: {}", path.display());
        assert!(!beside.exists(), "and the folder beside it: {}", beside.display());
    }

    #[test]
    fn a_test_folder_is_gone_when_its_test_panics() {
        let made = std::sync::Mutex::new(None::<PathBuf>);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let dir = TestDir::new("testdir-panic");
            std::fs::write(dir.join("a.txt"), "a").unwrap();
            *made.lock().unwrap() = Some(dir.to_path_buf());
            panic!("a failing test");
        }));
        assert!(result.is_err());
        let path = made.lock().unwrap().clone().unwrap();
        assert!(!path.exists(), "gone after the panic: {}", path.display());
    }

    #[test]
    fn two_folders_with_one_name_are_two_folders() {
        let (a, b) = (TestDir::new("testdir-twice"), TestDir::new("testdir-twice"));
        assert_ne!(a.path(), b.path());
        let name = a.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(&format!("delve-testdir-twice-{}-", std::process::id())), "{name}");
    }

    /// Outside this file, no source under `src/`, `crates/` or `tests/` makes a folder
    /// in the temp folder itself (the way `clock::tests::
    /// only_the_clock_reads_the_wall_clock` holds the clock).
    #[test]
    fn only_testdir_makes_temp_folders() {
        const ALLOWED: &[(&str, usize, &str)] = &[
            // A model call's working folder (`make_work_dir` used by `trial`,
            // `start_with_registry`, and `stand_in`): removed when `Running` drops.
            ("src/models/running.rs", 1, "a call's working folder, removed by Running's Drop"),
            // Its own crate, which Delve depends on (so it can't use this
            // helper), with its own guard that removes the folder on drop.
            ("crates/ns-audio/src/decode.rs", 1, "ns-audio's own TempDir guard"),
            // `delve page` outside a run: page.rs's Scratch removes its copy.
            ("src/cli/write.rs", 1, "delve page's scratch folder outside a run; page.rs's Scratch removes its copy"),
            // A page printed to a PDF: the browser's throwaway profile.
            ("src/web/print.rs", 1, "a print's browser profile, removed by Profile's Drop"),
        ];
        let found = temp_folder_reads(crate::source_tree::repo());
        let wrong: Vec<String> = found
            .iter()
            .filter(|(file, n)| *n > ALLOWED.iter().find(|a| a.0 == file).map_or(0, |a| a.1))
            .map(|(file, n)| format!("{file} ({n})"))
            .collect();
        assert!(wrong.is_empty(), "make test folders with testdir::TestDir, which removes them: {}", wrong.join(", "));
    }

    /// Each `.rs` file of `repo` but this one that names the temp folder,
    /// with how often: read whole, tests and test blocks too, since tests
    /// are what leaked the folders.
    fn temp_folder_reads(repo: &std::path::Path) -> Vec<(String, usize)> {
        // `env::temp_dir`, not `temp_dir()`: a call passed as a function
        // (`unwrap_or_else(std::env::temp_dir)`) has no brackets.
        let needle = concat!("env::", "temp_dir");
        // (`tests/` too: its integration tests leaked 46 folders a run.)
        crate::source_tree::rust_files_in(repo, &["src", "crates", "tests"])
            .into_iter()
            .filter(|rel| rel != "src/testdir.rs")
            .map(|rel| {
                let n = crate::source_tree::read_in(repo, &rel).matches(needle).count();
                (rel, n)
            })
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    #[test]
    fn a_script_runs_and_leaves_only_itself() {
        let dir = TestDir::new("testdir-script");
        let path = super::script(&dir, "hello.sh", "#!/bin/sh\necho \"hi $1\"\n");
        let out = std::process::Command::new(&path).arg("there").output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "hi there\n");
        let names: Vec<String> = std::fs::read_dir(&*dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["hello.sh".to_string()], "the staged body is gone");
    }

    /// Retro Dec 10 2026: a test that wrote a fake `curl` and made it
    /// executable failed "Text file busy" (twice in two days) when another
    /// test thread forked while the file was still open for writing. Every
    /// test script is made by `testdir::script`, which never holds one
    /// open; no other file sets an executable mode.
    #[test]
    fn only_testdir_makes_scripts() {
        const ALLOWED: &[(&str, usize, &str)] = &[
            // Folders, not scripts: their mode is put back after a test
            // that locks them.
            ("src/scene/health_pane/tests.rs", 1, "a pages folder's mode put back"),
            ("src/app/welcome_6c_tests.rs", 1, "a locked folder's mode put back"),
        ];
        let needle = concat!("from_mode(0o", "755)");
        let wrong: Vec<String> = crate::source_tree::rust_files(&["src", "crates", "tests"])
            .into_iter()
            .filter(|rel| rel != "src/testdir.rs")
            .filter_map(|rel| {
                let n = crate::source_tree::read_in(crate::source_tree::repo(), &rel).matches(needle).count();
                (n > ALLOWED.iter().find(|a| a.0 == rel).map_or(0, |a| a.1)).then(|| format!("{rel} ({n})"))
            })
            .collect();
        assert!(wrong.is_empty(), "make test scripts with delve::testdir::script: {}", wrong.join(", "));
    }

    /// 10.5a: a temp folder planted three folders down, after a `mod
    /// tests;` line, is found, and so is one inside an inline test block
    /// (this guard reads tests whole).
    #[test]
    fn the_temp_folder_guard_reads_nested_files_and_test_blocks() {
        let dir = TestDir::new("testdir-plant");
        let call = concat!("std::env::", "temp_dir()");
        let text = format!("#[cfg(test)]\nmod tests;\nfn f() {{ {call}; }}\n#[cfg(test)]\nmod more {{\n    fn t() {{ {call}; }}\n}}\n");
        for (rel, text) in [("src/a/b/c.rs", text.as_str()), ("crates/x/src/m.rs", ""), ("tests/t.rs", "")] {
            std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), text).unwrap();
        }
        assert_eq!(temp_folder_reads(&dir), vec![("src/a/b/c.rs".to_string(), 2)]);
    }

    /// Starting Vulkan, and opening the card on it. (`concat!`, so this
    /// file never matches itself. `Instance::`, not `::new`, so
    /// `Instance::default()` counts. In `OPENS`, the first also finds the
    /// shared opener's own `open`; the second finds a call with no path,
    /// after `use gpu::*`.)
    const STARTS: &[&str] = &[concat!("wgpu::", "Instance::")];
    const OPENS: &[&str] = &[concat!("gpu::", "open"), concat!("open(", "&instance")];

    /// Each `.rs` file of `repo` with a line holding one of `needles`, with
    /// how many such lines: read whole, tests and test blocks too.
    fn graphics_calls(repo: &std::path::Path, needles: &[&str]) -> Vec<(String, usize)> {
        crate::source_tree::rust_files_in(repo, &["src", "crates", "tests"])
            .into_iter()
            .map(|rel| {
                let n = crate::source_tree::read_in(repo, &rel).lines().filter(|l| needles.iter().any(|needle| l.contains(needle))).count();
                (rel, n)
            })
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    /// About 37 tests each started their own Vulkan, on 28 threads, and the
    /// test program crashed inside the loader. Vulkan starts in the shared
    /// opener and for the window (which needs its display), nowhere else.
    /// Those two open the card, and `delve shot` asks the shared opener; a
    /// test takes `test_gpu()`, which fails it when the card can't be opened.
    #[test]
    fn only_the_shared_opener_starts_vulkan() {
        let once = |files: &[&str]| files.iter().map(|f| (f.to_string(), 1)).collect::<Vec<_>>();
        let (shared, window, shot) = ("crates/delve-render/src/shared_gpu.rs", "src/app.rs", "src/shot.rs");
        let repo = crate::source_tree::repo();
        assert_eq!(graphics_calls(repo, STARTS), once(&[shared, window]), "start Vulkan through delve_render::shared_gpu (tests: test_gpu())");
        assert_eq!(graphics_calls(repo, OPENS), once(&[shared, window, shot]), "open the card through delve_render::shared_gpu (tests: test_gpu())");
    }

    #[test]
    fn the_vulkan_guard_reads_nested_files_and_test_blocks() {
        let dir = TestDir::new("testdir-plant-gpu");
        let call = concat!("let instance = wgpu::", "Instance::new(d); gpu::", "open(", "&instance, None)");
        let block = format!("#[cfg(test)]\nmod tests;\nfn f() {{}}\n#[cfg(test)]\nmod more {{\n    fn t() {{ {call}; }}\n}}\n");
        for (rel, text) in [("src/a/b/c/tests.rs", call), ("crates/x/src/m.rs", block.as_str()), ("tests/t.rs", "")] {
            std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), text).unwrap();
        }
        let both = vec![("crates/x/src/m.rs".to_string(), 1), ("src/a/b/c/tests.rs".to_string(), 1)];
        assert_eq!((graphics_calls(&dir, STARTS), graphics_calls(&dir, OPENS)), (both.clone(), both));
    }
}
