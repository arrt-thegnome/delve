//! The kept-copies record (10.10b-2b): `files-web.txt` at the library's
//! top, tracked by git, one `LINK<TAB>NAME<TAB>YYYY-MM-DD` line per web
//! link whose page has a copy in `files/`, sorted by link. Every page
//! citing the link shares the copy, and no page is edited. A link is
//! matched as written (`http://` isn't `https://`, a `/` at the end
//! counts), and has one copy. The record never makes a file one a page
//! uses (`super::uses`): it's asked beside that, as highlights are. This
//! only reads and reworks the text; `write::list_kept` saves it.

use std::path::{Path, PathBuf};

/// The record's file name, at the library's top.
pub const KEPT: &str = "files-web.txt";

/// The library's record.
pub fn kept_path(dir: &Path) -> PathBuf {
    dir.join(KEPT)
}

/// One line: a link, the name its copy has in `files/`, and the day it was
/// kept (empty when a line written by hand has none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copy {
    pub link: String,
    pub name: String,
    pub day: String,
}

/// The record's text, read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// In the file's order.
    pub copies: Vec<Copy>,
    /// Each line that names no copy (its number, from 1, and its text): no
    /// tab, a link that isn't a web one, or a name no file can have.
    pub unreadable: Vec<(usize, String)>,
}

/// The record's lines; blank ones are skipped.
pub fn parse_kept(text: &str) -> Kept {
    let mut kept = Kept::default();
    for (k, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        match copy_in(line) {
            Some(copy) => kept.copies.push(copy),
            None => kept.unreadable.push((k + 1, line.to_string())),
        }
    }
    kept
}

/// The copy a line names.
fn copy_in(line: &str) -> Option<Copy> {
    let mut fields = line.splitn(3, '\t');
    let (link, name) = (fields.next()?.trim(), fields.next()?);
    let day = fields.next().unwrap_or("").trim();
    (crate::web::only_web(link).is_ok() && super::valid_name(name)).then(|| Copy { link: link.into(), name: name.into(), day: day.into() })
}

/// The library's record, read; empty when there's none.
pub fn read_kept(dir: &Path) -> Kept {
    parse_kept(&std::fs::read_to_string(kept_path(dir)).unwrap_or_default())
}

/// Every kept copy, in the record's order, its file here or not.
pub fn copies(dir: &Path) -> Vec<Copy> {
    read_kept(dir).copies
}

/// The copy kept of `link`, its file here or not: the link exactly as
/// written, but for spaces round it.
pub fn copy_of(dir: &Path, link: &str) -> Option<Copy> {
    let link = link.trim();
    copies(dir).into_iter().find(|c| c.link == link)
}

/// The record's text without the copies named in `remove` (their names in
/// `files/`), then with `add`: sorted by link, each line ending in a
/// newline. None when no copy comes or goes. A link already there keeps
/// its own line, and a link or a name a line can't hold (`fits_a_line`)
/// is never listed. Lines that can't be read stay as written, at the end.
pub fn reworked(text: &str, add: &[Copy], remove: &[&str]) -> Option<String> {
    let mut kept = parse_kept(text);
    let had = kept.copies.len();
    kept.copies.retain(|c| !remove.contains(&c.name.as_str()));
    let mut changed = kept.copies.len() != had;
    for copy in add {
        if fits_a_line(&copy.link) && fits_a_line(&copy.name) && !kept.copies.iter().any(|c| c.link == copy.link) {
            kept.copies.push(copy.clone());
            changed = true;
        }
    }
    // Only a copy that comes or goes rewrites the record, never tidying alone.
    changed.then(|| written(kept))
}

/// Whether a record line can hold `word` (a link or a file's name): no tab,
/// which parts a line's fields, and no line break. One that can't would
/// read back as another link or another file.
pub fn fits_a_line(word: &str) -> bool {
    !word.contains(['\t', '\n', '\r'])
}

/// The record's text with the file `old` named `new`, each line keeping
/// its day; None when no line names `old`, or when a line can't hold `new`
/// (`fits_a_line`: `files::rename` refuses that first).
pub fn renamed(text: &str, old: &str, new: &str) -> Option<String> {
    if !fits_a_line(new) {
        return None;
    }
    let mut kept = parse_kept(text);
    let mut changed = false;
    for copy in kept.copies.iter_mut().filter(|c| c.name == old) {
        copy.name = new.to_string();
        changed = true;
    }
    changed.then(|| written(kept))
}

/// The record as it's saved. Of two lines for one link (two machines'
/// lines merged), the first stays: the one `copy_of` gives.
fn written(mut kept: Kept) -> String {
    kept.copies.sort_by(|a, b| a.link.cmp(&b.link));
    kept.copies.dedup_by(|a, b| a.link == b.link);
    let copies = kept.copies.iter().map(|c| if c.day.is_empty() { format!("{}\t{}\n", c.link, c.name) } else { format!("{}\t{}\t{}\n", c.link, c.name, c.day) });
    copies.chain(kept.unreadable.iter().map(|(_, line)| format!("{line}\n"))).collect()
}
