//! The Files pane's actions (10.2b-3): Space marks a row, Del sends the
//! marked files (or the chosen one) to the system trash, F2 renames in a
//! box on the chosen row, Ctrl+N adds files through the system's file
//! dialog, and Ctrl+Z brings the last trashed files back (`Scene::undo`
//! asks `files_untrash` first).
//!
//! The trash goes through `files::change` (`trash_unused`, `to_trash`,
//! `from_trash`); tests swap in a fake (`fake_trash`), and a test that
//! didn't is refused, never sent to the real trash. The dialog is the
//! App's (`platform::pick_files`): the pane only asks for it
//! (`take_files_pick`) and takes its answer (`files_add_picked`).

use std::path::{Path, PathBuf};
use std::time::Instant;

use winit::keyboard::{Key, NamedKey};

use super::super::side_pane::PanePress;
use super::super::text_input::{InputAction, TextInput};
use super::super::Scene;
use super::Renaming;

/// What the system's file dialog answered (Ctrl+N).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    Files(Vec<PathBuf>),
    Cancelled,
    /// No dialog could open here (no portal).
    #[cfg_attr(target_os = "macos", allow(dead_code))] // The native panel only reports a selection or cancellation.
    NoDialog,
}

#[cfg(test)]
thread_local! {
    /// A test's trash: (the folder files go to, whether it gives them back).
    static FAKE: std::cell::RefCell<Option<(PathBuf, bool)>> = const { std::cell::RefCell::new(None) };
}

/// Tests: the trash is `bin` (a TestDir folder) from now on in this test's
/// thread; `restores: false` is a trash that can't give a file back (the
/// macOS bin).
#[cfg(test)]
pub fn fake_trash(bin: &Path, restores: bool) {
    std::fs::create_dir_all(bin).unwrap();
    FAKE.with(|f| *f.borrow_mut() = Some((bin.to_path_buf(), restores)));
}

/// Sends one file to the trash (a test's fake one in tests).
fn send(path: &Path) -> Result<(), String> {
    #[cfg(test)]
    {
        let Some((bin, _)) = FAKE.with(|f| f.borrow().clone()) else { return Err("tests never use the real trash (fake_trash)".into()) };
        std::fs::rename(path, bin.join(path.file_name().unwrap_or_default())).map_err(|e| e.to_string())
    }
    #[cfg(not(test))]
    delve::files::to_trash(path)
}

/// Whether the trash here can give files back.
fn restores() -> bool {
    #[cfg(test)]
    return FAKE.with(|f| f.borrow().as_ref().is_some_and(|(_, r)| *r));
    #[cfg(not(test))]
    delve::files::TRASH_RESTORES
}

/// Brings the file that was at `path` back from the trash.
fn bring_back(path: &Path) -> Result<(), String> {
    #[cfg(test)]
    {
        let Some((bin, true)) = FAKE.with(|f| f.borrow().clone()) else { return Err("this trash can't give files back".into()) };
        // As `from_trash`: never over a file that's there again.
        if path.exists() {
            return Err("a file of that name is already in files/".into());
        }
        std::fs::rename(bin.join(path.file_name().unwrap_or_default()), path).map_err(|e| e.to_string())
    }
    #[cfg(not(test))]
    delve::files::from_trash(path)
}

/// "a.png", "a.png and c.txt", "a.png, c.txt and d.txt".
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn pages_words(n: usize) -> String {
    if n == 1 { "1 page".into() } else { format!("{n} pages") }
}

impl Scene {
    /// Space: marks the chosen row, or unmarks it. Nothing is written.
    pub(super) fn files_toggle_mark(&mut self) {
        let Some(name) = self.files_chosen().map(|r| r.name.clone()) else { return };
        let Some(pane) = self.files_pane.as_mut() else { return };
        if !pane.marks.remove(&name) {
            pane.marks.insert(name);
        }
        let text = match pane.marks.len() {
            0 => "No file marked · Del acts on the chosen row".to_string(),
            1 => "1 file marked · Del sends every marked file to the trash · Space unmarks".to_string(),
            n => format!("{n} files marked · Del sends every marked file to the trash · Space unmarks"),
        };
        self.say(text, false);
    }

    /// The files Del acts on: the marked ones in the list's order, else
    /// the chosen one.
    fn files_del_names(&self) -> Vec<String> {
        let Some(pane) = self.files_pane.as_ref() else { return Vec::new() };
        if pane.marks.is_empty() {
            return self.files_chosen().map(|r| vec![r.name.clone()]).unwrap_or_default();
        }
        pane.rows.iter().filter(|r| pane.marks.contains(&r.name)).map(|r| r.name.clone()).collect()
    }

