//! The Navigator: a chat about the page the user is on, that reads the library
//! and steers the map, and writes nothing.
//!
//! Delve keeps the chat itself (`Chat`), so any model can pick it up: each
//! message is one fresh call with the whole transcript, our instructions
//! and the page context (`Chat::send`). The reply's map moves are lines of
//! their own (`GO id`, `SELECT id`, `FIND text`); `Chat::receive` takes them
//! out of the text, checks each against the graph and hands back only the
//! ones that hold. An unknown id is a note in the chat, never a move.
//!
//! Nothing here starts a process or writes a page: `models::start` runs
//! the call, the window plays the moves.

use std::path::{Path, PathBuf};

use crate::depth;
use crate::graph::{Graph, Label, Neighbour, Stance, Thought, What};
use crate::models::{Backend, Call, Event, Mode, ModelId, Turn, Who};

/// The model a new chat talks to (Sonnet by default).
pub const DEFAULT_MODEL: &str = "claude/claude-sonnet-5-5";

/// Map moves Delve plays from one reply; more are refused in words.
pub const MAX_ACTIONS: usize = 3;

/// How many neighbours of one kind the page context lists.
const LIST_CAP: usize = 15;
/// Siblings are context, not the point: fewer of them.
const SIBLING_CAP: usize = 8;
/// How much of the page's own text goes in.
const TEXT_CAP: usize = 400;

/// A map move from a reply, already checked against the graph.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum Action {
    /// Open the page: it becomes the centre.
    Go(String),
    /// Select a card around the page in the centre.
    Select(String),
    /// Search the titles.
    Find(String),
}

/// What one reply brought: the moves to play, and Delve's notes about it
/// (refused moves, an error). Both are in the chat already.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize)]
pub struct Reply {
    pub actions: Vec<Action>,
    pub notes: Vec<String>,
    /// The run the reply proposed (`EXPAND id`, `ASK id "question"`),
    /// checked: the chat shows it as a card that only Ctrl+Y starts.
    pub run: Option<Proposal>,
}

/// A run a reply proposed, on a page that's there. Never started here.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Proposal {
    pub page: String,
    /// None: an Expand. Some: an Ask, with its question.
    pub question: Option<String>,
}

/// One chat. It starts fresh each time it's opened (no memory between chats).
#[derive(Debug, Clone)]
pub struct Chat {
    pub turns: Vec<Turn>,
    pub model: ModelId,
    /// A run's debrief, loaded by R in it: each message carries it.
    pub debrief: Option<Loaded>,
    /// The library root, for the call.
    research: PathBuf,
}

/// A run's debrief as the chat is told it (R in the debrief): what was
/// asked, what it answered, its stops in order, and the stop the user is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    /// The run's folder name ("1795828547").
    pub run: String,
    pub request: String,
    pub answer: String,
    /// Each stop in words, the answer first: "Weak · Stoic logic [stoic-logic]".
    pub stops: Vec<String>,
    /// The stop shown, by its place in `stops`.
    pub at: usize,
    /// Still open in the window (closed: the chat goes on about it).
    pub open: bool,
}

/// How much of the run's answer goes in each message.
const ANSWER_CAP: usize = 6_000;

impl Loaded {
    /// What each message says about the debrief, after the page context.
    pub fn context(&self) -> String {
        let answer: String = self.answer.trim().chars().take(ANSWER_CAP).collect();
        let cut = if self.answer.trim().chars().count() > ANSWER_CAP { " …(cut)" } else { "" };
        let open = if self.open { "has a research run's debrief open" } else { "loaded a research run's debrief into this chat (he has closed it since)" };
        let mut out = format!("\nThe user {open} (run {}): Delve's tour of what the run did, one stop per page. Its request:\n{}\n\nIts answer:\n{answer}{cut}\n\nIts stops, in order (stop 0 is the answer):\n", self.run, self.request.trim());
        for (i, stop) in self.stops.iter().enumerate() {
            out.push_str(&format!("{i}. {stop}\n"));
        }
        if self.open {
            let at = self.stops.get(self.at).map_or("the answer", String::as_str);
            out.push_str(&format!("The user is at stop {}: {at}\n", self.at));
        }
        out
    }
}

/// The default model, as a `ModelId`.
pub fn default_model() -> ModelId {
    ModelId::parse(DEFAULT_MODEL).unwrap_or_else(|| ModelId::new(Backend::Claude, "claude-sonnet-5-5"))
}

impl Chat {
    /// A new, empty chat on `research`, talking to the default model.
    pub fn new(research: PathBuf) -> Chat {
        Chat::with_model(research, default_model())
    }

