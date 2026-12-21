//! The model layer: one way to start any model Delve can talk to.
//!
//! Every call is a fresh process with the whole transcript, so the next
//! message can go to another model. Each backend (Claude Code, Codex,
//! Gemini through Google's `antigravity`, Grok) has an adapter here: the
//! command it's started with (`spec`, a pure function, tested), a reader
//! that turns its stream into `Event`s (`Reader`), a sign-in check
//! (`sign_in`), and `locked`: whether it can be held to a mode's limits.
//!
//! The limits: Chat reads the library and nothing else
//! (read-only `delve` commands and the library's files; no web, no
//! writes). Expand and Ask may also search and read the web, and write only
//! through `delve` commands. A backend that can't be held to Expand's and
//! Ask's limits chats only; `locked` says which, and README "Limits" says
//! why for each.
//!
//! Besides each CLI's own limits, Delve watches the stream: a Chat call
//! that uses a tool outside its limits is stopped at once (`Reader`'s
//! `violation`), so a gap in a CLI's settings shows as an error, not as a
//! quiet write.

// Chat (`Call`, `start`, `Running`, `sign_in`) is used by the Navigator
// (navigator.rs) and the window, built alongside this.
#![allow(dead_code)]

mod args;
pub mod cli_adapter;
pub mod openai;
mod reader;
pub mod registry;
mod running;

pub use args::{claude_args, codex_filesystem, gemini_settings, spec, Places, Spec};
pub use reader::Reader;
pub use registry::{BackendSource, CustomBackend, CustomBackendKind, ModelInfo, ModelRegistry, ModelsReport};
#[cfg(test)]
pub(crate) use running::trial;
#[cfg(any(test, feature = "gui"))]
pub use running::{group_alive, stand_in};
pub use running::{start, start_with_registry, Running};

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

/// The Navigator's model unless the user picks another.
pub const CHAT_MODEL: &str = "claude-sonnet-5-5";
/// Expand's and Ask's model unless the user picks another.
pub const RESEARCH_MODEL: &str = "claude-opus-5-5";
/// A chat call that hasn't answered by then is stopped.
pub const CHAT_LIMIT: Duration = Duration::from_secs(5 * 60);
/// The longest prompt one argument can carry (Linux refuses a single
/// argument over 128 KiB).
const ARGUMENT_MAX: usize = 120_000;

/// Which program a model runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub enum Backend {
    Claude,
    Codex,
    /// Google's `antigravity` CLI.
    Gemini,
    Grok,
    /// A config- or plugin-defined model backend (OpenAI-compatible HTTP, Ollama, or CLI adapter).
    Custom,
}

/// A model on a backend, e.g. Claude + "claude-sonnet-5-5", or a config/plugin
/// backend like "ollama/qwen2.5".
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ModelId {
    pub backend: Backend,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_backend: Option<String>,
}

impl Backend {
    pub const ALL: [Backend; 4] = [Backend::Claude, Backend::Codex, Backend::Gemini, Backend::Grok];

    /// Its written name: "claude", "codex", "gemini", "grok", or "custom".
    pub fn word(self) -> &'static str {
        match self {
            Backend::Claude => "claude",
            Backend::Codex => "codex",
            Backend::Gemini => "gemini",
            Backend::Grok => "grok",
            Backend::Custom => "custom",
        }
    }

    pub fn from_word(word: &str) -> Option<Backend> {
        Backend::ALL.into_iter().find(|b| b.word() == word)
    }

    /// For messages: "Claude", "Codex", "Gemini", "Grok", or "Custom".
    pub fn label(self) -> &'static str {
        match self {
            Backend::Claude => "Claude",
            Backend::Codex => "Codex",
            Backend::Gemini => "Gemini",
            Backend::Grok => "Grok",
            Backend::Custom => "Custom",
        }
    }

    /// The program's name.
    pub fn program(self) -> &'static str {
        match self {
            Backend::Claude => "claude",
            Backend::Codex => "codex",
            Backend::Gemini => "antigravity",
            Backend::Grok => "grok",
            Backend::Custom => "",
        }
    }

    /// Its model when only the backend is named. "default" leaves the
    /// choice to the CLI (no model flag): Gemini's and Grok's model names
    /// can't be listed here before the user signs in.
    pub fn default_model(self, mode: Mode) -> &'static str {
        match (self, mode) {
            (Backend::Claude, Mode::Chat) => CHAT_MODEL,
            (Backend::Claude, _) => RESEARCH_MODEL,
            (Backend::Codex, _) => "gpt-5.5",
            (Backend::Gemini | Backend::Grok | Backend::Custom, _) => DEFAULT,
        }
    }

    /// What the user runs to sign in.
    pub fn sign_in_hint(self) -> &'static str {
        match self {
            Backend::Claude => "sign in: claude auth login",
            Backend::Codex => "sign in: codex login",
            Backend::Gemini => "sign in: run antigravity once",
            Backend::Grok => "sign in: grok login",
            Backend::Custom => "",
        }
    }
}

