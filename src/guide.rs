//! The in-app guide's text: GUIDE.md at the repo
//! root, built in and parsed once (`get`). Each chapter has its Rules
//! (what you need while deciding, shown first), the words Delve uses
//! (over step 1), and numbered steps, each saying where its thing is in
//! words and naming the region the scene outlines (`Target`). The file's
//! own top says how it's laid out. Tests keep it honest: every key it
//! names is one Delve has, every word in capitals is a real label (or a
//! debrief group's word), every italic a likelihood word.

use std::sync::OnceLock;

/// GUIDE.md, as built in.
pub const TEXT: &str = include_str!("../GUIDE.md");

/// The likelihood words DISPUTED carries (the library's truth rules).
#[cfg(test)]
pub const LIKELIHOOD: [&str; 3] = ["likely", "roughly even", "unlikely"];

/// Words in capitals the guide may use that aren't labels: the debrief
/// card's group row (`debrief_pane::groups`, `rail_words`).
#[cfg(test)]
const GROUP_WORDS: [&str; 9] = ["ANSWER", "STRONG", "WEAK", "FOLLOW", "UP", "FIXES", "LEFT", "OPEN", "DONE"];

/// What a step outlines on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// What's running: the run's done card (else the DONE row).
    DoneRow,
    /// The debrief card's row of groups.
    CardGroups,
    /// The reading panel (the page's notes).
    Reading,
    /// The debrief's stop, in the reading frame.
    CardBody,
    /// The debrief's other keys, on the bar along the bottom.
    CardKeys,
    /// The debrief's decision bar, under the reading frame.
    DecisionBar,
    /// The page in the middle of the map.
    Hub,
    /// The map's key.
    MapKey,
    /// Why Delve graded the page, at a page stop.
    PaneGrading,
    /// The selected cell on the map.
    Cell,
    /// Find's box (Ctrl+K), while it's open.
    FindBox,
    /// The top bar's REVIEW count, or the review list while it's open.
    ReviewList,
}

impl Target {
    pub const ALL: [Target; 12] = [
        Target::DoneRow,
        Target::CardGroups,
        Target::Reading,
        Target::CardBody,
        Target::CardKeys,
        Target::DecisionBar,
        Target::Hub,
        Target::MapKey,
        Target::PaneGrading,
        Target::Cell,
        Target::FindBox,
        Target::ReviewList,
    ];

    /// Its name in GUIDE.md.
    pub fn name(self) -> &'static str {
        match self {
            Target::DoneRow => "done-row",
            Target::CardGroups => "card-groups",
            Target::Reading => "reading",
            Target::CardBody => "card-body",
            Target::CardKeys => "card-keys",
            Target::DecisionBar => "decision-bar",
            Target::Hub => "hub",
            Target::MapKey => "map-key",
            Target::PaneGrading => "pane-grading",
            Target::Cell => "cell",
            Target::FindBox => "find-box",
            Target::ReviewList => "review-list",
        }
    }

    pub fn parse(name: &str) -> Option<Target> {
        Target::ALL.into_iter().find(|t| t.name() == name.trim())
    }

    /// On the debrief's screen (none without a debrief open).
    pub fn on_card(self) -> bool {
        matches!(self, Target::CardGroups | Target::CardBody | Target::CardKeys | Target::DecisionBar)
    }
}

/// What a step of the first walk waits for the user to do (its `Do:`
/// line). The guide moves on by itself once it's done
/// (`scene/guide/walk.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    /// Go to a cell: Enter on it, or a click.
    Go,
    /// Come back: Backspace, or the mouse's back button.
    Back,
    /// Find a page with Ctrl+K and go to it.
    Find,
    /// Open page mode (Enter on the centre).
    Page,
    /// Select a link that carries a label.
    Link,
    /// Add a page (Ctrl+N).
    Add,
    /// Start writing (Ctrl+E).
    Write,
    /// Open the review list (Ctrl+R).
    Review,
}

impl Do {
    pub const ALL: [Do; 8] = [Do::Go, Do::Back, Do::Find, Do::Page, Do::Link, Do::Add, Do::Write, Do::Review];

