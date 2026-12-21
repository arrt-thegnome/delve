//! Step 10.7a (winit 0.31): wake-ups, deep link raise, welcome drop URI
//! lists, `PointerEntered` hover, dictation without preedit, and quit hook.

use std::sync::atomic::{AtomicUsize, Ordering};

use delve::pdf::fixture;
use delve::testdir::TestDir;
use winit::event::PointerKind;
use winit::event_loop::{EventLoopProxy, EventLoopProxyProvider};
use winit::keyboard::{NativeKeyCode, PhysicalKey};

use super::page_mode_tests::ctrl;
use super::welcome::start_on;
use super::*;
use crate::config::LibraryFrom;
use crate::scene::welcome::Choice;

/// Fake proxy provider counting `wake_up()` calls without a display.
#[derive(Debug)]
struct FakeProxy(Arc<AtomicUsize>);

impl EventLoopProxyProvider for FakeProxy {
    fn wake_up(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// Overrides the thread's state folder until dropped, so tests never touch
/// the real `~/.local/state/delve`.
struct StateHomeGuard;

impl StateHomeGuard {
    fn set(dir: &Path) -> Self {
        delve::state::set_home(Some(dir.to_path_buf()));
        Self
    }
}

impl Drop for StateHomeGuard {
    fn drop(&mut self) {
        delve::state::set_home(None);
    }
}

fn attach_waker(app: &mut App) -> (wake::Waker, Arc<AtomicUsize>) {
    let wakes = Arc::new(AtomicUsize::new(0));
    let proxy = EventLoopProxy::new(Arc::new(FakeProxy(wakes.clone())));
    let (waker, rx) = wake::Waker::new(proxy);
    app.proxy = Some(waker.clone());
    app.wakes = Some(rx);
    (waker, wakes)
}

fn file_uri(path: &Path) -> String {
    format!("file://{}", path.display().to_string().replace('%', "%25").replace(' ', "%20"))
}

fn make_library(dir: &Path) {
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("pages/a.md"), "---\ntitle: A\nparents:\n  - library\n---\nA.\n").unwrap();
}

fn start_welcome(home: &Path) -> App {
    let looked = home.join(".local/share/delve/library");
    let (start, _) = start_on(&looked, LibraryFrom::Default, looked.clone(), home.to_path_buf());
    let mut app = App::starting(start, true);
    app.scene.resize(1440.0, 900.0, 1.0);
    app
}

fn press_enter(app: &mut App) {
    app.key_press(Win::Main, &Key::Named(NamedKey::Enter), PhysicalKey::Unidentified(NativeKeyCode::Unidentified), None, false);
}

fn same_dir(a: &Path, b: &Path) -> bool {
    std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok()
}

/// (1) Wake-ups keep order and lose nothing: three `AppEvent`s sent from
/// another thread through a fake proxy provider are each handled once, in
/// send order, on one `woken()` call.
#[test]
fn wake_ups_keep_order_and_lose_nothing() {
    let (mut app, _dir) = app("wake-order", 1440.0, 900.0);
    let (waker, wakes) = attach_waker(&mut app);
    std::thread::spawn(move || {
        waker.send(AppEvent::Chosen);
        waker.send(AppEvent::Imported);
        waker.send(AppEvent::Picked);
    })
    .join()
    .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 3, "each event woke the proxy");
    app.woken();
    assert_eq!(app.woke, vec!["Chosen", "Imported", "Picked"]);
    // A second wake handles nothing more: each event ran once.
    app.woken();
    assert_eq!(app.woke.len(), 3);
}

