//! The trash list (10.2a-2 part 2): `files-gone.txt` at the library's top,
//! tracked by git, one `NAME<TAB>YYYY-MM-DD` line per name that left
//! `files/` (trashed, or the old name of a rename), sorted by name. Git
//! carries it to every machine; there sync leaves those names out of
//! rsync both ways and sends any copy still there to the trash, so a file
//! taken out on one machine never comes back from another. Adding or
//! pasting a listed name takes it off: bringing a file back is deliberate.
//! This only reads and reworks the text; `write::list_gone` saves it.

use std::path::{Path, PathBuf};

/// The list's file name, at the library's top.
pub const GONE: &str = "files-gone.txt";

/// The library's trash list.
pub fn gone_path(dir: &Path) -> PathBuf {
    dir.join(GONE)
}

/// The list's lines as (name, day), as written. A line without a tab is
/// a name with no day; blank lines are skipped.
pub fn parse_gone(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .map(|l| match l.split_once('\t') {
            Some((name, day)) => (name.to_string(), day.trim().to_string()),
            None => (l.to_string(), String::new()),
        })
        .collect()
}

/// The names on the library's list that can be a file in `files/`
/// (`valid_name`: a line naming `../x` never reaches outside it). None
/// when there's no list.
pub fn gone_names(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(gone_path(dir)).unwrap_or_default();
    parse_gone(&text).into_iter().map(|(n, _)| n).filter(|n| super::valid_name(n)).collect()
}

/// The list's text with `add` on it (dated `day`; a name already there
/// keeps its own day) and `remove` off it: sorted by name, each line
/// ending in a newline. None when nothing changes. A name a line can't
/// hold (a tab or a line break in it) is never listed.
pub fn reworked(text: &str, add: &[&str], remove: &[&str], day: &str) -> Option<String> {
    let mut lines = parse_gone(text);
    let had = lines.len();
    lines.retain(|(name, _)| !remove.contains(&name.as_str()));
    let mut changed = lines.len() != had;
    for name in add {
        if !name.contains(['\t', '\n', '\r']) && !lines.iter().any(|(n, _)| n == name) {
            lines.push((name.to_string(), day.to_string()));
            changed = true;
        }
    }
    // Only a name added or taken off rewrites the list, never tidying alone.
    if !changed {
        return None;
    }
    lines.sort();
    lines.dedup_by(|a, b| a.0 == b.0);
    let out: String = lines.iter().map(|(name, day)| if day.is_empty() { format!("{name}\n") } else { format!("{name}\t{day}\n") }).collect();
    (out != text).then_some(out)
}
