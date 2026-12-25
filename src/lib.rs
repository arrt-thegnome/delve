//! Delve's page code without the window: the library the desktop app,
//! headless callers (`Session`), and the phone server (`crates/delve-web`)
//! share. It builds with no GPU, window or sound crates:
//! `default-features = false` turns off the `gui` feature, and the `delve`
//! program with it. All view-model and API types
//! derive `serde::Serialize`.
//!
//! # The headless API (`Library` and `Session`)
//!
//! One [`Library`] per library folder, or a stateful [`Session`] wrapping a
//! [`Library`] with a bounded [`UndoStack`] (shared with the desktop window),
//! structured [`MutationOutcome`] writes, view-model queries, and live
//! [`LibraryEvent`] polling via `Session::poll_changes()`. Both enforce the
//! window's rules, refusals and words; they write nothing new of their own.
//!
//! ```text
//! Library::open(dir)                       open a library folder (agent runs from
//!                                          $DELVE_AGENTS or ~/.local/state/delve/agents)
//! Library::open_with_agents(dir, runs)     the same, with the agent runs' folder named
//! Session::open(dir)                       stateful session with UndoStack + poll_changes()
//! Session::open_slug(slug, config)         open a named library from `[libraries]` in config.toml
//! library.page_count()                     how many pages it loaded (as the window does)
//! library.find(text, limit) -> [Found]     pages matching text, best first: the
//!                                          window's find boxes' matching and order
//! library.page(id) -> Option<PageView>     enriched page: title, kind, label, provenance,
//!                                          metadata, body_pieces (`wiki::pieces`), and its
//!                                          parents, children and jumps ([Linked])
//! library.pages_status(ids) -> [PageStatus] batch status & review waiting lookup in input order
//! library.add_under(parent, title)         a new page under a parent -> (its id, Change)
//! library.likely_same(parent, title)       a page elsewhere it would duplicate (the add
//!                                          box offers to link that one first)
//! library.link_under(parent, id)           link a page under a parent (the add box's link)
//! library.set_kind(id, what)               claim, question, hunch, work … (`delve kind`)
//! library.set_note(id, text)               the page's text (`delve body`)
//! library.set_work_link(id, url)           a work's link: line
//! library.keep(id)                         Keep an agent's page (Ctrl+Enter)
//! library.put_back(id)                     Put back an agent's page (Ctrl+Backspace)
//! library.confirm_label(id)                confirm an agent's label (the review list)
//! library.confirm_link_label(page, other)  confirm an agent's label on a link
//! library.review_rows() -> [ReviewRow]     the review list's rows (Ctrl+R's rules)
//! library.waiting() -> [Found]             pages an agent made, waiting for Keep
//! library.sync(paths, message)             pull, commit these files, push (None: no
//!                                          git repo with an upstream here)
//! session.poll_changes() -> [LibraryEvent] live events: label.confirmed, page.updated,
//!                                          run.finished, sync.status
//! ```
//!
//! Each write returns the [`write::Change`] (its `what` is the footer's
//! sentence, its `paths()` the files to commit) or the window's refusal, and
//! reloads the pages. Labels read as the window says them: "DOCUMENTED", or
//! "agent says DOCUMENTED" while it's an agent's ([`wording`]); the window
//! draws the same words in its heading caps.
//!
//! The library never starts an agent or a model by itself: `agents` and
//! `models` are here because writing pages needs their run records, and
//! only a caller that asks starts a run.
//!
//! # The modules
//!
//! The page format and graph (`graph`, `wiki` including `wiki::pieces`,
//! `matching`, `marks`, and `dates`, the `when:` parser), writing (`write`,
//! `review`), stateful headless sessions (`session`), user config (`config`,
//! including optional `[libraries]` slugs), agent runs' records and the models
//! they call (`agents`, `models`, `cost`, `clock`), git sync (`sync`) and the
//! shared words (`wording`). The headless domain modules came here from the
//! program in refactor 2b (Dec 3 2026): a run's debrief (`debrief`), the path
//! down from Library (`depth`), the library's health (`health`), lineage and
//! timelines (`lineage`, `timeline`, `meanwhile`), the navigator chat
//! (`navigator`), `delve page` (`page`), source reads (`reads`) and an agent's
//! report (`report`), and the hunches with the runs' refused ideas
//! (`hunches`). A new library is `init`'s, and one made from a folder
//! of Markdown notes `import`'s. The window, drawing and sound stay in the program
//! (`src/main.rs`, the window in `src/app.rs`), which uses these through
//! `use delve::…`.

