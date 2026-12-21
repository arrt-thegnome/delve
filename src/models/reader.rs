//! Each backend's stream, read a line at a time into `Event`s
//! (`Reader`), with Chat's limits watched as it goes (`violation`).
//! Moved out of `models/mod.rs`.

use serde_json::Value;

use super::{Backend, Event, Mode, ModelId};

/// Reads one backend's stream, a line at a time, into `Event`s.
pub struct Reader {
    pub(super) backend: Backend,
    mode: Mode,
    /// The model as the stream names it, else as asked.
    model: String,
    /// Some text was given already (later text is set off by a blank line).
    said: bool,
    /// A Chat call used a tool outside Chat's limits: why. The call is
    /// stopped.
    pub violation: Option<String>,
    /// What the call used, as its stream says by the end: Claude Code's
    /// `result` gives tokens and its own cost; Codex and Gemini give tokens
    /// where their stream has them, and no cost (nor Grok, whose stream is
    /// Claude's shape but whose figure isn't Claude Code's list price).
    pub usage: crate::cost::Usage,
}

impl Reader {
    pub fn new(model: &ModelId, mode: Mode) -> Reader {
        Reader { backend: model.backend, mode, model: model.model.clone(), said: false, violation: None, usage: crate::cost::Usage::default() }
    }

    /// The answering model's written name.
    fn done(&self) -> Event {
        Event::Done { model: ModelId::new(self.backend, &self.model).name() }
    }

    fn text(&mut self, text: &str, delta: bool) -> Option<Event> {
        if text.trim().is_empty() && !delta {
            return None;
        }
        let out = if self.said && !delta { format!("\n\n{}", text.trim()) } else { text.to_string() };
        self.said = true;
        Some(Event::Text(out))
    }

    /// Marks a tool Chat may not use.
    fn forbid(&mut self, tool: &str) {
        if self.mode == Mode::Chat && self.violation.is_none() {
            self.violation = Some(format!("{} used {tool}, which the Navigator isn't allowed (it only reads the library); stopped", self.backend.label()));
        }
    }

    pub fn line(&mut self, line: &str) -> Vec<Event> {
        let Ok(event) = serde_json::from_str::<Value>(line) else { return Vec::new() };
        match self.backend {
            Backend::Claude | Backend::Grok => self.messages(&event),
            Backend::Codex => self.codex(&event),
            Backend::Gemini => self.gemini(&event),
            Backend::Custom => Vec::new(),
        }
    }

    /// Claude Code's `stream-json`, and Grok's `streaming-messages-json`
    /// (the same shape).
    fn messages(&mut self, event: &Value) -> Vec<Event> {
        let mut out = Vec::new();
        let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        match event.get("type").and_then(Value::as_str) {
            Some("system") if text(event, "subtype") == "init" => {
                let model = text(event, "model");
                if !model.is_empty() && model != "unknown" {
                    self.model = model;
                }
            }
            Some("assistant") => {
                for item in event.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default() {
                    match item.get("type").and_then(Value::as_str) {
                        Some("text") => out.extend(self.text(&text(&item, "text"), false)),
                        Some("tool_use") => {
                            let name = text(&item, "name");
                            let input = item.get("input").cloned().unwrap_or(Value::Null);
                            let allowed = ["Read", "Glob", "Grep", "Bash", "read_file", "list_dir", "grep"];
                            if !allowed.contains(&name.as_str()) {
                                self.forbid(&name);
                            }
                            out.extend(step(&name, &input).map(Event::Step));
                        }
                        // Grok's backend web search, inline.
                        Some("server_tool_use") => {
                            self.forbid("web search");
                            out.push(Event::Step(format!("Searching: {}", item.pointer("/input/query").and_then(Value::as_str).unwrap_or(""))));
                        }
                        _ => {}
                    }
                }
            }
            Some("result") => {
                if let Some(mut usage) = crate::cost::Usage::from_claude_result(event) {
                    if self.backend != Backend::Claude {
                        usage.cost = None;
                    }
                    self.usage = usage;
                }
                let ok = text(event, "subtype") == "success" && !event.get("is_error").and_then(Value::as_bool).unwrap_or(false);
                if ok {
                    // The reply came as assistant text; a result without any
                    // gives its own.
                    if !self.said {
                        out.extend(self.text(&text(event, "result"), false));
                    }
                    out.push(self.done());
                } else {
                    let why = text(event, "result");
                    let errors = event.get("errors").and_then(Value::as_array).map(|e| e.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("; ")).unwrap_or_default();
                    out.push(Event::Error(if !why.trim().is_empty() { why } else if !errors.is_empty() { errors } else { format!("{} stopped with an error", self.backend.label()) }));
                }
            }
            _ => {}
        }
        out
    }

