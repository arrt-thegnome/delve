//! The scene for the command line: `delve show`'s plain-text report of the
//! focus (`describe`), and `shot --demo`'s made-up page-format marks
//! (`demo`). Nothing here is written.

use super::*;

impl Scene {
    /// `delve shot --demo`: sets the new page format's marks on `focus` and
    /// its neighbours in memory (nothing is written), so the window side can
    /// be seen before the folder carries them. The focus becomes `what`
    /// (a claim unless it's a question); its children step through the kinds
    /// and stances; its first parent and one child are influence links; one
    /// label on the centre and one on a link are an agent's; every page gets
    /// a subject.
    pub fn demo(&mut self, focus: &str, what: Option<What>, long: bool) {
        const SUBJECTS: [&str; 6] = ["history", "science", "philosophy", "religion", "politics", "technology"];
        for thought in self.graph.thoughts.values_mut() {
            let at = thought.id.bytes().map(usize::from).sum::<usize>() % SUBJECTS.len();
            thought.subjects = vec![SUBJECTS[at].to_string()];
            thought.own_subjects = thought.subjects.clone();
        }
        let n = self.graph.neighbours(focus);
        let kinds = [What::Claim, What::Hunch, What::Position, What::Work, What::Claim, What::Thing, What::Claim, What::Thing];
        let stances = [Stance::For, Stance::Against, Stance::None, Stance::For, Stance::For, Stance::Against, Stance::None, Stance::For];
        for (i, child) in n.children.iter().enumerate() {
            let Some(thought) = self.graph.thoughts.get_mut(&child.id) else { continue };
            thought.subjects = vec![if i % 2 == 0 { "religion" } else { "history" }.to_string()];
            if thought.question.is_none() {
                thought.what = kinds[i % kinds.len()];
            }
            if thought.what == What::Hunch {
                thought.label = Label::None;
            }
            if thought.what == What::Work {
                thought.work = Some(graph::Work { format: "book".into(), by: "Steve J. Heims".into(), link: "https://mitpress.mit.edu/".into(), ..graph::Work::default() });
            }
            if i == 4 {
                thought.proposed = true;
                thought.model = Some("claude/claude-opus-5-5".into());
            }
            thought.label_by_agent = i == 6 && thought.label != Label::None;
            thought.label_model = thought.label_by_agent.then(|| "claude/claude-sonnet-5-5".into());
            for link in self.graph.links.iter_mut().filter(|l| l.kind == LinkKind::Child && l.from == focus && l.to == child.id) {
                link.stance = stances[i % stances.len()];
                link.influence = i == 5;
                link.label_by_agent = (i == 0 || i == 3) && link.label != Label::None;
                link.label_model = (i == 0 && link.label_by_agent).then(|| "claude/claude-opus-5-5".into());
            }
        }
        if let Some(parent) = n.parents.first() {
            for link in self.graph.links.iter_mut().filter(|l| l.kind == LinkKind::Child && l.from == parent.id && l.to == focus) {
                link.influence = true;
            }
        }
        if let Some(thought) = self.graph.thoughts.get_mut(focus) {
            thought.subjects = vec!["religion".to_string()];
            thought.what = what.unwrap_or(if thought.question.is_some() { What::Question } else { What::Claim });
            if thought.what != What::Question {
                thought.question = None;
            } else if thought.question.is_none() {
                thought.question = Some(Question::Open);
            }
            thought.long = long;
            match thought.what {
                What::Hunch | What::Position | What::Question => thought.label = Label::None,
                What::Work => thought.work = Some(graph::Work { format: "book".into(), by: "Steve J. Heims".into(), link: "https://mitpress.mit.edu/".into(), ..graph::Work::default() }),
                _ => {}
            }
            thought.label_by_agent = thought.label != Label::None;
            thought.label_model = thought.label_by_agent.then(|| "claude/claude-opus-5-5".into());
        }
        // The review list is built at load; list the marks set here too.
        self.graph.refresh_review();
        self.relayout();
    }

    /// Plain-text report of the focused thought, for `delve show`.
    pub fn describe(&self) -> String {
        let thought = self.thought();
        let mut out = format!("{} ({})", thought.title, thought.id);
        if let Some(question) = thought.question {
            out.push_str(&format!(" [{} question]", question.word()));
        }
        out.push('\n');
        // Every page, folded on the map or not (`fold.rs`).
        let mut all = self.graph.neighbours(&self.focus);
        all.children.sort_by_key(|n| stance_rank(n.stance));
        for group in Group::ALL {
            let list = match group {
                Group::Parents => &all.parents,
                Group::Jumps => &all.jumps,
                Group::Children => &all.children,
                Group::Siblings => &all.siblings,
            };
            if list.is_empty() {
                continue;
            }
            out.push_str(&format!("  {}:\n", group.name().to_lowercase()));
            for n in list {
                let title = self.graph.get(&n.id).map(|t| t.title.as_str()).unwrap_or("?");
                let label = if n.label == Label::None { String::new() } else { format!(" [{} {}]", n.label.word(), n.sources) };
                let asks = match self.graph.get(&n.id).and_then(|t| t.question) {
                    Some(question) => format!(" [{} question]", question.word()),
                    None => String::new(),
                };
                out.push_str(&format!("    {} ({}){}{}\n", title, n.id, label, asks));
            }
        }
        out
    }
}