pub mod actions;
pub mod agents;
pub mod claim_changes;
pub mod clock;
pub mod config;
pub mod context;
pub mod cost;
pub mod counterevidence;
pub mod dates;
pub mod debrief;
pub mod deeplink;
pub mod depth;
pub mod layout;
pub mod libraries;
pub mod lineage;
pub mod timeline;
pub mod sides;
pub mod meanwhile;
pub mod files;
pub mod files_sync;
// Funding between groups, one direction at a time (step 7.4a-2).
pub mod funding;
pub mod graph;
pub mod growth;
pub mod health;
pub mod highlights;
pub mod hunches;
pub mod import;
pub mod ingest;
pub mod init;
pub mod local;
// `marks` and `state` (and `graph::Label`) live in the leaf crate
// `crates/delve-base` since refactor 2c (Dec 3 2026), so the drawing can
// use them without this library; they read here as before.
pub use delve_base::marks;
pub mod matching;
pub mod models;
pub mod navigator;
pub mod page;
// How a page and a link record are worded in context and relies.
pub mod page_words;
// Pages grouped by their recorded place (step 7.4a-1).
pub mod places;
// PDFs through PDFium, loaded at run time (`pdf`, on by default).
#[cfg(feature = "pdf")]
pub mod pdf;
pub mod plugin;
pub mod reads;
// What relies on a page, hop by hop (step 10.11e-1).
pub mod relies;
pub mod report;
pub mod review;
pub mod sample;
pub mod schema;
pub mod search;
#[cfg(feature = "serve")]
pub mod serve;
pub mod session;
#[doc(hidden)]
pub mod source_tree;
pub use delve_base::state;
pub mod studio_pack;
pub mod sync;
#[doc(hidden)]
pub mod testdir;
pub mod web;
pub mod wiki;
pub mod wording;
pub mod write;

pub use plugin::{ActionSpec, AdapterKind, AdapterSpec, DiscoveryReport, HookKind, HookSpec, LoadedPlugin, PluginManifest, PluginTier};
pub use schema::Schema;
pub use session::{LibraryEvent, MutationOutcome, Session, UndoStack};

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::agents::Agents;
use crate::graph::{Graph, Neighbour, Thought};
use crate::write::{Change, Role};

/// One library folder, its pages loaded.
pub struct Library {
    dir: PathBuf,
    agents: Agents,
    graph: Graph,
}

/// A page that matched a find.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Found {
    pub id: String,
    pub title: String,
}

/// Author provenance for a page or a label (human, agent with optional model,
/// or a named peer).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Provenance {
    Human,
    Agent { model: Option<String> },
    Peer { handle: String },
}

/// Batch status for one page ID (`Library::pages_status`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PageStatus {
    pub id: String,
    pub found: bool,
    pub title: String,
    pub kind: &'static str,
    pub label: Option<String>,
    pub label_raw: graph::Label,
    pub label_by_agent: bool,
    pub proposed: bool,
    pub waiting: bool,
    pub provenance: Option<Provenance>,
    pub label_provenance: Option<Provenance>,
}

