//! Safe, offline snapshot loading for one finished run: only regular files
//! inside the validated run folder (`request.json`, `written.log`, `report.jsonl`,
//! and `after/<id>.md` bounded by `written.log`, plus `before/<id>.md` and its
//! markers for the claim changes report). Never follows symlinks, loads
//! plugins, opens sources, polls agents or reads live pages.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::agents::{self, RunMode};
use crate::graph::{self, Graph};
use crate::report::{self, How, Line};

const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct ValidatedRun {
    pub id: String,
    pub dir: PathBuf,
    pub mode: RunMode,
    pub request: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileStatus { Ok, Missing, Unsafe(String), Unreadable(String) }

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ReportStatus { Present { read_lines: usize, skipped_lines: usize }, Missing, Unsafe(String), Unreadable(String) }

#[derive(Debug)]
pub(crate) struct Snapshot {
    pub run: ValidatedRun,
    pub graph: Graph,
    pub recorded_ids: Vec<String>,
    pub loaded_ids: Vec<String>,
    pub written_log: FileStatus,
    pub after_dir: FileStatus,
    pub report_status: ReportStatus,
    pub missing_copies: Vec<String>,
    pub skipped_copies: Vec<(String, String)>,
    pub malformed_copies: Vec<(String, String)>,
    pub malformed_log_entries: Vec<String>,
    pub reads_by_page: BTreeMap<String, Vec<(usize, How)>>,
}

impl Snapshot {
    pub(crate) fn copy_issue(&self, id: &str) -> Option<String> {
        if self.missing_copies.iter().any(|m| m == id) {
            return Some("missing copy in after/".into());
        }
        if let Some((_, why)) = self.skipped_copies.iter().find(|(k, _)| k == id) {
            return Some(format!("skipped copy ({why})"));
        }
        self.malformed_copies.iter().find(|(k, _)| k == id).map(|(_, why)| format!("malformed copy ({why})"))
    }
}

fn valid_id_segment(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('.') && !s.contains(['/', '\\']) && !s.contains("..")
        && !s.chars().any(|c| c.is_control() || super::is_unsafe_format_char(c))
}

/// Reads a regular file without following symlinks, bounded by `MAX_FILE_BYTES`.
fn read_regular_file(path: &Path) -> Result<String, FileStatus> {
    let meta = fs::symlink_metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { FileStatus::Missing } else { FileStatus::Unreadable(e.to_string()) }
    })?;
    if meta.file_type().is_symlink() { return Err(FileStatus::Unsafe("symlink (not followed)".into())); }
    if !meta.file_type().is_file() { return Err(FileStatus::Unsafe("not a regular file".into())); }
    if meta.len() > MAX_FILE_BYTES { return Err(FileStatus::Unsafe(format!("exceeds {MAX_FILE_BYTES} byte limit"))); }
    let file = File::open(path).map_err(|e| FileStatus::Unreadable(e.to_string()))?;
    let opened = file.metadata().map_err(|e| FileStatus::Unreadable(e.to_string()))?;
    if !opened.file_type().is_file() { return Err(FileStatus::Unsafe("not a regular file".into())); }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (meta.dev(), meta.ino()) != (opened.dev(), opened.ino()) {
            return Err(FileStatus::Unsafe("file changed during open".into()));
        }
    }
    let mut bytes = Vec::with_capacity(opened.len().min(MAX_FILE_BYTES) as usize);
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes).map_err(|e| FileStatus::Unreadable(e.to_string()))?;
    if bytes.len() as u64 > MAX_FILE_BYTES { return Err(FileStatus::Unsafe(format!("exceeds {MAX_FILE_BYTES} byte limit"))); }
    String::from_utf8(bytes).map_err(|_| FileStatus::Unreadable("invalid UTF-8".into()))
}

fn file_err(run: &str, what: &str, status: FileStatus) -> String {
    match status {
        FileStatus::Missing => format!("there's no run '{run}' (missing {what})"),
        FileStatus::Unsafe(why) => format!("run '{run}' has an unsafe {what}: {why}"),
        FileStatus::Unreadable(why) => format!("can't read run '{run}' {what}: {why}"),
        FileStatus::Ok => unreachable!(),
    }
}

