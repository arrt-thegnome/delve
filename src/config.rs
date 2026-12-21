//! User configuration read from `$XDG_CONFIG_HOME/delve/config.toml`
//! (or `~/.config/delve/config.toml`).
//!
//! Delve treats this file as read-only; window settings live separately in
//! `$XDG_STATE_HOME/delve/settings`. Precedence for every setting is:
//! CLI flag -> environment variable -> `config.toml` -> generic default.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;

use crate::graph;

static CACHED: OnceLock<Config> = OnceLock::new();
static ATOMIC_SEQ: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// Optional per-thread config override for isolated tests.
    static OVERRIDE: RefCell<Option<Config>> = const { RefCell::new(None) };
}

/// Optional user overrides from `config.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub library_dir: Option<PathBuf>,
    pub libraries: BTreeMap<String, PathBuf>,
    pub plugins: BTreeMap<String, bool>,
    pub models: BTreeMap<String, crate::plugin::manifest::ModelBackendSpec>,
    pub cost_ledger: Option<PathBuf>,
    pub explainers_dir: Option<PathBuf>,
    pub explainer_author: Option<String>,
    pub explainer_avatar: Option<PathBuf>,
}

/// True when `slug` is a valid `[libraries]` key: non-empty ASCII `[a-z0-9_-]+`.
pub fn valid_library_slug(slug: &str) -> bool {
    !slug.is_empty() && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// `$XDG_CONFIG_HOME/delve`, or `~/.config/delve`.
pub fn dir() -> PathBuf {
    dir_from(std::env::var_os("XDG_CONFIG_HOME").as_deref(), &home_dir())
}

/// `$XDG_CONFIG_HOME/delve/config.toml`, or `~/.config/delve/config.toml`.
pub fn file() -> PathBuf {
    dir().join("config.toml")
}

/// `$XDG_CONFIG_HOME/delve/keymap.toml`, or `~/.config/delve/keymap.toml`.
pub fn keymap_file() -> PathBuf {
    dir().join("keymap.toml")
}

/// `$XDG_CONFIG_HOME/delve/layout.toml`, or `~/.config/delve/layout.toml`.
pub fn layout_file() -> PathBuf {
    dir().join("layout.toml")
}

/// Atomically writes `text` to `path` via a sibling temp file, `sync_all`, and rename.
pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("config path '{}' has no parent directory", path.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("can't create {}: {e}", parent.display()))?;
    let seq = ATOMIC_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".delve-cfg-{}-{seq}.tmp", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("can't write {}: {err}", tmp.display()));
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("can't move {} into {}: {err}", tmp.display(), path.display()));
    }
    Ok(())
}

/// Formats `s` as a quoted TOML basic string (escaping quotes, backslashes, and control chars).
pub(crate) fn toml_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\x7f' => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `$XDG_CONFIG_HOME/delve/plugins`, or `~/.config/delve/plugins`.
pub fn plugins_dir() -> PathBuf {
    dir().join("plugins")
}

/// Loads `config.toml` once and caches it for the rest of the process.
/// Returns an error if the file exists but cannot be read or parsed.
pub fn init() -> Result<&'static Config, String> {
    if let Some(cfg) = CACHED.get() {
        return Ok(cfg);
    }
    let cfg = try_load()?;
    Ok(CACHED.get_or_init(|| cfg))
}

/// Loads the user's `config.toml` without swallowing errors.
/// Missing file returns `Ok(Config::default())`.
pub fn try_load() -> Result<Config, String> {
    if let Some(cfg) = OVERRIDE.with(|c| c.borrow().clone()) {
        return Ok(cfg);
    }
    load_file(&file(), &home_dir())
}

/// Returns the cached `Config` (or loads it if `init()` wasn't called,
/// e.g. from library callers or unit tests). Per-thread test overrides win.
pub fn load() -> Config {
    if let Some(cfg) = OVERRIDE.with(|c| c.borrow().clone()) {
        return cfg;
    }
    if let Some(cfg) = CACHED.get() {
        return cfg.clone();
    }
    match load_file(&file(), &home_dir()) {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("delve: {err}");
            Config::default()
        }
    }
}

/// Overrides `load()` on this thread (`None` restores reading `config.toml`).
pub fn set_override(config: Option<Config>) {
    OVERRIDE.with(|c| *c.borrow_mut() = config);
}

