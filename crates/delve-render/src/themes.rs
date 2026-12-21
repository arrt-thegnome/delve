//! Theme files: a look is code (how meaning is drawn:
//! shapes, layout, meanings, motion), a theme is a data file on top of it
//! (colours, effects, fonts, textures). One TOML file per theme:
//!
//! ```toml
//! name = "green-bench"          # lower case, digits and dashes
//! look = "silicon-rig"
//! based-on = "silicon-rig-dark" # optional: every key not here comes from it
//! palette = "dark"              # dark or light (else based-on's)
//! pair = "green-bench-light"    # optional: Ctrl+Shift+T's other half
//!
//! [colours]   # every Theme role and Silicon rig material, by field name
//! led = "#5cff7a"
//! [effects]   # Silicon rig's effect strengths, corners and bevel
//! screen_bloom = 0.04
//! [fonts]     # faces for read, data, display, brand: installed or bundled
//! read = ["IBM Plex Sans", "Noto Sans"]
//! [textures]  # a PNG (beside the file) in place of a look's texture
//! rig-ledmask = "dots.png"
//! ```
//!
//! The built-in themes (`themes/silicon-rig-*.toml`) are compiled in, so
//! Delve needs no files on disk; they list every key. User's own go in
//! `~/.config/delve/themes/` (`user_dir`). A theme that can't be read
//! keeps the last good one; one that fails a contrast check still loads,
//! and the failing pairs are named (the settings pane, Just changed,
//! `delve theme check`).
//!
//! The pair rule: a theme's light/dark pair is the theme its `pair` key
//! names, or else a theme whose `pair` names it. Not inherited through
//! `based-on`.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::looks::{Connectors, Effects, Fonts, Look, Mat, Shape, Style};
use crate::theme::{Palette, Rgb, Theme};

static THEME_SAVE_SEQ: AtomicU64 = AtomicU64::new(0);

/// The theme Delve opens in.
pub const DEFAULT: &str = "obsidian-dark";

/// The built-in themes: their file names and text.
const BUILT_IN: [(&str, &str); 4] = [
    ("obsidian-dark.toml", include_str!("../../../themes/obsidian-dark.toml")),
    ("obsidian-light.toml", include_str!("../../../themes/obsidian-light.toml")),
    ("silicon-rig-dark.toml", include_str!("../../../themes/silicon-rig-dark.toml")),
    ("silicon-rig-light.toml", include_str!("../../../themes/silicon-rig-light.toml")),
];

/// The text roles a `[fonts]` table names.
const FACE_ROLES: [&str; 4] = ["read", "data", "display", "brand"];
/// Colour keys a theme file may leave out: each has a default (`like` by
/// palette, the highlight's pair by the selection colour, selected text's
/// fill the selection colour itself).
const OPTIONAL: [&str; 4] = ["like", "highlight", "highlight_edge", "text_selected"];

/// Effects that are strengths (0 to 1); the rest are sizes in logical px.
const STRENGTHS: [&str; 7] = ["screen_bloom", "window_glow", "digit_glow", "dim_cap", "press", "term_shade", "probe_shadow"];
/// The largest corner or bevel a theme may ask for.
const MOST_PX: f32 = 24.0;

/// A problem with a theme file: an error keeps it from loading, a
/// warning doesn't.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub error: bool,
    /// The file's name as the user knows it ("green-bench.toml").
    pub file: String,
    pub line: Option<usize>,
    pub text: String,
}

impl std::fmt::Display for Problem {
    /// "green.toml, line 7: colour bench: '#zz1318' isn't #rrggbb".
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}, line {line}: {}", self.file, self.text),
            None => write!(f, "{}: {}", self.file, self.text),
        }
    }
}

/// The largest connector width a theme may ask for (logical px).
const MOST_CONNECTOR_W: f32 = 8.0;

/// Optional `[shape]` overrides in one theme file, before `based-on` fills the rest.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ShapeFile {
    pub connectors: Option<Connectors>,
    pub connector_width: Option<f32>,
    pub corner_radius: Option<f32>,
    pub dot_grid: Option<bool>,
}

/// One theme file's own keys, before `based-on` fills the rest.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThemeFile {
    pub name: String,
    pub look: String,
    pub based_on: Option<String>,
    pub palette: Option<Palette>,
    pub pair: Option<String>,
    pub shape: ShapeFile,
    pub colours: BTreeMap<String, Rgb>,
    pub effects: BTreeMap<String, f32>,
    pub fonts: BTreeMap<String, Vec<String>>,
    pub textures: BTreeMap<String, PathBuf>,
    pub layout: BTreeMap<String, toml::Value>,
}

/// True when `name` is one of the four compiled-in themes.
pub fn is_built_in_name(name: &str) -> bool {
    BUILT_IN.iter().any(|(file, _)| file.strip_suffix(".toml") == Some(name))
}

/// True when `name` is a valid theme identifier (`[a-z0-9-]+`, non-empty).
pub fn valid_theme_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

impl ThemeFile {
    /// Deterministic TOML serialization matching Delve's built-in theme syntax.
    pub fn to_toml(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "name = {}", toml::Value::String(self.name.clone()));
        let _ = writeln!(out, "look = {}", toml::Value::String(self.look.clone()));
        if let Some(base) = &self.based_on {
            let _ = writeln!(out, "based-on = {}", toml::Value::String(base.clone()));
        }
        if let Some(palette) = self.palette {
            let _ = writeln!(out, "palette = {}", toml::Value::String(palette.name().to_string()));
        }
        if let Some(pair) = &self.pair {
            let _ = writeln!(out, "pair = {}", toml::Value::String(pair.clone()));
        }

        if self.shape != ShapeFile::default() {
            out.push_str("\n[shape]\n");
            if let Some(c) = self.shape.connectors {
                let _ = writeln!(out, "connectors = {}", toml::Value::String(c.word().to_string()));
            }
            if let Some(w) = self.shape.connector_width {
                let _ = writeln!(out, "connector_width = {}", fmt_f32(w));
            }
            if let Some(r) = self.shape.corner_radius {
                let _ = writeln!(out, "corner_radius = {}", fmt_f32(r));
            }
            if let Some(dot) = self.shape.dot_grid {
                let _ = writeln!(out, "dot_grid = {dot}");
            }
        }

        if !self.colours.is_empty() {
            out.push_str("\n[colours]\n");
            for (k, [r, g, b]) in &self.colours {
                let _ = writeln!(out, "{k} = \"#{r:02x}{g:02x}{b:02x}\"");
            }
        }

        if !self.effects.is_empty() {
            out.push_str("\n[effects]\n");
            for (k, v) in &self.effects {
                let _ = writeln!(out, "{k} = {}", fmt_f32(*v));
            }
        }

        if !self.fonts.is_empty() {
            out.push_str("\n[fonts]\n");
            for (k, faces) in &self.fonts {
                let list: Vec<String> = faces.iter().map(|f| toml::Value::String(f.clone()).to_string()).collect();
                let _ = writeln!(out, "{k} = [{}]", list.join(", "));
            }
        }

        if !self.textures.is_empty() {
            out.push_str("\n[textures]\n");
            for (k, p) in &self.textures {
                let _ = writeln!(out, "{k} = {}", toml::Value::String(p.to_string_lossy().into_owned()));
            }
        }

