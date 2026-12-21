//! `delve page`: a whole page in one call ("Delve
//! agents write a whole page in one step").
//!
//! Every tool call an agent makes re-sends its whole conversation, so a
//! page written field by field (`add`, `kind`, `when`, `source` ×3,
//! `body`, `label`, `stance`, `cite`) costs many steps. `delve page` takes
//! the same fields as one here-document:
//!
//! ```text
//! delve page <<'EOF'
//! title: Chrysippus's five indemonstrable arguments
//! child-of: stoic-logic
//! link-label: documented
//! stance: for
//! cite: 1
//! kind: claim
//! when: c. 250 BC
//! label: documented
//! subject: history
//! source: Diogenes Laertius, Lives VII §§79–81 (Loeb, 1925) --read excerpts
//! ---
//! The text (markdown), as `delve body` takes it.
//! EOF
//! ```
//!
//! **It is the single commands, played in a fixed order** (`steps`): each
//! header line becomes the one command it names, run through the same code
//! (`apply`, which `delve add` … `delve cite` use too), so the page, its
//! rules and the run's `written.log` are byte for byte what those commands
//! would have given. **All or nothing:** the whole play runs first in a
//! scratch copy of the library; only if every step goes through is it
//! played again on the real one (and undone if that fails half way, which
//! only a write racing it can cause). A refusal names the header line.

use std::fs;
use std::path::{Path, PathBuf};

use crate::graph;
use crate::report;
use crate::write::{self, Change, Role};

/// One single command, as the command line gives it to `apply`.
#[derive(Debug, Clone, Default)]
pub struct Call {
    pub command: String,
    pub words: Vec<String>,
    /// `--child-of ID` and the rest (add, link), as the command line has it:
    /// `Role::Child` for --child-of.
    pub link: Option<(Role, String)>,
    /// `source --read HOW`.
    pub read: Option<String>,
    /// `body`'s text (stdin).
    pub text: Option<String>,
    /// `link --influence --known W [--via C]... [--pushed|--pulled]`, and
    /// `delve page`'s `influence:` line: the link is an influence, with
    /// these words. None: a plain link, as before.
    pub influence: Option<write::Influence>,
    /// `link --funds|--steers OTHER [--when SPAN]`, and `delve page`'s
    /// `funds:` and `steers:` lines: the link is a tie between groups,
    /// the parent acting (step 7.1b). None: not a tie.
    pub tie: Option<write::Tie>,
}

/// What one command did: its change, the id it added, and what it says.
#[derive(Debug, Clone)]
pub struct Done {
    pub change: Change,
    pub added: Option<String>,
    pub said: String,
}

/// One writing command (`delve add` … `delve cite`), on the library as it is
/// on disk now. `under_agent`: started by an agent (`--read` is required).
/// The caller sets `write::for_review` first and writes the log (`tell`).
pub fn apply(dir: &Path, call: &Call, under_agent: bool) -> Result<Done, String> {
    apply_checked(dir, call, under_agent, None)
}

// Check and resolve mentions against the same graph, including during replay.
fn apply_checked(dir: &Path, call: &Call, under_agent: bool, hunt: Option<&crate::agents::hunt::Hunt>) -> Result<Done, String> {
    let graph = graph::load(dir);
    if let Some(hunt) = hunt {
        hunt.check_call(&graph, call)?;
    }
    let w = &call.words;
    let label = |word: &str| graph::Label::parse(word).ok_or(format!("'{word}' is not documented, disputed, false or none"));
    let change = match call.command.as_str() {
        "add" => {
            let link = call.link.as_ref().map(|(role, id)| (id.as_str(), *role));
            let (id, change) = write::add(dir, &graph, &w[0], link, true)?;
            let said = format!("{} [{id}], marked from an agent", change.what);
            return Ok(Done { change, added: Some(id), said });
        }
        "kind" => {
            let what = graph::What::parse(&w[1]).ok_or(format!("'{}' is not claim, question, hunch, position, work, group, person or none", w[1]))?;
            write::set_what(&graph, &w[0], what)?
        }
        "subject" => {
            let word = write::subject_word(&w[2])?;
            let own = graph.get(&w[0]).map(|t| t.own_subjects.clone()).ok_or(format!("there's no thought '{}'", w[0]))?;
            let subjects: Vec<String> = match w[1].as_str() {
                "add" if own.contains(&word) => return Err(format!("'{}' already has the subject {word}", w[0])),
                "add" => own.into_iter().chain([word]).collect(),
                "remove" if !own.contains(&word) => return Err(format!("'{}' has no subject {word} of its own (an inherited one comes from a parent)", w[0])),
                "remove" => own.into_iter().filter(|s| *s != word).collect(),
                other => return Err(format!("'{other}' is not add or remove")),
            };
            write::set_subjects(&graph, &w[0], &subjects)?
        }
        "stance" => {
            let stance = graph::Stance::parse(&w[2]).ok_or(format!("'{}' is not for, against or none", w[2]))?;
            write::set_stance(&graph, &w[0], &w[1], stance)?
        }
        "when" => write::set_when(&graph, &w[0], &w[1])?,
        "where" => write::set_place(&graph, &w[0], &w[1])?,
        "stops" => write::set_stops(&graph, &w[0], &w[1])?,
        // `delve settles` (step 7.7a), and `delve page`'s `settles:` line.
        "settles" => write::set_settles(&graph, &w[0], &w[1])?,
        "aka" => write::set_aka(&graph, &w[0], &w[1])?,
        "confirm" if w.len() == 1 => write::confirm_label(&graph, &w[0])?,
        "confirm" => write::confirm_link_label(&graph, &w[0], &w[1])?,
        "link" => {
            let (role, other) = call.link.as_ref().ok_or("link needs one of --child-of, --parent-of, --jump-to")?;
            // "A --child-of B": B is A's parent.
            let seen_from_a = match role {
                Role::Child => Role::Parent,
                Role::Parent => Role::Child,
                Role::Jump => Role::Jump,
            };
            if let Some(tie) = &call.tie {
                let (change, needs_cite) = write::link_tie(&graph, &w[0], seen_from_a, other, tie)?;
                let mut said = change.what.clone();
                if let Some(pages) = needs_cite {
                    said.push_str(&format!("\n{} needs a source: delve cite {pages} N", tie.words()));
                }
                return Ok(Done { change, added: None, said });
            }
            match &call.influence {
                Some(words) => {
                    let (change, needs_cite) = write::link_influence(&graph, &w[0], seen_from_a, other, words)?;
                    let mut said = change.what.clone();
                    if let Some(pages) = needs_cite {
                        said.push_str(&format!("\npushed needs a source: delve cite {pages} N"));
                    }
                    return Ok(Done { change, added: None, said });
                }
                None => write::link(&graph, &w[0], seen_from_a, other)?,
            }
        }
        "unlink" => write::unlink(&graph, &w[0], &w[1])?,
        "label" if w.len() == 2 => write::set_label(&graph, &w[0], label(&w[1])?)?,
        "label" => write::set_link_label(&graph, &w[0], &w[1], label(&w[2])?)?,
        "question" => {
            let question = graph::Question::parse(&w[1]).ok_or(format!("'{}' is not open, answered or none", w[1]))?;
            write::set_question(&graph, &w[0], question)?
        }
        "rename" => write::rename(&graph, &w[0], &w[1])?,
        "body" => write::set_body(&graph, &w[0], call.text.as_deref().unwrap_or(""))?,
        // `delve source ID N --read HOW` re-tags source N; with text, adds one.
        "source" if report::source_number(&w[1])?.is_some() => {
            if w.len() > 2 {
                return Err("give a source number or text, not both: delve source ID N --read HOW re-tags source N; delve source ID \"TEXT\" adds one".into());
            }
            let word = call.read.as_deref().ok_or("re-tagging a source needs --read HOW, like: delve source ID 2 --read full")?;
            let how = crate::reads::How::parse(word).ok_or(format!("--read takes {}, not '{word}'", crate::reads::How::words()))?;
            let n = report::source_number(&w[1])?.unwrap_or_default();
            let (_, change) = write::retag_source(&graph, &w[0], n, how)?;
            return Ok(Done { said: change.what.clone(), change, added: None });
        }
        "source" if w.len() > 2 => return Err("source takes an id and the source's text, or an id and a source number with --read".into()),
        "source" => {
            let text = report::source_text(&w[1], call.read.as_deref(), under_agent)?;
            let (number, change) = write::add_source(&graph, &w[0], &text)?;
            let said = format!("{} [{number}]", change.what);
            return Ok(Done { change, added: None, said });
        }
        "cite" => write::set_link_sources(&graph, &w[0], &w[1], &w[2])?,
        "looked" => {
            let hunt = hunt.ok_or("`delve looked` only works inside a hunt run")?;
            let text = w.first().map(String::as_str).unwrap_or("");
            let change = hunt.record_looked(&graph, text)?;
            let focus = hunt.focus();
            let title = graph.get(focus).map(|t| t.title.as_str()).unwrap_or(focus);
            return Ok(Done { said: format!("Recorded search on \"{title}\""), change, added: None });
        }
        "merge" => write::propose_merge(&graph, &w[0], &w[1])?,
        "accept" => return Err("accepting is user-only: open Delve, select it, Ctrl+Enter".into()),
        "archive" => return Err("archiving is user-only: open Delve, go to it, press Delete twice".into()),
        other => return Err(format!("unknown command '{other}'")),
    };
    Ok(Done { said: change.what.clone(), change, added: None })
}

