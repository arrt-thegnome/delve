//! The parts of `delve explainer` that write library pages: the scaffold
//! (`new`) and `sheet` (re-pointing a video page). The kit's own tests are
//! in `crates/delve-explainer/src/tests.rs` (refactor 2a).

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::fonts::Fonts;
use super::render::Renderer;
use super::sheet::Sheet;
use super::glyph_gaps;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/explainers/consilience")
}

fn step<'a>(v: &'a mut Value, id: &str) -> &'a mut Value {
    v["steps"].as_array_mut().unwrap().iter_mut().find(|s| s["id"] == id).unwrap()
}

/// A fresh scratch folder of its own (tests run side by side).
fn scratch(name: &str) -> delve::testdir::TestDir {
    delve::testdir::TestDir::new(&format!("explainer-{name}"))
}

/// A small library: the root and the pages given as (id, frontmatter lines).
fn library(pages: &[(&str, &str)]) -> delve::testdir::TestDir {
    let dir = scratch("library");
    std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
    std::fs::create_dir_all(dir.join("pages")).unwrap();
    for (id, front) in pages {
        std::fs::write(dir.join("pages").join(format!("{id}.md")), format!("---\n{front}\n---\nText.\n")).unwrap();
    }
    dir
}

const SHOT_LIST: &str = "# Explainer: entropy, why heat spreads (shot list, draft)\n\n| # | Time | On screen (exact text) | Picture | Rests on | Cost |\n|---|---|---|---|---|---|\n| S1 | 0–5 s | \"Heat spreads.\" Small: \"Always.\" | a box of dots | `heat-flows-from-hot-to-cold` | free |\n| **S2** | 5–11 s | \"Order is *rare*.\" | dots | hub | free |\n| S3 | 11–14 s | \"Sources in the description.\" | End card | hub | free |\n";

fn ask(lib: &Path, music: &Path) -> super::scaffold::Ask {
    super::scaffold::Ask {
        name: "explain-entropy".into(),
        parent: "what-is-entropy".into(),
        library: lib.to_path_buf(),
        music: music.to_path_buf(),
        by: Some("Example Author".into()),
        avatar: Some(dir().join("avatar.png")),
    }
}

