//! What a hunt run (`RunMode::Hunt`) may write (step 7.7c-1): its hunch,
//! up to `HUNT_NEW_PAGES` new child pages under that hunch, and later edits
//! to those new pages. Every writing command (`delve page`, single commands,
//! `files add`) goes through these checks before anything is logged.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{written_log, HUNT_NEW_PAGES};
use crate::graph::{self, Kind, What};
use crate::page::Call;
use crate::write::{self, Change, Role};

/// The scope of an active hunt run, read from its `request.json` and
/// `written.log`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunt {
    focus: String,
    own: Vec<String>,
    run_dir: PathBuf,
}

const FOLLOWUP_HINT: &str = "a hunt may only update its hunch (kind to claim/hunch, label, sources, cites, links to its own new pages, and text added below) and up to 5 new child pages under it; put anything else in a followup";

/// Validates the run's `request.json` when `log` (`$DELVE_AGENT_LOG`) is set.
/// Returns `Ok(Some(Hunt))` in a hunt run, `Ok(None)` outside a run or in a
/// valid non-hunt run (including legacy requests with no `mode`), and `Err`
/// when `request.json` is missing, unreadable, broken, or a hunt lacks a focus.
pub fn load(log: Option<&Path>) -> Result<Option<Hunt>, String> {
    let Some(log) = log else { return Ok(None) };
    let dir = log.parent().ok_or_else(|| "this run's log path has no folder; refusing to write without request.json".to_string())?;
    let req = dir.join("request.json");
    let text = fs::read_to_string(&req).map_err(|e| format!("can't read this run's request.json ({}): {e}; refusing to write", req.display()))?;
    let meta: Value = serde_json::from_str(&text).map_err(|e| format!("this run's request.json is broken ({e}); refusing to write"))?;
    let Some(obj) = meta.as_object() else {
        return Err("this run's request.json must be a JSON object; refusing to write".into());
    };
    let mode = match obj.get("mode") {
        None => "free",
        Some(Value::String(word)) => word.as_str(),
        Some(_) => return Err("this run's request.json has a broken 'mode' field; refusing to write".into()),
    };
    match mode {
        "free" | "expand" | "ask" | "garden" => Ok(None),
        "hunt" => {
            let focus = obj
                .get("focus")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "a hunt run's request.json must name its hunch in 'focus'; refusing to write".to_string())?;
            Ok(Some(Hunt { focus: focus.to_string(), own: written_log(log).0, run_dir: dir.to_path_buf() }))
        }
        other => Err(format!("this run's request.json has unknown mode '{other}'; refusing to write")),
    }
}

/// Checks `delve files add` in a run: validates `request.json` for every run
/// and refuses `files add` in a hunt before copying or touching the trash list.
pub fn check_files_add(log: Option<&Path>) -> Result<(), String> {
    if load(log)?.is_some() {
        return Err("a hunt can't add files to files/ (it may list them with delve files); put files to add in a followup".into());
    }
    Ok(())
}

/// Validates `request.json` and refuses a user-only/disallowed library write
/// (such as `confirm --merge` or `home ID`) in a hunt run.
pub fn check_denied(log: Option<&Path>, what: &str) -> Result<(), String> {
    if load(log)?.is_some() {
        return Err(format!("a hunt can't run '{what}'; {FOLLOWUP_HINT}"));
    }
    Ok(())
}

impl Hunt {
    pub fn focus(&self) -> &str {
        &self.focus
    }

    pub fn is_hunch(&self, id: &str) -> bool {
        id == self.focus
    }

    pub fn is_own(&self, id: &str) -> bool {
        self.own.iter().any(|p| p == id)
    }

    pub fn in_scope(&self, id: &str) -> bool {
        self.is_hunch(id) || self.is_own(id)
    }

    pub fn own_count(&self) -> usize {
        self.own.len()
    }

