//! What `delve import` made and left out (`ImportReport`), and the plain
//! lines the command prints it in.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// What an import made and what it left out.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ImportReport {
    pub src: PathBuf,
    pub dest: PathBuf,
    pub dry_run: bool,
    /// Pages written (init's starter page not counted).
    pub pages: usize,
    /// Notes imported, folder notes included.
    pub notes: usize,
    /// Folders that became pages.
    pub folders: usize,
    /// Notes named like their folder, which are that folder's page.
    pub folder_notes: usize,
    /// Jumps written from `[[...]]` links.
    pub links_made: usize,
    /// Names in `[[...]]` that match no note, each once, in order.
    pub links_missing: Vec<String>,
    /// `|shown text` and `#Heading` parts dropped from links.
    pub shown_dropped: usize,
    pub headings_dropped: usize,
    /// Frontmatter keys left out, by key.
    pub keys_dropped: BTreeMap<String, usize>,
    /// `![[...]]` embeds naming no file in SRC (a note, or nothing), left
    /// in the text as inline code.
    pub embeds: usize,
    /// Files a note embeds, copied into the library's `files/` (10.2a-2).
    pub files_copied: usize,
    /// Sized or part embeds (`![[a.png|300]]`, `![[a.pdf#page=3]]`) written
    /// plain (`![[a.png]]`), since Delve reads all inside the brackets as
    /// the name.
    pub embeds_plain: usize,
    /// Files that aren't Markdown and no note embeds: left out.
    pub not_markdown: usize,
    pub hidden_folders: usize,
    /// Notes skipped by reason (`not UTF-8`, `can't read`, `a symlink`, `Logseq's own folder`), with
    /// their paths in SRC.
    pub skipped: BTreeMap<String, Vec<String>>,
    pub git_initialized: bool,
}

impl ImportReport {
    /// The report in plain lines: where to, then what was made and what was
    /// left out. The command prints them; `--dry-run`'s are the same.
    pub fn lines(&self) -> Vec<String> {
        let (src, dest) = (self.src.display(), self.dest.display());
        let mut lines = vec![if self.dry_run { format!("Would import {src} into {dest} (dry run: nothing written)") } else { format!("Imported {src} into {dest}") }];
        let mut made = format!("  {} from {} and {}", count(self.pages, "page", "pages"), count(self.notes, "note", "notes"), count(self.folders, "folder", "folders"));
        if self.folder_notes > 0 {
            made.push_str(&format!(" ({} named like {} folder: one page each)", count(self.folder_notes, "note", "notes"), if self.folder_notes == 1 { "its" } else { "their" }));
        }
        lines.push(made);
        lines.push(format!("  {} made as jumps", count(self.links_made, "link", "links")));
        if self.files_copied > 0 {
            lines.push(format!("  {} copied into files/", count(self.files_copied, "file", "files")));
        }
        if self.embeds_plain > 0 {
            lines.push(format!("  {} written plain", count(self.embeds_plain, "sized or part embed", "sized or part embeds")));
        }
        if self.shown_dropped + self.headings_dropped > 0 {
            lines.push(format!("  dropped from links: {}, {}", count(self.shown_dropped, "shown text", "shown texts"), count(self.headings_dropped, "heading", "headings")));
        }
        if !self.links_missing.is_empty() {
            let n = self.links_missing.len();
            let mut names = self.links_missing.iter().take(20).cloned().collect::<Vec<_>>().join(", ");
            if n > 20 {
                names.push_str(&format!(" and {} more", n - 20));
            }
            lines.push(format!("  {} no note, left as written: {names}", if n == 1 { "1 link names".to_string() } else { format!("{n} links name") }));
        }
        if !self.keys_dropped.is_empty() {
            let keys: Vec<String> = self.keys_dropped.iter().map(|(k, n)| format!("{k} ({n})")).collect();
            lines.push(format!("  frontmatter left out: {}", keys.join(", ")));
        }
        if self.not_markdown > 0 {
            lines.push(if self.not_markdown == 1 { "  1 file no note uses was left out".into() } else { format!("  {} files no note uses were left out", self.not_markdown) });
        }
        let left: Vec<String> = [
            (self.embeds, format!("{} naming nothing (kept as inline code)", count(self.embeds, "embed", "embeds"))),
            (self.hidden_folders, count(self.hidden_folders, "hidden folder", "hidden folders")),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(_, words)| words)
        .collect();
        if !left.is_empty() {
            lines.push(format!("  not copied: {}", left.join(", ")));
        }
        for (why, paths) in &self.skipped {
            lines.push(format!("  skipped, {why}: {}", paths.join(", ")));
        }
        if self.git_initialized {
            lines.push("  git: a new repository".into());
        }
        lines
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
