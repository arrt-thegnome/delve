//! LIKE THIS's loading: the saved meaning index (read only, again only
//! when its file's modified time changes) and the list for the centre.

use std::path::PathBuf;
use std::time::SystemTime;

use super::*;
use delve::local::{self, Loaded};

impl Scene {
    /// Reads the saved index when its file is new or changed, and makes
    /// the list for the centre when the centre, the index or the library
    /// changed. Never writes anything.
    pub(super) fn like_sync(&mut self) {
        if !self.like.pinned {
            self.like_load();
        }
        let stamp = self.graph.stamp;
        let time = self.like.index.as_ref().and_then(|(_, t)| *t);
        let key = (self.focus.clone(), time, stamp);
        if self.like.made_for.as_ref() == Some(&key) {
            return;
        }
        let moved = self.like.made_for.as_ref().is_none_or(|m| m.0 != self.focus);
        self.like.made_for = Some(key);
        self.like_make(time, stamp);
        if moved {
            (self.like.chosen, self.like.scroll) = (0, 0);
        }
        self.like.chosen = self.like.chosen.min(self.like.rows.len().saturating_sub(1));
        // The centre moved another way (Back, up, Find) with the list open:
        // its first row is chosen again, with its card selected (or none),
        // so THIS LINK speaks of the row that's lit.
        if moved && self.like.open {
            self.like_choose(0);
        }
    }

    fn like_load(&mut self) {
        // (`last_model` reads the newest file's head: asked only until a
        // file is found, then that file's time is all that's read.)
        let seen = self.like.seen.as_ref().map(|(m, _)| m.clone());
        let Some(model) = seen.or_else(|| local::last_model(&self.dir)) else {
            (self.like.index, self.like.ignored) = (None, None);
            return;
        };
        let path: PathBuf = local::index_path(&self.dir, &model);
        let time = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if time.is_none() {
            // (Gone, or another model's now: look again next time.)
            (self.like.index, self.like.ignored, self.like.seen) = (None, None, None);
            return;
        }
        if self.like.seen.as_ref().is_some_and(|(m, t)| *m == model && *t == time) {
            return;
        }
        self.like.seen = Some((model.clone(), time));
        match local::load(&self.dir, &model) {
            Loaded::Found(index) => (self.like.index, self.like.ignored) = (Some((index, time)), None),
            Loaded::Missing => (self.like.index, self.like.ignored) = (None, None),
            Loaded::Ignored(why) => (self.like.index, self.like.ignored) = (None, Some(format!("{why}: run delve index to rebuild it"))),
        }
    }

    /// The rows and the state line for the centre.
    fn like_make(&mut self, time: Option<SystemTime>, stamp: Option<SystemTime>) {
        self.like.rows.clear();
        self.like.note = None;
        let Some((index, _)) = &self.like.index else {
            self.like.note = Some(self.like.ignored.clone().unwrap_or_else(|| NO_INDEX.to_string()));
            return;
        };
        let t = self.thought();
        if t.kind == Kind::Root || t.list {
            self.like.note = Some(if t.list { A_LIST } else { THE_ROOT }.to_string());
            return;
        }
        if !index.entries.iter().any(|e| e.page == self.focus) {
            self.like.note = Some(NOT_INDEXED.to_string());
            return;
        }
        let near = local::near(index, &self.graph, &self.focus, LIMIT);
        self.like.rows = near
            .into_iter()
            .filter_map(|n| {
                let title = self.graph.get(&n.page)?.title.clone();
                Some(Row { at: where_on_map(&self.graph, &self.focus, &n.page), id: n.page, title, score: n.score })
            })
            .collect();
        let counted = self.like.stale.filter(|(t, s, _)| *t == time && *s == stamp).map(|(_, _, n)| n);
        let changed = counted.unwrap_or_else(|| index.changed_pages(&local::pieces(&self.graph)));
        self.like.stale = Some((time, stamp, changed));
        if changed > 0 {
            self.like.note = Some(format!("{changed} page{} changed since it was built", if changed == 1 { "" } else { "s" }));
        }
    }
}
