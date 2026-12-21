//! Keeping a copy of a read page in the library's `files/`: a web page as a
//! PDF a browser prints (`print.rs`), a PDF link as its own file, plain text
//! (an archive.org item's full text too) as a `.txt`. Two steps, since the
//! first can take a minute: `make` leaves the copy in `files/` and needs no
//! library loaded, so it can run on a thread; `attach` names it on the
//! work's page, or `record` lists it for a link pages cite
//! (`files::kept`). Nothing is kept unasked.

use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{Kind, Printer, WebPage};
use crate::files::{clean_name, copy_of, files_dir, numbered, same_bytes, today, unlist, valid_name, Copy, NAME_RULE};
use crate::graph::{Graph, What};
use crate::ingest::{lookup::too_big, Fetcher};
use crate::write::{self, Change};

/// The most a PDF link's file may be: 50 MiB.
pub const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;

/// A copy in `files/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// Its name in `files/`.
    pub name: String,
    /// Its size.
    pub bytes: u64,
    /// The same bytes were already there under this name: nothing new.
    pub already: bool,
}

/// Leaves a copy of `page` in `dir`'s `files/`, named after `title` (the
/// work's). Refused before any fetch, print or write when the work already
/// has a file (`has_file`, its `file:` line), while LOCAL is on (`local`, or
/// `DELVE_LOCAL`), and when the page is nothing to keep. A copy that fails
/// leaves nothing. It never takes a name in `spoken` (the library's:
/// `files::spoken_for`) whose file isn't here: a sync may still bring it.
#[allow(clippy::too_many_arguments)]
pub fn make(dir: &Path, title: &str, page: &WebPage, has_file: Option<&str>, spoken: &BTreeSet<String>, local: bool, fetcher: &dyn Fetcher, printer: &dyn Printer) -> Result<Made, String> {
    if let Some(file) = has_file.map(str::trim).filter(|f| !f.is_empty()) {
        return Err(has_a_file(title, file));
    }
    if local || crate::plugin::is_local_mode() {
        return Err("LOCAL is on: Delve fetches nothing from the web".into());
    }
    let extension = match page.kind {
        Kind::Article | Kind::Thin | Kind::Pdf => "pdf",
        Kind::Text if page.words > 0 => "txt",
        Kind::Text | Kind::Blocked | Kind::Dead | Kind::Other => return Err(format!("There is nothing to keep here: {}", page.says().unwrap_or("the page has no words".into()))),
    };
    let name = copy_name(title, &page.url, extension);
    // (Whole, for the browser, which may not share this folder.)
    let folder = std::path::absolute(files_dir(dir)).map_err(|e| format!("can't find {}: {e}", files_dir(dir).display()))?;
    fs::create_dir_all(&folder).map_err(|e| format!("can't make {}: {e}", folder.display()))?;
    let part = Part::new(&folder, &name)?;
    let url = &page.final_url;
    match page.kind {
        Kind::Text => fs::write(&part.0, &page.markdown).map_err(|e| format!("can't write {name}: {e}"))?,
        Kind::Pdf => {
            let fetched = fetcher.fetch_file(url, &part.0, MAX_FILE_BYTES).map_err(|e| super::printable(&if e.contains(url) { e } else { format!("couldn't fetch {url}: {e}") }))?;
            if part.size() > MAX_FILE_BYTES {
                return Err(too_big(url, MAX_FILE_BYTES));
            }
            if fetched.status >= 400 || !part.is_pdf() {
                return Err(format!("{url} didn't send a PDF this time (HTTP {}), so nothing was kept", fetched.status));
            }
        }
        _ => {
            printer.print_pdf(url, &part.0)?;
            if !part.is_pdf() {
                return Err(format!("The browser made no PDF of {url}, so nothing was kept"));
            }
        }
    }
    part.into_place(&folder, &name, spoken)
}

/// The copy's name: the title's slug, or the link's host when the title
/// has no letter or digit in it.
fn copy_name(title: &str, link: &str, extension: &str) -> String {
    let mut stem = write::slug_words(title);
    if stem.is_empty() {
        // Cut short enough to number, and only what a name can hold.
        stem = host(link).chars().filter(|c| c.is_alphanumeric() || matches!(c, '.' | '-')).take(60).collect();
    }
    clean_name(&format!("{stem}.{extension}")).filter(|n| n.contains('.')).unwrap_or(format!("web-page.{extension}"))
}

/// The host of a web link: no scheme, sign-in, port or path.
fn host(link: &str) -> &str {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let place = rest.split(['/', '?', '#']).next().unwrap_or("");
    let place = place.rsplit('@').next().unwrap_or("");
    match place.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => place,
    }
}

/// The copy while it's made: a hidden name in `files/`, so a half-made file
/// is never listed or synced under its real one. Removed when this drops.
struct Part(PathBuf);

impl Part {
    /// A hidden name for `name` that no other keep has (this process's id
    /// and a count), with nothing there: what a stopped run left can't pass
    /// for this copy. What a stopped run left under the plain
    /// `.<name>.delve-part` is cleared, as before. `files::add` still writes
    /// under that name, so a keep that starts while a file of the same name
    /// is being added would take that add's half-made copy: the add then
    /// fails and says so, and nothing wrong is kept.
    fn new(folder: &Path, name: &str) -> Result<Part, String> {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let _ = fs::remove_file(folder.join(format!(".{name}.delve-part")));
        clear_old_parts(folder);
        let path = folder.join(format!(".{name}.{}-{}.delve-part", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("can't clear {}: {e}", path.display())),
            _ => Ok(Part(path)),
        }
    }