/// A model name meaning "the CLI's own default": no model flag is passed.
pub const DEFAULT: &str = "default";

impl ModelId {
    pub fn new(backend: Backend, model: &str) -> ModelId {
        ModelId { backend, model: model.to_string(), custom_backend: None }
    }

    /// A model on a config- or plugin-defined custom backend (e.g. `ollama/qwen2.5`).
    pub fn custom(backend_id: &str, model: &str) -> ModelId {
        ModelId {
            backend: Backend::Custom,
            model: model.to_string(),
            custom_backend: Some(backend_id.to_string()),
        }
    }

    /// The Navigator's default: Claude Sonnet.
    pub fn chat() -> ModelId {
        ModelId::new(Backend::Claude, CHAT_MODEL)
    }

    /// Expand's and Ask's default: Claude Opus.
    pub fn research() -> ModelId {
        ModelId::new(Backend::Claude, RESEARCH_MODEL)
    }

    /// The backend prefix word: built-in word or custom backend ID.
    pub fn backend_word(&self) -> &str {
        match self.backend {
            Backend::Custom => self.custom_backend.as_deref().unwrap_or("custom"),
            other => other.word(),
        }
    }

    /// The stable written form "backend/model", e.g. "claude/claude-opus-5-5" or "ollama/qwen2.5".
    pub fn name(&self) -> String {
        format!("{}/{}", self.backend_word(), self.model)
    }

    /// Reads `name()` back against built-ins or `registry`. The model part may itself hold a `/`.
    pub fn parse_with_registry(text: &str, registry: &ModelRegistry) -> Option<ModelId> {
        let (backend_word, model) = text.trim().split_once('/')?;
        if model.is_empty() || model.contains(char::is_whitespace) {
            return None;
        }
        if let Some(backend) = Backend::from_word(backend_word) {
            return Some(ModelId::new(backend, model));
        }
        registry.get(backend_word).map(|_| ModelId::custom(backend_word, model))
    }

    /// Reads `name()` back (checking built-ins first, then the default config+plugin registry).
    pub fn parse(text: &str) -> Option<ModelId> {
        let (backend_word, model) = text.trim().split_once('/')?;
        if model.is_empty() || model.contains(char::is_whitespace) {
            return None;
        }
        if let Some(backend) = Backend::from_word(backend_word) {
            return Some(ModelId::new(backend, model));
        }
        let registry = ModelRegistry::load();
        registry.get(backend_word).map(|_| ModelId::custom(backend_word, model))
    }

    /// `parse_with_registry`, or a backend's word alone for its default model in `mode`
    /// ("codex" → codex/gpt-5.5, "ollama" → ollama/<default model>).
    pub fn parse_for_with_registry(text: &str, mode: Mode, registry: &ModelRegistry) -> Result<ModelId, String> {
        let trimmed = text.trim();
        if let Some(backend) = Backend::from_word(trimmed) {
            return Ok(ModelId::new(backend, backend.default_model(mode)));
        }
        if let Some(custom) = registry.get(trimmed) {
            if let Some(default_model) = custom.model.as_deref() {
                return Ok(ModelId::custom(&custom.id, default_model));
            }
            if custom.kind == CustomBackendKind::Cli {
                return Ok(ModelId::custom(&custom.id, DEFAULT));
            }
            return Err(format!(
                "backend '{}' has no default 'model' configured; pass {}/<model>",
                custom.id, custom.id
            ));
        }
        ModelId::parse_with_registry(trimmed, registry).ok_or_else(|| {
            format!(
                "'{text}' isn't a model; write it like claude/claude-opus-5-5, codex/gpt-5.5, gemini, grok, or a configured backend/model"
            )
        })
    }

