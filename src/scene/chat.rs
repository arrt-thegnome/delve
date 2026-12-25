//! The Navigator chat in the window (step 3, wave 2): the pane that takes
//! the notes' place on Ctrl+J, its call while a reply streams in, the map
//! moves a reply asks for, the model pickers (the chat's, and the Expand
//! and `?` boxes'), and the sign-in checks they show.
//!
//! Nothing here writes a page. Calls go through `models::start`; tests and
//! shots set `Scene::dry`, which keeps each call instead of starting it, and
//! feed made-up events with `chat_feed`.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use super::text_input::{InputHit, TextInput};
use super::text_select::{PaneSelection, TextBlock};
use super::{NotePiece, Scene};
use crate::graph::Graph;
use crate::models::{self, Backend, Call, CustomBackend, CustomBackendKind, Event, ModelId, ModelRegistry, Running, SignIn};
use crate::navigator::{self, Chat};
use crate::text::Look;
use crate::theme::Rgb;

// The chat's `impl Scene` methods, by job (split 1d).
pub mod card;
mod card_draw;
pub mod check;
mod draw;
mod expand_ask;
mod keys;
mod picker_draw;
mod picking;
mod shots;
mod talking;

/// The chat's text (reading text: at the reading size, `sizes.rs`).
const LOOK_CHAT: Look = Look::read(14.5).for_reading();
/// What's typed in the box (reading text too, Nov 29 2026: it follows the
/// reading size, like the answers).
const INPUT_LOOK: Look = Look::read(15.0).for_reading();
/// A model's name in the model list (the UI's size).
const LOOK_PICK: Look = Look::read(14.5);
/// Who said it, the model chip, the hints: small, but 12 px or more.
const LOOK_WHO: Look = Look::data(12.0);
/// How often a running call is read while it streams.
pub const POLL: Duration = Duration::from_millis(100);
/// Sign-in checks older than this run again when a picker opens.
const SIGN_IN_AGE: Duration = Duration::from_secs(60);

/// Claude's three models, by name.
const SONNET: &str = "claude-sonnet-5-5";
const OPUS: &str = "claude-opus-5-5";
const HAIKU: &str = "claude-haiku-5-5";

/// The chat pane while it's open. A new one each time (no memory).
pub struct Pane {
    pub chat: Chat,
    /// The one-line box at the bottom.
    pub input: TextInput,
    pub(super) input_hit: Option<InputHit>,
    pending: Option<Pending>,
    /// How far the transcript is scrolled up from its newest line.
    scroll: f32,
    /// The most it can scroll, as last drawn.
    scroll_max: f32,
    /// Wrapped lines by (text, width): `(line, hard_break)` where `hard_break`
    /// is true after an explicit newline or blank line, false on soft wraps.
    wraps: HashMap<(String, u32), Vec<(String, bool)>>,
    /// A model's replies drawn as markdown, like the notes, by (text,
    /// width, theme): the pieces and their height.
    drawn: HashMap<(String, u32, u64), (Vec<NotePiece>, f32)>,
    /// What each reply used and cost, in order (`scene/cost.rs`): the
    /// head's total.
    pub spent: Vec<crate::cost::Usage>,
    pub(super) transcript_sel: PaneSelection,
    pub(super) transcript_blocks: Vec<TextBlock>,
    line_geom: HashMap<(String, u32), crate::text::TextLine>,
    /// Esc asked once to close a chat with something said in it: the next
    /// Esc closes it (any other key cancels the ask).
    close_asked: bool,
    /// The run cards (step 10.1d): proposed by a reply, or offered by Delve.
    pub cards: card::Cards,
    /// What checks a question before the model answers (None: no check,
    /// as before 10.1d), and the check on its way.
    checker: Option<check::Checker>,
    /// Checks on their way, one per question sent (oldest first).
    checking: Vec<check::Checking>,
}

