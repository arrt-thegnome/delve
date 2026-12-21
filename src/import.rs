//! `delve import SRC [DEST]` (polish 6a, Dec 8 2026): a new library from a
//! folder of Markdown notes, like an Obsidian vault or a Logseq or plain
//! notes folder. SRC is only read, never written.
//!
//! Each `.md` file becomes a page (titled by its frontmatter `title:`, else
//! its file name) and each folder with notes in it a page above them; a
//! folder note (`Projects/Projects.md`) is its folder's page. `[[Note]]`,
//! `[[Note|shown]]` and `[[Note#Heading]]` to a note become `[[Note]]` and a
//! jump, as `delve body` links them; one that names no note stays as
//! written. `tags:` become `subjects:`; a Logseq page's `title::` and
//! `tags::` lines count as its frontmatter, and Logseq's own `logseq/`
//! folder (backups, settings) is skipped. A file a note embeds
//! (`![[pic.png]]`) is copied into the library's flat `files/` folder and
//! the embed kept (`attach.rs`: a second file with the same name gets
//! `-2`, and a sized or part embed, `![[pic.png|300]]`, is written plain).
//! Every other frontmatter key, files no note embeds and hidden folders are
//! left out, and an embed naming no file stays as inline code, so scan
//! passes it; the report counts them all. The pages carry no label and no
//! agent mark.
//!
//! Everything is worked out in memory first, so `--dry-run` reports the
//! same as a real run, and nothing is written until it all reads.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::graph::{self, Graph, Kind, Thought};
use crate::init::{refuse_library, scaffold};
use crate::{wiki, write};

mod attach;
mod report;
use attach::Attachments;
pub use report::ImportReport;

/// One note found in SRC.
struct Note {
    /// Its path in SRC without `.md`, `/` between folders.
    rel: String,
    title: String,
    subjects: Vec<String>,
    body: String,
    folder: Option<usize>,
}

/// One folder with notes in it.
struct Folder {
    name: String,
    parent: Option<usize>,
    /// The note named like it, which is its page.
    note: Option<usize>,
}

#[derive(Clone, Copy)]
enum Item {
    Note(usize),
    Folder(usize),
}

#[derive(Default)]
struct Vault {
    notes: Vec<Note>,
    folders: Vec<Folder>,
    /// Notes and folders in the order they were found (a folder before
    /// what's in it), which is the order ids are given in.
    order: Vec<Item>,
    /// SRC is a Logseq graph (a top-level `logseq/config.edn`): its notes'
    /// first `key:: value` lines are their properties.
    logseq: bool,
    /// Every file that isn't a note, outside hidden folders.
    attachments: Attachments,
}

/// Where `delve import SRC` puts the library: `<SRC's name>-delve` beside SRC.
pub fn default_dest(src: &Path) -> Result<PathBuf, String> {
    let full = fs::canonicalize(src).map_err(|e| format!("can't read {}: {e}", src.display()))?;
    match (full.parent(), full.file_name()) {
        (Some(parent), Some(name)) => Ok(parent.join(format!("{}-delve", name.to_string_lossy()))),
        _ => Err(format!("{} has no name to make a library name from; give DEST", src.display())),
    }
}

/// How far a running import has got (polish 6c: the welcome screen runs
/// it off the window's thread and shows the count). Notes are read, then
/// linked, then the pages written.
#[derive(Debug, Default)]
pub struct Progress {
    pub read: AtomicUsize,
    pub linked: AtomicUsize,
    /// Notes found, once reading is done.
    pub notes: AtomicUsize,
    pub written: AtomicUsize,
    /// Pages to write, once linking is done.
    pub pages: AtomicUsize,
}

impl Progress {
    fn add(counter: &AtomicUsize) {
        counter.fetch_add(1, Ordering::Relaxed);
    }
}