/// A page, read for headless callers and the phone.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PageView {
    pub id: String,
    pub title: String,
    /// "CLAIM", "OPEN QUESTION", "TOPIC" … (`wording::kind_word`).
    pub kind: &'static str,
    /// Custom kind declared by `schema.toml`, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_kind: Option<String>,
    /// Custom/extra frontmatter fields (e.g. typed fields declared by `schema.toml`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, Vec<String>>,
    /// "DOCUMENTED", or "agent says DOCUMENTED"; None for no label.
    pub label: Option<String>,
    /// Raw `graph::Label` value (`Documented`, `Disputed`, `False`, `None`).
    pub label_raw: graph::Label,
    /// "from an agent" while an agent's page waits for Keep.
    pub from_agent: Option<String>,
    /// Author provenance of the page itself.
    pub provenance: Provenance,
    /// Author provenance of the page's own label (None when unlabelled).
    pub label_provenance: Option<Provenance>,
    /// `when:` date text as written.
    pub when: String,
    /// `where:` place text as written (serialized as `"where"`).
    #[serde(rename = "where")]
    pub where_place: String,
    /// `stops:` reason on a lineage root.
    pub stops: String,
    /// `file:`, a work's own copy in `files/` (10.2a). Left out of the
    /// JSON when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
    /// `settles:`, what would settle a crux (step 7.6a). Left out of the
    /// JSON when empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub settles: String,
    /// Own plus inherited subjects, sorted.
    pub subjects: Vec<String>,
    /// Subjects written directly on this page.
    pub own_subjects: Vec<String>,
    /// Source lines on this page.
    pub sources: Vec<String>,
    /// Work metadata when this page is a work.
    pub work: Option<graph::Work>,
    /// `long: true` long-note flag.
    pub long: bool,
    /// `list: true` list-page flag.
    pub list: bool,
    /// Open or answered state when this page is a question.
    pub question: Option<graph::Question>,
    /// The text under the frontmatter (markdown).
    pub body: String,
    /// Body text split into plain runs, resolved `[[Page]]` mentions, and URLs.
    pub body_pieces: Vec<wiki::Piece>,
    pub parents: Vec<Linked>,
    pub children: Vec<Linked>,
    pub jumps: Vec<Linked>,
}

/// A page linked to the one being read, in the window's order.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Linked {
    pub id: String,
    pub title: String,
    pub kind: &'static str,
    /// The link's label, worded as `PageView::label`.
    pub label: Option<String>,
    pub label_raw: graph::Label,
    pub from_agent: Option<String>,
    pub provenance: Provenance,
    pub label_provenance: Option<Provenance>,
    pub stance: graph::Stance,
    pub influence: bool,
    pub known: Option<graph::Known>,
    pub via: Vec<String>,
    pub push: Vec<graph::Push>,
    pub funds: bool,
    pub steers: bool,
    pub when: Option<String>,
    /// A person's ties (step 7.5b): served (the role in words) and
    /// authored. Left out of the JSON when unset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub served: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub authored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// A contact jump's word (step 7.5e: taught, worked-with, related),
    /// and whether this linked page wrote it (on taught: it taught the
    /// page being read). Left out of the JSON when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<graph::Contact>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub contact_theirs: bool,
    /// A crux link (step 7.6a): the child is a question that splits the
    /// parent. Left out of the JSON when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub crux: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_words: Vec<String>,
    pub sources: usize,
    pub cites: Vec<usize>,
}

impl Library {
    /// Opens the library at `dir`, with agent runs where the window keeps
    /// them (`agents::default_root`).
    pub fn open(dir: impl AsRef<Path>) -> Library {
        Library::open_with_agents(dir, agents::default_root())
    }

