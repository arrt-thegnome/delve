//! Step 10.9a tests: new-user test mode (`delve --fresh [DIR]`, `TEST` pill,
//! `Ctrl+P` launcher, IPC isolation, Welcome sandbox notice).

use std::path::PathBuf;
use std::time::Instant;

use delve::actions::CoreAction;
use delve::testdir::TestDir;
use winit::keyboard::{Key, ModifiersState, NamedKey, NativeKeyCode, PhysicalKey};

use super::*;
use crate::config::LibraryFrom;
use crate::fresh::{self, FreshGuard, FreshSpec};
use crate::theme::Palette;
use crate::themes;

fn press(app: &mut App, key: Key, text: Option<&str>, mods: ModifiersState) {
    app.modifiers = mods;
    app.key_press(Win::Main, &key, PhysicalKey::Unidentified(NativeKeyCode::Unidentified), text, false);
    app.modifiers = ModifiersState::empty();
}

fn typed(app: &mut App, s: &str) {
    for ch in s.chars() {
        let one = ch.to_string();
        press(app, Key::Character(one.as_str().into()), Some(&one), ModifiersState::empty());
    }
}

fn ctrl(app: &mut App, c: &str) {
    press(app, Key::Character(c.into()), None, ModifiersState::CONTROL);
}

/// Case 1: `fresh::take_flag` parses `--fresh`, `--fresh DIR`, `--fresh=DIR`,
/// preserves `open` and compatible flags, and refuses conflicting flags/commands.
#[test]
fn fresh_take_flag_parses_and_rejects_conflicts() {
    // Plain `--fresh`
    let mut args = vec!["--fresh".into()];
    assert_eq!(fresh::take_flag(&mut args).unwrap(), Some(FreshSpec { dir: None }));
    assert!(args.is_empty());

    // `--fresh /sandbox/dir`
    let mut args = vec!["--fresh".into(), "/sandbox/dir".into()];
    assert_eq!(
        fresh::take_flag(&mut args).unwrap(),
        Some(FreshSpec { dir: Some(PathBuf::from("/sandbox/dir")) })
    );
    assert!(args.is_empty());

    // `--fresh=/sandbox/dir`
    let mut args = vec!["--fresh=/sandbox/dir".into()];
    assert_eq!(
        fresh::take_flag(&mut args).unwrap(),
        Some(FreshSpec { dir: Some(PathBuf::from("/sandbox/dir")) })
    );
    assert!(args.is_empty());

    // Preserves `open` and other flags
    let mut args = vec!["open".into(), "--fresh".into(), "--dry-run".into()];
    assert_eq!(fresh::take_flag(&mut args).unwrap(), Some(FreshSpec { dir: None }));
    assert_eq!(args, vec!["open", "--dry-run"]);

    // `--fresh` before `open` does not swallow `open` as DIR
    let mut args = vec!["--fresh".into(), "open".into()];
    assert_eq!(fresh::take_flag(&mut args).unwrap(), Some(FreshSpec { dir: None }));
    assert_eq!(args, vec!["open"]);

    // `--fresh` combined with valid `open` flags that take values (without explicit `open`)
    let mut args = vec!["--fresh".into(), "--focus".into(), "page-a".into()];
    assert_eq!(fresh::take_flag(&mut args).unwrap(), Some(FreshSpec { dir: None }));
    assert_eq!(args, vec!["--focus", "page-a"]);

    let mut args = vec!["--fresh".into(), "--review".into(), "a,b".into()];
    assert_eq!(fresh::take_flag(&mut args).unwrap(), Some(FreshSpec { dir: None }));
    assert_eq!(args, vec!["--review", "a,b"]);

    let mut args = vec!["--fresh=/sandbox/dir".into(), "--focus".into(), "page-a".into()];
    assert_eq!(fresh::take_flag(&mut args).unwrap(), Some(FreshSpec { dir: Some(PathBuf::from("/sandbox/dir")) }));
    assert_eq!(args, vec!["--focus", "page-a"]);

    // Refuses `--fresh` with `--dir`, `--library`, duplicate/empty forms, or non-open commands
    for bad in [
        vec!["--fresh", "--dir", "/some/lib"],
        vec!["--fresh", "--dir=/some/lib"],
        vec!["--fresh", "--library", "work"],
        vec!["--fresh", "--library=work"],
        vec!["--fresh", "--fresh"],
        vec!["--fresh="],
        vec!["scan", "--fresh"],
        vec!["--fresh", "init"],
        vec!["shot", "out.png", "--fresh"],
    ] {
        let mut args: Vec<String> = bad.into_iter().map(String::from).collect();
        let err = fresh::take_flag(&mut args).expect_err(&format!("must reject {:?}", args));
        assert!(!err.is_empty());
    }

    // Every non-open CLI subcommand must be rejected both before and after `--fresh`
    for cmd in crate::cli::non_open_subcommands() {
        let mut after = vec!["--fresh".to_string(), cmd.to_string()];
        assert!(fresh::take_flag(&mut after).is_err(), "must reject --fresh {cmd} (not treat {cmd} as DIR)");
        let mut before = vec![cmd.to_string(), "--fresh".to_string()];
        assert!(fresh::take_flag(&mut before).is_err(), "must reject {cmd} --fresh");
    }
}

