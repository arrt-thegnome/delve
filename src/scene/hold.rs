//! Hold and drop: Ctrl+C holds a thought, Ctrl+V drops it as a link
//! through the add box. (Held keys are `held.rs`.)

use super::*;

impl Scene {
    // ---- hold and drop ----

    /// Ctrl+C: holds the selected name (or the centre), to drop as a link
    /// somewhere else. One at a time; Ctrl+C on the held one lets go.
    pub fn hold_selected(&mut self) {
        if self.refuse_on_fold() {
            return;
        }
        let Some(id) = self.selected_id(self.selection) else { return };
        if self.hold.as_deref() == Some(id.as_str()) {
            self.let_go();
            return;
        }
        let title = self.graph.get(&id).map(|t| t.title.clone()).unwrap_or_else(|| id.clone());
        self.hold = Some(id);
        self.copied = Some(title.clone());
        self.say(format!("Copied \"{title}\" · Ctrl+V on another page links it"), false);
    }

    /// Lets go of the held thought (Ctrl+C on it again, or the chip's ×).
    pub fn let_go(&mut self) {
        let Some(id) = self.hold.take() else { return };
        let title = self.graph.get(&id).map(|t| t.title.clone()).unwrap_or(id);
        self.say(format!("Let go of \"{title}\""), false);
    }

    /// Ctrl+V outside a box: the add box, with the held thought's LINK row
    /// chosen. Tab picks the role, Enter links it, Esc closes and keeps
    /// holding. The hold stays after a drop, to drop it again elsewhere.
    pub fn drop_held(&mut self) {
        let Some(id) = self.hold.clone() else {
            self.say("Nothing held. Ctrl C on a thought holds it".into(), false);
            return;
        };
        let Some(title) = self.graph.get(&id).map(|t| t.title.clone()) else {
            self.hold = None;
            self.say("The thought you held is gone (archived?), so there's nothing to drop".into(), true);
            return;
        };
        if id == self.focus {
            self.say(format!("You're on \"{title}\", the thought you're holding; go to another to drop it"), true);
            return;
        }
        if let Err(why) = write::check_link(&self.graph, &self.focus, &id) {
            self.say(why, true);
            return;
        }
        self.start_add(None);
        if let Some(find) = &mut self.find {
            find.set_query(title);
        }
        let at = self.find_results().iter().position(|(row, _)| *row == id).unwrap_or(0);
        if let Some(find) = &mut self.find {
            find.chosen = at;
        }
    }

    /// In the add box, while it holds the held thought's exact name: that
    /// thought's LINK row first, so a drop links it even when other thoughts
    /// have the same or a longer matching name.
    pub(super) fn with_held(&self, mode: Mode, query: &str, mut rows: Vec<(String, String)>) -> Vec<(String, String)> {
        let (Mode::Add(_), Some(id)) = (mode, &self.hold) else { return rows };
        let Some(held) = self.graph.get(id) else { return rows };
        if held.title != query || write::check_link(&self.graph, &self.focus, id).is_err() {
            return rows;
        }
        // No NEW row: a second thought with the held one's name isn't a drop.
        rows.retain(|(row, _)| row != id && !row.is_empty());
        rows.insert(0, (id.clone(), held.title.clone()));
        rows
    }
}
