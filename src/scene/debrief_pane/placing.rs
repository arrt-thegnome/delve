//! The line over a stop that says what's shown isn't the stop's page.

use crate::scene::Scene;

impl Scene {
    /// Why the stop's own page isn't what's read, in a line over it: it's
    /// gone from the map, or another page is previewed in its place.
    pub(super) fn fallback_words(&self) -> Option<String> {
        if let Some(title) = self.previewing() {
            return Some(format!("PREVIEW · {}", title.to_uppercase()));
        }
        let pane = self.debrief.as_ref()?;
        let page = pane.page_of(pane.active_stop()?)?;
        self.graph.get(page).is_none().then(|| "ITS PAGE IS GONE FROM THE MAP".to_string())
    }
}
