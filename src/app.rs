//! The window (refactor 3a, Dec 3 2026: out of `main.rs`): `open`, the
//! main and page windows' surfaces, the `winit` event loop
//! (`ApplicationHandler`) and the key router (`key_on`). Platform shims
//! (clipboard, app id, open, notify, modifiers) live in `platform.rs`;
//! what wakes the loop and the handler `run_app` owns, in `wake.rs`.

mod actions;
mod file_drop;
mod held;
mod import_refs;
mod ipc;
mod lookup;
mod page_win;
pub(crate) mod platform;
mod wake;
mod web_keep;
mod web_read;
mod welcome;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::cursor::CursorIcon;
use winit::dpi::{LogicalSize, PhysicalPosition};
use winit::event::{ButtonSource, ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowAttributes, WindowId};

use self::platform::{allow_ime, copy, notify, paste, paste_text, primary_modifier, with_platform};
use crate::cli::Options;
use crate::gpu::{self, Gpu};
use crate::plex;
use crate::scene::{self, ImeTo, PaneTook, Scene, SidePane};
use crate::sync;

/// How often the folder is checked for changes.
const CHECK: Duration = Duration::from_millis(1500);
/// How often the desktop's animation setting is read again.
const MOTION_CHECK: Duration = Duration::from_secs(15);

/// With `DELVE_FPS` set, the window prints its frames a second to stderr
/// every 10 seconds (to see what the idle pulse costs).
struct Frames {
    on: bool,
    count: u32,
    since: Instant,
}

impl Frames {
    fn new() -> Self {
        Frames { on: std::env::var_os("DELVE_FPS").is_some(), count: 0, since: Instant::now() }
    }

    fn count(&mut self, now: Instant) {
        if !self.on {
            return;
        }
        self.count += 1;
        let took = now.duration_since(self.since).as_secs_f32();
        if took >= 10.0 {
            eprintln!("delve: {:.1} frames a second over {took:.0} s", self.count as f32 / took);
            self.count = 0;
            self.since = now;
        }
    }
}

/// What wakes the `winit` event loop from another thread (the local IPC
/// listener, the dialogs, the import), down `wake::Waker`'s channel.
#[derive(Debug)]
enum AppEvent {
    DeepLink(delve::deeplink::DeepLink),
    Raise,
    /// The welcome screen's folder dialog answered (`welcome.rs`).
    Chosen,
    /// The welcome screen's import ended (`welcome.rs`).
    Imported,
    /// The Files pane's file dialog answered (Ctrl+N, 10.2b-3).
    Picked,
    /// A DOI or ISBN lookup answered (`lookup.rs`, 10.10a-2b).
    LookedUp,
    /// The web reader's read answered (`web_read.rs`, 10.10b-1b).
    WebRead,
    /// The web reader's keep finished (`web_keep.rs`, 10.10b-2d-1).
    WebKept,
}

struct Surface {
    window: Arc<dyn Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    /// What made the GPU, kept for the page window's surface.
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
}

/// Window title for the main window (`is_page == false`) or page window (`is_page == true`).
pub(crate) fn window_title(is_page: bool, is_fresh: bool) -> &'static str {
    match (is_page, is_fresh) {
        (true, true) => "Delve · page (new-user test)",
        (true, false) => "Delve · page",
        (false, true) => "Delve (new-user test)",
        (false, false) => "Delve",
    }
}

pub(crate) struct App {
    pub(crate) scene: Scene,
    surface: Option<Surface>,
    error: Option<String>,
    pub(crate) modifiers: ModifiersState,
    cursor: (f32, f32),
    next_check: Instant,
    /// When to read the desktop's animation setting again.
    next_motion: Instant,
    /// The next frame for moving pulses, when they're on the die.
    next_frame: Option<Instant>,
    sync: sync::Sync,
    /// Whether the input method is on (see `sync_ime`).
    ime: bool,
    frames: Frames,
    /// When to read the chat's reply on its way next.
    next_chat: Instant,
    /// The page window (Dec 2 2026): the side panel in a second window,
    /// drawn with the main window's GPU.
    page: Option<PageSurface>,
    /// The pointer in the page window (physical pixels, its own).
    page_cursor: (f32, f32),
    /// Ctrl+Shift+P (or the setting at start) asked to open or close the
    /// page window; done where the windows can be made (`apply_page`).
    want_page: Option<bool>,
    /// Which windows have the keyboard: the main one, the page window.
    focused: [bool; 2],
    /// Background plugin `command` action completions `(message, is_error)`.
    plugin_tx: mpsc::Sender<(String, bool)>,
    plugin_rx: mpsc::Receiver<(String, bool)>,
    plugin_pending: usize,
    /// RAII single-instance Unix socket listener for this library.
    ipc: Option<ipc::IpcServer>,
    /// The key last pressed, so its repeats act only while it hasn't
    /// written or asked (`held.rs`).
    held: Option<held::Held>,
    /// The welcome screen (9.6b), the window's only view until a library
    /// opens (`welcome.rs`); the folder dialog (a fake in tests) and its
    /// answers, which wake the loop through `proxy`.
    welcome: Option<scene::welcome::Welcome>,
    chooser: platform::Chooser,
    chosen: (mpsc::Sender<scene::welcome::Chosen>, mpsc::Receiver<scene::welcome::Chosen>),
    /// The file dialog (the Files pane's Ctrl+N, the palette's reference
    /// import; a fake in tests) and its answers, each with what it was for.
    picker: platform::FilePicker,
    picked: (mpsc::Sender<import_refs::Answer>, mpsc::Receiver<import_refs::Answer>),
    /// The add box's lookups: what fetches (a fake in tests), and answers.
    pub(crate) fetcher: lookup::SharedFetcher,
    lookups: (mpsc::Sender<lookup::Answer>, mpsc::Receiver<lookup::Answer>),
    /// The web reader's reads (through `fetcher`), and answers.
    pub(crate) web_reads: (mpsc::Sender<web_read::Answer>, mpsc::Receiver<web_read::Answer>),
    /// The web reader's keeps: what prints a page (a fake in tests), and
    /// the copies made.
    pub(crate) printer: web_keep::SharedPrinter,
    pub(crate) web_keeps: (mpsc::Sender<web_keep::Answer>, mpsc::Receiver<web_keep::Answer>),
    /// The welcome screen's import, running off this thread (9.6c, `welcome.rs`).
    import: Option<welcome::Importing>,
    /// Wakes the loop from another thread with an `AppEvent`; the loop
    /// takes them from `wakes` in send order (`wake.rs`).
    proxy: Option<wake::Waker>,
    wakes: Option<mpsc::Receiver<AppEvent>>,
    /// The welcome screen's drop, fetched and on its way (`welcome.rs`).
    drop_fetch: Option<winit::event_loop::AsyncRequestSerial>,
    /// A pending file drop onto a page in the main or page window (`file_drop.rs`).
    page_drop: file_drop::DropState,
    /// Links and files sent to the browser or the system's app: a held key
    /// that opened one is spent (`held.rs`).
    opens: u64,
    /// Dry-run log of URLs opened by plugin actions in tests.
    #[cfg(test)]
    pub(crate) opened_urls: Vec<String>,
    /// Dry-run counter of `core.launch_fresh` invocations in tests.
    #[cfg(test)]
    fresh_launches: usize,
    /// Dry-run log of libraries spawned in a new window (`Shift+Enter`) in tests.
    #[cfg(test)]
    spawned_libraries: Vec<PathBuf>,
    /// Tests: what woke the loop, as handled, and each raise.
    #[cfg(test)]
    woke: Vec<String>,
}