/// A reply on its way: the call (None when `Scene::dry` kept it) and what
/// it has said so far.
struct Pending {
    run: Option<Running>,
    events: Vec<Event>,
    /// Its last step ("delve show macy"), for the still waiting line.
    step: Option<String>,
}

/// Which model a picker sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picking {
    Chat,
    Expand,
    Ask,
    /// The gardener's own model (Ctrl+M in HEALTH's question). It runs
    /// under Expand's lock (`RunMode::Garden`), so it's offered what
    /// Expand is, and only what can be held to those limits.
    Garden,
}

impl Picking {
    pub fn mode(self) -> models::Mode {
        match self {
            Picking::Chat => models::Mode::Chat,
            Picking::Expand | Picking::Garden => models::Mode::Expand,
            Picking::Ask => models::Mode::Ask,
        }
    }
}

/// The short list of models under a chip.
pub struct Picker {
    pub picking: Picking,
    pub chosen: usize,
    /// The first row drawn, when the rows don't all fit the window: the
    /// list scrolls to keep `chosen` in view (`picker_quads`).
    pub top: usize,
}

/// A model in a picker, and why it can't be picked (None: it can).
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub model: ModelId,
    pub why: Option<String>,
}

impl Offer {
    pub fn pickable(&self) -> bool {
        self.why.is_none()
    }
}

/// What each backend said to its sign-in check, run off the window's
/// thread (each takes a second or two), and the backends the user set up
/// (`[models.<id>]` in `config.toml`, `[[models]]` in enabled plugins),
/// which the chat's picker lists after the built-ins.
#[derive(Default)]
pub struct SignIns {
    pub got: HashMap<Backend, SignIn>,
    /// Only the window checks; tests and shots set `got` themselves.
    pub enabled: bool,
    /// The configured backends, read once when the window opens
    /// (`set_up`); empty in tests and shots unless they set it. A config
    /// edit needs a restart.
    pub registry: ModelRegistry,
    /// `DELVE_LOCAL` as it was when the window opened: a backend that
    /// needs the network is greyed in the chat's picker.
    pub local_mode: bool,
    checked: Option<Instant>,
    coming: Option<Receiver<(Backend, SignIn)>>,
}

impl SignIns {
    /// Starts the checks, unless they're running or younger than a minute.
    pub fn check(&mut self, now: Instant) {
        if !self.enabled || self.coming.is_some() || self.checked.is_some_and(|at| now.saturating_duration_since(at) < SIGN_IN_AGE) {
            return;
        }
        self.checked = Some(now);
        let (send, coming) = mpsc::channel();
        self.coming = Some(coming);
        std::thread::spawn(move || {
            for backend in Backend::ALL {
                if send.send((backend, models::sign_in(backend))).is_err() {
                    break;
                }
            }
        });
    }

    /// Takes in what the checks said since last time. True when anything came.
    pub fn take(&mut self) -> bool {
        let Some(coming) = &self.coming else { return false };
        let mut changed = false;
        loop {
            match coming.try_recv() {
                Ok((backend, said)) => {
                    changed |= self.got.get(&backend) != Some(&said);
                    self.got.insert(backend, said);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.coming = None;
                    break;
                }
            }
        }
        changed
    }
}

/// Calls and runs kept instead of started (tests and shots): nothing
/// reaches a model.
#[derive(Default)]
pub struct Dry {
    pub calls: Vec<(Call, ModelId)>,
    /// "expand", or "ask: QUESTION", with the model it would run on.
    pub runs: Vec<(String, ModelId)>,
    /// The `request.json` each kept reply run would have written.
    pub requests: Vec<serde_json::Value>,
    /// What each made-up chat reply "used" (shots and tests; nothing is
    /// called). None: cost unknown.
    pub usage: Option<crate::cost::Usage>,
    /// The page each kept Expand or Ask run would start from.
    pub pages: Vec<String>,
    /// The question check a test or a shot gives the chat (None: no
    /// check; the window's own reads the saved index and Ollama).
    pub check: Option<check::Checker>,
}