    /// Records a page added during a multi-step `delve page` call.
    pub fn note_added(&mut self, id: &str) {
        if !self.is_own(id) {
            self.own.push(id.to_string());
        }
    }

    /// Checks whether `delve page`'s `id:` targets the hunch or an own new page.
    pub fn check_page_target(&self, id: &str) -> Result<(), String> {
        if !self.in_scope(id) {
            return Err(format!("a hunt can't change '{id}'; {FOLLOWUP_HINT}"));
        }
        Ok(())
    }

    /// Checks one writing command against this hunt's walls before it writes.
    pub fn check_call(&self, graph: &graph::Graph, call: &Call) -> Result<(), String> {
        let w = &call.words;
        match call.command.as_str() {
            "add" => {
                if self.own.len() >= HUNT_NEW_PAGES {
                    return Err(format!("This hunt has made {HUNT_NEW_PAGES} new pages, the most a hunt may make. Update the hunch or one of this hunt's own pages instead, or put what's left in a followup."));
                }
                match &call.link {
                    Some((Role::Child, parent)) if parent == &self.focus => Ok(()),
                    _ => Err(format!("in a hunt, every new page must be a child of the hunch ('{}', with --child-of / child-of:); put anything else in a followup", self.focus)),
                }
            }
            "looked" => Ok(()),
            "merge" => Err(format!("a hunt can't propose merges; {FOLLOWUP_HINT}")),
            "confirm" => Err("a hunt never confirms a label or merge: labels wait for review".into()),
            "accept" => Err("accepting is user-only: open Delve, select it, Ctrl+Enter".into()),
            "archive" => Err("archiving is user-only: open Delve, go to it, press Delete twice".into()),
            "body" => {
                let id = w[0].as_str();
                self.check_page_target(id)?;
                let body = call.text.as_deref().unwrap_or("");
                if self.is_hunch(id) {
                    check_hunch_body(graph, id, body)?;
                }
                for target in write::body_jumps(graph, id, body) {
                    self.check_pair(id, &target, "add a jump")?;
                }
                Ok(())
            }
            "source" => self.check_page_target(&w[0]),
            "kind" => {
                let id = w[0].as_str();
                self.check_page_target(id)?;
                if self.is_hunch(id) && !matches!(What::parse(&w[1]), Some(What::Claim | What::Hunch)) {
                    return Err(format!("on the hunch, a hunt may only change kind to claim or back to hunch (not '{}'); put other changes in a followup", w[1]));
                }
                Ok(())
            }
            "label" if w.len() == 2 => self.check_page_target(&w[0]),
            "label" => self.check_pair(&w[0], &w[1], "label a link"),
            "cite" => {
                let (id, other) = (w[0].as_str(), w[1].as_str());
                self.check_page_target(id)?;
                if self.is_own(id) && !self.in_scope(other) {
                    return Err(format!("a hunt can't cite a link to '{other}' from a new page; {FOLLOWUP_HINT}"));
                }
                Ok(())
            }
            "link" => {
                let at = w[0].as_str();
                let Some((role, other)) = &call.link else { return Ok(()) };
                self.check_pair(at, other, "link")?;
                let adds_hunch_parent = (self.is_hunch(at) && *role == Role::Child) || (self.is_hunch(other) && *role == Role::Parent);
                if adds_hunch_parent {
                    return Err(format!("a hunt can't change the hunch's parents; new pages sit under '{}' as children, and anything else goes in a followup", self.focus));
                }
                Ok(())
            }
            "unlink" => {
                self.check_pair(&w[0], &w[1], "unlink")?;
                if self.is_hunch(&w[0]) || self.is_hunch(&w[1]) {
                    return Err(format!("a hunt keeps its new pages under the hunch; {FOLLOWUP_HINT}"));
                }
                Ok(())
            }
            "stance" => self.check_pair(&w[0], &w[1], "set a stance"),
            "rename" => {
                let id = w[0].as_str();
                if self.is_hunch(id) {
                    return Err(format!("a hunt can't rename the hunch; {FOLLOWUP_HINT}"));
                }
                self.check_page_target(id)?;
                self.check_rename_safe(graph, id, &w[1])
            }
            cmd @ ("question" | "subject" | "when" | "where" | "stops" | "settles" | "aka") => {
                let id = w[0].as_str();
                if self.is_hunch(id) {
                    return Err(format!("a hunt can't change '{cmd}' on the hunch; {FOLLOWUP_HINT}"));
                }
                self.check_page_target(id)
            }
            other => Err(format!("a hunt can't run '{other}'; {FOLLOWUP_HINT}")),
        }
    }

