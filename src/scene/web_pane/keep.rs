//! `C` in the web reader keeps a copy of the page (step 10.10b-2d-1): for a
//! source's link a file in `files/` and its line in `files-web.txt`
//! (`web::keep::record`), for a work's the file and the work's `file:` line
//! (`web::keep::attach`). `C` leaves a request for the App
//! (`take_web_keep`), which makes the copy on its own thread
//! (`app/web_keep.rs`) and hands it back to `web_keep_answered`; the record
//! is written here, one undo. One keep runs at a time in the window, and it
//! lands for the link it started with though the reader was closed or opened
//! on another since. What's kept is read off the record and the folder each
//! time it's asked, as a source line's end is (`source_links.rs`), so the
//! strip (`keep_strip.rs`) and the line always agree.

use std::path::PathBuf;

use delve::files;
use delve::graph::{self, Graph, What};
use delve::web::keep::{self, Made};
use delve::web::{Kind, WebPage};
use delve::write::Change;
use winit::keyboard::{Key, NamedKey};

use super::{again, host, OpenedFor, State};
use crate::scene::Scene;

/// Whose copy it is: a source's link, or the work `id`'s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeepFor {
    Source,
    Work(String),
}

/// The link a keep is of, as written, whose it is, and in which library:
/// another may be open when it lands, with the same link in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepKey {
    pub dir: PathBuf,
    pub link: String,
    pub what: KeepFor,
}

/// A keep the App runs (`web::keep::make`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebKeep {
    pub key: KeepKey,
    /// What the copy is named after: the page's own title for a source
    /// (empty: `make` takes its site), the work's title for a work.
    pub title: String,
    pub page: WebPage,
}

impl WebKeep {
    /// Writes the copy `name` down as the link's, or the work's.
    fn record(&self, graph: &Graph, name: &str) -> Result<Change, String> {
        match &self.key.what {
            KeepFor::Source => keep::record(&self.key.dir, &self.key.link, name),
            KeepFor::Work(id) => keep::attach(graph, id, name),
        }
    }
}

/// The window's keeps (`Reader::keeps`).
#[derive(Default)]
pub(in crate::scene) struct Keeps {
    /// A keep waiting for the App to start it.
    want: Option<WebKeep>,
    /// The one running, and what its page is.
    running: Option<(KeepKey, Kind)>,
    /// The last one that failed, and why; the next `C` clears it.
    failed: Option<(KeepKey, String)>,
}

/// The copy a link or a work already has.
pub(super) struct Copy {
    pub(super) name: String,
    /// The day the record gives (none for a work's `file:`).
    pub(super) day: String,
    /// Its size, when the file is in `files/` here.
    pub(super) bytes: Option<u64>,
}

impl Copy {
    /// What C and Enter say of a copy whose file isn't here.
    pub(super) fn not_here(&self) -> String {
        format!("Its copy {} isn't on this machine yet: sync brings it", self.name)
    }
}

/// The copy's cap on the WEB bank: C, or Enter once there's a copy here.
pub(in crate::scene) struct CopyCap {
    pub(super) key: &'static str,
    pub(super) word: &'static str,
    /// Why it's dimmed.
    pub(super) why: Option<String>,
}

/// Where the open link's copy stands, for the strip.
pub(super) enum Standing {
    Keeping(Kind),
    Kept(Copy),
    /// Why, and whether `C` tries again.
    Failed(String, bool),
    /// Not kept, and why `C` won't keep it now (LOCAL).
    Not(Option<String>),
}

/// Whether `web::keep::make` keeps such a page.
fn keepable(page: &WebPage) -> bool {
    match page.kind {
        Kind::Article | Kind::Thin | Kind::Pdf => true,
        Kind::Text => page.words > 0,
        Kind::Blocked | Kind::Dead | Kind::Other => false,
    }
}

impl Scene {
    /// What the open reader's link is, as a keep names it.
    pub(super) fn web_keep_key(&self) -> Option<KeepKey> {
        let open = self.docs.web.open.as_ref()?;
        let what = match open.opened {
            OpenedFor::Work => KeepFor::Work(open.page.clone()),
            OpenedFor::Source(_) => KeepFor::Source,
        };
        Some(KeepKey { dir: self.dir.clone(), link: open.link.clone(), what })
    }

