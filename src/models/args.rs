//! Each backend's command line (`spec`, a pure function, tested): Claude
//! Code's, Codex's (with its sandbox profile), Gemini's and Grok's flags.
//! Moved out of `models/mod.rs`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{lock_refusal, lockable, prompt, Backend, Call, Mode, ModelId, ARGUMENT_MAX};

/// How a backend is started: the program, its arguments, the environment
/// it's given beyond Delve's own (PATH is added by `start`), and where.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(String, OsString)>,
    pub cwd: PathBuf,
}

/// Where a call runs: the program found for it, an empty folder of its own
/// (`work`), and the folder `delve` is in (so a sandbox can let it run).
pub struct Places<'a> {
    pub program: &'a Path,
    pub work: &'a Path,
    pub delve: &'a Path,
}

/// The command a call is started with. Pure: tested on its flags.
pub fn spec(call: &Call, model: &ModelId, places: &Places) -> Result<Spec, String> {
    if !lockable(model.backend, call.mode) {
        return Err(lock_refusal(model.backend, call.mode));
    }
    let message = prompt(call);
    let mut env = vec![
        ("DELVE_MODEL".to_string(), OsString::from(model.name())),
        ("DELVE_DIR".to_string(), call.research.clone().into_os_string()),
        // `delve` refuses any other folder, and the user's run commands.
        ("DELVE_AGENT".to_string(), call.research.clone().into_os_string()),
    ];
    if call.mode == Mode::Chat {
        // And under Chat, every writing command too.
        env.push(("DELVE_READ_ONLY".to_string(), "1".into()));
    }
    let (args, cwd) = match model.backend {
        Backend::Claude => (claude_args(call.mode, &message, &call.instructions, &call.research, model), places.work.to_path_buf()),
        Backend::Codex => (codex_args(&message, &call.instructions, &call.research, model, places)?, places.work.to_path_buf()),
        Backend::Gemini => (gemini_args(&format!("{}\n\n---\n\n{message}", call.instructions), &call.research, model), places.work.to_path_buf()),
        // Grok's strict sandbox reads only its working folder (and the
        // system), so it works in the library itself.
        Backend::Grok => (grok_args(call.mode, &message, &call.instructions, &call.research, model), call.research.clone()),
        Backend::Custom => return Err("custom model backends do not use built-in CLI specs".into()),
    };
    if let Some(long) = args.iter().find(|a| a.len() > ARGUMENT_MAX) {
        return Err(format!("the message is too long to send ({} KB); start a new chat", long.len() / 1000));
    }
    Ok(Spec { program: places.program.to_path_buf(), args, env, cwd })
}

/// Claude Code's flags. Expand and Ask: exactly today's agents' lock (web,
/// reading, `delve` commands). Chat: read-only `delve` commands and
/// reading, no web.
pub fn claude_args(mode: Mode, message: &str, instructions: &str, research: &Path, model: &ModelId) -> Vec<OsString> {
    let (tools, allowed): (&str, &[&str]) = match mode {
        // Read, Glob and Grep get no allow rule: Claude Code lets them read
        // the working folders (the call's own folder and the library, by
        // --add-dir) without asking, and dontAsk refuses them anywhere
        // else (reading is limited to the library).
        Mode::Chat => ("Bash,Read,Glob,Grep", &["Bash(delve show *)", "Bash(delve scan)", "Bash(delve scan *)", "Bash(delve find *)", "Bash(delve health)", "Bash(delve health *)", "Bash(delve toread)", "Bash(delve toread *)"]),
        Mode::Expand | Mode::Ask => ("Bash,Read,Glob,Grep,WebSearch,WebFetch", &["Bash(delve *)", "WebSearch", "WebFetch"]),
    };
    let mut out: Vec<OsString> = ["-p", message, "--model", &model.model, "--restricted", "--tools", tools, "--allowedTools"].into_iter().map(OsString::from).collect();
    out.extend(allowed.iter().map(OsString::from));
    out.extend(["--permission-mode", "dontAsk", "--strict-mcp-config", "--disable-slash-commands", "--no-session-persistence", "--output-format", "stream-json", "--verbose"].map(OsString::from));
    out.extend(["--add-dir".into(), research.as_os_str().to_owned(), "--append-system-prompt".into(), instructions.into()]);
    out
}

/// Codex's features that add tools beyond the shell and reading: off.
const CODEX_OFF: [&str; 13] = ["apps", "plugins", "remote_plugin", "hooks", "browser_use", "browser_use_external", "computer_use", "in_app_browser", "image_generation", "multi_agent", "goals", "view_image", "skill_mcp_dependency_install"];

/// The Codex sandbox's permission profile for Chat: read the library, the
/// system's own files, Codex and `delve`; write nothing; no network.
pub(super) const CODEX_PROFILE: &str = "delve_read";

/// The profile's folders, as a TOML inline table (for `-c`).
pub fn codex_filesystem(research: &Path, places: &Places) -> String {
    // The sandbox starts Codex's own binary again inside it: its install
    // folder must be readable.
    let program = std::fs::canonicalize(places.program).unwrap_or_else(|_| places.program.to_path_buf());
    let install = program.parent().and_then(Path::parent).unwrap_or(Path::new("/")).to_path_buf();
    let mut entries = vec![(":minimal".to_string(), "read")];
    for path in [research, &install, places.delve, places.work] {
        let path = path.to_string_lossy().into_owned();
        if !entries.iter().any(|(p, _)| *p == path) {
            entries.push((path, "read"));
        }
    }
    let inner: Vec<String> = entries.iter().map(|(p, a)| format!("{}={}", toml_string(p), toml_string(a))).collect();
    format!("{{{}}}", inner.join(","))
}