/// Which of Delve's windows an event came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Win {
    Main,
    Page,
}

/// Which of Delve's windows `id` is, given the main and page windows'
/// ids (None: not open). None for any other: a window already closed.
fn which_window(id: WindowId, main: Option<WindowId>, page: Option<WindowId>) -> Option<Win> {
    if page == Some(id) {
        Some(Win::Page)
    } else if main == Some(id) {
        Some(Win::Main)
    } else {
        None
    }
}

/// The page window's surface; the GPU is the main window's.
struct PageSurface {
    window: Arc<dyn Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

/// Checks that `dir` looks like a Delve library (or research folder) before
/// opening the window, so a first-time user gets a clear pointer to `delve init`.
pub(crate) fn check_library_dir(dir: &Path) -> Result<(), String> {
    if dir.is_dir() && (crate::graph::is_library(dir) || dir.join("README.md").is_file() || dir.join("thoughts").is_dir()) {
        return Ok(());
    }
    let shown = dir.display();
    Err(format!(
        "no library found at {shown}\n\n\
         Create one with:\n  delve init \"{shown}\"\n\n\
         Or point Delve at an existing library with --dir FOLDER, DELVE_DIR, or ~/.config/delve/config.toml."
    ))
}

pub fn open(options: &Options) -> Result<bool, String> {
    let library_slug = options.library.as_deref().or_else(|| options.open_target.as_ref().and_then(delve::deeplink::DeepLink::library));
    let explicit_dir = options.dir_explicit.then_some(options.dir.as_path());
    let (resolved_dir, from) = delve::deeplink::resolve_library_place(library_slug, explicit_dir, &crate::config::load())?;
    if options.dry_run {
        // (No window: today's error, and the CLI's.)
        check_library_dir(&resolved_dir)?;
        let dir = std::fs::canonicalize(&resolved_dir).unwrap_or(resolved_dir);
        crate::cli::read::print_open_dry_run(&dir, library_slug, options.open_target.as_ref(), options.id.as_deref(), options.json);
        return Ok(true);
    }
    // No library there: the window opens on the welcome screen (9.6b), and
    // stderr still says what it said before.
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let (start, said) = welcome::start_on(&resolved_dir, from, crate::config::fresh_library_dir(), home);
    if let Some(said) = said {
        eprintln!("delve: {said}");
    }
    let dir = match start {
        welcome::Start::Library(dir) => dir,
        welcome::Start::Welcome(_) => return open_window(start, options),
    };
    // Absolute, so the paths handed to git and IPC mean the same from its top level.
    let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
    platform::ignore_sigpipe();
    let initial_link = options.open_target.clone().or_else(|| {
        options.id.as_ref().filter(|id| delve::deeplink::valid_id(id)).map(|id| delve::deeplink::DeepLink::Page {
            id: id.clone(),
            library: library_slug.map(str::to_string),
        })
    });
    let handoff = match &initial_link {
        Some(link) => ipc::IpcRequest::DeepLink { link: link.clone() },
        None => ipc::IpcRequest::Raise,
    };
    match ipc::try_send(&dir, &handoff) {
        Ok(true) => return Ok(true),
        Ok(false) => {}
        Err(err) => eprintln!("delve: single-instance handoff failed ({err}); opening a new window"),
    }
    open_window(welcome::Start::Library(dir), options)
}

/// The window on `start` (a library, or the welcome screen), until it closes.
fn open_window(start: welcome::Start, options: &Options) -> Result<bool, String> {
    platform::ignore_sigpipe();
    let event_loop = EventLoop::new().map_err(|e| format!("no display to open a window on: {e}"))?;
    let mut app = App::starting(start, false);
    let (waker, wakes) = wake::Waker::new(event_loop.create_proxy());
    (app.proxy, app.wakes) = (Some(waker), Some(wakes));
    app.bind_ipc();
    // (A link or id asked for with no library waits for one: dropped.)
    let library = app.welcome.is_none();
    if let Some(link) = options.open_target.as_ref().filter(|_| library) {
        app.scene.apply_deep_link(link, Instant::now() - Duration::from_secs(1));
    } else if let Some(id) = options.id.as_ref().filter(|_| library) {
        app.scene.go(id, Instant::now() - Duration::from_secs(1), false);
    }
    // (`run_app` drops its handler as the loop ends: `wake::Running`'s
    // drop is the quit hook, `App::loop_ended`, and the App comes back.)
    let running = Rc::new(RefCell::new(app));
    event_loop.run_app(Box::new(wake::Running(running.clone()))).map_err(|e| e.to_string())?;
    let mut app = Rc::try_unwrap(running).map_err(|_| "the window's event loop kept the window".to_string())?.into_inner();
    // The window closed as the loop ended; the last commit/push run after.
    // A chat reply cut off by closing the window still spent: its line.
    app.scene.chat_stop();
    // An export cut off by closing: stopped, its half-made files removed.
    app.scene.export_abandon();
    save_on_close(&mut app.scene);
    app.take_written();
    if let Some(problem) = app.sync.flush() {
        // The window is gone, and from the launcher nobody reads stderr.
        eprintln!("delve: {problem}");
        notify("Delve", &problem);
    }
    match app.error {
        Some(error) => Err(error),
        None => Ok(true),
    }
}

impl App {
    /// A window's App on `scene` (no window yet).
    pub(crate) fn new(scene: Scene, sync: sync::Sync, ipc: Option<ipc::IpcServer>) -> App {
        let (plugin_tx, plugin_rx) = mpsc::channel();
        App {
            scene,
            surface: None,
            error: None,
            modifiers: ModifiersState::empty(),
            cursor: (0.0, 0.0),
            next_check: Instant::now() + CHECK,
            next_motion: Instant::now() + MOTION_CHECK,
            next_frame: None,
            sync,
            ime: false,
            frames: Frames::new(),
            next_chat: Instant::now(),
            page: None,
            page_cursor: (0.0, 0.0),
            want_page: None,
            focused: [false; 2],
            plugin_tx,
            plugin_rx,
            plugin_pending: 0,
            ipc,
            held: None,
            welcome: None,
            chooser: Box::new(platform::choose_folder),
            chosen: mpsc::channel(),
            // (Tests never open the real dialog: a test sets its own fake.)
            #[cfg(not(test))]
            picker: Box::new(platform::pick_files),
            #[cfg(test)]
            picker: Box::new(|_, _, done| done(scene::files_pane::Picked::NoDialog)),
            picked: mpsc::channel(),
            fetcher: lookup::fetcher(),
            lookups: lookup::channel(),
            web_reads: web_read::channel(),
            printer: web_keep::printer(),
            web_keeps: web_keep::channel(),
            import: None,
            proxy: None,
            wakes: None,
            drop_fetch: None,
            page_drop: file_drop::DropState::default(),
            opens: 0,
            #[cfg(test)]
            opened_urls: Vec::new(),
            #[cfg(test)]
            fresh_launches: 0,
            #[cfg(test)]
            spawned_libraries: Vec::new(),
            #[cfg(test)]
            woke: Vec::new(),
        }
    }

