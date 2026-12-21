//! `files/` to and from the other machines (10.2a-2): git doesn't carry it
//! (the library ignores it), so after the window's git pull, and again
//! after its push, Delve mirrors it with rsync over ssh to a folder beside
//! the bare repo (`host:git/library.git` → `host:git/library.files/`).
//! Both ways, `-a --update` (the newer copy of a file wins), and never
//! `--delete`. A remote that isn't ssh (https, a folder on this machine)
//! has no files folder: sync says files don't sync with it.
//!
//! What's taken out reaches every machine through the trash list
//! (`files-gone.txt`, which git carries): `delve files trash` and `rename`
//! put the name that went on it. Both rsync directions leave listed names
//! out; after a pull, a listed name still in this machine's `files/` goes
//! to its system trash (`trash_gone_here`); and after a push, one still in
//! the remote's folder moves to that folder's `.trash/` in one ssh call.
//!
//! Its own module, beside `sync.rs`, because it is the one corner that runs
//! outside programs besides git: `mirror` and `trash_gone_here` are the
//! only calls into it.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::files;

/// Which way a mirror copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// From the remote's files folder into `files/`.
    Pull,
    /// From `files/` to the remote's files folder.
    Push,
}

/// What sync says when a remote has no files folder.
pub const NOT_THIS_REMOTE: &str = "files don't sync with this remote";
/// What sync says when there's no rsync here.
pub const NO_RSYNC: &str = "files don't sync: rsync isn't installed";

/// The files folder beside a remote's bare repo, written the remote's way:
/// `host:git/x.git` → `host:git/x.files/`, `ssh://host/srv/x.git` →
/// `ssh://host/srv/x.files/`. None for a remote that isn't over ssh
/// (`https://`, `git://`, `file://`, a path on this machine).
pub fn remote_target(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let beside = |path: &str| format!("{}.files/", path.strip_suffix(".git").unwrap_or(path));
    if let Some(rest) = url.strip_prefix("ssh://") {
        let (host, path) = rest.split_once('/')?;
        return (!host.is_empty() && !path.is_empty()).then(|| format!("ssh://{host}/{}", beside(path)));
    }
    if url.contains("://") || url.starts_with('/') || url.starts_with('.') || url.starts_with('~') {
        return None;
    }
    // scp's form, `[user@]host:path`: a colon before any slash, and a host
    // longer than one letter (`C:\…` is a Windows path).
    let (host, path) = url.split_once(':')?;
    if host.len() < 2 || host.contains('/') || path.is_empty() {
        return None;
    }
    Some(format!("{host}:{}", beside(path)))
}

/// A target split into how rsync reaches it: the host for ssh (with its
/// user), the port if any, and the folder's path on it.
fn reach(target: &str) -> (String, Option<String>, String) {
    if let Some(rest) = target.strip_prefix("ssh://") {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let (host, port) = match host.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => (h, Some(p.to_string())),
            _ => (host, None),
        };
        // `ssh://host/~/x` is the home folder's `x`.
        let path = if path.starts_with('~') { path.to_string() } else { format!("/{path}") };
        return (host.to_string(), port, path);
    }
    let (host, path) = target.split_once(':').unwrap_or((target, ""));
    (host.to_string(), None, path.to_string())
}

/// The path as one word for the remote's shell: quoted, except a leading
/// `~/`, which must stay bare to mean the home folder.
fn remote_word(path: &str) -> String {
    match path.strip_prefix("~/") {
        Some(rest) => format!("~/{}", quoted(rest)),
        None => quoted(path),
    }
}

/// ssh's options: never asks for a password, and gives up on a stalled
/// link in about 25 s.
const SSH_OPTIONS: [&str; 8] = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=5", "-o", "ServerAliveCountMax=3"];

/// The remote's trash, inside its files folder (rsync leaves it out).
pub const REMOTE_TRASH: &str = ".trash";