/// Reads and parses `config.toml` at `path`. Missing file returns defaults.
pub fn load_file(path: &Path, home: &Path) -> Result<Config, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(err) => return Err(format!("can't read {}: {err}", path.display())),
    };
    parse(&text, home).map_err(|err| format!("{}: {err}", path.display()))
}

/// Parses `config.toml` text, expanding leading `~/` against `home`.
pub fn parse(text: &str, home: &Path) -> Result<Config, String> {
    let table: toml::Table = text.parse().map_err(|e| format!("invalid TOML: {e}"))?;
    let mut cfg = Config::default();
    for (key, value) in &table {
        match key.as_str() {
            "library_dir" => cfg.library_dir = Some(parse_path(key, value, home)?),
            "libraries" => cfg.libraries = parse_libraries(value, home)?,
            "plugins" => cfg.plugins = parse_plugins(value)?,
            "models" => cfg.models = parse_models(value)?,
            "cost_ledger" => cfg.cost_ledger = Some(parse_path(key, value, home)?),
            "explainers_dir" => cfg.explainers_dir = Some(parse_path(key, value, home)?),
            "explainer_author" => cfg.explainer_author = non_empty_str(key, value)?,
            "explainer_avatar" => cfg.explainer_avatar = Some(parse_path(key, value, home)?),
            other => return Err(format!("unknown config key '{other}'")),
        }
    }
    Ok(cfg)
}

fn parse_libraries(value: &toml::Value, home: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    let table = value.as_table().ok_or_else(|| "'libraries' must be a table".to_string())?;
    let mut out = BTreeMap::new();
    for (slug, path_val) in table {
        if !valid_library_slug(slug) {
            return Err(format!("'{slug}' isn't a library name (use only a-z, 0-9, _ and -)"));
        }
        let path = parse_path(&format!("libraries.{slug}"), path_val, home)?;
        out.insert(slug.clone(), path);
    }
    Ok(out)
}

fn parse_plugins(value: &toml::Value) -> Result<BTreeMap<String, bool>, String> {
    let table = value.as_table().ok_or_else(|| "'plugins' must be a table".to_string())?;
    let mut out = BTreeMap::new();
    for (slug, enabled_val) in table {
        if !valid_library_slug(slug) {
            return Err(format!("'{slug}' isn't a plugin name (use only a-z, 0-9, _ and -)"));
        }
        let enabled = enabled_val.as_bool().ok_or_else(|| format!("'plugins.{slug}' must be true or false"))?;
        out.insert(slug.clone(), enabled);
    }
    Ok(out)
}

fn parse_models(value: &toml::Value) -> Result<BTreeMap<String, crate::plugin::manifest::ModelBackendSpec>, String> {
    let table = value.as_table().ok_or_else(|| "'models' must be a table of [models.<id>] entries".to_string())?;
    let mut out = BTreeMap::new();
    for (id, entry) in table {
        let spec = crate::plugin::manifest::parse_model_backend(entry, Some(id))?;
        out.insert(spec.id.clone(), spec);
    }
    Ok(out)
}

fn non_empty_str(key: &str, value: &toml::Value) -> Result<Option<String>, String> {
    let s = value.as_str().ok_or_else(|| format!("'{key}' must be a string"))?;
    let trimmed = s.trim();
    Ok((!trimmed.is_empty()).then(|| trimmed.to_string()))
}

fn parse_path(key: &str, value: &toml::Value, home: &Path) -> Result<PathBuf, String> {
    let s = value.as_str().ok_or_else(|| format!("'{key}' must be a string path"))?;
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(format!("'{key}' can't be empty"));
    }
    if trimmed == "~" || trimmed.starts_with("~/") {
        if home.as_os_str().is_empty() || !home.is_absolute() {
            return Err(format!("'{key}' uses '~', but HOME is not set"));
        }
        return Ok(expand_tilde(trimmed, home));
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err(format!("'{key}' must be an absolute path or start with '~/', got '{trimmed}'"));
    }
    Ok(path)
}

/// Expands `~` or `~/...` against `home`; other paths pass through unchanged.
pub fn expand_tilde(raw: &str, home: &Path) -> PathBuf {
    if raw == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(raw)
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn dir_from(xdg_config: Option<&OsStr>, home: &Path) -> PathBuf {
    let base = xdg_config.map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".config"));
    base.join("delve")
}

/// `$XDG_DATA_HOME/delve` (an absolute one), else `~/.local/share/delve`:
/// the library's default home, and PDFium's (`pdf::user_folder`).
pub(crate) fn data_dir_from(xdg_data: Option<&OsStr>, home: &Path) -> PathBuf {
    let base = xdg_data.map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(".local/share"));
    base.join("delve")
}

