//! A web page printed to a PDF by an installed Chromium or Chrome, headless
//! and in a throwaway profile. The browser runs the page's scripts, so it
//! also fetches whatever the page pulls in. The platform's own parts (the
//! browsers' names, stopping one) stay in this file.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::only_web;

/// Prints a web page to a PDF. `ChromiumPrinter` is the real one; tests
/// give a fake.
pub trait Printer {
    /// Writes the page at `url` to `out` as a PDF. Ok doesn't promise a
    /// good one: the caller looks at the file (`keep::make`).
    fn print_pdf(&self, url: &str, out: &Path) -> Result<(), String>;
}

/// The longest one print may take.
const LIMIT: Duration = Duration::from_secs(60);

/// The first Chromium or Chrome on `PATH`, run headless.
pub struct ChromiumPrinter {
    /// The folders looked in, as `PATH` gives them.
    path: OsString,
    limit: Duration,
}

impl ChromiumPrinter {
    /// Looks on this process's `PATH`.
    pub fn new() -> ChromiumPrinter {
        ChromiumPrinter { path: std::env::var_os("PATH").unwrap_or_default(), limit: LIMIT }
    }

    /// Looks in `path` only (a test's folder of scripts).
    #[cfg(test)]
    pub(super) fn looking_in(path: &Path, limit: Duration) -> ChromiumPrinter {
        ChromiumPrinter { path: path.into(), limit }
    }
}

impl Default for ChromiumPrinter {
    fn default() -> ChromiumPrinter {
        ChromiumPrinter::new()
    }
}

impl Printer for ChromiumPrinter {
    fn print_pdf(&self, url: &str, out: &Path) -> Result<(), String> {
        only_web(url)?;
        let browser = installed_browser(&self.path).ok_or("No Chromium or Chrome is installed: install one to keep pages as PDFs")?;
        let name = browser.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let profile = Profile::new()?;
        let mut command = Command::new(&browser);
        // Its log is never quoted: the last line is often about something
        // else (a driver), and a site can put words in it.
        command.args(print_args(url, out, &profile.0)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let status = run_limited(command, self.limit).map_err(|e| format!("{name} couldn't print {url}: {e}"))?;
        // A page that doesn't load leaves no file, and still exits 0.
        if status.success() && out.is_file() {
            return Ok(());
        }
        let why = if status.success() { String::new() } else { format!(" ({status})") };
        Err(format!("{name} made no PDF of {url}{why}"))
    }
}

/// The first Chromium or Chrome in the folders of `path`, by the names
/// distributions install it under.
fn installed_browser(path: &OsStr) -> Option<PathBuf> {
    ["chromium", "chromium-browser", "google-chrome-stable", "google-chrome"]
        .iter()
        .find_map(|name| std::env::split_paths(path).filter(|dir| dir.is_absolute()).map(|dir| dir.join(name)).find(|p| p.is_file()))
}

/// The browser's arguments for one print; the address last.
pub(super) fn print_args(url: &str, out: &Path, profile: &Path) -> Vec<OsString> {
    let with = |flag: &str, path: &Path| {
        let mut arg = OsString::from(flag);
        arg.push(path);
        arg
    };
    let mut args: Vec<OsString> = ["--headless", "--disable-gpu", "--no-first-run", "--no-pdf-header-footer"].map(OsString::from).to_vec();
    args.extend([with("--print-to-pdf=", out), with("--user-data-dir=", profile), url.into()]);
    args
}

/// A browser profile in a fresh folder only this user can read, removed
/// when this drops.
struct Profile(PathBuf);

impl Profile {
    fn new() -> Result<Profile, String> {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::temp_dir();
        loop {
            let dir = base.join(format!("delve-print-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            match builder.create(&dir) {
                Ok(()) => return Ok(Profile(dir)),
                // Left by an earlier process with this id: the next number.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("can't make {}: {e}", dir.display())),
            }
        }
    }
}

impl Drop for Profile {
    /// Tried for up to a second: a helper of the browser that is still
    /// ending can write one more file as the folder goes.
    fn drop(&mut self) {
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Runs `command` to its end, or stops it and everything it started once
/// `limit` has passed.
pub(super) fn run_limited(mut command: Command, limit: Duration) -> Result<ExitStatus, String> {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command.spawn().map_err(|e| format!("it didn't start: {e}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                // Its helpers go too, so none outlives the profile.
                stop(&mut child);
                return Ok(status);
            }
            Ok(None) if started.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                stop(&mut child);
                return Err(format!("the browser took too long (over {} s), so it was stopped", limit.as_secs_f32()));
            }
            Err(e) => {
                stop(&mut child);
                return Err(format!("lost track of the browser: {e}"));
            }
        }
    }
}

/// Ends `child` and, on Unix, the whole group it leads, then reaps it.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", child.id())]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    let _ = child.kill();
    let _ = child.wait();
}
