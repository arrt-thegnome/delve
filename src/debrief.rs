//! A finished run's debrief: a guided tour of what it
//! pulled in, one stop per page, grouped Strong, Weak, Follow up.
//!
//! This file is the contract between the back end and the screen (the
//! report it reads is `src/report.rs`). The types are fixed; the back end fills
//! in `debrief`, the screen only reads what it returns.
//!
//! The grade is Delve's, from the page files and the run's `read` lines,
//! never the agent's opinion of its own work.

use std::collections::BTreeSet;
use std::path::Path;

use crate::agents::{Card, State};
use crate::graph::{Graph, Label, LinkKind, Question, Stance, Thought, What};
use crate::report::{self, How, Line};

/// Where a stop sits in the tour. Shown in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum Grade {
    Strong,
    Weak,
    FollowUp,
}

/// One page the run wrote or reported on.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Stop {
    pub id: String,
    pub title: String,
    /// The agent's note from `delve report page`, if it wrote one.
    pub note: Option<String>,
    pub grade: Grade,
    /// Why Delve graded it so, in plain words for the screen:
    /// "one source", "source 2 read: abstract", "agent says DOCUMENTED".
    pub why: Vec<String>,
    /// Follow-ups about this page (`delve report followup TEXT ID`): Q
    /// makes one a question under it.
    pub followups: Vec<String>,
    /// Its refused lines (`delve report refused … --page ID`), as
    /// `Refused (SORT): TEXT`, in the run's order. Links the run chose not
    /// to make: shown, never a grade, never made a page by Q (step 7.7a).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<String>,
    /// How each of the page's sources was read, as the grade took it (None:
    /// not said). Empty for a stop built by hand: the screen reads the
    /// page's own source lines then (`source_reads`).
    pub reads: Vec<Option<How>>,
}

/// A change the agent thinks a page needs but didn't make. The user makes it.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Fix {
    pub id: String,
    pub title: String,
    pub note: String,
}

/// Something the run left open, about no stop: no page, or (a refusal) a
/// page that's there but isn't one of this run's stops.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct FollowUp {
    pub text: String,
    /// The page it's about, when that page is there but isn't a stop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<About>,
}

/// A page by its id and title.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct About {
    pub id: String,
    pub title: String,
}

impl FollowUp {
    /// About no page.
    pub fn open(text: impl Into<String>) -> FollowUp {
        FollowUp { text: text.into(), about: None }
    }

    /// What it's about, in words: `about no page`, or `about "TITLE" [ID],
    /// which isn't a stop in this run`.
    pub fn about_words(&self) -> String {
        match &self.about {
            None => "about no page".into(),
            Some(a) => format!("about \"{}\" [{}], which isn't a stop in this run", a.title, a.id),
        }
    }

    /// The same, short, for a title: `about no page` or `about TITLE`.
    pub fn about_title(&self) -> String {
        match &self.about {
            None => "about no page".into(),
            Some(a) => format!("about {}", a.title),
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Debrief {
    /// The closing text: stop 0.
    pub answer: String,
    /// Strong first, then Weak, then Follow up; in the run's order within each.
    pub stops: Vec<Stop>,
    pub fixes: Vec<Fix>,
    /// Follow-ups with no page (those with one ride on their stop), and
    /// refused lines with no stop to ride on.
    pub followups: Vec<FollowUp>,
    /// The links the run made, for each stop's Connects line and the map's
    /// lit links (`connects`). Empty for a debrief built by hand.
    pub links: RunLinks,
}

/// How a link at a stop came to be, from the run's copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Made {
    /// This run made it: "(new)", lit on the map.
    New,
    /// It was there before the run: "(was there)".
    There,
    /// Made after the run ended (in neither its first nor its last copy of
    /// a page it wrote): "(since the run)", never lit.
    Since,
    /// Written in a page the run never wrote: not this run's, but its
    /// copies can't say whether it came before or after.
    Other,
}

/// The links a run made, read once from its folder's copies.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct RunLinks {
    /// The page the run started from: the way starts there.
    pub centre: String,
    /// Each link it made, as a pair of ids (smaller first).
    pub made: BTreeSet<(String, String)>,
    /// Each link in its last copy of a page it wrote.
    pub at_end: BTreeSet<(String, String)>,
    /// The pages it wrote (made or changed).
    pub written: BTreeSet<String>,
    /// The pages it made.
    pub pages: BTreeSet<String>,
    /// It kept copies (`after/`): false for runs from before them, whose
    /// links can't be told apart (no tags, nothing lit).
    pub copied: bool,
}

fn pair(a: &str, b: &str) -> (String, String) {
    if a <= b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    }
}

impl RunLinks {
    /// From the run's folder (`before/` and `after/`, `agents::link_copies`).
    pub fn read(dir: &Path, card: &Card) -> RunLinks {
        let mut links = RunLinks { centre: card.focus.clone(), pages: card.added.iter().cloned().collect(), copied: dir.join("after").is_dir(), ..RunLinks::default() };
        for (id, before, after) in crate::agents::link_copies(dir) {
            if before.is_none() {
                links.pages.insert(id.clone());
            }
            for other in &after {
                links.at_end.insert(pair(&id, other));
                if !before.as_ref().is_some_and(|b| b.contains(other)) {
                    links.made.insert(pair(&id, other));
                }
            }
            links.written.insert(id);
        }
        links
    }

    /// How the link between `a` and `b`, written in page `on`, came to be.
    /// A link is written on one side only, so it's "since the run" only
    /// when the run wrote `on` and its last copy there didn't have it, and
    /// "there" when it did; a link in a page the run never wrote is only
    /// known not to be the run's.
    pub fn made(&self, a: &str, b: &str, on: &str) -> Made {
        let p = pair(a, b);
        if self.made.contains(&p) {
            Made::New
        } else if !self.written.contains(on) {
            Made::Other
        } else if self.at_end.contains(&p) {
            Made::There
        } else {
            Made::Since
        }
    }
}

/// What the other page is to the stop's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Side {
    Under,
    Over,
    JumpsTo,
    JumpedFrom,
}

impl Side {
    fn word(self) -> &'static str {
        match self {
            Side::Under => "Under",
            Side::Over => "Over",
            Side::JumpsTo => "Jumps to",
            Side::JumpedFrom => "Jumped to from",
        }
    }
}

/// One link of the stop's page, for the Connects line.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Tie {
    pub side: Side,
    pub id: String,
    pub made: Made,
    /// The other page is older than the run (it didn't make it).
    pub page_was_there: bool,
    /// The child's stance on the parent (Under: this page's; Over: the child's).
    pub stance: Stance,
}

impl Tie {
    /// "(new)", "(new), the page was there", "(was there)", "(since the run)".
    pub fn tag(&self) -> &'static str {
        match (self.made, self.page_was_there) {
            (Made::New, true) => "**(new)**, the page was there",
            (Made::New, false) => "**(new)**",
            (Made::There, _) => "(was there)",
            (Made::Since, _) => "(since the run)",
            (Made::Other, _) => "(not this run's)",
        }
    }
}

/// The stance in Delve's own words, never "for it";
/// nothing when the link has none.
pub fn stance_words(stance: Stance) -> Option<&'static str> {
    match stance {
        Stance::For => Some("argues for it"),
        Stance::Against => Some("argues against it"),
        Stance::None => None,
    }
}

/// How a stop's page connects: its links (the run's lit) and the way from
/// the run's centre.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Connects {
    pub ties: Vec<Tie>,
    /// The run's centre down to the page by parent links, both ends in;
    /// empty when the page is the centre or more than `WAY_MOST` steps away.
    pub way: Vec<String>,
    /// The run kept copies, so its links are told apart (`RunLinks::copied`).
    pub known: bool,
}

/// The farthest the way from the run's centre is shown.
pub const WAY_MOST: usize = 3;

/// The most children named one by one; more are counted.
const CHILDREN_NAMED: usize = 3;

/// How `id` connects, for a stop. `trail`: the pages above it on the map's
/// trail (Library first), so the way follows the trail where it can.
pub fn connects(graph: &Graph, links: &RunLinks, id: &str, trail: &[String]) -> Connects {
    let mut ties: Vec<Tie> = Vec::new();
    for link in &graph.links {
        let (side, other) = match link.kind {
            LinkKind::Child if link.to == id => (Side::Under, &link.from),
            LinkKind::Child if link.from == id => (Side::Over, &link.to),
            LinkKind::Jump if link.from == id => (Side::JumpsTo, &link.to),
            LinkKind::Jump if link.to == id => (Side::JumpedFrom, &link.from),
            _ => continue,
        };
        if other == id || graph.get(other).is_none() || ties.iter().any(|t| t.id == *other && (t.side == side || matches!((t.side, side), (Side::JumpsTo, Side::JumpedFrom) | (Side::JumpedFrom, Side::JumpsTo)))) {
            continue;
        }
        let made = links.made(id, other, &link.on);
        ties.push(Tie { side, id: other.clone(), made, page_was_there: !links.pages.contains(other), stance: link.stance });
    }
    let order = |s: Side| [Side::Under, Side::JumpedFrom, Side::JumpsTo, Side::Over].iter().position(|x| *x == s).unwrap_or(0);
    let title = |i: &str| graph.get(i).map_or(String::new(), |p| p.title.to_lowercase());
    ties.sort_by(|a, b| order(a.side).cmp(&order(b.side)).then(title(&a.id).cmp(&title(&b.id))));
    Connects { ties, way: way(graph, &links.centre, id, trail), known: links.copied }
}