    /// Reads the agents' logs. An agent that finished hands the thought files
    /// it wrote to sync, like the window's own changes. True when there are
    /// cards to redraw (their clocks tick while one runs).
    fn poll_agents(&mut self) -> bool {
        self.scene.board.agents.poll();
        // A run that just finished says so (its debrief waits for a click).
        let reading = self.scene.side_pane_is_open(SidePane::Debrief);
        self.scene.agents_polled();
        let closed = reading && !self.scene.side_pane_is_open(SidePane::Debrief);
        let now = Instant::now();
        let folders = [self.scene.dir.join("pages"), self.scene.dir.join("thoughts")];
        for (_, paths) in self.scene.board.agents.take_finished() {
            // Only pages in this library (or today's thought files) are ever committed.
            let paths: Vec<PathBuf> = paths.into_iter().filter(|p| is_page_path(p, &folders)).collect();
            if !paths.is_empty() {
                let n = paths.len();
                self.sync.note(paths, format!("agent wrote {n} page{}", if n == 1 { "" } else { "s" }), now);
            }
        }
        !self.scene.board.agents.cards.is_empty() || closed
    }

    /// Hands the files the window just wrote to sync.
    fn take_written(&mut self) {
        let now = Instant::now();
        for (paths, what) in std::mem::take(&mut self.scene.written) {
            self.sync.note(paths, what, now);
        }
    }

    /// Puts copied text on the system clipboard (or keeps `scene.copied` in dry mode).
    fn take_copied(&mut self) {
        if self.scene.dry.is_some() {
            if let Some(text) = self.scene.copied.clone() {
                if !self.scene.copy_said(&text) {
                    self.scene.say(format!("Copied \"{text}\""), false);
                }
            }
            return;
        }
        if let Some(text) = self.scene.copied.take() {
            if copy(&text) {
                if !self.scene.copy_said(&text) {
                    self.scene.say(format!("Copied \"{text}\""), false);
                }
            } else {
                self.scene.say("Couldn't copy: the clipboard tool didn't run".into(), true);
            }
        }
    }

    /// Opens any validated Markdown web URL queued by a click or keyboard Enter.
    fn take_opened_url(&mut self) {
        // A file chip's click: the file in its system app (a PDF only when
        // the reader can't open it, `pdf_pane.rs`).
        if let Some(path) = self.scene.take_open_file() {
            self.open_outside(path);
        }
        if let Some(url) = self.scene.take_open_url() {
            self.open_outside(url);
        }
    }

    /// Both windows draw again: the page window follows every change.
    fn redraw(&self) {
        if let Some(surface) = &self.surface {
            surface.window.request_redraw();
        }
        if let Some(page) = &self.page {
            page.window.request_redraw();
        }
    }