/// rsync's arguments for one mirror between `local` (the library's
/// `files/`) and `target` (from `remote_target`): `-a --update`, hidden
/// files left out (a half-copied file, a sync tool's marker, the remote's
/// `.trash/`), each name on the trash list (`gone`) left out both ways,
/// the remote folder made first if it isn't there, ssh that never asks
/// for a password. Never `--delete`.
pub fn rsync_args(target: &str, local: &Path, way: Way, gone: &[String]) -> Vec<String> {
    let (host, port, path) = reach(target);
    let folder = path.trim_end_matches('/');
    let mut ssh = format!("ssh {}", SSH_OPTIONS.join(" "));
    if let Some(port) = port {
        ssh.push_str(&format!(" -p {port}"));
    }
    let there = format!("{host}:{folder}/");
    let here = format!("{}/", local.display().to_string().trim_end_matches('/'));
    let (from, to) = match way {
        Way::Pull => (there, here),
        Way::Push => (here, there),
    };
    let mut args: Vec<String> = vec!["-a".into(), "--update".into(), "--exclude=.*".into(), format!("--exclude=/{REMOTE_TRASH}/")];
    args.extend(gone.iter().map(|name| format!("--exclude=/{}", exclude_word(name))));
    args.extend(["--timeout=30".into(), "-e".into(), ssh, format!("--rsync-path=mkdir -p {} && rsync", remote_word(folder)), from, to]);
    args
}

/// A file name as an rsync pattern that matches only itself: its
/// wildcards (`*`, `?`, `[`) escaped.
fn exclude_word(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// ssh's arguments to move each name on the trash list still in the
/// remote's files folder into its `.trash/` (an older copy there keeps
/// its place: the newcomer gets the time on its name, or, when it's the
/// same bytes, is dropped, so re-uploads never fill the trash). A name already gone
/// is fine, so it can run after every push. None for an empty list.
pub fn remote_trash_args(target: &str, gone: &[String]) -> Option<Vec<String>> {
    if gone.is_empty() {
        return None;
    }
    let (host, port, path) = reach(target);
    let folder = path.trim_end_matches('/');
    let names: Vec<String> = gone.iter().map(|n| quoted(n)).collect();
    let script = format!(
        "cd {} 2>/dev/null || exit 0; mkdir -p {REMOTE_TRASH} && for n in {}; do if [ -e \"$n\" ]; then t=\"{REMOTE_TRASH}/$n\"; if [ -e \"$t\" ]; then if cmp -s -- \"$n\" \"$t\"; then rm -f -- \"$n\"; continue; fi; t=\"$t.$(date +%Y%m%d%H%M%S)\"; fi; mv -f -- \"$n\" \"$t\"; fi; done",
        remote_word(folder),
        names.join(" ")
    );
    let mut args: Vec<String> = SSH_OPTIONS.iter().map(|s| s.to_string()).collect();
    if let Some(port) = port {
        args.extend(["-p".to_string(), port]);
    }
    args.extend([host, script]);
    Some(args)
}

/// One word for the remote's shell, in single quotes.
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The URL of the remote `repo`'s branch pulls from, if any.
fn remote_url(repo: &Path) -> Option<String> {
    let git = |args: &[&str]| {
        let out = Command::new("git").arg("-C").arg(repo).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|s| !s.is_empty())
    };
    let branch = git(&["symbolic-ref", "-q", "HEAD"])?;
    let remote = git(&["for-each-ref", "--format=%(upstream:remotename)", &branch])?;
    git(&["remote", "get-url", &remote])
}

/// True when the library keeps files: its `files/` is there, or its
/// `.gitignore` names it (`delve init` writes that), so a fresh clone with
/// no `files/` yet still brings them in.
pub fn in_use(repo: &Path) -> bool {
    files::files_dir(repo).is_dir() || std::fs::read_to_string(repo.join(".gitignore")).is_ok_and(|t| files::ignores_files(&t))
}

