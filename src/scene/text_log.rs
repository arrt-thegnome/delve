//! Tests: what a frame's text was. `Scene::made` holds every line made
//! (drawn or only measured), and `made.put` the lines `put` really drew,
//! which `drew` and `drawn_text` read. Retro of 7.5b: a key hint pushed
//! out of its box still "drew", since it was measured. Test builds only.

use super::{Scene, Shown};

/// A frame's text. Derefs to every line made, as `Scene::made` always was.
#[derive(Default, Debug)]
pub(super) struct TextLog {
    made: Vec<String>,
    /// A `RefCell` since `put` takes `&self`.
    pub(super) put: std::cell::RefCell<Vec<String>>,
    /// What `put` drew and where (physical px: x, y, w, h), so a case can
    /// ask what box a word sits in (the web reader's key chips).
    pub(super) put_at: std::cell::RefCell<Vec<(String, [f32; 4])>>,
}

impl TextLog {
    /// A new frame: every list empty.
    pub(super) fn clear(&mut self) {
        self.made.clear();
        self.put.get_mut().clear();
        self.put_at.get_mut().clear();
    }

    /// How many lines are logged as drawn: where a pass that only measures
    /// starts.
    pub(super) fn log_len(&self) -> (usize, usize) {
        (self.put.borrow().len(), self.put_at.borrow().len())
    }

    /// Drops what's been logged as drawn since `log_len`: those quads were
    /// thrown away.
    pub(super) fn log_cut(&mut self, (put, put_at): (usize, usize)) {
        self.put.get_mut().truncate(put);
        self.put_at.get_mut().truncate(put_at);
    }
}

impl std::ops::Deref for TextLog {
    type Target = Vec<String>;
    fn deref(&self) -> &Vec<String> {
        &self.made
    }
}

impl std::ops::DerefMut for TextLog {
    fn deref_mut(&mut self) -> &mut Vec<String> {
        &mut self.made
    }
}

impl Scene {
    /// Notes that `shown`'s words were drawn this frame (`put` and the text
    /// boxes call it).
    pub(super) fn note_put(&self, shown: &Shown) {
        self.made.put.borrow_mut().push(shown.words.clone());
    }
}