/// Makes a new library at `dest` from the Markdown notes in `src`; with
/// `dry_run`, only says what it would do. Refuses a `dest` that holds a
/// library (as `delve init` does) or sits inside `src`, and a `src` it
/// can't read (before anything is written).
pub fn import(src: &Path, dest: &Path, dry_run: bool, git: bool) -> Result<ImportReport, String> {
    import_counted(src, dest, dry_run, git, &Progress::default())
}

/// `import`, counting how far it has got in `progress`.
pub fn import_counted(src: &Path, dest: &Path, dry_run: bool, git: bool, progress: &Progress) -> Result<ImportReport, String> {
    if !src.is_dir() {
        return Err(format!("{} is not a folder", src.display()));
    }
    fs::read_dir(src).map_err(|e| format!("can't read {}: {e}", src.display()))?;
    refuse_library(dest)?;
    let full_src = fs::canonicalize(src).map_err(|e| format!("can't read {}: {e}", src.display()))?;
    if landing(dest).starts_with(&full_src) {
        return Err(format!("{} is inside {}: put the library somewhere else, so the notes stay as they are", dest.display(), src.display()));
    }
    let mut report = ImportReport { src: src.to_path_buf(), dest: dest.to_path_buf(), dry_run, ..ImportReport::default() };
    let mut vault = Vault { logseq: src.join("logseq/config.edn").is_file(), ..Vault::default() };
    walk(src, "", None, &mut vault, &mut report, progress);
    progress.notes.store(vault.notes.len(), Ordering::Relaxed);
    let mut attachments = std::mem::take(&mut vault.attachments);
    let pages = plan(&vault, &mut attachments, dest, &mut report, progress);
    report.pages = pages.len();
    (report.files_copied, report.not_markdown) = attachments.counts();
    progress.pages.store(pages.len(), Ordering::Relaxed);
    if dry_run {
        return Ok(report);
    }
    report.git_initialized = scaffold(dest, git)?.git_initialized;
    let dir = graph::pages_dir(dest);
    for (id, text) in &pages {
        write::save(&dir.join(format!("{id}.md")), text)?;
        Progress::add(&progress.written);
    }
    let files = crate::files::files_dir(dest);
    for (from, name) in attachments.copies() {
        fs::create_dir_all(&files).map_err(|e| format!("can't make {}: {e}", files.display()))?;
        fs::copy(from, files.join(name)).map_err(|e| format!("can't copy {}: {e}", from.display()))?;
    }
    Ok(report)
}

/// Where `path` really lands once its missing folders are made: resolved
/// from the working folder one part at a time, following each symlink that
/// exists before a `..` steps back from it (`link/missing/../..` steps back
/// from where `link` points), and taking parts that don't exist yet by name.
fn landing(path: &Path) -> PathBuf {
    let full = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir().map(|d| d.join(path)).unwrap_or_else(|_| path.to_path_buf()) };
    let mut out = PathBuf::new();
    for part in full.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(name) => {
                out.push(name);
                if let Ok(real) = fs::canonicalize(&out) {
                    out = real;
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Reads one folder of SRC into `vault`, sorted by name. A folder with no
/// notes anywhere under it is dropped again.
fn walk(dir: &Path, rel: &str, folder: Option<usize>, vault: &mut Vault, report: &mut ImportReport, progress: &Progress) {
    let mut entries: Vec<fs::DirEntry> = match fs::read_dir(dir) {
        Ok(entries) => entries.flatten().collect(),
        Err(_) => {
            report.skipped.entry("can't read".into()).or_default().push(format!("{rel}/"));
            return;
        }
    };
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let at = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let Ok(kind) = entry.file_type() else { continue };
        if name.starts_with('.') {
            report.hidden_folders += usize::from(kind.is_dir());
        } else if kind.is_symlink() {
            report.skipped.entry("a symlink".into()).or_default().push(at);
        } else if kind.is_dir() && rel.is_empty() && name == "logseq" && path.join("config.edn").is_file() {
            report.skipped.entry("Logseq's own folder".into()).or_default().push(format!("{at}/"));
        } else if kind.is_dir() {
            let (notes, folders, order) = (vault.notes.len(), vault.folders.len(), vault.order.len());
            vault.folders.push(Folder { name: name.clone(), parent: folder, note: None });
            vault.order.push(Item::Folder(folders));
            walk(&path, &at, Some(folders), vault, report, progress);
            if vault.notes.len() == notes {
                vault.folders.truncate(folders);
                vault.order.truncate(order);
            }
        } else if let Some(stem) = name.strip_suffix(".md").or_else(|| name.strip_suffix(".MD")) {
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                Err(_) => {
                    report.skipped.entry("can't read".into()).or_default().push(at);
                    continue;
                }
            };
            let Ok(text) = String::from_utf8(bytes) else {
                report.skipped.entry("not UTF-8".into()).or_default().push(at);
                continue;
            };
            let index = vault.notes.len();
            let note = read_note(&text, stem, &at[..at.len() - 3], folder, vault.logseq, report);
            vault.notes.push(note);
            Progress::add(&progress.read);
            match folder {
                Some(f) if vault.folders[f].name == stem && vault.folders[f].note.is_none() => vault.folders[f].note = Some(index),
                _ => vault.order.push(Item::Note(index)),
            }
        } else {
            vault.attachments.add(at, path);
        }
    }
}