/// The run's centre down to `id` by parent links, at most `WAY_MOST`
/// steps: the trail's way when the centre is on it, else the shortest.
fn way(graph: &Graph, centre: &str, id: &str, trail: &[String]) -> Vec<String> {
    if centre.is_empty() || centre == id || graph.get(centre).is_none() {
        return Vec::new();
    }
    let trail: Vec<&String> = trail.iter().filter(|t| *t != id).collect();
    if let Some(at) = trail.iter().position(|t| *t == centre) {
        if trail.len() - at <= WAY_MOST {
            let mut way: Vec<String> = trail[at..].iter().map(|t| t.to_string()).collect();
            way.push(id.to_string());
            return way;
        }
    }
    // Up from the page, a level at a time, until the centre.
    let mut ways: Vec<Vec<String>> = vec![vec![id.to_string()]];
    for _ in 0..WAY_MOST {
        let mut next = Vec::new();
        for w in &ways {
            for parent in graph.neighbours(&w[0]).parents {
                if w.contains(&parent.id) {
                    continue;
                }
                let mut longer = vec![parent.id.clone()];
                longer.extend(w.iter().cloned());
                if parent.id == centre {
                    return longer;
                }
                next.push(longer);
            }
        }
        ways = next;
    }
    Vec::new()
}

impl Connects {
    /// The pages whose link to the stop's page this run made: lit on the map.
    pub fn lit(&self) -> Vec<&str> {
        self.ties.iter().filter(|t| self.known && t.made == Made::New).map(|t| t.id.as_str()).collect()
    }

    /// The Connects block as Markdown, a line per link (children counted
    /// past three), then the way. `link` names a page as a `[[link]]`.
    pub fn markdown(&self, link: impl Fn(&str) -> String) -> String {
        let lines = self.lines(&link);
        let mut text = String::from(if self.known {
            "**Connects** · (new): a link this run made\n\n"
        } else {
            "**Connects** · this run kept no copies, so its links can't be told from those there before\n\n"
        });
        if lines.is_empty() {
            text.push_str("- No links.\n");
        }
        for line in lines {
            text.push_str(&format!("- {line}\n"));
        }
        if self.way.len() >= 2 {
            let steps = self.way.len() - 1;
            let names: Vec<String> = self.way[..steps].iter().map(|id| link(id)).collect();
            text.push_str(&format!("\n**From the run's centre:** {} › here · {steps} step{}\n", names.join(" › "), if steps == 1 { "" } else { "s" }));
        }
        text
    }

    /// A line per link (children counted past three), each side in turn.
    fn lines(&self, link: &dyn Fn(&str) -> String) -> Vec<String> {
        let mut lines: Vec<String> = Vec::new();
        let one = |t: &Tie| {
            let mut words = format!("{} {}", t.side.word(), link(&t.id));
            if self.known {
                words.push_str(&format!(" {}", t.tag()));
            }
            if let Some(s) = stance_words(t.stance).filter(|_| matches!(t.side, Side::Under | Side::Over)) {
                words.push_str(&format!(" · {s}"));
            }
            words
        };
        // Each side in turn; past three links on a side, those sharing a
        // tag are counted (more than three of them) rather than named.
        // Parents are always named: an Under link's stance is this page's
        // (for or against its parent), so a count "N argue for it" would
        // read backwards, and pages with many parents are rare.
        for side in [Side::Under, Side::JumpedFrom, Side::JumpsTo, Side::Over] {
            let on_side: Vec<&Tie> = self.ties.iter().filter(|t| t.side == side).collect();
            if side == Side::Under || on_side.len() <= CHILDREN_NAMED {
                lines.extend(on_side.iter().map(|t| one(t)));
                continue;
            }
            for made in [Made::New, Made::There, Made::Since, Made::Other] {
                let these: Vec<&&Tie> = on_side.iter().filter(|t| t.made == made).collect();
                if these.is_empty() {
                    continue;
                }
                let n = these.len();
                // A few: each on its own line, with its stance.
                if n <= CHILDREN_NAMED {
                    lines.extend(these.iter().map(|t| one(t)));
                    continue;
                }
                let tag = match made {
                    Made::New => "**(new)**",
                    Made::There => "(was there)",
                    Made::Since => "(since the run)",
                    Made::Other => "(not this run's)",
                };
                let tag = if self.known { format!(" {tag}") } else { String::new() };
                let mut words = match side {
                    Side::Over => format!("Over {n} children{tag}"),
                    Side::Under => format!("Under {n} pages{tag}"),
                    Side::JumpsTo => format!("Jumps to {n} pages{tag}"),
                    Side::JumpedFrom => format!("Jumped to from {n} pages{tag}"),
                };
                let count = |s: Stance| these.iter().filter(|t| t.stance == s).count();
                let (f, a) = (count(Stance::For), count(Stance::Against));
                let mut said = Vec::new();
                if f > 0 {
                    said.push(format!("{f} {} for it", if f == 1 { "argues" } else { "argue" }));
                }
                if a > 0 {
                    said.push(format!("{a} {} against it", if a == 1 { "argues" } else { "argue" }));
                }
                if !said.is_empty() {
                    words.push_str(&format!(": {}", said.join(", ")));
                }
                lines.push(words);
            }
        }
        lines
    }
}

/// A refused line as the debrief says it: `Refused (could be true): TEXT`.
fn refused_words(sort: report::Sort, text: &str) -> String {
    format!("Refused ({}): {text}", sort.said())
}

/// The debrief of one run. Old runs (no `report.jsonl`) still get one: a
/// stop per page they wrote, graded from the page files alone.
pub fn debrief(graph: &Graph, card: &Card) -> Debrief {
    debrief_in(graph, card, &crate::agents::folder_of(&card.id))
}

/// `debrief`, with the run's folder given (where its `report.jsonl` is).
pub fn debrief_in(graph: &Graph, card: &Card, dir: &Path) -> Debrief {
    let lines = report::load(dir).unwrap_or_default();
    // The run's pages, in its order: what it wrote (from `written.log`),
    // then what it only reported. The centre it started from isn't a stop
    // unless the agent named it: linking new pages to it writes it too.
    let mut order: Vec<String> = card.thoughts().into_iter().filter(|id| *id != card.focus).collect();
    for line in &lines {
        let id = match line {
            Line::Page { id, .. } | Line::FollowUp { id: Some(id), .. } => id,
            _ => continue,
        };
        if !order.contains(id) {
            order.push(id.clone());
        }
    }
    let mut stops = Vec::new();
    for id in order {
        // Archived or put back since: nothing to zoom to.
        let Some(page) = graph.get(&id) else { continue };
        let note = lines.iter().rev().find_map(|l| match l {
            Line::Page { id: at, note } if *at == id => Some(note.clone()),
            _ => None,
        });
        let followups: Vec<String> = lines
            .iter()
            .filter_map(|l| match l {
                Line::FollowUp { text, id: Some(at) } if *at == id => Some(text.clone()),
                _ => None,
            })
            .collect();
        let followed = !followups.is_empty();
        // Refused lines ride on their stop, apart from the follow-ups, and
        // never grade: a link the run chose not to make isn't a gap in the
        // page (step 7.7a).
        let refused: Vec<String> = lines
            .iter()
            .filter_map(|l| match l {
                Line::Refused { text, sort, id: Some(at), .. } if *at == id => Some(refused_words(*sort, text)),
                _ => None,
            })
            .collect();
        let reads: Vec<(usize, How)> = lines
            .iter()
            .filter_map(|l| match l {
                Line::Read { id: at, source, how } if *at == id => Some((*source, *how)),
                _ => None,
            })
            .collect();
        let made = card.added.contains(&id);
        let (grade, why) = grade(page, &reads, made, followed);
        let reads_now = source_reads(page, &reads);
        stops.push(Stop { id, title: page.title.clone(), note, grade, why, followups, refused, reads: reads_now });
    }
    // Stable: the run's order stays within each group.
    stops.sort_by_key(|s| s.grade);
    let title = |id: &str| graph.get(id).map_or(id.to_string(), |t| t.title.clone());
    let fixes = lines
        .iter()
        .filter_map(|l| match l {
            Line::Fix { id, note } => Some(Fix { id: id.clone(), title: title(id), note: note.clone() }),
            _ => None,
        })
        .collect();
    let followups = lines
        .iter()
        .filter_map(|l| match l {
            Line::FollowUp { text, id: None } => Some(FollowUp::open(text.clone())),
            // About a page that's gone: kept, as about no page.
            Line::FollowUp { text, id: Some(id) } if graph.get(id).is_none() => Some(FollowUp::open(text.clone())),
            Line::Refused { text, sort, id: None, .. } => Some(FollowUp::open(refused_words(*sort, text))),
            // A refusal makes no stop: about a page that's gone, it's about
            // no page; about one that's there but isn't a stop, it names it.
            Line::Refused { text, sort, id: Some(id), .. } if !stops.iter().any(|s| s.id == *id) => {
                let about = graph.get(id).map(|t| About { id: t.id.clone(), title: t.title.clone() });
                Some(FollowUp { text: refused_words(*sort, text), about })
            }
            _ => None,
        })
        .collect();
    let answer = match (&card.summary, &card.state) {
        (Some(text), _) => text.clone(),
        (None, State::Failed(why)) => why.clone(),
        (None, State::Stopped) => "Stopped before it finished.".into(),
        _ => String::new(),
    };
    Debrief { answer, stops, fixes, followups, links: RunLinks::read(dir, card) }
}