/// Codex's flags (Chat only). Held by its OS sandbox, not by rules: a
/// permission profile that reads only the library (plus the system and
/// the two programs) and writes nothing, network off, web search off, no
/// approval asked, the user's config, rules, hooks and MCP servers not loaded.
fn codex_args(message: &str, instructions: &str, research: &Path, model: &ModelId, places: &Places) -> Result<Vec<OsString>, String> {
    let mut out: Vec<OsString> = ["exec", "--json", "--ephemeral", "--skip-git-repo-check", "--ignore-user-config", "--ignore-rules", "--color", "never", "-C"].into_iter().map(OsString::from).collect();
    out.push(places.work.as_os_str().to_owned());
    if let Some(m) = model.flag() {
        out.extend(["-m".into(), m.into()]);
    }
    let config = [
        format!("permissions.{CODEX_PROFILE}.filesystem={}", codex_filesystem(research, places)),
        format!("default_permissions={}", toml_string(CODEX_PROFILE)),
        "approval_policy=\"never\"".into(),
        "web_search=\"disabled\"".into(),
        "mcp_servers={}".into(),
        format!("developer_instructions={}", toml_string(instructions)),
    ];
    for c in config {
        out.extend(["-c".into(), c.into()]);
    }
    for feature in CODEX_OFF {
        out.extend(["--disable".into(), feature.into()]);
    }
    out.extend(["--".into(), message.into()]);
    Ok(out)
}

/// A TOML basic string.
pub(super) fn toml_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Gemini's settings for Chat, never saved: deny writing, commands, URLs,
/// the browser and MCP; read only the library; terminal sandbox on.
pub fn gemini_settings(research: &Path) -> Value {
    serde_json::json!({
        "permissions": {
            "allow": [format!("read_file({})", research.display())],
            "deny": ["write_file(*)", "command(*)", "read_url(*)", "execute_url(*)", "mcp(*)"],
        },
        "allowNonWorkspaceAccess": false,
        "toolPermission": "request-review",
        "enableTerminalSandbox": true,
        "disableSlashCommands": true,
    })
}

/// Gemini's flags (Chat only). `antigravity` has no system prompt flag, so
/// the instructions lead the message.
pub(super) fn gemini_args(message: &str, research: &Path, model: &ModelId) -> Vec<OsString> {
    let mut out: Vec<OsString> = vec!["-p".into(), message.into(), "--output-format".into(), "stream-json".into()];
    if let Some(m) = model.flag() {
        out.extend(["--model".into(), m.into()]);
    }
    out.extend(["--settings".into(), gemini_settings(research).to_string().into(), "--sandbox".into(), "--add-dir".into(), research.as_os_str().to_owned(), "--disable-slash-commands".into()]);
    out
}

/// Grok's flags. Chat: only its read, list and search tools, no shell, no
/// web, no subagents or memory, MCP denied, `dontAsk` (anything not
/// allowed is refused), the strict sandbox (reads the library and the
/// system, no network for commands). Expand and Ask (built, not offered
/// until a live test proves it): the shell too, allowed only for `delve`,
/// and the web.
pub(super) fn grok_args(mode: Mode, message: &str, instructions: &str, research: &Path, model: &ModelId) -> Vec<OsString> {
    let mut out: Vec<OsString> = vec!["-p".into(), message.into(), "--output-format".into(), "streaming-messages-json".into()];
    if let Some(m) = model.flag() {
        out.extend(["-m".into(), m.into()]);
    }
    let (tools, removed, allow, deny): (&str, &str, &[&str], &[&str]) = match mode {
        Mode::Chat => ("read_file,list_dir,grep", "run_terminal_cmd,search_replace,write,web_search,web_fetch,task,Agent", &[], &["Bash", "Edit", "Write", "WebFetch", "WebSearch", "MCPTool(*)", "Read(~/.grok/**)"]),
        Mode::Expand | Mode::Ask => ("read_file,list_dir,grep,run_terminal_cmd,web_search,web_fetch", "search_replace,write,task,Agent", &["Bash(delve *)", "WebSearch", "WebFetch"], &["Edit", "Write", "MCPTool(*)", "Read(~/.grok/**)", "Bash(touch*)", "Bash(mkdir*)"]),
    };
    out.extend(["--permission-mode", "dontAsk", "--tools", tools, "--disallowed-tools", removed, "--no-subagents", "--no-memory", "--no-plan", "--max-turns", "60", "--sandbox", "strict"].map(OsString::from));
    if mode == Mode::Chat {
        out.push("--disable-web-search".into());
    }
    for rule in allow {
        out.extend(["--allow".into(), (*rule).into()]);
    }
    for rule in deny {
        out.extend(["--deny".into(), (*rule).into()]);
    }
    out.extend(["--cwd".into(), research.as_os_str().to_owned(), "--rules".into(), instructions.into()]);
    out
}