/// Mirrors the library's `files/` one way with the remote of `repo` (the
/// library's folder), when the library keeps files (`in_use`). Ok(None):
/// done, or nothing to do. Ok(Some(words)): files don't sync, and why
/// (`NOT_THIS_REMOTE`, `NO_RSYNC`). Err: rsync failed, in words.
pub fn mirror(repo: &Path, way: Way) -> Result<Option<String>, String> {
    if !in_use(repo) {
        return Ok(None);
    }
    let local = files::files_dir(repo);
    let Some(target) = remote_url(repo).as_deref().and_then(remote_target) else {
        return Ok(Some(NOT_THIS_REMOTE.to_string()));
    };
    std::fs::create_dir_all(&local).map_err(|e| format!("Couldn't make {} ({e})", local.display()))?;
    let (gone, _) = gone_unused(repo);
    let out = match Command::new("rsync").args(rsync_args(&target, &local, way, &gone)).stdin(Stdio::null()).output() {
        Ok(out) => out,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Some(NO_RSYNC.to_string())),
        Err(e) => return Err(format!("Couldn't sync files/ (rsync didn't run: {e})")),
    };
    if !out.status.success() {
        let way = if way == Way::Pull { "bring in" } else { "send" };
        return Err(format!("Couldn't {way} files/ ({}). Pages synced; files will sync later", first_line(&out.stderr, "rsync failed")));
    }
    // Sent: what the trash list names leaves the remote's folder too.
    if let (Way::Push, Some(args)) = (way, remote_trash_args(&target, &gone)) {
        let out = Command::new("ssh").args(args).stdin(Stdio::null()).output().map_err(|e| format!("Couldn't reach the remote's files/ (ssh didn't run: {e})"))?;
        if !out.status.success() {
            return Err(format!("Couldn't take trashed files out of the remote's files/ ({}). They're left out here; Delve tries again next sync", first_line(&out.stderr, "ssh failed")));
        }
    }
    Ok(None)
}

/// A program's first line of complaint, or `none`.
fn first_line(stderr: &[u8], none: &str) -> String {
    let error = String::from_utf8_lossy(stderr);
    error.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(none).to_string()
}

/// Sends each name on the trash list still in this machine's `files/` to
/// the trash with `trasher` (sync runs it after each pull, so a file
/// trashed or renamed on another machine leaves this one too). The names
/// sent, and the listed names kept because a page here still uses them. A
/// name that can't go is said in words; the others still go.
pub fn trash_gone_here(repo: &Path, trasher: files::Trasher) -> Result<(Vec<String>, Vec<String>), String> {
    let folder = files::files_dir(repo);
    let mut sent = Vec::new();
    let mut failed = Vec::new();
    let (gone, kept) = gone_unused(repo);
    for name in gone {
        let path = folder.join(&name);
        if !path.is_file() {
            continue;
        }
        match trasher(&path) {
            Ok(()) => sent.push(name),
            Err(e) => failed.push(e),
        }
    }
    if failed.is_empty() {
        Ok((sent, kept))
    } else {
        Err(format!("Couldn't trash files another machine took out ({})", failed.join("; ")))
    }
}

/// The trash list split in two: the names no page here uses, which sync
/// takes away (here, from rsync, and on the remote), and the names a page
/// here still uses, which stay and sync as usual (a page written on one
/// machine while another trashed the file: a file goes to the trash only
/// when no page uses it, Dec 8 2026).
pub fn gone_unused(repo: &Path) -> (Vec<String>, Vec<String>) {
    let gone = files::gone_names(repo);
    if gone.is_empty() {
        return (gone, Vec::new());
    }
    let used = files::uses(&crate::graph::load(repo), repo);
    gone.into_iter().partition(|name| !used.get(name).is_some_and(|pages| !pages.is_empty()))
}

#[cfg(test)]
mod tests;
