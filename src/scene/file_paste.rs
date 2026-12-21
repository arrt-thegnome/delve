//! Pasting files while writing (10.2a-3): Ctrl+V with files a file manager
//! copied, or an image, on the clipboard copies each into the library's
//! `files/` and writes `![[name]]` at the cursor, one a line. Reading the
//! clipboard is `platform::clipboard_files`'s (the one place that knows
//! the desktop's tools); this only copies and writes.

use std::path::{Path, PathBuf};

use super::Scene;

/// What the clipboard holds besides text: files a file manager copied
/// (`text/uri-list`), or an image (`image/png`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(target_os = "macos", allow(dead_code))] // File and PNG clipboard reads currently use Linux clipboard tools.
pub enum ClipboardFiles {
    Files(Vec<PathBuf>),
    Png(Vec<u8>),
}

/// A pasted image's name, from the wall clock (a shot's pinned one):
/// `pasted-YYYY-MM-DD-HHMMSS.png`, the desktop's own time.
pub(super) fn pasted_name(now: u64) -> String {
    let secs = (now as i64 + delve::clock::local_offset()).rem_euclid(86_400);
    format!("pasted-{}-{:02}{:02}{:02}.png", delve::clock::local_date(now), secs / 3600, secs / 60 % 60, secs % 60)
}

/// A name `files/` can hold for `wanted`: folders and leading dots
/// dropped, cut to the 200-byte limit (keeping its extension); "file" when
/// nothing's left.
fn clean_name(wanted: &str) -> String {
    // Square brackets would end or open the `![[name]]` line early, and a
    // line break or control character splits it: round brackets for the
    // first, nothing for the rest.
    let wanted: String = wanted
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '[' => '(',
            ']' => ')',
            c => c,
        })
        .collect();
    let base = wanted.rsplit(['/', '\\']).next().unwrap_or("").trim().trim_start_matches('.').trim().to_string();
    if base.len() <= 200 {
        return if base.is_empty() { "file".into() } else { base };
    }
    let (stem, ext) = match base.rsplit_once('.') {
        Some((stem, ext)) if ext.len() <= 16 => (stem.to_string(), format!(".{ext}")),
        _ => (base.clone(), String::new()),
    };
    let mut cut = 200 - ext.len();
    while !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}{ext}", &stem[..cut])
}

/// Where `bytes` go in `folder` under (a cleaned) `wanted`: the name if
/// it's free or already holds the same bytes, else `name-2.ext`,
/// `name-3.ext`… (10.2a-1's flat-name rule). True when it's already there.
fn free_name(folder: &Path, wanted: &str, same: impl Fn(&Path) -> bool) -> (String, bool) {
    let name = clean_name(wanted);
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_string(), format!(".{ext}")),
        _ => (name.clone(), String::new()),
    };
    for n in 1.. {
        let candidate = if n == 1 { name.clone() } else { format!("{stem}-{n}{ext}") };
        let path = folder.join(&candidate);
        if !path.exists() {
            return (candidate, false);
        }
        if path.is_file() && same(&path) {
            return (candidate, true);
        }
    }
    unreachable!("some name is free")
}

/// Whether two files hold the same bytes: sizes first, then the bytes a
/// block at a time (never a whole file in memory).
fn same_file(a: &Path, b: &Path) -> bool {
    use std::io::Read;
    let (Ok(ma), Ok(mb)) = (std::fs::metadata(a), std::fs::metadata(b)) else { return false };
    if ma.len() != mb.len() {
        return false;
    }
    let (Ok(fa), Ok(fb)) = (std::fs::File::open(a), std::fs::File::open(b)) else { return false };
    let (mut ra, mut rb) = (std::io::BufReader::new(fa), std::io::BufReader::new(fb));
    let (mut ba, mut bb) = (vec![0u8; 64 * 1024], vec![0u8; 64 * 1024]);
    loop {
        let Ok(n) = ra.read(&mut ba) else { return false };
        if n == 0 {
            return true;
        }
        if rb.read_exact(&mut bb[..n]).is_err() || ba[..n] != bb[..n] {
            return false;
        }
    }
}

