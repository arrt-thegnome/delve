//! What a run's stream says it did: the words of a shell command, one
//! card line per tool call (`describe`), a run's steps by kind (`Steps`)
//! and the card's progress read from its stream (`Progress::line`). Moved
//! out of `agents.rs`.

use std::fs;
use std::path::Path;

use serde_json::Value;

use super::Progress;

/// Words of a shell command, quotes removed, up to the first `|`, `;`,
/// `&&`, `>` or here-document.
pub fn words(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                started = true;
                for c in chars.by_ref() {
                    if c == '\'' {
                        break;
                    }
                    word.push(c);
                }
            }
            '"' => {
                started = true;
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => {
                            if let Some(n) = chars.next() {
                                word.push(n);
                            }
                        }
                        _ => word.push(c),
                    }
                }
            }
            '\\' => {
                started = true;
                if let Some(n) = chars.next() {
                    word.push(n);
                }
            }
            '|' | ';' | '&' | '>' | '<' | '\n' => break,
            c if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                started = true;
                word.push(c);
            }
        }
    }
    if started {
        out.push(word);
    }
    out
}

/// One short line for the card: what a tool call is doing. Claude Code's
/// tool names; `models` maps the other CLIs' tools onto them.
pub fn describe(name: &str, input: &Value) -> Option<String> {
    let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    Some(match name {
        "WebSearch" => format!("Searching: {}", text("query")),
        "WebFetch" => {
            let url = text("url");
            let short = url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
            format!("Reading {short}")
        }
        "Read" => format!("Reading {}", Path::new(&text("file_path")).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
        "Glob" | "Grep" => "Looking through the library".into(),
        "Bash" => {
            let w = words(&text("command"));
            if w.first().map(String::as_str) != Some("delve") {
                return None;
            }
            let first = w.iter().skip(2).find(|a| !a.starts_with("--")).cloned().unwrap_or_default();
            match w.get(1).map(String::as_str) {
                Some("scan") => "Looking through the map".into(),
                Some("show") => format!("Reading the thought {first}"),
                Some("find") if w.iter().any(|a| a == "--dupes") => "Looking for duplicate pages".into(),
                Some("find") => {
                    // Its words, without the flags and --limit's number.
                    let mut said = Vec::new();
                    let mut rest = w.iter().skip(2);
                    while let Some(a) = rest.next() {
                        match a.as_str() {
                            "--limit" | "--dir" => _ = rest.next(),
                            a if a.starts_with("--") => {}
                            a => said.push(a),
                        }
                    }
                    format!("Looking for \"{}\"", said.join(" "))
                }
                Some("add") => format!("Adding \"{first}\""),
                Some("body") => format!("Writing {first}"),
                Some("page") => {
                    // Its title (or id) is in the here-document's header.
                    let command = text("command");
                    let field = |key: &str| command.lines().skip(1).find_map(|l| l.trim().strip_prefix(key).map(|v| v.trim().trim_matches('"').to_string())).filter(|v| !v.is_empty());
                    match field("title:").map(|t| format!("\"{t}\"")).or_else(|| field("id:")) {
                        Some(name) => format!("Writing the page {name}"),
                        None => "Writing a page".into(),
                    }
                }
                Some("source") => format!("Adding a source to {first}"),
                Some("report") => "Writing the report".into(),
                Some(_) => format!("Linking and labelling {first}"),
                None => return None,
            }
        }
        _ => return None,
    })
}

/// A run's steps: its tool calls, by kind, from its `log.jsonl` (`delve
/// runs RUN --steps`). Each step re-sends the whole conversation, so the
/// count is what drives a run's cost (Nov 28 2026).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Steps {
    /// (kind, count), each kind once, in the order first seen. A kind is a
    /// tool's name, or `delve WORD` for a Bash call that starts with delve
    /// (chained ones count once, by their first command), or `shell`.
    pub kinds: Vec<(String, usize)>,
    /// Calls that came back refused or failed.
    pub refused: usize,
    /// Claude Code's own estimate, at list price.
    pub cost: Option<f64>,
}