        if !self.layout.is_empty() {
            let mut root = toml::Table::new();
            let layout_tbl: toml::Table = self.layout.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            root.insert("layout".into(), toml::Value::Table(layout_tbl));
            if let Ok(rendered) = toml::to_string(&root) {
                out.push('\n');
                out.push_str(&rendered);
            }
        }

        out
    }
}

/// Atomically saves a user [`ThemeFile`] to `dir/<name>.toml`, refusing invalid
/// or built-in theme names.
pub fn save_theme_file(dir: &Path, theme: &ThemeFile) -> Result<PathBuf, String> {
    if !valid_theme_name(&theme.name) {
        return Err(format!("invalid theme name '{}': use lower case letters, digits and dashes", theme.name));
    }
    if is_built_in_name(&theme.name) {
        return Err(format!("cannot overwrite built-in theme '{}'", theme.name));
    }
    fs::create_dir_all(dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let dest = dir.join(format!("{}.toml", theme.name));
    let text = theme.to_toml();
    let seq = THEME_SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".delve-theme-{}-{seq}.tmp", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("can't write {}: {err}", tmp.display()));
    }
    if let Err(err) = fs::rename(&tmp, &dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("can't move {} into {}: {err}", tmp.display(), dest.display()));
    }
    Ok(dest)
}

fn fmt_f32(v: f32) -> String {
    let s = format!("{v}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

/// Where a theme came from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    BuiltIn,
    User(PathBuf),
}

/// A theme as loaded: its file, the whole theme (or why it can't be
/// built), and its contrast failures.
#[derive(Debug, Clone)]
pub struct Entry {
    pub file: ThemeFile,
    pub source: Source,
    pub theme: Result<Theme, String>,
    pub contrast: Vec<String>,
}

/// Every theme Delve knows: the built-in ones, then the user's.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    pub entries: Vec<Entry>,
    pub problems: Vec<Problem>,
}

impl Registry {
    /// The built-in themes alone (read once, then copied).
    pub fn built_in() -> Registry {
        static BUILT: OnceLock<Registry> = OnceLock::new();
        BUILT
            .get_or_init(|| {
                let mut r = Registry::default();
                for (file, text) in BUILT_IN {
                    let (theme, problems) = parse(text, file, None);
                    // Tested: the built-in files read clean.
                    assert!(problems.is_empty(), "built-in theme {file}: {problems:?}");
                    let theme = theme.unwrap_or_else(|| panic!("built-in theme {file} reads"));
                    r.entries.push(Entry { file: theme, source: Source::BuiltIn, theme: Err(String::new()), contrast: Vec::new() });
                }
                r.resolve();
                r
            })
            .clone()
    }

    /// The built-in themes and every `.toml` file in `dir` (the user's
    /// folder), in name order. A missing folder is no themes, not a problem.
    pub fn with_dir(dir: &Path) -> Registry {
        let mut r = Registry::built_in();
        r.load_dir(dir, None);
        r
    }

