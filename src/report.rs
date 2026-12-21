//! `delve report`: an agent's closing report, structured, that the
//! debrief is built from (`src/debrief.rs`; the command's lines are in
//! `docs/reference/agents-and-cli.md`).
//!
//! Agents can only run `delve` commands, so the report is written through
//! one. Each call appends one JSON line to `report.jsonl` in the run's
//! folder (the folder of `$DELVE_AGENT_LOG`); outside a run it refuses.
//! Every id is checked and every word must be one Delve knows, as `delve
//! add` does. The debrief (`debrief.rs`) reads these lines back. A
//! `refused` line (step 7.7a) sorts an idea the run refused for want of a
//! source; it stays in the run's folder and never reaches the library.
//!
//! This file also reads how a source was read from its line on the page:
//! `(read: HOW)` first (FORMAT.md, Nov 27 2026), then the plain free-text
//! notes agents wrote before that rule. Anything unclear stays unknown,
//! never full.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::graph::Graph;

/// The file in the run's folder.
pub const FILE: &str = "report.jsonl";

/// How one source was read, and its `(read: HOW)` tag: in the library
/// since Dec 1 2026 (`crate::reads`), for the review list's weak reads.
pub use crate::reads::{said_level, How};

/// One line of `report.jsonl`.
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// `delve report page ID NOTE`: one stop.
    Page { id: String, note: String },
    /// `delve report read ID N HOW`: how source N of ID was read.
    Read { id: String, source: usize, how: How },
    /// `delve report fix ID NOTE`: a change the agent thinks ID needs.
    Fix { id: String, note: String },
    /// `delve report followup TEXT [ID]`: something left open.
    FollowUp { text: String, id: Option<String> },
    /// `delve report refused TEXT --could-be|--no-record|--ruled-out [--page
    /// ID] [--settles WHAT]` (step 7.7a): an idea the run refused for want
    /// of a source, sorted, with the page it's about and what would settle
    /// it. On this machine only: no page is written from it.
    Refused { text: String, sort: Sort, id: Option<String>, settles: Option<String> },
}

/// How a refused idea is sorted: its flag (`--could-be`), its word in
/// `report.jsonl` (`could-be`) and how it's shown ("could be true").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// It may well be true, and a named source could settle it.
    CouldBe,
    /// The run looked and found no record.
    NoRecord,
    /// A source says otherwise.
    RuledOut,
}

impl Sort {
    pub const ALL: [Sort; 3] = [Sort::CouldBe, Sort::NoRecord, Sort::RuledOut];

    /// Its word in `report.jsonl`, and its flag after `--`.
    pub fn word(self) -> &'static str {
        match self {
            Sort::CouldBe => "could-be",
            Sort::NoRecord => "no-record",
            Sort::RuledOut => "ruled-out",
        }
    }

    /// How the debrief says it.
    pub fn said(self) -> &'static str {
        match self {
            Sort::CouldBe => "could be true",
            Sort::NoRecord => "no record found",
            Sort::RuledOut => "ruled out",
        }
    }

    pub fn parse(word: &str) -> Option<Sort> {
        Sort::ALL.into_iter().find(|s| s.word() == word)
    }
}

impl Line {
    pub fn json(&self) -> Value {
        match self {
            Line::Page { id, note } => json!({ "t": "page", "id": id, "note": note }),
            Line::Read { id, source, how } => json!({ "t": "read", "id": id, "source": source, "how": how.word() }),
            Line::Fix { id, note } => json!({ "t": "fix", "id": id, "note": note }),
            Line::FollowUp { text, id: Some(id) } => json!({ "t": "followup", "text": text, "id": id }),
            Line::FollowUp { text, id: None } => json!({ "t": "followup", "text": text }),
            Line::Refused { text, sort, id, settles } => {
                let mut line = json!({ "t": "refused", "text": text, "sort": sort.word() });
                for (key, value) in [("id", id), ("settles", settles)] {
                    if let Some(value) = value {
                        line[key] = json!(value);
                    }
                }
                line
            }
        }
    }

