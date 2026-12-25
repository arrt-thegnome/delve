//! The window's side of the welcome screen (step 9.6b): which view the
//! window starts on, the welcome screen's keys, clicks and dictation, the
//! folder dialog's answers, and opening the picked library in place with
//! everything `open` sets up (`set_up`, which both paths call).

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use delve::import::ImportReport;
use winit::data_transfer::TypeHint;
use winit::event::{ButtonSource, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, DndAction};
use winit::keyboard::{Key, NamedKey};

use super::platform::{copy, paste, primary_modifier};
use super::{check_library_dir, ipc, App, AppEvent, CHECK};
use crate::actions::ActionScope;
use crate::config::{self, LibraryFrom};
use crate::scene::welcome::{Welcome, WelcomeDid, Why};
use crate::scene::{self, Scene};
#[cfg(feature = "explainer")]
use crate::explainer;
use crate::{agents, cost, settings, sync, themes};

/// How often the import's count is redrawn while it runs.
const COUNT_EVERY: Duration = Duration::from_millis(100);

/// The welcome screen's import, running on its own thread: its end, and
/// when its count is next redrawn.
pub(super) struct Importing {
    done: mpsc::Receiver<Result<ImportReport, String>>,
    next: Instant,
}

/// What the window opens on.
pub(crate) enum Start {
    Library(PathBuf),
    Welcome(Box<Welcome>),
}

/// The window's start on `dir` (found by `from`): the library, or the
/// welcome screen saying where it looked and why it stopped, with today's
/// "no library found" for stderr. A folder set by hand (`--dir`,
/// `DELVE_DIR`, `config.toml`) is named as that; the remembered one is
/// "gone"; anything else is the default folder. `~` in what it shows is
/// `home`; Create's box starts at `default_dir`.
pub(crate) fn start_on(dir: &Path, from: LibraryFrom, default_dir: PathBuf, home: PathBuf) -> (Start, Option<String>) {
    let Err(said) = check_library_dir(dir) else { return (Start::Library(dir.to_path_buf()), None) };
    let why = match from {
        LibraryFrom::Flag => Why::Set("--dir"),
        LibraryFrom::Env => Why::Set("DELVE_DIR"),
        LibraryFrom::Config => Why::Set("config.toml"),
        LibraryFrom::Remembered => Why::Gone,
        LibraryFrom::Cwd | LibraryFrom::Default => Why::Default,
    };
    (Start::Welcome(Box::new(Welcome::new(dir.to_path_buf(), why, default_dir, home))), Some(said))
}

/// The scene and sync for the library at `dir`, with everything the window
/// sets up for one (`live`: the real window's sound, motion, settings,
/// themes, sizes, the cost board and sign-ins; a test's scene gets none).
/// `open` and a pick on the welcome screen both call it, so they can't drift.
fn set_up(dir: PathBuf, live: bool) -> (Scene, sync::Sync) {
    let sync = sync::Sync::new(&dir, Instant::now());
    let mut scene = Scene::new(dir);
    scene.board.fresh_sandbox = crate::fresh::active_sandbox().map(|(root, _)| root);
    if !live {
        return (scene, sync);
    }
    #[cfg(feature = "explainer")]
    {
        // The explainer player's sound: the real output (opened at the first
        // sound, not now); tests and shots keep the silent one.
        scene.sound_out = Box::new(explainer::sound::Device::new());
    }
    scene.motion = scene::motion_wanted();
    // The window's ambient motion: the idle pulse (as kept) and the blinks.
    scene.ambient = true;
    // The settings (the ripple and the idle pulse), from their file; the
    // old pulse file still says what P last did, until the file says.
    scene.settings = settings::read(&scene.settings_file, &scene.pulse_file);
    // What this window knows is on disk: a save writes only what it changes.
    scene.settings_kept = scene.settings;
    // User theme files, watched from now on (a saved file redraws).
    // The style kept with them: its look, its theme, in the palette kept
    // beside it.
    scene.load_user_themes(&themes::user_dir(), true);
    // And the two text sizes kept with them.
    scene.apply_sizes();
    // The model cost ledger: each finished run and chat reply writes its
    // line; the top bar reads today's and since-open figures from it.
    scene.board.agents.ledger = Some(cost::ledger_file());
    scene.board.cost = cost::Board::new(Some(cost::ledger_file()), agents::default_root(), agents::now());
    scene.board.sync.on = sync.on();
    // The window checks the models' sign-ins (off its thread), once now,
    // and reads the configured backends (the chat's picker lists them)
    // and `DELVE_LOCAL` once: a config edit needs a restart.
    scene.sign_ins.registry = crate::models::ModelRegistry::load();
    scene.sign_ins.local_mode = crate::plugin::is_local_mode();
    scene.sign_ins.enabled = true;
    scene.sign_ins.check(Instant::now());
    (scene, sync)
}