    /// Reads `dir`'s theme files into this registry, but `skip`.
    fn load_dir(&mut self, dir: &Path, skip: Option<&Path>) {
        let Ok(list) = std::fs::read_dir(dir) else { return };
        let mut paths: Vec<PathBuf> = list.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "toml") && p.is_file()).collect();
        paths.sort();
        for path in paths {
            if skip.is_some_and(|s| same_file(s, &path)) {
                continue;
            }
            self.add_path(&path);
        }
    }

    /// One theme file from disk.
    pub fn add_path(&mut self, path: &Path) {
        let file = file_name(path);
        match std::fs::read_to_string(path) {
            Ok(text) => self.add_from(&file, &text, path.parent(), Source::User(path.to_path_buf())),
            Err(e) => self.problems.push(Problem { error: true, file, line: None, text: format!("can't be read: {e}") }),
        }
    }

    /// A user theme's text, as if from the file `file` in `dir` (where
    /// its textures are). Its problems are kept in `problems`. For tests,
    /// here and in the program's scene (across the crate line since
    /// refactor 2c).
    #[doc(hidden)]
    pub fn add(&mut self, file: &str, text: &str, dir: Option<&Path>) {
        let source = Source::User(dir.unwrap_or(Path::new("")).join(file));
        self.add_from(file, text, dir, source);
    }

    fn add_from(&mut self, file: &str, text: &str, dir: Option<&Path>, source: Source) {
        let (theme, problems) = parse(text, file, dir);
        self.problems.extend(problems);
        let Some(theme) = theme else { return };
        if let Some(other) = self.get(&theme.name) {
            let why = match other.source {
                Source::BuiltIn => format!("{} is a built-in theme's name: this file is skipped (give it a name of its own)", theme.name),
                Source::User(ref path) => format!("{} is already the name of {}: this file is skipped", theme.name, file_name(path)),
            };
            self.problems.push(Problem { error: false, file: file.to_string(), line: line_of(text, None, "name"), text: why });
            return;
        }
        self.entries.push(Entry { file: theme, source, theme: Err(String::new()), contrast: Vec::new() });
        self.resolve();
    }

    /// Builds every entry's whole theme down its `based-on` chain, and
    /// checks its contrast.
    fn resolve(&mut self) {
        let built: Vec<Result<Theme, String>> = (0..self.entries.len()).map(|i| self.build(i)).collect();
        for (entry, theme) in self.entries.iter_mut().zip(built) {
            entry.contrast = theme.as_ref().map(contrast).unwrap_or_default();
            entry.theme = theme;
        }
    }

    /// Entry `i`'s whole theme: its chain of `based-on` from the root
    /// (which lists every key) to it, each file's keys over the last.
    fn build(&self, i: usize) -> Result<Theme, String> {
        let mut chain = vec![i];
        while let Some(base) = &self.entries[*chain.last().unwrap_or(&i)].file.based_on {
            let Some(j) = self.entries.iter().position(|e| &e.file.name == base) else {
                return Err(format!("based-on \"{base}\": no theme has that name"));
            };
            if chain.contains(&j) {
                let names: Vec<&str> = chain.iter().chain([&j]).map(|k| self.entries[*k].file.name.as_str()).collect();
                return Err(format!("based-on makes a loop: {}", names.join(" → ")));
            }
            chain.push(j);
        }
        // A theme belongs to the look that draws it (Living Garden's are
        // Default's).
        let style = Style::parse(&self.entries[i].file.look).map(Style::base).unwrap_or(Style::SiliconRig);
        let is_rig = style == Style::SiliconRig;
        let mut theme = Theme::dark();
        let mut shape = match style {
            Style::Default | Style::LivingGarden => Shape::DEFAULT_LOOK,
            Style::SiliconRig => Shape::default(),
        };
        let (mut colours, mut effects, mut faces, mut textures, mut palette) = (BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), BTreeMap::new(), None);
        // Selected text's fill (9.3e) follows the nearest file that sets
        // `selected` or `text_selected`: one that sets `selected` alone
        // draws its selected text in it, as before the key.
        let mut own_selection = false;
        for k in chain.iter().rev() {
            let file = &self.entries[*k].file;
            if file.colours.contains_key("text_selected") {
                own_selection = false;
            } else if file.colours.contains_key("selected") {
                own_selection = true;
            }
            colours.extend(file.colours.iter().map(|(k, v)| (k.as_str(), *v)));
            effects.extend(file.effects.iter().map(|(k, v)| (k.as_str(), *v)));
            faces.extend(file.fonts.iter().map(|(k, v)| (k.as_str(), v.clone())));
            textures.extend(file.textures.iter().map(|(k, v)| (k.as_str(), v.clone())));
            palette = file.palette.or(palette);
            if let Some(c) = file.shape.connectors {
                shape.connectors = c;
            }
            if let Some(w) = file.shape.connector_width {
                shape.connector_width = w;
            }
            if let Some(r) = file.shape.corner_radius {
                shape.corner_radius = r;
            }
            if let Some(g) = file.shape.dot_grid {
                shape.dot_grid = g;
            }
        }
        let mut missing: Vec<&str> = Vec::new();
        for key in colour_keys() {
            let Some(rgb) = colours.get(key) else {
                // (`like`, added in 10.1c, defaults by palette below, and
                // the highlight's pair (10.2e-2b-2) by the selection, so
                // theme files written before them keep working.)
                if !OPTIONAL.contains(&key) && (is_rig || theme.role_mut(key).is_some()) {
                    missing.push(key);
                }
                continue;
            };
            if let Some(slot) = theme.role_mut(key) {
                *slot = *rgb;
            } else if let Some(slot) = theme.rig.mat.get_mut(key) {
                *slot = *rgb;
            }
        }
        for key in Effects::NAMES {
            match effects.get(key) {
                Some(v) => *theme.rig.fx.get_mut(key).expect("a known key") = *v,
                None if is_rig => missing.push(key),
                None => {}
            }
        }
        let mut face = |role: &'static str| match faces.get(role) {
            Some(list) => intern_list(list),
            None => {
                missing.push(role);
                &[]
            }
        };
        theme.fonts = Fonts { read: face("read"), data: face("data"), display: face("display"), brand: face("brand") };
        match palette {
            Some(p) => theme.palette = p,
            None => missing.push("palette"),
        }
        if !colours.contains_key("like") {
            theme.like = Theme::like_default(theme.palette);
        }
        let (highlight, edge) = Theme::highlight_default(theme.selected);
        if !colours.contains_key("highlight") {
            theme.highlight = highlight;
        }
        if !colours.contains_key("highlight_edge") {
            theme.highlight_edge = edge;
        }
        if own_selection || !colours.contains_key("text_selected") {
            theme.text_selected = theme.selected;
        }
        if !missing.is_empty() {
            let shown: Vec<&str> = missing.iter().take(4).copied().collect();
            let more = if missing.len() > 4 { format!(" and {} more", missing.len() - 4) } else { String::new() };
            return Err(format!("missing {}{more}: give based-on, or list every key", shown.join(", ")));
        }
        theme.name = intern(&self.entries[i].file.name);
        theme.look = style;
        theme.shape = shape;
        theme.textures = intern_textures(&textures);
        Ok(theme.finish())
    }

    pub fn get(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.file.name == name)
    }

    /// Every theme's name, the built-in ones first.
    pub fn names(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.file.name.as_str()).collect()
    }

    /// `name`'s light/dark pair: the theme its `pair` key names, or a
    /// theme whose `pair` names it.
    pub fn pair_of(&self, name: &str) -> Option<&Entry> {
        let own = self.get(name)?.file.pair.as_deref().and_then(|p| self.get(p));
        own.or_else(|| self.entries.iter().find(|e| e.file.pair.as_deref() == Some(name) && e.file.name != name))
    }

    /// The theme to draw for the kept `name` and `palette`: the theme, or
    /// its pair when that's the palette asked for. A name no theme has, or
    /// one that can't be built, draws `DEFAULT`'s family, and the warning
    /// says so.
    pub fn pick(&self, name: &str, palette: Palette) -> (Theme, Option<String>) {
        let (entry, warning) = match self.get(name) {
            Some(Entry { theme: Ok(_), .. }) => (self.get(name), None),
            Some(Entry { theme: Err(why), .. }) => (self.get(DEFAULT), Some(format!("Theme {name} can't be drawn ({why}): showing {DEFAULT}"))),
            None => (self.get(DEFAULT), Some(format!("No theme named {name}: showing {DEFAULT}"))),
        };
        let entry = entry.expect("the default theme is built in");
        let theme = entry.theme.clone().expect("a built theme");
        if theme.palette == palette {
            return (theme, warning);
        }
        match self.pair_of(&entry.file.name).and_then(|p| p.theme.clone().ok()) {
            Some(pair) if pair.palette == palette => (pair, warning),
            _ => (theme, warning),
        }
    }

    /// This registry read again from `dir`: a file that can't be read now
    /// keeps the theme it last gave (its problems still said).
    pub fn reloaded(&self, dir: &Path) -> Registry {
        let mut fresh = Registry::with_dir(dir);
        let mut kept = false;
        // Why each file that reads but can't be built now (a based-on
        // typo, keys missing) was kept as it last built.
        let mut unbuilt = Vec::new();
        for old in &self.entries {
            let Source::User(path) = &old.source else { continue };
            let file = file_name(path);
            let failed = fresh.problems.iter().any(|p| p.error && p.file == file);
            match fresh.entries.iter().position(|e| e.file.name == old.file.name) {
                None if failed => {
                    fresh.entries.push(old.clone());
                    kept = true;
                }
                Some(i) if old.theme.is_ok() && matches!(&fresh.entries[i].source, Source::User(p) if file_name(p) == file) => {
                    if let Err(why) = &fresh.entries[i].theme {
                        unbuilt.push(Problem { error: true, file, line: None, text: format!("can't be drawn: {why}") });
                        fresh.entries[i] = old.clone();
                        kept = true;
                    }
                }
                _ => {}
            }
        }
        if kept {
            fresh.resolve();
        }
        fresh.problems.extend(unbuilt);
        fresh
    }

    /// The themes that can be drawn (the Theme row's chips), in order.
    pub fn drawable(&self) -> Vec<&str> {
        self.entries.iter().filter(|e| e.theme.is_ok()).map(|e| e.file.name.as_str()).collect()
    }

    /// Every problem: each file's (`problems`), then each of the user files
    /// that reads but can't be built (a based-on no theme has, a loop,
    /// keys missing), as "can't be drawn".
    pub fn all_problems(&self) -> Vec<Problem> {
        let unbuilt = self.entries.iter().filter_map(|e| match (&e.source, &e.theme) {
            (Source::User(path), Err(why)) => Some(Problem { error: true, file: file_name(path), line: None, text: format!("can't be drawn: {why}") }),
            _ => None,
        });
        self.problems.iter().cloned().chain(unbuilt).collect()
    }
}

/// What `delve theme check` found in one file.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// Its problems reading it (errors and warnings).
    pub problems: Vec<Problem>,
    /// Why it can't be built (a based-on no theme has, a loop, keys
    /// missing), when it read.
    pub unbuilt: Option<String>,
    /// Its failing contrast pairs.
    pub contrast: Vec<String>,
    /// The whole theme, when it builds.
    pub theme: Option<Theme>,
}

impl Report {
    pub fn clean(&self) -> bool {
        self.problems.is_empty() && self.unbuilt.is_none() && self.contrast.is_empty() && self.theme.is_some()
    }
}

