//! The changes to `files/` (10.2a-2): add a file (a copy, never a move),
//! rename one and every line naming it, and send an unused one to the
//! system trash. `delve files` runs them; agents may add, never rename or
//! trash (the command refuses).

use std::fs;
use std::io::Read;
use std::path::Path;

use super::{files_dir, uses, valid_name, How, NAME_RULE};
use crate::graph::Graph;

/// A name `files/` can hold, made from a file's own name: folder parts
/// dropped (`a/b.pdf`: `b.pdf`), spaces round it and leading dots dropped,
/// cut to 200 bytes keeping the extension. None when nothing is left.
pub fn clean_name(raw: &str) -> Option<String> {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let name = last.trim().trim_start_matches('.').trim();
    let name = if name.len() <= 200 {
        name.to_string()
    } else {
        let ext = name.rfind('.').map(|i| &name[i..]).filter(|e| e.len() < 20).unwrap_or("");
        let mut cut = 200 - ext.len();
        while !name.is_char_boundary(cut) {
            cut -= 1;
        }
        format!("{}{ext}", name[..cut].trim_end())
    };
    valid_name(&name).then_some(name)
}

/// `name`, then `stem-2.ext`, `stem-3.ext` …: the names to try, in order,
/// when one is taken. A name with no extension (or only a leading dot)
/// gets the number at its end.
pub fn numbered(name: &str, n: usize) -> String {
    if n < 2 {
        return name.to_string();
    }
    match name.rfind('.').filter(|&i| i > 0) {
        Some(i) => format!("{}-{n}{}", &name[..i], &name[i..]),
        None => format!("{name}-{n}"),
    }
}

/// What `add` did with one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Added {
    /// Copied in, under this name.
    Copied(String),
    /// The same bytes already sit under this name.
    AlreadyThere(String),
}

/// Copies the file at `src` into the library's `files/` (made if needed),
/// leaving the original. Its own name, cleaned (`clean_name`); a name taken
/// by a different file gets `-2`, `-3` before the extension; the same bytes
/// under a name it would take are already there.
pub fn add(dir: &Path, src: &Path) -> Result<Added, String> {
    let shown = src.display();
    let meta = fs::metadata(src).map_err(|_| format!("there's no file at {shown}"))?;
    if !meta.is_file() {
        return Err(format!("{shown} isn't a file (a folder can't go in files/)"));
    }
    let raw = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name = clean_name(&raw).ok_or(format!("{shown}: '{raw}' can't be made a name in files/ ({NAME_RULE})"))?;
    let folder = files_dir(dir);
    fs::create_dir_all(&folder).map_err(|e| format!("can't make {}: {e}", folder.display()))?;
    for n in 1.. {
        let candidate = numbered(&name, n);
        let to = folder.join(&candidate);
        if !to.exists() {
            // Copied under a hidden name first, so a half-copied file is
            // never listed or synced under its real one.
            let part = folder.join(format!(".{candidate}.delve-part"));
            fs::copy(src, &part).map_err(|e| format!("can't copy {shown}: {e}"))?;
            fs::rename(&part, &to).map_err(|e| {
                let _ = fs::remove_file(&part);
                format!("can't copy {shown}: {e}")
            })?;
            return Ok(Added::Copied(candidate));
        }
        if same_bytes(src, &to).map_err(|e| format!("can't read {}: {e}", to.display()))? {
            return Ok(Added::AlreadyThere(candidate));
        }
    }
    unreachable!("the names never run out")
}

