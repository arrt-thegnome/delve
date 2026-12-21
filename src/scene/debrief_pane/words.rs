//! A stop's words, as Markdown in the order the reader has them: why Delve
//! graded the page so and what Keep would confirm, the page and its
//! sources, the agent's note, and how it connects.

use super::*;

/// A part of the reader's column, by how it's set (`article.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// Delve's grade, why, and how the sources were read.
    Judgment,
    /// The page's own text.
    Page,
    Sources,
    /// The agent's note and all after it.
    Rest,
    /// The answer, a fix, what's left open, or a page that's gone.
    Stop,
    /// One proposed correction on the progress screen, by stop number.
    Fix(usize),
}

impl Scene {
    /// Only fall back to the run's recorded title when the page is gone.
    fn current_title<'a>(&'a self, id: &str, recorded: &'a str) -> &'a str {
        self.graph.get(id).map_or(recorded, |page| page.title.as_str())
    }

    pub(super) fn stop_title(&self, stop: &crate::debrief::Stop) -> String {
        self.title_words(self.current_title(&stop.id, &stop.title))
    }

    pub(super) fn fix_title(&self, fix: &crate::debrief::Fix) -> String {
        self.title_words(self.current_title(&fix.id, &fix.title))
    }

    pub(super) fn about_title(&self, followup: &crate::debrief::FollowUp) -> String {
        match &followup.about {
            Some(a) => format!("about {}", self.title_words(self.current_title(&a.id, &a.title))),
            None => followup.about_title(),
        }
    }

    /// The shown stop's words, as Markdown, for the tests.
    #[cfg(test)]
    pub(in crate::scene) fn stop_markdown(&self, pane: &Pane) -> String {
        self.stop_parts(pane, false).into_iter().map(|(_, text)| text).collect::<Vec<_>>().join("\n")
    }

    /// A title (or a line the run left open) as its words alone, where it's
    /// drawn as plain text: no emphasis, code or link marks.
    pub(super) fn title_words(&self, title: &str) -> String {
        let words = crate::text::plain_words(&crate::wiki::page_links_as_words(&self.graph, title.trim()));
        words.replace("[[", "").replace("]]", "")
    }

    /// Link by title where it names the right page, otherwise by id.
    /// Off the map, show its recorded name and "gone".
    pub(super) fn stop_link(&self, id: &str, fallback: &str) -> String {
        match self.graph.get(id) {
            Some(p) => format!("[[{}]]", crate::wiki::name_for(&self.graph, id, &p.title)),
            None => format!("\"{fallback}\" (gone from the map)"),
        }
    }

