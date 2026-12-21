//! A page and what it is: `Thought`, its kind (`What`, `Kind`), a
//! question's state (`Question`), a child's `Stance` and a work's fields
//! (`Work`). Moved out of `graph.rs` (split 1b); re-exported from `graph`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::{Label, MergeMark};

/// A thought that asks something instead of claiming it. It carries no label
/// of its own: its children carry the labels (research truth rules).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Question {
    /// Still being worked on.
    Open,
    /// Answered as far as the record allows; the answer is in its text.
    Answered,
}

impl Question {
    /// `open` or `answered`; empty or `none` means not a question.
    pub fn parse(text: &str) -> Option<Option<Question>> {
        match text.trim().to_ascii_lowercase().as_str() {
            "open" => Some(Some(Question::Open)),
            "answered" => Some(Some(Question::Answered)),
            "" | "none" => Some(None),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Question::Open => "open",
            Question::Answered => "answered",
        }
    }
}

/// What a page is (`kind:` in its frontmatter). Left out, it's a plain
/// thing: an event. A group (step 7.1a) and a person (7.5a) are plain
/// things in every rule; only their word, icon and warning differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub enum What {
    #[default]
    Thing,
    Claim,
    Question,
    Hunch,
    Position,
    Work,
    Group,
    Person,
}

impl What {
    /// Every kind, for the tests that check each list of kinds written out
    /// in help, prompts and docs names them all (retro of 7.1). A new kind
    /// fails to compile in `every_kind_is_in_what_all` until it's added.
    pub const ALL: [What; 8] = [What::Thing, What::Claim, What::Question, What::Hunch, What::Position, What::Work, What::Group, What::Person];

    /// One word; empty, `none` or `thing` is a plain thing.
    pub fn parse(text: &str) -> Option<What> {
        match text.trim().to_ascii_lowercase().as_str() {
            "" | "none" | "thing" => Some(What::Thing),
            "claim" => Some(What::Claim),
            "question" => Some(What::Question),
            "hunch" => Some(What::Hunch),
            "position" => Some(What::Position),
            "work" => Some(What::Work),
            "group" => Some(What::Group),
            "person" => Some(What::Person),
            _ => None,
        }
    }

    /// The word written in `kind:`; empty for a plain thing.
    pub fn word(self) -> &'static str {
        match self {
            What::Thing => "",
            What::Claim => "claim",
            What::Question => "question",
            What::Hunch => "hunch",
            What::Position => "position",
            What::Work => "work",
            What::Group => "group",
            What::Person => "person",
        }
    }

    /// Questions, hunches and positions claim nothing themselves, so they
    /// take no label: their children carry the labels.
    pub fn takes_label(self) -> bool {
        !matches!(self, What::Question | What::Hunch | What::Position)
    }
}

/// A child's stance on its parent: for or against it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
pub enum Stance {
    #[default]
    None,
    For,
    Against,
}

impl Stance {
    pub fn parse(text: &str) -> Option<Stance> {
        match text.trim().to_ascii_lowercase().as_str() {
            "for" => Some(Stance::For),
            "against" => Some(Stance::Against),
            "" | "none" => Some(Stance::None),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Stance::None => "",
            Stance::For => "for",
            Stance::Against => "against",
        }
    }
}

/// A book, podcast, video, paper or article.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Work {
    pub format: String,
    pub by: String,
    pub link: String,
    /// A video page (`format: video`; `docs/reference/explainers-and-phone.md`):
    /// its music folder (`piece:`), where it's got to
    /// (`stage:`), and for a native explainer its cue sheet (`sheet:`).
    /// Empty on every other work.
    pub piece: String,
    pub stage: String,
    pub sheet: String,
}

impl Work {
    /// A video page with a cue sheet: Enter plays it in the notes' place.
    pub fn playable(&self) -> bool {
        self.format.eq_ignore_ascii_case("video") && !self.sheet.is_empty()
    }