// ---- The debrief as text, for `delve runs RUN --debrief` ----
//
// Few tokens: one line per stop, the closing answer
// only when asked for (`--stop 0`). Stops are numbered as the window steps
// through them: 0 the answer, then the pages (Strong, Weak, Follow up),
// the fixes, and what was left open about no page.

/// The most characters a compact line's free text takes.
const LINE_CUT: usize = 140;
/// The widest a page title's column gets (lines stay near 100 columns).
const TITLE_CUT: usize = 48;

/// `text` on one line, cut to `most` characters with "...".
fn cut(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= most {
        return text;
    }
    format!("{}...", text.chars().take(most.saturating_sub(3)).collect::<String>().trim_end())
}

fn grade_heading(grade: Grade) -> &'static str {
    match grade {
        Grade::Strong => "STRONG",
        Grade::Weak => "WEAK",
        Grade::FollowUp => "FOLLOW UP",
    }
}

fn state_word(state: &State) -> &'static str {
    match state {
        State::Running => "running",
        State::Done => "done",
        State::Failed(_) => "failed",
        State::Stopped => "stopped",
    }
}

/// A page's label word, else what it is: `question`, `hunch`, `claim`,
/// `page`. With `whose`, an agent's label says so (`agent: DISPUTED`)
/// until the user confirms it; the compact lines count those once instead.
fn label_words(page: &Thought, whose: bool) -> String {
    match page.label {
        Label::None => match page.what.word() {
            "" => "page".into(),
            word => word.into(),
        },
        label if whose && page.label_by_agent => format!("agent: {}", label.word()),
        label => label.word().into(),
    }
}

/// How a page's sources were read, as counts: "2 full, 1 summary, 1 not said".
fn read_counts(page: &Thought, lines: &[Line]) -> String {
    let reads: Vec<(usize, How)> = lines
        .iter()
        .filter_map(|l| match l {
            Line::Read { id, source, how } if *id == page.id => Some((*source, *how)),
            _ => None,
        })
        .collect();
    let list = sources(page, &reads);
    if list.is_empty() {
        return "no sources".into();
    }
    How::COUNTED
        .iter()
        .filter_map(|level| {
            let n = list.iter().filter(|s| s.how == *level).count();
            (n > 0).then(|| format!("{n} {}", level.map_or("not said", How::word)))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// "1 fix", "2 fixes"; "1 stop", "3 stops".
fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "made 6, extended 11": the new pages the run made, and the pages that
/// were there that it wrote (a link, a label, text, a source), from its
/// `written.log` (the card).
pub fn made_extended(card: &Card) -> String {
    let all = card.thoughts();
    let made = all.iter().filter(|id| card.added.contains(id)).count();
    format!("made {made}, extended {}", all.len() - made)
}

/// The run's debrief in a few lines: a heading, the counts, one line per
/// stop (Follow up first: those want the user most), then the fixes and what
/// was left open. The answer is only counted; `stop_text(0)` prints it.
pub fn compact_in(graph: &Graph, card: &Card, dir: &Path) -> String {
    let d = debrief_in(graph, card, dir);
    let lines = report::load(dir).unwrap_or_default();
    let count = |g: Grade| d.stops.iter().filter(|s| s.grade == g).count();
    let mut out = cut(&format!("Run {} ({}, {}): {}", card.id, card.mode.name().to_lowercase(), state_word(&card.state), card.request), 100);
    out.push('\n');
    out.push_str(&format!("Pages: {}.\n", made_extended(card)));
    out.push_str(&format!(
        "{}: {} strong, {} weak, {} follow up; {}; {}\n",
        plural(d.stops.len(), "stop", "stops"),
        count(Grade::Strong),
        count(Grade::Weak),
        count(Grade::FollowUp),
        plural(d.fixes.len(), "fix", "fixes"),
        plural(d.followups.len(), "open follow-up", "open follow-ups"),
    ));
    let answer = d.answer.trim();
    if answer.is_empty() {
        out.push_str("No closing answer.\n");
    } else {
        out.push_str(&format!("Stop 0 is the closing answer ({} characters): --stop 0 prints it.\n", answer.chars().count()));
    }
    let width = d.stops.iter().map(|s| s.title.chars().count()).max().unwrap_or(0).min(TITLE_CUT);
    let rows: Vec<(usize, &Stop, String, String)> = d
        .stops
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (label, reads) = graph.get(&s.id).map_or((String::new(), String::new()), |p| (label_words(p, false), read_counts(p, &lines)));
            (i + 1, s, label, reads)
        })
        .collect();
    let label_width = rows.iter().map(|r| r.2.chars().count()).max().unwrap_or(0);
    let agents = d.stops.iter().filter(|s| graph.get(&s.id).is_some_and(|p| p.label_by_agent && p.label != Label::None)).count();
    if agents > 0 {
        out.push_str(&format!("{} set by the agent, waiting for review.\n", plural(agents, "label", "labels")));
    }
    for grade in [Grade::FollowUp, Grade::Weak, Grade::Strong] {
        let mut group = rows.iter().filter(|r| r.1.grade == grade).peekable();
        if group.peek().is_none() {
            continue;
        }
        out.push_str(grade_heading(grade));
        out.push('\n');
        for (n, s, label, reads) in group {
            let mut line = format!("{n:>3}  {:<width$}  {label:<label_width$}  {reads}", cut(&s.title, width));
            if !s.followups.is_empty() {
                line.push_str(&format!("  +{}", plural(s.followups.len(), "follow-up", "follow-ups")));
            }
            if !s.refused.is_empty() {
                line.push_str(&format!("  +{} refused", s.refused.len()));
            }
            out.push_str(line.trim_end());
            out.push('\n');
        }
    }
    let mut n = d.stops.len();
    for f in &d.fixes {
        n += 1;
        out.push_str(&format!("{n:>3}  FIX  {}\n", cut(&format!("{}: {}", f.id, f.note), LINE_CUT)));
    }
    for f in &d.followups {
        n += 1;
        let about = f.about.as_ref().map_or(String::new(), |a| format!(" (about \"{}\")", a.title));
        out.push_str(&format!("{n:>3}  OPEN  {}\n", cut(&format!("{}{about}", f.text), LINE_CUT)));
    }
    if n > 0 {
        out.push_str("--stop N prints one stop in full.\n");
    }
    out
}

/// One stop of the run's debrief in full, numbered as `compact_in` and the
/// window number them; 0 is the closing answer.
pub fn stop_text_in(graph: &Graph, card: &Card, dir: &Path, n: usize) -> Result<String, String> {
    let d = debrief_in(graph, card, dir);
    let last = d.stops.len() + d.fixes.len() + d.followups.len();
    if n > last {
        return Err(match last {
            0 => format!("run {} has only stop 0 (its closing answer), no stop {n}", card.id),
            _ => format!("run {} has stops 0 to {last}, no stop {n}", card.id),
        });
    }
    if n == 0 {
        let answer = d.answer.trim();
        return Ok(format!("Stop 0 of {last}: the closing answer\n{}\n", if answer.is_empty() { "No closing answer." } else { answer }));
    }
    let mut out = String::new();
    if let Some(s) = d.stops.get(n - 1) {
        let lines = report::load(dir).unwrap_or_default();
        out.push_str(&format!("Stop {n} of {last}: {}\n{} [{}]\n", title_case(grade_heading(s.grade)), s.title, s.id));
        if let Some(page) = graph.get(&s.id) {
            out.push_str(&format!("Label: {}; read: {}\n", label_words(page, true), read_counts(page, &lines)));
        }
        out.push_str("Why:\n");
        for why in &s.why {
            out.push_str(&format!("  - {why}\n"));
        }
        if let Some(note) = &s.note {
            out.push_str(&format!("Agent's note: {}\n", note.trim()));
        }
        if !s.followups.is_empty() {
            out.push_str("Follow-ups:\n");
            for f in &s.followups {
                out.push_str(&format!("  - {}\n", f.trim()));
            }
        }
        if !s.refused.is_empty() {
            out.push_str("Refused (links the run didn't make):\n");
            for r in &s.refused {
                out.push_str(&format!("  - {}\n", r.trim()));
            }
        }
        if let Some(page) = graph.get(&s.id).filter(|p| !p.sources.is_empty()) {
            out.push_str("Sources:\n");
            for (i, line) in page.sources.iter().enumerate() {
                out.push_str(&format!("  {}. {line}\n", i + 1));
            }
        }
        return Ok(out);
    }
    let n_fix = n - 1 - d.stops.len();
    if let Some(f) = d.fixes.get(n_fix) {
        return Ok(format!("Stop {n} of {last}: Fix (the agent didn't make it; for you to apply)\n{} [{}]\n{}\n", f.title, f.id, f.note.trim()));
    }
    let f = &d.followups[n_fix - d.fixes.len()];
    Ok(format!("Stop {n} of {last}: Left open, {}\n{}\n", f.about_words(), f.text.trim()))
}

/// "FOLLOW UP" → "Follow up".
fn title_case(word: &str) -> String {
    let lower = word.to_lowercase();
    let mut chars = lower.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// One source as the grade sees it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Source {
    /// None: unknown, never taken as read in full.
    how: Option<How>,
    primary: bool,
}

/// How each of a page's sources was read and whether it's a primary:
/// the source line's `(read: …)`, then the run's `read` line, then the
/// line's plain free text, then the read tag on a claim that cites it.
/// Primary: a `[primary …]` tag on the source line or on a claim citing it,
/// or the page is a work.
pub fn source_reads(page: &Thought, reads: &[(usize, How)]) -> Vec<Option<How>> {
    sources(page, reads).into_iter().map(|s| s.how).collect()
}

/// Each source as the grade sees it: how read (as `source_reads` above)
/// and whether it's a primary.
fn sources(page: &Thought, reads: &[(usize, How)]) -> Vec<Source> {
    let count = page.sources.len();
    let mut out: Vec<Source> = page.sources.iter().map(|line| Source { how: None, primary: page.what == What::Work || report::tags(line).iter().any(|g| report::is_primary(g)) }).collect();
    // Tags on the page's claims: `[primary, full text] (1)`.
    let mut tagged: Vec<Option<How>> = vec![None; count];
    for line in page.body.lines() {
        for (group, numbers) in report::tagged(line, count) {
            let primary = report::is_primary(&group);
            let how = group.iter().filter_map(|w| tag_level(w)).min();
            for n in numbers {
                out[n - 1].primary |= primary;
                if let Some(how) = how {
                    tagged[n - 1] = Some(tagged[n - 1].map_or(how, |h| h.min(how)));
                }
            }
        }
    }
    for (i, line) in page.sources.iter().enumerate() {
        let reported = reads.iter().rev().find(|(n, _)| *n == i + 1).map(|(_, h)| *h);
        out[i].how = report::said_level(line).or(reported).or_else(|| report::guessed_level(line)).or(tagged[i]);
    }
    out
}

/// A read tag on a claim: `full text`, `extract`, `summary`, `abstract`.
fn tag_level(word: &str) -> Option<How> {
    match word {
        w if w.contains("not read") => None,
        w if w.contains("full text") => Some(How::Full),
        w if w.starts_with("extract") || w.contains("excerpt") => Some(How::Excerpts),
        w if w.starts_with("abstract") => Some(How::Abstract),
        w if w.starts_with("summary") => Some(How::Summary),
        _ => None,
    }
}

/// "source 2", "sources 1 and 3", "sources 1, 2 and 4". With `runs`,
/// three or more numbers in a row are a range: "sources 1–4", "sources
/// 1–3 and 5" (a link's row in page mode, `wording::cited_words`).
pub fn numbered(numbers: &[usize], runs: bool) -> String {
    let mut words = Vec::new();
    let mut i = 0;
    while i < numbers.len() {
        let mut end = i;
        while runs && end + 1 < numbers.len() && numbers[end + 1] == numbers[end] + 1 {
            end += 1;
        }
        if end - i >= 2 {
            words.push(format!("{}–{}", numbers[i], numbers[end]));
            i = end + 1;
        } else {
            words.push(numbers[i].to_string());
            i += 1;
        }
    }
    match words.as_slice() {
        [one] if numbers.len() == 1 => format!("source {one}"),
        [one] => format!("sources {one}"),
        [rest @ .., last] => format!("sources {} and {last}", rest.join(", ")),
        [] => String::new(),
    }
}

/// What a grade means, in words the debrief card shows (and the guide's
/// debrief chapter repeats): each case `grade` below puts there.
pub fn grade_means(grade: Grade) -> &'static str {
    match grade {
        Grade::Strong => "DOCUMENTED, a primary source read (in full or in excerpts), nothing weak",
        Grade::Weak => &WEAK_MEANS,
        Grade::FollowUp => "the run made it an open question, or a follow-up names it",
    }
}