#[test]
fn the_scaffold_makes_a_piece_from_its_shot_list() {
    use crate::graph;
    let lib = library(&[("what-is-entropy", "title: What is entropy?"), ("heat-flows-from-hot-to-cold", "title: Heat flows from hot to cold")]);
    let music = scratch("music");
    std::fs::create_dir_all(music.join("explain-entropy")).unwrap();
    std::fs::write(music.join("explain-entropy/shot-list.md"), SHOT_LIST).unwrap();
    let made = super::scaffold::new(&ask(&lib, &music)).expect("made");
    assert!(made.from_shot_list);
    assert_eq!(made.page_id, "video-explain-entropy");
    // The folder: the shot list as it was, the sheet, the avatar; nothing else.
    let mut names: Vec<String> = std::fs::read_dir(&made.folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["avatar.png", "entropy.json", "shot-list.md"]);
    assert_eq!(std::fs::read_to_string(made.folder.join("shot-list.md")).unwrap(), SHOT_LIST);
    // The sheet loads and renders: S1 and S2 as placeholders, S3 is the end card.
    let sheet = Sheet::load(&made.sheet).expect("the starter loads");
    assert_eq!(sheet.title, "entropy, why heat spreads");
    let ids: Vec<&str> = sheet.shots.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["todo-s1", "todo-s2", "end"]);
    assert_eq!(sheet.shots.iter().map(|s| s.start()).collect::<Vec<_>>(), [0.0, 5.0, 11.0]);
    assert_eq!(sheet.shots[0].text[0].text, "Heat spreads.");
    assert_eq!(sheet.shots[1].text[0].text, "Order is rare.");
    let pages: Vec<&str> = sheet.steps.iter().map(|s| s.page.as_str()).collect();
    assert_eq!(pages, ["heat-flows-from-hot-to-cold", "todo-s2", "what-is-entropy"]);
    // New pieces start with bloom on at 0.55; the rest at the defaults.
    assert_eq!(sheet.post.bloom.strength, 0.55);
    assert_eq!(sheet.post.bloom.threshold, super::sheet::Bloom::default().threshold);
    let end = Renderer::new().frame(&sheet, sheet.end);
    assert!(end.rgb.iter().all(|c| *c == 0), "the starter ends black");
    // The check names each placeholder, and a page it has no id for, by step number.
    let g = graph::load(&lib);
    let has_page = |id: &str| g.get(id).is_some();
    let found = super::problems(&sheet, Some(&has_page));
    assert_eq!(found.len(), 3, "{found:#?}");
    assert!(found[0].starts_with("step 1 \"todo-s1\" is in the shot \"todo-s1\", still a placeholder"), "{found:#?}");
    assert!(found[1].starts_with("step 2 \"todo-s2\" is in the shot \"todo-s2\", still a placeholder"), "{found:#?}");
    assert_eq!(found[2], "step 2 \"todo-s2\" rests on the page \"todo-s2\", which isn't in the library");
    // Written (here: the placeholders renamed), it passes.
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&made.sheet).unwrap()).unwrap();
    for list in ["shots", "steps"] {
        for item in v[list].as_array_mut().unwrap() {
            for key in ["id", "shot"] {
                if let Some(s) = item.get(key).and_then(Value::as_str).map(str::to_string) {
                    item[key] = json!(s.replace("todo-", ""));
                }
            }
            if let Some(cues) = item.get_mut("cues").and_then(Value::as_array_mut) {
                for c in cues.iter_mut() {
                    *c = json!(c.as_str().unwrap().replace("todo-", ""));
                }
            }
        }
    }
    step(&mut v, "s2")["page"] = json!("what-is-entropy");
    let written = Sheet::parse(&v.to_string(), &made.folder).expect("still loads");
    assert!(super::problems(&written, Some(&has_page)).is_empty(), "{:#?}", super::problems(&written, Some(&has_page)));
    assert!(glyph_gaps(&sheet, &mut Fonts::new()).is_empty());
    // The video page: a work, from an agent, under its parent.
    let page = g.get("video-explain-entropy").expect("the page is in the library");
    assert_eq!(page.title, "Video: explain-entropy");
    assert!(page.proposed, "marked from an agent");
    let work = page.work.clone().expect("a work");
    assert_eq!((work.format.as_str(), work.piece.as_str(), work.stage.as_str(), work.sheet.as_str(), work.by.as_str()), ("video", "explain-entropy", "draft", "entropy.json", "Example Author"));
    assert!(work.playable());
    assert_eq!(work.sheet_path(Path::new("/h"), Path::new("/lib/explainers")), Some(PathBuf::from("/lib/explainers/explain-entropy/entropy.json")));
    let text = std::fs::read_to_string(&made.page).unwrap();
    assert!(text.contains("parents:\n  - what-is-entropy"), "{text}");
    // The library holds just the one new page; the parent wasn't touched.
    assert_eq!(std::fs::read_dir(lib.join("pages")).unwrap().count(), 3);
    assert_eq!(std::fs::read_to_string(lib.join("pages/what-is-entropy.md")).unwrap(), "---\ntitle: What is entropy?\n---\nText.\n");
    let _ = std::fs::remove_dir_all(&lib);
    let _ = std::fs::remove_dir_all(&music);
}

#[test]
fn the_scaffold_refuses_what_is_already_there_and_writes_nothing() {
    let lib = library(&[("what-is-entropy", "title: What is entropy?")]);
    let music = scratch("music");
    // No shot list: one placeholder and the end card.
    let made = super::scaffold::new(&ask(&lib, &music)).expect("made");
    assert!(!made.from_shot_list);
    assert_eq!(Sheet::load(&made.sheet).unwrap().shots.len(), 2);
    // Again: the folder is a piece now.
    let e = super::scaffold::new(&ask(&lib, &music)).unwrap_err();
    assert!(e.contains("is already there and holds avatar.png, entropy.json"), "{e}");
    // A new folder, but the page is there: refused before the folder is made.
    let other = scratch("music");
    let e = super::scaffold::new(&ask(&lib, &other)).unwrap_err();
    assert!(e.contains("the video page \"Video: explain-entropy\" is already in the library"), "{e}");
    assert!(!other.join("explain-entropy").exists());
    // No such parent: refused, nothing written anywhere.
    let lib2 = library(&[]);
    let e = super::scaffold::new(&ask(&lib2, &other)).unwrap_err();
    assert!(e.contains("there's no page \"what-is-entropy\""), "{e}");
    assert!(!other.join("explain-entropy").exists());
    assert_eq!(std::fs::read_dir(lib2.join("pages")).unwrap().count(), 0);
    // Not a library at all.
    let e = super::scaffold::new(&ask(&other, &other)).unwrap_err();
    assert!(e.contains("isn't a library"), "{e}");
    for d in [lib, lib2, music, other] {
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[test]
fn shot_list_rows_are_read_from_either_table() {
    use super::scaffold::shot_rows;
    let rows = shot_rows(SHOT_LIST);
    assert_eq!(rows.len(), 3);
    assert_eq!((rows[0].shot.as_str(), rows[0].start, rows[0].page.as_deref()), ("S1", Some(0.0), Some("heat-flows-from-hot-to-cold")));
    assert_eq!((rows[1].shot.as_str(), rows[1].page.as_deref()), ("S2", None));
    // explain-delve-explainers' table has no time column in its draft 2 rows.
    let rows = shot_rows("| Shot | On screen now | Rests on |\n|---|---|---|\n| **S1** | \"It starts with a question.\" | library `technocracy-defined-from-its-own-sources` |\n");
    assert_eq!((rows[0].start, rows[0].text.as_str(), rows[0].page.as_deref()), (None, "It starts with a question.", Some("technocracy-defined-from-its-own-sources")));
    // A pattern named in backticks isn't taken for the page.
    let rows = shot_rows("| S1 | 0–5 s | \"Two coasts.\" | coastlines (`map-fit`) | `wegener-got-the-idea` | free |\n| S7 | 33–36 s | \"Sources in the description.\" | `end-card` | hub |\n");
    assert_eq!(rows[0].page.as_deref(), Some("wegener-got-the-idea"));
    assert_eq!(rows[1].page, None, "the end card rests on the parent, not on `end-card`");
    // A long line is cut at a word, and a row named twice is read once.
    let long = format!("| S1 | 0–5 s | \"{}\" |\n| S1 | 5–6 s | \"again\" |\n", "word ".repeat(40));
    let rows = shot_rows(&long);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].text.ends_with("word…") && rows[0].text.chars().count() <= 91, "{}", rows[0].text);
}