/// One writing command in a run (`log` is `$DELVE_AGENT_LOG`): validates the
/// run's `request.json`, holds a hunt run to its walls (`agents::hunt`), and
/// enforces the new-page cap on `add` before calling `apply`.
pub fn apply_in(dir: &Path, call: &Call, under_agent: bool, log: Option<&Path>) -> Result<Done, String> {
    let hunt = crate::agents::hunt::load(log)?;
    if call.command == "add" {
        may_make_page(log)?;
    }
    apply_checked(dir, call, under_agent, hunt.as_ref())
}

/// In a run (`log` is `$DELVE_AGENT_LOG`), refuses one more new page once
/// the run has made its mode's cap (`NEW_PAGES_PER_RUN`, `GARDEN_NEW_PAGES`,
/// or `HUNT_NEW_PAGES`), counted from its `added` lines.
/// Outside a run (None), every page may be made: the user's writes aren't
/// capped. `delve add` and a `delve page` with `title:` ask it first.
pub fn may_make_page(log: Option<&Path>) -> Result<(), String> {
    let Some(log) = log else { return Ok(()) };
    let hunt = crate::agents::hunt::load(Some(log))?;
    // The run's own cap: a gardener's and a hunt's are smaller than a research run's.
    let cap = log.parent().map(crate::agents::new_pages_cap).unwrap_or(crate::agents::NEW_PAGES_PER_RUN);
    if crate::agents::written_log(log).0.len() < cap {
        return Ok(());
    }
    if hunt.is_some() {
        return Err(format!("This hunt has made {cap} new pages, the most a hunt may make. Update the hunch or one of this hunt's own pages instead, or put what's left in a followup."));
    }
    Err(format!("This run has made {cap} new pages, the most a run may make. Extend an existing page instead (delve body / source / link), or list it as a followup in the report."))
}

/// Under an agent, says what a change wrote, in the file Delve gave it
/// (`$DELVE_AGENT_LOG`), so Delve knows what to commit: "added ID" and
/// "wrote PATH" lines. Keeps the copies from before and after beside it,
/// for the review in the window. None (not in a run): nothing.
pub fn tell(log: Option<&Path>, change: &Change, added: Option<&str>) {
    let Some(log) = log else { return };
    let mut lines = String::new();
    if let Some(id) = added {
        lines.push_str(&format!("added\t{id}\n"));
    }
    for path in change.paths() {
        lines.push_str(&format!("wrote\t{}\n", path.display()));
    }
    if let Some(dir) = log.parent() {
        crate::agents::keep_copies(dir, change.files());
    }
    let _ = fs::OpenOptions::new().create(true).append(true).open(log).and_then(|mut f| std::io::Write::write_all(&mut f, lines.as_bytes()));
}

// ---- the here-document ----

/// Stands for the page's id in a step's words until it's known (`add`
/// gives it).
const PAGE: &str = "\u{0}page";

/// The line that ends the header; the page's text comes after it.
const SEPARATOR: &str = "---";

const KEYS: &str = "title, id, child-of, parent-of, jump-to (each with its own link-label, stance, cite, influence, funds, steers, served, authored, taught, worked-with, related, crux under it), aka, kind, question, when, where, stops, settles, label, subject, source";

/// One link from the header, with what's said about it under it.
#[derive(Debug, Clone)]
struct LinkLine {
    line: usize,
    shown: String,
    /// As the command line has it: `Role::Child` for `child-of:`.
    role: Role,
    other: String,
    label: Option<Field>,
    stance: Option<Field>,
    cite: Option<Field>,
    /// `influence: exposure via book pulled`, read (on a parent or child
    /// link only).
    influence: Option<(Field, write::Influence)>,
    /// `funds:` and `steers:`, each with an optional span (step 7.1b; on a
    /// parent or child link only). Played as one `link` step.
    funds: Option<Field>,
    steers: Option<Field>,
    /// `served: [SPAN] [as ROLE]` and `authored:` (step 7.5b; on a parent
    /// or child link only, each alone under its link).
    served: Option<Field>,
    authored: Option<Field>,
    /// `taught:`, `worked-with:` or `related:`, with an optional span
    /// (step 7.5e; under a `jump-to:` only, one per link).
    contact: Option<(Field, graph::Contact)>,
    /// `crux:`, no value (step 7.6a; under a `child-of:` only): this page
    /// is a crux of that question.
    crux: Option<Field>,
}