/// True when the two files hold the same bytes.
pub(crate) fn same_bytes(a: &Path, b: &Path) -> std::io::Result<bool> {
    if fs::metadata(a)?.len() != fs::metadata(b)?.len() {
        return Ok(false);
    }
    let (mut a, mut b) = (std::io::BufReader::new(fs::File::open(a)?), std::io::BufReader::new(fs::File::open(b)?));
    let (mut x, mut y) = (vec![0; 64 * 1024], vec![0; 64 * 1024]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

/// Today here, as the trash list and the kept-copies record date their
/// lines.
pub(crate) fn today() -> String {
    crate::clock::local_date(crate::clock::wall())
}

/// Renames `old` to `new` in `files/` and rewrites every page line naming
/// it (`write::rename_file_lines`, which also lists `old` as gone and
/// renames it in the kept-copies record). Refused,
/// changing nothing, when `old` isn't there, `new` is taken or isn't a
/// name, they're the same, or a page naming `old` can't be rewritten. The
/// change (pages and list, for sync) and the pages rewritten, by title.
pub fn rename(graph: &Graph, dir: &Path, old: &str, new: &str) -> Result<(crate::write::Change, Vec<String>), String> {
    if old == new {
        return Err(format!("{old} already has that name"));
    }
    if !valid_name(new) {
        return Err(format!("'{new}' isn't a name in files/ ({NAME_RULE})"));
    }
    let folder = files_dir(dir);
    let (from, to) = (folder.join(old), folder.join(new));
    if !valid_name(old) || !from.is_file() {
        return Err(format!("there's no file {old} in files/"));
    }
    if to.exists() {
        return Err(format!("{new} is already a file in files/: pick another name"));
    }
    // A highlights file under the new name belongs to another PDF (or one
    // gone from here): the rename never takes it over, nor writes over it.
    if crate::highlights::path(dir, new).exists() {
        return Err(format!("nothing was renamed: {}/{new}.md is already there, and {new} would take its highlights; move it first", crate::highlights::FOLDER));
    }
    // A kept copy's name goes in the record, where a tab or a line break
    // would make its line read as another file's.
    if !super::kept::fits_a_line(new) && super::kept::copies(dir).iter().any(|c| c.name == old) {
        return Err(format!("nothing was renamed: {old} is a kept copy, and {} can't hold a name with a tab or a line break in it", super::kept::KEPT));
    }
    fs::rename(&from, &to).map_err(|e| format!("can't rename {old}: {e}"))?;
    match crate::write::rename_file_lines(graph, dir, old, new, &today()) {
        // Its undo moves the file back too.
        Ok((change, titles)) => Ok((change.with_move(from, to), titles)),
        Err(e) => {
            // The pages are as they were (the write puts them back): so is the file.
            let _ = fs::rename(&to, &from);
            Err(e)
        }
    }
}

/// What sends a file to the trash: `to_trash`, or a test's fake.
pub type Trasher<'a> = &'a dyn Fn(&Path) -> Result<(), String>;

/// Sends one file to the system trash (the freedesktop trash on Linux, the
/// macOS and Windows bins elsewhere), where the desktop can bring it back.
pub fn to_trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| format!("can't move {} to the trash: {e}", path.display()))
}

/// Whether this system's trash can give a file back (`from_trash`): the
/// freedesktop trash and Windows' bin can; the `trash` crate can't on
/// macOS.
pub const TRASH_RESTORES: bool = cfg!(any(target_os = "windows", all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))));

/// Brings the file that was at `path` back from the system trash, the
/// newest one sent from there. Refused where the trash can't
/// (`TRASH_RESTORES`), or when nothing from there is in it, or a file
/// already sits at `path`.
pub fn from_trash(path: &Path) -> Result<(), String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    #[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android"))))]
    {
        if path.exists() {
            return Err(format!("a file named {name} is already in files/"));
        }
        // The trash keeps the folder it came from as given; compare both
        // ways round a link in the path.
        let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let real = fs::canonicalize(&parent).unwrap_or_else(|_| parent.clone());
        let items = trash::os_limited::list().map_err(|e| format!("can't read the trash: {e}"))?;
        let newest = items
            .into_iter()
            .filter(|i| i.name.to_string_lossy() == name && (i.original_parent == parent || i.original_parent == real))
            .max_by_key(|i| i.time_deleted)
            .ok_or(format!("{name} isn't in the trash any more"))?;
        trash::os_limited::restore_all([newest]).map_err(|e| format!("can't bring {name} back from the trash: {e}"))
    }
    #[cfg(not(any(target_os = "windows", all(unix, not(target_os = "macos"), not(target_os = "ios"), not(target_os = "android")))))]
    {
        Err(format!("{name} is in the bin: Delve can't bring it back from there"))
    }
}