    pub fn from_json(value: &Value) -> Option<Line> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        Some(match value.get("t")?.as_str()? {
            "page" => Line::Page { id: text("id")?, note: text("note").unwrap_or_default() },
            "read" => Line::Read { id: text("id")?, source: value.get("source")?.as_u64()? as usize, how: How::parse(&text("how")?)? },
            "fix" => Line::Fix { id: text("id")?, note: text("note")? },
            "followup" => Line::FollowUp { text: text("text")?, id: text("id") },
            "refused" => Line::Refused { text: text("text")?, sort: Sort::parse(&text("sort")?)?, id: text("id"), settles: text("settles") },
            _ => return None,
        })
    }

    /// What `delve report` prints once it's written.
    fn said(&self, graph: &Graph) -> String {
        let title = |id: &str| graph.get(id).map_or(id.to_string(), |t| t.title.clone());
        match self {
            Line::Page { id, .. } => format!("Reported \"{}\" as a stop", title(id)),
            Line::Read { id, source, how } => format!("Reported source {source} of \"{}\" read: {}", title(id), how.word()),
            Line::Fix { id, .. } => format!("Reported a fix for \"{}\"; for you to apply", title(id)),
            Line::FollowUp { id: Some(id), .. } => format!("Reported a follow-up on \"{}\"", title(id)),
            Line::FollowUp { id: None, .. } => "Reported a follow-up".to_string(),
            Line::Refused { sort, id: Some(id), .. } => format!("Reported a refused idea on \"{}\" ({})", title(id), sort.said()),
            Line::Refused { sort, id: None, .. } => format!("Reported a refused idea ({})", sort.said()),
        }
    }
}

const USE: &str = "report what? page ID NOTE, read ID N HOW, fix ID NOTE, followup TEXT [ID], or refused TEXT --could-be|--no-record|--ruled-out [--page ID] [--settles WHAT]";

/// The flags `refused` takes, in words for its refusals.
const REFUSED_FLAGS: &str = "--could-be, --no-record or --ruled-out (one), then --page ID and --settles WHAT if you have them";

/// `report refused TEXT FLAGS…`, checked: exactly one sort flag, `--page`
/// and `--settles` at most once each and with a value, in any order.
fn refused(graph: &Graph, text: &str, flags: &[String]) -> Result<Line, String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err("a refused line needs some words: the idea you refused, and why".into());
    }
    let (mut sort, mut id, mut settles) = (None, None, None);
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        let value = |rest: &mut std::slice::Iter<String>, what: &str| match rest.next() {
            Some(v) if !v.starts_with("--") && !v.trim().is_empty() => Ok(v.split_whitespace().collect::<Vec<_>>().join(" ")),
            _ => Err(format!("report refused: {flag} needs {what} after it")),
        };
        match (flag.as_str(), flag.strip_prefix("--").and_then(Sort::parse)) {
            (_, Some(s)) if sort.is_some() => return Err(format!("report refused takes one sort, not --{} and --{}", sort.map_or("", Sort::word), s.word())),
            (_, Some(s)) => sort = Some(s),
            ("--page", _) if id.is_some() => return Err("report refused takes --page once".into()),
            ("--page", _) => {
                let page = value(&mut rest, "a page id")?;
                graph.get(&page).ok_or(format!("there's no page '{page}' (delve scan lists them)"))?;
                id = Some(page);
            }
            ("--settles", _) if settles.is_some() => return Err("report refused takes --settles once".into()),
            ("--settles", _) => settles = Some(value(&mut rest, "what would settle it")?),
            (other, _) => return Err(format!("report refused doesn't take '{other}': give {REFUSED_FLAGS}")),
        }
    }
    let sort = sort.ok_or(format!("report refused needs a sort: {REFUSED_FLAGS}"))?;
    Ok(Line::Refused { text, sort, id, settles })
}