/// A note's title, subjects and text, from its frontmatter and file name.
fn read_note(text: &str, stem: &str, rel: &str, folder: Option<usize>, logseq_graph: bool, report: &mut ImportReport) -> Note {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");
    let (mut fields, mut body) = match text.strip_prefix("---\n---\n") {
        Some(body) => (Vec::new(), body.to_string()),
        None => write::fields(&text).unwrap_or_else(|| (Vec::new(), text.clone())),
    };
    // Logseq writes a page's properties as its first lines, `key:: value`;
    // its tags split at commas only, since one tag may be several words.
    // Elsewhere (Obsidian's `Status:: draft`) such lines are the note's text.
    let logseq = logseq_graph && fields.is_empty() && !text.starts_with("---\n");
    if logseq {
        let (props, rest) = logseq_properties(&body);
        fields = props;
        body = rest;
    }
    let (mut title, mut subjects) = (String::new(), Vec::new());
    for (key, items) in fields {
        match key.as_str() {
            "title" => title = write::clean_title(items.first().map(String::as_str).unwrap_or("")),
            "tags" | "tag" => {
                let split = |c: char| c == ',' || (!logseq && c.is_whitespace());
                for word in items.iter().flat_map(|i| i.split(split)) {
                    let word = word.trim().trim_start_matches('#').trim_start_matches("[[").trim_end_matches("]]");
                    let slug = graph::slugify(word);
                    if !slug.is_empty() && !subjects.contains(&slug) {
                        subjects.push(slug);
                    }
                }
            }
            _ => *report.keys_dropped.entry(key).or_default() += 1,
        }
    }
    if title.is_empty() {
        title = write::clean_title(stem);
    }
    if title.is_empty() {
        title = "Untitled".into();
    }
    Note { rel: rel.to_string(), title, subjects, body, folder }
}

/// A Logseq page's properties (its first lines, `key:: value`, keys
/// lowercased) and the text after them, blank lines trimmed.
fn logseq_properties(body: &str) -> (Vec<(String, Vec<String>)>, String) {
    let (mut props, mut rest) = (Vec::new(), body);
    while !rest.is_empty() {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        let Some((key, value)) = line.split_once("::") else { break };
        if key.is_empty() || !key.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') || !(value.is_empty() || value.starts_with(' ')) {
            break;
        }
        props.push((key.to_lowercase(), vec![value.trim().to_string()]));
        rest = after;
    }
    if props.is_empty() {
        return (props, body.to_string());
    }
    (props, rest.trim_start_matches('\n').to_string())
}