/// (2) A `DeepLink` through the waker opens its page and raises the window.
#[test]
fn deep_link_through_waker_opens_page_and_raises() {
    let (mut app, _dir) = app("wake-deeplink", 1440.0, 900.0);
    assert_eq!(app.scene.focus, "claim");
    let (waker, wakes) = attach_waker(&mut app);
    std::thread::spawn(move || {
        waker.send(AppEvent::DeepLink(delve::deeplink::DeepLink::Page { id: "kid".into(), library: None }));
    })
    .join()
    .unwrap();
    assert_eq!(wakes.load(Ordering::SeqCst), 1);
    app.woken();
    assert_eq!(app.scene.focus, "kid", "deep link opened the target page");
    assert!(app.woke.iter().any(|w| w == "raised"), "window raised: {:?}", app.woke);
}

/// (3) The welcome screen's drop URI list: `%20` folder, two lines taking
/// the first folder, file-only refusal, and `#` comments + CRLF skipped.
#[test]
fn welcome_dropped_list_handles_uri_lists() {
    let home = TestDir::new("winit031-drop");
    let _state = StateHomeGuard::set(&home.join("state"));
    let notes = home.join("my notes");
    let second = home.join("second notes");
    make_library(&notes);
    make_library(&second);
    let file = home.join("alone.md");
    std::fs::write(&file, "# just a file\n").unwrap();

    // One folder with %20 and trailing slash: fills Open's box and opens it.
    let mut app = start_welcome(&home);
    app.welcome_dropped_list(&format!("{}/\r\n", file_uri(&notes)));
    assert_eq!(app.welcome().and_then(|w| w.box_open()), Some(Choice::Open));
    press_enter(&mut app);
    assert!(app.welcome().is_none(), "one %20 folder opened");
    assert!(same_dir(&app.scene.dir, &notes));

    // Two lines (file first, then folder): takes the first folder.
    let mut app = start_welcome(&home);
    app.welcome_dropped_list(&format!("{}\r\n{}\r\n", file_uri(&file), file_uri(&notes)));
    press_enter(&mut app);
    assert!(app.welcome().is_none(), "file + folder took the folder");
    assert!(same_dir(&app.scene.dir, &notes));

    // Two folders: takes the first folder.
    let mut app = start_welcome(&home);
    app.welcome_dropped_list(&format!("{}\r\n{}\r\n", file_uri(&notes), file_uri(&second)));
    press_enter(&mut app);
    assert!(app.welcome().is_none(), "two folders took the first");
    assert!(same_dir(&app.scene.dir, &notes));

    // File only (no folder): refused like a dropped file.
    let mut app = start_welcome(&home);
    app.welcome_dropped_list(&format!("{}\r\n", file_uri(&file)));
    press_enter(&mut app);
    assert!(app.welcome().is_some(), "a file alone is not opened");
    let msg = app.welcome().and_then(|w| w.message()).unwrap_or_default();
    assert!(msg.contains("Not a folder") && msg.contains("is a file"), "unexpected refusal: {msg:?}");

    // # comment lines and CRLF line ends skipped.
    let mut app = start_welcome(&home);
    let list = format!("# comment\r\n\r\n# {}\r\n{}/\r\n", file_uri(&second), file_uri(&notes));
    app.welcome_dropped_list(&list);
    press_enter(&mut app);
    assert!(app.welcome().is_none(), "comments and CRLF skipped");
    assert!(same_dir(&app.scene.dir, &notes));
}

/// (4) `PointerEntered` over a page cell sets `scene.hover` with no
/// `PointerMoved` after it.
#[test]
fn pointer_entered_sets_hover_without_pointer_moved() {
    let (mut app, _dir) = app("pointer-entered", 1440.0, 900.0);
    assert_eq!(app.scene.hover, None);
    let cell = app.scene.layout.group(Group::Children).and_then(|g| g.cells.first().map(|(_, r)| *r)).expect("the child's cell");
    let pos = PhysicalPosition::new((cell.x + cell.w / 2.0) as f64, (cell.y + cell.h / 2.0) as f64);
    let rest = app.pointer_event(WindowEvent::PointerEntered { device_id: None, position: pos, primary: true, kind: PointerKind::Mouse });
    assert!(rest.is_none(), "PointerEntered was handled");
    assert_eq!(app.scene.hover, Some(Selection::Cell(Group::Children, 0)), "cell lit on PointerEntered without PointerMoved");
}