/// One `delve report` call, checked: the line it would write.
pub fn check(graph: &Graph, words: &[String]) -> Result<Line, String> {
    let page = |id: &str| graph.get(id).map(|t| t.sources.len()).ok_or(format!("there's no page '{id}' (delve scan lists them)"));
    let note = |text: &str, what: &str| {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            Err(format!("{what} needs some words"))
        } else {
            Ok(text)
        }
    };
    let Some((what, rest)) = words.split_first() else { return Err(USE.into()) };
    match (what.as_str(), rest) {
        ("page", [id, text]) => {
            page(id)?;
            Ok(Line::Page { id: id.clone(), note: note(text, "a page's note")? })
        }
        ("read", [id, n, how]) => {
            let count = page(id)?;
            let source = n.trim().parse::<usize>().map_err(|_| format!("'{n}' isn't a source number (1 is the first)"))?;
            if source == 0 || source > count {
                let has = match count {
                    0 => "has no sources".to_string(),
                    1 => "has 1 source".to_string(),
                    n => format!("has {n} sources"),
                };
                return Err(format!("'{id}' {has}; there's no source {source}"));
            }
            let how = How::parse(how).ok_or(format!("'{how}' isn't how a source was read: say {}", How::words()))?;
            Ok(Line::Read { id: id.clone(), source, how })
        }
        ("fix", [id, text]) => {
            page(id)?;
            Ok(Line::Fix { id: id.clone(), note: note(text, "a fix")? })
        }
        ("followup", [text]) => Ok(Line::FollowUp { text: note(text, "a follow-up")?, id: None }),
        ("followup", [text, id]) => {
            page(id)?;
            Ok(Line::FollowUp { text: note(text, "a follow-up")?, id: Some(id.clone()) })
        }
        ("refused", [text, flags @ ..]) => refused(graph, text, flags),
        ("refused", []) => Err(format!("report refused needs the idea you refused, then {REFUSED_FLAGS}")),
        ("page" | "fix", _) => Err(format!("report {what} needs an id and a note, like: delve report {what} the-powell-memo-1971 \"…\"")),
        ("read", _) => Err("report read needs an id, a source number and how it was read, like: delve report read the-powell-memo-1971 1 full".into()),
        ("followup", _) => Err("report followup needs the text, and an id if it's about one page".into()),
        _ => Err(USE.into()),
    }
}

/// `delve report …`: checks the call and appends its line to the run's
/// `report.jsonl`. `log` is `$DELVE_AGENT_LOG` (None: not in a run).
pub fn run(graph: &Graph, words: &[String], log: Option<&Path>) -> Result<String, String> {
    let Some(dir) = log.and_then(Path::parent).filter(|d| !d.as_os_str().is_empty()) else {
        return Err("there's no run to report on: delve report works only inside an agent's run".into());
    };
    let line = check(graph, words)?;
    append(dir, &line)?;
    Ok(line.said(graph))
}

/// `delve report <<'EOF'`: the whole report in one call. Each line is what
/// would follow `delve report` (quotes and all), like
/// `read the-powell-memo-1971 1 full`; blank lines are skipped. Every line
/// is checked first; one refused (named by its number) writes none.
pub fn run_lines(graph: &Graph, text: &str, log: Option<&Path>) -> Result<String, String> {
    let Some(dir) = log.and_then(Path::parent).filter(|d| !d.as_os_str().is_empty()) else {
        return Err("there's no run to report on: delve report works only inside an agent's run".into());
    };
    let mut lines = Vec::new();
    for (number, raw) in text.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut words = crate::agents::words(trimmed);
        // A line copied whole from a single call: `delve report read …`.
        if words.first().is_some_and(|w| w == "delve") {
            words.remove(0);
        }
        if words.first().is_some_and(|w| w == "report") {
            words.remove(0);
        }
        let shown: String = if trimmed.chars().count() > 60 { format!("{}…", trimmed.chars().take(59).collect::<String>()) } else { trimmed.to_string() };
        lines.push(check(graph, &words).map_err(|e| format!("line {} ({shown}): {e}; nothing was reported", number + 1))?);
    }
    if lines.is_empty() {
        return Err(format!("{USE}, one on each line of the here-document"));
    }
    let mut said = Vec::new();
    for line in &lines {
        append(dir, line)?;
        said.push(line.said(graph));
    }
    Ok(said.join("\n"))
}

fn append(dir: &Path, line: &Line) -> Result<PathBuf, String> {
    let path = dir.join(FILE);
    let text = format!("{}\n", line.json());
    let mut file = fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| format!("can't write the report: {e}"))?;
    std::io::Write::write_all(&mut file, text.as_bytes()).map_err(|e| format!("can't write the report: {e}"))?;
    Ok(path)
}

/// A run's report lines, in order. None when it has no `report.jsonl` (an
/// old run, or one that reported nothing). Lines that don't read are left out.
pub fn load(dir: &Path) -> Option<Vec<Line>> {
    let text = fs::read_to_string(dir.join(FILE)).ok()?;
    Some(text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter_map(|v| Line::from_json(&v)).collect())
}

/// `delve source ID TEXT --read HOW`: the source's text with ` (read: HOW)`
/// on the end. An agent must say how it read it; the user needn't.
pub fn source_text(text: &str, read: Option<&str>, under_agent: bool) -> Result<String, String> {
    match read {
        Some(word) => {
            let how = How::parse(word).ok_or(format!("--read takes {}, not '{word}'", How::words()))?;
            if said_level(text).is_some() {
                return Err("the text already says (read: …); give it once, with --read".into());
            }
            Ok(format!("{} (read: {})", text.trim_end(), how.word()))
        }
        None if under_agent => Err("say how you read it: delve source ID \"TEXT\" --read full|excerpts|abstract|summary|refused|wanted".into()),
        None => Ok(text.to_string()),
    }
}