    /// Its name in GUIDE.md.
    pub fn name(self) -> &'static str {
        match self {
            Do::Go => "go",
            Do::Back => "back",
            Do::Find => "find",
            Do::Page => "page",
            Do::Link => "link",
            Do::Add => "add",
            Do::Write => "write",
            Do::Review => "review",
        }
    }

    pub fn parse(name: &str) -> Option<Do> {
        Do::ALL.into_iter().find(|d| d.name() == name.trim())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub title: String,
    /// Where its thing is, in words.
    pub place: String,
    pub target: Target,
    /// What the step waits for you to do (the first walk), if anything.
    pub act: Option<Do>,
    /// Markdown.
    pub body: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    pub id: String,
    pub title: String,
    /// Markdown.
    pub rules: String,
    /// Markdown, shown over step 1 ("" when it has none).
    pub words: String,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    pub chapters: Vec<Chapter>,
}

impl Guide {
    /// The chapter `id`.
    pub fn chapter_by(&self, id: &str) -> Option<&Chapter> {
        self.chapters.iter().find(|c| c.id == id)
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.chapters.iter().position(|c| c.id == id)
    }
}

/// The built-in guide, parsed once. A broken GUIDE.md fails the tests, so
/// this never fails in a build that passed them; if it does, the guide
/// says why in its one chapter.
pub fn get() -> &'static Guide {
    static GUIDE: OnceLock<Guide> = OnceLock::new();
    GUIDE.get_or_init(|| {
        parse(TEXT).unwrap_or_else(|why| Guide {
            chapters: vec![Chapter { id: "broken".into(), title: "Guide".into(), rules: format!("GUIDE.md couldn't be read: {why}"), words: String::new(), steps: Vec::new() }],
        })
    })
}

/// Which part of a chapter lines go to.
enum Part {
    None,
    Rules,
    Words,
    Step,
}

/// Reads GUIDE.md (its top says how it's laid out). An error names the
/// line.
pub fn parse(text: &str) -> Result<Guide, String> {
    let mut chapters: Vec<Chapter> = Vec::new();
    let mut part = Part::None;
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let n = i + 1;
        i += 1;
        if let Some(title) = line.strip_prefix("## ") {
            let id = lines.get(i).and_then(|l| l.strip_prefix("Id:")).map(str::trim).filter(|id| !id.is_empty());
            let Some(id) = id else { return Err(format!("line {}: a chapter's next line is \"Id: name\" (\"{title}\")", n + 1)) };
            if chapters.iter().any(|c| c.id == id) {
                return Err(format!("line {}: chapter id \"{id}\" is used twice", n + 1));
            }
            i += 1;
            chapters.push(Chapter { id: id.to_string(), title: title.trim().to_string(), rules: String::new(), words: String::new(), steps: Vec::new() });
            part = Part::None;
            continue;
        }
        let Some(chapter) = chapters.last_mut() else { continue }; // the file's own note
        if let Some(head) = line.strip_prefix("### ") {
            let head = head.trim();
            if head == "Rules" {
                part = Part::Rules;
            } else if head == "Words" {
                part = Part::Words;
            } else if let Some(title) = head.strip_prefix("Step:") {
                let place = lines.get(i).and_then(|l| l.strip_prefix("Where:")).map(str::trim).filter(|p| !p.is_empty());
                let Some(place) = place else { return Err(format!("line {}: a step's next line is \"Where: ...\" (\"{}\")", n + 1, title.trim())) };
                let target = lines.get(i + 1).and_then(|l| l.strip_prefix("Target:")).map(str::trim);
                let Some(name) = target else { return Err(format!("line {}: a step's second line is \"Target: name\" (\"{}\")", n + 2, title.trim())) };
                let Some(target) = Target::parse(name) else {
                    let names: Vec<&str> = Target::ALL.iter().map(|t| t.name()).collect();
                    return Err(format!("line {}: no target \"{name}\" (one of {})", n + 2, names.join(", ")));
                };
                i += 2;
                // An optional `Do: name` line after the target.
                let act = match lines.get(i).and_then(|l| l.strip_prefix("Do:")) {
                    Some(name) => {
                        let Some(act) = Do::parse(name) else {
                            let names: Vec<&str> = Do::ALL.iter().map(|d| d.name()).collect();
                            return Err(format!("line {}: step \"{}\": no Do \"{}\" (one of {})", i + 1, title.trim(), name.trim(), names.join(", ")));
                        };
                        i += 1;
                        Some(act)
                    }
                    None => None,
                };
                chapter.steps.push(Step { title: title.trim().to_string(), place: place.to_string(), target, act, body: String::new() });
                part = Part::Step;
            } else {
                return Err(format!("line {n}: \"### {head}\" isn't Rules, Words or Step: Title"));
            }
            continue;
        }
        let into = match part {
            Part::None => continue,
            Part::Rules => &mut chapter.rules,
            Part::Words => &mut chapter.words,
            Part::Step => &mut chapter.steps.last_mut().expect("a step").body,
        };
        into.push_str(line);
        into.push('\n');
    }
    for c in &mut chapters {
        c.rules = c.rules.trim().to_string();
        c.words = c.words.trim().to_string();
        for s in &mut c.steps {
            s.body = s.body.trim().to_string();
            if s.body.is_empty() {
                return Err(format!("chapter \"{}\": step \"{}\" has no text", c.id, s.title));
            }
        }
        if c.rules.is_empty() {
            return Err(format!("chapter \"{}\" has no ### Rules", c.id));
        }
    }
    if chapters.is_empty() {
        return Err("no chapters (## Title)".into());
    }
    Ok(Guide { chapters })
}

