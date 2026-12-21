//! HEALTH shots scan once per library per batch (brief health-shot-scan,
//! Dec 10 2026), counted on what really ran: each shot goes through
//! `batch_shot` on one `Shooter`, as `delve shot --batch` sends it, and the
//! count is the shooter's own.

use std::path::{Path, PathBuf};

use super::super::{batch_shot, Shooter};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name)
}

/// A shooter with its GPU open, or None where a missing card is allowed.
fn shooter() -> Option<Shooter> {
    let mut shooter = Shooter::default();
    delve_render::shared_gpu::card_or_skip(shooter.gpu().map(|_| ()))?;
    Some(shooter)
}

/// One shot drawn (not written) on `library`.
fn shoot(shooter: &mut Shooter, library: &Path, args: &[&str]) {
    // (Drawn only: `batch_shot` hands the picture back unwritten.)
    let mut all = vec!["never-written.png".to_string(),"--dir".into(), library.to_str().unwrap().to_string()];
    all.extend(args.iter().map(|a| a.to_string()));
    all.extend(["--size".to_string(), "800x600".to_string()]);
    if let Err(error) = batch_shot(&all, shooter) {
        panic!("delve shot {}: {error}", all.join(" "));
    }
}

fn scans(shooter: &Shooter) -> usize {
    shooter.libraries.scans
}

#[test]
fn two_health_shots_of_one_library_scan_once() {
    let Some(mut shooter) = shooter() else { return };
    let fold = fixture("fold-library");
    shoot(&mut shooter, &fold, &["--health", "health"]);
    assert_eq!(scans(&shooter), 1);
    shoot(&mut shooter, &fold, &["--health", "dupes"]);
    shoot(&mut shooter, &fold, &["--health", "strays:last", "--palette", "light", "--set", "folded=buses"]);
    assert_eq!(scans(&shooter), 1, "later HEALTH shots of the same library reuse the scan");
}

#[test]
fn a_second_library_scans_again_once() {
    let Some(mut shooter) = shooter() else { return };
    let (fold, merge) = (fixture("fold-library"), fixture("merge-library"));
    shoot(&mut shooter, &fold, &["--health", "health"]);
    shoot(&mut shooter, &merge, &["--health", "health"]);
    assert_eq!(scans(&shooter), 2, "a second library is scanned");
    shoot(&mut shooter, &merge, &["--health", "dupes"]);
    shoot(&mut shooter, &fold, &["--health", "strays"]);
    assert_eq!(scans(&shooter), 2, "one scan per library");
}

/// `--demo` changes the scene's pages before HEALTH opens: its report is
/// scanned from them, never the library's stored one, and the stored one
/// still serves the next plain shot.
#[test]
fn a_scene_whose_pages_changed_scans_again() {
    let Some(mut shooter) = shooter() else { return };
    let fold = fixture("fold-library");
    shoot(&mut shooter, &fold, &["--health", "health"]);
    shoot(&mut shooter, &fold, &["--demo", "--health", "health"]);
    assert_eq!(scans(&shooter), 2, "changed pages are scanned");
    shoot(&mut shooter, &fold, &["--demo", "--health", "dupes"]);
    assert_eq!(scans(&shooter), 3, "changed pages are scanned every time");
    shoot(&mut shooter, &fold, &["--health", "dupes"]);
    assert_eq!(scans(&shooter), 3, "the library's own report is still kept");
}

/// The window's path never takes a stored report: nothing under `src/app`
/// names the shots' cache or the report-handed-in opening.
#[test]
fn the_window_never_opens_health_with_a_stored_report() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![root.join("app.rs")];
    let mut dirs = vec![root.join("app")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for word in ["open_health_with", "health_scans", "Libraries"] {
            assert!(!text.contains(word), "{} names {word}", file.display());
        }
    }
}