    /// Defense-in-depth check on a produced `Change` (in `delve page`'s scratch
    /// copy): every touched file must be in scope, and the hunch's protected
    /// fields, parents, existing sources and text must stay intact.
    pub fn check_change(&self, change: &Change, added: Option<&str>) -> Result<(), String> {
        for (path, before, after) in change.files() {
            let id = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let allowed = self.in_scope(&id) || added.is_some_and(|a| a == id);
            if !allowed {
                return Err(format!("a hunt can't change '{id}'; {FOLLOWUP_HINT}"));
            }
            if self.outside_links(before.as_deref())? != self.outside_links(after.as_deref())? {
                return Err(format!("a hunt can't change links to other pages; {FOLLOWUP_HINT}"));
            }
            if self.is_hunch(&id) {
                if let (Some(before), Some(after)) = (before.as_deref(), after.as_deref()) {
                    check_hunch_diff(before, after)?;
                }
            }
        }
        Ok(())
    }

    // A cite may change the numbers on an existing link. Its target and
    // direction must stay the same, even when a step creates links indirectly.
    fn outside_links(&self, text: Option<&str>) -> Result<Vec<(String, String)>, String> {
        let Some(text) = text else { return Ok(Vec::new()) };
        let (fields, _) = write::fields(text).ok_or("can't check the page's links during a hunt")?;
        let mut links = Vec::new();
        for (key, items) in fields {
            if matches!(key.as_str(), "parents" | "children" | "jumps") {
                for id in items.iter().map(|s| write::link_id(s)).filter(|id| !self.in_scope(id)) {
                    links.push((key.clone(), id.to_string()));
                }
            }
        }
        Ok(links)
    }

