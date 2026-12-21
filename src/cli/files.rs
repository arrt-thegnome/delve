//! `delve files` (10.2a-2): the library's `files/` folder, and the
//! commands that change it (`add`, `rename`, `trash`). The work is the
//! library's (`delve::files`); this reads the command line and says what
//! happened. Listing only reads, so the Navigator may run it; agents may
//! list and add, never rename or trash.

use std::path::{Path, PathBuf};

use delve::files::{self, Added, Trasher};
use delve::graph;

use super::Options;

/// Its lines of the help (`cli/mod.rs`'s `USAGE` takes them).
macro_rules! files_usage {
    () => {
        "  delve files [--unlinked] [--json] [--dir FOLDER]
      Every file in the library's files/ folder, unlinked first, then by
      name: its size and the pages that use it (by their file: line or
      ![[name]] in their text), kept copy of LINK (files-web.txt lists it
      as a web link's copy), highlights only (no page names it, but
      highlights/NAME.md holds its highlights), or unlinked. A last line
      counts them. --unlinked: only those no page names, with no
      highlights, and no link's kept copy. --json gives each a highlights
      true or false, and a kept copy its links (kept_copy_of). Reads only.
  delve files add PATH... [--dir FOLDER]
      Copies each file into files/ (the original stays) and prints its name
      there: path parts and leading dots dropped; a name taken by another
      file gets -2, -3 before the extension; the same bytes are already
      there. Name it on a page with file: NAME or ![[NAME]]. A name on the
      trash list (files-gone.txt) comes off it.
  delve files rename OLD NEW [--dir FOLDER]
      Renames a file in files/ and every file: OLD and ![[OLD]] in the
      pages, and puts OLD on the trash list, files-gone.txt (commit it with
      the pages: every machine's sync then drops OLD). Refused when OLD
      isn't there, NEW is taken, or a page names OLD in a way it can't
      rewrite. A kept copy's line in files-web.txt follows. Yours only:
      agents never rename files.
  delve files trash NAME... [--dir FOLDER]
      Sends each file to the system trash (git can't bring it back; the
      trash can), only when no page names it, and puts it on the trash
      list, so every machine's sync trashes its copy too. A kept copy's
      line comes off files-web.txt. Yours only.
"
    };
}

/// True when the command line is `delve files …`.
pub fn claims(arguments: &[String]) -> bool {
    arguments.first().is_some_and(|a| a == "files")
}

/// Reads the command line into `options` (made by `super::parse`): the
/// subcommand and its words go in `words` (none: the list), and
/// `--unlinked` in `warnings` (it lists scan's `file-unlinked` ones).
pub fn parse(arguments: &[String], mut options: Options) -> Result<Options, String> {
    options.command = "files".into();
    let mut index = 1;
    while index < arguments.len() {
        let argument = arguments[index].as_str();
        match argument {
            "--json" => options.json = true,
            "--unlinked" => options.warnings = true,
            "--dir" => {
                index += 1;
                options.dir = PathBuf::from(arguments.get(index).ok_or("--dir needs a value")?);
                options.dir_explicit = true;
            }
            _ if argument.starts_with("--") => return Err(format!("files: unknown argument '{argument}'")),
            _ => options.words.push(argument.to_string()),
        }
        index += 1;
    }
    let words = options.words.len();
    let fits = match options.words.first().map(String::as_str) {
        None => true,
        Some("add" | "trash") => words >= 2,
        Some("rename") => words == 3,
        Some(other) => return Err(format!("files: unknown command '{other}' (add, rename or trash; nothing lists them)")),
    };
    if !fits {
        return Err(format!("files {} needs {}", options.words[0], if options.words[0] == "rename" { "the old name and the new one" } else { "at least one file" }));
    }
    if !options.words.is_empty() && (options.warnings || options.json) {
        return Err(format!("files {}: --unlinked and --json go with the list (delve files)", options.words[0]));
    }
    Ok(options)
}

/// Under `DELVE_READ_ONLY` (the Navigator), only the list.
pub fn read_only_may(read_only: bool, options: &Options) -> Result<(), String> {
    match options.words.first() {
        Some(sub) if read_only && options.command == "files" => Err(format!("the Navigator only reads the library: 'files {sub}' isn't allowed here (delve files lists them)")),
        _ => Ok(()),
    }
}

/// Runs it, printing its lines.
pub fn run(options: &Options) -> Result<bool, String> {
    let set = |key: &str| std::env::var_os(key).is_some_and(|v| !v.is_empty());
    let agent = set("DELVE_AGENT") || set("DELVE_AGENT_LOG");
    let log = super::agent_log();
    let lines = run_with_log(options, agent, log.as_deref(), &files::to_trash)?;
    super::read::say_to(&mut std::io::stdout().lock(), &lines)?;
    Ok(true)
}

/// The command's lines. `agent`: inside an agent run, where rename and
/// trash are refused. `trasher` sends a file to the trash (a test's fake).
#[cfg(test)]
pub fn run_in(options: &Options, agent: bool, trasher: Trasher) -> Result<Vec<String>, String> {
    run_with_log(options, agent, None, trasher)
}

fn run_with_log(options: &Options, agent: bool, log: Option<&Path>, trasher: Trasher) -> Result<Vec<String>, String> {
    let dir = &options.dir;
    let words = &options.words;
    let sub = words.first().map(String::as_str);
    if agent && matches!(sub, Some("rename" | "trash")) {
        return Err(format!("'files {}' is yours only: an agent run never renames or trashes a file (it may list and add them)", sub.unwrap_or_default()));
    }
    match sub {
        None => list(options),
        Some("add") => {
            delve::agents::hunt::check_files_add(log)?;
            let paths: Vec<PathBuf> = words[1..].iter().map(PathBuf::from).collect();
            if let Some(missing) = paths.iter().find(|p| !p.is_file()) {
                return Err(format!("there's no file at {}: nothing was added", missing.display()));
            }
            let mut out = Vec::new();
            let mut names = Vec::new();
            for path in &paths {
                out.push(match files::add(dir, path)? {
                    Added::Copied(name) => {
                        let line = format!("Added {name} to files/ (name it on a page: file: {name} or ![[{name}]])");
                        names.push(name);
                        line
                    }
                    Added::AlreadyThere(name) => {
                        let line = format!("{name} is already there (the same bytes)");
                        names.push(name);
                        line
                    }
                });
            }
            // Bringing a name back is deliberate: off the trash list. An
            // agent run's log names the list, so Delve commits it.
            let gone = files::gone_names(dir);
            let listed: Vec<&str> = names.iter().map(String::as_str).filter(|n| gone.iter().any(|g| g == n)).collect();
            if let Some(change) = files::unlist(dir, &listed)? {
                delve::page::tell(log, &change, None);
                out.push(format!("Took {} off the trash list ({})", listed.join(", "), files::GONE));
                // By hand nothing commits it, and until it's committed the
                // other machines keep trashing the file.
                if log.is_none() {
                    out.push(format!("{} changed: commit it with git, or the other machines keep trashing {}", files::GONE, listed.join(", ")));
                }
            }
            Ok(out)
        }
        Some("rename") => {
            let graph = graph::load(dir);
            let had_highlights = delve::highlights::path(dir, &words[1]).is_file();
            let (change, titles) = files::rename(&graph, dir, &words[1], &words[2])?;
            let mut out = vec![format!("Renamed {} to {} in files/", words[1], words[2])];
            out.push(match titles.len() {
                0 => "No page named it.".to_string(),
                n => format!("Rewrote {n} page{}: {}", if n == 1 { "" } else { "s" }, titles.join(", ")),
            });
            if had_highlights {
                out.push(format!("Moved its highlights to {}/{}.md: commit that too", delve::highlights::FOLDER, words[2]));
            }
            out.push(commit_line(&words[1], titles.len()));
            out.extend(record_line(dir, Some(&change)));
            Ok(out)
        }
        _ => {
            let graph = graph::load(dir);
            let change = files::trash_unused(&graph, dir, &words[1..], trasher)?;
            let mut out: Vec<String> = Vec::new();
            for name in &words[1..] {
                let line = format!("Sent {name} to the trash");
                if !out.contains(&line) {
                    out.push(line);
                }
            }
            out.push(commit_line(&words[1..].join(", "), 0));
            out.extend(record_line(dir, change.as_ref()));
            Ok(out)
        }
    }
}

/// The same for the kept-copies record, when the change wrote it.
fn record_line(dir: &Path, change: Option<&delve::write::Change>) -> Option<String> {
    let wrote = change.is_some_and(|c| c.paths().contains(&files::kept_path(dir)));
    wrote.then(|| format!("{} changed too (a kept copy of a web link): commit it as well", files::KEPT))
}

/// What a command run by hand leaves to commit: Delve commits only what
/// the window and its agents write, so the trash list (and the pages a
/// rename rewrote) wait for git here, like any page a command changes.
fn commit_line(gone: &str, pages: usize) -> String {
    let also = if pages > 0 { " and the pages" } else { "" };
    format!("{} now lists {gone}: commit it{also} with git, and every machine's sync leaves it out and trashes its copy", files::GONE)
}

/// `delve files`: the list, unlinked first, then by name, and a count.
fn list(options: &Options) -> Result<Vec<String>, String> {
    let dir = &options.dir;
    let graph = graph::load(dir);
    let uses = files::uses(&graph, dir);
    let mut all = files::list(dir);
    let used = |name: &str| uses.get(name).map(Vec::as_slice).unwrap_or_default();
    // A file with highlights is kept, though no page names it, as scan
    // says (`files::check`) and trash refuses it.
    let highlighted = |name: &str| delve::highlights::path(dir, name).is_file();
    // So is a web link's kept copy.
    let record = files::copies(dir);
    let kept = |name: &str| -> Vec<&str> { record.iter().filter(|c| c.name == name).map(|c| c.link.as_str()).collect() };
    let unlinked_file = |name: &str| used(name).is_empty() && !highlighted(name) && kept(name).is_empty();
    all.sort_by_key(|f| (!unlinked_file(&f.name), f.name.clone()));
    let (total, total_size) = (all.len(), all.iter().map(|f| f.size).sum::<u64>());
    let unlinked = all.iter().filter(|f| unlinked_file(&f.name)).count();
    if options.warnings {
        all.retain(|f| unlinked_file(&f.name));
    }
    let title = |id: &str| graph.get(id).map(|t| t.title.clone()).unwrap_or_else(|| id.to_string());
    if options.json {
        let list: Vec<serde_json::Value> = all
            .iter()
            .map(|f| {
                let by: Vec<serde_json::Value> = used(&f.name).iter().map(|(id, how)| serde_json::json!({ "page": id, "title": title(id), "how": files::how_words(*how) })).collect();
                let mut file = serde_json::json!({ "name": f.name, "size": f.size, "used_by": by, "highlights": highlighted(&f.name) });
                let links = kept(&f.name);
                if !links.is_empty() {
                    file["kept_copy_of"] = serde_json::json!(links);
                }
                file
            })
            .collect();
        return Ok(vec![serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?]);
    }
    let mut out: Vec<String> = all
        .iter()
        .map(|f| {
            let pages = used(&f.name);
            let mut uses = Vec::new();
            if !pages.is_empty() {
                let named: Vec<String> = pages.iter().map(|(id, how)| format!("{} ({})", title(id), files::how_words(*how))).collect();
                uses.push(format!("used by {}: {}", pages.len(), named.join(", ")));
            }
            let links = kept(&f.name);
            if !links.is_empty() {
                uses.push(format!("kept copy of {}", links.join(", ")));
            }
            let who = if !uses.is_empty() {
                uses.join("; ")
            } else if highlighted(&f.name) {
                format!("highlights only: {}/{}.md", delve::highlights::FOLDER, f.name)
            } else {
                "unlinked".to_string()
            };
            format!("{}  {}  {who}", f.name, size_words(f.size))
        })
        .collect();
    let s = if total == 1 { "" } else { "s" };
    out.push(format!("{total} file{s}, {}, {unlinked} unlinked", size_words(total_size)));
    Ok(out)
}

/// "512 B", "3.4 KB", "12.0 MB", "1.1 GB" (`delve pdf`'s too).
pub(super) fn size_words(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1024.0;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests;
