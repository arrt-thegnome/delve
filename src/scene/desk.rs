//! The side panel's "This link" (the desk): the selected link's label and
//! stance, as switches. Moved out of `draw.rs` (step 7.5b) so it has room.

use super::*;
use super::draw::{label_ink, LOOK_SAY};

/// This link on a crux link, and what its label and stance keys say there.
pub(super) const CRUX_LINE: &str = "Crux: it splits the question, so no label or stance.";

impl Scene {
    /// "This link": the selected link's label and stance, as switches.
    pub(super) fn desk_quads(&mut self, gpu: &Gpu, r: Rect) -> Vec<Quad> {
        // LIKE THIS's chosen row with no card: where it is (`like_this`).
        if let Some((title, score, rest)) = self.like_desk_words() {
            return self.like_desk_quads(gpu, r, &title, &score, &rest);
        }
        let t = self.theme.clone();
        let mut quads = self.look().desk(&self.ctx(), r);
        let (x, mut y) = (r.x + 20.0, r.y + 12.0);
        match self.selection {
            // (The fold of agent pages has no link: below, what it is.)
            Selection::Cell(group, index) if group != Group::Siblings && !self.fold_selected() => {
                let Some(n) = self.list(group).get(index).cloned() else { return quads };
                let title = self.graph.get(&n.id).map(|p| p.title.clone()).unwrap_or_default();
                let role = match group {
                    Group::Parents => "PARENT",
                    Group::Jumps => "JUMP",
                    _ => "CHILD",
                };
                let words = format!("{} · {}", self.heading_label(&format!("THIS LINK · {role}")), self.label_title(&title));
                let (tag, _) = self.fitted(gpu, &words, self.label_face(LOOK_TAG), r.w - 40.0);
                self.put(&mut quads, &tag, x, y, self.label_colour(), 1.0);
                y += 22.0;
                if n.crux {
                    // A crux (7.6b-3b) takes no label and no stance: one
                    // line in the switches' place, then the hint's row.
                    let (said, look) = self.desk_line(CRUX_LINE, r.w - 40.0);
                    let said = self.text(gpu, &said, look);
                    self.put(&mut quads, &said, x, y + 4.0, t.ink2, 1.0);
                    let shown = self.desk_crux_hint(gpu, &n, group, r.w - 40.0);
                    self.put(&mut quads, &shown, x, (y + 60.0).min(r.bottom() - shown.h - 6.0), t.ink2, 1.0);
                    return quads;
                }
                let mut bx = x;
                for label in [Label::Documented, Label::Disputed, Label::False, Label::None] {
                    let lit = n.label == label;
                    let word = if lit && n.label_by_agent && label != Label::None { format!("{} (AGENT)", label.word()) } else { label.word().to_string() };
                    let word = if label == Label::None { "NO LABEL".to_string() } else { word };
                    let b = self.word_button(gpu, &mut quads, &word, bx, y, lit, if n.label_by_agent && lit { t.agent } else if label == Label::None { t.ink } else { label_ink(&t, label) });
                    self.button(b, Button::Label(label));
                    bx = b.right() + 6.0;
                }
                y += 30.0;
                let tie = tie_line(&n, group);
                if let Some(line) = &tie {
                    // A tie or a person's link (step 7.5b): it takes no
                    // stance, so its line takes the stance row, one line:
                    // at 14 px, else 13 or 12 if that fits it whole, else
                    // cut at a word at 12. The desk is a fixed height
                    // (`DESK_H`): the hint keeps its own row below (reviews
                    // of 7.5b).
                    let (said, look) = self.desk_line(line, r.w - 40.0);
                    let said = self.text(gpu, &said, look);
                    self.put(&mut quads, &said, x, y + 4.0, t.ink2, 1.0);
                } else if group == Group::Children {
                    let mut bx = x;
                    for (stance, word) in [(Stance::For, "FOR"), (Stance::None, "NO STANCE"), (Stance::Against, "AGAINST")] {
                        let b = self.word_button(gpu, &mut quads, word, bx, y, n.stance == stance, t.ink_bright);
                        self.button(b, Button::Stance(stance));
                        bx = b.right() + 6.0;
                    }
                }
                y += 30.0;
                let shown = self.desk_hint(gpu, &n, tie.is_some(), r.w - 40.0);
                self.put(&mut quads, &shown, x, (y).min(r.bottom() - shown.h - 6.0), t.ink2, 1.0);
            }
            _ => {
                let words = self.heading_label("THIS LINK");
                let tag = self.text(gpu, &words, self.label_face(LOOK_TAG));
                self.put(&mut quads, &tag, x, y, self.label_colour(), 1.0);
                y += 22.0;
                if self.fold_selected() {
                    // (Wrapped: two lines where the panel is narrow.)
                    let lines = self.text.wrap("Agent pages, not accepted yet: Enter shows them here, A shows them everywhere.", self.px(LOOK_SAY), (r.w - 40.0) * self.scale, 2);
                    for line in lines {
                        let shown = self.text(gpu, &line, LOOK_SAY);
                        self.put(&mut quads, &shown, x, y, t.ink2, 1.0);
                        y += shown.h + 2.0;
                    }
                } else {
                    let (shown, _) = self.fitted(gpu, "Select a cell (arrows) to set its link.", LOOK_SAY, r.w - 40.0);
                    self.put(&mut quads, &shown, x, y, t.ink2, 1.0);
                }
            }
        }
        quads
    }