    /// Records `delve looked "TEXT"` on this hunt's hunch,
    /// checking hunt walls, run snapshots, conflict/gap rules, and implicit
    /// `[[links]]` before anything is written.
    pub(crate) fn record_looked(&self, graph: &graph::Graph, raw_text: &str) -> Result<Change, String> {
        let clean = write::clean_title(raw_text);
        if clean.is_empty() {
            return Err("looked needs non-empty text saying what you checked".into());
        }
        let focus = self.focus.as_str();
        let thought = graph.get(focus).ok_or_else(|| format!("there's no page '{focus}' for this hunt"))?;
        if thought.kind != Kind::Thought {
            return Err(format!("\"{}\" isn't a writable thought page", thought.title));
        }
        if thought.long && write::by_agent() {
            return Err(format!("\"{}\" is a long page; agents can link to it but never change it", thought.title));
        }
        if thought.what != What::Hunch {
            let now_kind = match thought.what {
                What::Thing => "plain page",
                other => other.word(),
            };
            return Err(format!("`delve looked` only works on a hunch: \"{}\" is now a {now_kind}", thought.title));
        }
        let path = thought.path.as_ref().ok_or_else(|| format!("\"{}\" has no file", thought.title))?;
        let current_file = fs::read_to_string(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
        let (_, now_body) = write::fields(&current_file).ok_or("can't check the hunch's frontmatter")?;

        let date = crate::clock::local_day_words(crate::clock::wall());
        let line = format!("Looked {date}: {clean}");
        let new_body = self.next_looked_body(&current_file, &now_body, &line)?;

        for target in write::body_jumps(graph, focus, &new_body) {
            self.check_pair(focus, &target, "add a jump")?;
        }
        // Only this paragraph may change. Keep any text below it verbatim
        // and refuse if the page changed since we checked the run's copy.
        write::write_body_exact(graph, focus, &new_body, Some(&current_file)).map_err(|error| match error {
            write::BodyError::ChangedOnDisk => "the hunch changed while recording this search".into(),
            write::BodyError::Failed(why) => why,
        })
    }

    fn next_looked_body(&self, current_file: &str, now_body: &str, line: &str) -> Result<String, String> {
        let name = format!("{}.md", self.focus);
        let before_path = self.run_dir.join("before").join(&name);
        let after_path = self.run_dir.join("after").join(&name);
        let gap_path = self.run_dir.join("before").join(format!("{name}.gap"));
        let new_path = self.run_dir.join("before").join(format!("{name}.new"));

        if gap_path.exists() {
            return Err("someone else edited this hunch during the hunt (.gap); refusing to update its Looked note so their edit isn't overwritten".into());
        }
        if new_path.exists() {
            return Err("the run's snapshot marks this hunch as new; refusing to update its Looked note".into());
        }
        let has_before = before_path.exists();
        let has_after = after_path.exists();
        if !has_before && !has_after {
            return Ok(append_looked_paragraph(now_body, line));
        }
        if !has_before || !has_after {
            return Err("this run's before/after snapshots for the hunch are incomplete; refusing to update its Looked note".into());
        }
        let before_file = fs::read_to_string(&before_path).map_err(|e| format!("can't read this run's earlier copy of the hunch: {e}"))?;
        let after_file = fs::read_to_string(&after_path).map_err(|e| format!("can't read this run's last copy of the hunch: {e}"))?;
        if current_file != after_file {
            return Err("this hunch changed outside the hunt since this run's last write; refusing to update its Looked note".into());
        }
        let (_, orig_body) = write::fields(&before_file).ok_or("can't read this run's original hunch text")?;
        let cut = suffix_start(&orig_body, now_body).ok_or("this hunch's earlier text changed; refusing to update its Looked note")?;

        let mut candidates: Vec<(usize, usize)> = Vec::new();
        for (start, end, text) in paragraphs(now_body) {
            if end <= cut {
                continue;
            }
            if start < cut {
                if now_body[cut..end].lines().any(|l| parse_looked(l.trim_end_matches('\r')).is_some()) {
                    return Err("ambiguous Looked line attached to earlier text; refusing to replace without writing".into());
                }
                continue;
            }
            if parse_looked(text).is_some() {
                candidates.push((start, end));
            } else if text.lines().any(|l| parse_looked(l.trim_end_matches('\r')).is_some()) {
                return Err("ambiguous multi-line paragraph containing a Looked line; refusing to replace without writing".into());
            }
        }
        match candidates.as_slice() {
            [] => Ok(append_looked_paragraph(now_body, line)),
            [(start, end)] => Ok(format!("{}{line}{}", &now_body[..*start], &now_body[*end..])),
            _ => Err("ambiguous: this run added more than one Looked paragraph on the hunch; refusing to replace without writing".into()),
        }
    }

    fn check_pair(&self, a: &str, b: &str, action: &str) -> Result<(), String> {
        if !self.in_scope(a) || !self.in_scope(b) {
            let outside = if !self.in_scope(a) { a } else { b };
            return Err(format!("a hunt can't {action} with '{outside}'; {FOLLOWUP_HINT}"));
        }
        Ok(())
    }

    /// Refuses renaming an own page if `write::rename` would rewrite
    /// `[[Old title]]` in any page outside `self.own` (including the hunch).
    fn check_rename_safe(&self, graph: &graph::Graph, id: &str, new_title: &str) -> Result<(), String> {
        let Some(old) = graph.get(id).map(|t| t.title.as_str()) else { return Ok(()) };
        let clean = write::clean_title(new_title);
        if clean.is_empty() {
            return Ok(());
        }
        for other in graph.thoughts.values().filter(|t| t.kind == Kind::Thought && t.id != id && !self.is_own(&t.id)) {
            let Some(path) = &other.path else { continue };
            let Ok(text) = fs::read_to_string(path) else { continue };
            let Some(start) = write::body_start(&text) else { continue };
            if crate::wiki::rename_in(graph, &text[start..], id, old, &clean).is_some() {
                return Err(format!("renaming '{id}' would rewrite links in '{}', which a hunt can't change; put that in a followup", other.id));
            }
        }
        Ok(())
    }
}

fn check_hunch_body(graph: &graph::Graph, id: &str, new_body: &str) -> Result<(), String> {
    let path = graph.get(id).and_then(|t| t.path.as_ref()).ok_or("can't find the hunch to check its text")?;
    let text = fs::read_to_string(path).map_err(|e| format!("can't read the hunch to check its text: {e}"))?;
    let (_, old_body) = write::fields(&text).ok_or("can't check the hunch's original text")?;
    if !preserves_body(&old_body, new_body) {
        return Err("a hunt keeps the hunch's existing text whole: start the new body with what's already there and add below it (put other changes in a followup)".into());
    }
    Ok(())
}

fn check_hunch_diff(before: &str, after: &str) -> Result<(), String> {
    let (Some((old_f, old_body)), Some((new_f, new_body))) = (write::fields(before), write::fields(after)) else {
        return Ok(());
    };
    if !preserves_body(&old_body, &new_body) {
        return Err("a hunt keeps the hunch's existing text whole: start the new body with what's already there and add below it (put other changes in a followup)".into());
    }
    fn field_items<'a>(fields: &'a write::Fields, key: &str) -> &'a [String] {
        fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_slice()).unwrap_or(&[])
    }
    for key in ["title", "settles", "when", "where", "stops", "subjects", "aka"] {
        if field_items(&old_f, key) != field_items(&new_f, key) {
            return Err(format!("a hunt can't change '{key}' on the hunch; {FOLLOWUP_HINT}"));
        }
    }
    fn parent_ids(fields: &write::Fields) -> Vec<&str> {
        field_items(fields, "parents").iter().map(|s| write::link_id(s)).collect()
    }
    if parent_ids(&old_f) != parent_ids(&new_f) {
        return Err(format!("a hunt can't change the hunch's parents; {FOLLOWUP_HINT}"));
    }
    let (old_sources, new_sources) = (field_items(&old_f, "sources"), field_items(&new_f, "sources"));
    if new_sources.len() < old_sources.len() || old_sources.iter().zip(new_sources).any(|(a, b)| strip_read_tag(a) != strip_read_tag(b)) {
        return Err(format!("a hunt can't remove or reword an existing source on the hunch (re-tagging --read is fine); {FOLLOWUP_HINT}"));
    }
    Ok(())
}

