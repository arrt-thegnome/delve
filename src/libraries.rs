//! Recent libraries store (`$XDG_STATE_HOME/delve/libraries`) merged with
//! `[libraries]` from `config.toml` (step 10.9b-1).
//!
//! `config.toml` stays strictly read-only; Delve persists only its own state
//! file at `$XDG_STATE_HOME/delve/libraries`, one canonical absolute path per
//! line, newest first, written atomically via `config::write_atomic`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Maximum number of recent library paths kept in `$XDG_STATE_HOME/delve/libraries`.
pub const MAX_RECENT: usize = 12;

/// One library known to Delve (active, recent, or named in `[libraries]`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LibraryEntry {
    pub path: PathBuf,
    pub name: String,
    pub slug: Option<String>,
    pub pages: Option<usize>,
    pub exists: bool,
}

/// `$XDG_STATE_HOME/delve/libraries`, beside `library` and `settings`.
pub fn recent_file() -> PathBuf {
    crate::state::home().join("delve/libraries")
}

/// Canonicalizes `path` when it exists on disk so symlinks don't duplicate;
/// falls back to the raw path when missing.
fn normalize(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Reads recent library paths from `path`: one absolute UTF-8 path per line,
/// ignoring blank and relative lines, deduplicating in order (canonicalizing
/// existing paths so symlinks don't duplicate).
pub fn read_recent(path: &Path) -> Vec<PathBuf> {
    let Ok(text) = fs::read_to_string(path) else { return Vec::new() };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let raw = PathBuf::from(trimmed);
        if !raw.is_absolute() {
            continue;
        }
        let canon = normalize(&raw);
        if seen.insert(canon.clone()) {
            out.push(canon);
        }
    }
    out
}

/// Prepends `dir` (must be absolute UTF-8 without newlines) to `path`,
/// removing any duplicate of `dir`, truncating to [`MAX_RECENT`], and writing
/// atomically via `config::write_atomic`.
pub fn record_recent(path: &Path, dir: &Path) -> Result<(), String> {
    if !dir.is_absolute() {
        return Err(format!("{} can't be recorded (must be an absolute path)", dir.display()));
    }
    let dir = normalize(dir);
    let first = dir.to_str().ok_or_else(|| format!("{} isn't UTF-8, so it can't be recorded", dir.display()))?;
    if first.contains('\n') || first.contains('\r') {
        return Err(format!("{} can't be recorded (one absolute path a line)", dir.display()));
    }
    let mut list = Vec::with_capacity(MAX_RECENT);
    list.push(dir.clone());
    for existing in read_recent(path) {
        if existing == dir {
            continue;
        }
        if list.len() >= MAX_RECENT {
            break;
        }
        if existing.to_str().is_some_and(|s| !s.contains('\n') && !s.contains('\r')) {
            list.push(existing);
        }
    }
    let mut text = String::new();
    for entry in &list {
        if let Some(s) = entry.to_str() {
            text.push_str(s);
            text.push('\n');
        }
    }
    crate::config::write_atomic(path, &text)
}

/// Quick count of `.md` files directly inside `<dir>/pages/` (or `<dir>/thoughts/`
/// for legacy research folders).
fn count_pages(dir: &Path) -> usize {
    let folder = if dir.join("pages").is_dir() {
        dir.join("pages")
    } else if dir.join("thoughts").is_dir() {
        dir.join("thoughts")
    } else {
        return 0;
    };
    let Ok(entries) = fs::read_dir(folder) else { return 0 };
    entries
        .flatten()
        .filter(|e| {
            let p = e.path();
            p.is_file() && p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        })
        .count()
}

/// Display name for a library folder: its file name, falling back to the full path.
fn folder_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| path.display().to_string())
}

/// Merges `active` (first, if `Some`), `read_recent(recent_path)`, and
/// `cfg.libraries` (attaching `slug` whenever a path matches a `[libraries]`
/// entry and appending any `[libraries]` entry not yet in recent).
pub fn known_libraries(recent_path: &Path, cfg: &crate::config::Config, active: Option<&Path>) -> Vec<LibraryEntry> {
    let mut slug_by_path: HashMap<PathBuf, String> = HashMap::new();
    for (slug, path) in &cfg.libraries {
        slug_by_path.entry(normalize(path)).or_insert_with(|| slug.clone());
    }

    let mut seen = HashSet::new();
    let mut ordered = Vec::new();
    let mut push_unique = |p: PathBuf| {
        let canon = normalize(&p);
        if seen.insert(canon.clone()) {
            ordered.push(canon);
        }
    };

    if let Some(active_dir) = active.filter(|p| !p.as_os_str().is_empty()) {
        push_unique(active_dir.to_path_buf());
    }
    for recent in read_recent(recent_path) {
        push_unique(recent);
    }
    for path in cfg.libraries.values() {
        push_unique(path.clone());
    }

    ordered
        .into_iter()
        .map(|path| {
            let exists = path.is_dir();
            let pages = exists.then(|| count_pages(&path));
            let slug = slug_by_path.get(&path).cloned();
            let name = folder_name(&path);
            LibraryEntry { path, name, slug, pages, exists }
        })
        .collect()
}
