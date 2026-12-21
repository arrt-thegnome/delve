//! The estimated model cost so far: the shared JSONL ledger written once
//! per finished model call, and what Delve reads back from it for the top
//! bar, the cards, the run log, the debrief and the chat.
//!
//! The ledger defaults to `$XDG_STATE_HOME/delve/cost.jsonl` (overridable
//! via `$DELVE_COST_LEDGER` or `cost_ledger` in `config.toml`). Each line is
//! one JSON object, appended in a single `write` on a file opened with
//! `O_APPEND`, so two apps writing at once never interleave.
//!
//! The figures are the backend's own estimates (Claude Code's
//! `total_cost_usd`, at API list prices), never priced here. A call whose
//! cost isn't known is `cost: None`, shown as "cost unknown" and never
//! counted as $0; totals say how many they leave out.

use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Delve's name in the ledger.
pub const APP: &str = "delve";

/// Local midnight starting Nov 27 2026 (EST), the day the ledger began.
/// Runs that ended before it are left to the run-folder fallback so the
/// ledger isn't back-filled.
pub const LEDGER_FROM: u64 = 1_795_755_600;

/// The most of a run's log read to find its last line.
const TAIL: u64 = 1024 * 1024;

/// What one call used, as its backend said: tokens (0 where it didn't
/// say) and its own cost estimate, if it gave one.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// The backend's own estimate in US dollars (Claude Code's
    /// `total_cost_usd`, at list price); None when it gave none.
    pub cost: Option<f64>,
}

impl Usage {
    /// From a Claude Code `result` line: its `usage` and `total_cost_usd`.
    /// None for any other line.
    pub fn from_claude_result(event: &Value) -> Option<Usage> {
        if event.get("type").and_then(Value::as_str) != Some("result") {
            return None;
        }
        let mut usage = Usage::tokens_of(event.get("usage"));
        usage.cost = event.get("total_cost_usd").and_then(Value::as_f64).filter(|c| c.is_finite() && *c >= 0.0);
        Some(usage)
    }

    /// Anthropic-shaped token counts (`input_tokens`, `output_tokens`,
    /// `cache_read_input_tokens`, `cache_creation_input_tokens`); 0 for any
    /// it doesn't have. No cost.
    pub fn tokens_of(usage: Option<&Value>) -> Usage {
        let n = |key: &str| usage.and_then(|u| u.get(key)).and_then(Value::as_u64).unwrap_or(0);
        Usage { input: n("input_tokens"), output: n("output_tokens"), cache_read: n("cache_read_input_tokens"), cache_write: n("cache_creation_input_tokens"), cost: None }
    }

    pub fn tokens(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }
}

/// One ledger line.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Unix seconds when the call finished.
    pub t: u64,
    pub app: String,
    /// Delve's: `chat`, `agent`, `expand`, `ask`, `reply`.
    pub what: String,
    /// `backend/model`.
    pub model: String,
    /// The run folder's name, for agent runs.
    pub run: Option<String>,
    pub usage: Usage,
}

impl Line {
    /// One of Delve's.
    pub fn delve(t: u64, what: &str, model: &str, run: Option<&str>, usage: Usage) -> Line {
        Line { t, app: APP.into(), what: what.into(), model: model.into(), run: run.map(str::to_string), usage }
    }

    /// The line as written, without its newline. `basis` is `list` with a
    /// cost (Claude Code's own figures are at list price), null without.
    pub fn json(&self) -> String {
        let u = &self.usage;
        let mut out = serde_json::json!({
            "t": self.t, "app": self.app, "what": self.what, "model": self.model,
            "input": u.input, "output": u.output, "cache_read": u.cache_read, "cache_write": u.cache_write,
            "cost_usd": u.cost, "basis": u.cost.map(|_| "list"),
        });
        if let Some(run) = &self.run {
            out["run"] = Value::String(run.clone());
        }
        out.to_string()
    }

