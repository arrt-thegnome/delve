//! The file dialog's two askers (10.10a-2a): the Files pane's `Ctrl+N`
//! (files into `files/`) and the Command Palette's `Import references
//! (.bib, .ris)` (work pages under the centre page). Each ask says what
//! it's for (`PickFor`), which the dialog's title and filter follow and
//! which comes back with the answer, so the answer goes to its asker; the
//! import's page rides with it, chosen when the row was.

use std::path::PathBuf;
use std::time::Instant;

use super::{App, AppEvent};
use crate::scene::files_pane::Picked;

/// What the file dialog was opened for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PickFor {
    /// Files to copy into `files/` (the Files pane's `Ctrl+N`).
    Files,
    /// `.bib`/`.ris` files whose works go under page `under` (the
    /// palette's import; `under` was the centre when its row was chosen).
    References { under: String },
}

/// The dialog's answer, what it was asked for and the library it was
/// asked from (another can be opened while the dialog is up).
pub(super) type Answer = (PickFor, PathBuf, Picked);

impl App {
    /// The palette's `Import references (.bib, .ris)`: the centre page now,
    /// then the file dialog for `.bib`/`.ris` files to put under it (unless
    /// a drop wouldn't take that page either).
    pub(super) fn ask_references(&mut self) {
        if let Some(why) = self.scene.import_refusal() {
            return self.scene.say(why, true);
        }
        let under = self.scene.focus.clone();
        self.scene.say("Choose .bib or .ris files to import, in the system's file dialog".into(), false);
        self.ask_pick(PickFor::References { under });
    }

    /// Opens the file dialog (`platform::pick_files`, a fake in tests) at
    /// the home folder for `pick_for`; its answer comes back on `picked`
    /// with what it was for and wakes the loop. A fake that answers at
    /// once is taken in now.
    pub(super) fn ask_pick(&mut self, pick_for: PickFor) {
        let (tx, proxy) = (self.picked.0.clone(), self.proxy.clone());
        let start = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| self.scene.dir.clone());
        let (answer_for, library) = (pick_for.clone(), self.scene.dir.clone());
        (self.picker)(
            start,
            pick_for,
            Box::new(move |picked| {
                let _ = tx.send((answer_for, library, picked));
                if let Some(proxy) = proxy {
                    proxy.send(AppEvent::Picked);
                }
            }),
        );
        self.poll_picked();
    }

    /// The file dialog's answers, each to its asker; one that comes after
    /// another library was opened writes nothing (true: one came).
    pub(super) fn poll_picked(&mut self) -> bool {
        let mut came = false;
        while let Ok((pick_for, library, picked)) = self.picked.1.try_recv() {
            came = true;
            if library != self.scene.dir {
                let what = match pick_for {
                    PickFor::Files => "Added",
                    PickFor::References { .. } => "Imported",
                };
                self.scene.say(format!("{what} nothing: another library is open now"), true);
                continue;
            }
            match pick_for {
                PickFor::Files => self.scene.files_add_picked(picked, Instant::now()),
                PickFor::References { under } => self.references_picked(&under, picked),
            }
        }
        came
    }

    /// The import's answer: the picked files' works under `under`.
    fn references_picked(&mut self, under: &str, picked: Picked) {
        match picked {
            Picked::Files(paths) if !paths.is_empty() => self.scene.import_references(under, &paths),
            Picked::Files(_) | Picked::Cancelled => self.scene.say("Imported nothing: the dialog was closed".into(), false),
            Picked::NoDialog => self.scene.say("No file dialog opens here: drop the file on a page, or run delve ingest FILE".into(), true),
        }
    }
}