/// The Weak line, built from every `Weakness`, so it names each case.
static WEAK_MEANS: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    let words: Vec<&str> = Weakness::ALL.iter().map(|w| w.words()).collect();
    let (last, rest) = words.split_last().expect("weaknesses");
    format!("{}, or {last}", rest.join(", "))
});

/// What keeps a page from Strong. `grade` makes a page Strong only when
/// it has none, and the Weak line names every one, so a page graded Weak
/// always has its case on the card (retro Nov 30 2026: the hand-written
/// line missed two).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Weakness {
    DisputedOrFalse,
    NoLabel,
    Hunch,
    FewSources,
    Thin,
    NoPrimaryRead,
    AgentUnread,
}

impl Weakness {
    const ALL: [Weakness; 7] = [Self::DisputedOrFalse, Self::NoLabel, Self::Hunch, Self::FewSources, Self::Thin, Self::NoPrimaryRead, Self::AgentUnread];

    fn words(self) -> &'static str {
        match self {
            Self::DisputedOrFalse => "DISPUTED or FALSE",
            Self::NoLabel => "no label",
            Self::Hunch => "a hunch",
            Self::FewSources => "one source or none",
            Self::Thin => "every source thin (abstract, summary, refused, wanted)",
            Self::NoPrimaryRead => "no primary read",
            Self::AgentUnread => "an agent's label with nothing read in full",
        }
    }
}

/// The grade of one page and why, in plain words (Delve's grade, never
/// the agent's), as if the run made it; `followed`: a follow-up names it.
pub fn grade_alone(page: &Thought, followed: bool) -> (Grade, Vec<String>) {
    grade(page, &[], true, followed)
}

