//! Platform shims for Linux (Wayland + X11) and macOS: clipboard, window app
//! id, opening URLs/files, desktop notifications, and primary shortcut modifier.

use std::ffi::OsStr;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowAttributes};

use crate::scene::file_paste::ClipboardFiles;
use crate::scene::welcome::Chosen;

/// Resets Unix `SIGPIPE` to `SIG_DFL` so piped CLI commands (`delve runs | head -n 10`)
/// exit quietly when the reader closes the pipe instead of panicking in `println!`.
/// No-op on non-Unix targets.
pub(crate) fn reset_sigpipe() {
    #[cfg(unix)]
    {
        const SIGPIPE: i32 = 13;
        const SIG_DFL: usize = 0;
        extern "C" {
            fn signal(sig: i32, handler: usize) -> usize;
        }
        // SAFETY: `signal(SIGPIPE, SIG_DFL)` restores the default kernel disposition
        // for broken-pipe writes at process startup before spawning threads.
        unsafe {
            let _ = signal(SIGPIPE, SIG_DFL);
        }
    }
}

/// Restores Unix `SIGPIPE` to `SIG_IGN` (Rust's default) for long-running server,
/// GUI/IPC, and subprocess-pipe paths (`delve serve`, desktop window, `delve explainer`)
/// so peer disconnects return `Err(ErrorKind::BrokenPipe)` instead of killing the process.
/// No-op on non-Unix targets.
pub(crate) fn ignore_sigpipe() {
    #[cfg(unix)]
    {
        const SIGPIPE: i32 = 13;
        const SIG_IGN: usize = 1;
        extern "C" {
            fn signal(sig: i32, handler: usize) -> usize;
        }
        // SAFETY: `signal(SIGPIPE, SIG_IGN)` sets process disposition to ignore SIGPIPE
        // before spawning server, IPC, or subprocess writer threads.
        unsafe {
            let _ = signal(SIGPIPE, SIG_IGN);
        }
    }
}

/// True when the platform's primary shortcut modifier is held:
/// `Cmd` (Super) or `Ctrl` on macOS, `Ctrl` on Linux.
pub(super) fn primary_modifier(modifiers: ModifiersState) -> bool {
    #[cfg(target_os = "macos")]
    {
        modifiers.super_key() || modifiers.control_key()
    }
    #[cfg(not(target_os = "macos"))]
    {
        modifiers.control_key()
    }
}

/// The window's app id on Wayland (`delve`, `delve-page`, for compositor
/// window rules), and a startup activation token (e.g.
/// `XDG_ACTIVATION_TOKEN`) so the compositor grants focus cleanly, on
/// Wayland and X11. winit 0.31 takes them as the backend's own attributes,
/// one backend's at a time. (As under 0.30, X11 gets the token only.)
/// No-op on macOS and non-Linux targets.
pub(super) fn with_platform(attributes: WindowAttributes, event_loop: &dyn ActiveEventLoop, id: &str, token: Option<&str>) -> WindowAttributes {
    #[cfg(target_os = "linux")]
    {
        use winit::platform::wayland::{ActiveEventLoopExtWayland, WindowAttributesWayland};
        use winit::platform::x11::WindowAttributesX11;
        use winit::window::ActivationToken;
        let token = token.map(str::trim).filter(|s| !s.is_empty()).map(|raw| ActivationToken::from_raw(raw.to_string()));
        if event_loop.is_wayland() {
            let wayland = WindowAttributesWayland::default().with_name(id, id);
            let wayland = match token {
                Some(token) => wayland.with_activation_token(token),
                None => wayland,
            };
            return attributes.with_platform_attributes(Box::new(wayland));
        }
        match token {
            Some(token) => attributes.with_platform_attributes(Box::new(WindowAttributesX11::default().with_activation_token(token))),
            None => attributes,
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (event_loop, id, token);
        attributes
    }
}

/// Turns the input method on or off for `window` (dictation, 9.x). winit
/// 0.31 deprecates `set_ime_allowed` for `request_ime_update`: this sends
/// what `set_ime_allowed` sent (a hint and purpose, an empty cursor area).
pub(super) fn allow_ime(window: &dyn Window, allowed: bool) {
    use winit::dpi::{LogicalPosition, LogicalSize};
    use winit::window::{ImeCapabilities, ImeEnableRequest, ImeHint, ImePurpose, ImeRequest, ImeRequestData};
    let request = if allowed {
        let capabilities = ImeCapabilities::new().with_hint_and_purpose().with_cursor_area();
        let data = ImeRequestData::default().with_hint_and_purpose(ImeHint::NONE, ImePurpose::Normal).with_cursor_area(LogicalPosition::new(0, 0).into(), LogicalSize::new(0, 0).into());
        match ImeEnableRequest::new(capabilities, data) {
            Some(enable) => ImeRequest::Enable(enable),
            None => return,
        }
    } else {
        ImeRequest::Disable
    };
    let _ = window.request_ime_update(request);
}

/// Requests OS/compositor focus on an existing window using pure `winit` APIs
/// (never invokes compositor-specific tools like `hyprctl`).
pub(super) fn focus_window(window: &dyn Window) {
    window.focus_window();
    #[cfg(target_os = "linux")]
    {
        window.request_user_attention(Some(winit::window::UserAttentionType::Informational));
    }
}

/// Opens a URL or local path in the OS default handler (detached).
pub(super) fn open_target(target: impl AsRef<OsStr>) {
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(target_os = "macos"))]
    let program = "xdg-open";
    let _ = Command::new(program).arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Spawns a detached `delve --fresh` window using the current executable.