    /// Whether `key`, held down, acts once while the reader has the keys:
    /// `C`, `R` and Enter each start a fetch, a browser or the copy's app, so
    /// a repeat is never another press, whatever the page did since
    /// (`App::repeat_dropped`). Plain only: Ctrl+C copies, and a box over
    /// the reader still types.
    pub fn web_key_acts_once(&self, key: &Key) -> bool {
        let letter = |c: &str| c.eq_ignore_ascii_case("c") || c.eq_ignore_ascii_case("r");
        let once = match key {
            Key::Character(c) => letter(c),
            Key::Named(named) => *named == NamedKey::Enter,
            _ => false,
        };
        once && matches!(self.mode_hints(), Some(("WEB", _)))
    }

    /// The copy `key` has: the one the record names for exactly that link,
    /// or the work's `file:`, the file here or not.
    fn web_copy(&self, key: &KeepKey) -> Option<Copy> {
        let (name, day) = match &key.what {
            KeepFor::Source => files::copy_of(&self.dir, &key.link).map(|c| (c.name, c.day))?,
            KeepFor::Work(id) => (self.graph.get(id).map(|t| t.file.trim().to_string()).filter(|f| !f.is_empty())?, String::new()),
        };
        // (A name no chip opens isn't here: Enter opens the copy as one.)
        let here = files::valid_name(&name).then(|| std::fs::metadata(files::files_dir(&self.dir).join(&name)).ok()).flatten();
        let bytes = here.filter(|m| m.is_file()).map(|m| m.len());
        Some(Copy { name, day, bytes })
    }

    /// Whether `key` is a work's whose page is gone, or no work any more.
    fn web_work_gone(&self, key: &KeepKey) -> bool {
        matches!(&key.what, KeepFor::Work(id) if self.graph.get(id).is_none_or(|t| t.what != What::Work))
    }

    /// Why `C` keeps nothing now, in words (None: it keeps a copy). The
    /// bar's chip dims by it too.
    fn web_keep_refusal(&self) -> Option<String> {
        let open = self.docs.web.open.as_ref()?;
        if let Some((key, _)) = &self.docs.web.keeps.running {
            return Some(format!("Still keeping a copy of {}", host(&key.link)));
        }
        let key = self.web_keep_key()?;
        if let Some(copy) = self.web_copy(&key) {
            return Some(match (&key.what, copy.bytes) {
                (KeepFor::Work(id), _) => format!("\"{}\" already has the file {}", self.graph.get(id).map_or(id, |t| &t.title), copy.name),
                (KeepFor::Source, Some(_)) => format!("Already kept as {}", copy.name),
                (KeepFor::Source, None) => copy.not_here(),
            });
        }
        if self.web_work_gone(&key) {
            return Some(format!("\"{}\" isn't a work in the library any more, so it keeps no copy", open.title));
        }
        if self.lookup_local() {
            return Some(again::LOCAL.into());
        }
        match &open.state {
            State::Reading => Some(format!("Still reading {}…", host(&open.link))),
            State::Local | State::Failed(_) => Some("The page wasn't read, so there is nothing to keep".into()),
            State::Read(page) => (!keepable(page)).then(|| "There is nothing to keep here".into()),
        }
    }

    /// The copy's cap on the bar: Enter, saying what it opens, with the copy
    /// here (`web_enter`); else `C`, dimmed where it keeps nothing.
    pub(in crate::scene) fn web_copy_cap(&self) -> CopyCap {
        if matches!(self.web_keep_standing(), Some(Standing::Kept(copy)) if copy.bytes.is_some()) {
            return CopyCap { key: "Enter", word: if self.web_chosen().is_some() { "open link" } else { "read copy" }, why: None };
        }
        CopyCap { key: "C", word: if self.docs.web.keeps.running.is_some() { "keeping…" } else { "keep a copy" }, why: self.web_keep_refusal() }
    }

