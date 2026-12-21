//! `delve shot --welcome`: the welcome screen's shots (moved out of
//! `shot.rs`, Dec 9 2026, when 9.5d and 9.6c together passed its cap).

use std::path::PathBuf;

use super::{scene, ShotOptions};
use crate::gpu::{self, Gpu};
use crate::scene::Scene;

/// `shot --welcome`: the welcome screen as a window with no library shows
/// it (`app::welcome`), having looked in a made-up home's default folder.
pub(super) fn shot_welcome(scene: &mut Scene, gpu: &Gpu, options: &ShotOptions) -> Result<Vec<gpu::Quad>, String> {
    use scene::welcome::{Welcome, WelcomeDid, Why};
    use winit::keyboard::{Key, NamedKey};
    // A made-up home, or `--welcome-home` (a real folder, for Open's
    // refusal, Create's ask and Import's report).
    let home = options.welcome_home.clone().unwrap_or_else(|| PathBuf::from("/home/you"));
    let looked = home.join(".local/share/delve/library");
    let mut welcome = if options.welcome_why.as_deref() == Some("hub") {
        use delve::libraries::LibraryEntry;
        let active = home.join("Research/library");
        let work = home.join("Notes/store-notes");
        let sample = home.join(".local/share/delve/sample-library");
        let entries = vec![
            LibraryEntry { path: active.clone(), name: "library".into(), slug: None, pages: Some(1_531), exists: true },
            LibraryEntry { path: work, name: "store-notes".into(), slug: Some("work".into()), pages: Some(42), exists: true },
            LibraryEntry { path: sample, name: "sample-library".into(), slug: Some("sample".into()), pages: Some(13), exists: true },
        ];
        Welcome::for_hub(active.clone(), entries, Some(active), looked, home.clone(), None)
    } else {
        let why = match options.welcome_why.as_deref() {
            None | Some("default") => Why::Default,
            Some("dir") => Why::Set("--dir"),
            Some("gone") => Why::Gone,
            Some(other) => return Err(format!("--welcome-why needs default, dir, gone or hub, not '{other}'")),
        };
        Welcome::new(looked.clone(), why, looked, home.clone())
    };
    let mut press = |key: Key, ctrl: bool| welcome.key(&key, None, ctrl, false, &|| None);
    let pick = options.welcome.as_deref().unwrap_or_default();
    let (digit, sample_cybernetics) = match pick {
        "" => (None, false),
        "create" => (Some("1"), false),
        "open" => (Some("2"), false),
        "sample" => (Some("3"), false),
        "sample-cybernetics" => (Some("3"), true),
        "import" => (Some("4"), false),
        other => return Err(format!("--welcome-pick needs create, open, sample, sample-cybernetics or import, not '{other}'")),
    };
    if options.welcome_enter && !matches!(digit, Some("1" | "2" | "4")) {
        return Err("--welcome-enter goes with --welcome-pick create, open or import".into());
    }
    // Create's Enter only ever asks here: a folder that holds something.
    if options.welcome_enter && digit == Some("1") {
        let typed = options.typing.as_deref().unwrap_or_default();
        let path = typed.strip_prefix("~/").map_or_else(|| PathBuf::from(typed), |rest| home.join(rest));
        if !std::fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_some()) {
            return Err(format!("--welcome-enter with create needs --type a folder that isn't empty ({} would get a library)", path.display()));
        }
    }
    if let Some(digit) = digit {
        press(Key::Character(digit.into()), false);
        press(Key::Named(NamedKey::Enter), false);
    }
    if sample_cybernetics {
        press(Key::Named(NamedKey::ArrowRight), false);
    }
    if options.typing.is_some() {
        press(Key::Character("a".into()), true);
        press(Key::Named(NamedKey::Backspace), false);
    }
    if let Some(text) = &options.typing {
        welcome.ime(text);
    }
    if options.welcome_enter {
        let mut did = welcome.key(&Key::Named(NamedKey::Enter), None, false, false, &|| None);
        if digit == Some("4") {
            // Enter in the notes folder moved to New library; Enter there imports.
            did = welcome.key(&Key::Named(NamedKey::Enter), None, false, false, &|| None);
        }
        match did {
            WelcomeDid::Import { src, dest } => {
                welcome.imported(delve::import::import(&src, &dest, true, false));
            }
            WelcomeDid::Open(_) | WelcomeDid::OpenSample { .. } => return Err("--welcome-enter opened a library; the shot only shows a refusal, an ask or a report".into()),
            _ => {}
        }
    }
    Ok(scene.welcome_frame(gpu, &mut welcome))
}