    fn start(&mut self, event_loop: &dyn ActiveEventLoop) -> Result<(), String> {
        let token = std::env::var("XDG_ACTIVATION_TOKEN").ok();
        let is_fresh = self.scene.board.fresh_sandbox.is_some()
            || self.welcome.as_ref().is_some_and(|w| w.fresh_sandbox.is_some());
        let title = window_title(false, is_fresh);
        let attributes = WindowAttributes::default().with_title(title).with_surface_size(LogicalSize::new(1440.0, 900.0)).with_min_surface_size(LogicalSize::new(plex::MIN_W, plex::MIN_H));
        let attributes = with_platform(attributes, event_loop, "delve", token.as_deref());
        let window: Arc<dyn Window> = Arc::from(event_loop.create_window(attributes).map_err(|e| format!("the window could not be opened: {e}"))?);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(Box::new(event_loop.owned_display_handle())));
        let surface = instance.create_surface(window.clone()).map_err(|e| format!("the window can't be drawn to: {e}"))?;
        let (adapter, device, queue) = gpu::open(&instance, Some(&surface))?;
        let size = window.surface_size();
        let mut config = surface.get_default_config(&adapter, size.width.max(1), size.height.max(1)).ok_or("this graphics card can't draw to the window")?;
        let formats = surface.get_capabilities(&adapter).formats;
        config.format = formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(config.format);
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        self.scene.resize(size.width as f32, size.height as f32, window.scale_factor() as f32);
        self.surface = Some(Surface { gpu: Gpu::new(device, queue, config.format), window, surface, config, instance, adapter });
        // The page window, as kept from last time.
        if self.scene.settings.page_window {
            self.want_page = Some(true);
        }
        Ok(())
    }

    /// A window got the keyboard (`gained`) or lost it: the idle pulse and
    /// the blinking lights rest only while neither window has it.
    fn focus_changed(&mut self, gained: bool) {
        // A key held as the keyboard went elsewhere never comes up here.
        if !gained {
            self.held = None;
            self.scene.caps_let_go();
            self.scene.input_mouse_up();
            self.scene.edit_mouse_up();
            self.scene.text_mouse_up();
        }
        self.scene.focused = self.focused.iter().any(|f| *f);
        self.next_frame = None;
        self.redraw();
    }