// ----- Drift checks (tests): the guide names nothing Delve doesn't have -----

/// The chapters' text (the file's own note above them left out).
#[cfg(test)]
fn chapters_text(text: &str) -> &str {
    text.find("\n## ").map_or(text, |at| &text[at..])
}

/// Each `code span` in the chapters, in order: the keys the guide names.
#[cfg(test)]
pub fn keys_named(text: &str) -> Vec<String> {
    chapters_text(text).split('`').skip(1).step_by(2).map(str::to_string).collect()
}

/// A key as compared: ⇧ is Shift.
#[cfg(test)]
fn norm(key: &str) -> String {
    key.trim().replace('⇧', "Shift+")
}

/// Every key Delve documents: the first column of each of the README's
/// key tables (split at ", ", " / " and spaces: "Tab, Esc", "← →").
#[cfg(test)]
pub fn known_keys(readme: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut in_table = false;
    for line in readme.lines() {
        let row = line.trim();
        if !row.starts_with('|') {
            in_table = false;
            continue;
        }
        let first = row.trim_start_matches('|').split('|').next().unwrap_or("").trim();
        // The header row and its rule.
        if !in_table {
            in_table = true;
            continue;
        }
        if first.starts_with("---") {
            continue;
        }
        for piece in first.split(", ").flat_map(|p| p.split(" / ")).flat_map(str::split_whitespace) {
            out.push(norm(piece.trim_matches('`')));
        }
    }
    out
}

/// The keys `text` names that aren't in `known`, in order, once each.
#[cfg(test)]
pub fn unknown_keys(text: &str, known: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for key in keys_named(text) {
        if !known.contains(&norm(&key)) && !out.contains(&key) {
            out.push(key);
        }
    }
    out
}

/// Words in the chapters that read as labels but aren't: a word of three
/// or more capitals that isn't DOCUMENTED, DISPUTED, FALSE or a debrief
/// group's word, and an *italic* that isn't a likelihood word. Code spans
/// (keys) are left out.
#[cfg(test)]
pub fn unknown_labels(text: &str) -> Vec<String> {
    use crate::graph::Label;
    let labels = [Label::Documented, Label::Disputed, Label::False].map(Label::word);
    let prose: String = chapters_text(text).split('`').step_by(2).collect::<Vec<_>>().join(" ");
    let mut out: Vec<String> = Vec::new();
    let mut add = |w: String| {
        if !out.contains(&w) {
            out.push(w);
        }
    };
    for word in prose.split(|c: char| !c.is_ascii_alphabetic()) {
        if word.len() >= 3 && word.chars().all(|c| c.is_ascii_uppercase()) && !labels.contains(&word) && !GROUP_WORDS.contains(&word) {
            add(word.to_string());
        }
    }
    // Italics: single stars, once bold's double stars are gone.
    let plain = prose.replace("**", "");
    for span in plain.split('*').skip(1).step_by(2) {
        if !LIKELIHOOD.contains(&span.trim()) {
            add(span.trim().to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests;
