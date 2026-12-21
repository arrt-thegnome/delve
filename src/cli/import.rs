//! `delve import SRC [DEST] [--dry-run] [--no-git]`: a new library from a
//! folder of Markdown notes. The work is the library's (`delve::import`,
//! which the welcome screen's Import uses too); this prints its report.

use std::path::{Path, PathBuf};

use crate::cli::Options;

pub fn run(options: &Options) -> Result<bool, String> {
    let src = PathBuf::from(&options.words[0]);
    let dest = match options.words.get(1) {
        Some(dest) => PathBuf::from(dest),
        None => delve::import::default_dest(&src)?,
    };
    let report = delve::import::import(&src, &dest, options.dry_run, !options.no_git)?;
    for line in report.lines() {
        println!("{line}");
    }
    if options.dry_run {
        println!("Next: run it again without --dry-run to make the library.");
    } else {
        println!("Next: run `delve --dir {}`", shell_word(&dest));
    }
    Ok(true)
}

/// The path as one shell word: as it is when that's safe, else in quotes.
fn shell_word(path: &Path) -> String {
    let text = path.display().to_string();
    if !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || "/._-+:@%~,=".contains(c)) {
        text
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}