    /// Del: a file a page uses, or one with highlights no page names
    /// (`highlights::keeps_file`), is refused at once (nothing goes);
    /// otherwise the first press asks and a second before the deadline
    /// sends them to the trash and lists them on `files-gone.txt`, as one
    /// change Ctrl+Z brings back.
    pub(super) fn files_del(&mut self, now: Instant) {
        let names = self.files_del_names();
        if names.is_empty() {
            return self.say("No file to send to the trash: files/ is empty".into(), false);
        }
        let used: Vec<String> = self.files_pane.as_ref().map_or_else(Vec::new, |p| {
            let why = |r: &super::Row| if r.pages.is_empty() { delve::highlights::keeps_file(&self.dir, &r.name) } else { Some(format!("{} is used by {}: take it out of the page first", r.name, pages_words(r.pages.len()))) };
            p.rows.iter().filter(|r| names.contains(&r.name)).filter_map(why).collect()
        });
        if !used.is_empty() {
            if let Some(pane) = self.files_pane.as_mut() {
                pane.del_asked = None;
            }
            let rest = if names.len() > 1 { " · nothing was trashed" } else { "" };
            return self.say(format!("{}{rest}", used.join("; ")), true);
        }
        let shown = listed(&names);
        let (it, them) = if names.len() == 1 { ("it", shown.clone()) } else { ("them", format!("{} files to the trash: {shown}", names.len())) };
        let Some(pane) = self.files_pane.as_mut() else { return };
        if pane.del_asked.is_none_or(|until| now > until) {
            pane.del_asked = Some(now + super::super::SAID_FOR);
            let what = if names.len() == 1 { format!("{them} to the trash") } else { them };
            // Ctrl+Z is promised only where the trash can give files back.
            let back = if restores() { format!(" (Ctrl+Z brings {it} back)") } else { String::new() };
            return self.say(format!("Del again sends {what}{back} · any other key calls it off"), false);
        }
        pane.del_asked = None;
        let paths: Vec<PathBuf> = names.iter().map(|n| delve::files::files_dir(&self.dir).join(n)).collect();
        match delve::files::trash_unused(&self.graph, &self.dir, &names, &send) {
            Ok(change) => {
                let what = format!("To the trash: {shown}");
                let mut change = change.unwrap_or_else(|| crate::write::Change::made_up(&what)).with_trashed(paths);
                change.what = what.clone();
                if let Some(pane) = self.files_pane.as_mut() {
                    pane.marks.clear();
                }
                if self.done(Ok(change)) {
                    // `done` says "Ctrl+Z undoes"; where the trash can't give
                    // files back, that would promise what Ctrl+Z can't do.
                    let said = if restores() { format!("{what} · Ctrl+Z brings {it} back") } else { what };
                    self.say(said, false);
                }
            }
            Err(error) => {
                // Some may have gone; the rows say what's left.
                self.say(error.replace('\n', " · "), true);
                self.reload();
            }
        }
    }

