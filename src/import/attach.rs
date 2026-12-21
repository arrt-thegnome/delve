//! A vault's attachments (10.2a-2): every file that isn't a note, outside
//! hidden folders. One a note embeds (`![[pic.png]]`) is copied into the
//! new library's one flat `files/` folder; the first to take a name keeps
//! it, and a later file with the same name gets `-2`, `-3` before its
//! extension (`files::numbered`), its embeds rewritten to match. Names are
//! given in the order notes embed them, so they don't depend on files no
//! note uses, which are left out.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::files;

#[derive(Default)]
pub(super) struct Attachments {
    /// Each file's path in SRC (`/` between folders), and on disk.
    found: Vec<(String, PathBuf)>,
    /// Its name in `files/`, once a note embeds it (None: not yet, or its
    /// name can't be made one).
    names: Vec<Option<String>>,
    /// Names given, lowercased: two names one letter's case apart would be
    /// one file on a Mac.
    taken: BTreeSet<String>,
}

impl Attachments {
    pub(super) fn add(&mut self, rel: String, path: PathBuf) {
        self.found.push((rel, path));
        self.names.push(None);
    }

    /// The file an embed names, as Obsidian finds it: by its path in the
    /// vault (`Attachments/pic.png`) or its file name (`pic.png`); of
    /// several, the one in the embedding note's own folder, else the
    /// shallowest. Case doesn't count.
    pub(super) fn find(&self, name: &str, note_rel: &str) -> Option<usize> {
        let name = name.trim().trim_start_matches("./").trim_start_matches('/').to_lowercase();
        if name.is_empty() {
            return None;
        }
        let tail = format!("/{name}");
        let folder = |rel: &str| rel.rsplit_once('/').map(|(f, _)| f.to_string()).unwrap_or_default();
        let here = folder(note_rel);
        self.found
            .iter()
            .enumerate()
            .filter(|(_, (rel, _))| {
                let rel = rel.to_lowercase();
                rel == name || rel.ends_with(&tail)
            })
            .min_by_key(|(_, (rel, _))| (folder(rel) != here, rel.matches('/').count(), rel.clone()))
            .map(|(i, _)| i)
    }

    /// The file's name in `files/`, given the first time a note embeds it.
    /// None when its own name can't be made one (`files::clean_name`).
    pub(super) fn name_for(&mut self, i: usize) -> Option<String> {
        if let Some(name) = &self.names[i] {
            return Some(name.clone());
        }
        let own = self.found[i].0.rsplit('/').next().unwrap_or_default();
        let base = files::clean_name(own)?;
        let name = (1..).map(|n| files::numbered(&base, n)).find(|n| !self.taken.contains(&n.to_lowercase()))?;
        self.taken.insert(name.to_lowercase());
        self.names[i] = Some(name.clone());
        Some(name)
    }

    /// Files to copy: (on disk, name in `files/`).
    pub(super) fn copies(&self) -> impl Iterator<Item = (&Path, &str)> {
        self.found.iter().zip(&self.names).filter_map(|((_, path), name)| Some((path.as_path(), name.as_deref()?)))
    }

    /// How many a note embeds, and how many none does.
    pub(super) fn counts(&self) -> (usize, usize) {
        let copied = self.names.iter().filter(|n| n.is_some()).count();
        (copied, self.found.len() - copied)
    }
}