/// Takes these names off the trash list, as bringing them back (`delve
/// files add`, a paste) does. The change, for sync; None when none was
/// listed.
pub fn unlist(dir: &Path, names: &[&str]) -> Result<Option<crate::write::Change>, String> {
    crate::write::list_gone(dir, &[], names, "")
}

/// Puts back the kept-copies record's lines for `names` that `trashed`
/// (`trash_unused`'s change) took off, each with its own day, as bringing
/// the files back from the trash does. The change, for sync; None when it
/// took none off.
pub fn relist(dir: &Path, trashed: &crate::write::Change, names: &[&str]) -> Result<Option<crate::write::Change>, String> {
    let record = super::kept_path(dir);
    let before = trashed.files().iter().find(|(path, _, _)| *path == record).and_then(|(_, before, _)| before.as_deref()).unwrap_or("");
    let copies: Vec<super::Copy> = super::parse_kept(before).copies.into_iter().filter(|c| names.contains(&c.name.as_str())).collect();
    crate::write::list_kept(dir, &copies, &[])
}

/// Sends each named file in `files/` to the trash with `trasher`, only when
/// no page names any of them: otherwise nothing is trashed and the error
/// names each one's pages. A name not in `files/` is refused too. Each name
/// goes on the trash list first, so sync takes it away on every machine
/// even if the trash fails here, and its lines come off the kept-copies
/// record (a file only the record names may go). The lists' change, for
/// sync.
pub fn trash_unused(graph: &Graph, dir: &Path, names: &[String], trasher: Trasher) -> Result<Option<crate::write::Change>, String> {
    let used = uses(graph, dir);
    let mut refused = Vec::new();
    for name in names {
        let path = files_dir(dir).join(name);
        if !valid_name(name) || !path.is_file() {
            refused.push(format!("there's no file {name} in files/"));
            continue;
        }
        let pages = used.get(name).map(Vec::as_slice).unwrap_or_default();
        if !pages.is_empty() {
            let named: Vec<String> = pages.iter().map(|(id, how)| format!("{} ({})", graph.get(id).map(|t| t.title.as_str()).unwrap_or(id), how_words(*how))).collect();
            refused.push(format!("{name} is used by {}: take it out of the page first", named.join(", ")));
        }
        refused.extend(crate::highlights::keeps_file(dir, name));
    }
    if !refused.is_empty() {
        return Err(format!("nothing was trashed: {}", refused.join("; ")));
    }
    let mut listed: Vec<&str> = Vec::new();
    for name in names {
        if !listed.contains(&name.as_str()) {
            listed.push(name);
        }
    }
    let gone = crate::write::list_gone(dir, &listed, &[], &today())?;
    let change = match (gone, crate::write::list_kept(dir, &[], &listed)) {
        (Some(gone), Ok(Some(kept))) => {
            let what = gone.what.clone();
            Some(crate::write::Change::joined(vec![gone, kept], what))
        }
        (gone, Ok(kept)) => gone.or(kept),
        (gone, Err(why)) => {
            if let Some(gone) = gone {
                gone.undo()?;
            }
            return Err(format!("nothing was trashed: {why}"));
        }
    };
    // Every name is tried; a failure says which went and which didn't.
    let (mut sent, mut failed) = (Vec::new(), Vec::new());
    for name in &listed {
        match trasher(&files_dir(dir).join(name)) {
            Ok(()) => sent.push(format!("Sent {name} to the trash")),
            Err(why) => failed.push(format!("couldn't trash {name}: {why}")),
        }
    }
    if !failed.is_empty() {
        sent.extend(failed);
        sent.push(format!("Every name is on {}, so sync takes each one off the other machines; trash what's left here by hand", super::GONE));
        return Err(sent.join("\n"));
    }
    Ok(change)
}

/// How a page names a file, in the list's words.
pub fn how_words(how: How) -> &'static str {
    match how {
        How::File => "file",
        How::Embed => "in text",
    }
}
