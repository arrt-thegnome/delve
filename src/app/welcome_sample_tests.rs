//! Step 10.9c tests: Sample library picker (Digital Gardens default + Cybernetics),
//! embedded Digital Gardens sample integrity & scan, keyboard/pointer switching,
//! F1 hands-on first walk on fresh copy, Hub mode New window, contrast & layout bounds.

use std::collections::BTreeMap;
use std::path::Path;

use delve::sample::SampleKind;
use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::*;

fn files_in(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/");
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

fn guide_at(app: &App) -> Option<(String, bool, usize)> {
    let g = app.scene.guide.as_ref()?;
    let id = app.scene.guide_chapter().map(|c| c.id.clone()).unwrap_or_default();
    Some((id, format!("{:?}", g.view) == "Steps", g.step))
}

fn click_at(app: &mut App, x: f32, y: f32) {
    app.cursor = (x, y);
    app.welcome_mouse_up();
}

fn open_sample_box(app: &mut App) {
    typed(app, "3");
    named(app, NamedKey::Enter);
    assert_eq!(screen(app).box_open(), Some(Choice::Sample));
}

fn rects_overlap(a: crate::plex::Rect, b: crate::plex::Rect) -> bool {
    a.x < b.right() - 0.5 && a.right() > b.x + 0.5 && a.y < b.bottom() - 0.5 && a.bottom() > b.y + 0.5
}

/// 10.9c Case 1: Embedded Digital Gardens sample matches `examples/sample-digital-gardens/`
/// byte-for-byte, copies once (Ok(true)) then skips (Ok(false)), passes `graph::load` +
/// `delve scan` with 0 problems and 0 warnings, and includes question, person, work,
/// start-here, and an agent-proposed claim for Ctrl+R.
#[test]
fn sample_digital_gardens_integrity_and_scan() {
    assert_eq!(SampleKind::DEFAULT, SampleKind::DigitalGardens);
    assert_eq!(SampleKind::ALL, [SampleKind::DigitalGardens, SampleKind::Cybernetics]);
    assert_eq!(SampleKind::DigitalGardens.dir_name(), "sample-digital-gardens");
    assert_eq!(SampleKind::Cybernetics.dir_name(), "sample-library");

    let on_disk = files_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/sample-digital-gardens"));
    let embedded: BTreeMap<String, Vec<u8>> = SampleKind::DigitalGardens
        .files()
        .iter()
        .map(|(rel, text)| (rel.to_string(), text.as_bytes().to_vec()))
        .collect();
    assert_eq!(
        embedded.keys().collect::<Vec<_>>(),
        on_disk.keys().collect::<Vec<_>>(),
        "every file of examples/sample-digital-gardens is embedded, and only those"
    );
    for (rel, bytes) in &on_disk {
        assert!(embedded[rel] == *bytes, "{rel}: embedded byte for byte");
    }
    assert!(
        (15..=16).contains(&on_disk.len()),
        "README.md, FORMAT.md, and 13-14 pages (got {})",
        on_disk.len()
    );
    assert!(on_disk["FORMAT.md"] == graph::FORMAT.as_bytes(), "Digital Gardens FORMAT.md matches Delve's");

    let holder = TestDir::new("sample-dg-scan");
    let dest = holder.join("sample-digital-gardens");
    assert_eq!(SampleKind::DigitalGardens.copy_to(&dest), Ok(true), "first copy returns Ok(true)");
    assert_eq!(SampleKind::DigitalGardens.copy_to(&dest), Ok(false), "second copy returns Ok(false)");

    let loaded = graph::load(&dest);
    assert!(loaded.problems.is_empty(), "0 problems: {:?}", loaded.problems);
    assert!(loaded.warnings.is_empty(), "0 warnings: {:?}", loaded.warnings);

    let args: Vec<String> = ["scan", "--dir", dest.to_str().unwrap()].iter().map(|s| s.to_string()).collect();
    let options = crate::cli::parse(&args).unwrap();
    assert_eq!(crate::cli::read::scan(&options), Ok(true), "delve scan returns Ok(true)");

    assert!(loaded.thoughts.contains_key("start-here"), "includes start-here");
    assert!(loaded.thoughts.values().any(|t| t.question.is_some()), "includes a question page");
    assert!(loaded.thoughts.values().any(|t| t.what == graph::What::Person), "includes a person page");
    assert!(loaded.thoughts.values().any(|t| t.what == graph::What::Work), "includes a work page");
    assert!(
        loaded.thoughts.values().any(|t| t.proposed && t.what == graph::What::Claim),
        "includes an agent-proposed claim"
    );
    assert!(!loaded.review().is_empty(), "Ctrl+R review list has waiting agent labels");
}

/// 10.9c Case 2: Opening Choice::Sample defaults to Digital Gardens, draws both tabs,
/// tags, destination path and primary button; arrow keys / Tab / clicks switch cleanly.
#[test]
fn sample_picker_default_and_switching() {
    let home = TestDir::new("sample-picker-switch");
    let _state = StateHomeGuard::set(&home.join("state"));
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);

    open_sample_box(&mut app);
    assert_eq!(screen(&app).sample_kind(), SampleKind::DigitalGardens);

    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("Digital gardens"), "draws Digital gardens tab");
        assert!(app.scene.drew("DEFAULT"), "draws DEFAULT tag");
        assert!(app.scene.drew("Cybernetics"), "draws Cybernetics tab");
        assert!(app.scene.drew("13 PAGES"), "draws 13 PAGES tag");
        assert!(app.scene.drew("sample-digital-gardens"), "draws Digital Gardens destination");
        assert!(app.scene.drew("Open Digital gardens"), "draws primary button for Digital gardens");

        let cyb_tab = screen(&app).sample_tab_rect(SampleKind::Cybernetics).expect("Cybernetics tab hit rect");
        assert!(
            app.scene.welcome_pointing(screen(&app), cyb_tab.x + 8.0, cyb_tab.y + 8.0),
            "hovering Cybernetics tab shows pointer cursor"
        );
    }

    // ArrowRight switches to Cybernetics.
    named(&mut app, NamedKey::ArrowRight);
    assert_eq!(screen(&app).sample_kind(), SampleKind::Cybernetics);
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("sample-library"), "draws Cybernetics destination");
        assert!(app.scene.drew("Open Cybernetics"), "draws primary button for Cybernetics");
    }

    // ArrowLeft switches back to DigitalGardens.
    named(&mut app, NamedKey::ArrowLeft);
    assert_eq!(screen(&app).sample_kind(), SampleKind::DigitalGardens);

    // Tab toggles to Cybernetics, and clicking Digital gardens tab switches back.
    named(&mut app, NamedKey::Tab);
    assert_eq!(screen(&app).sample_kind(), SampleKind::Cybernetics);
    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        let dg_tab = screen(&app).sample_tab_rect(SampleKind::DigitalGardens).expect("Digital gardens tab hit rect");
        click_at(&mut app, dg_tab.x + 8.0, dg_tab.y + 8.0);
        assert_eq!(screen(&app).sample_kind(), SampleKind::DigitalGardens);
    }
}