/// Finding 1: `--fresh` ignores a valid library in `cwd` so running `delve --fresh`
/// from inside a library folder never leaks the real library into the sandbox.
#[test]
fn fresh_mode_ignores_cwd_library_and_falls_through_to_default() {
    let holder = TestDir::new("fresh-cwd-isolation");
    let cwd_lib = holder.path().join("real-lib");
    std::fs::create_dir_all(cwd_lib.join("pages")).unwrap();
    std::fs::write(cwd_lib.join("pages/library.md"), "# Real\n").unwrap();
    let xdg_data = holder.path().join("sandbox-data");
    let home = holder.path().join("home");
    let cfg = crate::config::Config::default();

    // Normal mode still resolves LibraryFrom::Cwd.
    let (normal_dir, normal_from) = crate::config::resolve_default_place(
        &cfg, None, Some(&cwd_lib), None, Some(xdg_data.as_os_str()), &home, false,
    );
    assert_eq!(normal_from, LibraryFrom::Cwd);
    assert_eq!(normal_dir, cwd_lib);

    // Fresh mode ignores CWD and falls through to sandbox Default ($XDG_DATA_HOME/delve/library).
    let (fresh_dir, fresh_from) = crate::config::resolve_default_place(
        &cfg, None, Some(&cwd_lib), None, Some(xdg_data.as_os_str()), &home, true,
    );
    assert_eq!(fresh_from, LibraryFrom::Default);
    assert_eq!(fresh_dir, xdg_data.join("delve/library"));

    // Fresh mode with a remembered library inside a kept sandbox still reopens that remembered library.
    let kept_lib = holder.path().join("sandbox-kept-lib");
    let (rem_dir, rem_from) = crate::config::resolve_default_place(
        &cfg, None, Some(&cwd_lib), Some(&kept_lib), Some(xdg_data.as_os_str()), &home, true,
    );
    assert_eq!(rem_from, LibraryFrom::Remembered);
    assert_eq!(rem_dir, kept_lib);
}

/// Finding 8: pure `fresh::sandbox_from` helper parses DELVE_FRESH and DELVE_FRESH_KEPT.
#[test]
fn fresh_sandbox_from_parses_env_values() {
    use std::ffi::OsString;
    assert_eq!(fresh::sandbox_from(None, None), None);
    assert_eq!(fresh::sandbox_from(Some(OsString::from("")), Some(OsString::from("1"))), None);
    assert_eq!(
        fresh::sandbox_from(Some(OsString::from("/sandbox/a")), None),
        Some((PathBuf::from("/sandbox/a"), false))
    );
    assert_eq!(
        fresh::sandbox_from(Some(OsString::from("/sandbox/b")), Some(OsString::from("1"))),
        Some((PathBuf::from("/sandbox/b"), true))
    );
    assert_eq!(
        fresh::sandbox_from(Some(OsString::from("/sandbox/b")), Some(OsString::from("0"))),
        Some((PathBuf::from("/sandbox/b"), false))
    );
}

/// Finding 7: window titles reflect `(new-user test)` for both main and page windows.
#[test]
fn fresh_window_titles_cover_main_and_page_windows() {
    assert_eq!(super::window_title(false, false), "Delve");
    assert_eq!(super::window_title(false, true), "Delve (new-user test)");
    assert_eq!(super::window_title(true, false), "Delve · page");
    assert_eq!(super::window_title(true, true), "Delve · page (new-user test)");
}