    /// Where its cue sheet is: `~/…` from the home folder, an absolute path
    /// as written, and otherwise inside `<explainers_dir>/<piece>/<sheet>`.
    pub fn sheet_path(&self, home: &std::path::Path, explainers_dir: &std::path::Path) -> Option<std::path::PathBuf> {
        if self.sheet.is_empty() {
            return None;
        }
        if let Some(rest) = self.sheet.strip_prefix("~/") {
            return Some(home.join(rest));
        }
        let p = std::path::Path::new(&self.sheet);
        if p.is_absolute() {
            return Some(p.to_path_buf());
        }
        Some(explainers_dir.join(&self.piece).join(p))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Kind {
    Root,
    /// Only in today's research folder: an index heading of its README.
    Topic,
    /// Only in today's research folder: a long note, read-only.
    Note,
    /// A page that can be written: every page in a library.
    Thought,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Thought {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub label: Label,
    /// Set when the page is a question (`kind: question`, with `state: open`
    /// or `answered`; today's `question:` line still reads). Some only when
    /// `what` is `What::Question`.
    pub question: Option<Question>,
    /// `from: agent`: an agent made it (today's `status: proposed` still
    /// reads as this).
    pub proposed: bool,
    /// `when:` (today's `dates:` still reads): a year, a span, "c. 300 BC".
    pub dates: String,
    /// Markdown shown in the notes pane.
    pub body: String,
    /// One line each.
    pub sources: Vec<String>,
    pub path: Option<PathBuf>,
    pub what: What,
    /// `long: true`: a long note. Still `Kind::Thought`, so the user can write it.
    pub long: bool,
    /// `list: true` on a long note: a list page (To read). Its links are
    /// entries, not connections, so they make no jumps.
    pub list: bool,
    /// `home: true`: this page is the library's Home page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub home: bool,
    /// The list pages that name this page, by id ("on To read").
    pub on_lists: Vec<String>,
    /// Its own label is an agent's, not yet confirmed.
    pub label_by_agent: bool,
    /// The model that set its agent's label (`agent MODEL: LABEL`), if named.
    pub label_model: Option<String>,
    /// `model:`: the model that made the page, like "claude/claude-opus-5-5".
    pub model: Option<String>,
    /// Its own subjects plus those inherited through plain parent links, sorted.
    pub subjects: Vec<String>,
    pub own_subjects: Vec<String>,
    /// `where:`.
    pub place: String,
    /// `file:`: a work's own copy, a name in the library's `files/`
    /// (`crate::files`). Empty: none written.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file: String,
    pub work: Option<Work>,
    /// `merge:`: a proposal that this page goes into another (None: none).
    pub merge: Option<MergeMark>,
    /// `stray: fine`: the user said this claim is fine where it is (under a
    /// song or a book), so the strays list leaves it out
    /// (`health::strays`). User's mark, never an agent's.
    pub stray_fine: bool,
    /// The first subject its own `subjects:` line writes, in the page's
    /// order (`own_subjects` is sorted): Meanwhile's lane for the page
    /// (step 6.7a). None: no `subjects:` of its own.
    pub first_subject: Option<String>,
    /// `stops:`: why a root's line of influence stops here, in the hub's
    /// words (step 6.9). Empty: none written; the views say
    /// `lineage::ROOT_STOP` (`lineage::stop_words`).
    pub stops: String,
    /// `settles:`: what would settle a crux, one line (step 7.6a).
    pub settles: String,
    /// Custom kind declared in `<library>/schema.toml`, if any (8.5c).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_kind: Option<String>,
    /// Extra frontmatter fields beyond Delve's core keys (typed via `schema.toml`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_fields: BTreeMap<String, Vec<String>>,
}

impl Thought {
    /// A thought with nothing but a name.
    pub(crate) fn blank(id: &str, title: &str, kind: Kind, path: Option<PathBuf>) -> Thought {
        Thought {
            id: id.to_string(),
            title: title.to_string(),
            kind,
            label: Label::None,
            question: None,
            proposed: false,
            dates: String::new(),
            body: String::new(),
            sources: Vec::new(),
            path,
            what: What::Thing,
            long: false,
            list: false,
            home: false,
            on_lists: Vec::new(),
            label_by_agent: false,
            label_model: None,
            model: None,
            subjects: Vec::new(),
            own_subjects: Vec::new(),
            place: String::new(),
            file: String::new(),
            work: None,
            merge: None,
            stray_fine: false,
            first_subject: None,
            stops: String::new(),
            settles: String::new(),
            custom_kind: None,
            extra_fields: BTreeMap::new(),
        }
    }
}
