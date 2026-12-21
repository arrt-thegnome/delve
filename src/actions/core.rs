//! Built-in core actions (`core.*`), their default chords, scopes, labels, and map banks.

use super::ActionScope;

/// Every built-in customizable Delve action (`global` and `map` scopes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoreAction {
    // ---- Global actions ----
    Quit,
    CycleStyle,
    ToggleLine,
    TogglePageWindow,
    TogglePalette,
    ReadingSizeUp,
    ReadingSizeDown,
    UiSizeUp,
    UiSizeDown,
    ResetSizes,
    ToggleChat,
    ToggleDebrief,
    ToggleRuns,
    ToggleSettings,
    ToggleStudio,
    ToggleHealth,
    /// The Files pane (step 10.2b-2).
    ToggleFiles,
    Guide,
    GuideChapters,
    OpenFind,
    OpenReview,
    OpenLens,
    CommandPalette,
    /// Spawns a sandboxed `delve --fresh` new-user test window (palette-only by default).
    LaunchFresh,
    /// Opens the Library Hub to switch, open, or create a library (palette-only by default).
    LibraryHub,
    /// Opens or closes the Truth rules (`README.md`) side pane (palette-only by default).
    TruthRules,
    // ---- Map actions ----
    Ask,
    Agent,
    Delete,
    Rename,
    Accept,
    PutBack,
    Expand,
    Label,
    Write,
    Stance,
    Question,
    Hold,
    DropHeld,
    Add,
    AddParent,
    AddChild,
    AddJump,
    Undo,
    Notes,
    Back,
    Forward,
    LevelUp,
    LevelDown,
    Home,
    SetAsHome,
    /// `.bib`/`.ris` files from the file dialog into work pages under the
    /// centre page (step 10.10a-2a); palette only.
    ImportReferences,
    /// The add box, to look up a DOI or ISBN in (step 10.10a-2b); palette
    /// only.
    LookUpWork,
    TogglePin,
    ToggleIdlePulse,
    ToggleAgentPages,
    ToggleLineage,
    ToggleTimeline,
    ToggleSides,
    /// PDF reading cover (step 10.2d-1): plain V swaps the map for the PDF desk.
    TogglePdfCover,
    OpenLink,
    /// The work's link (or the outlined source's, or the web reader's) in
    /// the browser: no reader,
    /// no fetch (step 10.10b-1d; palette only).
    OpenLinkBrowser,
    OpenFile,
    ToggleProperties,
    /// LIKE THIS (step 10.1c): the keys into the list and back.
    ToggleLikeThis,
}

impl CoreAction {
    /// Every built-in action in canonical registration order.
    pub const ALL: [CoreAction; 65] = [
        CoreAction::Quit,
        CoreAction::CycleStyle,
        CoreAction::ToggleLine,
        CoreAction::TogglePageWindow,
        CoreAction::TogglePalette,
        CoreAction::ReadingSizeUp,
        CoreAction::ReadingSizeDown,
        CoreAction::UiSizeUp,
        CoreAction::UiSizeDown,
        CoreAction::ResetSizes,
        CoreAction::ToggleChat,
        CoreAction::ToggleDebrief,
        CoreAction::ToggleRuns,
        CoreAction::ToggleSettings,
        CoreAction::ToggleStudio,
        CoreAction::ToggleHealth,
        CoreAction::ToggleFiles,
        CoreAction::Guide,
        CoreAction::GuideChapters,
        CoreAction::OpenFind,
        CoreAction::OpenReview,
        CoreAction::OpenLens,
        CoreAction::CommandPalette,
        CoreAction::LaunchFresh,
        CoreAction::LibraryHub,
        CoreAction::TruthRules,
        CoreAction::Ask,
        CoreAction::Agent,
        CoreAction::Delete,
        CoreAction::Rename,
        CoreAction::Accept,
        CoreAction::PutBack,
        CoreAction::Expand,
        CoreAction::Label,
        CoreAction::Write,
        CoreAction::Stance,
        CoreAction::Question,
        CoreAction::Hold,
        CoreAction::DropHeld,
        CoreAction::Add,
        CoreAction::AddParent,
        CoreAction::AddChild,
        CoreAction::AddJump,
        CoreAction::Undo,
        CoreAction::Notes,
        CoreAction::Back,
        CoreAction::Forward,
        CoreAction::LevelUp,
        CoreAction::LevelDown,
        CoreAction::Home,
        CoreAction::SetAsHome,
        CoreAction::ImportReferences,
        CoreAction::LookUpWork,
        CoreAction::TogglePin,
        CoreAction::ToggleIdlePulse,
        CoreAction::ToggleAgentPages,
        CoreAction::ToggleLineage,
        CoreAction::ToggleTimeline,
        CoreAction::ToggleSides,
        CoreAction::TogglePdfCover,
        CoreAction::OpenLink,
        CoreAction::OpenLinkBrowser,
        CoreAction::OpenFile,
        CoreAction::ToggleProperties,
        CoreAction::ToggleLikeThis,
    ];

