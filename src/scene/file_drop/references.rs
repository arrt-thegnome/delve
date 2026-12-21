//! `.bib` and `.ris` files dropped on a page, or picked from the Command
//! Palette's `Import references (.bib, .ris)` (10.10a-2a): each entry
//! becomes a `kind: work` page under that page, as `delve ingest` writes
//! it (`delve::ingest::gather`, then `write_records`), and the whole drop
//! is one `Ctrl+Z`. While writing (`Ctrl+E`) a reference file stays an
//! attachment; mixed with other files it's refused.

use std::path::{Path, PathBuf};

use delve::ingest::{self, IngestOptions, IngestReport, Target};

use super::super::{Kind, Rect, Scene, Selection, Thought};
use super::DragTarget;

/// A `.bib` or `.ris` file, by its name (any case).
pub(in crate::scene) fn is_reference(path: &Path) -> bool {
    let name = path.to_string_lossy().to_ascii_lowercase();
    name.ends_with(".bib") || name.ends_with(".ris")
}

/// Whether a page takes drops and imports: a page of the library's own
/// with a file (not the README root, a run or a heading). The rule for
/// drop targets, so the palette's import refuses what a drop would.
pub(in crate::scene) fn takes_drop(thought: &Thought) -> bool {
    thought.kind == Kind::Thought && thought.path.is_some()
}

/// Said when a reference file is dropped where no page takes it.
pub(in crate::scene) const DROP_ON_A_PAGE: &str = "Drop .bib or .ris files on a page: its works go under that page";

/// Why a page that isn't the library's own takes no works (the palette's
/// refusal and a drop's say it alike).
const NOT_YOURS: &str = "works go under a page with its own file";

/// What a drop of reference files with others in it says.
const MIXED: &str = "Not dropped: drop .bib and .ris files on their own (they become pages; other files are attached)";

impl Scene {
    /// The reference half of `drop_files_at`: None when the drop isn't one
    /// (no reference file in it, or `Ctrl+E` writing takes it as files).
    pub(in crate::scene) fn drop_references(&mut self, target: &DragTarget, paths: &[PathBuf]) -> Option<bool> {
        let id = match target {
            DragTarget::Writing => return None,
            DragTarget::MapPage { id, .. } | DragTarget::ReadingLine { id, .. } => id.clone(),
        };
        if !paths.iter().any(|p| is_reference(p)) {
            return None;
        }
        if !paths.iter().all(|p| is_reference(p)) {
            self.say(MIXED.into(), true);
            return Some(true);
        }
        self.import_references(&id, paths);
        Some(true)
    }

    /// A drop with reference files in it where `resolve_drag_target` found
    /// nothing (merge review r1). The hub while its page is open in Ctrl+E
    /// takes it (a reference drop writes only new children, never the page
    /// being written; the palette's import does the same); a card or the
    /// reading text of a page that takes no works says why; empty map says
    /// where to drop. Err(false): not a reference drop, or a modal, cover
    /// or pane takes the drop.
    pub(in crate::scene) fn untargeted_references(&mut self, lx: f32, ly: f32, paths: &[PathBuf]) -> Result<DragTarget, bool> {
        if !paths.iter().any(|p| is_reference(p)) || self.drop_blocked(lx, ly) {
            return Err(false);
        }
        let reading = self.notes_glass_below_props();
        let under = if self.reading_visible() && reading.contains(lx, ly) {
            Some((self.focus.clone(), None))
        } else if self.page_mode_on() || super::in_page(Rect::new(lx, ly, 0.0, 0.0)) {
            None
        } else {
            let sel = self.hit_die(lx, ly, crate::clock::now());
            sel.and_then(|sel| Some((self.selected_id(sel)?, Some(sel))))
        };
        let Some((id, sel)) = under else {
            self.say(DROP_ON_A_PAGE.into(), true);
            return Err(true);
        };
        let page = self.graph.get(&id).cloned();
        match page {
            Some(page) if takes_drop(&page) && sel == Some(Selection::Center) && self.edit.is_some() => Ok(DragTarget::MapPage { id, rect: self.layout.hub }),
            Some(page) if !takes_drop(&page) => {
                self.say(format!("Not dropped: \"{}\" isn't a page of yours ({NOT_YOURS})", page.title), true);
                Err(true)
            }
            _ => {
                self.say(DROP_ON_A_PAGE.into(), true);
                Err(true)
            }
        }
    }