/// The welcome screen's scene: no library (an empty folder name, so
/// nothing is read or watched), in the Default look and the kept palette.
fn welcome_scene() -> Scene {
    let none = PathBuf::new();
    let mut scene = Scene::with_graph(none.clone(), crate::graph::load(&none), (None, 0));
    scene.apply_style();
    scene
}

impl App {
    /// The window's App on `start`. `dry`: a test's (no sign-ins, sound,
    /// user themes or model calls).
    pub(super) fn starting(start: Start, dry: bool) -> App {
        match start {
            Start::Library(dir) => {
                if !dry || delve::state::is_overridden() {
                    let _ = delve::libraries::record_recent(&delve::libraries::recent_file(), &dir);
                }
                let (scene, sync) = set_up(dir, !dry);
                App::new(scene, sync, None)
            }
            Start::Welcome(mut welcome) => {
                let mut scene = welcome_scene();
                if let Some((root, kept)) = crate::fresh::active_sandbox() {
                    welcome.fresh_sandbox = Some(root.clone());
                    welcome.fresh_kept = kept;
                    scene.board.fresh_sandbox = Some(root);
                }
                let mut app = App::new(scene, sync::Sync::off(Instant::now()), None);
                app.welcome = Some(*welcome);
                app
            }
        }
    }

    /// The welcome screen, while it has the window.
    #[cfg(test)]
    pub(super) fn welcome(&self) -> Option<&Welcome> {
        self.welcome.as_ref()
    }

    /// Opens the Library Hub over the active library, closing any open modal
    /// box first while keeping `self.scene` intact underneath so `Esc` returns
    /// cleanly without reloading.
    pub(super) fn open_library_hub(&mut self) {
        use crate::scene::Modal;
        for modal in [Modal::Menu, Modal::Picker, Modal::Status, Modal::RunLog, Modal::Find] {
            self.scene.modal_close(modal);
        }
        let cfg = config::load();
        let entries = delve::libraries::known_libraries(&delve::libraries::recent_file(), &cfg, Some(&self.scene.dir));
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let fresh_sandbox = self.scene.board.fresh_sandbox.clone();
        let mut hub = Welcome::for_hub(
            self.scene.dir.clone(),
            entries,
            cfg.library_dir,
            config::fresh_library_dir(),
            home,
            fresh_sandbox,
        );
        if let Some((_, kept)) = crate::fresh::active_sandbox() {
            hub.fresh_kept = kept;
        }
        self.welcome = Some(hub);
        self.sync_ime();
        self.update_cursor();
        self.redraw();
    }

    /// The real window (its loop can be woken); a test's App has none.
    fn live(&self) -> bool {
        self.proxy.is_some()
    }

    /// The library's single-instance socket, so a second `delve` (or a
    /// `delve://` link) comes to this window. Only the real window's, and
    /// only once a library is open.
    pub(super) fn bind_ipc(&mut self) {
        let Some(proxy) = self.proxy.clone().filter(|_| self.welcome.is_none()) else { return };
        let bound = ipc::IpcServer::bind(&self.scene.dir, move |req| {
            let ev = match req {
                ipc::IpcRequest::DeepLink { link } => AppEvent::DeepLink(link),
                ipc::IpcRequest::Raise => AppEvent::Raise,
            };
            proxy.send(ev);
        });
        self.ipc = match bound {
            Ok(server) => Some(server),
            Err(err) => {
                eprintln!("delve: single-instance IPC unavailable ({err})");
                None
            }
        };
    }

