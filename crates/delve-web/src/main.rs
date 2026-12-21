//! `delve-web`: the phone server's commands.
//!
//!   delve-web serve [--listen ADDR:PORT] [--origin URL]... [--library DIR] [--state DIR] [--agents DIR]
//!   delve-web pair  [--listen ADDR:PORT] [--origin URL] [--state DIR]
//!   delve-web reset [--state DIR]

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: delve-web serve [--listen ADDR:PORT] [--origin URL]... [--library DIR] [--state DIR] [--agents DIR]
       delve-web pair  [--listen ADDR:PORT] [--origin URL] [--state DIR]   one pairing link, for the phone
       delve-web reset [--state DIR]                                       forget the link and every paired phone

--origin  another address the pages are served from (e.g. https://delve.example.com,
          behind a reverse proxy or tunnel); its writes are taken too. For pair, the
          address the link opens.

defaults: --listen 127.0.0.1:8790
          --library ~/delve-web/library
          --state ~/.local/state/delve-web
          --agents ~/.local/state/delve/agents";

/// The user's home folder (Linux: $HOME).
fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// Where the server keeps its hashes and drafts (Linux: XDG state).
fn default_state() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local/state")).join("delve-web")
}

struct Options {
    command: String,
    listen: String,
    origins: Vec<String>,
    library: PathBuf,
    state: PathBuf,
    agents: PathBuf,
}

fn options() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or("")?;
    let mut options = Options { command, listen: "127.0.0.1:8790".into(), origins: Vec::new(), library: home().join("delve-web/library"), state: default_state(), agents: delve::agents::default_root() };
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--listen" => options.listen = value()?,
            "--origin" => {
                let origin = value()?.trim_end_matches('/').to_string();
                if !(origin.starts_with("https://") || origin.starts_with("http://")) {
                    return Err(format!("--origin needs a full address, like https://delve.example.com (got {origin})"));
                }
                options.origins.push(origin);
            }
            "--library" => options.library = PathBuf::from(value()?),
            "--state" => options.state = PathBuf::from(value()?),
            "--agents" => options.agents = PathBuf::from(value()?),
            _ => return Err(format!("unknown option {flag}")),
        }
    }
    Ok(options)
}

fn main() -> ExitCode {
    let options = match options() {
        Ok(options) => options,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("delve-web: {e}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match options.command.as_str() {
        "serve" => serve(&options),
        "pair" => delve_web::pair(&options.state, &options.origins.first().cloned().unwrap_or_else(|| format!("http://{}", options.listen))).map(|url| {
            // Printed to the local terminal only: open it once on the phone.
            println!("{url}");
            eprintln!("delve-web: open that link once on the phone; it works one time. `delve-web reset` forgets every paired phone.");
        }),
        "reset" => delve_web::reset(&options.state).map(|()| eprintln!("delve-web: the pairing link and every paired phone are forgotten")),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("unknown command {other}\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("delve-web: {e}");
            ExitCode::FAILURE
        }
    }
}

fn serve(options: &Options) -> Result<(), String> {
    let config = delve_web::Config { listen: options.listen.clone(), origins: options.origins.clone(), library: options.library.clone(), state: options.state.clone(), agents: options.agents.clone() };
    let synced = delve::sync::repo_of(&config.library).is_some();
    let running = delve_web::start(config)?;
    eprintln!("delve-web: serving {} on {}", options.library.display(), running.origin());
    if !synced {
        eprintln!("delve-web: the library has no git upstream here, so writes stay in this folder");
    }
    running.wait()
}