/// Checks the theme file at `path`, with the built-in themes and the
/// other theme files in its folder (its `based-on` may name one).
pub fn check(path: &Path) -> Report {
    let mut r = Registry::built_in();
    // A built-in theme's own file (`themes/silicon-rig-dark.toml`, as
    // compiled in) is checked as that theme, not skipped for its name.
    let text = std::fs::read_to_string(path).unwrap_or_default();
    if let Some((file, _)) = BUILT_IN.iter().find(|(_, built)| *built == text) {
        let entry = r.entries.iter().find(|e| matches!(e.source, Source::BuiltIn) && format!("{}.toml", e.file.name) == *file);
        if let Some(Entry { theme: Ok(theme), contrast, .. }) = entry {
            return Report { theme: Some(theme.clone()), contrast: contrast.clone(), ..Report::default() };
        }
    }
    if let Some(dir) = path.parent() {
        r.load_dir(dir, Some(path));
    }
    // Only this file's problems count, not its neighbours'.
    r.problems.clear();
    r.add_path(path);
    let mut report = Report { problems: r.problems.clone(), ..Report::default() };
    let entry = r.entries.iter().find(|e| matches!(&e.source, Source::User(p) if same_file(p, path)));
    if let Some(entry) = entry {
        match &entry.theme {
            Ok(theme) => {
                report.theme = Some(theme.clone());
                report.contrast = entry.contrast.clone();
            }
            Err(why) => report.unbuilt = Some(why.clone()),
        }
    }
    report
}

/// The swatch sheet of one theme: every role and material, every contrast
/// check (the theme's and its look's own), and the pairs kept apart.
pub fn swatches(engine: &mut crate::text::TextEngine, theme: &Theme) -> (u32, u32, Vec<u8>) {
    let roles = if theme.look == Style::SiliconRig { theme.rig.mat.values() } else { Vec::new() };
    let checks = crate::looks::built(theme.look).map(|l| l.material_checks(theme)).unwrap_or_default();
    let column = crate::theme::Column {
        title: format!("{} ({}) · roles{}", theme.name, theme.palette.name(), if roles.is_empty() { "" } else { ", then the rig's materials" }),
        theme: theme.clone(),
        roles,
        checks,
    };
    crate::theme::swatch_sheet_of(engine, &[column])
}

/// A built-in theme, silicon-rig-dark or silicon-rig-light.
pub fn built_in_theme(palette: Palette) -> Theme {
    static THEMES: OnceLock<[Theme; 2]> = OnceLock::new();
    let [dark, light] = THEMES.get_or_init(|| {
        let r = Registry::built_in();
        let get = |name: &str| r.get(name).and_then(|e| e.theme.clone().ok()).unwrap_or_else(|| panic!("built-in theme {name} builds"));
        [get("silicon-rig-dark"), get("silicon-rig-light")]
    });
    match palette {
        Palette::Dark => dark.clone(),
        Palette::Light => light.clone(),
    }
}

/// A built-in Deep Obsidian theme, obsidian-dark or obsidian-light.
pub fn built_in_obsidian(palette: Palette) -> Theme {
    static THEMES: OnceLock<[Theme; 2]> = OnceLock::new();
    let [dark, light] = THEMES.get_or_init(|| {
        let r = Registry::built_in();
        let get = |name: &str| r.get(name).and_then(|e| e.theme.clone().ok()).unwrap_or_else(|| panic!("built-in theme {name} builds"));
        [get("obsidian-dark"), get("obsidian-light")]
    });
    match palette {
        Palette::Dark => dark.clone(),
        Palette::Light => light.clone(),
    }
}

/// Every `[colours]` key: the theme's roles, then Silicon rig's materials.
pub fn colour_keys() -> Vec<&'static str> {
    Theme::dark().roles().into_iter().map(|(name, _)| name).chain(Mat::NAMES.iter().copied()).collect()
}

/// The look a theme names.
fn look_of(word: &str) -> Option<&'static dyn Look> {
    Style::parse(word).and_then(crate::looks::built)
}

/// Every contrast pair `theme` fails, by name: the theme's roles
/// (`Theme::checks`) and its look's own materials (`material_checks`).
/// "led on glass: 3.1:1, needs 4.5" (the ratio rounded down).
pub fn contrast(theme: &Theme) -> Vec<String> {
    let look = crate::looks::built(theme.look);
    let checks = theme.checks().into_iter().chain(look.map(|l| l.material_checks(theme)).unwrap_or_default());
    let mut out: Vec<String> = Vec::new();
    for check in checks.filter(|c| !c.passes()) {
        let line = format!("{} on {}: {:.1}:1, needs {}", check.fg.0, check.bg.0, (check.ratio() * 10.0).floor() / 10.0, check.kind.needs());
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

/// User's theme folder: `$XDG_CONFIG_HOME/delve/themes`, or
/// `~/.config/delve/themes`. (Linux's place for it; the one spot that
/// knows.)
pub fn user_dir() -> PathBuf {
    let home = || std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".config");
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(home).join("delve/themes")
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string())
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// A face list kept once (`Fonts` holds `&'static` lists).
fn intern_list(list: &[String]) -> &'static [&'static str] {
    static LISTS: OnceLock<Mutex<HashMap<Vec<String>, &'static [&'static str]>>> = OnceLock::new();
    let mut lists = LISTS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = lists.get(list) {
        return kept;
    }
    let kept: &'static [&'static str] = Box::leak(list.iter().map(|w| intern(w)).collect::<Vec<_>>().into_boxed_slice());
    lists.insert(list.to_vec(), kept);
    kept
}

/// A theme's textures kept once: (name, path).
fn intern_textures(map: &BTreeMap<&str, PathBuf>) -> &'static [(&'static str, &'static str)] {
    if map.is_empty() {
        return &[];
    }
    type Textures = &'static [(&'static str, &'static str)];
    type Sets = Mutex<HashMap<Vec<(String, String)>, Textures>>;
    static SETS: OnceLock<Sets> = OnceLock::new();
    let key: Vec<(String, String)> = map.iter().map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned())).collect();
    let mut sets = SETS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = sets.get(&key) {
        return kept;
    }
    let kept: &'static [(&'static str, &'static str)] = Box::leak(key.iter().map(|(k, v)| (intern(k), intern(v))).collect::<Vec<_>>().into_boxed_slice());
    sets.insert(key, kept);
    kept
}

/// `word` as a `&'static str`, kept once however often it's asked for (a
/// theme's name and faces are read again on every save of its file).
pub fn intern(word: &str) -> &'static str {
    use std::collections::HashSet;
    use std::sync::{Mutex, OnceLock};
    static WORDS: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut words = WORDS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(kept) = words.get(word) {
        return kept;
    }
    let kept: &'static str = Box::leak(word.to_string().into_boxed_str());
    words.insert(kept);
    kept
}

/// User's theme folder, as last looked at: each `.toml` file's name, size
/// and time, so a save shows as a change.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    pub dir: PathBuf,
    seen: Vec<(PathBuf, u64, Option<std::time::SystemTime>)>,
    /// When to look next (about once a second).
    pub next: Option<std::time::Instant>,
}

/// How often the window looks at the user's theme folder.
pub const WATCH_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