    /// A key while the welcome screen is up (`held.rs` sends them all
    /// here). Only quit (Ctrl+Q, as kept) is the map's; plain keys pick,
    /// open and type. True: quit.
    pub(super) fn welcome_key(&mut self, key: &Key, text: Option<&str>, repeat: bool) -> bool {
        let (ctrl, shift, alt) = (primary_modifier(self.modifiers), self.modifiers.shift_key(), self.modifiers.alt_key());
        if ctrl && self.resolve_action(ActionScope::Global, key, ctrl, shift, alt).as_deref() == Some("core.quit") {
            return true;
        }
        // A held Enter would make the library its first press opened the
        // box for; a held Esc or Ctrl+O would act again.
        let acts = matches!(key, Key::Named(NamedKey::Enter | NamedKey::Escape)) || (ctrl && matches!(key, Key::Character(c) if c.eq_ignore_ascii_case("o")));
        if repeat && acts {
            return false;
        }
        let Some(welcome) = self.welcome.as_mut() else { return false };
        let did = welcome.key(key, text, ctrl, shift, &paste);
        self.welcome_did(did);
        false
    }

    /// Dictation while the welcome screen is up: into its path box. True
    /// when the screen is up (it takes every commit, used or not).
    pub(super) fn welcome_ime(&mut self, text: &str) -> bool {
        let Some(welcome) = self.welcome.as_mut() else { return false };
        if welcome.ime(text) {
            self.redraw();
        }
        true
    }

    /// The left button let go on the welcome screen: what's under it.
    pub(super) fn welcome_mouse_up(&mut self) -> bool {
        let (x, y) = self.cursor;
        let Some(welcome) = self.welcome.as_mut() else { return false };
        let did = self.scene.welcome_click(welcome, x, y);
        self.welcome_did(did);
        self.update_cursor();
        false
    }

    /// The main window's events the welcome screen handles itself (the
    /// pointer, a dropped folder) or drops (the wheel, the other buttons);
    /// the rest go on as usual (keys, clicks and dictation then come here
    /// through `key_press`, `mouse_up` and `ime_commit`).
    pub(super) fn welcome_event(&mut self, event_loop: &dyn ActiveEventLoop, event: WindowEvent) -> Option<WindowEvent> {
        if self.welcome.is_none() {
            return Some(event);
        }
        match event {
            // (No `PointerMoved` comes after `PointerEntered` in winit 0.31.)
            WindowEvent::PointerMoved { position, .. } | WindowEvent::PointerEntered { position, .. } => {
                self.cursor = (position.x as f32, position.y as f32);
                self.update_cursor();
            }
            // A drop (winit 0.31 has it on Wayland too): a `text/uri-list`
            // is taken, fetched on the drop, and read when it comes.
            WindowEvent::DragEntered { id, .. } => {
                let list = event_loop.data_transfer(id).is_ok_and(|d| d.has_type(&TypeHint::UriList));
                let _ = event_loop.set_valid_dnd_actions(id, if list { &[DndAction::Copy] } else { &[] });
            }
            WindowEvent::DragDropped { id, .. } => self.drop_fetch = event_loop.fetch_data_transfer(id, &TypeHint::UriList).ok(),
            WindowEvent::DataTransferReceived { serial, value, .. } if self.drop_fetch == Some(serial) => match value.try_as_uris() {
                Ok(uris) => {
                    self.drop_fetch = None;
                    self.welcome_dropped_list(&uris.join("\n"));
                }
                // (Not ready yet: read on the next `DataTransferReceived`.)
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => self.drop_fetch = None,
            },
            WindowEvent::MouseWheel { .. } | WindowEvent::PointerLeft { .. } | WindowEvent::PointerButton { button: ButtonSource::Mouse(MouseButton::Right | MouseButton::Back | MouseButton::Forward), .. } => {}
            other => return Some(other),
        }
        None
    }

