//! Where Delve keeps its state: `$XDG_STATE_HOME`, or `~/.local/state`,
//! read in one place. A shot can point this thread at another folder
//! (`delve shot --state-dir DIR`), so a batch of shots, each with its own
//! made-up state, runs in one process without changing its environment.

use std::cell::RefCell;
use std::path::PathBuf;

thread_local! {
    /// This thread's state folder, in place of the environment's (None: theirs).
    static HOME: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// The state folder: this thread's (`set_home`), else `$XDG_STATE_HOME`,
/// else `~/.local/state`.
pub fn home() -> PathBuf {
    if let Some(dir) = HOME.with(|h| h.borrow().clone()) {
        return dir;
    }
    std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".local/state"))
}

/// From now on `home()` says `dir` on this thread (None: the environment's
/// again).
pub fn set_home(dir: Option<PathBuf>) {
    HOME.with(|h| *h.borrow_mut() = dir);
}

/// True when this thread has a state-folder override (`set_home(Some(..))`),
/// as `delve shot --state-dir` and isolated tests set.
pub fn is_overridden() -> bool {
    HOME.with(|h| h.borrow().is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_home_holds_on_its_thread_only() {
        set_home(Some(PathBuf::from("/made/up/state")));
        assert_eq!(home(), PathBuf::from("/made/up/state"));
        let other = std::thread::spawn(home).join().unwrap();
        assert_ne!(other, PathBuf::from("/made/up/state"), "another thread keeps the environment's");
        set_home(None);
        assert_ne!(home(), PathBuf::from("/made/up/state"));
    }
}