    /// `parse`, or a backend's word alone for its default model in `mode`, loading
    /// the default config+plugin registry when not a built-in.
    pub fn parse_for(text: &str, mode: Mode) -> Result<ModelId, String> {
        let trimmed = text.trim();
        if let Some(backend) = Backend::from_word(trimmed) {
            return Ok(ModelId::new(backend, backend.default_model(mode)));
        }
        if let Some((backend_word, model)) = trimmed.split_once('/') {
            if let Some(backend) = Backend::from_word(backend_word) {
                if !model.is_empty() && !model.contains(char::is_whitespace) {
                    return Ok(ModelId::new(backend, model));
                }
            }
        }
        let registry = ModelRegistry::load();
        ModelId::parse_for_with_registry(text, mode, &registry)
    }

    /// The model flag's value, or None for the CLI's default.
    fn flag(&self) -> Option<&str> {
        (self.model != DEFAULT).then_some(self.model.as_str())
    }

    /// True when a call costs money at list price (a
    /// paid model looks different wherever one is shown or picked).
    pub fn paid(&self) -> bool {
        if self.backend == Backend::Custom {
            return paid_for_model(self, &ModelRegistry::load());
        }
        paid_name(&self.model)
    }
}

/// True when `model` is paid according to `registry` (custom backends) or `paid_name` (built-ins).
pub fn paid_for_model(model: &ModelId, registry: &ModelRegistry) -> bool {
    if model.backend == Backend::Custom {
        if let Some(custom) = registry.get(model.backend_word()) {
            return custom.paid;
        }
        return paid_name(&model.name());
    }
    paid_name(&model.model)
}

/// True when a model named `model` (with or without its `backend/`) costs
/// money: anything but a local model (a `local/` backend, a name starting `local`, or one in
/// `FREE_MODELS`). The default for a model Delve doesn't know is paid.
pub fn paid_name(model: &str) -> bool {
    let model = model.trim();
    let (backend, bare) = model.split_once('/').unwrap_or(("", model));
    !(backend == "local" || bare.starts_with("local") || FREE_MODELS.contains(&bare))
}

/// Models that cost nothing per call (run on this machine). None today.
pub const FREE_MODELS: &[&str] = &[];

/// What a call is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Mode {
    /// The Navigator: reads the library, writes nothing, no web.
    Chat,
    Expand,
    Ask,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Chat => "Chat",
            Mode::Expand => "Expand",
            Mode::Ask => "Ask",
        }
    }
}

/// Who said a turn.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum Who {
    User,
    Model(ModelId),
    /// Delve's own line (a swap, a refused action).
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Turn {
    pub who: Who,
    pub text: String,
}

/// One call to a model.
pub struct Call {
    pub mode: Mode,
    /// Our prompt: mode instructions + the truth rules; same for every model.
    pub instructions: String,
    /// The whole chat so far (empty for Expand/Ask).
    pub transcript: Vec<Turn>,
    /// Page context as text (Navigator builds it; Expand/Ask: today's message).
    pub context: String,
    /// The library root.
    pub research: PathBuf,
}

/// What a running call has said since the last poll. All the `Text`s of a
/// call, joined in order, are its reply.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum Event {
    /// Its words (the answer, or part of it).
    Text(String),
    /// One short line on what it's doing ("Reading the thought macy").
    Step(String),
    /// It finished; the model that answered, as `ModelId::name()`.
    Done { model: String },
    Error(String),
}

/// Whether a backend can be used now. (`NeedsSignIn` is the agreed name.)
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
pub enum SignIn {
    Ready,
    /// Installed but not signed in: what the user runs, e.g. "sign in: codex login".
    NeedsSignIn(String),
    /// The program isn't installed.
    Missing,
}

/// Whether `backend` may run `mode`: Chat needs the read-only lock,
/// Expand and Ask the full research lock. Only Claude Code can be held to
/// Expand's and Ask's limits today; README "Limits" says why the others
/// can't.
pub fn locked(backend: Backend, mode: Mode) -> bool {
    lockable(backend, mode) && proved(backend, mode)
}

