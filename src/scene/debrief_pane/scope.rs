//! The decision bar's words: what's asked at a stop, and exactly what Keep,
//! Doubt and Question would do there, or why one can't. Each choice's
//! eligibility is `can.rs`'s, the keys' own answer.

use super::*;
use crate::graph::What;

/// How many link labels the bar names before it counts the rest (the
/// reader lists them all).
const LINKS_NAMED: usize = 3;

/// The question over the buttons, and a line for each choice. One line
/// alone: nothing is decided here, and this is why.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Asked {
    pub prompt: String,
    pub keep: String,
    /// Doubt's and Question's lines.
    pub rest: Vec<String>,
}

/// The labels K would confirm at a page stop, and those it leaves.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Scope {
    /// It takes "from an agent" off the page.
    pub accepts: bool,
    /// The page's own label, when it's the agent's.
    pub own: Option<Label>,
    /// Each link label it confirms: the label and the other page's id.
    pub links: Vec<(Label, String)>,
    /// Each it can't, and why.
    pub held: Vec<(Label, String, String)>,
    /// A merge proposal waits on the page (Keep doesn't settle it).
    pub merge: bool,
}

pub(super) fn s(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

impl Scene {
    /// What K writes for page `id`, by `keep_page`'s own rows.
    pub(super) fn keep_scope(&self, id: &str) -> Scope {
        let mut scope = Scope { accepts: self.graph.get(id).is_some_and(|p| p.proposed), ..Scope::default() };
        for row in self.review_label_rows().iter().filter(|r| r.page == id || r.other.as_deref() == Some(id)) {
            if row.merge {
                scope.merge = true;
                continue;
            }
            let Some(other) = row.other.as_deref() else {
                scope.own = Some(row.label);
                continue;
            };
            let end = if row.page == id { other } else { &row.page }.to_string();
            match self.graph.held(&row.page, row.other.as_deref()) {
                Some(why) => scope.held.push((row.label, end, why)),
                None => scope.links.push((row.label, end)),
            }
        }
        scope
    }

    pub(super) fn page_title(&self, id: &str) -> String {
        self.graph.get(id).map_or_else(|| id.to_string(), |p| self.title_words(&p.title))
    }

    /// The bar's words at the stop shown.
    pub(super) fn asked_here(&self) -> Asked {
        let alone = |prompt: &str, why: String| Asked { prompt: prompt.into(), keep: why, rest: Vec::new() };
        if let Some(why) = self.covered_refused() {
            return alone("Decisions wait", why);
        }
        let Some(pane) = self.debrief.as_ref() else { return alone("", String::new()) };
        if pane.ended {
            return self.end_asked();
        }
        let id = match self.stop_page() {
            Ok(id) => id,
            Err(why) => {
                let prompt = match pane.stop() {
                    Stop::Answer => "What the run found",
                    Stop::Fix(_) => "A fix for you to make",
                    Stop::Open(_) => "Left open for you",
                    Stop::Page(_) => "This page is gone",
                };
                return alone(prompt, why);
            }
        };
        let keep = self.can_keep();
        if self.target_changed(&id) {
            return alone("It changed on disk: read it again", keep.err().map(|(why, _)| why).unwrap_or_default());
        }
        let Some(page) = self.graph.get(&id) else { return alone("This page is gone", String::new()) };
        let question = page.what == What::Question;
        let scope = self.keep_scope(&id);
        let prompt = if keep.is_ok() {
            match scope.own {
                Some(Label::Documented) => "Does the evidence support DOCUMENTED?".to_string(),
                Some(label) => format!("Do you agree that it's {}?", label.word()),
                None if scope.accepts && page.question == Some(crate::graph::Question::Answered) => "Keep this answered question?".into(),
                None if scope.accepts && question => "Keep this open question?".into(),
                None if scope.accepts && page.label == Label::None && page.what.takes_label() => "Keep this page without a label?".into(),
                None if scope.accepts => "Keep this page?".into(),
                None if scope.links.is_empty() => "Is this one page or two?".into(),
                None => "Do its link labels hold?".into(),
            }
        } else {
            let at = match pane.stop() {
                Stop::Page(i) => self.handled().get(i).copied().flatten(),
                _ => None,
            };
            match at {
                Some(Handled::Doubted) => "You doubted this",
                Some(Handled::Questioned) => "You asked for more evidence",
                Some(_) => "You kept this",
                None => "Nothing here can be kept yet",
            }
            .into()
        };
        let keep = match keep {
            Ok(_) => scope.words(question, |id| self.page_title(id)),
            Err((why, _)) => format!("Keep: {why}"),
        };
        Asked { prompt, keep, rest: self.other_choices(page, &scope) }
    }

    /// Short readers lay out these explanations before the first line of
    /// the changed page is drawn. Only the controls need to wait for it.
    pub(super) fn other_choices(&self, page: &crate::graph::Thought, scope: &Scope) -> Vec<String> {
        let doubt = match self.doubt_for(&page.id) {
            Ok(_) => {
                let action = if page.label == Label::None { "labels it" } else { "makes its label" };
                let waiting = if scope.links.is_empty() && scope.held.is_empty() { "" } else { ". Its link labels still wait" };
                format!("Doubt {action} DISPUTED, yours{waiting}")
            }
            Err((why, _)) => format!("Doubt: {why}"),
        };
        let question = match self.question_for(&page.id) {
            Ok(text) => format!("Question adds \"{}\" as an open question under it", self.title_words(&text)),
            Err((why, _)) => format!("Question: {why}"),
        };
        vec![doubt, question]
    }
}

impl Scope {
    /// Keep in a sentence: the page, its label, its links' (a few by name),
    /// and what it leaves.
    fn words(&self, question: bool, title: impl Fn(&str) -> String) -> String {
        let own = self.own.map(|l| format!("its {} label", l.word()));
        let links = (!self.links.is_empty()).then(|| format!("{} link label{}", self.links.len(), s(self.links.len())));
        let labels = [own, links].into_iter().flatten().collect::<Vec<_>>().join(" and ");
        let mut text = match (self.accepts, labels.is_empty()) {
            (true, true) => format!("Keep makes this {} yours", if question { "question" } else { "page" }),
            (true, false) => format!("Keep makes this {} yours and confirms {labels}", if question { "question" } else { "page" }),
            (false, true) => "Keep confirms no label here".into(),
            (false, false) => format!("Keep confirms {labels}"),
        };
        // What it leaves goes before the names: long titles are cut at the
        // line's end.
        if !self.held.is_empty() {
            let n = self.held.len();
            text.push_str(&format!(" · {n} link label{} stay{} waiting", s(n), if n == 1 { "s" } else { "" }));
        }
        if self.merge {
            text.push_str(" · a merge waits in Ctrl+R");
        }
        if !self.links.is_empty() {
            let named: Vec<String> = self.links.iter().take(LINKS_NAMED).map(|(l, id)| format!("{} with \"{}\"", l.word(), title(id))).collect();
            let more = self.links.len().saturating_sub(LINKS_NAMED);
            let after = if self.held.is_empty() && !self.merge { ":" } else { " · It confirms" };
            text.push_str(&format!("{after} {}", named.join(", ")));
            if more > 0 {
                text.push_str(&format!(" and {more} more"));
            }
        }
        text
    }
}