    /// `C` in the reader: asks the App for a copy, or says why not.
    pub(super) fn web_keep(&mut self) {
        if let Some(why) = self.web_keep_refusal() {
            return self.say(why, true);
        }
        let Some(key) = self.web_keep_key() else { return };
        let Some(State::Read(page)) = self.docs.web.open.as_ref().map(|o| &o.state) else { return };
        let title = match &key.what {
            KeepFor::Source => page.title.clone(),
            KeepFor::Work(id) => self.graph.get(id).map_or(String::new(), |t| t.title.clone()),
        };
        let keep = WebKeep { key: key.clone(), title, page: page.clone() };
        let said = format!("Keeping a copy of {}…", host(&key.link));
        self.docs.web.keeps = Keeps { running: Some((key, keep.page.kind)), want: Some(keep), failed: None };
        self.say(said, false);
    }

    /// A keep the App should start. `App::take_web_keep` takes it wherever
    /// `take_web_read` runs.
    pub fn take_web_keep(&mut self) -> Option<WebKeep> {
        self.docs.web.keeps.want.take()
    }

    /// Another library opens in the window while a keep runs: it's still
    /// the window's one keep.
    pub fn carry_web_keep(&mut self, old: &mut Scene) {
        self.docs.web.keeps.running = old.docs.web.keeps.running.take();
    }

    /// The copy was made, or why not: written down for the link it was asked
    /// for, whatever the reader shows now, as one undo.
    pub fn web_keep_answered(&mut self, keep: WebKeep, answer: Result<Made, String>) {
        self.docs.web.keeps.running = None;
        let made = match answer {
            Ok(made) => made,
            Err(why) => {
                self.say(format!("Couldn't keep a copy of {}: {why}", host(&keep.key.link)), true);
                self.docs.web.keeps.failed = Some((keep.key, why));
                return;
            }
        };
        if keep.key.dir != self.dir {
            // (Its library was left: written there, with no undo here.)
            return match keep.record(&graph::load(&keep.key.dir), &made.name) {
                Ok(change) => self.say(format!("{}, in the library it was asked for in", change.what), false),
                Err(why) => self.say(why, true),
            };
        }
        // A work's page is read again whatever the stamp says: a sync that
        // keeps times may have given it a file, or made it no work.
        match &keep.key.what {
            KeepFor::Work(_) => self.reload(),
            KeepFor::Source => {
                self.reload_if_changed();
            }
        }
        // Writing on that work's page goes on: its `file:` line is Delve's
        // own, not a change on disk to ask about at the save.
        let path = match &keep.key.what {
            KeepFor::Work(id) => self.graph.get(id).and_then(|t| t.path.clone()),
            KeepFor::Source => None,
        };
        let text = || path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
        let writing = self.edit.as_ref().is_some_and(|e| matches!(&keep.key.what, KeepFor::Work(id) if *id == e.id) && text().as_ref() == Some(&e.since));
        let result = keep.record(&self.graph, &made.name);
        let why = result.as_ref().err().cloned();
        self.done(result);
        if let (true, Some(edit), Some(now)) = (writing, self.edit.as_mut(), text()) {
            edit.since = now;
        }
        self.docs.web.keeps.failed = why.map(|why| (keep.key, why));
    }

    /// The page read is an archive.org item's full text (`web::archive`).
    pub(super) fn web_full_text(&self) -> bool {
        self.docs.web.open.as_ref().is_some_and(|o| matches!(&o.state, State::Read(page) if page.full_text))
    }

    /// Where the open link's copy stands; None where there's nothing to keep
    /// and nothing kept (the note box says why). The strip, the notes, the
    /// bar and Enter all ask here.
    pub(super) fn web_keep_standing(&self) -> Option<Standing> {
        let key = self.web_keep_key()?;
        let keeps = &self.docs.web.keeps;
        if let Some((_, kind)) = keeps.running.as_ref().filter(|(k, _)| *k == key) {
            return Some(Standing::Keeping(*kind));
        }
        if let Some(copy) = self.web_copy(&key) {
            return Some(Standing::Kept(copy));
        }
        if let Some((_, why)) = keeps.failed.as_ref().filter(|(k, _)| *k == key) {
            return Some(Standing::Failed(why.clone(), self.web_keep_refusal().is_none()));
        }
        match &self.docs.web.open.as_ref()?.state {
            State::Read(page) if keepable(page) && !self.web_work_gone(&key) => Some(Standing::Not(self.lookup_local().then(|| again::LOCAL.into()))),
            _ => None,
        }
    }
}