/// Whether a real run has proved `backend`'s lock for `mode` on this
/// machine. User's rule (Nov 26 2026): an outside model isn't offered
/// until its live test passes (`live_outside_chat_lock`,
/// `live_grok_research_lock`). Turn one on here only after that test has
/// passed, and say so in the decision log.
pub fn proved(backend: Backend, mode: Mode) -> bool {
    backend == Backend::Claude || (backend == Backend::Custom && mode == Mode::Chat)
}

/// Whether Delve can build a lock that holds `backend` to `mode`'s limits
/// (proved or not).
pub fn lockable(backend: Backend, mode: Mode) -> bool {
    match (backend, mode) {
        (Backend::Claude, _) => true,
        // Gemini: its web search has no off switch, and Delve could only
        // stop a chat after a search had already gone out.
        // closed until a search can be blocked before it runs.
        (Backend::Gemini, Mode::Chat) => false,
        (_, Mode::Chat) => true,
        // Codex: an execpolicy allow rule is the only way to let `delve`
        // write while the sandbox keeps everything else read-only, and
        // Codex loads those only from the user's own ~/.codex/rules or a
        // trusted project (trust is saved to his config). Gemini: deny and
        // ask rules beat allow rules, so "delve and nothing else" can't be
        // written as rules, and print mode runs "safe" commands and edits
        // on its own. Grok: its settings look close (dontAsk, an allow
        // rule for delve), but nothing proves it yet; the ignored test
        // `live_grok_research_lock` would. Custom config/plugin backends
        // are Chat-only because they have no research tool-lock.
        _ => false,
    }
}

/// Why `backend` can't run `mode`, in plain words, or None when it can.
pub fn refusal(backend: Backend, mode: Mode) -> Option<String> {
    if !lockable(backend, mode) {
        return Some(lock_refusal(backend, mode));
    }
    (!proved(backend, mode)).then(|| format!("{} isn't offered for {} yet: its limits haven't been proved by a real run on this machine (Delve's README, Limits)", backend.label(), mode.name()))
}

/// Why `model` can't run `mode` given `registry` and the current `DELVE_LOCAL` env var.
pub fn refusal_for_model(model: &ModelId, mode: Mode, registry: &ModelRegistry) -> Option<String> {
    refusal_for_model_with_local(model, mode, registry, crate::plugin::is_local_mode())
}

/// Deterministic version of [`refusal_for_model`] taking an explicit `local_mode` flag.
pub fn refusal_for_model_with_local(
    model: &ModelId,
    mode: Mode,
    registry: &ModelRegistry,
    local_mode: bool,
) -> Option<String> {
    if model.backend != Backend::Custom {
        return refusal(model.backend, mode);
    }
    let backend_id = model.backend_word();
    if mode != Mode::Chat {
        return Some(format!(
            "backend '{backend_id}' is Chat-only and can't run {} (config and plugin model backends have no research tool-lock)",
            mode.name()
        ));
    }
    let Some(custom) = registry.get(backend_id) else {
        return Some(format!("unknown model backend '{backend_id}'"));
    };
    if local_mode && custom.requires_network {
        return Some(format!(
            "DELVE_LOCAL is set: backend '{}' requires network access",
            custom.id
        ));
    }
    None
}

/// Why no lock can be built for `backend` in `mode`.
fn lock_refusal(backend: Backend, mode: Mode) -> String {
    match (backend, mode) {
        (Backend::Gemini, Mode::Chat) => "Gemini can't chat yet: its web search can't be switched off, and the Navigator has no web (Delve's README, Limits)".to_string(),
        (Backend::Custom, _) => format!("Custom model backends are Chat-only and can't run {} (no research tool-lock)", mode.name()),
        _ => format!("{} can't run {} yet: it can't be held to delve commands, the web and reading the library (Delve's README, Limits)", backend.label(), mode.name()),
    }
}

