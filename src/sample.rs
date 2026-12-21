//! The embedded sample libraries carried inside the binary, since a release
//! build has no `examples/` folder beside it. The welcome screen's Try a
//! sample library copies the chosen one out. Tests check each list against
//! its folder byte for byte: add a file there, and add it here.

use std::path::Path;

use crate::{graph, write};

macro_rules! sample {
    ($prefix:literal, $($path:literal),* $(,)?) => {
        &[$(($path, include_str!(concat!($prefix, $path)))),*]
    };
}

/// Which embedded sample library to preview or copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SampleKind {
    #[default]
    DigitalGardens,
    Cybernetics,
}

impl SampleKind {
    pub const DEFAULT: SampleKind = SampleKind::DigitalGardens;
    pub const ALL: [SampleKind; 2] = [SampleKind::DigitalGardens, SampleKind::Cybernetics];

    /// Index in `ALL` (0 = DigitalGardens, 1 = Cybernetics).
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Toggles between the two embedded samples.
    pub const fn other(self) -> Self {
        match self {
            SampleKind::DigitalGardens => SampleKind::Cybernetics,
            SampleKind::Cybernetics => SampleKind::DigitalGardens,
        }
    }

    /// Destination folder name under `$XDG_DATA_HOME/delve/`.
    pub const fn dir_name(self) -> &'static str {
        match self {
            SampleKind::DigitalGardens => "sample-digital-gardens",
            SampleKind::Cybernetics => "sample-library",
        }
    }

    /// Display title on the sample tab and primary open button.
    pub const fn title(self) -> &'static str {
        match self {
            SampleKind::DigitalGardens => "Digital gardens",
            SampleKind::Cybernetics => "Cybernetics",
        }
    }

    /// Short uppercase tag on the right of the sample tab header.
    pub const fn tag(self) -> &'static str {
        match self {
            SampleKind::DigitalGardens => "DEFAULT",
            SampleKind::Cybernetics => "13 PAGES",
        }
    }

    /// One-line description inside the sample tab.
    pub const fn description(self) -> &'static str {
        match self {
            SampleKind::DigitalGardens => "What a digital garden is, the research behind it, and what it produces.",
            SampleKind::Cybernetics => "Macy conferences, Norbert Wiener, Claude Shannon, and early information theory.",
        }
    }

    /// Every embedded file for this sample, by its relative path.
    pub const fn files(self) -> &'static [(&'static str, &'static str)] {
        match self {
            SampleKind::DigitalGardens => DIGITAL_GARDENS_FILES,
            SampleKind::Cybernetics => FILES,
        }
    }

    /// Copies this sample into `dir` and says whether it did (true), or found
    /// a library there already and left it as it is (false).
    pub fn copy_to(&self, dir: &Path) -> Result<bool, String> {
        self.copy_with(dir, &mut write::save)
    }

    /// `copy_to`, writing each file with `save` (a test's can fail partway,
    /// as a full disk does).
    pub fn copy_with(&self, dir: &Path, save: &mut dyn FnMut(&Path, &str) -> Result<(), String>) -> Result<bool, String> {
        copy_files(self.files(), self.dir_name(), dir, save)
    }
}

/// Every file of `examples/sample-digital-gardens`, by its path there.
pub const DIGITAL_GARDENS_FILES: &[(&str, &str)] = sample![
    "../examples/sample-digital-gardens/",
    "FORMAT.md",
    "README.md",
    "pages/as-we-may-think.md",
    "pages/augmenting-human-intellect.md",
    "pages/brief-history-of-digital-gardens.md",
    "pages/digital-gardens.md",
    "pages/do-note-graphs-beat-streams-for-synthesis.md",
    "pages/douglas-engelbart.md",
    "pages/graphs-risk-collector-fallacy-without-synthesis.md",
    "pages/luhmann-credited-the-slip-box-for-his-output.md",
    "pages/niklas-luhmann.md",
    "pages/start-here.md",
    "pages/the-garden-and-the-stream.md",
    "pages/vannevar-bush.md",
    "pages/zettelkasten.md",
];

/// Every file of `examples/sample-library` (Cybernetics), by its path there.
pub const FILES: &[(&str, &str)] = sample![
    "../examples/sample-library/",
    "FORMAT.md",
    "README.md",
    "pages/claude-shannon.md",
    "pages/cognitive-science-split.md",
    "pages/cybernetics-book.md",
    "pages/cybernetics-lost-institutional-identity.md",
    "pages/cybernetics.md",
    "pages/did-cybernetics-unify-fields.md",
    "pages/feedback-loops-crossed-disciplines.md",
    "pages/josiah-macy-jr-foundation.md",
    "pages/macy-conferences.md",
    "pages/norbert-wiener.md",
    "pages/shannon-bandwagon-warning.md",
    "pages/start-here.md",
    "pages/wiener-named-cybernetics-for-the-steersman.md",
];

/// Copies the Cybernetics sample into `dir` (backward-compatible wrapper).
pub fn copy_to(dir: &Path) -> Result<bool, String> {
    SampleKind::Cybernetics.copy_to(dir)
}

/// `copy_to`, writing each file with `save` (backward-compatible wrapper).
pub fn copy_with(dir: &Path, save: &mut dyn FnMut(&Path, &str) -> Result<(), String>) -> Result<bool, String> {
    SampleKind::Cybernetics.copy_with(dir, save)
}

fn copy_files(
    files: &[(&str, &str)],
    fallback_name: &str,
    dir: &Path,
    save: &mut dyn FnMut(&Path, &str) -> Result<(), String>,
) -> Result<bool, String> {
    if graph::is_library(dir) {
        return Ok(false);
    }
    if let Ok(mut entries) = std::fs::read_dir(dir) {
        if entries.next().is_some() {
            return Err(format!("{} is there but holds no library; move it away and Try a sample library makes a fresh copy", dir.display()));
        }
    }
    let name = dir.file_name().map_or_else(|| fallback_name.into(), |n| n.to_string_lossy().into_owned());
    // (One name for every copy, so one a killed Delve left is cleared here.
    // Two windows copying within the same milliseconds could still leave
    // a part copy, the one case this doesn't cover.)
    let scratch = dir.with_file_name(format!(".{name}.copying"));
    let _ = std::fs::remove_dir_all(&scratch);
    let copied = files.iter().try_for_each(|(rel, text)| save(&scratch.join(rel), text)).and_then(|()| {
        // An empty folder at `dir` makes way (a rename can't replace it everywhere).
        let _ = std::fs::remove_dir(dir);
        std::fs::rename(&scratch, dir).map_err(|e| format!("can't move the copy to {}: {e}", dir.display()))
    });
    if let Err(why) = copied {
        let _ = std::fs::remove_dir_all(&scratch);
        // Another Delve window copied it first.
        return if graph::is_library(dir) { Ok(false) } else { Err(why) };
    }
    Ok(true)
}