impl Watch {
    /// Watching `dir` from how it is now.
    pub fn new(dir: PathBuf) -> Watch {
        let mut watch = Watch { dir, seen: Vec::new(), next: None };
        watch.seen = watch.look();
        watch
    }

    fn look(&self) -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
        let Ok(list) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let mut out: Vec<_> = list
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "toml"))
            .filter_map(|e| e.metadata().ok().map(|m| (e.path(), m.len(), m.modified().ok())))
            .collect();
        out.sort();
        out
    }

    /// Whether a theme file was saved, added or removed since last asked.
    pub fn changed(&mut self) -> bool {
        let now = self.look();
        if now == self.seen {
            return false;
        }
        self.seen = now;
        true
    }
}

/// Reads one file's text (`file` its name, `dir` its folder, for its
/// textures). None when it can't be used at all: not TOML, no name or
/// look, a bad colour, a bad number. Unknown keys are warnings.
pub fn parse(text: &str, file: &str, dir: Option<&Path>) -> (Option<ThemeFile>, Vec<Problem>) {
    let mut problems = Vec::new();
    let table = match toml::from_str::<toml::Table>(text) {
        Ok(table) => table,
        Err(e) => {
            let line = e.span().map(|s| text[..s.start.min(text.len())].matches('\n').count() + 1);
            problems.push(Problem { error: true, file: file.into(), line, text: format!("not TOML: {}", e.message().trim()) });
            return (None, problems);
        }
    };
    let mut out = ThemeFile::default();
    let error = |problems: &mut Vec<Problem>, line: Option<usize>, text: String| problems.push(Problem { error: true, file: file.into(), line, text });
    let warn = |problems: &mut Vec<Problem>, line: Option<usize>, text: String| problems.push(Problem { error: false, file: file.into(), line, text });
    let string = |key: &str| table.get(key).map(|v| v.as_str().map(str::to_string).ok_or(format!("{key} needs to be in quotes, like {key} = \"…\"")));
    for (key, value) in &table {
        let line = line_of(text, None, key);
        match key.as_str() {
            "name" | "look" | "based-on" | "palette" | "pair" => {}
            "colours" | "effects" | "fonts" | "textures" | "shape" | "layout" if value.is_table() => {}
            "colours" | "effects" | "fonts" | "textures" | "shape" | "layout" => error(&mut problems, line, format!("{key} needs to be a table: [{key}] on its own line")),
            _ => warn(&mut problems, line, format!("unknown key {key}: left out (keys: name, look, based-on, palette, pair, [shape], [colours], [effects], [fonts], [textures], [layout])")),
        }
    }
    match string("name") {
        Some(Ok(name)) if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') => out.name = name,
        Some(Ok(name)) => error(&mut problems, line_of(text, None, "name"), format!("name \"{name}\": use lower case letters, digits and dashes")),
        Some(Err(why)) => error(&mut problems, line_of(text, None, "name"), why),
        None => error(&mut problems, None, "no name: name = \"my-theme\"".into()),
    }
    match string("look") {
        Some(Ok(look)) if look_of(&look).is_some() => out.look = look,
        Some(Ok(look)) => {
            let known: Vec<&str> = Style::ALL.iter().map(|s| s.word()).collect();
            error(&mut problems, line_of(text, None, "look"), format!("look \"{look}\" isn't one Delve has ({})", known.join(", ")));
        }
        Some(Err(why)) => error(&mut problems, line_of(text, None, "look"), why),
        None => error(&mut problems, None, "no look: look = \"default\"".into()),
    }
    match string("based-on") {
        Some(Ok(base)) => out.based_on = Some(base),
        Some(Err(why)) => error(&mut problems, line_of(text, None, "based-on"), why),
        None => {}
    }
    match string("pair") {
        Some(Ok(pair)) => out.pair = Some(pair),
        Some(Err(why)) => error(&mut problems, line_of(text, None, "pair"), why),
        None => {}
    }
    match string("palette") {
        Some(Ok(word)) => match Palette::parse(&word) {
            Some(p) => out.palette = Some(p),
            None => error(&mut problems, line_of(text, None, "palette"), format!("palette \"{word}\": dark or light")),
        },
        Some(Err(why)) => error(&mut problems, line_of(text, None, "palette"), why),
        None => {}
    }
    if let Some(shape) = table.get("shape").and_then(|v| v.as_table()) {
        for (key, value) in shape {
            let line = line_of(text, Some("shape"), key);
            match key.as_str() {
                "connectors" => match value.as_str().and_then(Connectors::parse) {
                    Some(c) => out.shape.connectors = Some(c),
                    None => error(&mut problems, line, format!("shape connectors: {} isn't \"curved\" or \"orthogonal\"", shown(value))),
                },
                "connector_width" => match value.as_float().or_else(|| value.as_integer().map(|i| i as f64)).map(|v| v as f32) {
                    Some(v) if v > 0.0 && v <= MOST_CONNECTOR_W => out.shape.connector_width = Some(v),
                    _ => error(&mut problems, line, format!("shape connector_width: {} isn't a number from > 0 to {MOST_CONNECTOR_W}", shown(value))),
                },
                "corner_radius" => match value.as_float().or_else(|| value.as_integer().map(|i| i as f64)).map(|v| v as f32) {
                    Some(v) if (0.0..=MOST_PX).contains(&v) => out.shape.corner_radius = Some(v),
                    _ => error(&mut problems, line, format!("shape corner_radius: {} isn't a number from 0 to {MOST_PX}", shown(value))),
                },
                "dot_grid" => match value.as_bool() {
                    Some(b) => out.shape.dot_grid = Some(b),
                    None => error(&mut problems, line, format!("shape dot_grid: {} isn't true or false", shown(value))),
                },
                _ => warn(&mut problems, line, format!("unknown shape key {key}: left out (connectors, connector_width, corner_radius, dot_grid)")),
            }
        }
    }
    let known_colours = colour_keys();
    if let Some(colours) = table.get("colours").and_then(|v| v.as_table()) {
        for (key, value) in colours {
            let line = line_of(text, Some("colours"), key);
            if !known_colours.contains(&key.as_str()) {
                warn(&mut problems, line, format!("unknown colour {key}: left out"));
                continue;
            }
            match value.as_str().and_then(hex) {
                Some(rgb) => {
                    out.colours.insert(key.clone(), rgb);
                }
                None => error(&mut problems, line, format!("colour {key}: {} isn't #rrggbb", shown(value))),
            }
        }
    }
    if let Some(effects) = table.get("effects").and_then(|v| v.as_table()) {
        for (key, value) in effects {
            let line = line_of(text, Some("effects"), key);
            if !Effects::NAMES.contains(&key.as_str()) {
                warn(&mut problems, line, format!("unknown effect {key}: left out"));
                continue;
            }
            let strength = STRENGTHS.contains(&key.as_str());
            let most = if strength { 1.0 } else { MOST_PX };
            match value.as_float().or_else(|| value.as_integer().map(|i| i as f64)).map(|v| v as f32) {
                Some(v) if (0.0..=most).contains(&v) => {
                    out.effects.insert(key.clone(), v);
                }
                _ => error(&mut problems, line, format!("effect {key}: {} isn't a number from 0 to {most}", shown(value))),
            }
        }
    }
    if let Some(fonts) = table.get("fonts").and_then(|v| v.as_table()) {
        for (key, value) in fonts {
            let line = line_of(text, Some("fonts"), key);
            if !FACE_ROLES.contains(&key.as_str()) {
                warn(&mut problems, line, format!("unknown font role {key}: left out (read, data, display, brand)"));
                continue;
            }
            let faces: Option<Vec<String>> = value.as_array().and_then(|a| a.iter().map(|f| f.as_str().map(str::to_string)).collect());
            match faces {
                Some(faces) if !faces.is_empty() => {
                    out.fonts.insert(key.clone(), faces);
                }
                _ => error(&mut problems, line, format!("fonts {key}: a list of face names, like [\"IBM Plex Sans\", \"Noto Sans\"]")),
            }
        }
    }
    if let Some(textures) = table.get("textures").and_then(|v| v.as_table()) {
        let names: Vec<&str> = look_of(&out.look).map(|l| l.textures().iter().map(|t| t.name).collect()).unwrap_or_default();
        for (key, value) in textures {
            let line = line_of(text, Some("textures"), key);
            if !names.contains(&key.as_str()) {
                warn(&mut problems, line, format!("unknown texture {key}: left out ({})", names.join(", ")));
                continue;
            }
            let Some(path) = value.as_str() else {
                error(&mut problems, line, format!("texture {key}: a PNG file's path in quotes"));
                continue;
            };
            let path = dir.map(|d| d.join(path)).unwrap_or_else(|| PathBuf::from(path));
            if !path.is_file() {
                warn(&mut problems, line, format!("texture {key}: no file {}; the look's own is used", path.display()));
                continue;
            }
            out.textures.insert(key.clone(), path);
        }
    }
    if let Some(layout) = table.get("layout").and_then(|v| v.as_table()) {
        for (key, value) in layout {
            out.layout.insert(key.clone(), value.clone());
        }
    }
    if problems.iter().any(|p| p.error) {
        return (None, problems);
    }
    (Some(out), problems)
}