/// 10.9c Case 3: Opening either sample triggers F1 hands-on first walk on a fresh copy,
/// and reopening an existing copy skips restarting the walk.
#[test]
fn sample_picker_opens_either_with_f1_walk_on_fresh_copy() {
    let home = TestDir::new("sample-picker-f1");
    let _state = StateHomeGuard::set(&home.join("state"));
    let dg_dir = home.join(".local/share/delve/sample-digital-gardens");
    let cyb_dir = home.join(".local/share/delve/sample-library");

    // 1. Fresh Digital Gardens copy starts F1 walk.
    let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_sample_box(&mut app);
    named(&mut app, NamedKey::Enter);
    assert!(app.welcome().is_none(), "Digital gardens opened");
    assert!(same(&app.scene.dir, &dg_dir));
    assert_eq!(guide_at(&app), Some(("start".to_string(), true, 0)), "fresh Digital gardens starts F1 walk");

    // 2. Second open of Digital Gardens (already copied) does not restart F1 walk.
    let mut app2 = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_sample_box(&mut app2);
    named(&mut app2, NamedKey::Enter);
    assert!(app2.welcome().is_none(), "existing Digital gardens opened");
    assert!(same(&app2.scene.dir, &dg_dir));
    assert_eq!(guide_at(&app2), None, "existing copy skips F1 walk");

    // 3. Switching to Cybernetics copies to sample-library and starts F1 walk.
    let mut app3 = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
    open_sample_box(&mut app3);
    named(&mut app3, NamedKey::ArrowRight);
    assert_eq!(screen(&app3).sample_kind(), SampleKind::Cybernetics);
    named(&mut app3, NamedKey::Enter);
    assert!(app3.welcome().is_none(), "Cybernetics opened");
    assert!(same(&app3.scene.dir, &cyb_dir));
    assert_eq!(guide_at(&app3), Some(("start".to_string(), true, 0)), "fresh Cybernetics starts F1 walk");
}