    /// Ctrl+Z on a change that sent files to the trash (`Scene::undo`):
    /// brings each back, takes it off `files-gone.txt` and puts a kept
    /// copy's line back in `files-web.txt`. Where the trash can't give files back (macOS), it says so and changes nothing.
    pub(in crate::scene) fn files_untrash(&mut self) {
        let Some(paths) = self.undo.last().map(|c| c.trashed().to_vec()) else { return };
        let names: Vec<String> = paths.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
        // Nothing can come back (a trash that doesn't restore; every name in
        // files/ again or gone from the trash, which a retry won't change):
        // said once, and taken off the stack so the next Ctrl+Z reaches the
        // change before it.
        const NEXT: &str = " · Ctrl+Z goes on to the change before";
        if !restores() {
            let (are, them) = if names.len() == 1 { ("is", "it") } else { ("are", "them") };
            self.undo.pop();
            return self.say(format!("{} {are} in the bin: Delve can't bring {them} back from there · nothing was changed{NEXT}", listed(&names)), true);
        }
        let (mut back, mut failed) = (Vec::new(), Vec::new());
        for (path, name) in paths.iter().zip(&names) {
            match bring_back(path) {
                Ok(()) => back.push(name.clone()),
                Err(why) => failed.push(format!("{name}: {why}")),
            }
        }
        if back.is_empty() {
            self.undo.pop();
            return self.say(format!("Couldn't bring {} back ({}) · nothing was changed{NEXT}", listed(&names), failed.join("; ")), true);
        }
        // Taken off the stack: `unlist` and `relist` undo its list changes, so
        // a later change to a list never blocks bringing the files back.
        let Some(trashed) = self.undo.pop() else { return };
        let refs: Vec<&str> = back.iter().map(String::as_str).collect();
        let mut text = format!("Brought {} back from the trash", listed(&back));
        match delve::files::unlist(&self.dir, &refs) {
            Ok(Some(change)) => self.written.push((change.paths(), change.what.clone())),
            Ok(None) => {}
            Err(why) => text.push_str(&format!(" · {} still lists them: {why}", delve::files::GONE)),
        }
        match delve::files::relist(&self.dir, &trashed, &refs) {
            Ok(Some(change)) => self.written.push((change.paths(), change.what.clone())),
            Ok(None) => {}
            Err(why) => text.push_str(&format!(" · {} doesn't list them again: {why}", delve::files::KEPT)),
        }
        if !failed.is_empty() {
            text.push_str(&format!(" · still in the trash: {}", failed.join("; ")));
        }
        self.last_change = Some(text.clone());
        self.say(text, !failed.is_empty());
        self.reload();
        if let Some(at) = self.files_pane.as_ref().and_then(|p| p.rows.iter().position(|r| r.name == back[0])) {
            self.files_choose(at, crate::clock::now());
        }
    }

    // ---- F2 ----

    /// F2: a box on the chosen row holding its name, all of it selected,
    /// so a dictated name takes its place.
    pub(super) fn files_start_rename(&mut self) {
        let Some(name) = self.files_chosen().map(|r| r.name.clone()) else {
            return self.say("No file to rename: files/ is empty".into(), false);
        };
        let Some(pane) = self.files_pane.as_mut() else { return };
        let mut input = TextInput::with_text(name.clone());
        input.select_all();
        pane.renaming = Some(Renaming { old: name.clone(), input, hit: None });
        pane.attaching = None;
        pane.follow = true;
        self.say(format!("Renaming {name} · Enter renames it and every line naming it · Esc keeps it"), false);
    }

    /// Whether F2's box is open.
    pub fn files_renaming(&self) -> bool {
        self.files_pane.as_ref().is_some_and(|p| p.renaming.is_some())
    }

    /// Dictation into F2's box or A's (true: one of them took it).
    pub(in crate::scene) fn files_ime(&mut self, text: &str) -> bool {
        self.files_box_ime(text)
    }

    /// A key while F2's box is open; it takes every key (true). Enter
    /// renames (a refusal keeps the box, to mend the name), Esc keeps the
    /// name; the rest edit the text.
    pub(super) fn files_rename_key(&mut self, press: &PanePress) -> bool {
        let Some(r) = self.files_pane.as_mut().and_then(|p| p.renaming.as_mut()) else { return false };
        match press.key {
            Key::Named(NamedKey::Enter) => {
                let (old, new) = (r.old.clone(), r.input.as_str().trim().to_string());
                self.files_rename(&old, &new);
            }
            Key::Named(NamedKey::Escape) => {
                let old = r.old.clone();
                self.files_rename(&old, &old);
            }
            _ if press.alt => {}
            key => {
                let text = press.text.or(crate::scene::caps::is_space(key).then_some(" "));
                match r.input.key(key, text, press.ctrl, press.shift, press.paste) {
                    InputAction::Copy(s) | InputAction::Cut(s) => self.copied = Some(s),
                    InputAction::Ignored | InputAction::Changed | InputAction::Moved => {}
                }
            }
        }
        true
    }

    /// Enter in F2's box: renames `old` to `new` in `files/` and every page
    /// line naming it (`files::change::rename`), kept for Ctrl+Z.
    fn files_rename(&mut self, old: &str, new: &str) {
        if old == new {
            if let Some(pane) = self.files_pane.as_mut() {
                pane.renaming = None;
                pane.follow = true;
            }
            return self.say(format!("Kept the name {old}"), false);
        }
        match delve::files::rename(&self.graph, &self.dir, old, new) {
            Ok((mut change, titles)) => {
                let follow = match titles.len() {
                    0 if change.paths().contains(&delve::files::kept_path(&self.dir)) => format!("its line in {} follows", delve::files::KEPT),
                    0 => "no page names it".to_string(),
                    1 => "1 page's line follows".to_string(),
                    n => format!("{n} pages' lines follow"),
                };
                change.what = format!("Renamed {old} to {new} · {follow}");
                let what = change.what.clone();
                if let Some(pane) = self.files_pane.as_mut() {
                    pane.renaming = None;
                    pane.follow = true;
                    if pane.marks.remove(old) {
                        pane.marks.insert(new.to_string());
                    }
                }
                if self.done(Ok(change)) {
                    self.say(what, false);
                }
                if let Some(at) = self.files_pane.as_ref().and_then(|p| p.rows.iter().position(|r| r.name == new)) {
                    self.files_choose(at, crate::clock::now());
                }
            }
            Err(error) => self.say(error, true),
        }
    }

