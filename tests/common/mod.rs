//! What every test that starts the `delve` program shares (retro
//! 2026-12-06: nine copies of a hand-kept list of variables missed the new
//! `config.toml`, so tests read the user's real library and cost ledger).

use std::path::Path;
use std::process::Command;

/// Keeps a started `delve` off the user's own setup: every `DELVE_*`
/// variable (agent, model, library, cost ledger) removed, and
/// `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `XDG_DATA_HOME` on a folder
/// that doesn't exist, so no personal `config.toml`, state or library is
/// read. `tests/spawn_isolation.rs` checks that every test file calls it.
pub fn isolate(command: &mut Command) {
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("DELVE_") {
            command.env_remove(key);
        }
    }
    let none = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/no-config");
    command.env("XDG_CONFIG_HOME", &none);
    command.env("XDG_STATE_HOME", &none);
    command.env("XDG_DATA_HOME", &none);
}