    /// A line read back; None when it isn't one.
    pub fn parse(text: &str) -> Option<Line> {
        let v: Value = serde_json::from_str(text).ok()?;
        let s = |key: &str| v.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let n = |key: &str| v.get(key).and_then(Value::as_u64).unwrap_or(0);
        Some(Line {
            // Another app may write seconds as a float (Python's time.time()).
            t: v.get("t").and_then(|t| t.as_u64().or_else(|| t.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64)))?,
            app: s("app"),
            what: s("what"),
            model: s("model"),
            run: v.get("run").and_then(Value::as_str).map(str::to_string),
            usage: Usage { input: n("input"), output: n("output"), cache_read: n("cache_read"), cache_write: n("cache_write"), cost: v.get("cost_usd").and_then(Value::as_f64) },
        })
    }
}

/// The cost ledger file: `$DELVE_COST_LEDGER`, else `config.toml`'s
/// `cost_ledger`, else `$XDG_STATE_HOME/delve/cost.jsonl`. When a thread
/// overrides `state::home()` (e.g. `delve shot --state-dir`), stays inside
/// that isolated state folder.
pub fn ledger_file() -> PathBuf {
    let state_home = crate::state::home();
    if crate::state::is_overridden() {
        return state_home.join("delve/cost.jsonl");
    }
    let env = std::env::var_os("DELVE_COST_LEDGER");
    crate::config::load().resolve_cost_ledger(env.as_deref(), &state_home)
}

/// Appends `line` to the ledger at `path` in one write (`O_APPEND`),
/// making its folder if it's missing.
pub fn append(path: &Path, line: &Line) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("can't make {}: {e}", dir.display()))?;
    }
    let mut file = fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| format!("can't open {}: {e}", path.display()))?;
    file.write_all(format!("{}\n", line.json()).as_bytes()).map_err(|e| format!("can't write {}: {e}", path.display()))
}

/// Every line in the ledger at `path` (none when it's missing); lines that
/// don't read are skipped.
pub fn read(path: &Path) -> Vec<Line> {
    let Ok(bytes) = fs::read(path) else { return Vec::new() };
    String::from_utf8_lossy(&bytes).lines().filter_map(Line::parse).collect()
}

/// A run folder's last log line, read from its tail.
fn last_line(log: &Path) -> Option<String> {
    let mut file = fs::File::open(log).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL))).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    String::from_utf8_lossy(&bytes).lines().rev().find(|l| !l.trim().is_empty()).map(str::to_string)
}

/// `request.json`'s mode as the ledger's `what`: `agent` for a free
/// request (`reply` when it answers an earlier run), else its mode.
pub fn what_of(meta: &Value) -> String {
    match meta.get("mode").and_then(Value::as_str) {
        None | Some("free") if meta.get("reply_to").is_some() => "reply".into(),
        None | Some("free") | Some("") => "agent".into(),
        Some(mode) => mode.to_string(),
    }
}

/// A line for each Delve run folder under `root` whose last log line is a
/// Claude Code result, unless `known` has its name: runs from before the
/// ledger (its time is the log's).
pub fn delve_runs(root: &Path, known: &HashSet<String>) -> Vec<Line> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut out = Vec::new();
    for dir in entries.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_dir()) {
        let Some(name) = dir.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        if known.contains(&name) {
            continue;
        }
        let log = dir.join("log.jsonl");
        let Some(usage) = last_line(&log).and_then(|l| serde_json::from_str::<Value>(&l).ok()).and_then(|v| Usage::from_claude_result(&v)) else { continue };
        let meta = fs::read_to_string(dir.join("request.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
        let t = fs::metadata(&log).ok().and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let model = meta.get("model").and_then(Value::as_str).unwrap_or("claude/?");
        // The script names a free run "agent" whether or not it replied.
        let what = match meta.get("mode").and_then(Value::as_str) {
            None | Some("free") | Some("") => "agent".to_string(),
            Some(mode) => mode.to_string(),
        };
        out.push(Line::delve(t, &what, model, Some(&name), usage));
    }
    out
}

/// Every call the figures count: the ledger, plus Delve's run folders it
/// doesn't have (by run name).
pub fn all_lines(ledger: &Path, runs: &Path) -> Vec<Line> {
    let mut lines = read(ledger);
    let known: HashSet<String> = lines.iter().filter(|l| l.app == APP).filter_map(|l| l.run.clone()).collect();
    lines.extend(delve_runs(runs, &known));
    lines
}

/// A sum of calls: what's priced, and how many aren't.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Total {
    pub cost: f64,
    pub calls: usize,
    /// Calls with no cost (never counted as $0).
    pub unpriced: usize,
    pub tokens: u64,
    /// Some of it is another app's.
    pub other_apps: bool,
}