    /// A page stop's stop and page, while the page is on the map.
    pub(super) fn stop_page_of<'a>(&'a self, pane: &'a Pane) -> Option<(&'a crate::debrief::Stop, &'a crate::graph::Thought)> {
        let Stop::Page(i) = pane.stop() else { return None };
        let stop = pane.debrief.stops.get(i)?;
        Some((stop, self.graph.get(&stop.id)?))
    }

    /// How each of the page's sources was read: as the grade took it, or
    /// (a stop built by hand, or the sources changed since) from the lines.
    fn reads_of(stop: &crate::debrief::Stop, page: &crate::graph::Thought) -> Vec<Option<crate::report::How>> {
        if stop.reads.len() == page.sources.len() {
            stop.reads.clone()
        } else {
            crate::debrief::source_reads(page, &[])
        }
    }

    /// The page's own text, or that it has none.
    fn page_text(page: &crate::graph::Thought) -> String {
        let body = page.body.trim();
        if body.is_empty() { "_This page has no text yet · Ctrl+E writes it_\n".to_string() } else { format!("{body}\n") }
    }

    /// Its sources numbered, each with how it was read. Empty with none.
    fn sources_text(reads: &[Option<crate::report::How>], page: &crate::graph::Thought) -> String {
        if page.sources.is_empty() {
            return String::new();
        }
        let mut text = String::from("**Sources**\n\n");
        for (i, line) in page.sources.iter().enumerate() {
            let line = line.trim();
            let tail = match (crate::report::said_level(line), reads.get(i).copied().flatten()) {
                (Some(_), _) => String::new(),
                (None, Some(how)) => format!(" (read: {})", how.word()),
                (None, None) => " (read: not said)".to_string(),
            };
            text.push_str(&format!("{}. {line}{tail}\n", i + 1));
        }
        text
    }

    /// The agent's note, the follow-ups and the refused lines, as Markdown.
    /// Refusals get their own heading: Q never makes one a page.
    fn note_markdown(stop: &crate::debrief::Stop) -> String {
        let mut text = String::from("**The agent's note**\n\n");
        text.push_str(stop.note.as_deref().map(str::trim).filter(|n| !n.is_empty()).unwrap_or("It left no note on this page."));
        text.push('\n');
        if !stop.followups.is_empty() {
            text.push_str("\n**Follow up** (Q makes one a question under it)\n\n");
            for f in &stop.followups {
                text.push_str(&format!("- {f}\n"));
            }
        }
        if !stop.refused.is_empty() {
            text.push_str("\n**Refused** (links the run didn't make, for want of a source)\n\n");
            for r in &stop.refused {
                text.push_str(&format!("- {r}\n"));
            }
        }
        text
    }

    /// How the sources were read: "2 sources · read: full, abstract".
    fn coverage(reads: &[Option<crate::report::How>]) -> String {
        use crate::report::How;
        match reads.len() {
            0 => "No sources".to_string(),
            // Up to three, each in turn; more, counted by how far read.
            n if n <= 3 => {
                let words: Vec<&str> = reads.iter().map(|h| h.map_or("not said", How::word)).collect();
                format!("{n} source{} · read: {}", if n == 1 { "" } else { "s" }, words.join(", "))
            }
            n => {
                let counts: Vec<String> = How::COUNTED
                    .iter()
                    .filter_map(|level| {
                        let k = reads.iter().filter(|h| *h == level).count();
                        (k > 0).then(|| format!("{k} {}", level.map_or("not said", How::word)))
                    })
                    .collect();
                format!("{n} sources · read: {}", counts.join(", "))
            }
        }
    }

    /// The grade and why, in one line.
    fn grade_line(stop: &crate::debrief::Stop) -> String {
        let why = if stop.why.is_empty() { "no reasons were given".to_string() } else { stop.why.iter().map(|w| w.trim().trim_end_matches('.')).collect::<Vec<_>>().join("; ") };
        format!("**{}** · Why Delve graded it so: {why}.\n", title_case(grade_word(stop.grade)))
    }

    /// Delve's judgment of the page, apart from the label the agent
    /// proposes: the grade and why, how its sources were read, and each
    /// link label Keep would confirm or has to leave.
    fn judgment(&self, stop: &crate::debrief::Stop, page: &crate::graph::Thought, scope: &super::scope::Scope) -> String {
        let mut text = format!("{}\n{}\n", Self::grade_line(stop), Self::coverage(&Self::reads_of(stop, page)));
        let named = |label: Label, id: &str| format!("{} with {}", label.word(), self.stop_link(id, id));
        if !scope.links.is_empty() {
            let links: Vec<String> = scope.links.iter().map(|(l, id)| named(*l, id)).collect();
            let also = if scope.accepts || scope.own.is_some() { " also" } else { "" };
            text.push_str(&format!("\nKeep{also} confirms: {}\n", links.join(" · ")));
        }
        if !scope.held.is_empty() {
            let held: Vec<String> = scope.held.iter().map(|(l, id, why)| format!("{} ({why})", named(*l, id))).collect();
            text.push_str(&format!("\nStays waiting: {}\n", held.join(" · ")));
        }
        text
    }

    /// How the page connects, with the way from the run's centre, and what
    /// its grade means.
    fn connects_text(&self, pane: &Pane, stop: &crate::debrief::Stop) -> String {
        let trail = if stop.id == self.focus { self.path.clone() } else { Vec::new() };
        let connects = crate::debrief::connects(&self.graph, &pane.debrief.links, &stop.id, &trail);
        let mut text = connects.markdown(|id| self.stop_link(id, id));
        text.push_str(&format!("\n**{} means:** {}.\n", title_case(grade_word(stop.grade)), grade_means(stop.grade)));
        text
    }

    /// The shown stop's words, part by part. At a page stop with its page
    /// on the map: the judgment, the page, its sources, then the rest;
    /// `text_first` puts the page before the judgment, for one that changed
    /// and is to be read again. In a preview, the page previewed alone.
    pub(super) fn stop_parts(&self, pane: &Pane, text_first: bool) -> Vec<(Part, String)> {
        if self.previewing().is_some() {
            let page = self.thought();
            return vec![(Part::Page, Self::page_text(page)), (Part::Sources, Self::sources_text(&crate::debrief::source_reads(page, &[]), page))];
        }
        if pane.ended {
            return self.end_parts(pane);
        }
        if let Some((stop, page)) = self.stop_page_of(pane) {
            let scope = self.keep_scope(&stop.id);
            let mut rest = format!("{}\n{}", Self::note_markdown(stop), self.connects_text(pane, stop));
            // (A short window's bar has room for Keep's line alone.)
            if !super::choices::bar_says_all(self.layout.size.1) {
                rest.push_str("\n**The other choices**\n\n");
                for line in self.other_choices(page, &scope) {
                    rest.push_str(&format!("- {line}\n"));
                }
            }
            let mut parts = vec![(Part::Judgment, self.judgment(stop, page, &scope)), (Part::Page, Self::page_text(page)), (Part::Sources, Self::sources_text(&Self::reads_of(stop, page), page)), (Part::Rest, rest)];
            if text_first {
                parts[..3].rotate_left(1);
            }
            return parts;
        }
        let link = |id: &str, fallback: &str| self.stop_link(id, fallback);
        let text = match pane.stop() {
            Stop::Answer => {
                let mut text = match &pane.card.state {
                    State::Failed(why) => why.trim().to_string(),
                    _ => pane.debrief.answer.trim().to_string(),
                };
                if text.is_empty() {
                    text = "It said nothing at the end.".into();
                }
                let pages: Vec<String> = pane.card.thoughts().iter().filter_map(|id| self.graph.get(id)).map(|p| link(&p.id, &p.title)).collect();
                if !pages.is_empty() {
                    let more = pages.len().saturating_sub(PAGES_SHOWN);
                    let mut list = pages.into_iter().take(PAGES_SHOWN).collect::<Vec<_>>().join(" · ");
                    if more > 0 {
                        list.push_str(&format!(" · and {more} more"));
                    }
                    text.push_str(&format!("\n\n**Pages it wrote:** {list}"));
                }
                let n = pane.stops().len() - 1;
                if n > 0 {
                    text.push_str(&format!("\n\n**Next:** → steps through its {n} stop{}.", if n == 1 { "" } else { "s" }));
                }
                text
            }
            // Its page is gone from the map (archived or put back): the
            // gone line, the grade and why, the note and follow-ups.
            Stop::Page(i) => {
                let stop = &pane.debrief.stops[i];
                format!("**Now:** \"{}\" is gone from the map (archived or put back).\n\n{}\n{}", stop.title, Self::grade_line(stop), Self::note_markdown(stop))
            }
            Stop::Fix(i) => {
                let fix = &pane.debrief.fixes[i];
                format!("**Proposed fix (you make it)**\n\n{}\n\nIt's about {}. The agent didn't change it; Ctrl+E writes the page.", fix.note.trim(), link(&fix.id, &fix.title))
            }
            Stop::Open(i) => {
                let f = &pane.debrief.followups[i];
                let about = match &f.about {
                    Some(a) => format!("It's about {}, which isn't a stop in this run.", link(&a.id, &a.title)),
                    None => "No page is named for this: it's a check to make by hand.".into(),
                };
                format!("**Left open**\n\n{}\n\n{about}", f.text.trim())
            }
        };
        vec![(Part::Stop, text)]
    }
}