    fn size(&self) -> u64 {
        fs::metadata(&self.0).map_or(0, |m| m.len())
    }

    fn is_pdf(&self) -> bool {
        let mut start = [0; 5];
        fs::File::open(&self.0).and_then(|mut f| f.read_exact(&mut start)).is_ok() && &start == b"%PDF-"
    }

    /// Given the name `name`, or `name-2`, `name-3` … when other bytes have
    /// it, or when it's `spoken` for and its file isn't here; the same bytes
    /// under a name on the way are the copy already.
    fn into_place(self, folder: &Path, name: &str, spoken: &BTreeSet<String>) -> Result<Made, String> {
        let bytes = self.size();
        for n in 1.. {
            let name = numbered(name, n);
            let to = folder.join(&name);
            if spoken.contains(&name) && !to.exists() {
                continue;
            }
            // A second name for the file, which fails when the name is
            // taken (a rename would write over what another keep just put
            // there); the hidden one goes as this drops. A disk with no
            // such links (exFAT) gets the rename.
            let placed = match fs::hard_link(&self.0, &to) {
                Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists && !to.exists() => fs::rename(&self.0, &to),
                linked => linked,
            };
            match placed {
                Ok(()) => return Ok(Made { name, bytes, already: false }),
                Err(e) if !to.exists() => return Err(format!("can't keep {name}: {e}")),
                Err(_) => {}
            }
            if same_bytes(&self.0, &to).map_err(|e| format!("can't read {}: {e}", to.display()))? {
                return Ok(Made { name, bytes, already: true });
            }
        }
        unreachable!("the names never run out")
    }
}

/// How old a part file is before a keep clears it: longer than any keep
/// runs, so one another Delve is writing now is never taken.
const PART_OLD: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Removes the part files in `folder` (`.….delve-part`) last written more
/// than `PART_OLD` ago: what a keep left when its process stopped before it
/// finished, which nothing else lists, syncs or clears. One that can't be
/// read or removed is left.
fn clear_old_parts(folder: &Path) {
    let now = crate::clock::wall_time();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with('.') || !name.ends_with(".delve-part") {
            continue;
        }
        let written = entry.metadata().and_then(|m| m.modified());
        if written.is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > PART_OLD)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Sets the work `id`'s `file:` to the copy `name`, and takes the name off
/// the trash list if it's there (or sync would trash the copy), as one
/// change. Undoing it leaves the copy in `files/`. Refused, changing
/// nothing, when the page isn't a work or already has a file.
pub fn attach(graph: &Graph, id: &str, name: &str) -> Result<Change, String> {
    let page = graph.get(id).ok_or_else(|| crate::graph::no_thought(id))?;
    if page.what != What::Work {
        return Err(format!("\"{}\" isn't a work (kind: work), so it keeps no copy", page.title));
    }
    if !page.file.is_empty() {
        return Err(has_a_file(&page.title, &page.file));
    }
    if !valid_name(name) {
        return Err(format!("'{name}' isn't a file name in files/ ({NAME_RULE})"));
    }
    // The page as it is on disk: a sync may have brought a `file:` the
    // loaded library hasn't seen, and a copy never takes its place.
    let on_disk = page.path.as_ref().and_then(|p| fs::read_to_string(p).ok()).and_then(|text| write::Doc::parse(&text).ok());
    if let Some(theirs) = on_disk.map(|doc| doc.value("file")).filter(|f| !f.trim().is_empty()) {
        return Err(has_a_file(&page.title, theirs.trim()));
    }
    let change = write::set_file(graph, id, name)?;
    let what = format!("Kept a copy of \"{}\" as {name}", page.title);
    // A work's page sits in the library's `pages/`.
    match page.path.as_deref().and_then(Path::parent).and_then(Path::parent) {
        Some(dir) => with_unlisted(dir, name, change, what),
        None => Ok(Change::joined(vec![change], what)),
    }
}

/// Lists the copy `name` as `link`'s in the kept-copies record, dated
/// today, and takes the name off the trash list if it's there, as one
/// change. Undoing it leaves the copy in `files/`. Refused, changing
/// nothing, when the link isn't a web one a line can hold, when `name`
/// can't be a file's, and when the link has a copy, its file here or not.
pub fn record(dir: &Path, link: &str, name: &str) -> Result<Change, String> {
    let link = link.trim();
    super::only_web(link)?;
    if !valid_name(name) {
        return Err(format!("'{name}' isn't a file name in files/ ({NAME_RULE})"));
    }
    if !crate::files::kept::fits_a_line(name) {
        return Err("a file name with a tab or a line break in it can't be recorded".into());
    }
    if let Some(copy) = copy_of(dir, link) {
        return Err(format!("{link} already has the copy {}", copy.name));
    }
    let copy = Copy { link: link.into(), name: name.into(), day: today() };
    let change = write::list_kept(dir, &[copy], &[])?.ok_or("a link with a tab or a line break in it can't be recorded")?;
    with_unlisted(dir, name, change, format!("Kept a copy of {} as {name}", host(link)))
}

/// `change` and `name` off the trash list (where sync would trash the
/// copy), as one change said as `what`. When the list can't be saved,
/// `change` is undone.
fn with_unlisted(dir: &Path, name: &str, change: Change, what: String) -> Result<Change, String> {
    match unlist(dir, &[name]) {
        Ok(off) => Ok(Change::joined(std::iter::once(change).chain(off).collect(), what)),
        Err(why) => {
            change.undo()?;
            Err(why)
        }
    }
}

/// Why a work that has a file gets no other.
fn has_a_file(title: &str, file: &str) -> String {
    format!("\"{title}\" already has the file {file}")
}