/// The grade of one page and why (above), from the run's `read` lines too.
fn grade(page: &Thought, reads: &[(usize, How)], made: bool, followed: bool) -> (Grade, Vec<String>) {
    let mut why = Vec::new();
    // What keeps it from Strong; none at all makes it Strong.
    let mut weak: Vec<Weakness> = Vec::new();
    let said = if page.label_by_agent { format!("agent says {}", page.label.word()) } else { page.label.word().to_string() };
    if page.what == What::Hunch {
        weak.push(Weakness::Hunch);
        why.push("a hunch".into());
    }
    match page.label {
        Label::Documented => why.push(said),
        Label::Disputed | Label::False => {
            weak.push(Weakness::DisputedOrFalse);
            why.push(said);
        }
        Label::None => match page.what {
            What::Question => why.push("a question: its answers carry the labels".into()),
            What::Position => why.push("a position: its for and against carry the labels".into()),
            What::Hunch => {}
            What::Work => why.push("no label (a work)".into()),
            What::Thing => why.push("no label (a plain page)".into()),
            What::Group => why.push("no label (a group)".into()),
            What::Person => why.push("no label (a person)".into()),
            What::Claim => why.push("no label".into()),
        },
    }
    if page.label == Label::None {
        weak.push(Weakness::NoLabel);
    }
    let list = sources(page, reads);
    match list.len() {
        0 => {
            weak.push(Weakness::FewSources);
            why.push("no sources".into());
        }
        1 => {
            weak.push(Weakness::FewSources);
            why.push("one source".into());
        }
        n => why.push(format!("{n} sources")),
    }
    // How they were read, grouped: "source 2 read: abstract".
    if !list.is_empty() {
        let thin = |h: Option<How>| matches!(h, Some(How::Abstract | How::Summary | How::Refused | How::Wanted));
        if list.iter().all(|s| thin(s.how)) {
            weak.push(Weakness::Thin);
            let first = list[0].how;
            if list.len() > 1 && list.iter().all(|s| s.how == first) {
                why.push(format!("every source read: {}", first.map_or("", How::word)));
            }
        }
        // One reason per level (a read primary apart from the rest), in
        // the order of their first source.
        let key = |s: &Source| s.how.map(|h| (h, h.read() && s.primary));
        let mut levels: Vec<(How, bool)> = Vec::new();
        for k in list.iter().filter_map(key) {
            if !levels.contains(&k) {
                levels.push(k);
            }
        }
        for (how, primary) in levels {
            if list.len() > 1 && list.iter().all(|s| s.how == Some(how)) && thin(Some(how)) {
                continue; // said above
            }
            let numbers: Vec<usize> = (1..=list.len()).filter(|n| key(&list[n - 1]) == Some((how, primary))).collect();
            let tail = if primary { ", primary" } else { "" };
            why.push(format!("{} read: {}{tail}", numbered(&numbers, false), how.word()));
        }
        let unknown: Vec<usize> = (1..=list.len()).filter(|n| list[n - 1].how.is_none()).collect();
        if unknown.len() == list.len() {
            why.push("how the sources were read isn't said".into());
        } else if !unknown.is_empty() {
            why.push(format!("{}: how read isn't said", numbered(&unknown, false)));
        }
    }
    let read_primary = list.iter().any(|s| s.primary && s.how.is_some_and(How::read));
    if !read_primary {
        weak.push(Weakness::NoPrimaryRead);
        if page.label == Label::Documented {
            why.push(if list.iter().any(|s| s.primary) { "no primary read in full or in excerpts".into() } else { "no primary marked".into() });
        }
    }
    if page.label_by_agent && page.label != Label::None && !list.iter().any(|s| s.how == Some(How::Full)) {
        weak.push(Weakness::AgentUnread);
        why.push("nothing read in full".into());
    }
    let open = made && page.question == Some(Question::Open);
    if open {
        why.push("an open question".into());
    }
    // Nothing keeps it from Strong (a label other than DOCUMENTED, or no
    // primary read, is a weakness above).
    if weak.is_empty() {
        return (Grade::Strong, why);
    }
    if open || followed {
        if followed {
            why.push("a follow-up names it".into());
        }
        return (Grade::FollowUp, why);
    }
    (Grade::Weak, why)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::RunMode;
    use std::fs;
    use std::path::PathBuf;

    struct Library {
        dir: crate::testdir::TestDir,
    }

    impl Library {
        fn new(name: &str) -> Library {
            let dir = crate::testdir::TestDir::new(&format!("debrief-{name}"));
            fs::create_dir_all(dir.join("pages")).unwrap();
            fs::create_dir_all(dir.join("run")).unwrap();
            fs::write(dir.join("README.md"), "# Library\n").unwrap();
            Library { dir }
        }

        fn page(&self, id: &str, head: &str, sources: &[&str], body: &str) -> &Self {
            let mut text = format!("---\ntitle: {id}\n{head}");
            if !sources.is_empty() {
                text.push_str("sources:\n");
                for s in sources {
                    text.push_str(&format!("  - {s}\n"));
                }
            }
            text.push_str(&format!("---\n{body}\n"));
            fs::write(self.dir.join("pages").join(format!("{id}.md")), text).unwrap();
            self
        }

        fn report(&self, lines: &[serde_json::Value]) -> &Self {
            let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
            fs::write(self.dir.join("run").join(report::FILE), text).unwrap();
            self
        }

        fn debrief(&self, added: &[&str], touched: &[&str]) -> Debrief {
            let graph = crate::graph::load(&self.dir);
            debrief_in(&graph, &self.card(added, touched), &self.dir.join("run"))
        }

        /// The compact text and (with Some(n)) stop n's, as `delve runs RUN --debrief` prints them.
        fn text(&self, added: &[&str], touched: &[&str], stop: Option<usize>) -> Result<String, String> {
            let graph = crate::graph::load(&self.dir);
            let card = self.card(added, touched);
            match stop {
                Some(n) => stop_text_in(&graph, &card, &self.dir.join("run"), n),
                None => Ok(compact_in(&graph, &card, &self.dir.join("run"))),
            }
        }

        fn card(&self, added: &[&str], touched: &[&str]) -> Card {
            Card {
                id: "1".into(),
                mode: RunMode::Expand,
                model: None,
                request: "Expand".into(),
                focus: "centre".into(),
                started: 1,
                ended: Some(2),
                state: State::Done,
                doing: String::new(),
                added: added.iter().map(|s| s.to_string()).collect(),
                touched: touched.iter().map(|id| self.dir.join("pages").join(format!("{id}.md"))).collect(),
                summary: Some("Found three.".into()),
                cost: None,
            }
        }
    }

    impl Drop for Library {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn stop<'a>(d: &'a Debrief, id: &str) -> &'a Stop {
        d.stops.iter().find(|s| s.id == id).unwrap_or_else(|| panic!("no stop {id}: {d:?}"))
    }

    /// The card's words for each grade (`grade_means`) name each case
    /// `grade()` puts there: one page per case (brief-guide.md).
    #[test]
    fn the_grade_words_match_what_grade_returns() {
        let lib = Library::new("means");
        let full2 = ["A [primary] (read: full)", "B (read: full)"];
        lib.page("centre", "kind: claim\nlabel: DOCUMENTED\n", &["c"], "")
            .page("strong-full", "kind: claim\nlabel: DOCUMENTED\n", &full2, "")
            .page("strong-excerpts", "kind: claim\nlabel: DOCUMENTED\n", &["A [primary] (read: excerpts)", "B (read: full)"], "")
            .page("disputed", "kind: claim\nlabel: DISPUTED\n", &full2, "")
            .page("false", "kind: claim\nlabel: FALSE\n", &full2, "")
            .page("unlabelled", "kind: claim\n", &full2, "")
            .page("no-primary", "kind: claim\nlabel: DOCUMENTED\n", &["A (read: full)", "B (read: full)"], "")
            .page("hunch", "kind: hunch\n", &full2, "")
            .page("one", "kind: claim\nlabel: DOCUMENTED\n", &["A [primary] (read: full)"], "")
            .page("none", "kind: claim\nlabel: DOCUMENTED\n", &[], "")
            .page("thin", "kind: claim\nlabel: DOCUMENTED\n", &["A [primary] (read: abstract)", "B (read: summary)"], "")
            .page("refused", "kind: claim\nlabel: DOCUMENTED\n", &["A [primary] (read: refused)", "B (read: refused)"], "")
            .page("agent-unread", "kind: claim\nlabel: agent: DOCUMENTED\n", &["A [primary] (read: excerpts)", "B (read: excerpts)"], "")
            .page("open", "kind: question\nstate: open\n", &full2, "")
            .page("followed", "kind: claim\nlabel: DISPUTED\n", &full2, "")
            .report(&[serde_json::json!({"t":"followup","text":"Find the reply.","id":"followed"})]);
        let cases: [(&str, Grade, &str); 15] = [
            ("strong-full", Grade::Strong, "DOCUMENTED"),
            ("strong-excerpts", Grade::Strong, "in full or in excerpts"),
            ("disputed", Grade::Weak, "DISPUTED"),
            ("false", Grade::Weak, "FALSE"),
            ("unlabelled", Grade::Weak, "no label"),
            ("no-primary", Grade::Weak, "no primary read"),
            ("hunch", Grade::Weak, "a hunch"),
            ("one", Grade::Weak, "one source or none"),
            ("none", Grade::Weak, "one source or none"),
            ("thin", Grade::Weak, "every source thin (abstract, summary"),
            ("refused", Grade::Weak, "refused"),
            ("agent-unread", Grade::Weak, "an agent's label with nothing read in full"),
            ("open", Grade::FollowUp, "the run made it an open question"),
            ("followed", Grade::FollowUp, "a follow-up names it"),
            ("strong-full", Grade::Strong, "nothing weak"),
        ];
        let ids: Vec<&str> = cases.iter().map(|c| c.0).collect();
        let d = lib.debrief(&ids, &["centre"]);
        for (id, grade, words) in cases {
            assert_eq!(stop(&d, id).grade, grade, "{id}: {:?}", stop(&d, id).why);
            assert!(grade_means(grade).contains(words), "{id}: {grade:?} says {:?}, not {words:?}", grade_means(grade));
        }
        assert!(!grade_means(Grade::Weak).contains("still the agent's"), "every Strong page is the agent's label too");
        // The guide's debrief chapter repeats each line word for word.
        let guide = include_str!("../GUIDE.md");
        for g in [Grade::Strong, Grade::Weak, Grade::FollowUp] {
            assert!(guide.contains(grade_means(g)), "GUIDE.md doesn't repeat {g:?}: {:?}", grade_means(g));
        }
    }

    #[test]
    fn each_grading_rule() {
        let lib = Library::new("rules");
        lib.page("centre", "kind: claim\nlabel: DOCUMENTED\n", &["c"], "")
            // Strong: DOCUMENTED, a primary read in full, two sources.
            .page("strong", "kind: claim\nlabel: agent: DOCUMENTED\n", &["Memo (1971) [primary] (read: full)", "Article (summary)"], "")
            // Primary from a claim's tag, read from the run's read line.
            .page("tagged", "kind: claim\nlabel: DOCUMENTED\n", &["Hearing, 1977", "Book"], "- **DOCUMENTED** [primary] (1): text.")
            // Weak: one source.
            .page("one", "kind: claim\nlabel: DOCUMENTED\n", &["Memo [primary] (read: full)"], "")
            // Weak: every source thin.
            .page("thin", "kind: claim\nlabel: DOCUMENTED\n", &["A [primary] (read: abstract)", "B (read: summary)"], "")
            // Weak: DISPUTED.
            .page("disputed", "kind: claim\nlabel: agent: DISPUTED\n", &["A [primary] (read: full)", "B (read: full)"], "")
            // Weak: a hunch.
            .page("hunch", "kind: hunch\n", &[], "")
            // Weak: agent says, nothing read in full (excerpts only).
            .page("excerpts", "kind: claim\nlabel: agent: DOCUMENTED\n", &["A [primary] (read: excerpts)", "B (read: excerpts)"], "")
            // Weak: no primary marked.
            .page("secondary", "kind: claim\nlabel: DOCUMENTED\n", &["A [secondary] (read: full)", "B (read: full)"], "")
            // Weak: unknown reading is never full.
            .page("unknown", "kind: claim\nlabel: DOCUMENTED\n", &["A [primary]", "B [primary]"], "")
            // A work is itself a primary.
            .page("work", "kind: work\nlabel: DOCUMENTED\n", &["The book (read: full)", "Its preface (read: full)"], "")
            // Follow up: an open question the run made.
            .page("question", "kind: question\nstate: open\n", &["A (read: full)", "B (read: full)"], "")
            // Follow up: named in a follow-up (and Strong stays Strong).
            .page("followed", "kind: claim\nlabel: DISPUTED\n", &["A (read: summary)", "B (read: full)"], "")
            .page("strong-followed", "kind: claim\nlabel: DOCUMENTED\n", &["A [primary] (read: full)", "B (read: full)"], "")
            .report(&[
                serde_json::json!({"t":"page","id":"strong","note":"The memo itself."}),
                serde_json::json!({"t":"read","id":"tagged","source":1,"how":"excerpts"}),
                serde_json::json!({"t":"read","id":"strong","source":1,"how":"summary"}),
                serde_json::json!({"t":"followup","text":"Find the reply.","id":"followed"}),
                serde_json::json!({"t":"followup","text":"Check the date.","id":"strong-followed"}),
                serde_json::json!({"t":"followup","text":"Find the minutes."}),
                serde_json::json!({"t":"fix","id":"centre","note":"Its year is 1971."}),
                serde_json::json!({"t":"page","id":"centre","note":"Named by the agent."}),
            ]);
        let ids = ["strong", "tagged", "one", "thin", "disputed", "hunch", "excerpts", "secondary", "unknown", "work", "question", "followed", "strong-followed"];
        let d = lib.debrief(&ids, &["centre"]);
        let grade = |id: &str| stop(&d, id).grade;
        let why = |id: &str| stop(&d, id).why.clone();
        assert_eq!(grade("strong"), Grade::Strong, "{:?}", why("strong"));
        assert_eq!(why("strong"), ["agent says DOCUMENTED", "2 sources", "source 1 read: full, primary", "source 2 read: summary"], "the page's (read:) beats the run's read line");
        assert_eq!(stop(&d, "strong").note.as_deref(), Some("The memo itself."));
        assert_eq!(grade("tagged"), Grade::Strong, "{:?}", why("tagged"));
        assert_eq!(grade("one"), Grade::Weak);
        assert!(why("one").contains(&"one source".to_string()));
        assert_eq!(grade("thin"), Grade::Weak);
        assert!(why("thin").contains(&"source 1 read: abstract".to_string()), "{:?}", why("thin"));
        assert_eq!(grade("disputed"), Grade::Weak);
        assert!(why("disputed").contains(&"agent says DISPUTED".to_string()));
        assert_eq!((grade("hunch"), why("hunch")), (Grade::Weak, vec!["a hunch".to_string(), "no sources".to_string()]));
        assert_eq!(grade("excerpts"), Grade::Weak);
        assert!(why("excerpts").contains(&"nothing read in full".to_string()));
        assert_eq!(grade("secondary"), Grade::Weak);
        assert!(why("secondary").contains(&"no primary marked".to_string()));
        assert_eq!(grade("unknown"), Grade::Weak);
        assert!(why("unknown").contains(&"how the sources were read isn't said".to_string()), "{:?}", why("unknown"));
        assert_eq!(grade("work"), Grade::Strong, "{:?}", why("work"));
        assert_eq!(grade("question"), Grade::FollowUp);
        assert!(why("question").contains(&"an open question".to_string()));
        assert_eq!(grade("followed"), Grade::FollowUp);
        assert_eq!(stop(&d, "followed").followups, ["Find the reply."]);
        assert_eq!(grade("strong-followed"), Grade::Strong);
        assert_eq!(stop(&d, "strong-followed").followups, ["Check the date."]);
        // The centre is a stop only because the agent named it.
        assert_eq!(stop(&d, "centre").note.as_deref(), Some("Named by the agent."));
        // Order: Strong, Weak, Follow up, the run's order within each.
        let order: Vec<&str> = d.stops.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(order, ["strong", "tagged", "work", "strong-followed", "one", "thin", "disputed", "hunch", "excerpts", "secondary", "unknown", "centre", "question", "followed"]);
        assert_eq!(d.fixes, [Fix { id: "centre".into(), title: "centre".into(), note: "Its year is 1971.".into() }]);
        assert_eq!(d.followups, [FollowUp::open("Find the minutes.")]);
        assert_eq!(d.answer, "Found three.");
    }

    #[test]
    fn an_old_run_is_graded_from_its_pages() {
        let lib = Library::new("old");
        lib.page("centre", "kind: claim\n", &[], "")
            .page("new", "kind: claim\nlabel: agent: DOCUMENTED\n", &["Hearing (1977), read in full Nov 26 2026 [primary]", "Book (search summary only)"], "")
            .page("linked", "kind: claim\nlabel: DOCUMENTED\n", &["A"], "");
        // No report.jsonl.
        let d = lib.debrief(&["new"], &["new", "centre", "linked", "archived"]);
        let order: Vec<&str> = d.stops.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(order, ["new", "linked"], "the centre isn't a stop, a page that's gone is skipped");
        assert_eq!(stop(&d, "new").grade, Grade::Strong, "{:?}", stop(&d, "new").why);
        assert_eq!(stop(&d, "linked").grade, Grade::Weak);
        assert!(d.fixes.is_empty() && d.followups.is_empty());
        assert!(stop(&d, "new").note.is_none());
    }

    /// Step 7.7a: a refused line on a stop's page rides on that stop with
    /// its follow-ups, in its sort's words, and never changes the page's
    /// grade; with no page, or a page that's gone, it's left open.
    #[test]
    fn refused_lines_ride_on_their_stop_and_never_grade() {
        let lib = Library::new("refused");
        let strong = ["A [primary] (read: full)", "B (read: full)"];
        lib.page("centre", "kind: claim\n", &[], "")
            .page("strong", "kind: claim\nlabel: DOCUMENTED\n", &strong, "")
            .page("strong-twin", "kind: claim\nlabel: DOCUMENTED\n", &strong, "")
            .page("weak", "kind: claim\nlabel: DOCUMENTED\n", &["A (read: summary)"], "")
            .page("weak-twin", "kind: claim\nlabel: DOCUMENTED\n", &["A (read: summary)"], "")
            .report(&[
                serde_json::json!({"t":"refused","text":"Lewin to engineering of consent","sort":"no-record","id":"strong"}),
                serde_json::json!({"t":"refused","text":"A tie to the CPI","sort":"could-be","id":"weak","settles":"the CPI's files"}),
                serde_json::json!({"t":"refused","text":"Bernays read Trotter","sort":"ruled-out"}),
                serde_json::json!({"t":"refused","text":"A tie to a page put back","sort":"no-record","id":"gone"}),
                serde_json::json!({"t":"followup","text":"Find the reply.","id":"strong"}),
            ]);
        let d = lib.debrief(&["strong", "strong-twin", "weak", "weak-twin"], &["centre"]);
        // Apart from the follow-ups (Q makes those pages, never these).
        assert_eq!(stop(&d, "strong").followups, ["Find the reply."]);
        assert_eq!(stop(&d, "strong").refused, ["Refused (no record found): Lewin to engineering of consent"]);
        assert!(stop(&d, "weak").followups.is_empty());
        assert_eq!(stop(&d, "weak").refused, ["Refused (could be true): A tie to the CPI"]);
        // The grade is the twin's, with no refused line.
        assert_eq!((stop(&d, "strong").grade, &stop(&d, "strong").why), (Grade::Strong, &stop(&d, "strong-twin").why));
        assert_eq!((stop(&d, "weak").grade, &stop(&d, "weak").why), (Grade::Weak, &stop(&d, "weak-twin").why));
        assert_eq!(d.followups, [FollowUp::open("Refused (ruled out): Bernays read Trotter"), FollowUp::open("Refused (no record found): A tie to a page put back")]);
        // `delve runs RUN --debrief` and its stops carry the same words.
        let compact = lib.text(&["strong", "strong-twin", "weak", "weak-twin"], &["centre"], None).unwrap();
        assert!(compact.contains("Refused (ruled out): Bernays read Trotter"), "{compact}");
        let first = lib.text(&["strong", "strong-twin", "weak", "weak-twin"], &["centre"], Some(1)).unwrap();
        assert!(first.contains("Refused (no record found): Lewin to engineering of consent"), "{first}");
        let json = serde_json::to_value(&d).unwrap();
        assert!(json.to_string().contains("Refused (could be true): A tie to the CPI"), "{json}");
    }

    /// A refusal makes no stop: on a page that's there but isn't one, it's
    /// left open, naming the page.
    #[test]
    fn a_refused_line_on_a_page_that_isnt_a_stop_is_left_open() {
        let lib = Library::new("refused-elsewhere");
        lib.page("centre", "kind: claim\n", &[], "").page("elsewhere", "kind: claim\n", &[], "").report(&[serde_json::json!({"t":"refused","text":"A tie","sort":"ruled-out","id":"elsewhere"})]);
        // `delve runs RUN --debrief --stop 1` names the page (7.7a review),
        // and so does its OPEN row in the list (review 2).
        let list = lib.text(&[], &["centre"], None).unwrap();
        assert!(list.contains("OPEN  Refused (ruled out): A tie (about \"elsewhere\")"), "{list}");
        let one = lib.text(&[], &["centre"], Some(1)).unwrap();
        assert!(one.contains("Left open, about \"elsewhere\" [elsewhere], which isn't a stop in this run\nRefused (ruled out): A tie\n"), "{one}");
        let d = lib.debrief(&[], &["centre"]);
        assert!(d.stops.is_empty(), "{:?}", d.stops);
        assert_eq!(d.followups, [FollowUp { text: "Refused (ruled out): A tie".into(), about: Some(About { id: "elsewhere".into(), title: "elsewhere".into() }) }]);
    }

    /// Prints the debrief of every finished run in a scratch copy:
    /// `DELVE_DEBRIEF_LIB=/copy/of/library DELVE_DEBRIEF_RUNS=/copy/of/agents
    /// cargo test print_real_debriefs -- --ignored --nocapture`. Points each
    /// copied run's request.json at the copied library first (copies only:
    /// never the user's real folders).
    #[test]
    #[ignore]
    fn print_real_debriefs() {
        let (Some(lib), Some(runs)) = (std::env::var_os("DELVE_DEBRIEF_LIB"), std::env::var_os("DELVE_DEBRIEF_RUNS")) else { return };
        let (lib, runs) = (PathBuf::from(lib), PathBuf::from(runs));
        for entry in fs::read_dir(&runs).unwrap().flatten() {
            let path = entry.path().join("request.json");
            let Ok(text) = fs::read_to_string(&path) else { continue };
            let mut meta: serde_json::Value = serde_json::from_str(&text).unwrap();
            meta["research"] = serde_json::Value::String(lib.display().to_string());
            fs::write(&path, meta.to_string()).unwrap();
        }
        let graph = crate::graph::load(&lib);
        let mut agents = crate::agents::Agents::new(runs.clone(), lib.clone());
        agents.poll();
        for card in agents.history() {
            if card.mode == RunMode::Free {
                continue;
            }
            let d = debrief_in(&graph, &card, &runs.join(&card.id));
            println!("\n=== {} {} ({:?}): {}", card.id, card.mode.name(), card.state, card.request);
            println!("answer: {}", d.answer.lines().next().unwrap_or(""));
            for s in &d.stops {
                println!("  {:?}  {} [{}]\n      why: {}", s.grade, s.title, s.id, s.why.join("; "));
            }
        }
    }

    /// A run with strong, weak and follow-up stops, a fix and a follow-up
    /// about no page, as `delve runs RUN --debrief` prints it.
    fn text_run(name: &str) -> Library {
        let lib = Library::new(name);
        lib.page("centre", "kind: claim\n", &[], "")
            .page("strong", "kind: claim\nlabel: DOCUMENTED\n", &["Memo (1971) [primary] (read: full)", "Article"], "")
            .page("weak", "kind: claim\nlabel: agent: DISPUTED\n", &["A (read: abstract)", "B"], "")
            .page("open", "kind: question\nstate: open\n", &[], "")
            .report(&[
                serde_json::json!({"t":"page","id":"weak","note":"Only an abstract."}),
                serde_json::json!({"t":"read","id":"strong","source":2,"how":"summary"}),
                serde_json::json!({"t":"followup","text":"Find the full paper.","id":"weak"}),
                serde_json::json!({"t":"fix","id":"strong","note":"Its year is 1972, not 1971."}),
                serde_json::json!({"t":"followup","text":"Ask a librarian about the archive."}),
            ]);
        lib
    }

    #[test]
    fn the_debrief_in_few_lines() {
        let lib = text_run("compact");
        // The centre was there before: linking to it extends it.
        let text = lib.text(&["strong", "weak", "open"], &["strong", "centre"], None).unwrap();
        let want = "\
Run 1 (expand, done): Expand
Pages: made 3, extended 1.
3 stops: 1 strong, 0 weak, 2 follow up; 1 fix; 1 open follow-up
Stop 0 is the closing answer (12 characters): --stop 0 prints it.
1 label set by the agent, waiting for review.
FOLLOW UP
  2  weak    DISPUTED    1 abstract, 1 not said  +1 follow-up
  3  open    question    no sources
STRONG
  1  strong  DOCUMENTED  1 full, 1 summary
  4  FIX  strong: Its year is 1972, not 1971.
  5  OPEN  Ask a librarian about the archive.
--stop N prints one stop in full.
";
        assert_eq!(text, want);
        assert!(!text.contains("Found three."), "the answer isn't printed by default");
        // A long fix is cut to one line.
        assert_eq!(cut(&"word ".repeat(60), LINE_CUT).chars().count(), LINE_CUT);
    }

    #[test]
    fn one_stop_in_full() {
        let lib = text_run("stop");
        let text = |n| lib.text(&["strong", "weak", "open"], &[], Some(n));
        assert_eq!(text(0).unwrap(), "Stop 0 of 5: the closing answer\nFound three.\n");
        let weak = text(2).unwrap();
        for part in ["Stop 2 of 5: Follow up\nweak [weak]\n", "Label: agent: DISPUTED; read: 1 abstract, 1 not said\n", "  - agent says DISPUTED\n", "Agent's note: Only an abstract.\n", "Follow-ups:\n  - Find the full paper.\n", "Sources:\n  1. A (read: abstract)\n  2. B\n"] {
            assert!(weak.contains(part), "{part:?} in:\n{weak}");
        }
        assert!(text(4).unwrap().contains("Fix") && text(4).unwrap().contains("Its year is 1972"));
        assert!(text(5).unwrap().contains("Ask a librarian"));
        assert_eq!(text(6).unwrap_err(), "run 1 has stops 0 to 5, no stop 6");
        // An old run, no report.jsonl and nothing written: stop 0 only.
        let old = Library::new("stop-old");
        old.page("centre", "kind: claim\n", &[], "");
        let empty = old.text(&[], &[], None).unwrap();
        assert!(empty.starts_with("Run 1 (expand, done): Expand\nPages: made 0, extended 0.\n0 stops: 0 strong, 0 weak, 0 follow up; 0 fixes; 0 open follow-ups\n"), "{empty}");
        assert!(!empty.contains("--stop N"));
        assert!(old.text(&[], &[], Some(1)).unwrap_err().contains("only stop 0"));
    }

    #[test]
    fn source_lists_read_plainly() {
        assert_eq!(numbered(&[2], false), "source 2");
        assert_eq!(numbered(&[1, 3], false), "sources 1 and 3");
        assert_eq!(numbered(&[1, 2, 4], false), "sources 1, 2 and 4");
        // The debrief names every number; a link's row in page mode runs them.
        assert_eq!(numbered(&[1, 2, 3], false), "sources 1, 2 and 3");
        assert_eq!(numbered(&[1, 2, 3], true), "sources 1–3");
    }

    // ---- How a page connects (the user's picks, Nov 29 2026) ----

    /// A run from `centre` that made q (under the centre, jumping to `old`,
    /// a page that was there) and its children c1 (for) and c2 (against)
    /// and c3 (no stance); `kept` was under the centre before the run, and
    /// `video` came under q after it. `far` is four levels under the centre.
    fn connects_library(name: &str) -> (Library, RunLinks, Graph) {
        let lib = Library::new(name);
        lib.page("centre", "kind: topic\nchildren:\n  - kept\n  - q\n", &[], "")
            .page("kept", "kind: claim\n", &[], "")
            // Under the centre from its own file, which the run never wrote.
            .page("older", "kind: claim\nparents:\n  - centre\n", &[], "")
            .page("q", "kind: question\nstate: open\nfrom: agent\nchildren:\n  - c1 | for\n  - c2 | against\n  - c3\n  - video\njumps:\n  - old\n", &[], "")
            .page("c1", "kind: claim\nfrom: agent\n", &[], "")
            .page("c2", "kind: claim\nfrom: agent\n", &[], "")
            .page("c3", "kind: claim\nfrom: agent\nchildren:\n  - d1\n", &[], "")
            .page("d1", "kind: claim\nchildren:\n  - far\n", &[], "")
            .page("far", "kind: claim\n", &[], "")
            .page("old", "kind: claim\n", &[], "")
            .page("video", "kind: work\n", &[], "");
        let run = lib.dir.join("run");
        fs::create_dir_all(run.join("before")).unwrap();
        fs::create_dir_all(run.join("after")).unwrap();
        let copy = |side: &str, name: &str, text: &str| fs::write(run.join(side).join(name), text).unwrap();
        copy("before", "centre.md", "---\ntitle: centre\nchildren:\n  - kept\n---\n");
        copy("after", "centre.md", "---\ntitle: centre\nchildren:\n  - kept\n  - q\n---\n");
        copy("before", "q.md.new", "");
        copy("after", "q.md", "---\ntitle: q\nchildren:\n  - c1 | for\n  - c2 | against\n  - c3\njumps:\n  - old\n---\n");
        for c in ["c1", "c2", "c3"] {
            copy("before", &format!("{c}.md.new"), "");
            copy("after", &format!("{c}.md"), &format!("---\ntitle: {c}\nparents:\n  - q\n---\n"));
        }
        let card = lib.card(&["q", "c1", "c2", "c3"], &["centre"]);
        let links = RunLinks::read(&run, &card);
        let graph = crate::graph::load(&lib.dir);
        (lib, links, graph)
    }

    fn named(id: &str) -> String {
        format!("[[{id}]]")
    }

    #[test]
    fn the_links_this_run_made_are_lit_and_those_there_before_are_not() {
        let (_lib, links, graph) = connects_library("lit");
        let mut lit = connects(&graph, &links, "q", &[]).lit().into_iter().map(str::to_string).collect::<Vec<_>>();
        lit.sort();
        // Made by the run: under the centre, the jump to old, its three children.
        assert_eq!(lit, ["c1", "c2", "c3", "centre", "old"]);
        // Kept was under the centre before the run: not lit at the centre.
        let at_centre = connects(&graph, &links, "centre", &[]);
        assert!(!at_centre.lit().contains(&"kept"), "{at_centre:?}");
        assert!(at_centre.lit().contains(&"q"));
        // Video came under q after the run: not lit, said so.
        let q = connects(&graph, &links, "q", &[]);
        assert_eq!(q.ties.iter().find(|t| t.id == "video").map(|t| t.made), Some(Made::Since));
    }

    #[test]
    fn the_connects_line_says_new_and_the_page_was_there() {
        let (_lib, links, graph) = connects_library("words");
        let c1 = connects(&graph, &links, "c1", &[]).markdown(named);
        // "(new)" on a link this run made, to a page it made too.
        assert!(c1.contains("- Under [[q]] **(new)** · argues for it\n"), "{c1}");
        let q = connects(&graph, &links, "q", &[]).markdown(named);
        // To a page older than the run: "the page was there".
        assert!(q.contains("- Under [[centre]] **(new)**, the page was there\n"), "{q}");
        assert!(q.contains("- Jumps to [[old]] **(new)**, the page was there\n"), "{q}");
        // Not on a page the run made.
        assert!(!q.contains("[[c1]] **(new)**, the page was there"), "{q}");
        let centre = connects(&graph, &links, "centre", &[]).markdown(named);
        assert!(centre.contains("- Over [[kept]] (was there)\n"), "{centre}");
        // A link written only in a page the run never wrote: not the run's,
        // and its copies can't date it, so neither "was there" nor "since".
        assert!(centre.contains("- Over [[older]] (not this run's)\n"), "{centre}");
        assert!(centre.starts_with("**Connects** · (new): a link this run made\n\n"), "{centre}");
    }

    #[test]
    fn a_run_with_no_copies_tags_nothing_and_lights_nothing() {
        let (lib, _, graph) = connects_library("no-copies");
        fs::remove_dir_all(lib.dir.join("run/after")).unwrap();
        let links = RunLinks::read(&lib.dir.join("run"), &lib.card(&["q", "c1", "c2", "c3"], &["centre"]));
        let q = connects(&graph, &links, "q", &[]);
        assert!(q.lit().is_empty(), "{q:?}");
        let text = q.markdown(named);
        assert!(text.contains("kept no copies") && text.contains("- Under [[centre]]\n") && !text.contains("(was there)") && !text.contains("(new)"), "{text}");
    }

    #[test]
    fn the_stance_is_said_in_delves_words_and_never_for_it() {
        let (_lib, links, graph) = connects_library("stance");
        let q = connects(&graph, &links, "q", &[]).markdown(named);
        assert!(q.contains("- Over [[c1]] **(new)** · argues for it\n"), "{q}");
        assert!(q.contains("- Over [[c2]] **(new)** · argues against it\n"), "{q}");
        // No stance: nothing after the tag.
        assert!(q.contains("- Over [[c3]] **(new)**\n"), "{q}");
        for text in [q, connects(&graph, &links, "c1", &[]).markdown(named)] {
            assert!(!text.contains(", for it") && !text.contains("· for it") && !text.contains("· against it"), "{text}");
        }
        assert_eq!(stance_words(Stance::None), None);
    }

    #[test]
    fn many_children_are_counted_with_their_stances() {
        let (_lib, links, graph) = connects_library("many");
        let mut c = connects(&graph, &links, "q", &[]);
        // Five new children: counted, not named.
        for i in 0..2 {
            c.ties.push(Tie { side: Side::Over, id: format!("x{i}"), made: Made::New, page_was_there: false, stance: Stance::For });
        }
        let text = c.markdown(named);
        assert!(text.contains("- Over 5 children **(new)**: 3 argue for it, 1 argues against it\n"), "{text}");
        assert!(text.contains("- Over [[video]] (since the run)\n"), "{text}");
        // Any side past three: the ones not the run's are counted, its own named.
        for i in 0..5 {
            c.ties.push(Tie { side: Side::JumpedFrom, id: format!("j{i}"), made: Made::Other, page_was_there: true, stance: Stance::None });
        }
        let text = c.markdown(named);
        assert!(text.contains("- Jumped to from 5 pages (not this run's)\n") && !text.contains("[[j0]]"), "{text}");
        // Parents are never counted: their stance is this page's, so each is named.
        for i in 0..4 {
            c.ties.push(Tie { side: Side::Under, id: format!("p{i}"), made: Made::New, page_was_there: false, stance: Stance::For });
        }
        let text = c.markdown(named);
        assert!(!text.contains("- Under 4 pages") && !text.contains("- Under 5 pages"), "{text}");
        for i in 0..4 {
            assert!(text.contains(&format!("- Under [[p{i}]] **(new)** · argues for it\n")), "{text}");
        }
    }

    #[test]
    fn the_way_from_the_runs_centre() {
        let (_lib, links, graph) = connects_library("way");
        // Along the trail where the centre is on it.
        let trail: Vec<String> = ["library", "centre", "q"].iter().map(|s| s.to_string()).collect();
        let c1 = connects(&graph, &links, "c1", &trail);
        assert_eq!(c1.way, ["centre", "q", "c1"]);
        assert!(c1.markdown(named).contains("\n**From the run's centre:** [[centre]] › [[q]] › here · 2 steps\n"), "{}", c1.markdown(named));
        // Without a trail: up the parents.
        assert_eq!(connects(&graph, &links, "c1", &[]).way, ["centre", "q", "c1"]);
        let q = connects(&graph, &links, "q", &[]);
        assert!(q.markdown(named).contains("[[centre]] › here · 1 step\n"), "{}", q.markdown(named));
        // Three steps is within reach; four isn't.
        assert_eq!(connects(&graph, &links, "d1", &[]).way.len(), 4);
        assert!(connects(&graph, &links, "far", &[]).way.is_empty());
        assert!(!connects(&graph, &links, "far", &[]).markdown(named).contains("From the run's centre"));
        // The centre itself has no way.
        assert!(connects(&graph, &links, "centre", &[]).way.is_empty());
    }
}