impl LinkLine {
    /// The tie its `funds:` and `steers:` lines give (or its `served:` or
    /// `authored:` line, a contact line or `crux:`), and the first of them
    /// (for a refusal), or None.
    fn tie(&self) -> Option<(&Field, write::Tie)> {
        if let Some(f) = &self.crux {
            return Some((f, write::Tie { crux: Some(true), ..Default::default() }));
        }
        if let Some((f, contact)) = &self.contact {
            let when = Some(f.value.trim()).filter(|s| !s.is_empty()).map(str::to_string);
            return Some((f, write::Tie { contact: Some(*contact), when, ..Default::default() }));
        }
        if let Some(f) = &self.served {
            let value = f.value.trim();
            // `as` in any case, as the link-line parser reads it (review of
            // 7.5b); ASCII lowercasing keeps the byte offsets.
            let lower = value.to_ascii_lowercase();
            let (span, role) = if lower.starts_with("as ") {
                ("", Some(&value[3..]))
            } else {
                lower.find(" as ").map_or((value, None), |at| (&value[..at], Some(&value[at + 4..])))
            };
            let when = Some(span.trim()).filter(|s| !s.is_empty()).map(str::to_string);
            let role = role.map(str::trim).filter(|r| !r.is_empty()).map(str::to_string);
            return Some((f, write::Tie { served: true, when, role, ..Default::default() }));
        }
        if let Some(f) = &self.authored {
            return Some((f, write::Tie { authored: true, ..Default::default() }));
        }
        let first = [&self.funds, &self.steers].into_iter().flatten().min_by_key(|f| f.line)?;
        let when = [&self.funds, &self.steers].into_iter().flatten().map(|f| f.value.trim()).find(|v| !v.is_empty()).map(str::to_string);
        Some((first, write::Tie { funds: self.funds.is_some(), steers: self.steers.is_some(), when, ..Default::default() }))
    }

    /// A `served:` or `authored:` line under this link (step 7.5b):
    /// refused under `jump-to:`, given twice, beside `funds:` or `steers:`
    /// or each other, and `authored:` with a value.
    fn take_person_tie(&mut self, key: &str, field: Field) -> Result<(), String> {
        let refuse = |why: String| Err(at(field.line, &field.shown, why));
        if self.role == Role::Jump {
            return refuse(format!("{key} goes on a parent or child link (child-of: or parent-of:), not a jump-to:"));
        }
        if key == "authored" && !field.value.trim().is_empty() {
            return refuse("authored: takes no value (a work has its own when:)".into());
        }
        // A stray `as` with no role would be read as part of the span
        // (`served: 1917 as` wrote `when 1917 as`; review of 7.5b).
        let value = field.value.trim().to_ascii_lowercase();
        if key == "served" && (value == "as" || value.ends_with(" as")) {
            return refuse("served: 'as' needs a role after it (served: 1917–1919 as director)".into());
        }
        let slot = if key == "served" { &self.served } else { &self.authored };
        if let Some(first) = slot {
            return refuse(format!("{key}: is given twice (first on line {})", first.line));
        }
        let beside = [(&self.funds, "funds"), (&self.steers, "steers"), (&self.served, "served"), (&self.authored, "authored")];
        if let Some((Some(other), word)) = beside.into_iter().find(|(f, w)| f.is_some() && *w != key) {
            return refuse(format!("{key} stands alone under a link (line {} gives {word}:)", other.line));
        }
        if key == "served" { &mut self.served } else { &mut self.authored }.replace(field);
        Ok(())
    }

    /// A `taught:`, `worked-with:` or `related:` line under this link (step
    /// 7.5e): refused under `child-of:` or `parent-of:` (a contact link is
    /// a sideways jump), given twice, or beside another contact key.
    fn take_contact(&mut self, contact: graph::Contact, field: Field) -> Result<(), String> {
        let key = contact.word();
        if self.role != Role::Jump {
            return Err(at(field.line, &field.shown, format!("{key}: goes under a jump-to: line (a contact link is sideways: neither person sits above the other), not child-of: or parent-of:")));
        }
        if let Some((first, said)) = &self.contact {
            let why = if *said == contact { format!("{key}: is given twice (first on line {})", first.line) } else { format!("one contact word per link (line {} gives {}:)", first.line, said.word()) };
            return Err(at(field.line, &field.shown, why));
        }
        self.contact = Some((field, contact));
        Ok(())
    }

    /// A `crux:` line under this link (step 7.6a): refused under
    /// `parent-of:` or `jump-to:` (the crux sits under its question),
    /// with a value, given twice, or beside another link word's line.
    fn take_crux(&mut self, field: Field) -> Result<(), String> {
        let refuse = |why: String| Err(at(field.line, &field.shown, why));
        if self.role != Role::Child {
            return refuse("crux: goes under a child-of: line (this page is a crux of that question), not parent-of: or jump-to:".into());
        }
        if !field.value.trim().is_empty() {
            return refuse("crux: takes no value (what would settle it goes on a settles: line)".into());
        }
        if let Some(first) = &self.crux {
            return refuse(format!("crux: is given twice (first on line {})", first.line));
        }
        self.crux = Some(field);
        Ok(())
    }

    /// The line beside `crux:` that says another link word, if any (a
    /// crux says nothing else).
    fn beside_crux(&self) -> Option<&Field> {
        self.crux.as_ref()?;
        let words = [&self.funds, &self.steers, &self.served, &self.authored];
        words.into_iter().flatten().chain(self.influence.as_ref().map(|(f, _)| f)).chain(self.contact.as_ref().map(|(f, _)| f)).next()
    }
}

/// A header line: its number in the here-document, the line as written
/// (for a refusal) and its value.
#[derive(Debug, Clone)]
struct Field {
    line: usize,
    shown: String,
    value: String,
}

/// The here-document, read.
#[derive(Debug, Clone, Default)]
struct Spec {
    title: Option<Field>,
    id: Option<Field>,
    /// `aka:`, the page's other names, comma-separated (step 7.5f).
    aka: Option<Field>,
    links: Vec<LinkLine>,
    kind: Option<Field>,
    question: Option<Field>,
    when: Option<Field>,
    place: Option<Field>,
    /// `stops:`, why a root's line stops (step 6.9).
    stops: Option<Field>,
    /// `settles:`, what would settle a crux (step 7.6a).
    settles: Option<Field>,
    label: Option<Field>,
    subjects: Vec<Field>,
    /// The text and how it was read (`--read HOW`).
    sources: Vec<(Field, Option<String>)>,
    /// The text after `---` (None: no `---`, the text isn't touched).
    body: Option<Field>,
}