/// The models a picker lists for `mode`, every backend: Claude's first
/// (Sonnet, Opus and Haiku for the chat; Opus and Sonnet only for Expand
/// and Ask, the user's answer, Nov 26 2026), then one for each other backend.
pub fn offered(mode: models::Mode) -> Vec<ModelId> {
    let claude: &[&str] = match mode {
        models::Mode::Chat => &[SONNET, OPUS, HAIKU],
        _ => &[OPUS, SONNET],
    };
    let mut out: Vec<ModelId> = claude.iter().map(|m| ModelId::new(Backend::Claude, m)).collect();
    out.extend([Backend::Codex, Backend::Gemini, Backend::Grok].map(|b| ModelId::new(b, b.default_model(mode))));
    out
}

/// `offered`, then, for the chat only, one row for each configured
/// backend in id order (they're Chat-only: no research tool-lock).
pub fn offered_with(mode: models::Mode, registry: &ModelRegistry) -> Vec<ModelId> {
    let mut out = offered(mode);
    if mode == models::Mode::Chat {
        out.extend(registry.backends.values().map(custom_row));
    }
    out
}

/// A configured backend's row: its default model, or `default` (a `cli`
/// backend's own choice; an HTTP one without a model is greyed).
fn custom_row(backend: &CustomBackend) -> ModelId {
    ModelId::custom(&backend.id, backend.model.as_deref().unwrap_or(models::DEFAULT))
}

/// Why a configured backend's `model` can't be picked for `mode`, or None:
/// what `models::start` would refuse (`DELVE_LOCAL` and a backend that
/// needs the network, an unknown id, a mode other than Chat), then a
/// missing api key variable (its name only), then no default model.
pub fn custom_why(model: &ModelId, mode: models::Mode, registry: &ModelRegistry, local_mode: bool) -> Option<String> {
    let backend = registry.get(model.backend_word());
    if let Some(refused) = models::refusal_for_model_with_local(model, mode, registry, local_mode) {
        return Some(match backend {
            Some(b) if local_mode && b.requires_network && mode == models::Mode::Chat => "blocked by DELVE_LOCAL".into(),
            _ if mode != models::Mode::Chat => "closed: Chat only, no research lock".into(),
            _ => refused,
        });
    }
    let backend = backend?;
    if let (Some(var), Some(false)) = (&backend.api_key_env, backend.api_key_set()) {
        return Some(format!("missing env var {var}"));
    }
    // (`model = "default"` written in its config asks for the server's
    // default, as `delve chat --model <id>` takes it.)
    (backend.kind != CustomBackendKind::Cli && backend.model.is_none() && model.model == models::DEFAULT).then(|| "no default model in its config".into())
}

/// Why `backend` can't be picked for `mode`, in a few words, or None.
/// Closed for good comes first, then a missing sign-in (the user's step), then
/// a lock not proved by a real run yet. A check not back yet doesn't hold
/// a backend back.
pub fn why_not(backend: Backend, mode: models::Mode, signed: Option<&SignIn>) -> Option<String> {
    if !models::lockable(backend, mode) {
        return Some(match (backend, mode) {
            (Backend::Gemini, models::Mode::Chat) => "closed: web search can't be turned off".into(),
            _ => format!("closed: can't be held to {}'s limits", mode.name()),
        });
    }
    match signed {
        Some(SignIn::Missing) => return Some("not installed".into()),
        Some(SignIn::NeedsSignIn(hint)) => return Some(format!("not signed in: {}", hint.trim_start_matches("sign in: "))),
        _ => {}
    }
    models::refusal(backend, mode).map(|_| "not proved yet".into())
}

/// A model's short name, for cards, the review list and the chip:
/// "claude/claude-opus-5-5" → "opus 5.5", "codex/gpt-5.5" → "gpt-5.5",
/// "grok/default" → "grok". The full name shows on hover.
pub fn short_model(name: &str) -> String {
    let (backend, model) = name.trim().split_once('/').unwrap_or(("", name.trim()));
    if model.is_empty() || model == models::DEFAULT {
        return backend.to_string();
    }
    if let Some(rest) = model.strip_prefix("claude-") {
        return match rest.split_once('-') {
            Some((family, version)) => format!("{family} {}", version.replace('-', ".")),
            None => rest.to_string(),
        };
    }
    model.to_string()
}