    /// Opens the library at `dir`, with agent runs in `runs` (what Put back
    /// reads its copies from).
    pub fn open_with_agents(dir: impl AsRef<Path>, runs: impl Into<PathBuf>) -> Library {
        let dir = dir.as_ref().to_path_buf();
        Library { graph: graph::load(&dir), agents: Agents::new(runs.into(), dir.clone()), dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The pages as loaded, for anything the API doesn't cover yet.
    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    pub fn agents(&self) -> &Agents {
        &self.agents
    }

    pub fn agents_mut(&mut self) -> &mut Agents {
        &mut self.agents
    }

    /// Reads the folder again (after a pull, or another program's write).
    pub fn reload(&mut self) {
        self.graph = graph::load(&self.dir);
    }

    pub fn page_count(&self) -> usize {
        self.graph.thoughts.len()
    }

    /// Pages matching `text`, best first, at most `limit`: the matching and
    /// order of the window's find boxes (`Graph::find`).
    pub fn find(&self, text: &str, limit: usize) -> Vec<Found> {
        self.graph.find(text, limit).into_iter().map(|t| Found { id: t.id.clone(), title: t.title.clone() }).collect()
    }

    /// The page `id` with its links, or None when there's no such page.
    pub fn page(&self, id: &str) -> Option<PageView> {
        let t = self.graph.get(id)?;
        let around = self.graph.neighbours(id);
        let linked = |list: &[Neighbour]| list.iter().filter_map(|n| self.graph.get(&n.id).map(|other| linked(other, n))).collect();
        Some(PageView {
            id: t.id.clone(),
            title: t.title.clone(),
            kind: wording::kind_word(t),
            custom_kind: t.custom_kind.clone(),
            fields: t.extra_fields.clone(),
            label: wording::label_words(t.label, t.label_by_agent),
            label_raw: t.label,
            from_agent: from_agent(t),
            provenance: page_provenance(t),
            label_provenance: label_provenance(t.label, t.label_by_agent, t.label_model.as_deref()),
            when: t.dates.clone(),
            where_place: t.place.clone(),
            stops: t.stops.clone(),
            file: t.file.clone(),
            settles: t.settles.clone(),
            subjects: t.subjects.clone(),
            own_subjects: t.own_subjects.clone(),
            sources: t.sources.clone(),
            work: t.work.clone(),
            long: t.long,
            list: t.list,
            question: t.question,
            body: t.body.clone(),
            body_pieces: wiki::pieces(&self.graph, &t.body),
            parents: linked(&around.parents),
            children: linked(&around.children),
            jumps: linked(&around.jumps),
        })
    }

    /// Batch status lookup for `ids`, preserving the exact input order.
    /// Sets `waiting: true` whenever the page is proposed, its own label is
    /// by an agent, or any neighbour link on the page has `label_by_agent`.
    pub fn pages_status(&self, ids: &[&str]) -> Vec<PageStatus> {
        ids.iter()
            .map(|id| match self.graph.get(id) {
                None => PageStatus {
                    id: (*id).to_string(),
                    found: false,
                    title: String::new(),
                    kind: "",
                    label: None,
                    label_raw: graph::Label::None,
                    label_by_agent: false,
                    proposed: false,
                    waiting: false,
                    provenance: None,
                    label_provenance: None,
                },
                Some(t) => {
                    let around = self.graph.neighbours(id);
                    let link_waiting = around.parents.iter().chain(&around.children).chain(&around.jumps).any(|n| n.label_by_agent);
                    let waiting = t.proposed || t.label_by_agent || link_waiting;
                    PageStatus {
                        id: t.id.clone(),
                        found: true,
                        title: t.title.clone(),
                        kind: wording::kind_word(t),
                        label: wording::label_words(t.label, t.label_by_agent),
                        label_raw: t.label,
                        label_by_agent: t.label_by_agent,
                        proposed: t.proposed,
                        waiting,
                        provenance: Some(page_provenance(t)),
                        label_provenance: label_provenance(t.label, t.label_by_agent, t.label_model.as_deref()),
                    }
                }
            })
            .collect()
    }

    /// A new page called `title` under `parent` (the user's, not an agent's).
    /// Refused, as the window's add box refuses it, when a page with that
    /// title, or that `aka:` name, is already the parent or linked to it.
    pub fn add_under(&mut self, parent: &str, title: &str) -> Result<(String, Change), String> {
        if let Some(taken) = write::taken_here(&self.graph, parent, title) {
            return Err(taken);
        }
        let added = write::add(&self.dir, &self.graph, title, Some((parent, Role::Child)), false);
        self.reload();
        added
    }

    /// A page elsewhere that a new page called `title` under `parent` would
    /// likely duplicate (`write::likely_same`: the add box offers to link it
    /// first). None when the name is new there.
    pub fn likely_same(&self, parent: &str, title: &str) -> Option<Found> {
        write::likely_same(&self.graph, parent, title).map(|t| Found { id: t.id.clone(), title: t.title.clone() })
    }

    /// Links the page `id` under `parent` as its child: the add box's Enter
    /// on an existing page (`write::link`), with its refusals.
    pub fn link_under(&mut self, parent: &str, id: &str) -> Result<Change, String> {
        let linked = write::link(&self.graph, parent, Role::Child, id);
        self.reload();
        linked
    }

    /// Sets what the page is (claim, question, hunch, work …), as `delve
    /// kind` does (`write::set_what`).
    pub fn set_kind(&mut self, id: &str, what: graph::What) -> Result<Change, String> {
        let set = write::set_what(&self.graph, id, what);
        self.reload();
        set
    }

    /// Writes the page's text (`write::set_body`, as `delve body`).
    pub fn set_note(&mut self, id: &str, text: &str) -> Result<Change, String> {
        let set = write::set_body(&self.graph, id, text);
        self.reload();
        set
    }

    /// Sets a work page's `link:` (its URL), through `write::set_work`.
    pub fn set_work_link(&mut self, id: &str, url: &str) -> Result<Change, String> {
        let set = write::set_work(&self.graph, id, &[("link", url)]);
        self.reload();
        set
    }

    /// The review list's rows (Ctrl+R's, `review::rows`).
    pub fn review_rows(&self) -> Vec<review::ReviewRow> {
        review::rows(&self.graph)
    }

    /// Pages an agent made that wait for Keep, by title.
    pub fn waiting(&self) -> Vec<Found> {
        let mut list: Vec<&Thought> = self.graph.thoughts.values().filter(|t| t.proposed).collect();
        list.sort_by_cached_key(|t| (t.title.to_lowercase(), t.id.clone()));
        list.into_iter().map(|t| Found { id: t.id.clone(), title: t.title.clone() }).collect()
    }

    /// Confirms the agent's label on the link between `page` and `other`
    /// (the review list's Enter on a link's row).
    pub fn confirm_link_label(&mut self, page: &str, other: &str) -> Result<Change, String> {
        let confirmed = write::confirm_link_label(&self.graph, page, other);
        self.reload();
        confirmed
    }

    /// Keep: the page stands, and every agent's label in it is confirmed.
    pub fn keep(&mut self, id: &str) -> Result<Change, String> {
        let kept = write::accept(&self.graph, id);
        self.reload();
        kept
    }

    /// Put back: what the latest agents changed in the page is undone (a
    /// page an agent made goes to the archive).
    pub fn put_back(&mut self, id: &str) -> Result<Change, String> {
        let put = write::put_back_page(&self.dir, &self.graph, &self.agents, id).map(|(change, _)| change);
        self.reload();
        put
    }

    /// Confirms the agent's label on the page.
    pub fn confirm_label(&mut self, id: &str) -> Result<Change, String> {
        let confirmed = write::confirm_label(&self.graph, id);
        self.reload();
        confirmed
    }

    /// Pull, commit `paths` with `message`, push: one run of the window's
    /// sync (`sync::run`), waiting for it. None when the folder isn't in a
    /// git repo with an upstream (or `DELVE_SYNC=off`); then nothing runs.
    /// Reloads the pages after.
    pub fn sync(&mut self, paths: &[PathBuf], message: &str) -> Option<sync::Outcome> {
        let repo = sync::repo_of(&self.dir)?;
        let outcome = sync::run(&sync::Job::new(repo, paths.to_vec(), message.to_string()));
        self.reload();
        Some(outcome)
    }
}

fn from_agent(t: &Thought) -> Option<String> {
    t.proposed.then(|| wording::FROM_AN_AGENT.to_string())
}

fn page_provenance(t: &Thought) -> Provenance {
    if t.proposed {
        Provenance::Agent { model: t.model.clone() }
    } else {
        Provenance::Human
    }
}

fn label_provenance(label: graph::Label, by_agent: bool, model: Option<&str>) -> Option<Provenance> {
    if label == graph::Label::None {
        return None;
    }
    if by_agent {
        Some(Provenance::Agent { model: model.map(str::to_string) })
    } else {
        Some(Provenance::Human)
    }
}

fn linked(other: &Thought, link: &Neighbour) -> Linked {
    Linked {
        id: other.id.clone(),
        title: other.title.clone(),
        kind: wording::kind_word(other),
        label: wording::label_words(link.label, link.label_by_agent),
        label_raw: link.label,
        from_agent: from_agent(other),
        provenance: page_provenance(other),
        label_provenance: label_provenance(link.label, link.label_by_agent, link.label_model.as_deref()),
        stance: link.stance,
        influence: link.influence,
        known: link.known,
        via: link.via.clone(),
        push: link.push.clone(),
        funds: link.funds,
        steers: link.steers,
        when: link.when.clone(),
        served: link.served,
        authored: link.authored,
        role: link.role.clone(),
        contact: link.contact,
        contact_theirs: link.contact_theirs,
        crux: link.crux,
        custom_words: link.custom_words.clone(),
        sources: link.sources,
        cites: link.cites.clone(),
    }
}

#[cfg(test)]
mod api_tests;