/// Case 2: `FreshGuard::enter` creates `config/`, `state/`, `data/`, `ipc/`
/// under a `TestDir` and deletes on drop; with an explicit `DIR`, keeps it.
#[test]
fn fresh_guard_temp_cleanup_and_explicit_dir_preservation() {
    let root = {
        let guard = FreshGuard::enter(FreshSpec { dir: None }).expect("temp sandbox enters");
        assert!(!guard.kept());
        let root = guard.root().to_path_buf();
        for sub in ["config", "state", "data", "ipc"] {
            assert!(root.join(sub).is_dir(), "missing sandbox subfolder {sub}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(root.join("ipc")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700, "ipc dir must be 0700, got {:o}", mode);
        }
        root
    };
    assert!(!root.exists(), "temp sandbox must be deleted on Drop: {}", root.display());

    let holder = TestDir::new("fresh-explicit-holder");
    let explicit = holder.path().join("kept-sandbox");
    {
        let guard = FreshGuard::enter(FreshSpec { dir: Some(explicit.clone()) }).expect("explicit sandbox enters");
        assert!(guard.kept());
        assert_eq!(guard.root(), explicit.as_path());
        for sub in ["config", "state", "data", "ipc"] {
            assert!(explicit.join(sub).is_dir(), "missing explicit subfolder {sub}");
        }
    }
    assert!(explicit.is_dir(), "explicit DIR must be kept after Drop");
    assert!(explicit.join("ipc").is_dir());
}

/// Case 3: `ipc::ipc_dir_from` honors `DELVE_IPC_DIR` before `XDG_RUNTIME_DIR`
/// without touching `XDG_RUNTIME_DIR`.
#[test]
fn ipc_dir_honors_delve_ipc_dir_before_xdg_runtime_dir() {
    let delve_ipc = PathBuf::from("/sandbox/fresh/ipc");
    let xdg_runtime = PathBuf::from("/run/user/1000");
    let xdg_state = PathBuf::from("/home/u/.local/state");
    let home = PathBuf::from("/home/u");

    assert_eq!(
        ipc::ipc_dir_from(Some(delve_ipc.clone()), Some(xdg_runtime.clone()), Some(xdg_state.clone()), Some(home.clone())).unwrap(),
        delve_ipc
    );
    // Relative DELVE_IPC_DIR is ignored in favor of XDG_RUNTIME_DIR.
    assert_eq!(
        ipc::ipc_dir_from(Some(PathBuf::from("relative/ipc")), Some(xdg_runtime.clone()), Some(xdg_state.clone()), Some(home.clone())).unwrap(),
        xdg_runtime.join("delve")
    );
    // Without DELVE_IPC_DIR, falls back to XDG_RUNTIME_DIR/delve.
    assert_eq!(
        ipc::ipc_dir_from(None, Some(xdg_runtime.clone()), Some(xdg_state), Some(home)).unwrap(),
        xdg_runtime.join("delve")
    );
}

/// Case 4: `CoreAction::LaunchFresh` appears in Command Palette (`Ctrl+P` typing
/// `"new-user"` or `"fresh"`) and executing it invokes the dry-run launcher hook
/// without modifying the open library.
#[test]
fn command_palette_lists_and_executes_launch_fresh() {
    let (mut app, _dir) = app_on_test_library();
    let dir_before = app.scene.dir.clone();
    let focus_before = app.scene.focus.clone();
    let count_before = app.scene.graph.thoughts.len();

    assert!(CoreAction::from_id("core.launch_fresh").is_some(), "CoreAction::LaunchFresh registered");

    // Matches both "new-user" and "fresh" queries in Command Palette.
    let rows_new_user = app.scene.command_rows("new-user");
    assert!(
        rows_new_user.iter().any(|r| r.id == "core.launch_fresh" && !r.dimmed),
        "Command Palette must list core.launch_fresh for 'new-user': {:?}",
        rows_new_user
    );
    let rows_fresh = app.scene.command_rows("fresh");
    assert!(
        rows_fresh.iter().any(|r| r.id == "core.launch_fresh" && !r.dimmed),
        "Command Palette must list core.launch_fresh for 'fresh': {:?}",
        rows_fresh
    );

    // Open Ctrl+P, type "new-user", press Enter -> triggers dry-run launch hook.
    ctrl(&mut app, "p");
    typed(&mut app, "new-user");
    press(&mut app, Key::Named(NamedKey::Enter), None, ModifiersState::empty());

    assert_eq!(app.fresh_launches, 1, "dry-run fresh launch hook called once");
    assert_eq!(app.scene.dir, dir_before, "open library unchanged");
    assert_eq!(app.scene.focus, focus_before, "focus unchanged");
    assert_eq!(app.scene.graph.thoughts.len(), count_before, "page count unchanged");
}

/// Case 5: Welcome screen in `--fresh` mode draws `TEST · SANDBOX` and
/// `New-user test mode (sandboxed)` at desktop (2560x1400) and narrow (560x480)
/// widths with zero text/pill overlap, and shows nothing extra when `fresh_sandbox` is `None`.
#[test]
fn welcome_fresh_mode_draws_pill_and_notice_without_overlap() {
    let Some(gpu) = gpu() else { return };
    let holder = TestDir::new("welcome-fresh-test");
    let home = holder.path().join("home");
    let sandbox = holder.path().join("sandbox");
    let looked = sandbox.join("data/delve/library");

    let (start_normal, _) = welcome::start_on(&looked, LibraryFrom::Default, looked.clone(), home.clone());
    let mut app_normal = App::starting(start_normal, true);
    app_normal.scene.resize(2560.0, 1400.0, 1.0);
    let _ = frame_of(&mut app_normal.scene, app_normal.welcome.as_mut(), &gpu, Instant::now());
    assert!(!app_normal.scene.drew("TEST · SANDBOX"), "normal welcome must not draw TEST · SANDBOX");
    assert!(!app_normal.scene.drew("New-user test mode (sandboxed)"), "normal welcome must not draw sandbox notice");

    let overlaps = |a: plex::Rect, b: plex::Rect| {
        a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
    };

    for (w, h) in [(2560.0f32, 1400.0f32), (560.0f32, 480.0f32), (300.0f32, 480.0f32)] {
        let (start_fresh, _) = welcome::start_on(&looked, LibraryFrom::Default, looked.clone(), home.clone());
        let mut app_fresh = App::starting(start_fresh, true);
        app_fresh.welcome.as_mut().unwrap().fresh_sandbox = Some(sandbox.clone());
        app_fresh.welcome.as_mut().unwrap().fresh_kept = false;
        app_fresh.scene.resize(w, h, 1.0);
        let _ = frame_of(&mut app_fresh.scene, app_fresh.welcome.as_mut(), &gpu, Instant::now());
        assert!(app_fresh.scene.drew("TEST · SANDBOX"), "must draw TEST · SANDBOX at {w}x{h}");
        assert!(app_fresh.scene.drew("New-user test mode (sandboxed)"), "must draw sandbox notice at {w}x{h}");
        assert!(app_fresh.scene.drawn_text().contains("deleted on exit"), "must say deleted on exit at {w}x{h}");
        let wel = app_fresh.welcome.as_ref().unwrap();
        let brand = wel.fresh_brand_rect.expect("brand rect recorded");
        let pill = wel.fresh_pill_rect.expect("pill rect recorded");
        let notice = wel.fresh_notice_rect.expect("notice rect recorded");
        let col_w = 760.0f32.min(w - 32.0).max(160.0);
        let x0 = ((w - col_w) / 2.0).floor();
        assert!(!overlaps(brand, pill), "Delve brand {brand:?} overlaps pill {pill:?} at {w}x{h}");
        assert!(pill.x >= x0 && pill.right() <= x0 + col_w + 0.5, "pill {pill:?} outside column [{x0}, {}] at {w}x{h}", x0 + col_w);
        assert!(pill.bottom() <= notice.y + 0.5, "pill {pill:?} overlaps notice {notice:?} at {w}x{h}");
    }

    // Explicit DIR (`fresh_kept = true`) says "kept on exit".
    let (start_kept, _) = welcome::start_on(&looked, LibraryFrom::Default, looked.clone(), home.clone());
    let mut app_kept = App::starting(start_kept, true);
    app_kept.welcome.as_mut().unwrap().fresh_sandbox = Some(sandbox.clone());
    app_kept.welcome.as_mut().unwrap().fresh_kept = true;
    app_kept.scene.resize(1440.0, 900.0, 1.0);
    let _ = frame_of(&mut app_kept.scene, app_kept.welcome.as_mut(), &gpu, Instant::now());
    assert!(app_kept.scene.drawn_text().contains("kept on exit"), "must say kept on exit when fresh_kept=true");
    assert!(!app_kept.scene.drawn_text().contains("deleted on exit"));

    // Narrow window with a choice box open (`lay.small == true`) uses the 1-line sandbox notice.
    let (start_small, _) = welcome::start_on(&looked, LibraryFrom::Default, looked.clone(), home.clone());
    let mut app_small = App::starting(start_small, true);
    {
        let wel = app_small.welcome.as_mut().unwrap();
        wel.fresh_sandbox = Some(sandbox);
        wel.fresh_kept = false;
    }
    app_small.scene.resize(560.0, 480.0, 1.0);
    press(&mut app_small, Key::Named(NamedKey::Enter), None, ModifiersState::empty());
    let _ = frame_of(&mut app_small.scene, app_small.welcome.as_mut(), &gpu, Instant::now());
    assert!(app_small.scene.drawn_text().contains("New-user test mode (sandboxed)"), "lay.small notice must name sandbox");
    assert!(app_small.scene.drawn_text().contains("deleted on exit"), "lay.small notice must say deleted on exit");
}

/// Case 6: Map top bar `TEST` pill in `--fresh` mode draws in map and cover views
/// across all 4 built-in themes with >= 12 px font and >= 4.5:1 text contrast;
/// with `fresh_sandbox: None`, zero pill quads are drawn.
#[test]
fn top_bar_test_pill_draws_in_map_and_cover_with_accessible_contrast() {
    const { assert!(Scene::FRESH_PILL_FONT_PX >= 12.0); }

    // Contrast checks across all 4 built-in themes (Obsidian Dark/Light + Silicon Rig Dark/Light).
    let themes = [
        ("obsidian-dark", themes::built_in_obsidian(Palette::Dark)),
        ("obsidian-light", themes::built_in_obsidian(Palette::Light)),
        ("silicon-rig-dark", themes::built_in_theme(Palette::Dark)),
        ("silicon-rig-light", themes::built_in_theme(Palette::Light)),
    ];
    for (name, theme) in &themes {
        let checks = Scene::test_pill_contrasts(theme);
        assert!(!checks.is_empty(), "{name}: test_pill_contrasts must report checks");
        for (what, ratio, need) in checks {
            assert!(ratio >= need, "{name} {what}: contrast {ratio:.2} < {need:.1}");
        }
    }

    let Some(gpu) = gpu() else { return };
    let (mut app, _dir) = app_on_test_library();
    let now = Instant::now();

    for (w, h) in [(2560.0f32, 1400.0f32), (1440.0f32, 900.0f32), (560.0f32, 480.0f32)] {
        app.scene.resize(w, h, 1.0);

        // Normal mode: no TEST pill.
        app.scene.board.fresh_sandbox = None;
        let normal_quads = app.scene.frame(&gpu, now);
        assert!(!app.scene.drew("TEST"), "normal top bar must not draw TEST at {w}x{h}");

        // Fresh mode in map view: draws TEST pill and adds pill quads.
        app.scene.board.fresh_sandbox = Some(PathBuf::from("/sandbox/fresh"));
        let fresh_quads = app.scene.frame(&gpu, now);
        assert!(app.scene.drew("TEST"), "fresh map view must draw TEST pill at {w}x{h}");
        assert!(fresh_quads.len() > normal_quads.len(), "fresh map view must draw pill quads at {w}x{h}");

        // Fresh mode in cover view (Timeline): still draws TEST pill.
        app.scene.toggle_timeline(now);
        let _ = app.scene.frame(&gpu, now);
        assert!(app.scene.drew("TEST"), "fresh cover view must still draw TEST pill at {w}x{h}");
        app.scene.toggle_timeline(now);
    }
}

/// Helper: App on a minimal valid library inside a `TestDir`.
fn app_on_test_library() -> (App, TestDir) {
    let dir = TestDir::new("fresh-app-lib");
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    std::fs::write(dir.join("pages/library.md"), "# Library\n\nRoot page.\n").unwrap();
    let (start, _) = welcome::start_on(dir.path(), LibraryFrom::Flag, dir.path().to_path_buf(), dir.path().to_path_buf());
    let mut app = App::starting(start, true);
    app.scene.resize(1440.0, 900.0, 1.0);
    (app, dir)
}