    /// Codex's `exec --json` events.
    fn codex(&mut self, event: &Value) -> Vec<Event> {
        let mut out = Vec::new();
        let text = |v: &Value, pointer: &str| v.pointer(pointer).and_then(Value::as_str).unwrap_or("").to_string();
        let kind = text(event, "/type");
        let item = text(event, "/item/type");
        match (kind.as_str(), item.as_str()) {
            ("item.started", "command_execution") => {
                let command = unwrap_shell(&text(event, "/item/command"));
                out.extend(step("Bash", &serde_json::json!({ "command": command })).map(Event::Step));
            }
            ("item.completed", "agent_message") => out.extend(self.text(&text(event, "/item/text"), false)),
            ("item.started" | "item.completed", "web_search") => {
                self.forbid("web search");
                out.push(Event::Step(format!("Searching: {}", text(event, "/item/query"))));
            }
            ("item.completed", "file_change") if text(event, "/item/status") != "failed" => self.forbid("a file edit"),
            ("item.started" | "item.completed", "mcp_tool_call") => self.forbid("an MCP tool"),
            // Anything else Codex does (a newer item type, a failed edit
            // attempt) isn't reading: Chat lets only these through.
            ("item.started" | "item.updated" | "item.completed", other) if !other.is_empty() && !["command_execution", "agent_message", "reasoning", "todo_list", "error"].contains(&other) => self.forbid(&format!("a {other} step")),
            ("turn.completed", _) => {
                // Codex's input count includes what came from its cache.
                let n = |key: &str| event.pointer(&format!("/usage/{key}")).and_then(Value::as_u64).unwrap_or(0);
                let cached = n("cached_input_tokens");
                self.usage = crate::cost::Usage { input: n("input_tokens").saturating_sub(cached), output: n("output_tokens"), cache_read: cached, cache_write: 0, cost: None };
                out.push(self.done());
            }
            ("turn.failed", _) => out.push(Event::Error(non_empty(text(event, "/error/message"), "Codex stopped with an error"))),
            ("error", _) => out.push(Event::Error(non_empty(text(event, "/message"), "Codex stopped with an error"))),
            _ => {}
        }
        out
    }

    /// Gemini's (`antigravity`) `stream-json` events.
    fn gemini(&mut self, event: &Value) -> Vec<Event> {
        let mut out = Vec::new();
        let text = |v: &Value, pointer: &str| v.pointer(pointer).and_then(Value::as_str).unwrap_or("").to_string();
        match text(event, "/event").as_str() {
            "init" => {
                let model = text(event, "/init/model");
                if !model.is_empty() {
                    self.model = model;
                }
            }
            "step_update" => {
                let s = event.get("step_update").cloned().unwrap_or(Value::Null);
                match text(&s, "/step_type").as_str() {
                    "agent_response" => {
                        let delta = text(&s, "/text_delta");
                        if !delta.is_empty() {
                            out.extend(self.text(&delta, true));
                        }
                    }
                    "tool" if text(&s, "/state") == "DONE" => {
                        let name = text(&s, "/tool_name");
                        let refused = s.pointer("/tool_info/error").is_some();
                        let reading = ["view_file", "list_dir", "grep_search", "find_by_name", "codebase_search", "view_content_chunk"];
                        if !refused && !reading.contains(&name.as_str()) {
                            self.forbid(&name);
                        }
                        let input = s.pointer("/tool_info/parameters").cloned().unwrap_or(Value::Null);
                        let shown = match name.as_str() {
                            "view_file" | "view_content_chunk" => step("Read", &serde_json::json!({ "file_path": input.get("AbsolutePath").or(input.get("path")).cloned().unwrap_or(Value::Null) })),
                            "list_dir" | "grep_search" | "find_by_name" | "codebase_search" => step("Grep", &input),
                            "run_command" => step("Bash", &serde_json::json!({ "command": input.get("CommandLine").cloned().unwrap_or(Value::Null) })),
                            "search_web" => Some(format!("Searching: {}", input.get("query").and_then(Value::as_str).unwrap_or(""))),
                            _ => None,
                        };
                        out.extend(shown.map(|s| if refused { format!("Refused: {s}") } else { s }).map(Event::Step));
                    }
                    _ => {}
                }
            }
            "result" => {
                // Tokens where its stream gives them (its sample's `usage` is
                // empty); never a cost.
                self.usage = crate::cost::Usage::tokens_of(event.pointer("/result/usage"));
                if text(event, "/result/status") == "SUCCESS" {
                    if !self.said {
                        out.extend(self.text(&text(event, "/result/response"), false));
                    }
                    out.push(self.done());
                } else {
                    let why = text(event, "/result/error/message");
                    let why = if why.is_empty() { text(event, "/result/error") } else { why };
                    let why = if why.to_lowercase().contains("authentication required") { format!("Gemini isn't signed in ({})", Backend::Gemini.sign_in_hint()) } else { why };
                    out.push(Event::Error(non_empty(why, &format!("Gemini stopped ({})", text(event, "/result/status")))));
                }
            }
            _ => {}
        }
        out
    }
}

fn non_empty(text: String, otherwise: &str) -> String {
    if text.trim().is_empty() {
        otherwise.to_string()
    } else {
        text
    }
}

/// Codex shows a shell command as `bash -lc '…'`: the inside.
pub(super) fn unwrap_shell(command: &str) -> String {
    for shell in ["bash -lc ", "bash -c ", "sh -c ", "/bin/bash -lc ", "/bin/sh -c "] {
        if let Some(rest) = command.strip_prefix(shell) {
            let rest = rest.trim();
            for q in ['\'', '"'] {
                if let Some(inner) = rest.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
                    return inner.to_string();
                }
            }
            return rest.to_string();
        }
    }
    command.to_string()
}

/// One short line for a tool call, in the words today's agent cards use.
pub(super) fn step(name: &str, input: &Value) -> Option<String> {
    let name = match name {
        "read_file" => "Read",
        "list_dir" | "grep" => "Grep",
        "run_terminal_cmd" | "run_terminal_command" => "Bash",
        "web_search" => "WebSearch",
        "web_fetch" => "WebFetch",
        other => other,
    };
    // Grok's read tool names its file `path`.
    let input = match (name, input.get("file_path"), input.get("path")) {
        ("Read", None, Some(path)) => serde_json::json!({ "file_path": path }),
        _ => input.clone(),
    };
    crate::agents::describe(name, &input)
}