/// 10.9c Case 4: In Hub mode (`can_return()`), Choice::Sample shows "New window" and
/// Shift+Enter / clicking it copies the selected sample and spawns OpenNewWindow while
/// keeping the active library open. Cold-start Welcome omits "New window".
#[test]
fn sample_picker_hub_new_window_and_cold_start_omits() {
    let holder = TestDir::new("sample-picker-hub");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let active = holder.join("active-lib");
    make_library(&active);

    // Cold start omits "New window".
    let mut cold = start(&holder, &holder.join(".local/share/delve/library"), LibraryFrom::Default);
    open_sample_box(&mut cold);
    if let Some(gpu) = gpu() {
        frame(&mut cold, &gpu);
        assert!(
            screen(&cold).box_new_window_rect().is_none(),
            "cold-start Sample box omits New window button"
        );
    }

    // Hub mode: open over active library.
    let entries = vec![delve::libraries::LibraryEntry {
        path: active.clone(),
        name: "active-lib".into(),
        slug: None,
        pages: Some(1),
        exists: true,
    }];
    let hub = crate::scene::welcome::Welcome::for_hub(
        active.clone(),
        entries,
        None,
        holder.join(".local/share/delve/library"),
        holder.to_path_buf(),
        None,
    );
    let mut app = App::starting(Start::Library(active.clone()), true);
    app.scene.resize(1440.0, 900.0, 1.0);
    app.welcome = Some(hub);

    // Select Choice::Sample via "3" then Enter.
    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Sample));

    if let Some(gpu) = gpu() {
        frame(&mut app, &gpu);
        assert!(app.scene.drew("New window"), "Hub Sample box draws New window");
        assert!(
            screen(&app).box_new_window_rect().is_some(),
            "Hub Sample box exposes New window hit rect"
        );
    }

    // Shift+Enter copies Digital Gardens and spawns OpenNewWindow, keeping active open.
    press(&mut app, Key::Named(NamedKey::Enter), None, ModifiersState::SHIFT);
    assert!(app.welcome().is_none(), "Hub closes after spawning new window");
    assert!(same(&app.scene.dir, &active), "active library stays open in this window");
    let dg_dir = holder.join(".local/share/delve/sample-digital-gardens");
    assert!(graph::is_library(&dg_dir), "Digital gardens copied to disk");
    assert_eq!(app.spawned_libraries.len(), 1);
    assert!(same(&app.spawned_libraries[0], &dg_dir));
}

/// 10.9c Case 5: Contrast >= 4.5:1 (marks >= 3:1) across Obsidian Dark/Light and
/// Silicon Rig Dark/Light, readable text >= 12 px, and non-overlapping layout at
/// 2560x1400, 1440x900, and 560x480 (tabs stack cleanly at 560x480).
#[test]
fn sample_picker_contrast_font_size_and_layout_bounds() {
    use crate::theme::Palette;
    use crate::themes;

    const { assert!(Scene::SAMPLE_PICKER_MIN_FONT_PX >= 12.0); }
    let built_ins = [
        ("obsidian-dark", themes::built_in_obsidian(Palette::Dark)),
        ("obsidian-light", themes::built_in_obsidian(Palette::Light)),
        ("silicon-rig-dark", themes::built_in_theme(Palette::Dark)),
        ("silicon-rig-light", themes::built_in_theme(Palette::Light)),
    ];
    for (name, t) in &built_ins {
        let pairs = Scene::sample_picker_contrasts(t);
        assert!(!pairs.is_empty(), "sample_picker_contrasts must cover sample picker colors");
        for (what, ratio, needed) in pairs {
            assert!(
                ratio >= needed,
                "{name}: {what} contrast {ratio:.2}:1 < {needed:.1}:1"
            );
        }
    }

    let Some(gpu) = gpu() else { return };
    let home = TestDir::new("sample-picker-bounds");
    let _state = StateHomeGuard::set(&home.join("state"));

    for (w, h, expect_stacked) in [(2560.0, 1400.0, false), (1440.0, 900.0, false), (560.0, 480.0, true)] {
        let mut app = start(&home, &home.join(".local/share/delve/library"), LibraryFrom::Default);
        app.scene.resize(w, h, 1.0);
        open_sample_box(&mut app);
        frame(&mut app, &gpu);

        let tab0 = screen(&app).sample_tab_rect(SampleKind::DigitalGardens).expect("tab 0 drawn");
        let tab1 = screen(&app).sample_tab_rect(SampleKind::Cybernetics).expect("tab 1 drawn");
        let btn = screen(&app).button_rect().expect("primary button drawn");

        assert!(!rects_overlap(tab0, tab1), "{w}x{h}: tabs must not overlap ({tab0:?} vs {tab1:?})");
        assert!(!rects_overlap(tab0, btn), "{w}x{h}: tab0 and button must not overlap");
        assert!(!rects_overlap(tab1, btn), "{w}x{h}: tab1 and button must not overlap");

        if expect_stacked {
            assert!(tab1.y >= tab0.bottom() - 0.5, "{w}x{h}: narrow tabs must stack vertically ({tab0:?}, {tab1:?})");
        } else {
            assert!(tab1.x >= tab0.right() - 0.5, "{w}x{h}: desktop tabs must sit side by side ({tab0:?}, {tab1:?})");
            let preview = screen(&app).sample_preview_rect().expect("preview card drawn on desktop");
            assert!(!rects_overlap(tab0, preview), "{w}x{h}: tab0 and preview must not overlap");
            assert!(!rects_overlap(tab1, preview), "{w}x{h}: tab1 and preview must not overlap");
            assert!(!rects_overlap(preview, btn), "{w}x{h}: preview and button must not overlap");
        }
        if let Some(dest) = screen(&app).sample_dest_rect() {
            assert!(!rects_overlap(dest, btn), "{w}x{h}: dest note and button must not overlap");
            assert!(!rects_overlap(dest, tab0), "{w}x{h}: dest note and tab0 must not overlap");
            assert!(!rects_overlap(dest, tab1), "{w}x{h}: dest note and tab1 must not overlap");
        }
    }
}