impl Total {
    pub fn add(&mut self, app: &str, usage: &Usage) {
        self.calls += 1;
        self.tokens += usage.tokens();
        match usage.cost {
            Some(c) => self.cost += c,
            None => self.unpriced += 1,
        }
        self.other_apps |= app != APP;
    }

    /// The lines at or after `since` (Unix seconds).
    pub fn since(lines: &[Line], since: u64) -> Total {
        let mut total = Total::default();
        for line in lines.iter().filter(|l| l.t >= since) {
            total.add(&line.app, &line.usage);
        }
        total
    }

    /// "≈ $6.83", or "cost unknown" when every call in it is unpriced.
    pub fn words(&self) -> String {
        if self.calls > 0 && self.unpriced == self.calls {
            return "cost unknown".into();
        }
        money(self.cost)
    }

    /// " + 2 not priced" (the script's words), or nothing.
    pub fn not_priced(&self) -> String {
        if self.unpriced == 0 {
            String::new()
        } else {
            format!(" + {} not priced", self.unpriced)
        }
    }
}

/// Formats a dollar amount as `"≈ $1,234.56"`.
pub fn money(x: f64) -> String {
    let cents = (x * 100.0).round().max(0.0) as u64;
    let (dollars, cents) = (cents / 100, cents % 100);
    let digits = dollars.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    format!("≈ ${grouped}.{cents:02}")
}

/// One call's figure: "≈ $1.17", or "cost unknown".
pub fn call_words(usage: Option<&Usage>) -> String {
    match usage.and_then(|u| u.cost) {
        Some(c) => money(c),
        None => "cost unknown".into(),
    }
}

/// One call's figure in full, for a tooltip: "≈ $1.1724, est. at list
/// price (Claude Code's own figure) · 1.4M tokens", or why it's unknown.
pub fn call_detail(usage: Option<&Usage>) -> String {
    match usage {
        Some(u) if u.cost.is_some() => format!("{}, est. at list price (the backend's own figure, not money billed) · {}", money(u.cost.unwrap_or(0.0)), tokens_words(u.tokens())),
        Some(u) if u.tokens() > 0 => format!("Cost unknown: the backend gave no estimate · {}", tokens_words(u.tokens())),
        _ => "Cost unknown: the backend gave no figure (a stopped run says nothing)".into(),
    }
}

/// "1.42M tokens", "8.3k tokens", "120 tokens".
pub fn tokens_words(n: u64) -> String {
    match n {
        0..=999 => format!("{n} tokens"),
        1_000..=999_999 => format!("{:.1}k tokens", n as f64 / 1e3),
        _ => format!("{:.2}M tokens", n as f64 / 1e6),
    }
}

/// What the window shows: today (from local midnight) and since it opened,
/// read again only when the ledger or the runs change.
#[derive(Debug, Clone, Default)]
pub struct Board {
    /// The ledger to read; None: nothing is read (tests, and shots unless
    /// asked).
    pub ledger: Option<PathBuf>,
    /// The run folders read for runs the ledger doesn't have.
    pub runs: PathBuf,
    /// When the window opened (Unix seconds).
    pub opened: u64,
    pub today: Total,
    pub since_open: Total,
    /// What was read last: the ledger's size and time, and the runs' key.
    seen: Option<(u64, u64, u64)>,
    /// The day `today` was summed for.
    day: u64,
    /// The ledger couldn't be written: why (said once on the window's
    /// screen; the app carries on).
    pub problem: Option<String>,
}

impl Board {
    pub fn new(ledger: Option<PathBuf>, runs: PathBuf, opened: u64) -> Board {
        Board { ledger, runs, opened, ..Board::default() }
    }