    /// A `text/uri-list` dropped on the welcome screen (`platform::uri_list_paths`):
    /// its first folder fills the box, as a dropped folder did under winit
    /// 0.30. A list with no folder in it is taken as its first file, as a
    /// dropped file was (the box then refuses it).
    pub(super) fn welcome_dropped_list(&mut self, list: &str) {
        let paths = super::platform::uri_list_paths(list);
        let Some(path) = paths.iter().find(|p| p.is_dir()).or(paths.first()) else { return };
        let Some(welcome) = self.welcome.as_mut() else { return };
        let did = welcome.dropped(path);
        self.welcome_did(did);
    }

    /// The loop's wait while the welcome screen is up: no library to
    /// check, sync or poll; the dialog's answer and the import's end wake
    /// it (`AppEvent::Chosen`, `AppEvent::Imported`). While an import runs,
    /// its count is redrawn every `COUNT_EVERY`.
    pub(super) fn welcome_wait(&mut self, event_loop: &dyn ActiveEventLoop) {
        self.poll_chosen();
        self.poll_import();
        if self.welcome.is_none() {
            return;
        }
        let now = Instant::now();
        match self.import.as_mut() {
            Some(import) => {
                if now >= import.next {
                    import.next = now + COUNT_EVERY;
                    self.redraw();
                }
                let next = self.import.as_ref().map_or(now + COUNT_EVERY, |i| i.next);
                event_loop.set_control_flow(ControlFlow::WaitUntil(next));
            }
            None => event_loop.set_control_flow(ControlFlow::Wait),
        }
    }

    /// Does what the welcome screen asked, then turns the input method on
    /// or off for what now takes typing: the import's end and a dropped
    /// folder come outside `window_event`'s own last step, and a failed
    /// import gives the boxes back.
    fn welcome_did(&mut self, did: WelcomeDid) {
        self.welcome_do(did);
        self.sync_ime();
    }

    fn welcome_do(&mut self, did: WelcomeDid) {
        match did {
            WelcomeDid::Nothing => {}
            WelcomeDid::Redraw => self.redraw(),
            WelcomeDid::Cancel => {
                self.welcome = None;
                self.scene.point_at(self.cursor.0, self.cursor.1);
                self.update_cursor();
                self.sync_ime();
                self.redraw();
            }
            WelcomeDid::Open(dir) => self.open_library(dir),
            WelcomeDid::OpenNewWindow(dir) => self.open_library_new_window(dir),
            WelcomeDid::OpenSample { dir, fresh } => {
                self.open_library(dir);
                // A fresh copy: the guide's first walk, once (nothing saved).
                if fresh && self.welcome.is_none() {
                    self.scene.guide_first_walk(Instant::now());
                    self.redraw();
                }
            }
            WelcomeDid::AskFolder => {
                self.ask_folder();
                self.redraw();
            }
            WelcomeDid::Copy(text) => {
                if self.live() {
                    copy(&text);
                }
                self.redraw();
            }
            WelcomeDid::Import { src, dest } => {
                self.start_import(src, dest);
                self.redraw();
            }
        }
    }

    /// Runs `delve::import` (with git, as `delve import`) on its own
    /// thread, so a big folder never stops the window; its count is the
    /// welcome screen's, and its end comes back on `import` and wakes the
    /// loop. (A 1,000-note folder takes about 0.1 s, a 10,000-note one
    /// about 6 s, measured Dec 8 2026.)
    fn start_import(&mut self, src: PathBuf, dest: PathBuf) {
        let Some(progress) = self.welcome.as_ref().and_then(Welcome::progress) else { return };
        let (tx, done) = mpsc::channel();
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("delve-import".into()).spawn(move || {
            let _ = tx.send(delve::import::import_counted(&src, &dest, false, true, &progress));
            if let Some(proxy) = proxy {
                proxy.send(AppEvent::Imported);
            }
        });
        match spawned {
            Ok(_) => self.import = Some(Importing { done, next: Instant::now() + COUNT_EVERY }),
            Err(err) => {
                if let Some(welcome) = self.welcome.as_mut() {
                    welcome.imported(Err(format!("the import couldn't start ({err})")));
                }
            }
        }
    }

