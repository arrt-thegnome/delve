//! delve — follow a research thread one thought at a time.
//!
//! The entry point only (refactor 3a, Dec 3 2026): the command line is
//! read in `cli/` (its parser, help and agent walls in `cli/mod.rs`, the
//! reading commands in `cli/read.rs`, the writing and agent ones in
//! `cli/write.rs`), offscreen pictures are `shot.rs`'s, and the window's
//! event loop and keys are `app.rs`'s. A CLI flag, a shot flag and a key
//! each go in their own file.

// The page code, without the window, is the `delve` library (`src/lib.rs`,
// brief L); these names reach it as `crate::graph` and so on, as before.
// The headless domain modules (debrief … used) moved there too (refactor
// 2b, Dec 3 2026).
use delve::{actions, agents, clock, config, cost, graph, models, plugin, reads, review, sync, wiki, wording, write};
use delve::{debrief, depth, health, navigator, page, report};

// The drawing (GPU, text, themes, looks, the plex, motion, the editor) is
// its own crate, `crates/delve-render` (refactor 2c, Dec 3 2026), so a
// scene edit doesn't rebuild it; these names reach it as `crate::gpu` and
// so on, as before. Silicon's parts sit behind the looks seam
// (`looks/silicon.rs`); the old path still reaches them.
use delve_render::{editor, garden, gpu, looks, motion, plex, silicon, text, theme, themes};

mod app;
mod cli;
#[cfg(feature = "explainer")]
mod explainer;
mod fresh;
mod guide;
mod ripple;
mod scene;
mod settings;
mod shot;

use std::process::ExitCode;

use crate::cli::{read, Command};
// `explainer.rs` reaches the library's folder as `crate::default_dir`.
#[cfg(feature = "explainer")]
use crate::cli::default_dir;

fn main() -> ExitCode {
    app::platform::reset_sigpipe();
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", cli::USAGE);
        return ExitCode::SUCCESS;
    }
    if arguments.iter().any(|a| a == "--version") {
        println!("delve {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let _fresh_guard = match fresh::take_flag(&mut arguments) {
        Ok(Some(spec)) => match fresh::FreshGuard::enter(spec) {
            Ok(guard) => Some(guard),
            Err(error) => {
                eprintln!("delve: {error}");
                return ExitCode::FAILURE;
            }
        },
        Ok(None) => None,
        Err(error) => {
            eprintln!("delve: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = config::init() {
        eprintln!("delve: {error}");
        let gui_launch = match arguments.first().map(String::as_str) {
            None | Some("open") => true,
            Some(first) => first.starts_with('-') || first.starts_with("delve://"),
        };
        if gui_launch {
            app::platform::notify("Delve", &error);
        }
        return ExitCode::FAILURE;
    }
    // These commands bypass the regular parser and can write files directly.
    if let Some(command @ ("explainer" | "theme" | "serve")) = arguments.first().map(String::as_str) {
        if let Err(error) = cli::write::check_user_only(command) {
            eprintln!("delve: {error}");
            return ExitCode::FAILURE;
        }
    }
    if arguments.first().map(String::as_str) == Some("explainer") {
        if let Err(error) = cli::explainer_may(std::env::var_os("DELVE_AGENT"), std::env::var_os("DELVE_READ_ONLY").is_some_and(|v| !v.is_empty())) {
            eprintln!("delve: {error}");
            return ExitCode::FAILURE;
        }
        #[cfg(feature = "explainer")]
        {
            app::platform::ignore_sigpipe();
            return match explainer::command(&arguments[1..]) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("delve explainer: {error}");
                    ExitCode::FAILURE
                }
            };
        }
        #[cfg(not(feature = "explainer"))]
        {
            eprintln!("delve: explainer support is not enabled in this build (rebuild with --features explainer)");
            return ExitCode::FAILURE;
        }
    }
    // `delve theme check FILE`: for the user and for whoever makes a theme (it
    // writes a picture, so not a research agent or the Navigator).
    if arguments.first().map(String::as_str) == Some("theme") {
        if let Err(error) = cli::explainer_may(std::env::var_os("DELVE_AGENT"), std::env::var_os("DELVE_READ_ONLY").is_some_and(|v| !v.is_empty())).map_err(|e| e.replace("'explainer'", "'theme'")) {
            eprintln!("delve: {error}");
            return ExitCode::FAILURE;
        }
        return match read::theme_command(&arguments[1..]) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                eprintln!("delve theme: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if arguments.first().map(String::as_str) == Some("serve") {
        if let Err(error) = cli::serve_may(std::env::var_os("DELVE_AGENT"), std::env::var_os("DELVE_READ_ONLY").is_some_and(|v| !v.is_empty())) {
            eprintln!("delve: {error}");
            return ExitCode::FAILURE;
        }
        #[cfg(feature = "serve")]
        {
            app::platform::ignore_sigpipe();
            return match delve::serve::run_cli(&arguments[1..]) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("delve serve: {error}");
                    ExitCode::FAILURE
                }
            };
        }
        #[cfg(not(feature = "serve"))]
        {
            eprintln!("delve: serve support is not enabled in this build (rebuild with --features serve)");
            return ExitCode::FAILURE;
        }
    }
    let options = match cli::parse(&arguments) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("delve: {error}\n\n{}", cli::USAGE);
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = cli::agent_may(&arguments, &options) {
        eprintln!("delve: {error}");
        return ExitCode::FAILURE;
    }
    if let Err(error) = cli::read_only_may(std::env::var_os("DELVE_READ_ONLY").is_some_and(|v| !v.is_empty()), &options) {
        eprintln!("delve: {error}");
        return ExitCode::FAILURE;
    }
    if let Err(error) = cli::write::check_logged_command(&options) {
        eprintln!("delve: {error}");
        return ExitCode::FAILURE;
    }
    let result = match options.group() {
        Command::Init => cli::init::run(&options),
        Command::Import => cli::import::run(&options),
        Command::Home => cli::home::run(&options),
        Command::Scan => read::scan(&options),
        Command::Find => read::find_command(&options),
        Command::Roots => read::roots_command(&options),
        Command::Health => read::health_command(&options),
        Command::Show => read::show(&options),
        Command::Cost => read::cost_command(),
        Command::Models => read::models_command(&options),
        Command::Actions => read::actions_command(&options),
        Command::Layout => read::layout_command(&options),
        Command::Plugins => read::plugins_command(&options),
        Command::Schema => read::schema_command(&options),
        Command::Shot => shot::run(&options),
        Command::Write => cli::write::change(&options),
        Command::Runs => cli::write::run_command(&options),
        Command::Report => cli::write::report_command(&options),
        Command::Chat => cli::write::chat(&options),
        Command::Local => cli::local::run(&options),
        Command::ToRead => cli::toread::run(&options),
        Command::Hunches => cli::hunches::run(&options),
        Command::Context => cli::context::run(&options),
        Command::Relies => cli::relies::run(&options),
        Command::Files => cli::files::run(&options),
        Command::Pdf => cli::pdf::run(&options),
        Command::Ingest => cli::ingest::run(&options),
        Command::Web => cli::web::run(&options),
        Command::Open => app::open(&options),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("delve: {error}");
            ExitCode::FAILURE
        }
    }
}