/// "#rrggbb" (or "#RRGGBB") to a colour.
fn hex(word: &str) -> Option<Rgb> {
    let digits = word.trim().strip_prefix('#')?;
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// A value as the file has it, for a problem's words.
fn shown(value: &toml::Value) -> String {
    match value.as_str() {
        Some(s) => s.to_string(),
        None => value.to_string(),
    }
}

/// The line (from 1) where `key` is set in `table` (None: the top), as
/// the file has it. (`toml` doesn't keep where a value was.)
fn line_of(text: &str, table: Option<&str>, key: &str) -> Option<usize> {
    let mut current: Option<String> = None;
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if let Some(head) = line.strip_prefix('[') {
            current = head.split(']').next().map(|h| h.trim().to_string());
            continue;
        }
        if current.as_deref() != table {
            continue;
        }
        let Some((left, _)) = line.split_once('=') else { continue };
        if left.trim().trim_matches('"') == key {
            return Some(i + 1);
        }
    }
    None
}

#[cfg(test)]
#[path = "themes_like_tests.rs"]
mod like_tests;

#[cfg(test)]
#[path = "themes_highlight_tests.rs"]
mod highlight_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(files: &[(&str, &str)]) -> Registry {
        let mut r = Registry::built_in();
        for (file, text) in files {
            r.add(file, text, None);
        }
        r
    }

    fn theme(r: &Registry, name: &str) -> Theme {
        r.get(name).unwrap_or_else(|| panic!("{name} loads: {:?}", r.problems)).theme.clone().unwrap_or_else(|why| panic!("{name} builds: {why}"))
    }

    const WARM: &str = "name = \"warm\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[colours]\nled = \"#ff7a3c\"\nbench = \"#101318\"\n";
    const WARMER: &str = "name = \"warmer\"\nlook = \"silicon-rig\"\nbased-on = \"warm\"\n\n[colours]\ncab = \"#202020\"\n\n[effects]\nscreen_bloom = 0.05\n";

    /// a theme lists only what it changes from
    /// `based-on`; the rest is inherited, down a chain.
    #[test]
    fn based_on_inherits_and_a_key_in_the_file_wins_down_a_chain() {
        let r = reg(&[("warm.toml", WARM), ("warmer.toml", WARMER)]);
        let dark = theme(&r, "silicon-rig-dark");
        let warm = theme(&r, "warm");
        assert_eq!(warm.rig.mat.led, [0xff, 0x7a, 0x3c], "the file's key wins");
        assert_eq!(warm.bench, [0x10, 0x13, 0x18], "a role too");
        assert_eq!(warm.rig.mat.glass, dark.rig.mat.glass, "the rest inherited");
        assert_eq!((warm.die, warm.palette, warm.fonts), (dark.die, dark.palette, dark.fonts));
        let warmer = theme(&r, "warmer");
        assert_eq!(warmer.rig.mat.led, [0xff, 0x7a, 0x3c], "two down the chain");
        assert_eq!(warmer.rig.mat.cab, [0x20, 0x20, 0x20]);
        assert_eq!(warmer.rig.fx.screen_bloom, 0.05);
        assert_eq!(warmer.rig.fx.window_glow, dark.rig.fx.window_glow);
        assert_eq!(warmer.name, "warmer");
    }

    #[test]
    fn a_based_on_loop_is_an_error_not_a_hang() {
        let a = "name = \"loop-a\"\nlook = \"silicon-rig\"\nbased-on = \"loop-b\"\n";
        let b = "name = \"loop-b\"\nlook = \"silicon-rig\"\nbased-on = \"loop-a\"\n";
        let r = reg(&[("a.toml", a), ("b.toml", b)]);
        for name in ["loop-a", "loop-b"] {
            let why = r.get(name).expect("listed").theme.clone().expect_err("can't be built");
            assert!(why.contains("loop"), "{name}: {why}");
        }
        // A based-on that names no theme is an error too.
        let r = reg(&[("c.toml", "name = \"orphan\"\nlook = \"silicon-rig\"\nbased-on = \"nobody\"\n")]);
        assert!(r.get("orphan").expect("listed").theme.clone().expect_err("can't be built").contains("nobody"));
    }

    #[test]
    fn an_unknown_key_is_a_warning_naming_it() {
        let text = format!("{WARM}sparkle = \"#ffffff\"\n\n[effects]\nwobble = 2.0\n");
        let r = reg(&[("warm.toml", &text)]);
        assert!(r.get("warm").is_some_and(|e| e.theme.is_ok()), "it still loads");
        let warnings: Vec<_> = r.problems.iter().filter(|p| !p.error).collect();
        for key in ["sparkle", "wobble"] {
            assert!(warnings.iter().any(|p| p.text.contains(key) && p.file == "warm.toml" && p.line.is_some()), "{key} named: {:?}", r.problems);
        }
        assert!(r.problems.iter().all(|p| !p.error), "no errors: {:?}", r.problems);
    }

    #[test]
    fn a_bad_colour_is_an_error_naming_its_line() {
        // Line 7: the second colour.
        let text = "name = \"warm\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[colours]\nled = \"#ff7a3c\"\nbench = \"#zz1318\"\n";
        let (file, problems) = parse(text, "warm.toml", None);
        assert!(file.is_none(), "it doesn't load");
        let bad = problems.iter().find(|p| p.error).expect("an error");
        assert_eq!(bad.line, Some(7), "{bad:?}");
        assert!(bad.text.contains("bench") && bad.text.contains("#zz1318"), "{bad:?}");
        // Not TOML at all: an error with its line too.
        let (file, problems) = parse("name = \"x\"\nlook = [\n", "x.toml", None);
        assert!(file.is_none() && problems.iter().any(|p| p.error && p.line.is_some()), "{problems:?}");
        // And the registry leaves it out, saying why.
        let r = reg(&[("warm.toml", text)]);
        assert!(r.get("warm").is_none());
        assert!(r.problems.iter().any(|p| p.error && p.file == "warm.toml" && p.line == Some(7)));
    }

    /// A theme that fails a contrast pair still loads; the pair is named,
    /// with its ratio and what it needs. The built-in ones fail none.
    #[test]
    fn a_failing_contrast_pair_loads_and_is_named_with_its_ratio() {
        let dim_led = "name = \"dim-led\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[colours]\nled = \"#401010\"\n";
        let r = reg(&[("dim-led.toml", dim_led)]);
        let entry = r.get("dim-led").expect("it loads");
        assert!(entry.theme.is_ok());
        let led = entry.contrast.iter().find(|c| c.starts_with("led on glass:")).unwrap_or_else(|| panic!("named: {:?}", entry.contrast));
        assert!(led.contains(":1, needs 4.5"), "{led}");
        for name in ["silicon-rig-dark", "silicon-rig-light"] {
            assert_eq!(r.get(name).expect("built in").contrast, Vec::<String>::new(), "{name}");
        }
    }

    #[test]
    fn the_built_in_pair_is_dark_and_light() {
        let r = Registry::built_in();
        assert_eq!(r.pair_of("silicon-rig-dark").map(|e| e.file.name.as_str()), Some("silicon-rig-light"));
        assert_eq!(r.pair_of("silicon-rig-light").map(|e| e.file.name.as_str()), Some("silicon-rig-dark"));
        assert_eq!(theme(&r, "silicon-rig-light").palette, Palette::Light);
        // A user theme with a built-in's name is skipped with a warning.
        let r = reg(&[("mine.toml", "name = \"silicon-rig-dark\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-light\"\n")]);
        assert_eq!(theme(&r, "silicon-rig-dark").palette, Palette::Dark, "the built-in stays");
        assert!(r.problems.iter().any(|p| !p.error && p.file == "mine.toml" && p.text.contains("built-in")), "{:?}", r.problems);
    }

    #[test]
    fn obsidian_built_in_themes_load_cleanly_and_pass_contrast() {
        let r = Registry::built_in();
        assert!(r.problems.is_empty(), "built-in problems: {:?}", r.problems);
        for (name, palette) in [("obsidian-dark", Palette::Dark), ("obsidian-light", Palette::Light)] {
            let entry = r.get(name).unwrap_or_else(|| panic!("{name} is built in"));
            let t = entry.theme.clone().unwrap_or_else(|why| panic!("{name} builds: {why}"));
            assert_eq!(t.palette, palette, "{name} palette");
            assert_eq!(contrast(&t), Vec::<String>::new(), "{name} contrast");
        }
    }

    #[test]
    fn obsidian_pair_and_default_look_are_wired() {
        let r = Registry::built_in();
        let dark = r.get("obsidian-dark").expect("obsidian-dark is built in");
        let light = r.get("obsidian-light").expect("obsidian-light is built in");
        assert_eq!(dark.file.look, "default");
        assert_eq!(light.file.look, "default");
        assert_eq!(r.pair_of("obsidian-dark").map(|e| e.file.name.as_str()), Some("obsidian-light"));
        assert_eq!(r.pair_of("obsidian-light").map(|e| e.file.name.as_str()), Some("obsidian-dark"));
        assert_eq!(Style::parse("default"), Some(Style::Default));
        assert_eq!(Style::parse("silicon-rig"), Some(Style::SiliconRig));
        assert_eq!(Style::ALL.len(), 3, "Default, SiliconRig and LivingGarden in Style::ALL");
        assert_eq!(Style::Default.next(), Style::SiliconRig);
        assert_eq!(Style::SiliconRig.next(), Style::LivingGarden);
        assert_eq!(Style::LivingGarden.next(), Style::Default);
    }

    #[test]
    fn shape_keys_inherit_and_fall_back_to_look_defaults() {
        let r = Registry::built_in();
        let rig = theme(&r, "silicon-rig-dark");
        assert_eq!(rig.shape, Shape::default());
        assert_eq!(rig.shape, Shape { connectors: Connectors::Orthogonal, connector_width: 1.25, corner_radius: 0.0, dot_grid: true });

        let obs = theme(&r, "obsidian-dark");
        assert_eq!(obs.shape, Shape::DEFAULT_LOOK);
        // The Default look's built-in themes draw no dot grid (Dec 16 2026); Silicon rig keeps its dots.
        assert_eq!(obs.shape, Shape { connectors: Connectors::Curved, connector_width: 1.25, corner_radius: 8.0, dot_grid: false });
        assert_eq!(theme(&r, "obsidian-light").shape, Shape::DEFAULT_LOOK);
        assert!(theme(&r, "silicon-rig-light").shape.dot_grid);

        let ortho_obs = "name = \"obsidian-ortho\"\nlook = \"default\"\nbased-on = \"obsidian-dark\"\n\n[shape]\nconnectors = \"orthogonal\"\ndot_grid = false\n";
        let child = "name = \"obsidian-child\"\nlook = \"default\"\nbased-on = \"obsidian-ortho\"\n\n[shape]\ncorner_radius = 4.0\n";
        let r = reg(&[("ortho.toml", ortho_obs), ("child.toml", child)]);
        let o = theme(&r, "obsidian-ortho");
        assert_eq!(o.shape, Shape { connectors: Connectors::Orthogonal, connector_width: 1.25, corner_radius: 8.0, dot_grid: false });
        let c = theme(&r, "obsidian-child");
        assert_eq!(c.shape, Shape { connectors: Connectors::Orthogonal, connector_width: 1.25, corner_radius: 4.0, dot_grid: false });
    }

    #[test]
    fn shape_table_parses_and_validates() {
        let curved = "name = \"s-curved\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[shape]\nconnectors = \"curved\"\nconnector_width = 1.5\ncorner_radius = 8.0\ndot_grid = false\n";
        let (file, problems) = parse(curved, "s-curved.toml", None);
        assert!(file.is_some(), "valid curved [shape] parses: {problems:?}");
        assert!(problems.is_empty(), "no warnings/errors on valid [shape]: {problems:?}");

        let ortho = "name = \"s-ortho\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[shape]\nconnectors = \"orthogonal\"\nconnector_width = 2.0\ncorner_radius = 0\ndot_grid = true\n";
        let (file, problems) = parse(ortho, "s-ortho.toml", None);
        assert!(file.is_some() && problems.is_empty(), "valid orthogonal [shape]: {problems:?}");

        let bad_conn = "name = \"bad-conn\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[shape]\nconnectors = \"zigzag\"\n";
        let (file, problems) = parse(bad_conn, "bad-conn.toml", None);
        assert!(file.is_none() && problems.iter().any(|p| p.error), "unknown connectors is an error: {problems:?}");

        for bad_radius in [-1.0, 25.0] {
            let text = format!("name = \"bad-rad\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[shape]\ncorner_radius = {bad_radius}\n");
            let (file, problems) = parse(&text, "bad-rad.toml", None);
            assert!(file.is_none() && problems.iter().any(|p| p.error), "corner_radius {bad_radius} is an error: {problems:?}");
        }

        for bad_width in [0.0, -0.5, 9.0] {
            let text = format!("name = \"bad-w\"\nlook = \"silicon-rig\"\nbased-on = \"silicon-rig-dark\"\n\n[shape]\nconnector_width = {bad_width}\n");
            let (file, problems) = parse(&text, "bad-w.toml", None);
            assert!(file.is_none() && problems.iter().any(|p| p.error), "connector_width {bad_width} is an error: {problems:?}");
        }
    }

    #[test]
    fn silicon_rig_built_in_themes_remain_clean() {
        let r = Registry::built_in();
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        for name in ["silicon-rig-dark", "silicon-rig-light"] {
            let entry = r.get(name).unwrap_or_else(|| panic!("{name} is built in"));
            let t = entry.theme.clone().unwrap_or_else(|why| panic!("{name}: {why}"));
            assert_eq!(contrast(&t), Vec::<String>::new(), "{name}");
        }
    }

    #[test]
    fn parse_accepts_optional_layout_table_without_warnings() {
        let text = "name = \"custom-layout\"\nlook = \"default\"\nbased-on = \"obsidian-dark\"\n\n[layout]\nside_placement = \"left\"\nside_pane_width = 440\nshow_key_bar = false\n";
        let (file, problems) = parse(text, "custom-layout.toml", None);
        assert!(file.is_some(), "theme with [layout] table should parse: {problems:?}");
        assert!(problems.is_empty(), "optional [layout] table must not warn or error: {problems:?}");
    }

    #[test]
    fn parse_rejects_non_table_layout_with_error() {
        let text = "name = \"bad-layout\"\nlook = \"default\"\nbased-on = \"obsidian-dark\"\nlayout = \"left\"\n";
        let (file, problems) = parse(text, "bad-layout.toml", None);
        assert!(file.is_none(), "non-table layout must be rejected");
        assert!(
            problems.iter().any(|p| p.error && p.text.contains("layout")),
            "expected error mentioning layout, got {problems:?}"
        );
    }

    #[test]
    fn theme_file_to_toml_round_trips_built_ins_and_custom_with_layout() {
        let r = Registry::built_in();
        for name in ["obsidian-dark", "obsidian-light", "silicon-rig-dark", "silicon-rig-light"] {
            let entry = r.get(name).unwrap_or_else(|| panic!("{name} is built in"));
            let orig_theme = entry.theme.clone().unwrap();
            let toml_text = entry.file.to_toml();
            let (reparsed, problems) = parse(&toml_text, &format!("{name}.toml"), None);
            assert!(problems.is_empty(), "{name} round-trip problems: {problems:?}\n{toml_text}");
            let mut renamed = reparsed.expect("reparsed built-in");
            renamed.name = format!("copy-{name}");
            let copy_toml = renamed.to_toml();
            let reg2 = reg(&[("copy.toml", &copy_toml)]);
            assert!(reg2.problems.is_empty(), "{name} copy problems: {:?}", reg2.problems);
            let mut copy_theme = theme(&reg2, &renamed.name);
            copy_theme.name = orig_theme.name;
            assert_eq!(copy_theme, orig_theme, "{name} resolved theme matches");
            assert_eq!(contrast(&copy_theme), contrast(&orig_theme), "{name} contrast matches");
        }

        // Custom theme with [shape] + [colours] + [effects] + [layout].
        let custom_src = r##"
name = "studio-custom"
look = "silicon-rig"
based-on = "silicon-rig-dark"
palette = "dark"
pair = "silicon-rig-light"

[shape]
connectors = "curved"
connector_width = 2.0
corner_radius = 6.0
dot_grid = false

[colours]
led = "#5cff7a"

[effects]
screen_bloom = 0.08

[layout]
side_placement = "left"
side_pane_width = 440
show_key_bar = false
card_density = "compact"
"##;
        let (parsed, problems) = parse(custom_src, "studio-custom.toml", None);
        assert!(problems.is_empty(), "{problems:?}");
        let file = parsed.unwrap();
        assert_eq!(file.layout.get("side_placement").and_then(|v| v.as_str()), Some("left"));
        assert_eq!(file.layout.get("side_pane_width").and_then(|v| v.as_integer()), Some(440));
        assert_eq!(file.layout.get("show_key_bar").and_then(|v| v.as_bool()), Some(false));

        let serialized = file.to_toml();
        let (reparsed, problems2) = parse(&serialized, "studio-custom.toml", None);
        assert!(problems2.is_empty(), "round-trip problems: {problems2:?}\n{serialized}");
        assert_eq!(reparsed.unwrap(), file);
    }

    #[test]
    fn theme_file_to_toml_round_trips_nested_tables_and_quoted_keys_in_layout() {
        let src = r#"
name = "nested-layout-theme"
look = "default"
based-on = "obsidian-dark"

[layout]
side_placement = "left"
"a.b" = 1

[layout.extra]
x = 1
label = "hello"
"#;
        let (parsed, problems) = parse(src, "nested-layout-theme.toml", None);
        assert!(problems.is_empty(), "initial parse problems: {problems:?}");
        let file = parsed.unwrap();
        let serialized = file.to_toml();
        let (reparsed, problems2) = parse(&serialized, "nested-layout-theme.toml", None);
        assert!(problems2.is_empty(), "round-trip problems: {problems2:?}\n{serialized}");
        assert_eq!(reparsed.unwrap(), file);
    }

    #[test]
    fn save_theme_file_writes_atomically_and_refuses_built_in_or_invalid_names() {
        let dir = delve::testdir::TestDir::new("theme-save");
        for built_in in ["obsidian-dark", "obsidian-light", "silicon-rig-dark", "silicon-rig-light"] {
            let tf = ThemeFile { name: built_in.into(), look: "default".into(), ..ThemeFile::default() };
            let err = save_theme_file(&dir, &tf).unwrap_err();
            assert!(err.contains("built-in"), "{built_in}: {err}");
        }
        for bad in ["", "BadName", "has space", "../escape"] {
            let tf = ThemeFile { name: bad.into(), look: "default".into(), ..ThemeFile::default() };
            assert!(save_theme_file(&dir, &tf).is_err(), "invalid name '{bad}' must be rejected");
        }

        let mut tf = Registry::built_in().get("obsidian-dark").unwrap().file.clone();
        tf.name = "my-studio-obsidian".into();
        tf.layout.insert("side_placement".into(), toml::Value::String("left".into()));
        let saved = save_theme_file(&dir, &tf).unwrap();
        assert_eq!(saved, dir.join("my-studio-obsidian.toml"));
        let r = Registry::with_dir(&dir);
        assert!(r.problems.is_empty(), "{:?}", r.problems);
        let entry = r.get("my-studio-obsidian").expect("saved theme loads");
        assert!(entry.theme.is_ok());
        assert_eq!(entry.file.layout.get("side_placement").and_then(|v| v.as_str()), Some("left"));

        let files: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(files, vec!["my-studio-obsidian.toml".to_string()], "no stray temp files");
    }
}