    fn draw(&mut self) {
        let now = Instant::now();
        let Some(surface) = &mut self.surface else { return };
        let quads = frame_of(&mut self.scene, self.welcome.as_mut(), &surface.gpu, now);
        use wgpu::CurrentSurfaceTexture as Frame;
        let frame = match surface.surface.get_current_texture() {
            Frame::Success(frame) | Frame::Suboptimal(frame) => frame,
            Frame::Outdated | Frame::Lost => {
                surface.surface.configure(&surface.gpu.device, &surface.config);
                surface.window.request_redraw();
                return;
            }
            Frame::Timeout => {
                surface.window.request_redraw();
                return;
            }
            _ => return,
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let camera = self.scene.view(now);
        surface.gpu.draw_view(&view, surface.config.width, surface.config.height, self.scene.background(), &quads, &camera);
        surface.window.pre_present_notify();
        surface.gpu.queue.present(frame);
        // The next frame only as soon as what moves needs it: the screen's
        // rate for the zoom, the short rolls and an agent's pulses (20 a
        // second while another window has the keyboard), 10 while the buses
        // breathe, a blink's edges, else none (`motion::wait`).
        let now = Instant::now();
        match self.scene.next_frame(now) {
            Some(at) if at <= now => {
                surface.window.request_redraw();
                // (What moves may be in the page window: its board's lights.)
                if let Some(page) = &self.page {
                    page.window.request_redraw();
                }
                self.next_frame = None;
            }
            next => self.next_frame = next,
        }
        self.frames.count(now);
        // A PDF the reader couldn't open lands from its thread in a frame.
        self.take_opened_url();
    }

    fn update_cursor(&mut self) {
        let (x, y) = self.cursor;
        let pointing = self.welcome.as_ref().map_or_else(|| self.scene.pointing(x, y), |w| self.scene.welcome_pointing(w, x, y));
        if let Some(surface) = &self.surface {
            surface.window.set_cursor(if pointing { CursorIcon::Pointer } else { CursorIcon::Default }.into());
        }
    }

    /// A key from either window: the same in both (they show one scene).
    /// After it, the pointer is read again in the window that has the
    /// keyboard. True when it means quit.
    fn key_from(&mut self, win: Win, key: &Key, text: Option<&str>) -> bool {
        let quit = self.key_in(key, text);
        if win == Win::Page && self.scene.page_open() {
            let (x, y) = self.page_point();
            self.scene.on_page(|scene| scene.point_at(x, y));
        }
        quit
    }

    /// A window's close button. The main window's quits Delve (and closes
    /// the page window with it): true. The page window's closes it alone,
    /// kept closed, and the side panel comes back to the main window.
    fn close_window(&mut self, win: Win) -> bool {
        match win {
            Win::Main => true,
            Win::Page => {
                self.page = None;
                // Its keyboard went with it (no Focused(false) comes from
                // a window that's gone).
                self.focused[1] = false;
                self.scene.focused = self.focused.iter().any(|f| *f);
                self.scene.close_page_window();
                self.scene.keep_page_window(false);
                self.redraw();
                false
            }
        }
    }

    /// The mouse's Back button: as Backspace (a view in the map's place
    /// goes back to the map). Like any press, it calls off the chat's
    /// close ask.
    fn mouse_back(&mut self) {
        self.scene.guide_walk_arm();
        self.scene.chat_call_off_close_ask();
        if !self.scene.cover_back(Instant::now()) {
            self.scene.back(Instant::now());
        }
        self.walk_watch();
        self.redraw();
    }

    /// The mouse's Forward button: as Alt+→.
    fn mouse_forward(&mut self) {
        self.scene.guide_walk_arm();
        self.scene.chat_call_off_close_ask();
        if !self.scene.cover_open() && !self.scene.modal_holds_keys() {
            self.scene.forward(Instant::now());
        }
        self.walk_watch();
        self.redraw();
    }

    /// After a key or click: the guide's first walk moves on by itself
    /// when the step it waited for was done (`scene/guide/walk.rs`).
    fn walk_watch(&mut self) {
        if self.scene.guide_walk_watch(Instant::now()) {
            self.redraw();
        }
    }

    /// The left button went down: on a key cap, it sinks (and the press is
    /// the cap's alone). Elsewhere nothing happens until it's let go.
    fn mouse_down(&mut self) {
        if self.welcome.is_some() {
            return;
        }
        // (A press while HEALTH's paid question waits only calls it off;
        // its release then does nothing: `Scene::cap_press`.)
        self.scene.pointer_shift(self.modifiers.shift_key());
        if self.scene.cap_press(self.cursor.0, self.cursor.1)
            || self.scene.input_mouse_down(self.cursor.0, self.cursor.1)
            || self.scene.bar_mouse_down(self.cursor.0, self.cursor.1)
            || self.scene.edit_mouse_down(self.cursor.0, self.cursor.1, Instant::now())
            || self.scene.text_mouse_down(self.cursor.0, self.cursor.1, Instant::now())
        {
            self.redraw();
        }
    }

    /// The left button let go: a cap pressed and let go on fires its action/key;
    /// one let go off is cancelled (nothing under it is clicked either).
    /// Otherwise the usual click. True: quit.
    fn mouse_up(&mut self) -> bool {
        if self.welcome.is_some() {
            return self.welcome_mouse_up();
        }
        self.scene.guide_walk_arm();
        let quit = self.mouse_up_routed();
        self.walk_watch();
        quit
    }

    fn mouse_up_routed(&mut self) -> bool {
        let quit = match self.scene.cap_release(self.cursor.0, self.cursor.1) {
            scene::caps::Release::Fire(fire) => self.press_cap(&fire),
            scene::caps::Release::Cancelled => false,
            scene::caps::Release::NotCaps => {
                if !self.scene.input_mouse_up() && !self.scene.edit_mouse_up() && !self.scene.text_mouse_up() {
                    let now = Instant::now();
                    let action = self.scene.click(self.cursor.0, self.cursor.1, now);
                    self.take_copied();
                    self.take_opened_url();
                    self.take_lookup();
                    self.take_web_read();
                    self.take_web_keep();
                    if self.scene.take_library_hub() {
                        self.open_library_hub();
                        return false;
                    }
                    if let Some(action_id) = action {
                        return self.run_palette_action(&action_id, now);
                    }
                }
                false
            }
        };
        self.scene.point_at(self.cursor.0, self.cursor.1);
        self.update_cursor();
        self.redraw();
        quit
    }

    /// Routes one key press through `src/app/actions.rs` (`ActionRegistry`).
    fn key_on(&mut self, key: &Key, text: Option<&str>) -> bool {
        self.route_key(key, text)
    }

    /// A side pane took the key (`scene/side_pane.rs`): HEALTH's copy goes
    /// to the clipboard, then what's under the pointer is asked again and
    /// the window draws.
    fn pane_took(&mut self, took: PaneTook) {
        match took {
            PaneTook::Copied => self.take_copied(),
            PaneTook::Pointer => {}
        }
        // The Files pane's Enter and O queue a file or its folder; its
        // Ctrl+N asks for the file dialog.
        self.take_opened_url();
        self.take_web_read();
        self.take_web_keep();
        if self.scene.take_files_pick() {
            self.ask_pick(import_refs::PickFor::Files);
        }
        self.scene.point_at(self.cursor.0, self.cursor.1);
        self.update_cursor();
        self.redraw();
    }
}

impl ApplicationHandler for App {
    /// Something another thread sent woke the loop (`wake.rs`).
    fn proxy_wake_up(&mut self, _event_loop: &dyn ActiveEventLoop) {
        self.woken();
    }

