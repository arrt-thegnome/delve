//! New-user test mode (`delve --fresh [DIR]`): isolated sandbox folders and
//! environment variables so Delve can be tested as a cold-start user without
//! touching real config, settings, data, or libraries.

use std::fs;
use std::path::{Path, PathBuf};

/// Env var carrying the active sandbox root to the window layer.
pub const ENV_FRESH: &str = "DELVE_FRESH";
/// Env var set to `"1"` when `--fresh DIR` keeps the sandbox on exit.
pub const ENV_FRESH_KEPT: &str = "DELVE_FRESH_KEPT";
/// Ambient env vars cleared inside a `--fresh` sandbox so real paths never leak.
pub const REMOVED_ENV_VARS: [&str; 3] = ["DELVE_DIR", "DELVE_AGENTS", "DELVE_COST_LEDGER"];

/// Parsed `--fresh` CLI specification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshSpec {
    pub dir: Option<PathBuf>,
}

/// Active sandbox guard; removes its temp folder on drop unless an explicit
/// `DIR` was requested.
pub struct FreshGuard {
    root: PathBuf,
    kept: bool,
    _temp: Option<delve::testdir::TestDir>,
}

impl FreshGuard {
    /// Creates `<root>/{config,state,data,ipc}` (using a `TestDir` when `dir`
    /// is `None`, or preserving `dir` when given) and configures sandbox env
    /// vars before `config::init()` runs. Never touches `XDG_RUNTIME_DIR`.
    pub fn enter(spec: FreshSpec) -> Result<Self, String> {
        let (root, kept, _temp) = match spec.dir {
            Some(dir) => {
                fs::create_dir_all(&dir)
                    .map_err(|e| format!("can't create fresh sandbox {}: {e}", dir.display()))?;
                let canon = fs::canonicalize(&dir).unwrap_or(dir);
                (canon, true, None)
            }
            None => {
                let temp = delve::testdir::TestDir::new("fresh");
                let root = temp.path().to_path_buf();
                (root, false, Some(temp))
            }
        };

        for sub in ["config", "state", "data", "ipc"] {
            let p = root.join(sub);
            fs::create_dir_all(&p)
                .map_err(|e| format!("can't create fresh sandbox folder {}: {e}", p.display()))?;
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let ipc = root.join("ipc");
            fs::set_permissions(&ipc, fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("can't set 0700 permissions on {}: {e}", ipc.display()))?;
        }

        let guard = FreshGuard { root, kept, _temp };

        #[cfg(not(test))]
        {
            guard.apply_env();
            let note = if guard.kept { "kept on exit" } else { "deleted on exit" };
            eprintln!("delve: new-user test mode in {} ({note})", guard.root.display());
        }

        Ok(guard)
    }

    /// Sandbox root directory.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// True when an explicit `DIR` was passed (kept after exit).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn kept(&self) -> bool {
        self.kept
    }

    /// Applies process-wide sandbox environment variables. Called from `main()`
    /// before any threads spawn or `config::init()` runs. Never modifies
    /// `XDG_RUNTIME_DIR` (required by Wayland).
    #[cfg_attr(test, allow(dead_code))]
    fn apply_env(&self) {
        std::env::set_var("XDG_CONFIG_HOME", self.root.join("config"));
        std::env::set_var("XDG_STATE_HOME", self.root.join("state"));
        std::env::set_var("XDG_DATA_HOME", self.root.join("data"));
        std::env::set_var("DELVE_IPC_DIR", self.root.join("ipc"));
        std::env::set_var(ENV_FRESH, &self.root);
        if self.kept {
            std::env::set_var(ENV_FRESH_KEPT, "1");
        } else {
            std::env::remove_var(ENV_FRESH_KEPT);
        }
        for key in REMOVED_ENV_VARS {
            std::env::remove_var(key);
        }
    }
}

/// Pure parser for `(DELVE_FRESH, DELVE_FRESH_KEPT)` environment values.
pub fn sandbox_from(fresh: Option<std::ffi::OsString>, kept: Option<std::ffi::OsString>) -> Option<(PathBuf, bool)> {
    let root = fresh.map(PathBuf::from).filter(|p| !p.as_os_str().is_empty())?;
    let is_kept = kept.is_some_and(|v| v == "1");
    Some((root, is_kept))
}

/// Returns `(sandbox_root, kept_on_exit)` when the current process is running
/// inside `delve --fresh`. Disabled in unit tests so tests never depend on
/// process-wide env vars.
pub fn active_sandbox() -> Option<(PathBuf, bool)> {
    #[cfg(test)]
    {
        None
    }
    #[cfg(not(test))]
    {
        sandbox_from(std::env::var_os(ENV_FRESH), std::env::var_os(ENV_FRESH_KEPT))
    }
}

/// Strips `--fresh` (and an optional following `DIR` or `--fresh=DIR`) from
/// `args` before `config::init()` and `cli::parse()`. Refuses `--fresh` when
/// combined with `--dir`, `--library`, or any non-`open` CLI command.
pub fn take_flag(args: &mut Vec<String>) -> Result<Option<FreshSpec>, String> {
    let mut found: Option<FreshSpec> = None;
    let mut out = Vec::with_capacity(args.len());
    let mut i = 0;

    while i < args.len() {
        let arg = &args[i];
        if arg == "--" {
            out.extend_from_slice(&args[i..]);
            break;
        }
        if arg == "--fresh" {
            if found.is_some() {
                return Err("--fresh may only be passed once".into());
            }
            let dir = match args.get(i + 1) {
                Some(next) if is_fresh_dir_arg(next) => {
                    i += 1;
                    Some(PathBuf::from(next))
                }
                _ => None,
            };
            found = Some(FreshSpec { dir });
            i += 1;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--fresh=") {
            if found.is_some() {
                return Err("--fresh may only be passed once".into());
            }
            if val.is_empty() {
                return Err("--fresh= requires a directory path".into());
            }
            found = Some(FreshSpec { dir: Some(PathBuf::from(val)) });
            i += 1;
            continue;
        }
        out.push(arg.clone());
        i += 1;
    }

    let Some(spec) = found else {
        return Ok(None);
    };

    for a in &out {
        if a == "--dir" || a.starts_with("--dir=") || a == "--library" || a.starts_with("--library=") {
            return Err("--fresh cannot be combined with --dir or --library".into());
        }
    }

    if let Some(first) = out.first() {
        if !first.starts_with('-') && !first.starts_with("delve://") && first != "open" {
            return Err(format!("--fresh only applies to opening the Delve window, not '{first}'"));
        }
    }

    *args = out;
    Ok(Some(spec))
}

fn is_fresh_dir_arg(token: &str) -> bool {
    !token.is_empty()
        && !token.starts_with('-')
        && !token.starts_with("delve://")
        && !crate::cli::is_subcommand(token)
}