    /// Canonical action identifier (`core.<name>`).
    pub const fn id(self) -> &'static str {
        match self {
            CoreAction::Quit => "core.quit",
            CoreAction::CycleStyle => "core.cycle_style",
            CoreAction::ToggleLine => "core.toggle_line",
            CoreAction::TogglePageWindow => "core.toggle_page_window",
            CoreAction::TogglePalette => "core.toggle_palette",
            CoreAction::ReadingSizeUp => "core.reading_size_up",
            CoreAction::ReadingSizeDown => "core.reading_size_down",
            CoreAction::UiSizeUp => "core.ui_size_up",
            CoreAction::UiSizeDown => "core.ui_size_down",
            CoreAction::ResetSizes => "core.reset_sizes",
            CoreAction::ToggleChat => "core.toggle_chat",
            CoreAction::ToggleDebrief => "core.toggle_debrief",
            CoreAction::ToggleRuns => "core.toggle_runs",
            CoreAction::ToggleSettings => "core.toggle_settings",
            CoreAction::ToggleStudio => "core.toggle_studio",
            CoreAction::ToggleHealth => "core.toggle_health",
            CoreAction::ToggleFiles => "core.toggle_files",
            CoreAction::Guide => "core.guide",
            CoreAction::GuideChapters => "core.guide_chapters",
            CoreAction::OpenFind => "core.open_find",
            CoreAction::OpenReview => "core.open_review",
            CoreAction::OpenLens => "core.open_lens",
            CoreAction::CommandPalette => "core.command_palette",
            CoreAction::LaunchFresh => "core.launch_fresh",
            CoreAction::LibraryHub => "core.library_hub",
            CoreAction::TruthRules => "core.truth_rules",
            CoreAction::Ask => "core.ask",
            CoreAction::Agent => "core.agent",
            CoreAction::Delete => "core.delete",
            CoreAction::Rename => "core.rename",
            CoreAction::Accept => "core.accept",
            CoreAction::PutBack => "core.put_back",
            CoreAction::Expand => "core.expand",
            CoreAction::Label => "core.label",
            CoreAction::Write => "core.write",
            CoreAction::Stance => "core.stance",
            CoreAction::Question => "core.question",
            CoreAction::Hold => "core.hold",
            CoreAction::DropHeld => "core.drop_held",
            CoreAction::Add => "core.add",
            CoreAction::AddParent => "core.add_parent",
            CoreAction::AddChild => "core.add_child",
            CoreAction::AddJump => "core.add_jump",
            CoreAction::Undo => "core.undo",
            CoreAction::Notes => "core.notes",
            CoreAction::Back => "core.back",
            CoreAction::Forward => "core.forward",
            CoreAction::LevelUp => "core.level_up",
            CoreAction::LevelDown => "core.level_down",
            CoreAction::Home => "core.home",
            CoreAction::SetAsHome => "core.set_as_home",
            CoreAction::ImportReferences => "core.import_references",
            CoreAction::LookUpWork => "core.look_up_work",
            CoreAction::TogglePin => "core.toggle_pin",
            CoreAction::ToggleIdlePulse => "core.toggle_idle_pulse",
            CoreAction::ToggleAgentPages => "core.toggle_agent_pages",
            CoreAction::ToggleLineage => "core.toggle_lineage",
            CoreAction::ToggleTimeline => "core.toggle_timeline",
            CoreAction::ToggleSides => "core.toggle_sides",
            CoreAction::TogglePdfCover => "core.toggle_pdf_cover",
            CoreAction::OpenLink => "core.open_link",
            CoreAction::OpenLinkBrowser => "core.open_link_browser",
            CoreAction::OpenFile => "core.open_file",
            CoreAction::ToggleProperties => "core.toggle_properties",
            CoreAction::ToggleLikeThis => "core.toggle_like_this",
        }
    }

    /// Look up a built-in action by its canonical ID.
    pub fn from_id(id: &str) -> Option<CoreAction> {
        match id {
            "core.quit" => Some(CoreAction::Quit),
            "core.cycle_style" => Some(CoreAction::CycleStyle),
            "core.toggle_line" => Some(CoreAction::ToggleLine),
            "core.toggle_page_window" => Some(CoreAction::TogglePageWindow),
            "core.toggle_palette" => Some(CoreAction::TogglePalette),
            "core.reading_size_up" => Some(CoreAction::ReadingSizeUp),
            "core.reading_size_down" => Some(CoreAction::ReadingSizeDown),
            "core.ui_size_up" => Some(CoreAction::UiSizeUp),
            "core.ui_size_down" => Some(CoreAction::UiSizeDown),
            "core.reset_sizes" => Some(CoreAction::ResetSizes),
            "core.toggle_chat" => Some(CoreAction::ToggleChat),
            "core.toggle_debrief" => Some(CoreAction::ToggleDebrief),
            "core.toggle_runs" => Some(CoreAction::ToggleRuns),
            "core.toggle_settings" => Some(CoreAction::ToggleSettings),
            "core.toggle_studio" => Some(CoreAction::ToggleStudio),
            "core.toggle_health" => Some(CoreAction::ToggleHealth),
            "core.toggle_files" => Some(CoreAction::ToggleFiles),
            "core.guide" => Some(CoreAction::Guide),
            "core.guide_chapters" => Some(CoreAction::GuideChapters),
            "core.open_find" => Some(CoreAction::OpenFind),
            "core.open_review" => Some(CoreAction::OpenReview),
            "core.open_lens" => Some(CoreAction::OpenLens),
            "core.command_palette" => Some(CoreAction::CommandPalette),
            "core.launch_fresh" => Some(CoreAction::LaunchFresh),
            "core.library_hub" => Some(CoreAction::LibraryHub),
            "core.truth_rules" => Some(CoreAction::TruthRules),
            "core.ask" => Some(CoreAction::Ask),
            "core.agent" => Some(CoreAction::Agent),
            "core.delete" => Some(CoreAction::Delete),
            "core.rename" => Some(CoreAction::Rename),
            "core.accept" => Some(CoreAction::Accept),
            "core.put_back" => Some(CoreAction::PutBack),
            "core.expand" => Some(CoreAction::Expand),
            "core.label" => Some(CoreAction::Label),
            "core.write" => Some(CoreAction::Write),
            "core.stance" => Some(CoreAction::Stance),
            "core.question" => Some(CoreAction::Question),
            "core.hold" => Some(CoreAction::Hold),
            "core.drop_held" => Some(CoreAction::DropHeld),
            "core.add" => Some(CoreAction::Add),
            "core.add_parent" => Some(CoreAction::AddParent),
            "core.add_child" => Some(CoreAction::AddChild),
            "core.add_jump" => Some(CoreAction::AddJump),
            "core.undo" => Some(CoreAction::Undo),
            "core.notes" => Some(CoreAction::Notes),
            "core.back" => Some(CoreAction::Back),
            "core.forward" => Some(CoreAction::Forward),
            "core.level_up" => Some(CoreAction::LevelUp),
            "core.level_down" => Some(CoreAction::LevelDown),
            "core.home" => Some(CoreAction::Home),
            "core.set_as_home" => Some(CoreAction::SetAsHome),
            "core.import_references" => Some(CoreAction::ImportReferences),
            "core.look_up_work" => Some(CoreAction::LookUpWork),
            "core.toggle_pin" => Some(CoreAction::TogglePin),
            "core.toggle_idle_pulse" => Some(CoreAction::ToggleIdlePulse),
            "core.toggle_agent_pages" => Some(CoreAction::ToggleAgentPages),
            "core.toggle_lineage" => Some(CoreAction::ToggleLineage),
            "core.toggle_timeline" => Some(CoreAction::ToggleTimeline),
            "core.toggle_sides" => Some(CoreAction::ToggleSides),
            "core.toggle_pdf_cover" => Some(CoreAction::TogglePdfCover),
            "core.open_link" => Some(CoreAction::OpenLink),
            "core.open_link_browser" => Some(CoreAction::OpenLinkBrowser),
            "core.open_file" => Some(CoreAction::OpenFile),
            "core.toggle_properties" => Some(CoreAction::ToggleProperties),
            "core.toggle_like_this" => Some(CoreAction::ToggleLikeThis),
            _ => None,
        }
    }

    /// Default canonical key chord string (`None` for palette-only actions).
    pub const fn default_key(self) -> Option<&'static str> {
        match self {
            CoreAction::Quit => Some("Ctrl+Q"),
            CoreAction::CycleStyle => Some("Ctrl+Shift+S"),
            CoreAction::ToggleLine => Some("Ctrl+Shift+O"),
            CoreAction::TogglePageWindow => Some("Ctrl+Shift+P"),
            CoreAction::TogglePalette => Some("Ctrl+Shift+T"),
            CoreAction::ReadingSizeUp => Some("Ctrl+="),
            CoreAction::ReadingSizeDown => Some("Ctrl+-"),
            CoreAction::UiSizeUp => Some("Ctrl+Shift+="),
            CoreAction::UiSizeDown => Some("Ctrl+Shift+-"),
            CoreAction::ResetSizes => Some("Ctrl+0"),
            CoreAction::ToggleChat => Some("Ctrl+J"),
            CoreAction::ToggleDebrief => Some("Ctrl+Shift+A"),
            CoreAction::ToggleRuns => Some("Ctrl+H"),
            CoreAction::ToggleSettings => Some("Ctrl+,"),
            CoreAction::ToggleStudio => Some("Ctrl+Shift+D"),
            CoreAction::ToggleHealth => Some("Ctrl+G"),
            CoreAction::ToggleFiles => Some("Ctrl+Shift+F"),
            CoreAction::Guide => Some("F1"),
            CoreAction::GuideChapters => Some("Shift+F1"),
            CoreAction::OpenFind => Some("Ctrl+K"),
            CoreAction::OpenReview => Some("Ctrl+R"),
            CoreAction::OpenLens => Some("Ctrl+Shift+L"),
            CoreAction::CommandPalette => Some("Ctrl+P"),
            CoreAction::LaunchFresh => None,
            CoreAction::LibraryHub => None,
            CoreAction::TruthRules => None,
            CoreAction::Ask => Some("?"),
            CoreAction::Agent => Some("/"),
            CoreAction::Delete => Some("Del"),
            CoreAction::Rename => Some("F2"),
            CoreAction::Accept => Some("Ctrl+Enter"),
            CoreAction::PutBack => Some("Ctrl+Backspace"),
            CoreAction::Expand => Some("Ctrl+Shift+E"),
            CoreAction::Label => Some("Ctrl+L"),
            CoreAction::Write => Some("Ctrl+E"),
            CoreAction::Stance => Some("Ctrl+;"),
            CoreAction::Question => Some("Ctrl+/"),
            CoreAction::Hold => Some("Ctrl+C"),
            CoreAction::DropHeld => Some("Ctrl+V"),
            CoreAction::Add => Some("Ctrl+N"),
            CoreAction::AddParent => Some("Ctrl+↑"),
            CoreAction::AddChild => Some("Ctrl+↓"),
            CoreAction::AddJump => Some("Ctrl+←"),
            CoreAction::Undo => Some("Ctrl+Z"),
            CoreAction::Notes => Some("Tab"),
            CoreAction::Back => Some("Backspace"),
            CoreAction::Forward => Some("Alt+→"),
            CoreAction::LevelUp => Some("-"),
            CoreAction::LevelDown => Some("="),
            CoreAction::Home => Some("Home"),
            CoreAction::SetAsHome => None,
            CoreAction::ImportReferences => None,
            CoreAction::LookUpWork => None,
            CoreAction::TogglePin => Some("Ctrl+D"),
            CoreAction::ToggleIdlePulse => None,
            CoreAction::ToggleAgentPages => Some("A"),
            CoreAction::ToggleLineage => Some("L"),
            CoreAction::ToggleTimeline => Some("T"),
            CoreAction::ToggleSides => Some("B"),
            CoreAction::TogglePdfCover => Some("V"),
            CoreAction::OpenLink => Some("Ctrl+Shift+W"),
            CoreAction::OpenLinkBrowser => None,
            CoreAction::OpenFile => Some("Ctrl+Alt+O"),
            CoreAction::ToggleProperties => Some("Ctrl+I"),
            CoreAction::ToggleLikeThis => Some("N"),
        }
    }

    /// Secondary default key chords that resolve to this action when it is
    /// still using its default binding and no other action claims the chord.
    pub const fn default_aliases(self) -> &'static [&'static str] {
        match self {
            CoreAction::OpenFind => &["Ctrl+O"],
            _ => &[],
        }
    }

    /// Native dispatch scope (`global` vs `map`).
    pub const fn scope(self) -> ActionScope {
        match self {
            CoreAction::Quit
            | CoreAction::CycleStyle
            | CoreAction::ToggleLine
            | CoreAction::TogglePageWindow
            | CoreAction::TogglePalette
            | CoreAction::ReadingSizeUp
            | CoreAction::ReadingSizeDown
            | CoreAction::UiSizeUp
            | CoreAction::UiSizeDown
            | CoreAction::ResetSizes
            | CoreAction::ToggleChat
            | CoreAction::ToggleDebrief
            | CoreAction::ToggleRuns
            | CoreAction::ToggleSettings
            | CoreAction::ToggleStudio
            | CoreAction::ToggleHealth
            | CoreAction::ToggleFiles
            | CoreAction::Guide
            | CoreAction::GuideChapters
            | CoreAction::OpenFind
            | CoreAction::OpenReview
            | CoreAction::OpenLens
            | CoreAction::CommandPalette
            | CoreAction::LaunchFresh
            | CoreAction::LibraryHub
            | CoreAction::TruthRules => ActionScope::Global,
            CoreAction::Ask
            | CoreAction::Agent
            | CoreAction::Delete
            | CoreAction::Rename
            | CoreAction::Accept
            | CoreAction::PutBack
            | CoreAction::Expand
            | CoreAction::Label
            | CoreAction::Write
            | CoreAction::Stance
            | CoreAction::Question
            | CoreAction::Hold
            | CoreAction::DropHeld
            | CoreAction::Add
            | CoreAction::AddParent
            | CoreAction::AddChild
            | CoreAction::AddJump
            | CoreAction::Undo
            | CoreAction::Notes
            | CoreAction::Back
            | CoreAction::Forward
            | CoreAction::LevelUp
            | CoreAction::LevelDown
            | CoreAction::Home
            | CoreAction::SetAsHome
            | CoreAction::ImportReferences
            | CoreAction::LookUpWork
            | CoreAction::TogglePin
            | CoreAction::ToggleIdlePulse
            | CoreAction::ToggleAgentPages
            | CoreAction::ToggleLineage
            | CoreAction::ToggleTimeline
            | CoreAction::ToggleSides
            | CoreAction::TogglePdfCover
            | CoreAction::OpenLink
            | CoreAction::OpenLinkBrowser
            | CoreAction::OpenFile
            | CoreAction::ToggleProperties
            | CoreAction::ToggleLikeThis => ActionScope::Map,
        }
    }

    /// Short display label used on keycaps and CLI tables.
    pub const fn label(self) -> &'static str {
        match self {
            CoreAction::Quit => "quit",
            CoreAction::CycleStyle => "cycle style",
            CoreAction::ToggleLine => "line/local",
            CoreAction::TogglePageWindow => "page window",
            CoreAction::TogglePalette => "dark/light",
            CoreAction::ReadingSizeUp => "reading size up",
            CoreAction::ReadingSizeDown => "reading size down",
            CoreAction::UiSizeUp => "UI size up",
            CoreAction::UiSizeDown => "UI size down",
            CoreAction::ResetSizes => "reset text sizes",
            CoreAction::ToggleChat => "chat",
            CoreAction::ToggleDebrief => "debrief",
            CoreAction::ToggleRuns => "runs",
            CoreAction::ToggleSettings => "settings",
            CoreAction::ToggleStudio => "Studio",
            CoreAction::ToggleHealth => "health",
            CoreAction::ToggleFiles => "files",
            CoreAction::Guide => "guide",
            CoreAction::GuideChapters => "guide chapters",
            CoreAction::OpenFind => "find",
            CoreAction::OpenReview => "review",
            CoreAction::OpenLens => "lens",
            CoreAction::CommandPalette => "command palette",
            CoreAction::LaunchFresh => "launch new-user test window",
            CoreAction::LibraryHub => "switch or create library",
            CoreAction::TruthRules => "Truth rules (README.md)",
            CoreAction::Ask => "ask",
            CoreAction::Agent => "agent",
            CoreAction::Delete => "archive",
            CoreAction::Rename => "rename",
            CoreAction::Accept => "accept",
            CoreAction::PutBack => "put back",
            CoreAction::Expand => "expand",
            CoreAction::Label => "label",
            CoreAction::Write => "write",
            CoreAction::Stance => "for/against",
            CoreAction::Question => "question",
            CoreAction::Hold => "copy",
            CoreAction::DropHeld => "paste link",
            CoreAction::Add => "add",
            CoreAction::AddParent => "add parent",
            CoreAction::AddChild => "add child",
            CoreAction::AddJump => "add jump",
            CoreAction::Undo => "undo",
            CoreAction::Notes => "notes",
            CoreAction::Back => "back in history",
            CoreAction::Forward => "forward",
            CoreAction::LevelUp => "up a level (parent)",
            CoreAction::LevelDown => "down a level",
            CoreAction::Home => "home",
            CoreAction::SetAsHome => "Set as Home",
            CoreAction::ImportReferences => "Import references (.bib, .ris)",
            CoreAction::LookUpWork => "Look up a DOI or ISBN",
            CoreAction::TogglePin => "pin / unpin page",
            CoreAction::ToggleIdlePulse => "idle pulse",
            CoreAction::ToggleAgentPages => "agent pages",
            CoreAction::ToggleLineage => "lineage",
            CoreAction::ToggleTimeline => "timeline",
            CoreAction::ToggleSides => "sides",
            CoreAction::TogglePdfCover => "pdf",
            CoreAction::OpenLink => "read link here",
            CoreAction::OpenLinkBrowser => "open link in browser",
            CoreAction::OpenFile => "open file",
            CoreAction::ToggleProperties => "edit properties",
            CoreAction::ToggleLikeThis => "like this",
        }
    }

    /// Default map bottom-bar bank (`page`, `move`, `ai`, `open`, `view`), if shown on the default bar.
    pub const fn default_bank(self) -> Option<&'static str> {
        match self {
            CoreAction::Delete
            | CoreAction::Rename
            | CoreAction::Add
            | CoreAction::Write
            | CoreAction::Label
            | CoreAction::Stance
            | CoreAction::Question
            | CoreAction::Hold
            | CoreAction::DropHeld => Some("page"),
            CoreAction::Back
            | CoreAction::LevelUp
            | CoreAction::Notes
            | CoreAction::LevelDown
            | CoreAction::OpenFind => Some("move"),
            CoreAction::Ask
            | CoreAction::Agent
            | CoreAction::Expand
            | CoreAction::ToggleChat
            | CoreAction::ToggleDebrief
            | CoreAction::ToggleRuns
            | CoreAction::OpenReview
            | CoreAction::Accept
            | CoreAction::PutBack => Some("ai"),
            CoreAction::Guide
            | CoreAction::ToggleHealth
            | CoreAction::ToggleSettings
            | CoreAction::ToggleFiles => Some("open"),
            CoreAction::ToggleTimeline
            | CoreAction::ToggleLineage
            | CoreAction::ToggleSides
            | CoreAction::TogglePdfCover
            | CoreAction::ToggleLikeThis => Some("view"),
            _ => None,
        }
    }

    /// True for actions that cannot be unbound (help, settings, Studio, and Command Palette must stay reachable).
    pub const fn unbind_protected(self) -> bool {
        matches!(
            self,
            CoreAction::Guide | CoreAction::ToggleSettings | CoreAction::ToggleStudio | CoreAction::CommandPalette
        )
    }
}