    /// The windows are made here (winit 0.31 sends no `resumed` on the desktop).
    fn can_create_surfaces(&mut self, event_loop: &dyn ActiveEventLoop) {
        if self.surface.is_some() {
            return;
        }
        if let Err(error) = self.start(event_loop) {
            self.error = Some(error);
            event_loop.exit();
            return;
        }
        // The page window, when it was kept open.
        self.apply_page(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        if self.welcome.is_some() {
            return self.welcome_wait(event_loop);
        }
        self.take_written();
        if let Some((text, problem)) = self.sync.tick(Instant::now()) {
            self.scene.board.sync.problem = problem.then(|| text.clone());
            self.scene.board.sync.said = Some((text.clone(), Instant::now()));
            self.scene.say(text, problem);
            self.redraw();
        }
        if Instant::now() >= self.next_check {
            self.next_check = Instant::now() + CHECK;
            let folder = self.scene.reload_if_changed();
            let said = self.scene.said_expired(Instant::now());
            let agents = self.poll_agents();
            if agents {
                // Records for the cards (what a run did, Keep all), and the
                // board's height for the cards there are now.
                self.scene.refresh_records();
                self.scene.relayout();
            }
            let mut pad = scene::SyncPad { on: self.sync.on(), waiting: self.sync.waiting(), sending: self.sync.sending(), ..self.scene.board.sync.clone() };
            // Sending just started: the lamp blinks a few times from now.
            if pad.sending && !self.scene.board.sync.sending {
                pad.sending_since = Some(Instant::now());
            }
            let sync = pad.on != self.scene.board.sync.on || pad.waiting != self.scene.board.sync.waiting || pad.sending != self.scene.board.sync.sending;
            self.scene.board.sync = pad;
            // The desktop's animation setting, now and then (it's a process).
            let motion = if Instant::now() >= self.next_motion {
                self.next_motion = Instant::now() + MOTION_CHECK;
                let wanted = scene::motion_wanted();
                let changed = wanted != self.scene.motion;
                self.scene.motion = wanted;
                changed
            } else {
                false
            };
            // The cost figures, when the ledger or the finished runs changed.
            let cost = self.scene.cost_refresh();
            if folder || said || agents || sync || motion || cost {
                self.redraw();
            }
        }
        let mut wake = self.next_check;
        // A theme file saved (about once a second): redrawn in it.
        if self.scene.poll_themes(Instant::now()) {
            self.redraw();
        }
        if let Some(at) = self.scene.theme_check_at() {
            wake = wake.min(at);
        }
        // Background plugin `command` actions report back over `plugin_rx`.
        if self.poll_plugin_actions() {
            self.redraw();
        }
        if self.plugin_pending > 0 {
            wake = wake.min(Instant::now() + Duration::from_millis(50));
        }
        // An explainer's export ending (it runs on its own thread, and may
        // outlive the player): said once.
        if self.scene.export_poll() {
            self.redraw();
        }
        // The sign-in checks' answers, and a reply on its way: read every
        // `chat::POLL` while one streams, redrawn only when words came.
        if self.scene.sign_ins.take() {
            self.redraw();
        }
        // (Delve's question check too, off the window's thread: 10.1d.)
        if self.scene.chat_waiting() || self.scene.chat_checking() {
            let now = Instant::now();
            if now >= self.next_chat {
                self.next_chat = now + scene::CHAT_POLL;
                if self.scene.chat_poll(now) {
                    self.scene.point_at(self.cursor.0, self.cursor.1);
                    self.redraw();
                }
            }
            wake = wake.min(self.next_chat);
        }
        if let Some(at) = self.next_frame {
            if Instant::now() >= at {
                self.next_frame = None;
                self.redraw();
            } else {
                wake = wake.min(at);
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(wake));
    }

    fn window_event(&mut self, event_loop: &dyn ActiveEventLoop, window: WindowId, event: WindowEvent) {
        // A late event from a window that's gone (the page window just
        // closed, its close sent twice): nothing. Above all, not a quit.
        let main = self.surface.as_ref().map(|s| s.window.id());
        let page = self.page.as_ref().map(|p| p.window.id());
        let Some(win) = which_window(window, main, page) else { return };
        // The page window's own events are its own (`page_event`); keys,
        // dictation and the like do what they do in the main window.
        let event = if win == Win::Page {
            match self.page_event(event_loop, event) {
                Some(event) => event,
                None => {
                    self.sync_ime();
                    self.apply_page(event_loop);
                    return;
                }
            }
        } else {
            event
        };
        // The welcome screen (9.6b) has the pointer and a dropped folder.
        let Some(event) = self.welcome_event(event_loop, event) else { return };
        // Drag-and-drop files onto pages (10.7b).
        let Some(event) = self.file_drop_event(event_loop, Win::Main, event) else { return };
        // The pointer's moves; its buttons below.
        let Some(event) = self.pointer_event(event) else { return };
        match event {
            WindowEvent::CloseRequested => {
                if self.close_window(Win::Main) {
                    event_loop.exit();
                }
            }
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::SurfaceResized(size) => {
                if let Some(surface) = &mut self.surface {
                    surface.config.width = size.width.max(1);
                    surface.config.height = size.height.max(1);
                    surface.surface.configure(&surface.gpu.device, &surface.config);
                    let scale = surface.window.scale_factor() as f32;
                    self.scene.resize(size.width as f32, size.height as f32, scale);
                    surface.window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let size = self.scene.size;
                self.scene.resize(size.0, size.1, scale_factor as f32);
                self.redraw();
            }
            // Hidden (another workspace): no frames for motion until it's back.
            WindowEvent::Occluded(hidden) => {
                self.scene.hidden = hidden;
                if hidden {
                    self.next_frame = None;
                } else {
                    self.redraw();
                }
            }
            // The idle pulse and the blinking lights rest (lit) while another window has the keyboard.
            WindowEvent::Focused(focused) => {
                self.focused[0] = focused;
                self.focus_changed(focused);
            }
            WindowEvent::ModifiersChanged(modifiers) => self.modifiers = modifiers.state(),
            // A key cap sinks when pressed; everything else clicks on release.
            WindowEvent::PointerButton { state: ElementState::Pressed, button: ButtonSource::Mouse(MouseButton::Left), .. } => self.mouse_down(),
            WindowEvent::PointerButton { state: ElementState::Released, button: ButtonSource::Mouse(MouseButton::Left), .. } => {
                if self.mouse_up() {
                    event_loop.exit();
                }
            }
            // Right-click: the menu for the card, trace or hub under the pointer.
            WindowEvent::PointerButton { state: ElementState::Released, button: ButtonSource::Mouse(MouseButton::Right), .. } => {
                self.scene.right_click(self.cursor.0, self.cursor.1, Instant::now());
                self.scene.point_at(self.cursor.0, self.cursor.1);
                self.update_cursor();
                self.redraw();
            }
            WindowEvent::PointerButton { state: ElementState::Released, button: ButtonSource::Mouse(MouseButton::Back), .. } => self.mouse_back(),
            WindowEvent::PointerButton { state: ElementState::Released, button: ButtonSource::Mouse(MouseButton::Forward), .. } => self.mouse_forward(),
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y,
                    MouseScrollDelta::PixelDelta(PhysicalPosition { y, .. }) => -(y as f32) / 40.0,
                    _ => 0.0,
                };
                let across = page_win::across_of(delta, lines, self.modifiers.shift_key());
                // The lineage view: the wheel scrolls it, Shift+wheel sideways.
                // The timeline: the wheel scrolls its rows. While the status
                // popover is open over a cover, wheel scrolls the popover.
                if lines != 0.0 && !self.scene.modal_is_open(scene::Modal::Status) && self.scene.cover_wheel_at(self.cursor.0, self.cursor.1, lines, self.modifiers.shift_key()) {
                    self.redraw();
                // The PDF reader over 100%: Shift+wheel or a sideways wheel across.
                } else if across != 0.0 && self.scene.scroll_across_at(self.cursor.0, self.cursor.1, across) {
                    self.redraw();
                // Ctrl+wheel over the die: up and down the chain of parents.
                } else if lines != 0.0 && primary_modifier(self.modifiers) && self.scene.depth_wheel(self.cursor.0, self.cursor.1, lines, Instant::now()) {
                    self.scene.point_at(self.cursor.0, self.cursor.1);
                    self.update_cursor();
                    self.redraw();
                } else if lines != 0.0 {
                    self.scene.scroll_at(self.cursor.0, self.cursor.1, lines);
                    self.scene.point_at(self.cursor.0, self.cursor.1);
                    self.redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let text = event.text.as_ref().map(|t| t.to_string());
                if self.key_press(win, &event.logical_key, event.physical_key, text.as_deref(), event.repeat) {
                    event_loop.exit();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if self.scene.cap_key_up(event.physical_key) {
                    self.redraw();
                }
            }
            // Text from the input method: dictation through the input
            // method arrives this way, and so does typing while it's on.
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.ime_commit(&text);
            }
            _ => {}
        }
        self.sync_ime();
        // Ctrl+Shift+P (or its cap): the page window opens or closes now.
        self.apply_page(event_loop);
    }
}

impl App {
    /// The main window's pointer moves: where it is, what's lit under it,
    /// a drag. winit 0.31 sends no `PointerMoved` after `PointerEntered`,
    /// so the spot it enters at counts as a move. The rest go back.
    fn pointer_event(&mut self, event: WindowEvent) -> Option<WindowEvent> {
        match event {
            WindowEvent::PointerMoved { position, .. } | WindowEvent::PointerEntered { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                let dragged = (self.scene.input_dragging() && self.scene.input_mouse_drag(self.cursor.0, self.cursor.1))
                    || (self.scene.edit_dragging() && self.scene.edit_mouse_drag(self.cursor.0, self.cursor.1));
                if self.scene.point_at(self.cursor.0, self.cursor.1) || dragged {
                    self.redraw();
                }
                self.update_cursor();
            }
            WindowEvent::PointerLeft { .. } => {
                if self.scene.point_away() {
                    self.redraw();
                }
            }
            other => return Some(other),
        }
        None
    }

    /// The loop has ended (`wake::Running`'s drop, as `run_app` returns):
    /// the PDF reader's place, if it's open, is saved, and the windows
    /// close while the loop's display is still there.
    fn loop_ended(&mut self) {
        self.scene.pdf_keep_place();
        self.ipc = None;
        self.page = None;
        self.surface = None;
    }
}

/// Adds dictated or typed text to the one-line box: line breaks and runs of
/// spaces become one space, and spaces between pieces are kept (a typed
/// space, or the gap between two dictations), never doubled or leading.
pub(crate) fn add_text(query: &mut String, text: &str) {
    for c in text.chars() {
        if c.is_whitespace() || c.is_control() {
            if !query.is_empty() && !query.ends_with(' ') {
                query.push(' ');
            }
        } else {
            query.push(c);
        }
    }
}

impl App {
    /// The input method is on only while the box is open, so plain keys
    /// keep working as shortcuts everywhere else.
    fn sync_ime(&mut self) {
        let scene = &self.scene;
        let want = self.welcome.as_ref().map_or_else(|| scene.modal_wants_ime() || scene.edit.is_some() || scene.props_wants_ime() || scene.cover_wants_ime() || scene.side_pane_wants_ime(), |w| w.wants_ime());
        if want != self.ime {
            // (Kept without a window too: a test's App says what it'd be told.)
            self.ime = want;
            if let Some(surface) = &self.surface {
                allow_ime(&*surface.window, want);
            }
            // The page window's too: the chat and writing are there, and
            // the user dictates into them.
            if let Some(page) = &self.page {
                allow_ime(&*page.window, want);
            }
        }
    }
}

impl App {
    /// Handles an `Ime::Commit` from winit (dictation through the input method).
    fn ime_commit(&mut self, text: &str) {
        if self.welcome_ime(text) {
            return;
        }
        // Dictation calls HEALTH's paid question off, so an Enter
        // sent after it never starts a run.
        if self.scene.side_pane_unask() {
            self.redraw();
        }
        // An open box that takes text has it first (`scene/modal.rs`).
        let to = self.scene.modal_ime(text, add_text);
        if to == ImeTo::Taken {
            self.redraw();
        } else if self.scene.edit.is_some() {
            if self.scene.edit_find_open() {
                self.scene.edit_find_ime(text);
            } else {
                self.scene.edit_with(|edit, engine| edit.insert(engine, text));
            }
            self.redraw();
        } else if self.scene.props_ime(text) || self.scene.cover_ime(text) || self.scene.side_pane_ime(text, to, add_text) {
            // Dictation into Properties, Cover::Pdf's G box, or a side pane.
            self.redraw();
        }
    }

    /// Keys while writing the centre's text (Ctrl+E). Plain keys type; Esc
    /// saves and stops.
    fn edit_key(&mut self, key: &Key, text: Option<&str>, ctrl: bool) {
        use cosmic_text::Motion;
        if ctrl && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("o")) {
            self.open_file();
            return;
        }
        let shift = self.modifiers.shift_key();
        let alt = self.modifiers.alt_key();
        if self.scene.edit_find_open() {
            self.scene.edit_find_key(key, text, ctrl, shift, alt, &paste);
            self.take_copied();
            return;
        }
        let pick = self.scene.pick_open();
        let scene = &mut self.scene;
        // (In the notes' window's pixels: the page window's, while open.)
        let page = (scene.text_area().h * 0.8 * scene.notes_scale()) as i32;
        let moved = |scene: &mut Scene, motion: Motion| scene.edit_with(|e, t| e.motion(t, motion, shift));
        match key {
            // (Ctrl+Shift+F is the Files pane's, and does nothing here.)
            Key::Character(c) if ctrl && !shift && c.eq_ignore_ascii_case("f") => scene.edit_find_start(),
            Key::Named(NamedKey::Escape) if pick => scene.edit_with(|e, _| e.pick_dismiss()),
            Key::Named(NamedKey::Escape) => {
                scene.end_edit();
            }
            Key::Named(NamedKey::Enter | NamedKey::Tab) if pick && scene.pick_enter() => {}
            Key::Named(NamedKey::Enter) => scene.edit_with(|e, t| e.enter(t)),
            Key::Named(NamedKey::ArrowDown) if pick => scene.edit_with(|e, _| e.chosen += 1),
            Key::Named(NamedKey::ArrowUp) if pick => scene.edit_with(|e, _| e.chosen = e.chosen.saturating_sub(1)),
            Key::Named(NamedKey::ArrowLeft) => moved(scene, if ctrl { Motion::LeftWord } else { Motion::Left }),
            Key::Named(NamedKey::ArrowRight) => moved(scene, if ctrl { Motion::RightWord } else { Motion::Right }),
            Key::Named(NamedKey::ArrowUp) => moved(scene, Motion::Up),
            Key::Named(NamedKey::ArrowDown) => moved(scene, Motion::Down),
            Key::Named(NamedKey::Home) => moved(scene, if ctrl { Motion::BufferStart } else { Motion::Home }),
            Key::Named(NamedKey::End) => moved(scene, if ctrl { Motion::BufferEnd } else { Motion::End }),
            Key::Named(NamedKey::PageUp) => moved(scene, Motion::Vertical(-page)),
            Key::Named(NamedKey::PageDown) => moved(scene, Motion::Vertical(page)),
            Key::Named(NamedKey::Backspace) => scene.edit_with(|e, t| e.backspace(t, ctrl)),
            Key::Named(NamedKey::Delete) => scene.edit_with(|e, t| e.delete(t, ctrl)),
            Key::Named(NamedKey::Tab) if shift => scene.edit_with(|e, t| e.outdent(t)),
            Key::Named(NamedKey::Tab) => scene.edit_with(|e, t| e.indent(t)),
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("s") => scene.edit_save(),
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("a") => scene.edit_with(|e, t| e.select_all(t)),
            Key::Character(c) if ctrl && (c.eq_ignore_ascii_case("c") || c.eq_ignore_ascii_case("x")) => {
                let cut = c.eq_ignore_ascii_case("x");
                if let Some(selected) = scene.edit.as_ref().and_then(|e| e.selected()) {
                    copy(&selected);
                    if cut {
                        scene.edit_with(|e, t| e.delete_selection(t));
                    }
                }
            }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("v") => {
                // Files a file manager copied, or an image: into files/,
                // linked at the cursor. Text pastes as it always has.
                if let Some(files) = platform::clipboard_files() {
                    scene.edit_paste_files(files);
                } else if let Some(pasted) = paste_text() {
                    scene.edit_with(|e, t| e.insert(t, &pasted));
                }
            }
            Key::Character(c) if ctrl && shift && c.eq_ignore_ascii_case("z") => {
                scene.edit_redo();
            }
            Key::Character(c) if ctrl && c.eq_ignore_ascii_case("z") => {
                scene.edit_undo();
            }
            _ => {
                if let Some(text) = text.filter(|t| !ctrl && !t.chars().any(char::is_control)) {
                    scene.edit_with(|e, t| e.insert(t, text));
                }
            }
        }
    }
}

/// When the window closes while text is being written: it's saved, and if
/// it can't be, a copy is kept and a notification says where and why.
fn save_on_close(scene: &mut Scene) {
    // Saved if it can be; after a refusal (now or earlier), a copy is kept.
    if scene.edit.is_none() || (scene.edit_refused().is_none() && scene.end_edit()) {
        return;
    }
    let Some(edit) = &scene.edit else { return };
    let why = scene.edit_refused().unwrap_or_else(|| "it couldn't be saved".into());
    let problem = match edit.keep_copy(&scene.unsaved) {
        Ok(path) => format!("The text you were writing wasn't saved ({why}). It's kept in {}", path.display()),
        Err(e) => format!("The text you were writing wasn't saved ({why}), and a copy couldn't be kept: {e}"),
    };
    eprintln!("delve: {problem}");
    notify("Delve", &problem);
}

/// The main window's frame: the welcome screen while it's up, else the scene's.
fn frame_of(scene: &mut Scene, welcome: Option<&mut scene::welcome::Welcome>, gpu: &Gpu, now: Instant) -> Vec<gpu::Quad> {
    match welcome {
        Some(welcome) => scene.welcome_frame(gpu, welcome),
        None => scene.frame(gpu, now),
    }
}

/// True for a `.md` file directly in one of `folders` (a library's `pages/`,
/// or today's `thoughts/`), or the trash list beside them (an agent's
/// `delve files add` can take a name off it): the only files an agent's
/// commit takes.
fn is_page_path(path: &Path, folders: &[PathBuf]) -> bool {
    let page = path.extension().is_some_and(|e| e == "md") && path.parent().is_some_and(|p| folders.iter().any(|f| f == p));
    let list = path.file_name().is_some_and(|n| n == delve::files::GONE) && path.parent().is_some_and(|p| folders.iter().any(|f| f.parent() == Some(p)));
    page || list
}

#[cfg(test)]
mod tests;