/// "line 4 (label: documented): why".
fn at(line: usize, shown: &str, why: impl std::fmt::Display) -> String {
    let mut shown = shown.trim().to_string();
    if shown.chars().count() > 60 {
        shown = format!("{}…", shown.chars().take(59).collect::<String>());
    }
    format!("line {line} ({shown}): {why}")
}

/// A value without the one pair of double quotes round it, if it has one.
fn unquote(value: &str) -> String {
    let value = value.trim();
    match value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
        Some(inner) if !inner.contains('"') => inner.to_string(),
        _ => value.to_string(),
    }
}

fn parse(text: &str) -> Result<Spec, String> {
    let mut spec = Spec::default();
    let lines: Vec<&str> = text.lines().collect();
    let mut index = 0;
    while index < lines.len() {
        let line = index + 1;
        let raw = lines[index];
        index += 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == SEPARATOR {
            let body = lines[index..].join("\n");
            spec.body = Some(Field { line, shown: raw.to_string(), value: body });
            break;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            return Err(at(line, raw, "a header line is NAME: VALUE (the page's text goes after a line ---)"));
        };
        let key = key.trim().to_ascii_lowercase();
        let field = Field { line, shown: raw.to_string(), value: unquote(value) };
        let once = |slot: &mut Option<Field>, field: Field| match slot {
            Some(first) => Err(at(field.line, &field.shown, format!("{key}: is given twice (first on line {})", first.line))),
            None => {
                *slot = Some(field);
                Ok(())
            }
        };
        match key.as_str() {
            "title" => once(&mut spec.title, field)?,
            "id" => once(&mut spec.id, field)?,
            "aka" => once(&mut spec.aka, field)?,
            "kind" => once(&mut spec.kind, field)?,
            "question" => once(&mut spec.question, field)?,
            "when" => once(&mut spec.when, field)?,
            "where" => once(&mut spec.place, field)?,
            "stops" => once(&mut spec.stops, field)?,
            "settles" => once(&mut spec.settles, field)?,
            "label" => once(&mut spec.label, field)?,
            "child-of" | "parent-of" | "jump-to" => {
                let role = match key.as_str() {
                    "child-of" => Role::Child,
                    "parent-of" => Role::Parent,
                    _ => Role::Jump,
                };
                if field.value.is_empty() {
                    return Err(at(line, raw, format!("{key}: needs a page's id")));
                }
                if let Some(first) = spec.links.iter().find(|l| l.other == field.value) {
                    return Err(at(line, raw, format!("'{}' is linked already, on line {}", field.value, first.line)));
                }
                spec.links.push(LinkLine { line, shown: raw.to_string(), role, other: field.value, label: None, stance: None, cite: None, influence: None, funds: None, steers: None, served: None, authored: None, contact: None, crux: None });
            }
            "crux" => {
                let Some(link) = spec.links.last_mut() else {
                    return Err(at(line, raw, "crux: goes under the child-of: line it's about (this page is a crux of that question)"));
                };
                link.take_crux(field)?;
            }
            "taught" | "worked-with" | "related" => {
                let contact = graph::Contact::parse(&key).expect("a contact word");
                let Some(link) = spec.links.last_mut() else {
                    return Err(at(line, raw, format!("{key}: goes under the jump-to: line it's about (this page taught it, worked with it or is related to it)")));
                };
                link.take_contact(contact, field)?;
            }
            "served" | "authored" => {
                let Some(link) = spec.links.last_mut() else {
                    return Err(at(line, raw, format!("{key}: goes under the link it's about (child-of: the group when this page is the person, parent-of: the work when it authored it)")));
                };
                link.take_person_tie(&key, field)?;
            }
            "funds" | "steers" => {
                let Some(link) = spec.links.last_mut() else {
                    return Err(at(line, raw, format!("{key}: goes under the link it's about (a parent-of: line when this page acts, child-of: when the other does)")));
                };
                if link.role == Role::Jump {
                    return Err(at(line, raw, format!("{key} goes on a parent or child link (the group that acts is the parent), not a jump-to:")));
                }
                if let Some(person) = link.served.as_ref().or(link.authored.as_ref()) {
                    return Err(at(line, raw, format!("{key} can't go beside line {}'s {} (one link, one kind of tie)", person.line, person.shown.trim())));
                }
                let span = field.value.trim();
                let other_span = if key == "funds" { &link.steers } else { &link.funds };
                if let Some(other) = other_span.as_ref().filter(|o| !span.is_empty() && !o.value.trim().is_empty() && o.value.trim() != span) {
                    return Err(at(line, raw, format!("a tie has one span for both words (line {} gives {})", other.line, other.value.trim())));
                }
                once(if key == "funds" { &mut link.funds } else { &mut link.steers }, field)?;
            }
            "influence" => {
                let Some(link) = spec.links.last_mut() else {
                    return Err(at(line, raw, "influence: goes under the link it's about (a child-of: or parent-of: line)"));
                };
                if link.role == Role::Jump {
                    return Err(at(line, raw, "influence goes on a parent or child link, not a jump-to:"));
                }
                if let Some((first, _)) = &link.influence {
                    return Err(at(line, raw, format!("influence: is given twice (first on line {})", first.line)));
                }
                let words = write::Influence::parse(&field.value).map_err(|why| at(line, raw, why))?;
                link.influence = Some((field, words));
            }
            "link-label" | "stance" | "cite" => {
                let Some(link) = spec.links.last_mut() else {
                    return Err(at(line, raw, format!("{key}: goes under the link it's about (a child-of:, parent-of: or jump-to: line)")));
                };
                let slot = match key.as_str() {
                    "link-label" => &mut link.label,
                    "stance" => &mut link.stance,
                    _ => &mut link.cite,
                };
                once(slot, field)?;
            }
            "subject" | "subjects" => {
                for word in field.value.split(',').map(str::trim).filter(|w| !w.is_empty()) {
                    spec.subjects.push(Field { value: word.to_string(), ..field.clone() });
                }
            }
            "source" => {
                let (text, read) = match field.value.rfind("--read") {
                    Some(cut) if field.value[..cut].ends_with(' ') && field.value[cut + "--read".len()..].starts_with(char::is_whitespace) => {
                        let how = field.value[cut + "--read".len()..].trim().to_string();
                        if how.is_empty() || how.contains(char::is_whitespace) {
                            return Err(at(line, raw, "--read takes one word at the end: full, excerpts, abstract, summary, refused or wanted"));
                        }
                        (unquote(&field.value[..cut]), Some(how))
                    }
                    _ => (field.value.clone(), None),
                };
                spec.sources.push((Field { value: text, ..field }, read));
            }
            _ => return Err(at(line, raw, format!("'{key}' isn't a page line; they are {KEYS}"))),
        }
    }
    if spec.title.is_none() && spec.id.is_none() {
        return Err("a page needs title: (a new page) or id: (one that's there), then its other lines, a line ---, and its text".into());
    }
    // A crux says nothing else (step 7.6a), whichever line came first.
    for link in &spec.links {
        if let (Some(crux), Some(other)) = (&link.crux, link.beside_crux()) {
            return Err(at(crux.line, &crux.shown, format!("a crux says nothing else (line {} gives {})", other.line, other.shown.trim())));
        }
    }
    Ok(spec)
}