/// Is `backend` installed and signed in? Runs the CLI's own status
/// command where it has one (a second or two); never reads or prints a
/// credential.
pub fn sign_in(backend: Backend) -> SignIn {
    let Some(program) = find(backend) else { return SignIn::Missing };
    let ready = match backend {
        // `claude auth status` prints JSON with `loggedIn`.
        Backend::Claude => quiet(Command::new(&program).args(["auth", "status"]), 15).is_some_and(|(_, out)| serde_json::from_str::<Value>(&out).ok().and_then(|v| v.get("loggedIn").and_then(Value::as_bool)) == Some(true)),
        // `codex login status` exits 0 only when signed in.
        Backend::Codex => quiet(Command::new(&program).args(["login", "status"]), 15).is_some_and(|(ok, _)| ok),
        // No status command: listing the models needs a sign-in, and
        // without a terminal it fails rather than opening a login.
        // Unverified until the user signs in.
        Backend::Gemini => quiet(Command::new(&program).arg("models"), 20).is_some_and(|(ok, out)| ok && !out.trim().is_empty()),
        // A stored session (`auth.json` in Grok's home), or an API key in
        // the environment. Only whether they exist is looked at.
        Backend::Grok => grok_home().join("auth.json").is_file() || std::env::var_os("XAI_API_KEY").is_some_and(|k| !k.is_empty()),
        Backend::Custom => false,
    };
    if ready {
        SignIn::Ready
    } else {
        SignIn::NeedsSignIn(backend.sign_in_hint().into())
    }
}

fn grok_home() -> PathBuf {
    std::env::var_os("GROK_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".grok"))
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// Runs a short command with no input and its errors dropped: (succeeded,
/// stdout). None if it couldn't start or took longer than `seconds`.
fn quiet(command: &mut Command, seconds: u64) -> Option<(bool, String)> {
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(mut stdout) = child.stdout.take() {
                    let _ = std::io::Read::read_to_string(&mut stdout, &mut out);
                }
                return Some((status.success(), out));
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// The backend's program. Apps started from the launcher may not have the
/// shell's PATH, so the usual install places are tried too. Claude: PATH
/// first, as before. The others: their real install first (Codex's
/// sandbox starts Codex's own binary again, so it needs the real one, not
/// a wrapper script).
pub fn find(backend: Backend) -> Option<PathBuf> {
    if backend == Backend::Custom {
        return None;
    }
    let home = home();
    let name = backend.program();
    let on_path: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join(name)).collect()).unwrap_or_default();
    let usual: Vec<PathBuf> = match backend {
        Backend::Claude => vec![".local/bin/claude", ".local/share/mise/shims/claude", ".claude/local/claude"],
        Backend::Codex => vec![".local/share/mise/installs/codex/latest/bin/codex", ".local/bin/codex", ".local/share/mise/shims/codex"],
        Backend::Gemini => vec![".local/share/mise/installs/antigravity-cli/latest/antigravity", ".local/bin/antigravity", ".local/share/mise/shims/antigravity"],
        Backend::Grok => vec![".local/share/mise/installs/grok/latest/grok", ".local/bin/grok", ".local/share/mise/shims/grok"],
        Backend::Custom => Vec::new(),
    }
    .into_iter()
    .map(|p| home.join(p))
    .collect();
    let order: Vec<PathBuf> = if backend == Backend::Claude { on_path.into_iter().chain(usual).collect() } else { usual.into_iter().chain(on_path).collect() };
    order.into_iter().find(|p| p.is_file())
}

/// "the user", "Navigator (codex/gpt-5.5)", "Delve": how a turn is labelled in
/// the prompt.
pub fn label(who: &Who) -> String {
    match who {
        Who::User => "You".into(),
        Who::Model(id) => format!("Navigator ({})", id.name()),
        Who::Note => "Delve".into(),
    }
}

/// The message a model is given: for Expand and Ask, the context alone
/// (today's message); for Chat, the transcript in plain labelled lines,
/// then where the user is now.
pub fn prompt(call: &Call) -> String {
    if call.transcript.is_empty() {
        return call.context.clone();
    }
    let mut out = String::from("The conversation so far, oldest first. Earlier Navigator turns may be from other models; carry on from them.\n\n");
    for turn in &call.transcript {
        out.push_str(&format!("{}: {}\n\n", label(&turn.who), turn.text.trim()));
    }
    out.push_str(&format!("What the user is looking at now:\n{}\n\nReply to the user's last message.", call.context.trim()));
    out
}

#[cfg(test)]
mod custom_tests;
#[cfg(test)]
mod tests;