    /// Reads again if the ledger changed, the runs changed (`runs_key`,
    /// e.g. how many have finished), or the day turned. True when the
    /// figures changed.
    pub fn refresh(&mut self, today_start: u64, runs_key: u64) -> bool {
        let Some(ledger) = &self.ledger else { return false };
        let meta = fs::metadata(ledger).ok();
        let size = meta.as_ref().map_or(0, |m| m.len());
        let time = meta.and_then(|m| m.modified().ok()).and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
        let seen = Some((size, time, runs_key));
        if seen == self.seen && self.day == today_start {
            return false;
        }
        self.seen = seen;
        self.day = today_start;
        let lines = all_lines(ledger, &self.runs);
        let (today, since_open) = (Total::since(&lines, today_start), Total::since(&lines, self.opened));
        let changed = today != self.today || since_open != self.since_open;
        self.today = today;
        self.since_open = since_open;
        changed
    }

    /// The top bar's readout: "≈ $6.83 TODAY", "· ALL APPS" when another
    /// app's spend is in it.
    pub fn readout(&self) -> String {
        let mut out = format!("{} TODAY", self.today.words().to_uppercase());
        if self.today.other_apps {
            out.push_str(" · ALL APPS");
        }
        out
    }

    /// The readout's tooltip and the panel's line when it's clicked.
    pub fn detail(&self) -> String {
        let apps = if self.today.other_apps { "all apps" } else { "Delve" };
        let mut out = format!("Today {} ({apps}), est. at list price, not money billed · since open {}", self.today.words(), self.since_open.words());
        let unpriced = self.today.unpriced;
        if unpriced > 0 {
            out.push_str(&format!(" · + {unpriced} call{} not priced", if unpriced == 1 { "" } else { "s" }));
        }
        out
    }
}

