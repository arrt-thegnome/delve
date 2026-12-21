//! A library's files: PDFs, images and video in one flat `files/` folder
//! beside `pages/`, ignored by git and synced apart. A page names one by a
//! `file:` line (a work's own copy) or by `![[name]]` in its text
//! (`wiki::embeds`). This reads the folder, says which pages use which
//! file, and gives scan its file checks. No window code: the commands, the
//! chips and the Files pane all read it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use crate::graph::{Graph, Warning};

/// The folder's name, beside `pages/`.
pub const FOLDER: &str = "files";

/// What a file name may be, in words, for scan and the writers.
pub const NAME_RULE: &str = "a name in files/ itself: no / or \\, not starting with ., at most 200 bytes";

/// A library's `files/` folder.
pub fn files_dir(dir: &Path) -> PathBuf {
    dir.join(FOLDER)
}

/// Whether `name` can be a file in `files/`: not empty, no folder in it
/// (`/` or `\`), not hidden (a leading `.`, which also rules out `..`), at
/// most 200 bytes. Anything else can never resolve, so scan calls it a
/// problem.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 200 && !name.starts_with('.') && !name.contains(['/', '\\']) && name.trim() == name
}

/// One file in `files/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    /// In bytes.
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// The files in `files/`, by name: plain files with a valid name only (a
/// folder, a hidden file such as a sync tool's marker, or a name that isn't
/// UTF-8 is left out). Empty when there's no folder.
pub fn list(dir: &Path) -> Vec<FileEntry> {
    let Ok(entries) = std::fs::read_dir(files_dir(dir)) else { return Vec::new() };
    let mut out: Vec<FileEntry> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok().filter(|n| valid_name(n))?;
            let meta = std::fs::metadata(entry.path()).ok().filter(|m| m.is_file())?;
            Some(FileEntry { name, size: meta.len(), modified: meta.modified().ok() })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// How a page names a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum How {
    /// Its `file:` line.
    File,
    /// `![[name]]` in its text.
    Embed,
}

impl How {
    /// The line as written, for scan's words.
    fn line(self, name: &str) -> String {
        match self {
            How::File => format!("file: {name}"),
            How::Embed => format!("![[{name}]]"),
        }
    }
}

/// Every file name the pages use or `files/` holds, with the pages that
/// name it, each (page id, how) once, in page order. A file in the folder
/// that no page names has an empty list; a name no file has is there with
/// its pages (bad names too, as written: `valid_name` tells them apart).
pub fn uses(graph: &Graph, dir: &Path) -> BTreeMap<String, Vec<(String, How)>> {
    let mut out: BTreeMap<String, Vec<(String, How)>> = list(dir).into_iter().map(|f| (f.name, Vec::new())).collect();
    for t in graph.thoughts.values() {
        let named = (!t.file.is_empty()).then(|| (t.file.clone(), How::File)).into_iter().chain(crate::wiki::embeds(&t.body).into_iter().map(|e| (e.name, How::Embed)));
        for (name, how) in named {
            let pages = out.entry(name).or_default();
            if !pages.iter().any(|(id, h)| *id == t.id && *h == how) {
                pages.push((t.id.clone(), how));
            }
        }
    }
    out
}

/// Every name the library speaks for, its file here or not: a page's
/// `file:` or `![[name]]`, or a kept copy's in the record. A new copy never
/// takes one whose file a sync is still to bring (`web::keep::make`). The
/// trash list speaks for none.
pub fn spoken_for(graph: &Graph, dir: &Path) -> BTreeSet<String> {
    let named = uses(graph, dir).into_iter().filter(|(_, pages)| !pages.is_empty()).map(|(name, _)| name);
    named.chain(copies(dir).into_iter().map(|c| c.name)).collect()
}