impl Steps {
    pub fn total(&self) -> usize {
        self.kinds.iter().map(|(_, n)| n).sum()
    }

    fn group(kind: &str) -> &'static str {
        match kind {
            "WebFetch" | "WebSearch" => "research",
            "Read" | "Glob" | "Grep" | "delve scan" | "delve show" | "delve find" => "reading",
            "delve report" => "report",
            k if k.starts_with("delve ") => "writing",
            _ => "other",
        }
    }

    /// "Run 1795828547: 65 steps …", then one line per group.
    pub fn describe(&self, run: &str) -> String {
        let mut out = format!("Run {run}: {} steps (tool calls), {} refused", self.total(), self.refused);
        if let Some(cost) = self.cost {
            out.push_str(&format!("; Claude Code's estimate ${cost:.2} at list price"));
        }
        out.push('\n');
        for group in ["research", "reading", "writing", "report", "other"] {
            let mut kinds: Vec<&(String, usize)> = self.kinds.iter().filter(|(k, _)| Steps::group(k) == group).collect();
            if kinds.is_empty() {
                continue;
            }
            kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            let sum: usize = kinds.iter().map(|(_, n)| n).sum();
            let list: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} {n}")).collect();
            out.push_str(&format!("  {group:<9}{sum:>3}  {}\n", list.join(", ")));
        }
        out
    }
}

/// The steps in a Claude Code stream (`log.jsonl`'s text).
pub fn steps_in(log: &str) -> Steps {
    let mut steps = Steps::default();
    for event in log.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        let content = event.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
        match event.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                for item in content.iter().filter(|i| i.get("type").and_then(Value::as_str) == Some("tool_use")) {
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                    let kind = if name == "Bash" {
                        let w = words(item.pointer("/input/command").and_then(Value::as_str).unwrap_or(""));
                        match (w.first().map(String::as_str), w.get(1)) {
                            (Some("delve"), Some(word)) => format!("delve {word}"),
                            _ => "shell".to_string(),
                        }
                    } else {
                        name
                    };
                    match steps.kinds.iter_mut().find(|(k, _)| *k == kind) {
                        Some((_, n)) => *n += 1,
                        None => steps.kinds.push((kind, 1)),
                    }
                }
            }
            Some("user") => {
                steps.refused += content.iter().filter(|i| i.get("type").and_then(Value::as_str) == Some("tool_result") && i.get("is_error").and_then(Value::as_bool) == Some(true)).count();
            }
            Some("result") => steps.cost = crate::cost::Usage::from_claude_result(&event).and_then(|u| u.cost),
            _ => {}
        }
    }
    steps
}

/// `steps_in` for a run's folder.
pub fn count_steps(dir: &Path) -> Result<Steps, String> {
    let log = fs::read_to_string(dir.join("log.jsonl")).map_err(|e| format!("can't read the run's log.jsonl: {e}"))?;
    Ok(steps_in(&log))
}

impl Progress {
    /// One line of Claude's stream. What the agent wrote isn't read from
    /// here: `delve` logs that itself (`written.log`).
    pub(super) fn line(&mut self, line: &str) {
        let Ok(event) = serde_json::from_str::<Value>(line) else { return };
        match event.get("type").and_then(Value::as_str) {
            Some("assistant") => {
                let content = event.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
                for item in content {
                    if item.get("type").and_then(Value::as_str) != Some("tool_use") {
                        continue;
                    }
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                    let input = item.get("input").cloned().unwrap_or(Value::Null);
                    if let Some(doing) = describe(name, &input) {
                        self.doing = doing;
                    }
                }
            }
            Some("result") => {
                self.usage = crate::cost::Usage::from_claude_result(&event);
                let text = event.get("result").and_then(Value::as_str).unwrap_or("").trim().to_string();
                let ok = event.get("subtype").and_then(Value::as_str) == Some("success") && !event.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                if ok {
                    self.summary = Some(text);
                } else {
                    self.failed = Some(if text.is_empty() { "the agent stopped with an error".into() } else { text });
                }
            }
            _ => {}
        }
    }
}