/// (6) 0.31 no longer sends an empty `Ime::Preedit` before `Ime::Commit`: a
/// commit on its own writes its text in writing mode, in writing's find
/// box (Ctrl+F) and in the add box (Ctrl+N).
#[test]
fn a_commit_with_no_preedit_before_it_writes_its_text() {
    let (mut app, _dir) = app("commit-alone", 1440.0, 900.0);
    // Writing (Ctrl+E): into the text at the cursor.
    app.scene.start_edit();
    app.scene.edit_cursor_to(0, 0);
    app.ime_commit("Dictated ");
    let text = app.scene.edit.as_ref().map(|e| e.text()).unwrap_or_default();
    assert!(text.starts_with("Dictated "), "the commit is in the text: {text:?}");
    // Writing's find box: into its query, not the text.
    ctrl(&mut app, "f");
    assert!(app.scene.edit_find_open(), "Ctrl+F opens writing's find box");
    app.ime_commit("macy");
    assert_eq!(app.scene.edit.as_ref().map(|e| e.find_query().to_string()), Some("macy".to_string()));
    app.key_in(&Key::Named(NamedKey::Escape), None);
    app.key_in(&Key::Named(NamedKey::Escape), None);
    assert!(app.scene.edit.is_none(), "writing closed");
    // The add box (Ctrl+N).
    ctrl(&mut app, "n");
    assert!(app.scene.find.as_ref().is_some_and(|f| matches!(f.mode, Mode::Add(_))), "Ctrl+N opens the add box");
    app.ime_commit("A new thought");
    assert_eq!(app.scene.find.as_ref().map(|f| f.input.as_str()), Some("A new thought"));
}

/// (7) Dropping `wake::Running` (winit 0.31's quit hook) while the PDF
/// reader is open saves its place to `pdf-places`.
#[test]
fn dropping_running_saves_open_pdf_place() {
    let Some(gpu) = gpu() else { return };
    let state_dir = TestDir::new("winit031-pdf-state");
    let _state = StateHomeGuard::set(&state_dir);
    let (mut app, dir) = app("winit031-pdf-quit", 2560.0, 1400.0);
    let files = dir.join("files");
    std::fs::create_dir_all(&files).unwrap();
    fixture::write(&files, "book.pdf");
    std::fs::write(dir.join("pages/claim.md"), "---\ntitle: Claim\nkind: work\nfile: book.pdf\nparents:\n  - topic\nchildren:\n  - kid\n---\nText.\n").unwrap();
    app.scene.reload();
    app.scene.frame(&gpu, Instant::now());
    let (rect, ..) = app.scene.test_chips().into_iter().find(|c| c.1 == "book.pdf").expect("book.pdf's chip");
    let s = app.scene.scale;
    app.cursor = (rect.mid().0 * s, rect.mid().1 * s);
    app.mouse_down();
    app.mouse_up();
    app.scene.pdf_wait();
    assert!(app.scene.side_pane_is_open(SidePane::Pdf), "PDF reader opened");
    app.scene.frame(&gpu, Instant::now());
    app.scene.pdf_wait();
    app.scene.frame(&gpu, Instant::now());
    app.key_in(&Key::Character("]".into()), Some("]"));
    assert_eq!(app.scene.pdf_top_page(), 2, "moved to page 2");
    let places_file = state_dir.join("delve/pdf-places");
    assert!(!places_file.exists(), "not written while still open");

    let running = Rc::new(RefCell::new(app));
    let handler = wake::Running(running.clone());
    drop(handler);

    let saved = std::fs::read_to_string(&places_file).expect("pdf-places written on quit");
    assert!(saved.starts_with("book.pdf\t2\t"), "saved page 2: {saved:?}");
    assert!(Rc::try_unwrap(running).is_ok(), "App comes back after Running drops");
}