/// Scan's file checks, run when a library loads: a name that can never be
/// a file is a problem; a name no file has here is a warning
/// (`file-missing`: `files/` doesn't travel with git, so a fresh clone
/// isn't broken), and so is a file no page names (`file-unlinked`). The
/// kept-copies record (`kept`) gets the same two: a line that can't be
/// read is a problem, and one whose file isn't here a `file-missing`.
pub fn check(graph: &mut Graph, dir: &Path) {
    let mut problems = Vec::new();
    let mut warnings = Vec::new();
    let held: Vec<String> = list(dir).into_iter().map(|f| f.name).collect();
    let record = kept::read_kept(dir);
    for (name, pages) in uses(graph, dir) {
        if pages.is_empty() {
            // A file with highlights is in use, though no page names it, and
            // so is a kept copy of a web link.
            if crate::highlights::path(dir, &name).is_file() || record.copies.iter().any(|c| c.name == name) {
                continue;
            }
            warnings.push(Warning { kind: "file-unlinked", page: format!("{FOLDER}/{name}"), other: String::new(), text: "no page names it".into() });
            continue;
        }
        for (id, how) in pages {
            if !valid_name(&name) {
                let page = graph.thoughts.get(&id).map(crate::graph::page_name).unwrap_or_default();
                problems.push(format!("{page}: {} isn't a file name ({NAME_RULE})", how.line(&name)));
            } else if !held.contains(&name) {
                warnings.push(Warning { kind: "file-missing", page: id, other: name.clone(), text: format!("{} names no file in {FOLDER}/ on this machine", how.line(&name)) });
            }
        }
    }
    for (n, line) in &record.unreadable {
        problems.push(format!("{KEPT} line {n}: \"{}\" names no kept copy (a line is LINK, a tab, NAME, a tab, YYYY-MM-DD: an http or https link, and {NAME_RULE})", line.replace('\t', " ")));
    }
    for copy in record.copies.iter().filter(|c| !held.contains(&c.name)) {
        warnings.push(Warning { kind: "file-missing", page: KEPT.into(), other: copy.name.clone(), text: format!("the copy of {} isn't in {FOLDER}/ on this machine", copy.link) });
    }
    warnings.extend(crate::highlights::warnings(dir, &held));
    graph.problems.extend(problems);
    graph.warnings.extend(warnings);
}

/// True when `files/` is there and git, asked in the library's folder,
/// says it isn't ignored (`git check-ignore`). Not a git repository, no
/// git, or no `files/`: false, since nothing would commit it.
pub fn not_ignored(dir: &Path) -> bool {
    if !files_dir(dir).is_dir() {
        return false;
    }
    let status = Command::new("git").args(["check-ignore", "-q", &format!("{FOLDER}/")]).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    // 0: ignored; 1: not ignored; 128 and the rest: no repository, or an error.
    status.is_ok_and(|s| s.code() == Some(1))
}

/// True when a `.gitignore`'s text has a line ignoring `files/` (`files/`,
/// `/files/`, `files` or `/files`).
pub fn ignores_files(gitignore: &str) -> bool {
    gitignore.lines().any(|l| matches!(l.trim(), "files/" | "/files/" | "files" | "/files"))
}

/// Adds `files/` to the library's `.gitignore`, made if it isn't there,
/// unless a line already ignores it (`files/`, `/files/`, `files` or
/// `/files`). Lines already there stay as written.
pub fn ignore(dir: &Path) -> std::io::Result<()> {
    let path = dir.join(".gitignore");
    let mut text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if ignores_files(&text) {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&format!("{FOLDER}/\n"));
    std::fs::write(path, text)
}

mod change;
mod gone;
pub mod kept;
pub(crate) use change::{same_bytes, today};
pub use change::{add, clean_name, from_trash, how_words, numbered, relist, rename, to_trash, trash_unused, unlist, Added, Trasher, TRASH_RESTORES};
pub use gone::{gone_names, gone_path, parse_gone, reworked, GONE};
pub use kept::{copies, copy_of, kept_path, parse_kept, Copy, KEPT};

#[cfg(test)]
mod kept_tests;
#[cfg(test)]
mod tests;