/// `delve source ID N`: the second word as a source number. None: it's a
/// source's text. A word with no space that starts with a digit is meant
/// as a number, so `3x` or `2.5` is refused, not added as a source.
pub fn source_number(word: &str) -> Result<Option<usize>, String> {
    let word = word.trim();
    if !word.starts_with(|c: char| c.is_ascii_digit()) || word.contains(char::is_whitespace) {
        return Ok(None);
    }
    word.parse().map(Some).map_err(|_| format!("'{word}' isn't a source number (1 is the first)"))
}

/// How a source line says it was read: `(read: HOW)` first, then plain
/// free-text notes ("read in full", "(search summary only)", "(contents
/// list read, book not read)", "I saw only the abstract", "refused
/// (403)"). None: it doesn't say, or not plainly. (The debrief puts the
/// run's `read` line between the two.)
#[cfg(test)]
fn read_level(source: &str) -> Option<How> {
    said_level(source).or_else(|| guessed_level(source))
}

/// True when `phrase` is in `text` at least once without "not" or "never"
/// just before it, or "not" just after ("full text not read").
fn says(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(at, _)| {
        let before = text[..at].trim_end();
        let after = text[at + phrase.len()..].trim_start();
        let denied_before = ["not", "never", "wasn't", "unable to", "couldn't be"].iter().any(|w| before.ends_with(w));
        // "full-text search" is a search, not a reading.
        let denied_after = ["not ", "wasn't", "never", "search"].iter().any(|w| after.starts_with(w));
        !denied_before && !denied_after
    })
}

/// The old free-text notes, read only where they're plain. When a line
/// names more than one level, the weakest counts ("abstract (extract);
/// full text not read" is an abstract). "Refused" and "via a fetch tool"
/// count only when nothing else is said.
pub fn guessed_level(source: &str) -> Option<How> {
    let text = source.to_lowercase().replace(['-', '_'], " ");
    let any = |phrases: &[&str]| phrases.iter().any(|p| says(&text, p));
    let mut found = Vec::new();
    if any(&["full text", "read in full", "read it in full", "read the full"]) {
        found.push(How::Full);
    }
    if any(&["extract", "excerpt", "read in part", "partly read", "passages checked"]) {
        found.push(How::Excerpts);
    }
    if any(&["abstract"]) {
        found.push(How::Abstract);
    }
    if any(&["summary", "summaries", "search result", "search snippet", "catalogue", "catalog entry", "contents list", "table of contents"]) {
        found.push(How::Summary);
    }
    if let Some(weakest) = found.into_iter().min() {
        return Some(weakest);
    }
    if any(&["refused", "403", "blocked", "paywalled", "didn't download", "did not download"]) {
        return Some(How::Refused);
    }
    if any(&["fetch tool", "via fetch"]) {
        return Some(How::Excerpts);
    }
    None
}

/// The tag groups on a line: `[primary, full text]` or `` `[secondary]` ``,
/// as lowercase words split at commas. Not `[[links]]`, not `[text](url)`
/// and not citations like `[1]`.
pub fn tags(line: &str) -> Vec<Vec<String>> {
    tag_spans(line).into_iter().map(|(_, _, words)| words).collect()
}

/// `tags`, with where each group starts and ends (bytes, the brackets
/// included).
fn tag_spans(line: &str) -> Vec<(usize, usize, Vec<String>)> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut at = 0;
    while let Some(open) = line[at..].find('[').map(|i| i + at) {
        let Some(close) = line[open + 1..].find(']').map(|i| i + open + 1) else { break };
        at = close + 1;
        let inner = &line[open + 1..close];
        let link = bytes.get(open + 1) == Some(&b'[') || (open > 0 && bytes[open - 1] == b'[') || bytes.get(close + 1) == Some(&b'(');
        if link || inner.contains('[') {
            continue;
        }
        let words: Vec<String> = inner.split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
        let known = ["primary", "secondary", "tertiary", "self-reported", "against interest", "full text", "extract", "summary", "ocr", "partisan", "not read"];
        if words.iter().any(|w| known.iter().any(|k| w.starts_with(k))) {
            out.push((open, close + 1, words));
        }
    }
    out
}