    /// Why the palette's import can't run on the centre page now, if it
    /// can't (`command_refusal` dims its row with this).
    pub fn import_refusal(&self) -> Option<String> {
        (!takes_drop(self.thought())).then(|| format!("Go to a page of yours first: {NOT_YOURS}"))
    }

    /// Makes a work page under page `under` for each entry of the `.bib`
    /// and `.ris` files at `paths`, as one change. Every file is read
    /// before anything is written, so a bad one writes nothing. A work
    /// already in the library, or earlier in these files, is skipped.
    pub fn import_references(&mut self, under: &str, paths: &[PathBuf]) {
        let page = self.graph.get(under).filter(|t| takes_drop(t) && t.path.as_ref().is_some_and(|p| p.is_file())).cloned();
        let Some(page) = page else {
            return self.say(format!("Imported nothing: the page {under} isn't in the library any more"), true);
        };
        let options = IngestOptions { under: Some(page.id.clone()), dry_run: false, local_only: self.local() };
        let (mut records, mut warnings) = (Vec::new(), Vec::new());
        for path in paths {
            let gathered = reference_target(path).and_then(|target| ingest::gather(&target, &options, &ingest::lookup::CurlFetcher));
            match gathered {
                Ok(mut g) => {
                    records.append(&mut g.records);
                    warnings.append(&mut g.warnings);
                }
                Err(e) => return self.say(e, true),
            }
        }
        let (mut report, change) = match ingest::write_records(&self.dir, &self.graph, Some(&page.id), records, false) {
            Ok(done) => done,
            Err(e) => return self.say(e, true),
        };
        // `report.unlisted` (PDFs off the trash list) goes unsaid: the
        // window's sync commits files-gone.txt with the pages.
        warnings.append(&mut report.warnings);
        let text = imported_words(&report, &page.title, &warnings);
        match change {
            Some(mut change) => {
                change.what = text;
                self.done(Ok(change));
            }
            // Nothing written: said, but not a change, so Just changed
            // keeps the last real one (review r1).
            None => self.say(text, report.created.is_empty() && report.skipped.is_empty()),
        }
    }
}

/// A picked or dropped file as ingest reads it: by its name, or (any
/// other name, from the dialog) by what's in it.
fn reference_target(path: &Path) -> Result<Target, String> {
    let name = path.to_string_lossy().to_ascii_lowercase();
    if name.ends_with(".ris") {
        Ok(Target::RisFile(path.to_path_buf()))
    } else if name.ends_with(".bib") {
        Ok(Target::BibFile(path.to_path_buf()))
    } else {
        ingest::classify_target(&path.to_string_lossy())
    }
}

/// Just changed's words: what was added under `card` (one work by its
/// title, more by count), how many were already there, then the first
/// warning and how many more.
fn imported_words(report: &IngestReport, card: &str, warnings: &[String]) -> String {
    let (made, there) = (report.created.len(), report.skipped.len());
    let mut text = match (made, there) {
        (0, 0) => format!("Added nothing under \"{card}\""),
        (0, 1) => format!("\"{}\" is already in the library, nothing added", report.skipped[0].title),
        (0, n) => format!("All {n} already in the library, nothing added"),
        (1, 0) => format!("Added \"{}\" under \"{card}\"", report.created[0].title),
        (n, _) => format!("Added {n} {} under \"{card}\"", if n == 1 { "work" } else { "works" }),
    };
    if made > 0 && there > 0 {
        text.push_str(&format!(" · {there} already there"));
    }
    if let Some(first) = warnings.first() {
        text.push_str(&format!(" · {first}"));
        if warnings.len() > 1 {
            text.push_str(&format!(" (+{} more)", warnings.len() - 1));
        }
    }
    text
}