fn trim_trailing_blank_lines(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n");
    let mut lines: Vec<&str> = normalized.split('\n').collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    lines.join("\n")
}

/// True when `new` keeps `old` whole at the start (trailing blank lines aside)
/// and only adds below on new lines.
pub(crate) fn preserves_body(old: &str, new: &str) -> bool {
    let old = trim_trailing_blank_lines(old);
    if old.is_empty() {
        return true;
    }
    let new = trim_trailing_blank_lines(new);
    let Some(rest) = new.strip_prefix(&old) else {
        return false;
    };
    let rest = rest.trim_start_matches([' ', '\t']);
    rest.is_empty() || rest.starts_with('\n')
}

fn strip_read_tag(source: &str) -> &str {
    let lower = source.to_ascii_lowercase();
    match lower.rfind("(read:") {
        Some(at) if source[at..].contains(')') => source[..at].trim_end(),
        _ => source.trim_end(),
    }
}

/// Parses one `Looked Mon D YYYY: TEXT` line into `(date, text)`.
/// Strict on date shape (3-letter month, unpadded day 1..=31, 4-digit year,
/// single line, non-empty text) so hunt status readers can parse the same format.
pub fn parse_looked(line: &str) -> Option<(&str, &str)> {
    if line.contains('\n') || line.contains('\r') {
        return None;
    }
    let rest = line.strip_prefix("Looked ")?;
    let (date, text) = rest.split_once(": ")?;
    if text.trim().is_empty() {
        return None;
    }
    let mut parts = date.split(' ');
    let month = parts.next()?;
    let day = parts.next()?;
    let year = parts.next()?;
    if parts.next().is_some() || !crate::clock::MONTHS.contains(&month) {
        return None;
    }
    if day.is_empty() || day.starts_with('0') || !day.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let day_num: u32 = day.parse().ok()?;
    let max_day = match month {
        "Apr" | "Jun" | "Sep" | "Nov" => 30,
        "Feb" => 29,
        _ => 31,
    };
    if !(1..=max_day).contains(&day_num) || year.len() != 4 || !year.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((date, text))
}