#[cfg_attr(test, allow(dead_code))]
pub(super) fn spawn_fresh() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("can't locate delve binary: {e}"))?;
    Command::new(exe)
        .arg("--fresh")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("can't launch new-user test window: {e}"))
}

/// Spawns a detached `delve open --dir <dir>` window using the current executable.
#[cfg_attr(test, allow(dead_code))]
pub(super) fn spawn_library(dir: &std::path::Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("can't locate delve binary: {e}"))?;
    Command::new(exe)
        .arg("open")
        .arg("--dir")
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("can't open library in a new window: {e}"))
}

/// Sends a best-effort desktop notification (silent no-op if unavailable).
pub(crate) fn notify(title: &str, body: &str) {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("osascript")
            .args([
                "-e",
                "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv)\nend run",
                "--",
                title,
                body,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some() {
            let _ = Command::new("notify-send").args([title, body]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (title, body);
    }
}

/// Asks for a folder (the welcome screen's Ctrl+O): `start` is where the
/// dialog opens, `done` gets the answer, on another thread.
pub(crate) type Chooser = Box<dyn Fn(PathBuf, Box<dyn FnOnce(Chosen) + Send>)>;

/// An empty answer sooner than this is a dialog that never opened, not one
/// a person closed (rfd says None for both).
#[cfg(target_os = "linux")]
const NO_DIALOG_WITHIN: std::time::Duration = std::time::Duration::from_millis(300);

/// The system's folder dialog, off the window's event loop (step 9.6b),
/// through `rfd`: the desktop portal on Linux (zenity where there's none),
/// AppKit's panel on macOS. `done` gets the answer on the dialog's thread.
pub(crate) fn choose_folder(start: PathBuf, done: Box<dyn FnOnce(Chosen) + Send>) {
    #[cfg(target_os = "linux")]
    {
        // No session bus and no zenity: nothing to ask.
        let bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() || std::env::var_os("XDG_RUNTIME_DIR").is_some_and(|d| std::path::Path::new(&d).join("bus").exists());
        if !bus && !on_path("zenity") {
            return done(Chosen::NoDialog);
        }
        std::thread::spawn(move || {
            let asked = std::time::Instant::now();
            let picked = rfd::FileDialog::new().set_title("Choose a library folder").set_directory(&start).pick_folder();
            done(match picked {
                Some(dir) => Chosen::Picked(dir),
                None if asked.elapsed() < NO_DIALOG_WITHIN => Chosen::NoDialog,
                None => Chosen::Cancelled,
            });
        });
    }
    #[cfg(target_os = "macos")]
    {
        // The panel runs on the main thread: rfd's async dialog hands it
        // there, and this thread waits for its answer.
        std::thread::spawn(move || {
            let picked = block_on(rfd::AsyncFileDialog::new().set_title("Choose a library folder").set_directory(&start).pick_folder());
            done(picked.map_or(Chosen::Cancelled, |handle| Chosen::Picked(handle.path().to_path_buf())));
        });
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = start;
        done(Chosen::NoDialog);
    }
}

/// Asks for files (the Files pane's Ctrl+N, 10.2b-3; the palette's
/// reference import, 10.10a-2a): `start` is where the dialog opens, the
/// `PickFor` what it's for, `done` gets the answer, on another thread.
pub(crate) type FilePicker = Box<dyn Fn(PathBuf, super::import_refs::PickFor, Box<dyn FnOnce(crate::scene::files_pane::Picked) + Send>)>;

/// The dialog's title and, for references, its filter (name, extensions).
#[cfg_attr(test, allow(dead_code))]
fn pick_title(pick_for: &super::import_refs::PickFor) -> (&'static str, Option<(&'static str, &'static [&'static str])>) {
    match pick_for {
        super::import_refs::PickFor::Files => ("Add files to files/", None),
        super::import_refs::PickFor::References { .. } => ("Import references (.bib, .ris)", Some(("BibTeX or RIS", &["bib", "ris", "BIB", "RIS"]))),
    }
}

/// The system's file dialog for files to copy into `files/` or reference
/// files to import, as `choose_folder` asks for a folder (the portal or
/// zenity on Linux, AppKit's panel on macOS), several at once. (Tests use
/// a fake.)
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn pick_files(start: PathBuf, pick_for: super::import_refs::PickFor, done: Box<dyn FnOnce(crate::scene::files_pane::Picked) + Send>) {
    use crate::scene::files_pane::Picked;
    let (title, filter) = pick_title(&pick_for);
    #[cfg(target_os = "linux")]
    {
        let bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() || std::env::var_os("XDG_RUNTIME_DIR").is_some_and(|d| std::path::Path::new(&d).join("bus").exists());
        if !bus && !on_path("zenity") {
            return done(Picked::NoDialog);
        }
        std::thread::spawn(move || {
            let asked = std::time::Instant::now();
            let mut dialog = rfd::FileDialog::new().set_title(title).set_directory(&start);
            if let Some((name, extensions)) = filter {
                dialog = dialog.add_filter(name, extensions);
            }
            let picked = dialog.pick_files();
            done(match picked {
                Some(paths) => Picked::Files(paths),
                None if asked.elapsed() < NO_DIALOG_WITHIN => Picked::NoDialog,
                None => Picked::Cancelled,
            });
        });
    }
    #[cfg(target_os = "macos")]
    {
        std::thread::spawn(move || {
            let mut dialog = rfd::AsyncFileDialog::new().set_title(title).set_directory(&start);
            if let Some((name, extensions)) = filter {
                dialog = dialog.add_filter(name, extensions);
            }
            let picked = block_on(dialog.pick_files());
            done(picked.map_or(Picked::Cancelled, |handles| Picked::Files(handles.iter().map(|h| h.path().to_path_buf()).collect())));
        });
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (start, title, filter);
        done(Picked::NoDialog);
    }
}

/// Whether `program` is on `PATH`.
#[cfg(target_os = "linux")]
fn on_path(program: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// Runs `future` to its end on this thread (the macOS dialog's wait).
#[cfg(target_os = "macos")]
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Wake, Waker};
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: std::sync::Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(std::sync::Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::park();
    }
}

