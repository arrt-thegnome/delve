//! Whether K, D, Q and Shift+K can act at the shown stop, and why not: one
//! answer for the keys and the bar's caps.

use super::*;

/// Why a decision can't be taken, and whether it's said as an error.
pub(super) type Refused = (String, bool);

impl Scene {
    /// The page a decision would act on, unless it changed since it was
    /// shown (then the next press, once it's been drawn again, acts).
    fn target(&self, key: &str) -> Result<String, Refused> {
        let id = self.stop_page().map_err(|why| (why, false))?;
        if self.target_changed(&id) {
            return Err((format!("Read it again, then {key}: it changed on disk · \"{}\"", self.page_title(&id)), true));
        }
        Ok(id)
    }

    /// The page K keeps, or why it can't: nothing of it waits, or only
    /// marks that can't be kept as they are.
    pub(super) fn can_keep(&self) -> Result<String, Refused> {
        let id = self.target("K")?;
        let rows = self.review_label_rows();
        if self.waits(&id, &rows) {
            return Ok(id);
        }
        let title = self.page_title(&id);
        Err(match self.held_on(&id, &rows) {
            Some(why) => (format!("Nothing to keep yet: {why} · \"{title}\""), true),
            None => (format!("\"{title}\" isn't waiting for review; nothing to keep"), false),
        })
    }

    /// The page D doubts, or why it can't.
    pub(super) fn can_doubt(&self) -> Result<String, Refused> {
        let id = self.target("D")?;
        self.doubt_for(&id)?;
        Ok(id)
    }

    pub(super) fn doubt_for(&self, id: &str) -> Result<(), Refused> {
        let Some(page) = self.graph.get(id) else { return Err((String::new(), false)) };
        if !page.what.takes_label() {
            return Err((format!("\"{}\" takes no label of its own (questions, hunches and positions don't): doubt the pages under it instead", self.page_title(id)), false));
        }
        if page.label == Label::Disputed && !page.label_by_agent {
            return Err((format!("\"{}\" is already DISPUTED, by you", self.page_title(id)), false));
        }
        Ok(())
    }

    /// The page Q adds to and the follow-up it makes a question of (the
    /// first not made yet), or why it can't.
    pub(super) fn can_question(&self) -> Result<(String, String), Refused> {
        let id = self.target("Q")?;
        let text = self.question_for(&id)?;
        Ok((id, text))
    }

    pub(super) fn question_for(&self, id: &str) -> Result<String, Refused> {
        let title = self.page_title(id);
        let Some(stop) = self.debrief.as_ref().and_then(|p| p.debrief.stops.iter().find(|s| s.id == id)) else { return Err((String::new(), false)) };
        if stop.followups.is_empty() {
            // A refusal is a link the run chose not to make: Q leaves it.
            let why = if stop.refused.is_empty() { format!("This stop has no follow-up to make a question of (\"{title}\")") } else { format!("\"{title}\" has only refused links here, no follow-up: Q makes nothing of a refusal") };
            return Err((why, false));
        }
        let children = self.graph.neighbours(id).children;
        let made = |text: &str| children.iter().any(|c| self.graph.get(&c.id).is_some_and(|p| p.title.trim().eq_ignore_ascii_case(text.trim())));
        match stop.followups.iter().find(|f| !made(f)) {
            Some(text) => Ok(text.clone()),
            None => Err((format!("Each follow-up here is already a question under \"{title}\""), false)),
        }
    }

    /// Whether keep, doubt and question can act here: (keep, doubt,
    /// question). For tests: the bar asks each itself, for its reason.
    #[cfg(test)]
    pub(in crate::scene) fn debrief_can(&self) -> (bool, bool, bool) {
        (self.can_keep().is_ok(), self.can_doubt().is_ok(), self.can_question().is_ok())
    }

    /// Why the bar's K, D, Q or Shift+K can't act here, in words; None when
    /// it can (and for every other key).
    pub(in crate::scene) fn decision_refused(&self, key: &str) -> Option<String> {
        match key {
            "K" => self.can_keep().err().map(|(why, _)| why),
            "D" => self.can_doubt().err().map(|(why, _)| why),
            "Q" => self.can_question().err().map(|(why, _)| why),
            "Shift+K" => self.can_keep_all().err(),
            _ => None,
        }
    }

    /// What Shift+K keeps and leaves, or why it keeps nothing.
    pub(in crate::scene) fn can_keep_all(&self) -> Result<KeepAll, String> {
        if let Some(why) = self.covered_refused() {
            return Err(why);
        }
        let plan = self.keep_all_plan();
        if !plan.keep.is_empty() {
            return Ok(plan);
        }
        Err(if plan.left.is_empty() { "Nothing from this run waits for review; nothing to keep".to_string() } else { format!("Nothing for keep strong: {}, each yours to keep with K", plan.left_words()) })
    }

    /// Says why a decision was refused. A page refused for a change counts
    /// as read again once it's drawn.
    pub(super) fn refuse(&mut self, (why, error): Refused) {
        self.target_again();
        self.say(why, error);
    }
}