    // ---- Ctrl+N ----

    /// Ctrl+N: asks the App for the system's file dialog.
    pub(super) fn files_ask_pick(&mut self) {
        if let Some(pane) = self.files_pane.as_mut() {
            pane.want_pick = true;
        }
        self.say("Choose the files to add, in the system's file dialog".into(), false);
    }

    /// The App: whether Ctrl+N asked for the file dialog (once).
    pub fn take_files_pick(&mut self) -> bool {
        self.files_pane.as_mut().is_some_and(|p| std::mem::take(&mut p.want_pick))
    }

    /// The file dialog's answer: each picked file copied into `files/`
    /// (`files::change::add`: a name taken by other bytes gets `-2`) and
    /// taken off `files-gone.txt`; the first new row is chosen.
    pub fn files_add_picked(&mut self, picked: Picked, now: Instant) {
        let paths = match picked {
            Picked::Files(paths) if !paths.is_empty() => paths,
            Picked::Files(_) | Picked::Cancelled => return self.say("Added nothing: the dialog was closed".into(), false),
            Picked::NoDialog => return self.say("No file dialog opens here: paste a file while writing, or use delve files add".into(), true),
        };
        let (mut names, mut said, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        for path in &paths {
            match delve::files::add(&self.dir, path) {
                Ok(delve::files::Added::Copied(name)) => {
                    said.push(name.clone());
                    names.push(name);
                }
                Ok(delve::files::Added::AlreadyThere(name)) => {
                    failed.push(format!("{name} is already there (the same bytes)"));
                    names.push(name);
                }
                Err(why) => failed.push(why),
            }
        }
        let gone = delve::files::gone_names(&self.dir);
        let back: Vec<&str> = names.iter().map(String::as_str).filter(|n| gone.iter().any(|g| g == n)).collect();
        match delve::files::unlist(&self.dir, &back) {
            Ok(Some(change)) => self.written.push((change.paths(), change.what.clone())),
            Ok(None) => {}
            Err(why) => failed.push(why),
        }
        self.files_reload();
        if let Some(at) = names.first().and_then(|n| self.files_pane.as_ref().and_then(|p| p.rows.iter().position(|r| &r.name == n))) {
            self.files_choose(at, now);
        }
        let mut text = if said.is_empty() { String::new() } else { format!("Added {} to files/", listed(&said)) };
        for f in &failed {
            if !text.is_empty() {
                text.push_str(" · ");
            }
            text.push_str(f);
        }
        let error = said.is_empty() && names.is_empty();
        self.say(text, error);
    }

    // ---- what the bar and the asks see ----

    /// The pane's tag and keys in words for the bar (`side_pane_hints`).
    pub(in crate::scene) fn files_hints(&self) -> (&'static str, String) {
        if self.files_renaming() {
            return ("RENAME", "Enter renames, links follow · Esc keeps it · dictation types here too".into());
        }
        if self.files_attaching() {
            return ("ATTACH", "Enter attaches · Esc leaves it · ↑↓ choose a page · dictation types here too".into());
        }
        ("FILES", "↑↓ choose · Tab next page · Enter open · A attach · O open folder · F2 rename · Space mark · Del to trash · Esc closes · Ctrl+N add file · Ctrl+Z undo".into())
    }

    /// Del's ask, while it waits (`Scene::asks`).
    pub(in crate::scene) fn files_del_asked(&self) -> Option<Instant> {
        self.files_pane.as_ref().and_then(|p| p.del_asked)
    }

    /// A click or the wheel calls Del's ask off (`side_pane_unask`), as
    /// HEALTH's on its strays. True: one was waiting.
    pub(in crate::scene) fn files_unask(&mut self) -> bool {
        self.files_pane.as_mut().and_then(|p| p.del_asked.take()).is_some()
    }
}