/// A body line's tag groups, each with the sources it's about: those cited
/// after it, before the next group, in the sentence of its first citation
/// ("`[primary, extract]` (1): … So Gatto (2) didn't…" is about 1 only).
/// Cautious on purpose: a primary missed only keeps a page from Strong.
/// A page with one source: an uncited group is about it.
pub fn tagged(line: &str, count: usize) -> Vec<(Vec<String>, Vec<usize>)> {
    let spans = tag_spans(line);
    let mut out = Vec::new();
    for (i, (_, end, words)) in spans.iter().enumerate() {
        let stop = spans.get(i + 1).map_or(line.len(), |(start, _, _)| *start);
        let after = &line[*end..stop];
        let found: Vec<(usize, usize)> = citations(after).into_iter().filter(|(_, n)| (1..=count).contains(n)).collect();
        let mut numbers = Vec::new();
        if let Some((first, _)) = found.first() {
            // The sentence ends at ". " (or ".\"", ":" doesn't end it).
            let sentence = after[*first..].find(". ").map_or(after.len(), |e| e + first);
            for (at, n) in &found {
                if *at <= sentence && !numbers.contains(n) {
                    numbers.push(*n);
                }
            }
        } else if count == 1 {
            numbers.push(1);
        }
        out.push((words.clone(), numbers));
    }
    out
}

/// Numbers in brackets on a line, with where each bracket opens: `(1)`,
/// `(2, 3)`, `[1]`, `(6, no footnote)`, `(1968)`.
fn citations(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    for (i, c) in bytes.iter().enumerate() {
        if *c != b'(' && *c != b'[' {
            continue;
        }
        let mut j = i + 1;
        loop {
            let start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j == start {
                break;
            }
            out.push((i, text[start..j].parse().unwrap_or(0)));
            // "2, 3" or "2 and 3": more numbers.
            if let Some(skip) = [", ", ",", " and "].iter().find(|s| bytes[j..].starts_with(s.as_bytes())) {
                j += skip.len();
            } else {
                break;
            }
        }
    }
    out
}

