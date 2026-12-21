//! Which icon each action draws before its words in the right-click menu
//! and the command palette: one for each
//! action with a common symbol, none where the symbol is a page kind's
//! badge, a near-twin of another action's, or would need learning. Plugin
//! and workflow actions draw none. The look draws it (`Look::menu_icon`).

use delve::actions::CoreAction;

use super::menu::Item;
use super::Scene;
use crate::looks::ActionIcon;
use crate::plex::Selection;

/// The icon a built-in action draws, if any. No wildcard: a new action
/// has to choose an icon or `None`.
pub(super) fn action_icon(action: CoreAction) -> Option<ActionIcon> {
    use ActionIcon as I;
    use CoreAction as A;
    match action {
        A::Quit => Some(I::Power),
        A::TogglePageWindow => Some(I::Window),
        A::TogglePalette => Some(I::SunMoon),
        A::ReadingSizeUp => Some(I::TextUp),
        A::ReadingSizeDown => Some(I::TextDown),
        A::ToggleRuns => Some(I::History),
        A::ToggleSettings => Some(I::Gear),
        A::ToggleHealth => Some(I::Pulse),
        A::OpenFind => Some(I::Search),
        A::OpenReview => Some(I::Inbox),
        A::OpenLens => Some(I::Funnel),
        A::Agent => Some(I::Bot),
        // On the hub; with a card chosen the row draws `del_says`'s.
        A::Delete => Some(I::Archive),
        A::Rename => Some(I::Rename),
        A::Label => Some(I::Tag),
        A::Write => Some(I::Pencil),
        A::Hold => Some(I::Copy),
        A::Add => Some(I::Plus),
        A::Undo => Some(I::Undo),
        A::Back => Some(I::Left),
        A::Forward => Some(I::Right),
        A::LevelUp => Some(I::Up),
        A::LevelDown => Some(I::Down),
        A::Home => Some(I::Home),
        A::TogglePin => Some(I::Pin),
        A::OpenLink | A::OpenLinkBrowser => Some(I::ExtLink),
        A::ToggleProperties => Some(I::Sliders),
        // A kind's badge already: bubble, ?, book, check, document, folder.
        A::ToggleChat | A::Ask | A::Question | A::Guide | A::Accept | A::Notes | A::OpenFile | A::ToggleFiles | A::TogglePdfCover | A::TruthRules => None,
        // A near-twin of another action's: find's magnifier, runs' arrow,
        // health's line, undo's arrow, agent's robot, review's tray, home's house.
        A::UiSizeUp | A::UiSizeDown | A::ResetSizes | A::ToggleIdlePulse | A::PutBack | A::ToggleAgentPages | A::ImportReferences | A::LookUpWork | A::SetAsHome => None,
        // A paid run that proposes pages: an "enlarge" icon would say a free view change.
        A::Expand => None,
        // "Palette" already means dark/light in Delve.
        A::CycleStyle => None,
        // No common symbol: a made-up one would need learning.
        A::ToggleLine
        | A::ToggleDebrief
        | A::ToggleStudio
        | A::GuideChapters
        | A::CommandPalette
        | A::LaunchFresh
        | A::LibraryHub
        | A::Stance
        | A::DropHeld
        | A::AddParent
        | A::AddChild
        | A::AddJump
        | A::ToggleLineage
        | A::ToggleTimeline
        | A::ToggleSides
        | A::ToggleLikeThis => None,
    }
}

/// The icon a right-click menu row draws: its action's, where it has one.
pub(super) fn item_icon(item: Item) -> Option<ActionIcon> {
    match item {
        Item::Unlink => Some(ActionIcon::Unlink),
        Item::Go => Some(ActionIcon::Go),
        Item::Label => action_icon(CoreAction::Label),
        Item::Properties => action_icon(CoreAction::ToggleProperties),
        Item::OpenFile => action_icon(CoreAction::OpenFile),
        Item::SetHome => action_icon(CoreAction::SetAsHome),
        Item::Copy => action_icon(CoreAction::Hold),
        Item::Archive => action_icon(CoreAction::Delete),
    }
}

/// The icon a palette row draws (built-in actions only).
pub(super) fn row_icon(scene: &Scene, id: &str) -> Option<ActionIcon> {
    match CoreAction::from_id(id)? {
        CoreAction::Delete => Some(scene.del_says().1),
        action => action_icon(action),
    }
}

impl Scene {
    /// What Del does here, in the bar's word and the palette's word and
    /// icon: archive the hub, or unlink a chosen card. The bar and the
    /// palette both ask, so they can't disagree.
    pub(super) fn del_says(&self) -> (&'static str, ActionIcon) {
        if self.selection == Selection::Center {
            ("archive", ActionIcon::Archive)
        } else {
            ("unlink", ActionIcon::Unlink)
        }
    }
}

#[cfg(test)]
#[path = "action_icons_tests.rs"]
mod tests;
