//! One link line's words (`LinkWords`): reading a line (`parse_link`),
//! writing it back (`LinkWords::line`), and the label an influence link
//! can't carry (`documented_refusal`). Moved out of `graph.rs` (step 7.5b)
//! so its loader has room; re-exported from `graph`.

use std::collections::BTreeSet;

use super::{agent_label_word, carriers_words, parse_label_by, Known, Label, Push, Stance};

/// Why this link can't carry its label, or None: DOCUMENTED (the user's or an
/// agent's) on an `exposure` or `inference` link. Every write of a link's
/// label checks it (`write`), and scan reports a page that breaks it.
pub fn documented_refusal(words: &LinkWords) -> Option<String> {
    if words.label != Label::Documented {
        return None;
    }
    match words.known? {
        Known::OwnWords => None,
        Known::Exposure => Some("an exposure link can't be DOCUMENTED: that it moved them is DISPUTED without their own words".into()),
        Known::Inference => Some("an inference link can't be DOCUMENTED: a scholar's argument is DISPUTED at most".into()),
    }
}

/// One link line, read: `id`, then any of these after `|`, in any order: a
/// label (`agent: LABEL` when an agent's), `for` or `against`, `influence`,
/// how an influence is known (`own-words`, `exposure`, `inference`), its
/// carriers (`via book`), `pushed` or `pulled`, and source numbers like
/// `1, 3`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LinkWords {
    pub id: String,
    pub label: Label,
    pub by_agent: bool,
    /// The model an agent's label names (`agent MODEL: LABEL`). Written only
    /// while `by_agent`, so confirming (by_agent off) drops it too.
    pub model: Option<String>,
    pub stance: Stance,
    pub influence: bool,
    /// The source numbers, sorted, each once.
    pub numbers: Vec<usize>,
    /// The source numbers as written ("3, 1"), to write back unchanged.
    pub numbers_text: String,
    /// How the influence is known. None on a line that doesn't say.
    pub known: Option<Known>,
    /// The words after `via`, as written and in order (an unknown one is
    /// kept, so scan can warn and nothing is lost).
    pub via: Vec<String>,
    /// `pushed` and `pulled` as written: one at most, unless a page gives
    /// both (kept, and scan warns).
    pub push: Vec<Push>,
    /// A tie between groups (step 7.1b): the parent funds the child (money
    /// passed) or steers it (founded it, runs it, staffs its leadership or
    /// sets its agenda). A line may say both.
    pub funds: bool,
    pub steers: bool,
    /// `when SPAN`: the tie's year or span, as written (a `dates::parse`
    /// form). One per line, for both words.
    pub when: Option<String>,
    /// A person's ties (step 7.5b): `served`, the parent a group and the
    /// child a person who served it (staff, member, client), and
    /// `authored`, the parent a person and the child a work or position
    /// they wrote or argued. `as ROLE` is the role in words, on a
    /// `served` line (`as director`, `as client`).
    pub served: bool,
    pub authored: bool,
    pub role: Option<String>,
    /// A contact link (step 7.5e), on a jump between two people: one of
    /// `taught`, `worked-with` or `related`, one per line.
    pub contact: Option<Contact>,
    /// A crux (step 7.6a), on a parent/child link between two questions:
    /// the child is a question that splits the parent. No side, no label.
    pub crux: bool,
    /// Custom link words declared in `<library>/schema.toml`.
    pub custom_words: Vec<String>,
}

/// A contact link's word (step 7.5e): two people were in reach of each
/// other, a channel between them existed; never that an idea passed. On a
/// jump only. `taught` reads from the page that writes the line (it taught
/// the other); `worked-with` and `related` read the same from both ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Contact {
    Taught,
    WorkedWith,
    Related,
}

impl Contact {
    pub const ALL: [Contact; 3] = [Contact::Taught, Contact::WorkedWith, Contact::Related];

    /// The word on a link line.
    pub fn word(self) -> &'static str {
        match self {
            Contact::Taught => "taught",
            Contact::WorkedWith => "worked-with",
            Contact::Related => "related",
        }
    }

    pub fn parse(word: &str) -> Option<Contact> {
        Contact::ALL.into_iter().find(|c| c.word() == word)
    }

    /// The link from the page you're on, with the other page selected:
    /// `theirs` is whether the other page wrote the line (on `taught`, it
    /// taught you). `taught this`, `this taught them`, `worked with this`,
    /// `related to this`.
    pub fn said(self, theirs: bool) -> &'static str {
        match self {
            Contact::Taught if theirs => "taught this",
            Contact::Taught => "this taught them",
            Contact::WorkedWith => "worked with this",
            Contact::Related => "related to this",
        }
    }
}

impl LinkWords {
    /// True when the line says `funds` or `steers`.
    pub fn tie(&self) -> bool {
        self.funds || self.steers
    }

    /// The line again: `id | funds | steers | served | authored | taught |
    /// crux | when 1973– | as ROLE | for | influence |
    /// own-words | via book | pulled | agent: LABEL | 1, 3`, with only the
    /// words that are set.
    pub fn line(&self) -> String {
        let mut parts = vec![self.id.clone()];
        if self.funds {
            parts.push("funds".into());
        }
        if self.steers {
            parts.push("steers".into());
        }
        if self.served {
            parts.push("served".into());
        }
        if self.authored {
            parts.push("authored".into());
        }
        if let Some(contact) = self.contact {
            parts.push(contact.word().into());
        }
        if self.crux {
            parts.push("crux".into());
        }
        if let Some(when) = &self.when {
            parts.push(format!("when {when}"));
        }
        if let Some(role) = &self.role {
            parts.push(format!("as {role}"));
        }
        if self.stance != Stance::None {
            parts.push(self.stance.word().into());
        }
        if self.influence {
            parts.push("influence".into());
        }
        if let Some(known) = self.known {
            parts.push(known.word().into());
        }
        for carrier in &self.via {
            parts.push(format!("via {carrier}"));
        }
        for push in &self.push {
            parts.push(push.word().into());
        }
        for word in &self.custom_words {
            parts.push(word.clone());
        }
        if self.label != Label::None {
            parts.push(if self.by_agent { agent_label_word(self.label, self.model.as_deref()) } else { self.label.word().into() });
        }
        if !self.numbers_text.trim().is_empty() {
            parts.push(self.numbers_text.trim().to_string());
        }
        parts.join(" | ")
    }
}