/// Reads raw text from the system clipboard, or None.
fn read_clipboard_raw() -> Option<String> {
    #[cfg(test)]
    if let Some(text) = fake_text() {
        return text;
    }
    #[cfg(target_os = "macos")]
    {
        run_paste("pbpaste", &[])
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            run_paste("wl-paste", &["--no-newline", "--type", "text/plain"])
                .or_else(|| run_paste("xclip", &["-selection", "clipboard", "-o"]))
                .or_else(|| run_paste("xsel", &["--clipboard", "--output"]))
        } else {
            run_paste("xclip", &["-selection", "clipboard", "-o"])
                .or_else(|| run_paste("xsel", &["--clipboard", "--output"]))
                .or_else(|| run_paste("wl-paste", &["--no-newline", "--type", "text/plain"]))
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn run_paste(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// A clipboard tool's output as bytes (an image), or None.
#[cfg(target_os = "linux")]
fn run_paste_bytes(program: &str, args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    output.status.success().then_some(output.stdout)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn run_copy(program: &str, args: &[&str], text: &str) -> bool {
    let child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    let Ok(mut child) = child else { return false };
    let wrote = child.stdin.take().is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
    wrote && child.wait().is_ok_and(|s| s.success())
}

/// The clipboard as one line of text, or None.
pub(super) fn paste() -> Option<String> {
    let text = read_clipboard_raw()?;
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // A name, not a document: keep it to a sane length.
    let line: String = line.chars().take(300).collect();
    (!line.is_empty()).then_some(line)
}

#[cfg(test)]
thread_local! {
    /// A test's clipboard: (files or an image, text). None: the real one.
    static FAKE: std::cell::RefCell<Option<(Option<crate::scene::file_paste::ClipboardFiles>, Option<String>)>> = const { std::cell::RefCell::new(None) };
}

/// Tests: what the clipboard holds from now on, on this thread (None,
/// None: the real one again). A test never reads the real clipboard.
#[cfg(test)]
pub(super) fn fake_clipboard(files: Option<crate::scene::file_paste::ClipboardFiles>, text: Option<String>) {
    let fake = (files.is_some() || text.is_some()).then_some((files, text));
    FAKE.with(|f| *f.borrow_mut() = fake);
}

/// Files a file manager copied (`text/uri-list`), or an image
/// (`image/png`), when the clipboard holds them; None for text, or
/// nothing. Linux only (wl-paste on Wayland, else xclip); None elsewhere.
pub(super) fn clipboard_files() -> Option<ClipboardFiles> {
    // A test reads only its fake: none set is an empty clipboard.
    #[cfg(test)]
    {
        FAKE.with(|f| f.borrow().clone()).and_then(|fake| fake.0)
    }
    #[cfg(not(test))]
    {
        desktop_clipboard_files()
    }
}

/// `clipboard_files` from the desktop's own clipboard.
#[cfg_attr(test, allow(dead_code))]
fn desktop_clipboard_files() -> Option<ClipboardFiles> {
    #[cfg(target_os = "linux")]
    {
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let read = |kind: &str| -> Option<Vec<u8>> {
            if wayland {
                run_paste_bytes("wl-paste", &["--no-newline", "--type", kind])
            } else {
                run_paste_bytes("xclip", &["-selection", "clipboard", "-t", kind, "-o"])
            }
        };
        let kinds = if wayland { run_paste_bytes("wl-paste", &["--list-types"]) } else { run_paste_bytes("xclip", &["-selection", "clipboard", "-t", "TARGETS", "-o"]) }?;
        let kinds = String::from_utf8_lossy(&kinds);
        let has = |kind: &str| kinds.lines().any(|l| l.trim() == kind);
        if has("text/uri-list") {
            let paths = uri_list_paths(&String::from_utf8_lossy(&read("text/uri-list")?));
            if !paths.is_empty() {
                return Some(ClipboardFiles::Files(paths));
            }
        }
        if has("image/png") {
            return read("image/png").filter(|b| !b.is_empty()).map(ClipboardFiles::Png);
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// The local files a `text/uri-list` names (`file:///a%20b.pdf`, or
/// `file://localhost/...`), in order; comments and other schemes skipped.
pub(super) fn uri_list_paths(list: &str) -> Vec<PathBuf> {
    list.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("file://"))
        .filter_map(|rest| rest.strip_prefix("localhost").unwrap_or(rest).strip_prefix('/').map(|p| format!("/{p}")))
        .filter_map(|p| percent_decoded(&p))
        .map(PathBuf::from)
        .collect()
}

/// `%20` and the like decoded; None when it isn't UTF-8.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        match (bytes[i], bytes.get(i + 1).copied().and_then(hex), bytes.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (b, _, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// A test's fake clipboard text, when one is set: Some(None) is an empty one.
#[cfg(test)]
fn fake_text() -> Option<Option<String>> {
    FAKE.with(|f| f.borrow().as_ref().map(|(_, text)| text.clone()))
}

/// The clipboard as it is, line breaks and all.
pub(super) fn paste_text() -> Option<String> {
    let text: String = read_clipboard_raw()?.chars().take(200_000).collect();
    (!text.is_empty()).then_some(text)
}

/// Puts text on the clipboard. False when no clipboard tool succeeded.
pub(super) fn copy(text: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        run_copy("pbcopy", &[], text)
    }
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            run_copy("wl-copy", &["--type", "text/plain"], text)
                || run_copy("xclip", &["-selection", "clipboard", "-i"], text)
                || run_copy("xsel", &["--clipboard", "--input"], text)
        } else {
            run_copy("xclip", &["-selection", "clipboard", "-i"], text)
                || run_copy("xsel", &["--clipboard", "--input"], text)
                || run_copy("wl-copy", &["--type", "text/plain"], text)
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = text;
        false
    }
}