/// The `delve cost` report: today, this week (from Monday) and this month,
/// Delve's calls only, by model.
pub fn report(lines: &[Line], midnight: u64, monday: u64, first: u64) -> String {
    let mine: Vec<&Line> = lines.iter().filter(|l| l.app == APP).collect();
    let mut out = String::from("Estimated cost at API list prices (backend figures), not money billed. Delve's calls only.\n\n");
    for (label, start) in [("Today", midnight), ("This week", monday), ("This month", first)] {
        let rows: Vec<&Line> = mine.iter().copied().filter(|l| l.t >= start).collect();
        let mut total = Total::default();
        for r in &rows {
            total.add(&r.app, &r.usage);
        }
        out.push_str(&format!("{label:<12} {:>12}  {:>4} calls  {:>7.2}M tokens{}\n", money(total.cost), total.calls, total.tokens as f64 / 1e6, total.not_priced()));
        let mut models: Vec<(String, Total)> = Vec::new();
        for r in &rows {
            match models.iter_mut().find(|(m, _)| *m == r.model) {
                Some((_, t)) => t.add(&r.app, &r.usage),
                None => {
                    let mut t = Total::default();
                    t.add(&r.app, &r.usage);
                    models.push((r.model.clone(), t));
                }
            }
        }
        models.sort_by(|a, b| b.1.cost.partial_cmp(&a.1.cost).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.0.cmp(&b.0)));
        for (model, t) in models {
            out.push_str(&format!("  {APP:<11} {:>12}  {:>4} calls  {model}\n", money(t.cost), t.calls));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> crate::testdir::TestDir {
        crate::testdir::TestDir::new(&format!("cost-{name}"))
    }

    /// A real Claude Code run's closing line (Nov 27 2026; its answer cut).
    const RUN_RESULT: &str = include_str!("models/claude-run-result.jsonl");

    #[test]
    fn a_real_result_becomes_a_ledger_line() {
        let event: Value = serde_json::from_str(RUN_RESULT.trim()).unwrap();
        let usage = Usage::from_claude_result(&event).unwrap();
        assert_eq!(usage, Usage { input: 6, output: 1301, cache_read: 40086, cache_write: 12887, cost: Some(0.1010972) });
        let line = Line::delve(1795828846, "agent", "claude/claude-opus-5-5", Some("1795828547"), usage);
        let json = line.json();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(v["app"], "delve");
        assert_eq!(v["what"], "agent");
        assert_eq!(v["run"], "1795828547");
        assert_eq!(v["cost_usd"], 0.1010972);
        assert_eq!(v["basis"], "list");
        assert_eq!(v["cache_write"], 12887);
        assert_eq!(Line::parse(&json), Some(line));
        // Not a result: nothing.
        assert_eq!(Usage::from_claude_result(&serde_json::json!({ "type": "assistant" })), None);
    }

    #[test]
    fn the_chat_sample_has_no_cost_and_says_so() {
        // The saved chat stream's result carries no total_cost_usd (an
        // older Claude Code): a null cost, never $0.
        let last = include_str!("models/claude-chat.jsonl").lines().rev().find(|l| l.contains("\"type\":\"result\"")).unwrap();
        let usage = Usage::from_claude_result(&serde_json::from_str(last).unwrap()).unwrap();
        assert_eq!(usage.cost, None);
        let json = Line::delve(1, "chat", "claude/claude-haiku-5-5", None, usage).json();
        let v: Value = serde_json::from_str(&json).unwrap();
        assert!(v["cost_usd"].is_null() && v["basis"].is_null() && v.get("run").is_none());
        assert_eq!(call_words(Some(&usage)), "cost unknown");
    }

    #[test]
    fn lines_append_whole_and_read_back() {
        let dir = folder("append");
        let path = dir.join("delve/model-cost.jsonl");
        let a = Line::delve(10, "chat", "codex/gpt-5.5", None, Usage { input: 5, ..Usage::default() });
        let b = Line::delve(20, "ask", "claude/claude-opus-5-5", Some("20"), Usage { cost: Some(0.5), ..Usage::default() });
        append(&path, &a).unwrap();
        // Another app's line, and a broken one, in between.
        let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"{\"t\":15,\"app\":\"songbook\",\"what\":\"draft\",\"model\":\"claude/x\",\"cost_usd\":0.25}\nnot json\n").unwrap();
        append(&path, &b).unwrap();
        let lines = read(&path);
        assert_eq!(lines.len(), 3);
        assert_eq!((lines[0].clone(), lines[2].clone()), (a, b));
        assert_eq!(lines[1].app, "songbook");
        // A float time (as Python writes it) still counts, as the script counts it.
        assert_eq!(Line::parse(r#"{"t":1795828846.73,"app":"songbook","cost_usd":0.1}"#).map(|l| l.t), Some(1795828846));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn totals_count_unpriced_apart() {
        let lines = vec![
            Line::delve(100, "agent", "m", Some("1"), Usage { cost: Some(1.17), ..Usage::default() }),
            Line::delve(200, "chat", "codex/gpt-5.5", None, Usage { input: 30, ..Usage::default() }),
            Line::delve(300, "chat", "grok/default", None, Usage::default()),
            Line::delve(400, "chat", "claude/s", None, Usage { cost: Some(0.03), ..Usage::default() }),
        ];
        let t = Total::since(&lines, 0);
        assert_eq!((t.calls, t.unpriced, t.other_apps), (4, 2, false));
        assert!((t.cost - 1.20).abs() < 1e-9);
        assert_eq!(t.words(), "≈ $1.20");
        assert_eq!(t.not_priced(), " + 2 not priced");
        // Only unpriced calls: "cost unknown", never $0.00.
        let only = Total::since(&lines[1..3], 0);
        assert_eq!(only.words(), "cost unknown");
        assert_eq!(Total::since(&lines, 250).not_priced(), " + 1 not priced");
        assert_eq!(Total::since(&lines, 500).words(), "≈ $0.00", "no calls at all is a known zero");
        assert_eq!(money(1234.567), "≈ $1,234.57");
        assert_eq!(money(0.004), "≈ $0.00");
    }

    #[test]
    fn today_and_since_open_across_midnight() {
        let dir = folder("midnight");
        let ledger = dir.join("ledger.jsonl");
        // Midnight at 86400 * 20; the window opened at 23:00 the day before.
        let midnight = 86_400 * 20;
        let opened = midnight - 3600;
        for (t, cost, app) in [(midnight - 7200, Some(2.0), "delve"), (midnight - 600, Some(1.0), "delve"), (midnight + 60, Some(0.5), "songbook"), (midnight + 120, None, "delve")] {
            let line = Line { app: app.into(), ..Line::delve(t, "chat", "m", None, Usage { cost, ..Usage::default() }) };
            append(&ledger, &line).unwrap();
        }
        let mut board = Board::new(Some(ledger.clone()), dir.join("runs"), opened);
        assert!(board.refresh(midnight, 0));
        assert!((board.today.cost - 0.5).abs() < 1e-9 && board.today.unpriced == 1 && board.today.other_apps);
        assert!((board.since_open.cost - 1.5).abs() < 1e-9, "since open crosses midnight: {:?}", board.since_open);
        assert_eq!(board.readout(), "≈ $0.50 TODAY · ALL APPS");
        assert_eq!(board.detail(), "Today ≈ $0.50 (all apps), est. at list price, not money billed · since open ≈ $1.50 · + 1 call not priced");
        // Nothing changed: not read again.
        assert!(!board.refresh(midnight, 0));
        // A minute before midnight, the day's total held the earlier two.
        let earlier: Vec<Line> = read(&ledger).into_iter().filter(|l| l.t < midnight).collect();
        let day_before = Total::since(&earlier, midnight - 86_400);
        assert!((day_before.cost - 3.0).abs() < 1e-9 && !day_before.other_apps && day_before.unpriced == 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_run_folders_count_unless_the_ledger_has_them() {
        let dir = folder("runs");
        let runs = dir.join("agents");
        for (id, mode) in [("100", "expand"), ("200", "free"), ("300", "ask")] {
            let run = runs.join(id);
            fs::create_dir_all(&run).unwrap();
            fs::write(run.join("request.json"), serde_json::json!({ "mode": mode, "model": "claude/claude-opus-5-5" }).to_string()).unwrap();
            fs::write(run.join("log.jsonl"), format!("{{\"type\":\"assistant\"}}\n{}", RUN_RESULT)).unwrap();
        }
        // One that never ended: no line.
        fs::create_dir_all(runs.join("400")).unwrap();
        fs::write(runs.join("400/log.jsonl"), "{\"type\":\"assistant\"}\n").unwrap();
        let ledger = dir.join("ledger.jsonl");
        append(&ledger, &Line::delve(5, "expand", "claude/claude-opus-5-5", Some("100"), Usage { cost: Some(9.0), ..Usage::default() })).unwrap();
        let lines = all_lines(&ledger, &runs);
        assert_eq!(lines.len(), 3, "100 from the ledger, 200 and 300 from their folders");
        let mut whats: Vec<(Option<String>, String)> = lines.iter().map(|l| (l.run.clone(), l.what.clone())).collect();
        whats.sort();
        assert_eq!(whats, [(Some("100".into()), "expand".into()), (Some("200".into()), "agent".into()), (Some("300".into()), "ask".into())]);
        assert!((Total::since(&lines, 0).cost - (9.0 + 2.0 * 0.1010972)).abs() < 1e-9);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_a_run_is_called() {
        assert_eq!(what_of(&serde_json::json!({ "mode": "free" })), "agent");
        assert_eq!(what_of(&serde_json::json!({})), "agent");
        assert_eq!(what_of(&serde_json::json!({ "mode": "free", "reply_to": "1" })), "reply");
        assert_eq!(what_of(&serde_json::json!({ "mode": "expand" })), "expand");
        assert_eq!(what_of(&serde_json::json!({ "mode": "ask" })), "ask");
    }

    #[test]
    fn the_report_is_delves_alone() {
        let lines = vec![
            Line::delve(100, "agent", "claude/claude-opus-5-5", Some("1"), Usage { output: 2_000_000, cost: Some(1.5), ..Usage::default() }),
            Line::delve(50, "chat", "codex/gpt-5.5", None, Usage::default()),
            Line { app: "songbook".into(), ..Line::delve(100, "draft", "claude/x", None, Usage { cost: Some(4.0), ..Usage::default() }) },
        ];
        let out = report(&lines, 60, 40, 0);
        // The script's columns: label 12 wide, then the money 12 wide.
        assert!(out.contains(&format!("{:<12} {:>12}  {:>4} calls  {:>7.2}M tokens\n", "Today", "≈ $1.50", 1, 2.0)), "{out}");
        let flat = out.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(flat.contains("Today ≈ $1.50 1 calls 2.00M tokens delve ≈ $1.50 1 calls claude/claude-opus-5-5 This week ≈ $1.50 2 calls 2.00M tokens + 1 not priced"), "{out}");
        assert!(!out.contains("songbook") && !out.contains("$5.50"));
    }
}