/// Reads a link line (see `LinkWords`).
pub fn parse_link(text: &str) -> Result<LinkWords, String> {
    parse_link_with_custom(text, None)
}

/// Reads a link line, additionally accepting any declared custom link words from `schema.toml`.
pub fn parse_link_with_custom(text: &str, custom_words: Option<&BTreeSet<String>>) -> Result<LinkWords, String> {
    let mut parts = text.split('|').map(str::trim);
    let id = parts.next().unwrap_or("").trim_end_matches(".md").to_string();
    if id.is_empty() {
        return Err(format!("'{text}' names no thought"));
    }
    let mut words = LinkWords { id, ..LinkWords::default() };
    let (mut had_label, mut had_numbers) = (false, false);
    for part in parts.filter(|p| !p.is_empty()) {
        let lower = part.to_ascii_lowercase();
        if lower == "for" || lower == "against" {
            if words.stance != Stance::None {
                return Err(format!("'{text}' gives two stances"));
            }
            words.stance = Stance::parse(&lower).expect("for or against");
        } else if lower == "influence" {
            words.influence = true;
        } else if lower == "funds" || lower == "steers" {
            let said = if lower == "funds" { &mut words.funds } else { &mut words.steers };
            if *said {
                return Err(format!("'{text}' says {lower} twice"));
            }
            *said = true;
        } else if lower == "served" || lower == "authored" {
            let said = if lower == "served" { &mut words.served } else { &mut words.authored };
            if *said {
                return Err(format!("'{text}' says {lower} twice"));
            }
            *said = true;
        } else if let Some(contact) = Contact::parse(&lower) {
            if let Some(first) = words.contact.replace(contact) {
                return Err(format!("'{text}' says {} and {}: one contact word per line (taught, worked-with or related)", first.word(), contact.word()));
            }
        } else if lower == "crux" {
            if words.crux {
                return Err(format!("'{text}' says crux twice"));
            }
            words.crux = true;
        } else if lower.split_whitespace().collect::<Vec<_>>() == ["worked", "with"] {
            return Err(format!("'{part}' in '{text}' is two words: write worked-with (a link word is one word)"));
        } else if lower == "as" || lower.starts_with("as ") {
            let role = part["as".len()..].trim();
            if role.is_empty() {
                return Err(format!("'{part}' in '{text}' gives no role (as director, as client)"));
            }
            if words.role.replace(role.to_string()).is_some() {
                return Err(format!("'{text}' gives its role twice"));
            }
        } else if lower == "when" || lower.starts_with("when ") {
            let span = part["when".len()..].trim();
            if span.is_empty() {
                return Err(format!("'{part}' in '{text}' gives no year or span (when 1973–)"));
            }
            if words.when.replace(span.to_string()).is_some() {
                return Err(format!("'{text}' gives its when twice"));
            }
        } else if let Some(known) = Known::parse(&lower) {
            if words.known.is_some() {
                return Err(format!("'{text}' gives two ways the influence is known"));
            }
            words.known = Some(known);
        } else if lower == "via" || lower.starts_with("via ") {
            // As written, so an unknown carrier is kept (scan warns).
            let carrier = part["via".len()..].trim();
            if carrier.is_empty() {
                return Err(format!("'{part}' in '{text}' names no carrier ({})", carriers_words()));
            }
            words.via.push(carrier.to_string());
        } else if let Some(push) = Push::parse(&lower) {
            if words.push.contains(&push) {
                return Err(format!("'{text}' says {} twice", push.word()));
            }
            words.push.push(push);
        } else if part.chars().any(|c| c.is_ascii_digit()) && part.chars().all(|c| c.is_ascii_digit() || matches!(c, ',' | ';' | ' ')) {
            if had_numbers {
                return Err(format!("'{text}' gives its source numbers twice"));
            }
            had_numbers = true;
            for number in part.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()) {
                words.numbers.push(number.parse::<usize>().map_err(|_| format!("'{number}' in '{text}' is not a source number"))?);
            }
            words.numbers_text = part.to_string();
        } else if let Some((label, by_agent, model)) = parse_label_by(part) {
            if had_label {
                return Err(format!("'{text}' gives two labels"));
            }
            had_label = true;
            words.label = label;
            words.by_agent = by_agent;
            words.model = model;
        } else if custom_words.is_some_and(|set| set.contains(&lower)) {
            if words.custom_words.contains(&lower) {
                return Err(format!("'{text}' says '{lower}' twice"));
            }
            words.custom_words.push(lower);
        } else {
            return Err(format!("'{part}' in '{text}' is not DOCUMENTED, DISPUTED or FALSE, for or against, influence, own-words, exposure or inference, via and a carrier, pushed or pulled, funds or steers, served or authored, taught, worked-with or related, crux, when and a span, as and a role, or source numbers"));
        }
    }
    words.numbers.sort_unstable();
    words.numbers.dedup();
    Ok(words)
}