/// Review r1 (Blocking #1): `start-here.md` in Digital Gardens names the real
/// four map directions around Vannevar Bush (parent above, child below, jump
/// left, siblings right).
#[test]
fn digital_gardens_start_here_matches_four_directions_around_bush() {
    let dir = TestDir::new("sample-gardens-dirs");
    let lib = dir.join("gardens");
    assert_eq!(SampleKind::DigitalGardens.copy_to(&lib), Ok(true));
    let g = delve::graph::load(&lib);
    let start = g.get("start-here").expect("start-here");
    assert!(start.body.contains("Above Vannevar Bush is [[Digital gardens]]"));
    assert!(start.body.contains("Below Vannevar Bush is his essay [[As We May Think]]"));
    assert!(start.body.contains("On Vannevar Bush's left is [[Douglas Engelbart]]"));
    assert!(start.body.contains("Beside Vannevar Bush are [[Niklas Luhmann]]"));

    let around = g.neighbours("vannevar-bush");
    assert!(around.parents.iter().any(|l| l.id == "digital-gardens"));
    assert!(around.children.iter().any(|l| l.id == "as-we-may-think"));
    assert!(around.jumps.iter().any(|l| l.id == "douglas-engelbart"));
    assert!(!around.siblings.iter().any(|l| l.id == "douglas-engelbart"), "jumps are excluded from siblings");
    assert!(around.siblings.iter().any(|l| l.id == "niklas-luhmann"));
    assert!(around.siblings.iter().any(|l| l.id == "the-garden-and-the-stream"));
}

/// Review r1 (Non-blocking #3): Hub `Shift+Enter` / New window on a sample
/// that is already the active library refuses cleanly instead of spawning a
/// duplicate process.
#[test]
fn hub_sample_new_window_refuses_when_sample_is_already_active() {
    let holder = TestDir::new("sample-hub-active-refuse");
    let _state = StateHomeGuard::set(&holder.join("state"));
    let data = holder.join(".local/share/delve");
    let sample_dir = data.join(SampleKind::DigitalGardens.dir_name());
    assert_eq!(SampleKind::DigitalGardens.copy_to(&sample_dir), Ok(true));

    let entries = vec![delve::libraries::LibraryEntry {
        path: sample_dir.clone(),
        name: SampleKind::DigitalGardens.dir_name().into(),
        slug: None,
        pages: Some(13),
        exists: true,
    }];
    let hub = crate::scene::welcome::Welcome::for_hub(
        sample_dir.clone(),
        entries,
        None,
        data.join("library"),
        holder.to_path_buf(),
        None,
    );
    let mut app = App::starting(Start::Library(sample_dir.clone()), true);
    app.scene.resize(1440.0, 900.0, 1.0);
    app.welcome = Some(hub);

    typed(&mut app, "3");
    named(&mut app, NamedKey::Enter);
    assert_eq!(screen(&app).box_open(), Some(Choice::Sample));

    press(&mut app, Key::Named(NamedKey::Enter), None, ModifiersState::SHIFT);

    assert!(app.spawned_libraries.is_empty(), "must not spawn a second window for the already-active sample");
    assert!(app.welcome.is_some(), "Hub stays open showing the refusal");
    let msg = screen(&app).message().unwrap_or_default();
    assert!(msg.contains("Already open"), "expected Already open refusal, got: {msg:?}");
}