/// True when a tag group marks a primary source (`[primary, …]`, not
/// `[secondary quoting primary]`).
pub fn is_primary(group: &[String]) -> bool {
    group.iter().any(|w| w.starts_with("primary"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> (crate::testdir::TestDir, Graph) {
        let dir = crate::testdir::TestDir::new("report");
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(dir.join("README.md"), "# Library\n").unwrap();
        fs::write(dir.join("pages/memo.md"), "---\ntitle: The Powell memo\nkind: claim\nlabel: agent: DOCUMENTED\nsources:\n  - Powell, memo (1971) (read: full)\n  - Washington and Lee archive\n---\nText.\n").unwrap();
        let graph = crate::graph::load(&dir);
        (dir, graph)
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn report_lines_are_checked_and_appended() {
        let (dir, graph) = library();
        let run = dir.join("run");
        fs::create_dir_all(&run).unwrap();
        let log = run.join("written.log");
        let ok = |list: &[&str]| run_report(&graph, list, Some(&log));
        assert_eq!(ok(&["page", "memo", "Why it  matters."]).unwrap(), "Reported \"The Powell memo\" as a stop");
        ok(&["read", "memo", "2", "refused"]).unwrap();
        ok(&["fix", "memo", "Its date is 1971."]).unwrap();
        ok(&["followup", "Check the quotes.", "memo"]).unwrap();
        ok(&["followup", "Find the reply."]).unwrap();
        let lines = load(&run).unwrap();
        assert_eq!(
            lines,
            [
                Line::Page { id: "memo".into(), note: "Why it matters.".into() },
                Line::Read { id: "memo".into(), source: 2, how: How::Refused },
                Line::Fix { id: "memo".into(), note: "Its date is 1971.".into() },
                Line::FollowUp { text: "Check the quotes.".into(), id: Some("memo".into()) },
                Line::FollowUp { text: "Find the reply.".into(), id: None },
            ]
        );
        // The JSON is the contract's.
        let first = fs::read_to_string(run.join(FILE)).unwrap();
        let value: Value = serde_json::from_str(first.lines().next().unwrap()).unwrap();
        assert_eq!(value, json!({ "t": "page", "id": "memo", "note": "Why it matters." }));
        assert_eq!(first.lines().count(), 5, "one line per call");
        assert!(load(&dir).is_none(), "no report.jsonl: an old run");
        let _ = fs::remove_dir_all(dir);
    }

    /// `delve report <<'EOF'`: the same lines as the single calls, in one,
    /// all or none.
    #[test]
    fn a_whole_report_in_one_call() {
        let (dir, graph) = library();
        let run = dir.join("run-lines");
        fs::create_dir_all(&run).unwrap();
        let log = run.join("written.log");
        let text = "page memo \"Why it  matters.\"\n\nread memo 2 refused\ndelve report fix memo 'Its date is 1971.'\nfollowup \"Check the quotes; all of them & the date.\" memo\nfollowup \"Find the reply.\"\n";
        let said = run_lines(&graph, text, Some(&log)).unwrap();
        assert_eq!(said.lines().count(), 5, "{said}");
        assert!(said.starts_with("Reported \"The Powell memo\" as a stop\nReported source 2"), "{said}");
        assert_eq!(
            load(&run).unwrap(),
            [
                Line::Page { id: "memo".into(), note: "Why it matters.".into() },
                Line::Read { id: "memo".into(), source: 2, how: How::Refused },
                Line::Fix { id: "memo".into(), note: "Its date is 1971.".into() },
                Line::FollowUp { text: "Check the quotes; all of them & the date.".into(), id: Some("memo".into()) },
                Line::FollowUp { text: "Find the reply.".into(), id: None },
            ]
        );
        // One bad line, and nothing is written.
        let before = fs::read_to_string(run.join(FILE)).unwrap();
        let why = run_lines(&graph, "page memo \"Fine.\"\nread memo 3 full\n", Some(&log)).unwrap_err();
        assert!(why.starts_with("line 2 (read memo 3 full): 'memo' has 2 sources") && why.ends_with("nothing was reported"), "{why}");
        assert_eq!(fs::read_to_string(run.join(FILE)).unwrap(), before);
        assert!(run_lines(&graph, "\n\n", Some(&log)).unwrap_err().contains("one on each line"));
        assert!(run_lines(&graph, "page memo \"x\"\n", None).unwrap_err().contains("no run"));
        let _ = fs::remove_dir_all(dir);
    }

    fn run_report(graph: &Graph, list: &[&str], log: Option<&Path>) -> Result<String, String> {
        run(graph, &words(list), log)
    }

    #[test]
    fn report_refusals_are_one_plain_line() {
        let (dir, graph) = library();
        let log = dir.join("run/written.log");
        fs::create_dir_all(dir.join("run")).unwrap();
        let refused = |list: &[&str], log: Option<&Path>| {
            let why = run_report(&graph, list, log).unwrap_err();
            assert!(!why.contains('\n'), "one line: {why}");
            why
        };
        assert!(refused(&["page", "memo", "note"], None).contains("no run"));
        assert!(refused(&["page", "nope", "note"], Some(&log)).contains("no page 'nope'"));
        assert!(refused(&["followup", "text", "nope"], Some(&log)).contains("no page 'nope'"));
        assert!(refused(&["read", "memo", "1", "skimmed"], Some(&log)).contains("'skimmed' isn't how"));
        assert!(refused(&["read", "memo", "3", "full"], Some(&log)).contains("has 2 sources; there's no source 3"));
        assert!(refused(&["read", "memo", "0", "full"], Some(&log)).contains("no source 0"));
        assert!(refused(&["read", "memo", "one", "full"], Some(&log)).contains("isn't a source number"));
        assert!(refused(&["page", "memo", "  "], Some(&log)).contains("needs some words"));
        assert!(refused(&["page", "memo"], Some(&log)).contains("needs an id and a note"));
        assert!(refused(&["shout"], Some(&log)).contains("report what?"));
        assert!(refused(&[], Some(&log)).contains("report what?"));
        assert!(!dir.join("run").join(FILE).exists(), "nothing refused is written");
        let _ = fs::remove_dir_all(dir);
    }

    /// Step 7.7a: `delve report`'s word list names `refused`.
    #[test]
    fn report_what_names_refused() {
        assert!(USE.contains("refused TEXT --could-be|--no-record|--ruled-out [--page ID] [--settles WHAT]"), "{USE}");
    }

    /// Test 11 (landed with `Line::Refused`): each refused line reads back
    /// as written, every sort, with and without `id` and `settles`; a line
    /// kind Delve doesn't know leaves the others readable.
    #[test]
    fn refused_lines_round_trip() {
        let (dir, graph) = library();
        let run = dir.join("run-refused");
        fs::create_dir_all(&run).unwrap();
        let log = run.join("written.log");
        let mut wrote = Vec::new();
        for sort in Sort::ALL {
            for (id, settles) in [(None, None), (Some("memo"), None), (None, Some("the W&L archive")), (Some("memo"), Some("the W&L archive"))] {
                let mut list = vec!["refused".to_string(), format!("An idea, {}", sort.said()), format!("--{}", sort.word())];
                if let Some(id) = id {
                    list.extend(["--page".to_string(), id.to_string()]);
                }
                if let Some(settles) = settles {
                    list.extend(["--settles".to_string(), settles.to_string()]);
                }
                run_report(&graph, &list.iter().map(String::as_str).collect::<Vec<_>>(), Some(&log)).unwrap();
                wrote.push(Line::Refused { text: format!("An idea, {}", sort.said()), sort, id: id.map(str::to_string), settles: settles.map(str::to_string) });
            }
        }
        assert_eq!(load(&run).unwrap(), wrote);
        for line in &wrote {
            assert_eq!(Line::from_json(&line.json()).as_ref(), Some(line));
        }
        assert_eq!(Sort::ALL.map(Sort::said), ["could be true", "no record found", "ruled out"]);
        // A line kind Delve doesn't know (a later Delve's) is skipped.
        let mut text = fs::read_to_string(run.join(FILE)).unwrap();
        text.push_str("{\"t\":\"hunt\",\"id\":\"memo\"}\n{\"t\":\"followup\",\"text\":\"After it.\"}\n");
        fs::write(run.join(FILE), text).unwrap();
        let lines = load(&run).unwrap();
        assert_eq!(lines.len(), wrote.len() + 1);
        assert_eq!(lines.last(), Some(&Line::FollowUp { text: "After it.".into(), id: None }));
        // Refusals in the checker's words, nothing written for any.
        let before = fs::read_to_string(run.join(FILE)).unwrap();
        for (list, says) in [
            (&["refused", "x"][..], "needs a sort"),
            (&["refused", "x", "--could-be", "--ruled-out"], "one sort, not --could-be and --ruled-out"),
            (&["refused", "x", "--maybe"], "doesn't take '--maybe'"),
            (&["refused", " ", "--could-be"], "needs some words"),
            (&["refused", "x", "--could-be", "--page", "nope"], "no page 'nope'"),
            (&["refused", "x", "--could-be", "--page"], "--page needs a page id"),
            (&["refused", "x", "--could-be", "--settles"], "--settles needs what would settle it"),
            (&["refused", "x", "--could-be", "--page", "--settles", "y"], "--page needs a page id"),
            (&["refused"], "needs the idea you refused"),
        ] {
            let why = run_report(&graph, list, Some(&log)).unwrap_err();
            assert!(why.contains(says) && !why.contains('\n'), "{list:?}: {why}");
        }
        assert_eq!(fs::read_to_string(run.join(FILE)).unwrap(), before);
    }

    #[test]
    fn sources_say_how_they_were_read() {
        assert_eq!(source_text("Powell, memo (1971)", Some("full"), true).unwrap(), "Powell, memo (1971) (read: full)");
        assert_eq!(source_text("x", Some("Summary"), false).unwrap(), "x (read: summary)");
        assert!(source_text("x", None, true).unwrap_err().contains("--read"));
        assert_eq!(source_text("x", None, false).unwrap(), "x", "user needn't say");
        assert!(source_text("x", Some("skimmed"), true).is_err());
        assert!(source_text("x (read: full)", Some("full"), true).is_err());
    }

    /// Real source lines from the library (Nov 27 2026), and how each reads.
    #[test]
    fn read_levels_from_real_source_lines() {
        let cases: &[(&str, Option<How>)] = &[
            // The rule.
            ("Powell, memo (1971), law.wlu.edu (read: excerpts)", Some(How::Excerpts)),
            ("x (read: refused)", Some(How::Refused)),
            // The brief's examples.
            ("Aleister Crowley, Liber AL vel Legis; transcription at sacred-texts.com/oto/engccxx.htm, read in full Nov 26 2026", Some(How::Full)),
            ("Fortune, 3 Sep 2024, quoting Elon Musk's post on X about xAI's Colossus cluster (search summary only)", Some(How::Summary)),
            ("Claus Pias (ed.), Cybernetics: The Macy Conferences 1946–1953 (Zurich: Diaphanes, 2016), publisher page: https://diaphanes.net/titel/cybernetics-3301 (contents list read, book not read)", Some(How::Summary)),
            ("Smith, a paper (2019); I saw only the abstract", Some(How::Abstract)),
            ("Coefficient Giving grants database, which refused automated reading (HTTP 403). Not read.", Some(How::Refused)),
            // Common endings.
            ("26 U.S.C. § 1256, Cornell LII text, read Nov 26 2026 (full text) [primary]", Some(How::Full)),
            ("ABC News, \"DOJ official directs prosecutors\", Sept 2025 (summary)", Some(How::Summary)),
            ("Affidavit of Alfred Helmut Naujocks, 20 Nov 1945, Avalon Project (read in full) [primary, against interest, full text]", Some(How::Full)),
            ("Some page (OCR full text)", Some(How::Full)),
            ("Some page (OCR full text, extract)", Some(How::Excerpts)),
            ("Some podcast (podcast page, read in part via fetch tool)", Some(How::Excerpts)),
            ("Abstract of 'Aristotle's Natural Deduction Reconsidered', History and Philosophy of Logic 18 (1997) [secondary, extract]", Some(How::Abstract)),
            ("Chague et al., 'Day Trading for a Living?'. Abstract on IDEAS/RePEc (extract). Full text not read: SSRN refused, the USP copy refused the connection.", Some(How::Abstract)),
            ("Cheng et al. (1986). Paper not read: the Deep Blue copy refused the fetch; content seen only in search-result summaries, Nov 26 2026 (summary)", Some(How::Summary)),
            ("The Lens on the Entergy paid-actors case (summary; Entergy's release refused the fetch)", Some(How::Summary)),
            ("A book (summary only; full text not read)", Some(How::Summary)),
            ("A report (too large to fetch; not read in full)", None),
            ("A report (full text of chapter; letters it quotes not all read)", Some(How::Full)),
            ("Roozenbeek et al. (2022). Open copy: PMC (science.org refused, 403). Results and limitations read via fetch-tool excerpts, Nov 27 2026 (extract)", Some(How::Excerpts)),
            ("CBS News, Aug 21 1998, read via a fetch tool [secondary]", Some(How::Excerpts)),
            // Unclear: unknown, never full.
            ("Adam Scholl, \"Safetywashing\", LessWrong, 1 Jul 2022 (read)", None),
            ("Joint Senate hearing on MKULTRA, Aug 3 1977", None),
            ("Congressional Human Rights Caucus meeting, Oct 10 1990. Not read (C-SPAN refused the fetch) [primary, not read]", Some(How::Refused)),
            ("Gazzaniga and LeDoux, The Integrated Mind (Plenum, 1978). Not read: archive.org lend-only. On To read", None),
            ("House Committee on Un-American Activities (1958). archive.org item, OCR searched Nov 26 2026", None),
            ("SEC EDGAR full-text search of all filings by Anthropic, PBC, run Nov 26 2026: 0 hits", None),
            ("Lyrics (lyricist's notes)", None),
        ];
        for (line, want) in cases {
            assert_eq!(read_level(line), *want, "{line}");
        }
    }

    #[test]
    fn tags_and_citations() {
        assert_eq!(tags("**DOCUMENTED** `[primary, full text]` (1). See [[Macy]] and [PMC](https://x)."), vec![vec!["primary".to_string(), "full text".to_string()]]);
        assert!(is_primary(&tags("x [primary text in translation, extract]")[0]));
        assert!(!is_primary(&tags("x [secondary quoting primary, extract]")[0]));
        assert!(tags("cited [1] and [2]").is_empty());
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        // Citations after the tag, in its first citation's sentence; years skipped.
        assert_eq!(tagged("- **DOCUMENTED [primary, OCR] (3):** in 1953 (1968), (2, 3) [1] (6, no footnote)", 6), [(words(&["primary", "ocr"]), vec![3, 2, 1, 6])]);
        assert_eq!(tagged("- **DOCUMENTED, the words** `[primary, extract]` (1): it has \"the things\". So Gatto (2) didn't make this line up.", 2), [(words(&["primary", "extract"]), vec![1])]);
        assert_eq!(tagged("**Label: DOCUMENTED** [primary, full text]. The official gazetteer lists it (1)", 3), [(words(&["primary", "full text"]), vec![1])]);
        // Each group its own citations.
        assert_eq!(tagged("- **The boats** [primary, extract]: bought a boat (2). Miller `[secondary, full text]` (6).", 6), [(words(&["primary", "extract"]), vec![2]), (words(&["secondary", "full text"]), vec![6])]);
        assert_eq!(tagged("**The case** `[primary, full text]`:", 1), [(words(&["primary", "full text"]), vec![1])], "one source: it's that one");
        assert_eq!(tagged("**The case** `[primary, full text]` in (1946–1953)", 3)[0].1, Vec::<usize>::new());
    }
}