/// When a step is left out, on the library as it is when its turn comes.
#[derive(Debug, Clone)]
enum Skip {
    Never,
    /// The page and `other` are linked already, `other` being `seen` from
    /// the page (a link the page is updating, or one its text made).
    IfLinked { other: String, seen: Role },
    /// The page already has this title (an update that repeats it).
    IfTitled(String),
}

/// One single command the here-document stands for, and the line it came from.
#[derive(Debug, Clone)]
struct Step {
    line: usize,
    shown: String,
    call: Call,
    skip: Skip,
}

fn step(field: &Field, command: &str, words: &[&str]) -> Step {
    Step { line: field.line, shown: field.shown.clone(), call: Call { command: command.into(), words: words.iter().map(|w| w.to_string()).collect(), ..Call::default() }, skip: Skip::Never }
}

/// The single commands, in the order `delve page` plays them: the page
/// (add, or rename), its other links, aka, kind, question, when, where, stops, settles,
/// subjects, sources, text, label, then each link's label, stance, cite,
/// influence words and tie words.
fn steps(spec: &Spec) -> Vec<Step> {
    let mut out = Vec::new();
    let mut links = spec.links.iter();
    match (&spec.id, &spec.title) {
        (None, Some(title)) => {
            let mut add = step(title, "add", &[&title.value]);
            if let Some(first) = links.next() {
                add.call.link = Some((first.role, first.other.clone()));
            }
            out.push(add);
        }
        (Some(_), Some(title)) => {
            let mut rename = step(title, "rename", &[PAGE, &title.value]);
            rename.skip = Skip::IfTitled(title.value.clone());
            out.push(rename);
        }
        _ => {}
    }
    for link in links {
        let field = Field { line: link.line, shown: link.shown.clone(), value: String::new() };
        let mut s = step(&field, "link", &[PAGE]);
        s.call.link = Some((link.role, link.other.clone()));
        // "PAGE --child-of OTHER": OTHER is the page's parent.
        let seen = match link.role {
            Role::Child => Role::Parent,
            Role::Parent => Role::Child,
            Role::Jump => Role::Jump,
        };
        s.skip = Skip::IfLinked { other: link.other.clone(), seen };
        out.push(s);
    }
    for (field, command) in [(&spec.aka, "aka"), (&spec.kind, "kind"), (&spec.question, "question"), (&spec.when, "when"), (&spec.place, "where"), (&spec.stops, "stops"), (&spec.settles, "settles")] {
        if let Some(f) = field {
            out.push(step(f, command, &[PAGE, &f.value]));
        }
    }
    for f in &spec.subjects {
        out.push(step(f, "subject", &[PAGE, "add", &f.value]));
    }
    for (f, read) in &spec.sources {
        let mut s = step(f, "source", &[PAGE, &f.value]);
        s.call.read = read.clone();
        out.push(s);
    }
    if let Some(body) = spec.body.as_ref().filter(|b| !b.value.trim().is_empty()) {
        let mut s = step(body, "body", &[PAGE]);
        s.call.text = Some(body.value.clone());
        out.push(s);
    }
    if let Some(f) = &spec.label {
        out.push(step(f, "label", &[PAGE, &f.value]));
    }
    for link in &spec.links {
        if let Some(f) = &link.label {
            out.push(step(f, "label", &[PAGE, &link.other, &f.value]));
        }
        if let Some(f) = &link.stance {
            // `delve stance PARENT CHILD`.
            let (parent, child) = if link.role == Role::Child { (link.other.as_str(), PAGE) } else { (PAGE, link.other.as_str()) };
            out.push(step(f, "stance", &[parent, child, &f.value]));
        }
        if let Some(f) = &link.cite {
            out.push(step(f, "cite", &[PAGE, &link.other, &f.value]));
        }
        // The influence words last: a `pushed` link the page cites has its
        // source by then (no "pushed needs a source"), and DOCUMENTED under
        // exposure or inference is refused here (`graph::documented_refusal`).
        if let Some((f, words)) = &link.influence {
            let mut s = step(f, "link", &[PAGE]);
            s.call.link = Some((link.role, link.other.clone()));
            s.call.influence = Some(words.clone());
            out.push(s);
        }
        // The tie words last too: a link the page cites says no "needs a
        // source".
        if let Some((f, tie)) = link.tie() {
            let mut s = step(f, "link", &[PAGE]);
            s.call.link = Some((link.role, link.other.clone()));
            s.call.tie = Some(tie);
            out.push(s);
        }
    }
    out
}

/// Plays the steps on `dir`, stopping at the first refusal (named by its
/// line). What was done is handed back either way, so it can be undone.
fn play(dir: &Path, spec: &Spec, steps: &[Step], under_agent: bool, mut hunt: Option<crate::agents::hunt::Hunt>) -> (Vec<Done>, Result<String, String>) {
    let mut done: Vec<Done> = Vec::new();
    let graph = graph::load(dir);
    if let Some(id) = &spec.id {
        if let Some(h) = &hunt {
            if let Err(why) = h.check_page_target(&id.value) {
                return (done, Err(at(id.line, &id.shown, why)));
            }
        }
        match graph.get(&id.value) {
            None => return (done, Err(at(id.line, &id.shown, format!("there's no page '{}' (delve scan lists them)", id.value)))),
            Some(t) if t.long && write::by_agent() => return (done, Err(at(id.line, &id.shown, format!("\"{}\" is a long page; agents can link to it but never change it", t.title)))),
            Some(_) => {}
        }
    }
    for link in &spec.links {
        if !graph.thoughts.contains_key(&link.other) {
            return (done, Err(at(link.line, &link.shown, format!("there's no page '{}' (delve scan lists them)", link.other))));
        }
    }
    let mut page = spec.id.as_ref().map(|f| f.value.clone()).unwrap_or_default();
    for s in steps {
        let skip = match &s.skip {
            Skip::Never => false,
            Skip::IfLinked { other, seen } => write::role_between(&graph::load(dir), &page, other) == Some(*seen),
            Skip::IfTitled(title) => graph::load(dir).get(&page).is_some_and(|t| t.title == title.split_whitespace().collect::<Vec<_>>().join(" ")),
        };
        if skip {
            continue;
        }
        let mut call = s.call.clone();
        for word in &mut call.words {
            if word == PAGE {
                word.clone_from(&page);
            }
        }
        match apply_checked(dir, &call, under_agent, hunt.as_ref()) {
            Ok(d) => {
                if let Some(h) = hunt.as_mut() {
                    if let Err(why) = h.check_change(&d.change, d.added.as_deref()) {
                        done.push(d);
                        return (done, Err(at(s.line, &s.shown, why)));
                    }
                    if let Some(id) = &d.added {
                        h.note_added(id);
                    }
                }
                if let Some(id) = &d.added {
                    page.clone_from(id);
                }
                done.push(d);
            }
            Err(why) => return (done, Err(at(s.line, &s.shown, why))),
        }
    }
    (done, Ok(page))
}