    /// A new, empty chat talking to `model` from the start (no swap line).
    pub fn with_model(research: PathBuf, model: ModelId) -> Chat {
        Chat { turns: Vec::new(), model, debrief: None, research }
    }

    /// Talk to another model from the next message on. The chat so far is
    /// kept, and a line marks the swap. The same model again changes nothing.
    pub fn swap(&mut self, model: ModelId) {
        if model == self.model {
            return;
        }
        self.turns.push(Turn { who: Who::Note, text: format!("Now talking to {}", model.name()) });
        self.model = model;
    }

    /// the user says `text` on `focus` (with `selection` picked, if any): adds
    /// his turn and gives the call for `models::start`. `trail` is the
    /// window's chain from Library to `focus` (empty: the shortest one).
    pub fn send(&mut self, text: &str, graph: &Graph, focus: &str, selection: Option<&str>, trail: &[String]) -> Call {
        self.turns.push(Turn { who: Who::User, text: text.trim().to_string() });
        let mut context = page_context(graph, focus, selection, trail);
        if let Some(loaded) = &self.debrief {
            context.push_str(&loaded.context());
        }
        Call { mode: Mode::Chat, instructions: instructions(&self.research), transcript: self.turns.clone(), context, research: self.research.clone() }
    }

    /// The model's events for one reply, once it's done (or failed): its
    /// turn goes in the chat without the action lines, each move is checked
    /// (from `focus`, following any GO before it), and refused ones become
    /// notes.
    pub fn receive(&mut self, events: &[Event], graph: &Graph, focus: &str) -> Reply {
        let mut text = String::new();
        let mut exact = None;
        let mut errors = Vec::new();
        for event in events {
            match event {
                Event::Text(part) => text.push_str(part),
                Event::Done { model } if !model.trim().is_empty() => exact = Some(model.trim().to_string()),
                Event::Error(error) => errors.push(error.clone()),
                Event::Step(_) | Event::Done { .. } => {}
            }
        }
        let (said, wanted) = split_actions(&text);
        let mut reply = check_actions(graph, focus, wanted);
        if !said.is_empty() {
            // The exact model the backend says answered ("backend/model", as
            // the reader writes it), kept only on the chat's own backend.
            let model = exact
                .and_then(|e| {
                    if let Some(custom_id) = self.model.custom_backend.as_deref() {
                        e.split_once('/')
                            .filter(|(b, m)| *b == custom_id && !m.is_empty() && !m.contains(char::is_whitespace))
                            .map(|(_, m)| ModelId::custom(custom_id, m))
                    } else {
                        ModelId::parse(&e).filter(|m| m.backend == self.model.backend)
                    }
                })
                .unwrap_or_else(|| self.model.clone());
            self.turns.push(Turn { who: Who::Model(model), text: said });
        }
        for error in errors {
            reply.notes.push(format!("{} stopped: {error}", self.model.name()));
        }
        for note in &reply.notes {
            self.turns.push(Turn { who: Who::Note, text: note.clone() });
        }
        reply
    }
}

/// A reply's text as the user sees it while it streams in: the action lines
/// left out.
pub fn shown(text: &str) -> String {
    split_actions(text).0
}

/// What one line asks for, unchecked: (keyword, the rest).
fn action_line(line: &str) -> Option<(&'static str, &str)> {
    let line = line.trim();
    for word in ["GO", "SELECT", "FIND", "EXPAND", "ASK"] {
        if let Some(rest) = line.strip_prefix(word) {
            if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                return Some((word, rest.trim()));
            }
        }
    }
    None
}