/// "Sonnet 5.5", for the waiting line. A configured backend's model is
/// said as written ("gpt-6.3"): its name is the user's.
pub(super) fn spoken(model: &ModelId) -> String {
    let short = short_model(&model.name());
    if model.backend == Backend::Custom {
        return short;
    }
    let mut chars = short.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or(short)
}

/// Every model named in the library: pages' `model:` and agents' labels.
pub fn library_models(graph: &Graph) -> Vec<String> {
    let mut out: Vec<String> = graph.thoughts.values().flat_map(|t| [t.model.clone(), t.label_model.clone()]).flatten().collect();
    out.extend(graph.links.iter().filter_map(|l| l.label_model.clone()));
    out.sort();
    out.dedup();
    out
}

/// One block of the transcript, ready to draw.
struct Block {
    who: Option<(String, Rgb)>,
    text: String,
    colour: Rgb,
    /// Delve's own line: a bar before it, no name.
    note: bool,
    /// A model's reply: drawn as markdown (headings, bold, lists, code,
    /// `[[Name]]` links that go to the page), like the notes.
    markdown: bool,
    /// A run card, by its place in `Pane::cards` (its text unused).
    card: Option<usize>,
}

impl Pane {
    fn new(chat: Chat) -> Pane {
        Pane { chat, input: TextInput::new(), input_hit: None, pending: None, scroll: 0.0, scroll_max: 0.0, wraps: HashMap::new(), drawn: HashMap::new(), spent: Vec::new(), transcript_sel: Default::default(), transcript_blocks: Vec::new(), line_geom: HashMap::new(), close_asked: false, cards: card::Cards::default(), checker: None, checking: Vec::new() }
    }

    /// Lines drawn in the old look's fonts (a style change).
    pub(super) fn forget_drawn(&mut self) {
        self.wraps.clear();
        self.drawn.clear();
        self.line_geom.clear();
    }

    /// The reply so far, as the user sees it (move lines left out).
    fn streamed(&self) -> String {
        let Some(pending) = &self.pending else { return String::new() };
        let text: String = pending.events.iter().filter_map(|e| if let Event::Text(t) = e { Some(t.as_str()) } else { None }).collect();
        navigator::shown(&text)
    }
}

/// The map's Ctrl keys that do nothing while the chat has the keys, like
/// in the other boxes: Ctrl+Z (undo), Ctrl+L, Ctrl+; and Ctrl+/ (they
/// write a label, a stance or a kind at once), and Ctrl+arrows (in a text
/// box they mean a word left or right; on the map ←, ↑ and ↓ open the Add
/// box). Ctrl+Enter is the chat's own (it sends). Everything else goes on
/// to the map: finding and moving (Ctrl+K, Ctrl+R, Ctrl+Shift+L, Ctrl+J,
/// Ctrl+M, Alt+←), opening a box on purpose (Ctrl+N, F2, Ctrl+Shift+E),
/// holding a thought (Ctrl+C, which writes nothing), opening the file or
/// link (Ctrl+O, Ctrl+Shift+W), Ctrl+Q and Ctrl+Shift+T.
fn held_in_chat(key: &winit::keyboard::Key, ctrl: bool) -> bool {
    use winit::keyboard::{Key, NamedKey};
    if !ctrl {
        return false;
    }
    match key {
        Key::Named(NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::ArrowLeft | NamedKey::ArrowRight) => true,
        // (Ctrl+Shift+L, the lens, is taken before the chat sees keys.)
        Key::Character(c) => c.eq_ignore_ascii_case("z") || c.eq_ignore_ascii_case("l") || [";", ":", "/", "?"].contains(&c.as_str()),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod card_tests;
#[cfg(test)]
mod picker_tests;