/// Each page's id and text. Ids come first, in the order found; then each
/// note's links are matched and written.
fn plan(vault: &Vault, attachments: &mut Attachments, dest: &Path, report: &mut ImportReport, progress: &Progress) -> Vec<(String, String)> {
    // The pages as Delve will load them, to give ids and names as it reads them.
    let mut graph = Graph::default();
    let mut home = Thought::blank("home", "Home", Kind::Thought, None);
    home.home = true;
    graph.thoughts.insert("home".into(), home);
    graph.thoughts.insert("getting-started".into(), Thought::blank("getting-started", "Getting started", Kind::Thought, None));
    let (mut note_id, mut folder_id) = (vec![String::new(); vault.notes.len()], vec![String::new(); vault.folders.len()]);
    for item in &vault.order {
        let title = match *item {
            Item::Note(n) => &vault.notes[n].title,
            Item::Folder(f) => vault.folders[f].note.map(|n| &vault.notes[n].title).unwrap_or(&vault.folders[f].name),
        };
        let id = write::new_id(dest, &graph, title);
        graph.thoughts.insert(id.clone(), Thought::blank(&id, title, Kind::Thought, None));
        match *item {
            Item::Note(n) => note_id[n] = id,
            Item::Folder(f) => {
                if let Some(n) = vault.folders[f].note {
                    note_id[n] = id.clone();
                }
                folder_id[f] = id;
            }
        }
    }
    report.notes = vault.notes.len();
    report.folders = vault.folders.len();
    report.folder_notes = vault.folders.iter().filter(|f| f.note.is_some()).count();
    let parent_of = |folder: Option<usize>| folder.map(|f| folder_id[f].clone()).unwrap_or_else(|| "home".to_string());
    // Pages already linked (a page and its parent), so a link adds no jump.
    let mut linked: BTreeSet<(String, String)> = BTreeSet::new();
    let pair = |a: &str, b: &str| if a < b { (a.to_string(), b.to_string()) } else { (b.to_string(), a.to_string()) };
    for (n, note) in vault.notes.iter().enumerate() {
        linked.insert(pair(&note_id[n], &parent_of(note.folder)));
    }
    for (f, folder) in vault.folders.iter().enumerate() {
        linked.insert(pair(&folder_id[f], &parent_of(folder.parent)));
    }
    let mut missing: Vec<String> = Vec::new();
    let mut pages = Vec::new();
    for item in &vault.order {
        let (id, parent, note) = match *item {
            Item::Note(n) => (&note_id[n], parent_of(vault.notes[n].folder), Some(&vault.notes[n])),
            Item::Folder(f) => (&folder_id[f], parent_of(vault.folders[f].parent), vault.folders[f].note.map(|n| &vault.notes[n])),
        };
        let mut doc = write::Doc { fields: Vec::new(), body: String::new() };
        doc.set_value("title", Some(&graph.thoughts[id].title));
        if let Some(note) = note {
            let mut found = Found { vault, note_id: &note_id, graph: &graph, attachments: &mut *attachments };
            let (body, jumps) = relink(note, id, &mut found, &mut linked, &mut missing, report);
            if !note.subjects.is_empty() {
                doc.put("subjects", vec![format!("subjects: [{}]", note.subjects.join(", "))]);
            }
            for jump in &jumps {
                doc.push_item("jumps", jump);
            }
            report.links_made += jumps.len();
            Progress::add(&progress.linked);
            let body = body.trim_end();
            doc.body = if body.is_empty() { String::new() } else { format!("{body}\n") };
        }
        doc.push_item("parents", &parent);
        pages.push((id.clone(), doc.render()));
    }
    report.links_missing = missing;
    pages
}

/// What a note's links and embeds are matched against.
struct Found<'a> {
    vault: &'a Vault,
    note_id: &'a [String],
    graph: &'a Graph,
    attachments: &'a mut Attachments,
}