    /// This link's key hint, fitted to `max`: an agent's label says how to
    /// accept it; a tie, served or authored link takes no stance, so its
    /// hint leaves out Ctrl+;.
    pub(super) fn desk_hint(&mut self, gpu: &Gpu, n: &Neighbour, tie: bool, max: f32) -> Shown {
        let hint = match (n.label_by_agent, tie) {
            (true, _) => "Ctrl+Enter accepts the agent's label · Ctrl+L sets one",
            (false, true) => "Ctrl+L label · Del unlinks",
            (false, false) => "Ctrl+L label · Ctrl+; stance · Del unlinks",
        };
        self.fitted(gpu, hint, LOOK_SAY, max).0
    }

    /// A crux link's hint: where its crux is an agent's, how to accept it
    /// (Ctrl+Enter on the crux: selected, or the centre, which Esc selects).
    fn desk_crux_hint(&mut self, gpu: &Gpu, n: &Neighbour, group: Group, max: f32) -> Shown {
        let crux = if group == Group::Parents { self.focus.clone() } else { n.id.clone() };
        let waiting = self.graph.get(&crux).is_some_and(|p| p.proposed);
        let hint = match (waiting, group == Group::Parents) {
            (true, false) => "Ctrl+Enter accepts the agent's crux · Del unlinks",
            (true, true) => "Esc, then Ctrl+Enter accepts the crux · Del unlinks",
            (false, _) => "Del unlinks",
        };
        self.fitted(gpu, hint, LOOK_SAY, max).0
    }

    /// This link's tie line and the look to draw it in: whole at the
    /// panel's 14 px, or at 13 or 12 px (never under 12); past that, cut at
    /// a word at 12.
    pub(super) fn desk_line(&mut self, text: &str, max: f32) -> (String, Look) {
        for size in [14.0, 13.0, 12.0] {
            let look = Look::read(size);
            if self.text.measure(text, self.px(look)) <= max * self.scale {
                return (text.to_string(), look);
            }
        }
        let look = Look::read(12.0);
        (self.word_cut(text, look, max), look)
    }

    /// `text` on one line of `max` logical pixels: whole if it fits, else
    /// cut at a word, with "…".
    pub(super) fn word_cut(&mut self, text: &str, look: Look, max: f32) -> String {
        let physical = self.px(look);
        let room = max * self.scale;
        if self.text.measure(text, physical) <= room {
            return text.to_string();
        }
        let words: Vec<&str> = text.split(' ').collect();
        (1..words.len()).rev().map(|n| format!("{}…", words[..n].join(" ").trim_end_matches(" ·"))).find(|cut| self.text.measure(cut, physical) <= room).unwrap_or_else(|| "…".to_string())
    }
}

/// This link's line for a tie, `served` or `authored` (step 7.5b), worded
/// from the page you're on as `navigator`'s `neighbour_line` is: `served
/// this · 1917–1919 · as director` on the group's page, `this served it ·
/// …` on the person's; `authored this` / `this authored it`; `funds this ·
/// 1973–`; a contact jump's `taught this · 1904–1909`, `this taught them`,
/// `worked with this`, `related to this` (step 7.5e). None on any other
/// link.
pub(super) fn tie_line(n: &Neighbour, group: Group) -> Option<String> {
    // A contact jump (step 7.5e): `taught this · 1904–1909` on the
    // student's page, `this taught them · …` on the teacher's.
    if let Some(contact) = n.contact.filter(|_| group == Group::Jumps) {
        let mut parts = vec![contact.said(n.contact_theirs).to_string()];
        parts.extend(n.when.clone());
        return Some(parts.join(" · "));
    }
    let word = match (n.funds, n.steers, n.served, n.authored) {
        (true, true, ..) => "funds and steers",
        (true, false, ..) => "funds",
        (false, true, ..) => "steers",
        (_, _, true, _) => "served",
        (_, _, _, true) => "authored",
        _ => return None,
    };
    // The selected cell is the parent: it acts, except that the person
    // (the child) served the group.
    let selected_acts = (group == Group::Parents) != (word == "served");
    let mut parts = vec![if selected_acts { format!("{word} this") } else { format!("this {word} it") }];
    parts.extend(n.when.clone());
    parts.extend(n.role.as_ref().map(|r| format!("as {r}")));
    Some(parts.join(" · "))
}

#[cfg(test)]
mod tests;
