//! A new, empty library: `pages/`, a starter `README.md` (the truth rules),
//! Delve's `FORMAT.md`, a starter page, an empty `files/` that
//! `.gitignore` ignores, and `git init` if asked. `delve
//! init` (`src/cli/init.rs`) and `delve import` (`import.rs`) both start here.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::graph;

const STARTER_README: &str = "\
# Library

A research library browsed with Delve. Edit these truth rules to match how you
judge sources and claims.

## Truth rules

- **DOCUMENTED**: backed by a primary source read in full, in excerpts, or as
  an abstract. Name the source with enough detail to find it again.
- **DISPUTED**: credible sources disagree, the evidence is circumstantial, or
  an influence is known only by exposure or inference rather than the person's
  own words.
- **FALSE**: contradicted by primary sources or the established record.
- **Questions, hunches, and positions** take no label; their child claims carry
  the labels.
- **Agents' labels wait for you.** Research agents mark new pages `from: agent`
  and new labels `agent: LABEL` until you review and confirm them.
";

const STARTER_HOME: &str = "\
---
title: Home
home: true
---
Your editable home page. Press **Ctrl+E** to write here or **F2** to rename it.
";

const STARTER_PAGE: &str = "\
---
title: Getting started
subjects: [notes]
parents:
  - home
---
Welcome to your Delve library.

- Press **Ctrl+N** to add a new thought linked to the current page, or **Ctrl+E** to edit this page.
- Press **Ctrl+P** (or type `>` in **Ctrl+K**) to open the Command Palette and search every action.
- Press **/** to run a research agent, or **Ctrl+R** to open the review list.
- Press **F1** at any time for the built-in guide.
- Edit `README.md` to customize your library's truth rules.
";

#[derive(Debug, PartialEq, Eq)]
pub struct InitOutcome {
    pub dir: PathBuf,
    pub git_initialized: bool,
}

/// Err when `dir` already holds a library (`pages/`, `README.md` or
/// `FORMAT.md`), with the words `delve init` refuses in.
pub fn refuse_library(dir: &Path) -> Result<(), String> {
    if dir.join("pages").exists() || dir.join("README.md").exists() || dir.join("FORMAT.md").exists() {
        return Err(format!("{} already has a library (pages/, README.md, or FORMAT.md exists); refusing to overwrite", dir.display()));
    }
    Ok(())
}

/// Scaffolds a fresh library at `dir`, `files/` and its `.gitignore` line
/// too. Refuses to overwrite an existing one.
pub fn init_library(dir: &Path, git: bool) -> Result<InitOutcome, String> {
    scaffold(dir, git)
}

/// `init_library`'s work, which `delve import` shares: its library keeps
/// a vault's attachments in `files/`, so git must leave that out too.
pub(crate) fn scaffold(dir: &Path, git: bool) -> Result<InitOutcome, String> {
    refuse_library(dir)?;
    let pages_dir = dir.join("pages");
    fs::create_dir_all(&pages_dir).map_err(|e| format!("can't create {}: {e}", pages_dir.display()))?;
    fs::write(dir.join("README.md"), STARTER_README).map_err(|e| format!("can't write README.md: {e}"))?;
    fs::write(dir.join("FORMAT.md"), graph::FORMAT).map_err(|e| format!("can't write FORMAT.md: {e}"))?;
    fs::write(pages_dir.join("home.md"), STARTER_HOME).map_err(|e| format!("can't write pages/home.md: {e}"))?;
    fs::write(pages_dir.join("getting-started.md"), STARTER_PAGE).map_err(|e| format!("can't write pages/getting-started.md: {e}"))?;
    // The library's files (PDFs, images) sync apart from git.
    let folder = crate::files::files_dir(dir);
    fs::create_dir_all(&folder).map_err(|e| format!("can't create {}: {e}", folder.display()))?;
    crate::files::ignore(dir).map_err(|e| format!("can't write .gitignore: {e}"))?;

    let mut git_initialized = false;
    if git && !dir.join(".git").exists() {
        let ok = Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            git_initialized = true;
        }
    }

    Ok(InitOutcome { dir: dir.to_path_buf(), git_initialized })
}