/// Where the library folder came from (9.6b): the welcome screen says why
/// it stopped there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFrom {
    /// `--dir` (or `--library NAME`).
    Flag,
    /// `DELVE_DIR`.
    Env,
    /// `config.toml`'s `library_dir`.
    Config,
    /// The current folder, a library.
    Cwd,
    /// The one picked last on the welcome screen (`remembered_file`).
    Remembered,
    /// `$XDG_DATA_HOME/delve/library`.
    Default,
}

impl Config {
    /// Library folder: `DELVE_DIR` -> `config.library_dir` -> current working
    /// directory if it contains `pages/` -> the remembered one ->
    /// `$XDG_DATA_HOME/delve/library`.
    pub fn resolve_library_dir(&self, env_dir: Option<&OsStr>, cwd: Option<&Path>, remembered: Option<&Path>, xdg_data: Option<&OsStr>, home: &Path) -> PathBuf {
        self.library_dir_from(None, env_dir, cwd, remembered, xdg_data, home).0
    }

    /// The library folder and where it came from: `--dir` (`flag`), then
    /// `DELVE_DIR`, `config.library_dir`, the current folder if it's a
    /// library, the remembered one (gone or not), then the default folder.
    pub fn library_dir_from(&self, flag: Option<&Path>, env_dir: Option<&OsStr>, cwd: Option<&Path>, remembered: Option<&Path>, xdg_data: Option<&OsStr>, home: &Path) -> (PathBuf, LibraryFrom) {
        if let Some(dir) = flag {
            return (dir.to_path_buf(), LibraryFrom::Flag);
        }
        if let Some(dir) = env_dir.filter(|d| !d.is_empty()) {
            return (PathBuf::from(dir), LibraryFrom::Env);
        }
        if let Some(dir) = &self.library_dir {
            return (dir.clone(), LibraryFrom::Config);
        }
        if let Some(cwd) = cwd.filter(|c| graph::is_library(c)) {
            return (cwd.to_path_buf(), LibraryFrom::Cwd);
        }
        if let Some(dir) = remembered {
            return (dir.to_path_buf(), LibraryFrom::Remembered);
        }
        (data_dir_from(xdg_data, home).join("library"), LibraryFrom::Default)
    }

    /// Resolves a named library slug from `[libraries]` in `config.toml`.
    pub fn resolve_library_slug(&self, slug: &str) -> Result<PathBuf, String> {
        if !valid_library_slug(slug) {
            return Err(format!("'{slug}' isn't a library name (use only a-z, 0-9, _ and -)"));
        }
        self.libraries
            .get(slug)
            .cloned()
            .ok_or_else(|| format!("unknown library '{slug}' (not in [libraries] in config.toml)"))
    }

    /// Cost ledger file: `DELVE_COST_LEDGER` -> `config.cost_ledger` ->
    /// `$XDG_STATE_HOME/delve/cost.jsonl`.
    pub fn resolve_cost_ledger(&self, env_ledger: Option<&OsStr>, state_home: &Path) -> PathBuf {
        if let Some(path) = env_ledger.filter(|p| !p.is_empty()) {
            return PathBuf::from(path);
        }
        if let Some(path) = &self.cost_ledger {
            return path.clone();
        }
        state_home.join("delve/cost.jsonl")
    }

    /// Explainers root folder: CLI flag -> `config.explainers_dir` ->
    /// `<library>/explainers`.
    pub fn resolve_explainers_dir(&self, cli: Option<PathBuf>, library: &Path) -> PathBuf {
        if let Some(dir) = cli {
            return dir;
        }
        if let Some(dir) = &self.explainers_dir {
            return dir.clone();
        }
        library.join("explainers")
    }

    /// Explainer author credit: CLI `--by` -> `config.explainer_author` -> None.
    pub fn resolve_explainer_author(&self, cli: Option<String>) -> Option<String> {
        cli.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).or_else(|| self.explainer_author.clone())
    }

    /// Explainer avatar image path: CLI `--avatar` -> `config.explainer_avatar` -> None.
    pub fn resolve_explainer_avatar(&self, cli: Option<PathBuf>) -> Option<PathBuf> {
        cli.or_else(|| self.explainer_avatar.clone())
    }
}