/// Validates that `run` is a safe, finished run folder explicitly tied to `library`.
pub(crate) fn validate_finished_run(agents_root: &Path, library: &Path, run: &str) -> Result<ValidatedRun, String> {
    if !valid_id_segment(run) {
        return Err("invalid run id (they're named like 1764170000)".into());
    }
    let dir = agents_root.join(run);
    let meta = fs::symlink_metadata(&dir).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { format!("there's no run '{run}'") } else { format!("can't inspect run '{run}': {e}") }
    })?;
    if meta.file_type().is_symlink() { return Err(format!("run '{run}' is a symlink; refusing to follow it")); }
    if !meta.file_type().is_dir() { return Err(format!("'{run}' is not a run folder")); }

    let req_text = read_regular_file(&dir.join("request.json")).map_err(|s| file_err(run, "request.json", s))?;
    let json: Value = serde_json::from_str(&req_text).map_err(|e| format!("run '{run}' has malformed request.json: {e}"))?;
    let obj = json.as_object().ok_or_else(|| format!("run '{run}' request.json must be a JSON object"))?;
    if obj.get("mode").is_some_and(|m| !m.as_str().is_some_and(|w| matches!(w, "free" | "expand" | "ask" | "garden" | "hunt"))) {
        return Err(format!("run '{run}' has an unsupported or invalid mode in request.json"));
    }
    if obj.get("started").is_some_and(|s| s.as_u64().is_none()) {
        return Err(format!("run '{run}' has an invalid 'started' timestamp in request.json"));
    }
    let research = obj.get("research").and_then(Value::as_str).filter(|s| !s.trim().is_empty())
        .ok_or_else(|| format!("run '{run}' has no explicit library identity in request.json"))?;
    if !agents::same_library(Path::new(research), library, fs::canonicalize(library).ok().as_deref()) {
        return Err(format!("run '{run}' worked on another library"));
    }
    // Only completion markers count here. A live-process check would open the run's pid file.
    let exit_code = match read_regular_file(&dir.join("exit")) {
        Ok(text) => Some(text.trim().parse::<u8>().map_err(|_| format!("run '{run}' has a malformed exit marker"))?),
        Err(FileStatus::Missing) => None,
        Err(s) => return Err(file_err(run, "exit marker", s)),
    };
    let stopped = match fs::symlink_metadata(dir.join("stopped")) {
        Ok(m) if m.file_type().is_symlink() || !m.file_type().is_file() => return Err(format!("run '{run}' has an invalid stopped marker")),
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(format!("can't inspect run '{run}' stopped marker: {e}")),
    };
    let status = match (exit_code, stopped) {
        (Some(code), false) => format!("exit {code}"),
        (Some(code), true) => format!("exit {code}, stopped marker"),
        (None, true) => "stopped marker".into(),
        (None, false) => return Err(format!("can't verify completion of run '{run}' (no exit status or stopped marker available)")),
    };
    let request = obj.get("request").and_then(Value::as_str).unwrap_or("").to_string();
    Ok(ValidatedRun { id: run.to_string(), dir, mode: RunMode::from_meta(&json), request, status })
}

fn parse_written_log(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut ids, mut seen, mut malformed) = (Vec::new(), BTreeSet::new(), Vec::new());
    for line in text.lines() {
        let Some((kind, raw)) = line.split_once('\t') else { continue };
        let raw = raw.trim();
        let candidate = match kind {
            "added" => Some(raw),
            "wrote" => {
                let p = Path::new(raw);
                if p.components().any(|c| matches!(c, Component::ParentDir)) {
                    malformed.push(raw.to_string());
                    continue;
                }
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else { malformed.push(raw.to_string()); continue };
                name.strip_suffix(".md")
            }
            _ => None,
        };
        let Some(id) = candidate.filter(|id| !id.eq_ignore_ascii_case("readme")) else { continue };
        if valid_id_segment(id) {
            if seen.insert(id.to_string()) { ids.push(id.to_string()); }
        } else {
            malformed.push(id.to_string());
        }
    }
    (ids, malformed)
}

fn dir_status(path: &Path) -> FileStatus {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => FileStatus::Unsafe("symlink (not followed)".into()),
        Ok(m) if m.file_type().is_dir() => FileStatus::Ok,
        Ok(_) => FileStatus::Unsafe("not a directory".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => FileStatus::Missing,
        Err(e) => FileStatus::Unreadable(e.to_string()),
    }
}

/// A page's first copy in `before/` (`agents::keep_copies`).
#[derive(Debug)]
pub(crate) enum Before { Copy(String), New, Gap, Unavailable(String) }

