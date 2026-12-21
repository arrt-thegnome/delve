//! Command-line parser and runner for `delve serve`.

use std::io::Write;
use std::path::PathBuf;

use crate::serve::{self, Config};
use crate::{agents, config, sync};

pub const USAGE: &str = "\
usage: delve serve [--local] [--listen ADDR:PORT] [--origin URL]... [--cors ORIGIN]...
                   [--ui-dir DIR] [--dir FOLDER] [--state DIR] [--agents DIR] [--allow-agents]
       delve serve pair  [--listen ADDR:PORT] [--origin URL] [--state DIR]
       delve serve reset [--state DIR]

--local         unauthenticated loopback-only mode (default --listen 127.0.0.1:8790;
                refuses non-loopback addresses)
--cors ORIGIN   allow cross-origin browser requests from ORIGIN (repeatable; http(s) only, no *)
--ui-dir DIR    serve a custom web UI from DIR instead of the built-in phone pages
--allow-agents  allow live /api/v1/agents/* and /api/v1/chat calls in --local mode (off by default)
--origin URL    another address the pages are served from (paired mode writes / pair link)

defaults: --listen 127.0.0.1:8790
          --dir from $DELVE_DIR / config.toml / cwd / $XDG_DATA_HOME/delve/library
          --state ~/.local/state/delve-web
          --agents ~/.local/state/delve/agents";

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

pub fn default_state() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".local/state"))
        .join("delve-web")
}

struct CliOptions {
    subcommand: Subcommand,
    local: bool,
    listen: Option<String>,
    origins: Vec<String>,
    cors: Vec<String>,
    ui_dir: Option<PathBuf>,
    library: Option<PathBuf>,
    state: PathBuf,
    agents: PathBuf,
    allow_agents: bool,
}

enum Subcommand {
    Serve,
    Pair,
    Reset,
    Help,
}

fn parse_cli(args: &[String]) -> Result<CliOptions, String> {
    let mut iter = args.iter().peekable();
    let subcommand = match iter.peek().map(|s| s.as_str()) {
        Some("pair") => {
            iter.next();
            Subcommand::Pair
        }
        Some("reset") => {
            iter.next();
            Subcommand::Reset
        }
        Some("help" | "--help" | "-h") => {
            iter.next();
            Subcommand::Help
        }
        _ => Subcommand::Serve,
    };

    let mut opts = CliOptions {
        subcommand,
        local: false,
        listen: None,
        origins: Vec::new(),
        cors: Vec::new(),
        ui_dir: None,
        library: None,
        state: default_state(),
        agents: agents::default_root(),
        allow_agents: false,
    };

    while let Some(flag) = iter.next() {
        let mut value = || iter.next().cloned().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--local" => opts.local = true,
            "--allow-agents" => opts.allow_agents = true,
            "--listen" => opts.listen = Some(value()?),
            "--origin" => {
                let origin = value()?.trim_end_matches('/').to_string();
                if !(origin.starts_with("https://") || origin.starts_with("http://")) {
                    return Err(format!("--origin needs a full address, like https://delve.example.com (got {origin})"));
                }
                opts.origins.push(origin);
            }
            "--cors" => {
                let origin = serve::validate_cors_origin(&value()?)?;
                opts.cors.push(origin);
            }
            "--ui-dir" => opts.ui_dir = Some(PathBuf::from(value()?)),
            "--dir" | "--library" => opts.library = Some(PathBuf::from(value()?)),
            "--state" => opts.state = PathBuf::from(value()?),
            "--agents" => opts.agents = PathBuf::from(value()?),
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(opts)
}

impl CliOptions {
    fn effective_listen(&self) -> String {
        self.listen.clone().unwrap_or_else(|| "127.0.0.1:8790".into())
    }
}

/// Resolves the effective `--listen` address from CLI arguments (for tests).
#[cfg(test)]
pub(crate) fn resolved_listen(args: &[String]) -> Result<String, String> {
    Ok(parse_cli(args)?.effective_listen())
}

/// Runs `delve serve [subcommand] [flags...]`.
pub fn run_cli(args: &[String]) -> Result<(), String> {
    let opts = parse_cli(args)?;
    let listen = opts.effective_listen();
    match opts.subcommand {
        Subcommand::Help => {
            println!("{USAGE}");
            Ok(())
        }
        Subcommand::Pair => {
            let origin = opts.origins.first().cloned().unwrap_or_else(|| format!("http://{listen}"));
            let url = serve::pair(&opts.state, &origin)?;
            println!("{url}");
            eprintln!("delve serve: open that link once on the phone; it works one time. `delve serve reset` forgets every paired phone.");
            Ok(())
        }
        Subcommand::Reset => {
            serve::reset(&opts.state)?;
            eprintln!("delve serve: the pairing link and every paired phone are forgotten");
            Ok(())
        }
        Subcommand::Serve => {
            let cfg = config::load();
            let library = opts.library.unwrap_or_else(config::default_library_dir);
            let server_cfg = Config {
                listen,
                origins: opts.origins,
                cors: opts.cors,
                library: library.clone(),
                libraries: cfg.libraries,
                state: opts.state,
                agents: opts.agents,
                local: opts.local,
                ui_dir: opts.ui_dir,
                allow_agents: opts.allow_agents,
            };
            let synced = sync::repo_of(&server_cfg.library).is_some();
            let running = serve::start(server_cfg)?;
            let mode = if opts.local { " (local)" } else { "" };
            eprintln!("delve serve: serving {} on {}{mode}", library.display(), running.origin());
            let _ = std::io::stderr().flush();
            if !synced && !opts.local {
                eprintln!("delve serve: the library has no git upstream here, so writes stay in this folder");
            }
            running.wait()
        }
    }
}