#[test]
fn a_video_page_is_pointed_at_its_sheet_only_when_it_loads() {
    let lib = library(&[
        ("video-explain-consilience", "title: \"Video: explain-consilience\"\nkind: work\nformat: video\npiece: explain-consilience\nstage: draft\nsheet: ~/old/consilience.json"),
        ("plain", "title: Plain"),
    ]);
    let good = dir().join("consilience.json");
    let explainers = Path::new("/lib/explainers");
    let said = super::scaffold::point(&lib, "video-explain-consilience", good.to_str().unwrap(), Path::new("/h"), explainers).expect("pointed");
    assert!(said.contains("now has sheet"), "{said}");
    let text = std::fs::read_to_string(lib.join("pages/video-explain-consilience.md")).unwrap();
    assert!(text.contains(&format!("sheet: {}\n", good.display())), "{text}");
    assert!(text.contains("piece: explain-consilience\nstage: draft\n"), "the other fields stay: {text}");
    // A sheet that won't load: refused, the page as it was.
    let e = super::scaffold::point(&lib, "video-explain-consilience", "nowhere.json", Path::new("/h"), explainers).unwrap_err();
    assert!(e.contains("can't read the cue sheet /lib/explainers/explain-consilience/nowhere.json"), "{e}");
    assert_eq!(std::fs::read_to_string(lib.join("pages/video-explain-consilience.md")).unwrap(), text);
    // Not a video page.
    let e = super::scaffold::point(&lib, "plain", good.to_str().unwrap(), Path::new("/h"), explainers).unwrap_err();
    assert!(e.contains("isn't a video page"), "{e}");
    let _ = std::fs::remove_dir_all(&lib);
}

#[test]
fn a_starter_holds_itself_to_the_five_move_lengths() {
    let rows = super::scaffold::shot_rows(SHOT_LIST);
    let v = super::scaffold::starter("explain-entropy", "entropy", &rows, "what-is-entropy", Some("Example Author"), true);
    assert_eq!(v["strict_lengths"], json!(true));
    let sheet = Sheet::parse(&v.to_string(), &dir()).expect("the starter loads");
    // Only the placeholders are named, by step; a length is named by shot.
    let found = super::problems(&sheet, None);
    assert!(!found.is_empty() && found.iter().all(|p| p.starts_with("step ")), "{found:#?}");
}

#[test]
fn text_only_end_card_works_without_avatar_or_author() {
    let lib = library(&[("what-is-entropy", "title: What is entropy?")]);
    let music = scratch("text-only");
    let req = super::scaffold::Ask {
        name: "explain-entropy".into(),
        parent: "what-is-entropy".into(),
        library: lib.to_path_buf(),
        music: music.to_path_buf(),
        by: None,
        avatar: None,
    };
    let made = super::scaffold::new(&req).expect("made without avatar");
    assert!(made.avatar.is_none());
    let names: Vec<String> = std::fs::read_dir(&made.folder).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["entropy.json"]);
    let sheet = Sheet::load(&made.sheet).expect("text-only starter loads");
    let end_frame = Renderer::new().frame(&sheet, sheet.end);
    assert!(end_frame.rgb.iter().all(|c| *c == 0));
    let mid_end = Renderer::new().frame(&sheet, sheet.shots.last().unwrap().start() + 0.8);
    assert!(mid_end.rgb.iter().any(|c| *c > 0), "text-only end card renders caption");
    let g = crate::graph::load(&lib);
    let work = g.get("video-explain-entropy").unwrap().work.as_ref().unwrap();
    assert_eq!(work.by, "");
}