/// A `before/NAME.new` or `.gap` marker: present only as a regular file.
fn marker(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => Ok(true),
        Ok(_) => Err("is not a regular file".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

/// The first copies in `before/` of the pages `written.log` names, with
/// their markers. Never follows a link; reads nothing else in the folder.
pub(crate) fn load_before(run_dir: &Path, ids: &[String]) -> (FileStatus, BTreeMap<String, Before>) {
    let before = run_dir.join("before");
    let status = dir_status(&before);
    let entry = |id: &str| -> Before {
        for (suffix, found) in [("gap", Before::Gap), ("new", Before::New)] {
            match marker(&before.join(format!("{id}.md.{suffix}"))) {
                Ok(true) => return found,
                Ok(false) => {}
                Err(why) => return Before::Unavailable(format!("before/ .{suffix} marker {why}")),
            }
        }
        match read_regular_file(&before.join(format!("{id}.md"))) {
            Ok(text) => Before::Copy(text),
            Err(FileStatus::Missing) => Before::Unavailable("before copy missing".into()),
            Err(FileStatus::Unsafe(why)) => Before::Unavailable(format!("before copy unsafe: {why}")),
            Err(FileStatus::Unreadable(why)) => Before::Unavailable(format!("before copy unreadable: {why}")),
            Err(FileStatus::Ok) => unreachable!(),
        }
    };
    let copies = ids.iter().map(|id| {
        let first = match &status {
            FileStatus::Ok => entry(id),
            FileStatus::Missing => Before::Unavailable("before copy missing (no before/ folder)".into()),
            FileStatus::Unsafe(why) | FileStatus::Unreadable(why) => Before::Unavailable(format!("before/ folder unusable: {why}")),
        };
        (id.clone(), first)
    }).collect();
    (status, copies)
}

/// Loads the bounded in-memory snapshot for a validated finished run.
pub(crate) fn load_snapshot(run: ValidatedRun) -> Snapshot {
    let (written_log, recorded_ids, malformed_log_entries) = match read_regular_file(&run.dir.join("written.log")) {
        Ok(text) => { let (ids, bad) = parse_written_log(&text); (FileStatus::Ok, ids, bad) }
        Err(status) => (status, Vec::new(), Vec::new()),
    };
    let after_path = run.dir.join("after");
    let after_dir = dir_status(&after_path);
    let (mut loaded_pages, mut missing_copies, mut skipped_copies, mut malformed_copies) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for id in &recorded_ids {
        match &after_dir {
            FileStatus::Missing => missing_copies.push(id.clone()),
            FileStatus::Unsafe(why) => skipped_copies.push((id.clone(), format!("after/ {why}"))),
            FileStatus::Unreadable(why) => skipped_copies.push((id.clone(), format!("after/ unreadable: {why}"))),
            FileStatus::Ok => match read_regular_file(&after_path.join(format!("{id}.md"))) {
                Ok(text) => loaded_pages.push((id.clone(), text)),
                Err(FileStatus::Missing) => missing_copies.push(id.clone()),
                Err(FileStatus::Unsafe(why)) => skipped_copies.push((id.clone(), why)),
                Err(FileStatus::Unreadable(why)) => malformed_copies.push((id.clone(), why)),
                Err(FileStatus::Ok) => unreachable!(),
            },
        }
    }
    let graph = graph::load_pages(&loaded_pages);
    let mut loaded_ids = Vec::new();
    for (id, _) in &loaded_pages {
        if graph.thoughts.contains_key(id) {
            loaded_ids.push(id.clone());
        } else {
            let why = graph.problems.iter().find(|p| p.starts_with(&format!("after/{id}.md"))).cloned().unwrap_or_else(|| "could not parse page frontmatter".into());
            malformed_copies.push((id.clone(), why));
        }
    }
    let mut reads_by_page: BTreeMap<String, Vec<(usize, How)>> = BTreeMap::new();
    let report_status = match read_regular_file(&run.dir.join(report::FILE)) {
        Ok(text) => {
            let (mut read_lines, mut skipped_lines) = (0usize, 0usize);
            for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
                match serde_json::from_str::<Value>(line).ok().and_then(|v| Line::from_json(&v)) {
                    Some(Line::Read { id, source, how }) => { read_lines += 1; reads_by_page.entry(id).or_default().push((source, how)); }
                    Some(_) => {}
                    None => skipped_lines += 1,
                }
            }
            ReportStatus::Present { read_lines, skipped_lines }
        }
        Err(FileStatus::Missing) => ReportStatus::Missing,
        Err(FileStatus::Unsafe(why)) => ReportStatus::Unsafe(why),
        Err(FileStatus::Unreadable(why)) => ReportStatus::Unreadable(why),
        Err(FileStatus::Ok) => unreachable!(),
    };
    Snapshot { run, graph, recorded_ids, loaded_ids, written_log, after_dir, report_status, missing_copies, skipped_copies, malformed_copies, malformed_log_entries, reads_by_page }
}
