//! A link between two pages (`Link`, `LinkKind`) and one neighbour of a
//! page as it's drawn (`Neighbour`). Moved out of `graph.rs` (split 1b);
//! re-exported from `graph`.

use super::{Contact, Known, Label, Push, Stance};

/// A link as one side wrote it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub kind: LinkKind,
    pub label: Label,
    /// How many sources back it: the ticks on its stub.
    pub sources: usize,
    /// The child's stance on the parent (child links only).
    pub stance: Stance,
    /// On a child link: the parent led to the child (the child came from
    /// it). Subjects don't pass down an influence link.
    pub influence: bool,
    /// Its label is an agent's, not yet confirmed.
    pub label_by_agent: bool,
    /// The model that set that agent's label, if named.
    pub label_model: Option<String>,
    /// The page that wrote it, and which of that page's sources (numbered
    /// from 1) back it, smallest first: its ticks, in order along the trace.
    pub on: String,
    pub cites: Vec<usize>,
    /// The influence words as written (`LinkWords`): how it's known, its
    /// carriers and pushed or pulled. None and empty on other links.
    pub known: Option<Known>,
    pub via: Vec<String>,
    pub push: Vec<Push>,
    /// A tie between groups (step 7.1b): the parent (`from`) funds or
    /// steers the child, maybe `when` a year or span. Subjects don't pass
    /// down a tie.
    pub funds: bool,
    pub steers: bool,
    pub when: Option<String>,
    /// A person's ties (step 7.5b): the parent (a group) was served by the
    /// child (a person), `as` a role; or the parent (a person) authored
    /// the child (a work or position). Subjects don't pass down either.
    pub served: bool,
    pub authored: bool,
    pub role: Option<String>,
    /// A contact jump (step 7.5e) between two people: `from` taught `to`,
    /// or they worked together or are related. No subjects pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<Contact>,
    /// A crux (step 7.6a): `to` is a question that splits `from`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub crux: bool,
    /// Custom link words declared in `<library>/schema.toml`, empty on standard libraries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_words: Vec<String>,
}

impl Link {
    /// A link with no label, stance or influence.
    pub fn plain(from: &str, to: &str, kind: LinkKind) -> Link {
        Link { from: from.to_string(), to: to.to_string(), kind, label: Label::None, sources: 0, stance: Stance::None, influence: false, label_by_agent: false, label_model: None, on: from.to_string(), cites: Vec::new(), known: None, via: Vec::new(), push: Vec::new(), funds: false, steers: false, when: None, served: false, authored: false, role: None, contact: None, crux: false, custom_words: Vec::new() }
    }

    /// True when it says `funds` or `steers`.
    pub fn tie(&self) -> bool {
        self.funds || self.steers
    }

    /// True when it says `served` or `authored` (step 7.5b).
    pub fn joins(&self) -> bool {
        self.served || self.authored
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum LinkKind {
    /// `from` is the parent of `to`.
    Child,
    Jump,
}

/// One neighbour of a thought, ready to draw.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Neighbour {
    pub id: String,
    pub label: Label,
    pub sources: usize,
    pub stance: Stance,
    pub influence: bool,
    pub label_by_agent: bool,
    /// The model that set that agent's label, if named.
    pub label_model: Option<String>,
    /// The source numbers its ticks stand for, in order, and whether they
    /// are the centre's own sources (the link was written on the centre)
    /// or the other page's.
    pub cites: Vec<usize>,
    pub cites_here: bool,
    /// The influence words from either side that writes the link: how it's
    /// known (the first side that says), every carrier and push word.
    pub known: Option<Known>,
    pub via: Vec<String>,
    pub push: Vec<Push>,
    /// The tie words from either side that writes the link: funds, steers,
    /// and the first side's span.
    pub funds: bool,
    pub steers: bool,
    pub when: Option<String>,
    /// `served` and `authored` from either side, and the first side's role.
    pub served: bool,
    pub authored: bool,
    pub role: Option<String>,
    /// A contact jump's word (step 7.5e), and whether the other page wrote
    /// it (on `taught`: it taught the centre).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<Contact>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub contact_theirs: bool,
    /// A crux link (step 7.6a) from either side: the child splits the parent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub crux: bool,
    /// Custom link words declared in `schema.toml`, empty on standard libraries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_words: Vec<String>,
}

impl Neighbour {
    pub fn new(id: &str) -> Neighbour {
        Neighbour { id: id.to_string(), label: Label::None, sources: 0, stance: Stance::None, influence: false, label_by_agent: false, label_model: None, cites: Vec::new(), cites_here: false, known: None, via: Vec::new(), push: Vec::new(), funds: false, steers: false, when: None, served: false, authored: false, role: None, contact: None, contact_theirs: false, crux: false, custom_words: Vec::new() }
    }
}
