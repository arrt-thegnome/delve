//! The panes that show a document in the notes' place share one `Scene`
//! field (`Scene::docs`, 10.10b-1b, which kept `struct Scene` at its
//! field cap): Truth rules (`README.md`, `rules_pane.rs`) and the web
//! reader (a work's link, `web_pane.rs`). Each is still its own side pane
//! (`SidePane::Rules`, `SidePane::Web`), and only one is open at a time.

use super::{rules_pane, web_pane, Scene};

/// Truth rules' open state and the web reader's.
#[derive(Default)]
pub struct DocPanes {
    /// Truth rules, while open.
    pub(super) rules: Option<rules_pane::Pane>,
    /// The web reader: its open pane, the last page read, its asks.
    pub(super) web: web_pane::Reader,
}

impl Scene {
    /// Another pane takes the notes' place: Truth rules and the web
    /// reader close (each pane's opener calls this).
    pub(super) fn close_doc_panes(&mut self) {
        self.close_rules();
        self.close_web();
    }
}