/// Default library folder using the given `Config` and current environment.
pub fn default_library_dir_with(cfg: &Config) -> PathBuf {
    default_library_place_with(cfg).0
}

/// Resolves the default library place from explicit inputs, skipping `cwd`
/// when `fresh` (`delve --fresh`) is active so running inside a library
/// folder never leaks the real library into a sandbox.
pub fn resolve_default_place(
    cfg: &Config,
    env_dir: Option<&OsStr>,
    cwd: Option<&Path>,
    remembered: Option<&Path>,
    xdg_data: Option<&OsStr>,
    home: &Path,
    fresh: bool,
) -> (PathBuf, LibraryFrom) {
    let cwd = if fresh { None } else { cwd };
    cfg.library_dir_from(None, env_dir, cwd, remembered, xdg_data, home)
}

/// The default library folder and where it came from (no `--dir`).
pub fn default_library_place_with(cfg: &Config) -> (PathBuf, LibraryFrom) {
    let env_dir = std::env::var_os("DELVE_DIR");
    let xdg_data = std::env::var_os("XDG_DATA_HOME");
    let fresh = std::env::var_os("DELVE_FRESH").is_some_and(|v| !v.is_empty());
    let cwd = if fresh { None } else { std::env::current_dir().ok() };
    let remembered = read_remembered(&remembered_file());
    resolve_default_place(cfg, env_dir.as_deref(), cwd.as_deref(), remembered.as_deref(), xdg_data.as_deref(), &home_dir(), fresh)
}

/// `$XDG_DATA_HOME/delve/library`: where a new library goes unless the
/// user picks another (the welcome screen's Create box starts here).
pub fn fresh_library_dir() -> PathBuf {
    data_dir_from(std::env::var_os("XDG_DATA_HOME").as_deref(), &home_dir()).join("library")
}

/// The remembered library (9.6b): `$XDG_STATE_HOME/delve/library`, one
/// line, beside `settings`. Delve writes it when the welcome screen opens a
/// library; it never writes `config.toml`.
pub fn remembered_file() -> PathBuf {
    crate::state::home().join("delve/library")
}

/// The folder kept in `path`: its first line, an absolute path. Missing,
/// blank or relative: None.
pub fn read_remembered(path: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(path).ok()?;
    let line = text.lines().next()?.trim();
    let dir = PathBuf::from(line);
    (!line.is_empty() && dir.is_absolute()).then_some(dir)
}

/// Keeps `dir` in `path` for next time, written atomically.
pub fn remember_library(path: &Path, dir: &Path) -> Result<(), String> {
    let line = dir.to_str().ok_or_else(|| format!("{} isn't UTF-8, so it can't be remembered", dir.display()))?;
    if line.contains('\n') || !dir.is_absolute() {
        return Err(format!("{} can't be remembered (one absolute path a line)", dir.display()));
    }
    write_atomic(path, &format!("{line}\n"))
}