/// A scratch copy of the library's pages, removed when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Copies what `graph::load` reads (the folder's own `.md` files, `pages/`
/// and `thoughts/`) into `to`.
fn copy_library(from: &Path, to: &Path) -> Result<(), String> {
    for sub in ["", "pages", "thoughts"] {
        let source = from.join(sub);
        if !source.is_dir() {
            continue;
        }
        let target = to.join(sub);
        fs::create_dir_all(&target).map_err(|e| format!("can't make a scratch copy to check the page in: {e}"))?;
        let entries = fs::read_dir(&source).map_err(|e| format!("can't read {}: {e}", source.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().is_some_and(|e| e == "md") {
                fs::copy(&path, target.join(entry.file_name())).map_err(|e| format!("can't make a scratch copy to check the page in: {e}"))?;
            }
        }
    }
    Ok(())
}

/// `delve page`: reads the here-document, checks every step in a scratch
/// copy (made under `scratch_in`: the run's folder, or the temp folder),
/// then writes them all to `dir`, telling `log` what each wrote exactly as
/// the single commands would. Returns what they say, one line each.
pub fn run(dir: &Path, text: &str, under_agent: bool, log: Option<&Path>, scratch_in: &Path) -> Result<String, String> {
    let hunt = crate::agents::hunt::load(log).map_err(|e| format!("{e}; nothing was written"))?;
    let spec = parse(text).map_err(|e| format!("{e}; nothing was written"))?;
    let steps = steps(&spec);
    if steps.is_empty() {
        return Err("there's nothing to write: give the page's lines (kind:, source:, …) or its text after a line ---".into());
    }
    if steps.iter().any(|s| s.call.command == "add") {
        may_make_page(log).map_err(|e| format!("{e} Nothing was written."))?;
    }
    // The check: the whole play, in a copy.
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let scratch = Scratch(scratch_in.join(format!(".delve-page-check-{}-{nanos}", std::process::id())));
    copy_library(dir, &scratch.0)?;
    let (_, checked) = play(&scratch.0, &spec, &steps, under_agent, hunt.clone());
    drop(scratch);
    checked.map_err(|e| format!("{e}; nothing was written"))?;
    // The real thing.
    let (done, played) = play(dir, &spec, &steps, under_agent, hunt);
    if let Err(why) = played {
        return Err(put_back(&done, log, &why));
    }
    let mut said = String::new();
    for d in &done {
        tell(log, &d.change, d.added.as_deref());
        said.push_str(&d.said);
        said.push('\n');
    }
    Ok(said)
}

/// After the real play failed half way (only a write racing it can do
/// that): undoes what it did, last first, and says why it failed. If a
/// file changed in between (the user, a sync), undo stops there; what stays
/// written still goes in the run's log, so it's committed, reviewed and seen
/// by Keep all and Put back all.
fn put_back(done: &[Done], log: Option<&Path>, why: &str) -> String {
    for (index, d) in done.iter().enumerate().rev() {
        if let Err(undo) = d.change.undo() {
            for kept in &done[..=index] {
                tell(log, &kept.change, kept.added.as_deref());
            }
            return format!("{why}, and putting back what was written failed: {undo}; that step and the ones before it stand");
        }
    }
    format!("{why}; nothing was written")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_put_back_still_logs_what_stays() {
        let dir = library("putback");
        write::for_review_as(None);
        let folder = dir.with_extension("run");
        fs::create_dir_all(&folder).unwrap();
        let log = folder.join("written.log");
        let mut add = call("add", &["Racer"]);
        add.link = Some((Role::Child, "macy".into()));
        let done = vec![apply(&dir, &add, true).unwrap(), apply(&dir, &call("kind", &["racer", "claim"]), true).unwrap()];
        // Undone cleanly: nothing stays, nothing is logged.
        assert!(put_back(&done, Some(&log), "line 3 (x): why").ends_with("nothing was written"));
        assert!(!dir.join("pages/racer.md").exists() && !log.exists());
        // Someone writes the page between the steps and the undo.
        let done = vec![apply(&dir, &add, true).unwrap(), apply(&dir, &call("kind", &["racer", "claim"]), true).unwrap()];
        fs::write(dir.join("pages/racer.md"), "---\ntitle: Racer\nfrom: agent\n---\nUser's edit.\n").unwrap();
        let why = put_back(&done, Some(&log), "line 3 (x): why");
        assert!(why.contains("putting back what was written failed") && why.ends_with("that step and the ones before it stand"), "{why}");
        let logged = fs::read_to_string(&log).unwrap();
        assert!(logged.starts_with("added\tracer\nwrote\t") && logged.lines().count() == 3, "both steps stay in the record: {logged}");
    }

    /// The gardener's own cap: the 10th new page goes through, the 11th is
    /// refused, read from its run folder's request.json.
    #[test]
    fn a_gardener_makes_ten_new_pages_at_most() {
        let dir = library("garden-cap");
        let folder = dir.with_extension("garden-run");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("request.json"), r#"{"mode":"garden","request":"Garden the library"}"#).unwrap();
        let log = folder.join("written.log");
        write::for_review_as(None);
        for n in 1..=crate::agents::GARDEN_NEW_PAGES {
            may_make_page(Some(&log)).unwrap_or_else(|e| panic!("page {n}: {e}"));
            let mut add = call("add", &[&format!("Group {n}")]);
            add.link = Some((Role::Child, "macy".into()));
            let d = apply(&dir, &add, true).unwrap();
            tell(Some(&log), &d.change, d.added.as_deref());
        }
        assert!(may_make_page(Some(&log)).unwrap_err().starts_with("This run has made 10 new pages"));
        // A research run's folder keeps its 15.
        fs::write(folder.join("request.json"), r#"{"mode":"expand"}"#).unwrap();
        assert!(may_make_page(Some(&log)).is_ok());
        let _ = fs::remove_dir_all(&folder);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The cap per run (Nov 29 2026): the 15th new page goes through, the
    /// 16th is refused (`add` and `page` alike), extending stays open, and
    /// outside a run nothing is capped.
    #[test]
    fn a_run_makes_fifteen_new_pages_at_most() {
        let dir = library("cap");
        let folder = dir.with_extension("run");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("request.json"), r#"{"mode":"free"}"#).unwrap();
        let log = folder.join("written.log");
        write::for_review_as(None);
        for n in 1..=crate::agents::NEW_PAGES_PER_RUN {
            may_make_page(Some(&log)).unwrap_or_else(|e| panic!("page {n}: {e}"));
            let mut add = call("add", &[&format!("Page {n}")]);
            add.link = Some((Role::Child, "macy".into()));
            let d = apply(&dir, &add, true).unwrap();
            tell(Some(&log), &d.change, d.added.as_deref());
        }
        let refused = "This run has made 15 new pages, the most a run may make. Extend an existing page instead (delve body / source / link), or list it as a followup in the report.";
        assert_eq!(may_make_page(Some(&log)).unwrap_err(), refused);
        let before = pages(&dir);
        let why = page(&dir, "title: Sixteen\nchild-of: macy\n---\nText.\n").unwrap_err();
        assert_eq!(why, format!("{refused} Nothing was written."));
        assert_eq!(pages(&dir), before, "the 16th page wrote nothing");
        // Extending after the cap: a page that's there, by `page` and by the single commands.
        page(&dir, "id: macy\nsource: Heims, The Cybernetics Group (1991), p. 3 --read excerpts\n---\nThe conferences, extended.\n").unwrap();
        assert!(fs::read_to_string(dir.join("pages/macy.md")).unwrap().contains("extended"));
        let mut link = call("link", &["foundation"]);
        link.link = Some((Role::Jump, "page-1".into()));
        apply(&dir, &link, true).unwrap();
        // Outside a run (no log): never capped, the user's own writes.
        assert!(may_make_page(None).is_ok());
        let scratch = crate::testdir::TestDir::new("page-scratch");
        run(&dir, "title: Sixteen\nchild-of: macy\n---\nText.\n", false, None, &scratch).unwrap();
        assert!(dir.join("pages/sixteen.md").exists());
        let _ = fs::remove_dir_all(&folder);
        let _ = fs::remove_dir_all(&dir);
    }

    /// A scratch library: a centre with a source, a long page, a hunch.
    fn library(name: &str) -> crate::testdir::TestDir {
        let dir = crate::testdir::TestDir::new(&format!("page-test-{name}"));
        fs::create_dir_all(dir.join("pages")).unwrap();
        fs::write(dir.join("README.md"), "# Library\n").unwrap();
        fs::write(dir.join("pages/macy.md"), "---\ntitle: Macy conferences\nwhen: 1946–1953\nsources:\n  - \"Heims (1991)\"\n---\nThe conferences.\n").unwrap();
        fs::write(dir.join("pages/long.md"), "---\ntitle: Long\nlong: true\n---\n# Long\n\nUser's note.\n").unwrap();
        fs::write(dir.join("pages/foundation.md"), "---\ntitle: Josiah Macy Jr. Foundation\n---\nA foundation.\n").unwrap();
        dir
    }

    /// Every file in `pages/`, by name.
    fn pages(dir: &Path) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = fs::read_dir(dir.join("pages")).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read_to_string(e.path()).unwrap())).collect();
        out.sort();
        out
    }

    fn call(command: &str, words: &[&str]) -> Call {
        Call { command: command.into(), words: words.iter().map(|w| w.to_string()).collect(), ..Call::default() }
    }

    /// `delve page` under an agent, its run folder beside the library.
    fn page(dir: &Path, text: &str) -> Result<String, String> {
        write::for_review_as(Some("claude/claude-opus-5-5"));
        let folder = dir.with_extension("run");
        fs::create_dir_all(&folder).unwrap();
        let req = folder.join("request.json");
        if !req.exists() {
            fs::write(&req, r#"{"mode":"free"}"#).unwrap();
        }
        run(dir, text, true, Some(&folder.join("written.log")), &folder)
    }

    const FREMONT: &str = "title: Frank Fremont-Smith\nchild-of: macy\nlink-label: documented\nstance: for\ncite: 1, 2\njump-to: foundation\nlink-label: documented\nkind: claim\nwhen: 1946\nwhere: \"New York\"\nlabel: documented\nsubjects: history, science\nsource: Cybernetics: Transactions (1950), p. 1 --read full\nsource: \"Heims, The Cybernetics Group (1991), ch. 7\" --read excerpts\n---\nHe chaired them for the [[Josiah Macy Jr. Foundation]] [1].\n\n- **DOCUMENTED:** he ran the meetings [2].\n";

    /// The heart of it: one `delve page` writes exactly what the single
    /// commands write, in its order, files and `written.log` alike.
    #[test]
    fn a_page_is_byte_for_byte_the_single_commands() {
        let (one, many) = (library("one"), library("many"));
        let said = page(&one, FREMONT).unwrap();

        write::for_review_as(Some("claude/claude-opus-5-5"));
        let run = many.with_extension("run");
        fs::create_dir_all(&run).unwrap();
        let log = run.join("written.log");
        let mut add = call("add", &["Frank Fremont-Smith"]);
        add.link = Some((Role::Child, "macy".into()));
        let mut jump = call("link", &["frank-fremont-smith"]);
        jump.link = Some((Role::Jump, "foundation".into()));
        let mut first = call("source", &["frank-fremont-smith", "Cybernetics: Transactions (1950), p. 1"]);
        first.read = Some("full".into());
        let mut second = call("source", &["frank-fremont-smith", "Heims, The Cybernetics Group (1991), ch. 7"]);
        second.read = Some("excerpts".into());
        let mut body = call("body", &["frank-fremont-smith"]);
        body.text = Some("He chaired them for the [[Josiah Macy Jr. Foundation]] [1].\n\n- **DOCUMENTED:** he ran the meetings [2].".into());
        let mut lines = Vec::new();
        for c in [
            add,
            jump,
            call("kind", &["frank-fremont-smith", "claim"]),
            call("when", &["frank-fremont-smith", "1946"]),
            call("where", &["frank-fremont-smith", "New York"]),
            call("subject", &["frank-fremont-smith", "add", "history"]),
            call("subject", &["frank-fremont-smith", "add", "science"]),
            first,
            second,
            body,
            call("label", &["frank-fremont-smith", "documented"]),
            call("label", &["frank-fremont-smith", "macy", "documented"]),
            call("stance", &["macy", "frank-fremont-smith", "for"]),
            call("cite", &["frank-fremont-smith", "macy", "1, 2"]),
            call("label", &["frank-fremont-smith", "foundation", "documented"]),
        ] {
            let d = apply(&many, &c, true).unwrap();
            tell(Some(&log), &d.change, d.added.as_deref());
            lines.push(d.said);
        }
        assert_eq!(pages(&one), pages(&many));
        let text = fs::read_to_string(one.join("pages/frank-fremont-smith.md")).unwrap();
        for part in ["from: agent", "agent claude/claude-opus-5-5: DOCUMENTED", "(read: full)", "(read: excerpts)", "kind: claim", "when: 1946", "where: New York", "subjects: [history, science]", "foundation"] {
            assert!(text.contains(part), "{part} in:\n{text}");
        }
        let logs = |dir: &Path| fs::read_to_string(dir.with_extension("run").join("written.log")).unwrap().replace(&dir.display().to_string(), "LIB");
        assert_eq!(logs(&one), logs(&many));
        assert!(logs(&one).starts_with("added\tfrank-fremont-smith\nwrote\tLIB/pages/frank-fremont-smith.md\n"), "{}", logs(&one));
        // The copies for the review, too.
        for side in ["before", "after"] {
            let names = |dir: &Path| {
                let mut n: Vec<String> = fs::read_dir(dir.with_extension("run").join(side)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                n.sort();
                n
            };
            assert_eq!(names(&one), names(&many), "{side}/");
        }
        assert_eq!(said, format!("{}\n", lines.join("\n")));
        assert!(said.contains("[frank-fremont-smith]") && said.contains("Added source 1") && said.contains("Added source 2"), "{said}");
        // No scratch copy is left behind.
        assert!(!fs::read_dir(one.with_extension("run")).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(".delve-page-check")));
    }

    #[test]
    fn a_page_updates_one_thats_there() {
        let dir = library("update");
        // The text's [[Macy conferences]] makes a jump; the header's labels it.
        let said = page(&dir, "id: foundation\ntitle: Josiah Macy Jr. Foundation\njump-to: macy\nlink-label: disputed\nsource: Its 1950 annual report --read abstract\n---\nPaid for the [[Macy conferences]] [1].\n").unwrap();
        let text = fs::read_to_string(dir.join("pages/foundation.md")).unwrap();
        assert!(text.contains("macy | agent claude/claude-opus-5-5: DISPUTED") && text.contains("(read: abstract)") && text.contains("Paid for the"), "{text}");
        assert!(!said.contains("Renamed") && !said.contains("from an agent"), "the same title is no rename, and nothing new is made: {said}");
        // Once the jump is there, saying it again only labels it.
        page(&dir, "id: foundation\njump-to: macy\nlink-label: documented\n").unwrap();
        assert!(fs::read_to_string(dir.join("pages/foundation.md")).unwrap().contains("macy | agent claude/claude-opus-5-5: DOCUMENTED"));
        // A new title renames it.
        assert!(page(&dir, "id: foundation\ntitle: The Macy Foundation\n").unwrap().starts_with("Renamed to \"The Macy Foundation\""));
    }

    /// Every refusal names its line and writes nothing at all.
    #[test]
    fn every_refusal_names_its_line_and_writes_nothing() {
        let dir = library("refusals");
        let before = pages(&dir);
        let cases = [
            ("title: X\nchild-of: macy\nsource: A book (1950)\n", "line 3", "say how you read it"),
            ("title: X\nchild-of: macy\nkind: hunch\nlabel: documented\n", "line 4", "a hunch, so it takes no label"),
            ("title: X\nchild-of: macy\nkind: question\nlabel: documented\n", "line 4", "a question, so it takes no label"),
            ("title: X\nchild-of: macy\nkind: position\nlabel: disputed\n", "line 4", "a position, so it takes no label"),
            ("id: long\nsource: A book --read full\n", "line 1", "long page"),
            ("id: nobody\nkind: claim\n", "line 1", "there's no page 'nobody'"),
            ("title: X\nchild-of: nobody\n", "line 2", "there's no page 'nobody'"),
            ("title: X\njump-to: macy\nstance: for\n", "line 3", "a jump here"),
            ("title: X\nchild-of: macy\ncite: 2\nsource: A book --read full\n", "line 3", "1 sources, so there's no source 2"),
            ("title: X\nkind: thingy\n", "line 2", "'thingy' is not claim"),
            ("title: X\ncolour: red\n", "line 2", "'colour' isn't a page line"),
            ("title: X\nstance: for\n", "line 2", "goes under the link"),
            ("title: X\ntitle: Y\n", "line 2", "given twice"),
            ("title: X\nThe text with no separator.\n", "line 2", "NAME: VALUE"),
            ("title: X\nsource: A book --read skimmed\n", "line 2", "--read takes full"),
            ("kind: claim\n", "", "title: (a new page) or id:"),
            // A late refusal: every step before it would have gone through.
            ("title: X\nchild-of: macy\nkind: claim\nwhen: 1950\nsubject: history\nsource: A --read full\ncite: 1\nlink-label: maybe\n---\nText.\n", "line 8", "'maybe' is not documented"),
            ("title: X\nchild-of: macy\nkind: claim\nwhen: 1950\nsubject: history\nsource: A --read full\nlabel: maybe\n---\nText.\n", "line 7", "'maybe' is not documented"),
        ];
        for (text, line, why) in cases {
            let error = page(&dir, text).expect_err(text);
            assert!(error.starts_with(line) && error.contains(why) && error.ends_with("nothing was written"), "{text}\n  -> {error}");
            assert_eq!(pages(&dir), before, "{text} wrote something");
            assert!(!dir.with_extension("run").join("written.log").exists(), "{text} logged something");
        }
    }

    #[test]
    fn the_header_reads_quotes_reads_and_subjects() {
        let spec = parse("title: \"A \"quoted\" one\"\nsource: \"Marks, The Search (1979)\" --read full\nsource: Two --read  excerpts\nsubject: history, science\n---\nbody: not a field\n").unwrap();
        assert_eq!(spec.title.unwrap().value, "\"A \"quoted\" one\"", "quotes inside stay");
        assert_eq!(spec.sources.iter().map(|(f, r)| (f.value.as_str(), r.as_deref())).collect::<Vec<_>>(), [("Marks, The Search (1979)", Some("full")), ("Two", Some("excerpts"))]);
        assert_eq!(spec.subjects.len(), 2);
        assert_eq!(spec.body.unwrap().value, "body: not a field");
        // A source that only mentions --read inside stays whole.
        let spec = parse("id: x\nsource: On the --read-only flag (2001)\n").unwrap();
        assert_eq!(spec.sources[0].1, None);
    }
}