/// Every standalone `Looked Mon D YYYY: TEXT` paragraph in `body`, in order.
pub fn looked_entries(body: &str) -> Vec<(&str, &str)> {
    paragraphs(body).into_iter().filter_map(|(_, _, text)| parse_looked(text)).collect()
}

fn append_looked_paragraph(now_body: &str, line: &str) -> String {
    // Ignore blank lines only. Trailing spaces on a content line can be
    // a Markdown hard break and belong to the original snapshot.
    match paragraphs(now_body).last() {
        Some((_, end, _)) => format!("{}\n\n{line}\n", &now_body[..*end]),
        None => format!("{line}\n"),
    }
}

/// Non-empty paragraphs in `body` (contiguous non-blank lines), as
/// `(start, end, slice)` byte offsets with trailing `\r` excluded from `end`.
fn paragraphs(body: &str) -> Vec<(usize, usize, &str)> {
    let mut out = Vec::new();
    let mut para: Option<(usize, usize)> = None;
    let mut offset = 0;
    for raw in body.split_inclusive('\n') {
        let line_end = offset + raw.trim_end_matches(['\r', '\n']).len();
        let text = &body[offset..line_end];
        if text.trim().is_empty() {
            if let Some((start, end)) = para.take() {
                out.push((start, end, &body[start..end]));
            }
        } else {
            match &mut para {
                Some((_, end)) => *end = line_end,
                None => para = Some((offset, line_end)),
            }
        }
        offset += raw.len();
    }
    if let Some((start, end)) = para {
        out.push((start, end, &body[start..end]));
    }
    out
}

/// Byte offset in `now_body` immediately after `orig_body` (ignoring trailing
/// blank lines in `orig_body`). Returns `None` if `now_body` does not start
/// with `orig_body` whole on line boundaries.
fn suffix_start(orig_body: &str, now_body: &str) -> Option<usize> {
    let mut orig: Vec<&str> = orig_body.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    while orig.last().is_some_and(|l| l.trim().is_empty()) {
        orig.pop();
    }
    if orig.is_empty() {
        return Some(0);
    }
    let mut offset = 0;
    let mut iter = now_body.split_inclusive('\n');
    for (i, want) in orig.iter().enumerate() {
        let raw = iter.next()?;
        let line = raw.trim_end_matches(['\r', '\n']);
        if i + 1 == orig.len() {
            let rest = line.strip_prefix(want)?;
            if !rest.chars().all(|c| c == ' ' || c == '\t') {
                return None;
            }
        } else if line != *want {
            return None;
        }
        offset += raw.len();
    }
    Some(offset)
}

#[cfg(test)]
#[path = "hunt_tests.rs"]
mod tests;