/// Copies `from` into `folder` (the original stays): its name there.
pub(super) fn copy_in(folder: &Path, from: &Path) -> Result<String, String> {
    let shown = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| from.display().to_string());
    if !from.is_file() {
        return Err(format!("{shown} isn't a file (only files go in files/)"));
    }
    let (name, there) = free_name(folder, &shown, |p| same_file(p, from));
    if !there {
        land(folder, &name, |part| std::fs::copy(from, part).map(|_| ())).map_err(|e| format!("couldn't copy {shown} into files/: {e}"))?;
    }
    Ok(name)
}

/// Writes `name` in `folder` through a hidden part file renamed into
/// place, so a failed or cut-short write never leaves a file under the
/// real name. `fs::copy` streams (and clones the blocks where the disk
/// can), so a big file never sits in memory whole.
fn land(folder: &Path, name: &str, write: impl FnOnce(&Path) -> std::io::Result<()>) -> std::io::Result<()> {
    let part = folder.join(format!(".{name}.part"));
    let done = write(&part).and_then(|()| std::fs::rename(&part, folder.join(name)));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

impl Scene {
    /// Ctrl+V while writing, with files or an image on the clipboard: each
    /// is copied into `files/` and linked as `![[name]]` at the cursor, one
    /// a line; Just changed says what. False when nothing's being written.
    pub fn edit_paste_files(&mut self, clip: ClipboardFiles) -> bool {
        if self.edit.is_none() {
            return false;
        }
        let folder = delve::files::files_dir(&self.dir);
        if let Err(e) = std::fs::create_dir_all(&folder) {
            self.say(format!("Not pasted: couldn't make files/: {e}"), true);
            return true;
        }
        let mut names = Vec::new();
        let mut failed = Vec::new();
        match clip {
            ClipboardFiles::Files(paths) => {
                for path in paths {
                    match copy_in(&folder, &path) {
                        Ok(name) => names.push(name),
                        Err(why) => failed.push(why),
                    }
                }
            }
            ClipboardFiles::Png(bytes) => {
                let (name, there) = free_name(&folder, &pasted_name(delve::clock::wall()), |p| std::fs::read(p).is_ok_and(|b| b == bytes));
                match if there { Ok(()) } else { land(&folder, &name, |part| std::fs::write(part, &bytes)) } {
                    Ok(()) => names.push(name),
                    Err(e) => failed.push(format!("couldn't write the image into files/: {e}")),
                }
            }
        }
        if !names.is_empty() {
            let text = names.iter().map(|n| format!("![[{n}]]")).collect::<Vec<_>>().join("\n");
            self.edit_with(|e, t| e.insert(t, &text));
            // A name on the trash list is back on purpose: off the list,
            // and the list goes to sync with the page.
            let listed: Vec<&str> = names.iter().map(String::as_str).collect();
            match delve::files::unlist(&self.dir, &listed) {
                Ok(Some(change)) => self.written.push((change.paths(), change.what)),
                Ok(None) => {}
                Err(e) => failed.push(format!("couldn't take it off the trash list: {e}")),
            }
        }
        let said = match (names.as_slice(), failed.first()) {
            (_, Some(why)) if names.is_empty() => (format!("Not pasted: {why}"), true),
            ([one], None) => (format!("Pasted {one}: copied into files/, linked in the text"), false),
            (many, None) => (format!("Pasted {} files: copied into files/, linked in the text", many.len()), false),
            (many, Some(why)) => (format!("Pasted {} of {} files; {why}", many.len(), many.len() + failed.len()), true),
        };
        self.say(said.0, said.1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned_and_a_clash_gets_a_number() {
        assert_eq!(clean_name("../x.pdf"), "x.pdf");
        assert_eq!(clean_name(".hidden.png"), "hidden.png");
        assert_eq!(clean_name(""), "file");
        let long = format!("{}.pdf", "é".repeat(150));
        let cut = clean_name(&long);
        assert!(cut.len() <= 200 && cut.ends_with(".pdf") && delve::files::valid_name(&cut), "{cut}");
        let dir = delve::testdir::TestDir::new("paste-names");
        std::fs::write(dir.join("x.pdf"), b"a").unwrap();
        std::fs::write(dir.join("x-2.pdf"), b"b").unwrap();
        assert_eq!(free_name(&dir, "x.pdf", |_| false), ("x-3.pdf".into(), false));
        assert_eq!(free_name(&dir, "x.pdf", |p| p.ends_with("x-2.pdf")), ("x-2.pdf".into(), true), "the same bytes: already there");
        assert_eq!(free_name(&dir, "README", |_| false), ("README".into(), false));
    }

    /// Review of 10.2a-3: brackets and control characters would break the
    /// `![[name]]` line; the name written reads back as the same file.
    #[test]
    fn a_name_with_brackets_or_breaks_still_makes_a_file_line() {
        assert_eq!(clean_name("Smith [2019].pdf"), "Smith (2019).pdf");
        assert_eq!(clean_name("a\nb\tc\u{7}.pdf"), "abc.pdf");
        for wanted in ["Smith [2019].pdf", "x]]y.png", "[[a]].pdf", "two\r\nlines.txt"] {
            let name = clean_name(wanted);
            assert!(delve::files::valid_name(&name), "{name}");
            let line = format!("![[{name}]]");
            let read: Vec<String> = delve::wiki::embeds(&line).into_iter().map(|e| e.name).collect();
            assert_eq!(read, vec![name.clone()], "{wanted} → {line}");
        }
    }

    /// Review of 10.2a-3: the copy streams to a hidden name and renames into
    /// place, so a failed copy never leaves a cut-short file under the real
    /// name; the clash check compares sizes before bytes.
    #[test]
    fn a_copy_lands_whole_or_not_at_all() {
        let dir = delve::testdir::TestDir::new("paste-copy");
        let (from, folder) = (dir.join("from"), dir.join("files"));
        std::fs::create_dir_all(&from).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(from.join("x.pdf"), vec![7u8; 300_000]).unwrap();
        assert_eq!(copy_in(&folder, &from.join("x.pdf")).unwrap(), "x.pdf");
        assert_eq!(std::fs::read(folder.join("x.pdf")).unwrap(), vec![7u8; 300_000]);
        assert_eq!(copy_in(&folder, &from.join("x.pdf")).unwrap(), "x.pdf", "the same bytes: already there");
        std::fs::write(from.join("x.pdf"), vec![8u8; 300_000]).unwrap();
        assert_eq!(copy_in(&folder, &from.join("x.pdf")).unwrap(), "x-2.pdf", "same size, other bytes: a new name");
        let left: Vec<String> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        let mut left = left;
        left.sort();
        assert_eq!(left, vec!["x-2.pdf", "x.pdf"], "no temporary file left behind");
        // A copy that can't be written (files/ is a file here) leaves nothing.
        let blocked = dir.join("blocked");
        std::fs::write(&blocked, b"not a folder").unwrap();
        assert!(copy_in(&blocked, &from.join("x.pdf")).is_err());
        assert!(same_file(&folder.join("x.pdf"), &folder.join("x.pdf")));
        assert!(!same_file(&folder.join("x.pdf"), &folder.join("x-2.pdf")));
    }

    #[test]
    fn a_pasted_image_is_named_by_the_day_and_time() {
        let name = pasted_name(delve::clock::SHOT_NOW);
        assert!(name.starts_with("pasted-2026-11-") && name.ends_with(".png") && name.len() == "pasted-2026-11-29-150000.png".len(), "{name}");
    }
}