    /// Asks the folder dialog (`platform::choose_folder`, a fake in tests),
    /// starting where the box points; its answer comes back on `chosen`
    /// and wakes the loop.
    fn ask_folder(&mut self) {
        let Some(welcome) = self.welcome.as_ref() else { return };
        let (tx, proxy) = (self.chosen.0.clone(), self.proxy.clone());
        (self.chooser)(
            welcome.dialog_start(),
            Box::new(move |chosen| {
                let _ = tx.send(chosen);
                if let Some(proxy) = proxy {
                    proxy.send(AppEvent::Chosen);
                }
            }),
        );
    }

    /// The running import's end, taken in (true: it ended). A thread that
    /// stopped without an answer (a panic) is said as a failed import.
    pub(super) fn poll_import(&mut self) -> bool {
        let Some(import) = self.import.as_ref() else { return false };
        let result = match import.done.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => Err("the import stopped before it finished; nothing more was written".into()),
        };
        self.import = None;
        if let Some(welcome) = self.welcome.as_mut() {
            let did = welcome.imported(result);
            self.welcome_did(did);
        }
        true
    }

    /// The folder dialog's answers, taken in (true: one came).
    pub(super) fn poll_chosen(&mut self) -> bool {
        let mut came = false;
        while let Ok(chosen) = self.chosen.1.try_recv() {
            came = true;
            if let Some(welcome) = self.welcome.as_mut() {
                let did = welcome.chosen(chosen);
                self.welcome_did(did);
            }
        }
        came
    }

    /// Opens `dir` in a second Delve window (`Shift+Enter` on Create/Open),
    /// records it in `recent_file()`, and closes the Hub when opened over an
    /// active map (or shows a calm status note on cold start).
    fn open_library_new_window(&mut self, dir: PathBuf) {
        let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
        let spawned: Result<(), String> = {
            #[cfg(test)]
            {
                self.spawned_libraries.push(dir.clone());
                Ok(())
            }
            #[cfg(not(test))]
            {
                super::platform::spawn_library(&dir)
            }
        };
        match spawned {
            Ok(()) => {
                if self.live() || delve::state::is_overridden() {
                    let _ = delve::libraries::record_recent(&delve::libraries::recent_file(), &dir);
                }
                let can_return = self.welcome.as_ref().is_some_and(Welcome::can_return);
                if can_return {
                    self.welcome = None;
                    self.scene.point_at(self.cursor.0, self.cursor.1);
                    self.update_cursor();
                    self.sync_ime();
                    self.redraw();
                } else if let Some(welcome) = self.welcome.as_mut() {
                    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("library");
                    welcome.note("Opened:", format!("{name} in a new window."));
                    self.redraw();
                }
            }
            Err(err) => {
                if let Some(welcome) = self.welcome.as_mut() {
                    welcome.refuse("Can't open new window:", err);
                }
                self.redraw();
            }
        }
    }

    /// Opens the library the welcome screen picked (made or checked), in
    /// this window, with everything `open` sets up, and remembers it for
    /// the next start (`config::remembered_file` and `libraries::recent_file`).
    fn open_library(&mut self, dir: PathBuf) {
        let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
        // Picking the currently active library from the Hub simply returns to
        // it instead of hitting the "Already open" IPC refusal.
        let can_return = self.welcome.as_ref().is_some_and(Welcome::can_return);
        let current = std::fs::canonicalize(&self.scene.dir).unwrap_or_else(|_| self.scene.dir.clone());
        if can_return && !self.scene.dir.as_os_str().is_empty() && dir == current {
            if self.live() || delve::state::is_overridden() {
                let _ = delve::libraries::record_recent(&delve::libraries::recent_file(), &dir);
            }
            self.welcome = None;
            self.scene.point_at(self.cursor.0, self.cursor.1);
            self.update_cursor();
            self.sync_ime();
            self.redraw();
            return;
        }
        // Another Delve window on it is raised, as `open` does, and this
        // one stays: two windows never sync one library.
        match ipc::try_send(&dir, &ipc::IpcRequest::Raise) {
            Ok(true) => {
                if let Some(welcome) = self.welcome.as_mut() {
                    welcome.refuse("Already open:", "that library is already open in another Delve window, now raised.".into());
                }
                self.redraw();
                return;
            }
            Ok(false) => {}
            Err(err) => eprintln!("delve: single-instance handoff failed ({err}); opening it here"),
        }
        // Tear down the previous library cleanly so unsaved edits, PDF place,
        // chat/export state, and queued writes are never lost on switch.
        if !self.scene.dir.as_os_str().is_empty() {
            self.scene.pdf_keep_place();
            self.scene.chat_stop();
            self.scene.export_abandon();
            super::save_on_close(&mut self.scene);
            self.take_written();
            if self.live() {
                if let Some(problem) = self.sync.flush() {
                    eprintln!("delve: {problem}");
                    super::platform::notify("Delve", &problem);
                }
            }
        }
        // Release the old library's IPC socket before opening and binding the new one.
        self.ipc = None;
        let unremembered = config::remember_library(&config::remembered_file(), &dir).err();
        if self.live() || delve::state::is_overridden() {
            let _ = delve::libraries::record_recent(&delve::libraries::recent_file(), &dir);
        }
        let fresh_sandbox = self.welcome.as_ref().and_then(|w| w.fresh_sandbox.clone()).or_else(|| self.scene.board.fresh_sandbox.clone());
        let (mut scene, sync) = set_up(dir, self.live());
        if scene.board.fresh_sandbox.is_none() {
            scene.board.fresh_sandbox = fresh_sandbox;
        }
        scene.resize(self.scene.size.0, self.scene.size.1, self.scene.window_scale);
        (scene.focused, scene.hidden) = (self.scene.focused, self.scene.hidden);
        scene.carry_web_keep(&mut self.scene);
        self.scene = scene;
        if let Some(problem) = unremembered {
            eprintln!("delve: {problem}");
            self.scene.say(format!("Delve won't open it next time on its own: {problem}"), true);
        }
        self.sync = sync;
        self.welcome = None;
        self.next_check = Instant::now() + CHECK;
        self.bind_ipc();
        // Reconcile an already-open detached page window with the new library's Scene.
        let live = self.live();
        let page_dims = self.page.as_ref().map(|p| (p.config.width as f32, p.config.height as f32, p.window.scale_factor() as f32));
        let (drop_page, want_page) = reconcile_page_on_switch(&mut self.scene, page_dims, live);
        if drop_page {
            self.page = None;
            self.focused[1] = false;
            self.scene.focused = self.focused[0];
        }
        if let Some(want) = want_page {
            self.want_page = Some(want);
        }
        self.scene.point_at(self.cursor.0, self.cursor.1);
        self.update_cursor();
        self.sync_ime();
        self.redraw();
    }
}

/// Reconciles an open detached page window (`has_page` with `(w, h, scale)`)
/// against a newly loaded `scene.settings.page_window`. Returns `(drop_page, want_page)`.
pub(super) fn reconcile_page_on_switch(scene: &mut Scene, has_page: Option<(f32, f32, f32)>, live: bool) -> (bool, Option<bool>) {
    if let Some((w, h, s)) = has_page {
        if scene.settings.page_window {
            scene.open_page_window(w, h, s);
            (false, None)
        } else {
            (true, None)
        }
    } else if live && scene.settings.page_window {
        (false, Some(true))
    } else {
        (false, None)
    }
}