/// The note's text with each `[[...]]` to a note written as Delve reads it
/// and each `![[...]]` to a file in the vault naming its copy in `files/`,
/// and the pages it should jump to (not itself, nor one already linked).
fn relink(note: &Note, id: &str, found: &mut Found, linked: &mut BTreeSet<(String, String)>, missing: &mut Vec<String>, report: &mut ImportReport) -> (String, Vec<String>) {
    let Found { vault, note_id, graph, attachments } = found;
    let body = note.body.as_str();
    let (mut out, mut last, mut jumps) = (String::new(), 0, Vec::new());
    let mut all: Vec<(wiki::Mention, bool)> = wiki::mentions(body).into_iter().map(|m| (m, false)).chain(wiki::embeds(body).into_iter().map(|e| (e, true))).collect();
    all.sort_by_key(|(m, _)| m.range.start);
    for (mention, embed) in all {
        if embed {
            // `![[a.png|300]]` (in a table `a.png\|300`) and `![[a.pdf#page=3]]`
            // name a.png and a.pdf.
            let whole = mention.name.as_str();
            let name = whole.split('|').next().unwrap_or(whole);
            let name = name.strip_suffix('\\').unwrap_or(name);
            let name = name.split('#').next().unwrap_or(name).trim();
            if let Some(flat) = attachments.find(name, &note.rel).and_then(|i| attachments.name_for(i)) {
                report.embeds_plain += usize::from(name != whole);
                out.push_str(&body[last..mention.range.start]);
                out.push_str(&format!("![[{flat}]]"));
                last = mention.range.end;
                continue;
            }
            // An embed naming no file stays, as inline code, which scan passes.
            report.embeds += 1;
            out.push_str(&body[last..mention.range.start]);
            out.push_str(&format!("`{}`", &body[mention.range.clone()]));
            last = mention.range.end;
            continue;
        }
        // In a Markdown table the `|` is written `\|`.
        let (target, shown) = match mention.name.split_once('|') {
            Some((target, _)) => (target.strip_suffix('\\').unwrap_or(target), true),
            None => (mention.name.as_str(), false),
        };
        let (name, heading) = match target.split_once('#') {
            Some((name, _)) => (name.trim(), true),
            None => (target.trim(), false),
        };
        if name.is_empty() {
            // `[[#Heading]]`, a heading on this page: scan names it, so list it.
            let target = target.trim();
            if !missing.iter().any(|m| m == target) {
                missing.push(target.to_string());
            }
            continue;
        }
        let Some(n) = find(vault, name) else {
            if !missing.iter().any(|m| m == name) {
                missing.push(name.to_string());
            }
            continue;
        };
        let to = &note_id[n];
        report.shown_dropped += usize::from(shown);
        report.headings_dropped += usize::from(heading);
        // As written when Delve reads it as this page, else its title or id.
        let written = match wiki::resolve(graph, name) {
            Some(t) if &t.id == to => name.to_string(),
            _ => wiki::name_for(graph, to, &graph.thoughts[to].title),
        };
        out.push_str(&body[last..mention.range.start]);
        out.push_str(&format!("[[{written}]]"));
        last = mention.range.end;
        let key = if id < to.as_str() { (id.to_string(), to.clone()) } else { (to.clone(), id.to_string()) };
        if to != id && linked.insert(key) {
            jumps.push(to.clone());
        }
    }
    out.push_str(&body[last..]);
    (out, jumps)
}

/// The note a link names, as Obsidian finds it: by path (`Folder/Note`),
/// else by file name, the shallowest first; else by its title.
fn find(vault: &Vault, name: &str) -> Option<usize> {
    let name = name.trim_start_matches("./").trim_start_matches('/');
    let name = name.strip_suffix(".md").unwrap_or(name).to_lowercase();
    let tail = format!("/{name}");
    let by_path = vault
        .notes
        .iter()
        .enumerate()
        .filter(|(_, note)| {
            let rel = note.rel.to_lowercase();
            rel == name || rel.ends_with(&tail)
        })
        .min_by_key(|(_, note)| (note.rel.matches('/').count(), note.rel.clone()))
        .map(|(n, _)| n);
    by_path.or_else(|| vault.notes.iter().position(|note| note.title.to_lowercase() == name))
}

#[cfg(test)]
mod tests;