/// The reply's text without its action lines (trimmed, runs of blank
/// lines left by them closed up), and the action lines in order.
fn split_actions(text: &str) -> (String, Vec<(&'static str, String)>) {
    let mut kept: Vec<&str> = Vec::new();
    let mut actions = Vec::new();
    for line in text.lines() {
        match action_line(line) {
            Some((word, rest)) => actions.push((word, rest.to_string())),
            None if line.trim().is_empty() && kept.last().is_some_and(|l| l.trim().is_empty()) => {}
            None => kept.push(line),
        }
    }
    (kept.join("\n").trim().to_string(), actions)
}

/// An id as a model may write it: `[id]` as `delve scan` prints it, or `id.md`.
fn clean_id(id: &str) -> &str {
    let id = id.trim();
    let id = id.strip_prefix('[').and_then(|i| i.strip_suffix(']')).unwrap_or(id);
    id.strip_suffix(".md").unwrap_or(id).trim()
}

/// Checks each wanted move in order. GO and SELECT need a page that's
/// there; SELECT also needs it on the map around the page in the centre
/// at that point. Only the first `MAX_ACTIONS` are played. A run line
/// (EXPAND, ASK) isn't a move: the first that holds is the reply's
/// proposal, and any after it are refused in words.
fn check_actions(graph: &Graph, focus: &str, wanted: Vec<(&'static str, String)>) -> Reply {
    let mut reply = Reply::default();
    let mut at = focus.to_string();
    let (mut over, mut skipped, mut index) = (Vec::new(), Vec::new(), 0);
    for (word, rest) in wanted {
        if matches!(word, "EXPAND" | "ASK") {
            if reply.run.is_some() {
                skipped.push(format!("{word} {rest}").trim().to_string());
            } else {
                match proposal(graph, word, &rest) {
                    Ok(run) => reply.run = Some(run),
                    Err(why) => reply.notes.push(why),
                }
            }
            continue;
        }
        index += 1;
        if index > MAX_ACTIONS {
            over.push(format!("{word} {rest}").trim().to_string());
            continue;
        }
        if word == "FIND" {
            if rest.is_empty() {
                reply.notes.push("FIND needs words to look for; nothing searched".into());
            } else {
                reply.actions.push(Action::Find(rest));
            }
            continue;
        }
        let id = clean_id(&rest);
        if id.is_empty() {
            reply.notes.push(format!("{word} needs a page's id; nothing moved"));
            continue;
        }
        let Some(page) = graph.get(id) else {
            reply.notes.push(format!("No page called '{id}'; nothing moved"));
            continue;
        };
        if word == "GO" {
            at = id.to_string();
            reply.actions.push(Action::Go(id.to_string()));
        } else if on_map(graph, &at, id) {
            reply.actions.push(Action::Select(id.to_string()));
        } else {
            let centre = graph.get(&at).map_or(at.as_str(), |t| t.title.as_str());
            reply.notes.push(format!("\"{}\" isn't on the map around \"{centre}\"; nothing selected", page.title));
        }
    }
    if !over.is_empty() {
        reply.notes.push(format!("Only {MAX_ACTIONS} map moves per reply; skipped: {}", over.join(", ")));
    }
    if !skipped.is_empty() {
        reply.notes.push(format!("One run per reply; skipped: {}", skipped.join(", ")));
    }
    reply
}

/// An `EXPAND id` or `ASK id "question"` line, checked: a page that's
/// there, and an Ask's question in quotes. Else why not, in words.
fn proposal(graph: &Graph, word: &str, rest: &str) -> Result<Proposal, String> {
    let (id, said) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let id = clean_id(id);
    if id.is_empty() {
        return Err(format!("{word} needs a page's id; no run proposed"));
    }
    let question = if word == "ASK" {
        let said = said.trim();
        let inside = [('"', '"'), ('“', '”')].iter().find_map(|(open, close)| said.strip_prefix(*open).and_then(|s| s.strip_suffix(*close)));
        match inside.map(str::trim).filter(|q| !q.is_empty()) {
            Some(q) => Some(q.split_whitespace().collect::<Vec<_>>().join(" ")),
            None => return Err("ASK needs its question in quotes, like ASK id \"Who paid for it?\"; no run proposed".into()),
        }
    } else {
        None
    };
    if graph.get(id).is_none() {
        return Err(format!("No page called '{id}'; no run proposed"));
    }
    Ok(Proposal { page: id.to_string(), question })
}

/// True when `id` is a card around `at`: a parent, child, jump or sibling.
fn on_map(graph: &Graph, at: &str, id: &str) -> bool {
    let n = graph.neighbours(at);
    [&n.parents, &n.children, &n.jumps, &n.siblings].iter().any(|list| list.iter().any(|x| x.id == id))
}

// ---- what the model is told ----

/// The truth rules every agent is told, without the parts about writing:
/// the same words as `agents::rules`, so the two can't drift apart.
fn truth_rules(research: &Path) -> String {
    let all = crate::agents::rules(research);
    let start = all.find("In short:\n").map_or(0, |i| i + "In short:\n".len());
    let end = all.find("\n\nHow you write:").unwrap_or(all.len());
    all[start..end.max(start)].trim().to_string()
}

/// Our prompt for the Navigator: the same for every model.
pub fn instructions(research: &Path) -> String {
    let rules = truth_rules(research);
    let library = research.display();
    format!(
        r#"You are the Navigator in Delve, a map of a research library. The user is looking at one page of the map; the page context says which, with the pages around it and their ids in [brackets]. Help them think and find their way: say what's on the map, where pages agree or disagree, what's missing, and move the map when asked.

Reading: the library is {library} (README.md holds the truth rules; pages are in {library}/pages/). Read only the library, and no web. If you can run commands, use only these five:
- delve scan        every page: kind, label, title [id]
- delve show ID     a page, its fields, links and sources
- delve find TEXT   the pages that match, plurals and typos forgiven
- delve health      the library's shape: pages per topic, orphans, likely duplicates, strays, labels waiting
- delve toread      the sources still to read (wanted, refused, summary); --page ID for one page's
Otherwise read the files under {library}/pages/ with your file tools. Never read anything outside the library.

You write nothing. Never add, change, label, link or confirm a page, and never run a delve command that writes. If the user wants a page made or changed, say so, and you may propose a run (below).

The library's truth rules (binding when you talk about any claim):
{rules}

When you describe a label:
- Say whose it is. "agent says DOCUMENTED" is an agent's label the user hasn't confirmed yet; the model that set it is named when known. A plain label is the user's.
- A label is only as strong as the sources behind it. Never make a claim sound more proven than its label, and never give your own label as if it were on the page. If a label looks wrong to you, say why and which source to check.
- Questions, hunches and positions have no label of their own; their children carry the labels.

Moving the map: put each move on a line of its own, with nothing else on that line:
GO id          open that page (it becomes the centre)
SELECT id      select a card around the page in the centre (after any GO in the same reply)
FIND text      search the page titles
Use ids exactly as given in [brackets] or by delve. At most {MAX_ACTIONS} moves per reply. Delve checks each one; an id that doesn't exist moves nothing. The user doesn't see the move lines, so say in words what you're doing.

Proposing a run: when the map lacks what was asked, you may propose one research run on a line of its own (at most one per reply; it isn't a move):
EXPAND id                  an agent proposes 3 to 5 pages around that page
ASK id "question"          an agent answers the question as a question page under that page
Delve shows it as a card. The user starts it with a key, and it costs money, so propose one only when the map lacks what was asked; never say it has started.

Answer in plain words: short sentences, bullets over paragraphs. Markdown is drawn (bold, lists, short headings); keep it light. Name a page by its exact title in double square brackets, like [[Title]]: the user can click it to go there."#
    )
}

/// A page as one line: "Title" [id], its kind, its label (whose), its subjects.
fn page_line(t: &Thought) -> String {
    let mut parts = vec![format!("\"{}\" [{}]", t.title, t.id)];
    let kind = match t.what {
        What::Thing if t.long => "long note".to_string(),
        What::Thing => String::new(),
        What::Question => format!("question ({})", t.question.map_or("open", |q| q.word())),
        what => what.word().to_string(),
    };
    if !kind.is_empty() {
        parts.push(kind);
    }
    if t.label != Label::None {
        parts.push(label_said(t.label, t.label_by_agent, t.label_model.as_deref()));
    }
    if t.proposed {
        parts.push(match &t.model {
            Some(model) => format!("made by an agent ({model})"),
            None => "made by an agent".into(),
        });
    }
    parts.join(" · ")
}

/// "DOCUMENTED", or "agent says DOCUMENTED (codex/gpt-5.5)".
fn label_said(label: Label, by_agent: bool, model: Option<&str>) -> String {
    match (by_agent, model) {
        (true, Some(model)) => format!("agent says {} ({model})", label.word()),
        (true, None) => format!("agent says {}", label.word()),
        _ => label.word().to_string(),
    }
}

/// A neighbour as one line: the page, then the link's own words.
fn neighbour_line(graph: &Graph, n: &Neighbour, side: &str) -> String {
    let Some(t) = graph.get(&n.id) else { return format!("[{}]", n.id) };
    let mut link = Vec::new();
    if n.stance != Stance::None {
        link.push(n.stance.word().to_string());
    }
    if n.influence {
        link.push(if side == "parent" { "influence: came from it".into() } else { "influence: led to it".into() });
    }
    // A tie (step 7.1b): the parent acts. A person's (7.5b): the group was
    // served by its child; the person authored its child.
    let tie = match (n.funds, n.steers, n.served, n.authored) {
        (true, true, ..) => "funds and steers",
        (true, false, ..) => "funds",
        (false, true, ..) => "steers",
        (_, _, true, _) => "served",
        (_, _, _, true) => "authored",
        _ => "",
    };
    if !tie.is_empty() {
        let when = n.when.as_deref().map(|w| format!(" (when {w})")).unwrap_or_default();
        let role = n.role.as_deref().map(|r| format!(" (as {r})")).unwrap_or_default();
        // served reads from the child: the person served the group above.
        let parent_side = (side == "parent") != (tie == "served");
        link.push(if parent_side { format!("{tie} this{when}{role}") } else { format!("this {tie} it{when}{role}") });
    }
    // A contact jump (step 7.5e), from the page you're on: "taught this",
    // "this taught them", "worked with this", "related to this".
    if let Some(contact) = n.contact {
        let when = n.when.as_deref().map(|w| format!(" (when {w})")).unwrap_or_default();
        link.push(format!("{}{when}", contact.said(n.contact_theirs)));
    }
    // A crux (step 7.6a), from the page you're on.
    if n.crux {
        link.push(crate::wording::crux_said(side == "child").into());
    }
    if n.label != Label::None {
        link.push(format!("link {}", label_said(n.label, n.label_by_agent, n.label_model.as_deref())));
    }
    if n.sources > 0 {
        link.push(format!("{} source{}", n.sources, if n.sources == 1 { "" } else { "s" }));
    }
    let words = if link.is_empty() { String::new() } else { format!(" — {}", link.join(", ")) };
    format!("- {}{words}", page_line(t))
}

/// One kind of neighbour, capped, saying how many were cut.
fn list(out: &mut String, graph: &Graph, heading: &str, side: &str, items: &[Neighbour], cap: usize) {
    if items.is_empty() {
        return;
    }
    out.push_str(&format!("{heading} ({}):\n", items.len()));
    for n in items.iter().take(cap) {
        out.push_str(&neighbour_line(graph, n, side));
        out.push('\n');
    }
    if items.len() > cap {
        out.push_str(&format!("- …and {} more (delve show to see them all)\n", items.len() - cap));
    }
}

/// The page text's start, cut at a word near `TEXT_CAP` characters.
fn excerpt(body: &str) -> String {
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= TEXT_CAP {
        return flat;
    }
    let cut: String = flat.chars().take(TEXT_CAP).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head);
    format!("{cut} …")
}

/// What the Navigator is told about where the user is: the page in the centre,
/// the trail up to Library, the pages around it by role, and the selection.
pub fn page_context(graph: &Graph, focus: &str, selection: Option<&str>, trail: &[String]) -> String {
    let Some(page) = graph.get(focus) else {
        return format!("The user is on '{focus}', which isn't in the library any more.\n");
    };
    let mut out = format!("The user is on: {}\n", page_line(page));
    if !page.subjects.is_empty() {
        out.push_str(&format!("Subjects: {}\n", page.subjects.join(", ")));
    }
    let mut facts = Vec::new();
    if !page.dates.is_empty() {
        facts.push(format!("when: {}", page.dates));
    }
    if !page.place.is_empty() {
        facts.push(format!("where: {}", page.place));
    }
    facts.push(format!("{} source{}", page.sources.len(), if page.sources.len() == 1 { "" } else { "s" }));
    out.push_str(&format!("{}\n", facts.join(" · ")));
    if !page.body.trim().is_empty() {
        out.push_str(&format!("Its text begins: {}\n", excerpt(&page.body)));
    }
    let chain = depth::path(graph, focus, trail);
    if depth::depth(graph, &chain).is_some() {
        let names: Vec<String> = chain.iter().map(|id| format!("{} [{id}]", graph.get(id).map_or(id.as_str(), |t| t.title.as_str()))).collect();
        out.push_str(&format!("Trail: {}\n", names.join(" › ")));
    } else if !graph.is_top(focus) {
        if graph.has_synthetic_root() {
            out.push_str("Trail: no parent links up to Library\n");
        } else {
            out.push_str("Trail: no parent links up to the top of the library\n");
        }
    }
    let around = graph.neighbours(focus);
    out.push('\n');
    list(&mut out, graph, "Parents", "parent", &around.parents, LIST_CAP);
    list(&mut out, graph, "Children", "child", &around.children, LIST_CAP);
    list(&mut out, graph, "Jumps", "jump", &around.jumps, LIST_CAP);
    list(&mut out, graph, "Siblings (other children of its parents)", "sibling", &around.siblings, SIBLING_CAP);
    if around.parents.is_empty() && around.children.is_empty() && around.jumps.is_empty() {
        out.push_str("Nothing is linked to it yet.\n");
    }
    if let Some(selected) = selection.and_then(|id| graph.get(id)) {
        let role = [("a parent", &around.parents), ("a child", &around.children), ("a jump", &around.jumps), ("a sibling", &around.siblings)]
            .iter()
            .find(|(_, items)| items.iter().any(|n| n.id == selected.id))
            .map_or("not linked here", |(role, _)| role);
        out.push_str(&format!("\nSelected: {} ({role})\n", page_line(selected)));
    }
    out
}

#[cfg(test)]
mod tests;