/// Default library folder using the current environment and `config.toml`.
pub fn default_library_dir() -> PathBuf {
    default_library_dir_with(&load())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;

    #[test]
    fn parses_all_fields_and_expands_tilde() {
        let home = Path::new("/home/alice");
        let cfg = parse(
            r#"
library_dir = "~/notes/lib"
cost_ledger = "~/.local/state/custom/cost.jsonl"
explainers_dir = "/srv/explainers"
explainer_author = "Alice"
explainer_avatar = "~/avatar.png"
"#,
            home,
        )
        .unwrap();
        assert_eq!(cfg.library_dir, Some(PathBuf::from("/home/alice/notes/lib")));
        assert_eq!(cfg.cost_ledger, Some(PathBuf::from("/home/alice/.local/state/custom/cost.jsonl")));
        assert_eq!(cfg.explainers_dir, Some(PathBuf::from("/srv/explainers")));
        assert_eq!(cfg.explainer_author.as_deref(), Some("Alice"));
        assert_eq!(cfg.explainer_avatar, Some(PathBuf::from("/home/alice/avatar.png")));
    }

    #[test]
    fn missing_file_returns_defaults() {
        let dir = TestDir::new("config-missing");
        let cfg = load_file(&dir.join("config.toml"), Path::new("/home/alice")).unwrap();
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn unknown_key_is_rejected() {
        let err = parse("bogus = \"yes\"\n", Path::new("/home/alice")).unwrap_err();
        assert!(err.contains("unknown config key 'bogus'"), "{err}");
    }

    #[test]
    fn relative_path_is_rejected() {
        let err = parse("explainer_avatar = \"avatar.png\"\n", Path::new("/home/alice")).unwrap_err();
        assert!(err.contains("must be an absolute path"), "{err}");
        let err2 = parse("library_dir = \"notes/lib\"\n", Path::new("/home/alice")).unwrap_err();
        assert!(err2.contains("must be an absolute path"), "{err2}");
    }

    #[test]
    fn tilde_without_home_is_rejected() {
        let err = parse("library_dir = \"~/notes/lib\"\n", Path::new("")).unwrap_err();
        assert!(err.contains("HOME is not set"), "{err}");
    }

    #[test]
    fn library_dir_precedence() {
        let home = Path::new("/home/alice");
        let lib_cwd = TestDir::new("config-cwd-lib");
        fs::create_dir_all(lib_cwd.join("pages")).unwrap();
        let plain_cwd = TestDir::new("config-cwd-plain");

        let cfg = Config { library_dir: Some(PathBuf::from("/cfg/lib")), ..Config::default() };
        // Env beats config and cwd.
        assert_eq!(cfg.resolve_library_dir(Some(OsStr::new("/env/lib")), Some(&lib_cwd), None, None, home), PathBuf::from("/env/lib"));
        // Config beats cwd and XDG default.
        assert_eq!(cfg.resolve_library_dir(None, Some(&lib_cwd), None, None, home), PathBuf::from("/cfg/lib"));
        // Without env or config, cwd with pages/ wins.
        let empty = Config::default();
        assert_eq!(empty.resolve_library_dir(None, Some(&lib_cwd), None, None, home), lib_cwd.to_path_buf());
        // Otherwise $XDG_DATA_HOME/delve/library.
        assert_eq!(empty.resolve_library_dir(None, Some(&plain_cwd), None, Some(OsStr::new("/xdg/data")), home), PathBuf::from("/xdg/data/delve/library"));
        // Or ~/.local/share/delve/library when XDG_DATA_HOME is unset.
        assert_eq!(empty.resolve_library_dir(None, Some(&plain_cwd), None, None, home), PathBuf::from("/home/alice/.local/share/delve/library"));
    }

    /// 9.6b: the order, one case per step: `--dir`, `DELVE_DIR`,
    /// `config.toml`'s `library_dir`, a library in the current folder, the
    /// remembered one, then the default folder; each says where it came from.
    #[test]
    fn library_dir_order_with_the_flag_and_the_remembered_library() {
        let home = Path::new("/home/alice");
        let lib_cwd = TestDir::new("config-order-cwd-lib");
        fs::create_dir_all(lib_cwd.join("pages")).unwrap();
        let plain_cwd = TestDir::new("config-order-cwd-plain");
        let (flag, env, kept) = (Path::new("/flag/lib"), OsStr::new("/env/lib"), Path::new("/kept/lib"));
        let cfg = Config { library_dir: Some(PathBuf::from("/cfg/lib")), ..Config::default() };
        let empty = Config::default();
        // 1. --dir beats DELVE_DIR (and everything after it).
        assert_eq!(cfg.library_dir_from(Some(flag), Some(env), Some(&lib_cwd), Some(kept), None, home), (flag.to_path_buf(), LibraryFrom::Flag));
        // 2. DELVE_DIR beats config.toml.
        assert_eq!(cfg.library_dir_from(None, Some(env), Some(&lib_cwd), Some(kept), None, home), (PathBuf::from("/env/lib"), LibraryFrom::Env));
        // 3. config.toml beats a library in the current folder.
        assert_eq!(cfg.library_dir_from(None, None, Some(&lib_cwd), Some(kept), None, home), (PathBuf::from("/cfg/lib"), LibraryFrom::Config));
        // 4. A library in the current folder beats the remembered one.
        assert_eq!(empty.library_dir_from(None, None, Some(&lib_cwd), Some(kept), None, home), (lib_cwd.to_path_buf(), LibraryFrom::Cwd));
        // 5. The remembered one beats the default folder, even when it's gone.
        assert_eq!(empty.library_dir_from(None, None, Some(&plain_cwd), Some(kept), None, home), (kept.to_path_buf(), LibraryFrom::Remembered));
        assert_eq!(empty.resolve_library_dir(None, Some(&plain_cwd), Some(kept), None, home), kept.to_path_buf(), "the CLI's default is it too");
        // 6. Otherwise the default folder.
        assert_eq!(empty.library_dir_from(None, None, Some(&plain_cwd), None, Some(OsStr::new("/xdg/data")), home), (PathBuf::from("/xdg/data/delve/library"), LibraryFrom::Default));
    }

    /// 9.6b: the remembered library is one line in its own state file,
    /// written whole (atomically), read back as an absolute path; a
    /// missing, blank or relative one is none.
    #[test]
    fn the_remembered_library_is_one_line_read_back() {
        let dir = TestDir::new("config-remembered");
        let file = dir.join("state/delve/library");
        assert_eq!(read_remembered(&file), None, "nothing kept yet");
        remember_library(&file, Path::new("/home/alice/My Library")).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "/home/alice/My Library\n", "one line");
        assert_eq!(read_remembered(&file), Some(PathBuf::from("/home/alice/My Library")));
        remember_library(&file, Path::new("/srv/other")).unwrap();
        assert_eq!(read_remembered(&file), Some(PathBuf::from("/srv/other")), "replaced, not added to");
        let leftovers: Vec<_> = fs::read_dir(dir.join("state/delve")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(leftovers.len(), 1, "no temp file left beside it: {leftovers:?}");
        fs::write(&file, "  \n").unwrap();
        assert_eq!(read_remembered(&file), None, "blank");
        fs::write(&file, "relative/lib\n").unwrap();
        assert_eq!(read_remembered(&file), None, "relative");
    }

    #[test]
    fn cost_ledger_precedence() {
        let state = Path::new("/state");
        let cfg = Config { cost_ledger: Some(PathBuf::from("/cfg/cost.jsonl")), ..Config::default() };
        assert_eq!(cfg.resolve_cost_ledger(Some(OsStr::new("/env/cost.jsonl")), state), PathBuf::from("/env/cost.jsonl"));
        assert_eq!(cfg.resolve_cost_ledger(None, state), PathBuf::from("/cfg/cost.jsonl"));
        assert_eq!(Config::default().resolve_cost_ledger(None, state), PathBuf::from("/state/delve/cost.jsonl"));
    }

    #[test]
    fn explainer_precedence() {
        let lib = Path::new("/my/library");
        let cfg = Config {
            explainers_dir: Some(PathBuf::from("/cfg/explainers")),
            explainer_author: Some("Config Author".into()),
            explainer_avatar: Some(PathBuf::from("/cfg/avatar.png")),
            ..Config::default()
        };
        assert_eq!(cfg.resolve_explainers_dir(Some(PathBuf::from("/cli/dir")), lib), PathBuf::from("/cli/dir"));
        assert_eq!(cfg.resolve_explainers_dir(None, lib), PathBuf::from("/cfg/explainers"));
        assert_eq!(Config::default().resolve_explainers_dir(None, lib), PathBuf::from("/my/library/explainers"));

        assert_eq!(cfg.resolve_explainer_author(Some("CLI Author".into())).as_deref(), Some("CLI Author"));
        assert_eq!(cfg.resolve_explainer_author(None).as_deref(), Some("Config Author"));
        assert_eq!(Config::default().resolve_explainer_author(None), None);

        assert_eq!(cfg.resolve_explainer_avatar(Some(PathBuf::from("/cli/a.png"))), Some(PathBuf::from("/cli/a.png")));
        assert_eq!(cfg.resolve_explainer_avatar(None), Some(PathBuf::from("/cfg/avatar.png")));
        assert_eq!(Config::default().resolve_explainer_avatar(None), None);
    }

    #[test]
    fn parses_plugins_toggles_and_rejects_invalid_entries() {
        let home = Path::new("/home/alice");
        let cfg = parse(
            r#"
[plugins]
inventory = true
t3_sessions = false
"#,
            home,
        )
        .unwrap();
        assert_eq!(cfg.plugins.get("inventory"), Some(&true));
        assert_eq!(cfg.plugins.get("t3_sessions"), Some(&false));

        let err = parse("[plugins]\n\"Not Valid\" = true\n", home).unwrap_err();
        assert!(err.contains("isn't a plugin name"), "{err}");

        let err = parse("[plugins]\ninventory = \"yes\"\n", home).unwrap_err();
        assert!(err.contains("must be true or false"), "{err}");

        let err = parse("plugins = \"nope\"\n", home).unwrap_err();
        assert!(err.contains("'plugins' must be a table"), "{err}");

        assert_eq!(dir_from(Some(OsStr::new("/xdg/cfg")), home).join("plugins"), PathBuf::from("/xdg/cfg/delve/plugins"));
    }
}
