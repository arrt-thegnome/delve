//! The library's public API, against a scratch copy
//! of `demo/library` the test makes (never a user's real library). The desktop's
//! side of each case (the same count, the same find order, the same words
//! on the window) is checked in the scene's tests, which can open a window
//! scene; these check what the phone server gets.

use std::fs;
use std::path::Path;

use crate::graph::{self, Label};
use crate::Library;

/// A fresh copy of `demo/library` in the temp folder, named for the test.
/// (Also `Session`'s tests', `src/session/tests.rs`.)
pub(crate) fn demo_copy(name: &str) -> crate::testdir::TestDir {
    let to = crate::testdir::TestDir::unmade(&format!("api-{name}"));
    copy_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("demo/library"), &to);
    to
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub(crate) const MAMMALS: &str = "mammals-recovered-within-a-million-years";
pub(crate) const DUST: &str = "the-dust-killed-the-plants-first";
pub(crate) const QUESTION: &str = "what-killed-the-dinosaurs";

#[test]
fn opening_a_library_loads_every_page() {
    let dir = demo_copy("open");
    let library = Library::open(&dir);
    assert_eq!(library.page_count(), graph::load(&dir).thoughts.len(), "the same pages the window loads (graph::load)");
    assert!(library.page_count() > 20, "the demo's 20 page files, the root and its topics");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn find_returns_the_windows_matches_in_its_order() {
    let dir = demo_copy("find");
    let library = Library::open(&dir);
    let found: Vec<String> = library.find("alvarez", usize::MAX).into_iter().map(|f| f.id).collect();
    let window: Vec<String> = graph::load(&dir).find("alvarez", usize::MAX).into_iter().map(|t| t.id.clone()).collect();
    assert_eq!(found, window);
    assert!(found.contains(&"luis-alvarez".to_string()) && found.contains(&"walter-alvarez".to_string()), "{found:?}");
    let first = &library.find("dinosaurs", 1)[0];
    assert_eq!(library.page(&first.id).unwrap().title, first.title, "each hit carries its title");
    assert!(library.find("  ", usize::MAX).is_empty(), "an empty query finds nothing");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_page_lists_its_parents_children_and_jumps() {
    let dir = demo_copy("page");
    let library = Library::open(&dir);
    let page = library.page(QUESTION).unwrap();
    assert_eq!(page.title, "What killed the dinosaurs?");
    assert_eq!(page.kind, "OPEN QUESTION");
    assert!(page.body.starts_with("About 66 million years ago"));
    let ids = |list: &[crate::Linked]| list.iter().map(|l| l.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&page.parents), ["topic-earth-history"]);
    assert_eq!(ids(&page.jumps), ["extraterrestrial-cause-paper"]);
    assert!(ids(&page.children).contains(&MAMMALS.to_string()), "a child linked only from the child's side");
    let asteroid = page.children.iter().find(|l| l.id == "an-asteroid-struck-chicxulub").unwrap();
    assert_eq!((asteroid.title.as_str(), asteroid.kind, asteroid.label.as_deref()), ("An asteroid struck Chicxulub 66 million years ago", "CLAIM", Some("DOCUMENTED")));
    let deccan = page.children.iter().find(|l| l.id == "deccan-traps-eruptions-were-the-main-cause").unwrap();
    assert_eq!((deccan.kind, deccan.label.as_deref()), ("POSITION", Some("agent says DISPUTED")), "the link's agent label");
    let paper = &page.jumps[0];
    assert_eq!((paper.kind, paper.label.as_deref()), ("WORK", Some("DOCUMENTED")));
    assert!(library.page("no-such-page").is_none());
    let _ = fs::remove_dir_all(dir);
}

/// "agent says …" as the window words it (its caps are the window's
/// heading style; the scene's test checks the drawn line).
#[test]
fn an_agents_label_reads_agent_says() {
    let dir = demo_copy("agent-says");
    let page = Library::open(&dir).page(MAMMALS).unwrap();
    assert_eq!(page.label.as_deref(), Some("agent says DOCUMENTED"));
    let plain = Library::open(&dir).page("birds-are-living-dinosaurs").unwrap();
    assert_eq!(plain.label.as_deref(), Some("DOCUMENTED"), "a confirmed label is just its word");
    let _ = fs::remove_dir_all(dir);
}

/// Review of 10.2a-1: `delve show --json` and the phone keep a work's
/// `file:` line; a page without one leaves it out of the JSON.
#[test]
fn a_pages_file_line_reaches_the_page_view() {
    let dir = demo_copy("page-file");
    let library = Library::open(&dir);
    crate::write::set_file(library.graph(), MAMMALS, "mammals.pdf").unwrap();
    let library = Library::open(&dir);
    let page = library.page(MAMMALS).unwrap();
    assert_eq!(page.file, "mammals.pdf");
    let json = serde_json::to_value(&page).unwrap();
    assert_eq!(json["file"], "mammals.pdf");
    let other = serde_json::to_value(library.page("birds-are-living-dinosaurs").unwrap()).unwrap();
    assert!(other.get("file").is_none(), "no file: line, no key");
}

/// "from an agent", as the window words it.
#[test]
fn an_agents_page_reads_from_an_agent() {
    let dir = demo_copy("from-agent");
    let library = Library::open(&dir);
    assert_eq!(library.page(DUST).unwrap().from_agent.as_deref(), Some("from an agent"));
    assert_eq!(library.page(DUST).unwrap().label, None, "a hunch has no label");
    assert_eq!(library.page("birds-are-living-dinosaurs").unwrap().from_agent, None);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn adding_a_page_under_a_parent_writes_it_linked() {
    let dir = demo_copy("add");
    let mut library = Library::open(&dir);
    let before = library.page_count();
    let (id, change) = library.add_under(QUESTION, "Volcanic winter came first").unwrap();
    assert_eq!(id, "volcanic-winter-came-first");
    assert_eq!(change.what, "Added \"Volcanic winter came first\" as a child of \"What killed the dinosaurs?\"");
    let text = fs::read_to_string(dir.join("pages").join(format!("{id}.md"))).unwrap();
    assert!(text.contains("title: Volcanic winter came first\n") && text.contains("parents:\n  - what-killed-the-dinosaurs\n"), "{text}");
    assert!(!text.contains("from: agent"), "user's page, not an agent's");
    assert_eq!(library.page_count(), before + 1, "the library reloads after a write");
    let again = Library::open(&dir);
    assert_eq!(again.page(&id).unwrap().parents[0].id, QUESTION, "a second open finds it under its parent");
    assert!(again.page(QUESTION).unwrap().children.iter().any(|l| l.id == id));
    assert!(library.add_under("no-such-page", "Orphan").is_err(), "no parent, no page");
    // A title already linked there, or the parent's own: refused in the add box's words.
    let count = library.page_count();
    assert_eq!(library.add_under(QUESTION, "an asteroid struck  Chicxulub 66 million years ago").unwrap_err(), "\"An asteroid struck Chicxulub 66 million years ago\" is already a child here");
    assert_eq!(library.add_under(QUESTION, "What killed the dinosaurs?").unwrap_err(), "\"What killed the dinosaurs?\" is the thought you're on");
    assert_eq!(library.page_count(), count, "nothing written");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn keep_accepts_an_agents_page() {
    let dir = demo_copy("keep");
    let mut library = Library::open(&dir);
    let change = library.keep(MAMMALS).unwrap();
    assert_eq!(change.what, "Accepted \"Mammals recovered within a million years\"");
    let page = library.page(MAMMALS).unwrap();
    assert_eq!((page.from_agent, page.label.as_deref()), (None, Some("DOCUMENTED")), "no longer from an agent; its label confirmed");
    let link = &page.parents[0];
    assert_eq!(link.label.as_deref(), Some("DOCUMENTED"), "and its link's label too");
    let _ = fs::remove_dir_all(dir);
}

/// What an agent run leaves in its folder, for one page it made and one it
/// changed (as `agents::keep_copies` writes them).
pub(crate) fn agent_run(dir: &Path, root: &Path, made: &str, changed: (&str, &str)) {
    let run = root.join("1795000000");
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join("request.json"), serde_json::json!({ "request": "expand it", "research": dir }).to_string()).unwrap();
    let made_path = dir.join("pages").join(format!("{made}.md"));
    let made_text = fs::read_to_string(&made_path).unwrap();
    let changed_path = dir.join("pages").join(format!("{}.md", changed.0));
    let after = fs::read_to_string(&changed_path).unwrap();
    crate::agents::keep_copies(&run, &[(made_path, None, Some(made_text)), (changed_path, Some(changed.1.to_string()), Some(after))]);
}

#[test]
fn put_back_archives_a_page_an_agent_made() {
    let dir = demo_copy("put-back-made");
    let root = dir.with_extension("agents");
    let _ = fs::remove_dir_all(&root);
    let before = "---\ntitle: Mammals recovered within a million years\nkind: claim\n---\n";
    agent_run(&dir, &root, DUST, (MAMMALS, before));
    let mut library = Library::open_with_agents(&dir, &root);
    let change = library.put_back(DUST).unwrap();
    assert!(change.what.starts_with("Archived \"The dust killed the plants first\""), "{}", change.what);
    assert!(!dir.join("pages").join(format!("{DUST}.md")).exists());
    assert!(library.page(DUST).is_none());
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn put_back_restores_a_page_an_agent_changed() {
    let dir = demo_copy("put-back-changed");
    let root = dir.with_extension("agents");
    let _ = fs::remove_dir_all(&root);
    let before = "---\ntitle: Mammals recovered within a million years\nkind: claim\n---\n";
    agent_run(&dir, &root, DUST, (MAMMALS, before));
    let mut library = Library::open_with_agents(&dir, &root);
    let change = library.put_back(MAMMALS).unwrap();
    assert_eq!(change.what, "Put \"Mammals recovered within a million years\" back the way it was before the agent");
    assert_eq!(fs::read_to_string(dir.join("pages").join(format!("{MAMMALS}.md"))).unwrap(), before);
    assert_eq!(library.page(MAMMALS).unwrap().label, None);
    // Again: the file is no longer what the agent left, worded as the window says it.
    assert_eq!(library.put_back(MAMMALS).unwrap_err(), "\"Mammals recovered within a million years\" changed after the agent wrote it (accepted or edited), so it wasn't put back");
    let _ = fs::remove_dir_all(dir);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn confirming_an_agents_label() {
    let dir = demo_copy("confirm");
    let mut library = Library::open(&dir);
    let change = library.confirm_label(MAMMALS).unwrap();
    assert_eq!(change.what, "Confirmed \"Mammals recovered within a million years\" is DOCUMENTED");
    let page = library.page(MAMMALS).unwrap();
    assert_eq!(page.label.as_deref(), Some("DOCUMENTED"));
    assert_eq!(page.from_agent.as_deref(), Some("from an agent"), "confirming the label doesn't accept the page");
    assert_eq!(graph::load(&dir).get(MAMMALS).unwrap().label, Label::Documented);
    let _ = fs::remove_dir_all(dir);
}

/// The desktop's refusals, with its words: a confirm on a page with no
/// agent's label, a Keep on a page not waiting, a put back with nothing to
/// put back. Nothing is written.
#[test]
fn a_write_the_desktop_refuses_is_refused_the_same() {
    let dir = demo_copy("refused");
    let mut library = Library::open(&dir);
    let file = dir.join("pages/birds-are-living-dinosaurs.md");
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(library.confirm_label("birds-are-living-dinosaurs").unwrap_err(), "\"Birds are living dinosaurs\" has no agent's label to confirm");
    assert_eq!(library.keep("birds-are-living-dinosaurs").unwrap_err(), "\"Birds are living dinosaurs\" isn't waiting for review");
    let root = dir.with_extension("no-agents");
    assert_eq!(Library::open_with_agents(&dir, &root).put_back("birds-are-living-dinosaurs").unwrap_err(), "No agent change to put back here");
    assert_eq!(fs::read_to_string(&file).unwrap(), text, "nothing written");
    let _ = fs::remove_dir_all(dir);
}

/// Sync: a scratch copy has no git upstream, so there is nothing to sync
/// with (as in the window), and nothing runs.
#[test]
fn sync_is_off_outside_a_repo_with_an_upstream() {
    let dir = demo_copy("sync");
    assert!(Library::open(&dir).sync(&[], "test").is_none());
    let _ = fs::remove_dir_all(dir);
}

// ---- added for the phone server (brief W) ----

/// The add box's likely duplicate: a page elsewhere with that title (or a
/// close one), never one already here.
#[test]
fn a_title_elsewhere_is_likely_the_same_page() {
    let dir = demo_copy("likely-same");
    let library = Library::open(&dir);
    assert_eq!(library.likely_same(QUESTION, "luis  alvarez").map(|f| f.id).as_deref(), Some("luis-alvarez"), "case and spacing don't count");
    assert_eq!(library.likely_same(QUESTION, "Luis Alvarezes").map(|f| f.id).as_deref(), Some("luis-alvarez"), "a close match: plurals forgiven");
    assert_eq!(library.likely_same(QUESTION, "Mammals recovered within a million years"), None, "already a child here");
    assert_eq!(library.likely_same(QUESTION, "Sharks came through it fine"), None, "a new name");
    assert_eq!(library.likely_same("phone-inbox", "Walter Alvarez").map(|f| f.id).as_deref(), Some("walter-alvarez"), "at a page not made yet");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn linking_a_page_under_a_parent() {
    let dir = demo_copy("link-under");
    let mut library = Library::open(&dir);
    let change = library.link_under(QUESTION, "luis-alvarez").unwrap();
    assert_eq!(change.what, "Linked \"Luis Alvarez\" as a child");
    assert!(library.page(QUESTION).unwrap().children.iter().any(|l| l.id == "luis-alvarez"));
    assert_eq!(library.link_under(QUESTION, "luis-alvarez").unwrap_err(), "\"Luis Alvarez\" is already a child here; unlink it first to change that");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_new_pages_kind_note_and_link() {
    let dir = demo_copy("kind-note");
    let mut library = Library::open(&dir);
    let (id, _) = library.add_under(QUESTION, "Sharks came through it fine").unwrap();
    assert_eq!(library.set_kind(&id, graph::What::Hunch).unwrap().what, "\"Sharks came through it fine\" is now a hunch");
    assert_eq!(library.page(&id).unwrap().kind, "HUNCH");
    library.set_note(&id, "Seen in the fossil record.\n").unwrap();
    assert_eq!(library.page(&id).unwrap().body.trim_end(), "Seen in the fossil record.");
    assert!(library.set_work_link(&id, "https://example.org/a").is_err(), "only a work has a link");
    library.set_kind(&id, graph::What::Work).unwrap();
    library.set_work_link(&id, "https://example.org/a").unwrap();
    assert!(fs::read_to_string(dir.join("pages").join(format!("{id}.md"))).unwrap().contains("link: https://example.org/a\n"));
    assert_eq!(library.page(&id).unwrap().kind, "WORK");
    let _ = fs::remove_dir_all(dir);
}

/// The review list's rows, by Ctrl+R's rules (the scene's tests check the
/// window shows the same), and the pages waiting for Keep.
#[test]
fn the_review_rows_and_the_pages_waiting() {
    let dir = demo_copy("review-rows");
    let mut library = Library::open(&dir);
    let rows = library.review_rows();
    assert!(rows.iter().any(|r| r.page == MAMMALS && r.other.is_none() && r.label == Label::Documented), "{rows:?}");
    assert!(rows.iter().any(|r| r.other.as_deref() == Some("deccan-traps-eruptions-were-the-main-cause") && r.label == Label::Disputed), "{rows:?}");
    // The dust page has no label waiting: its own row waits for Keep (Dec 3 2026).
    assert!(rows.iter().any(|r| r.page == DUST && r.keep), "{rows:?}");
    assert_eq!(crate::review::count_words(&rows, " · "), format!("{} LABELS AN AGENT SET · 1 PAGE TO KEEP", rows.len() - 1));
    let waiting: Vec<String> = library.waiting().into_iter().map(|f| f.id).collect();
    assert!(waiting.contains(&MAMMALS.to_string()) && waiting.contains(&DUST.to_string()), "{waiting:?}");
    assert!(!waiting.contains(&"birds-are-living-dinosaurs".to_string()));
    let link = rows.iter().find(|r| r.other.as_deref() == Some("deccan-traps-eruptions-were-the-main-cause")).unwrap().clone();
    let change = library.confirm_link_label(&link.page, link.other.as_deref().unwrap()).unwrap();
    assert_eq!(change.what, "Confirmed the link to \"The Deccan Traps eruptions were the main cause\" is DISPUTED");
    assert!(!library.review_rows().contains(&link), "confirmed: off the list");
    let _ = fs::remove_dir_all(dir);
}

/// Refactor 2b (Dec 3 2026): the headless domain modules live in the
/// library, so the phone server and `cargo test --lib --no-default-features`
/// reach them without the window's crates.
#[test]
fn the_headless_domain_modules_are_in_the_library() {
    use crate::{debrief, depth, health, navigator, page, reads, report};
    let dir = demo_copy("headless-modules");
    let graph = graph::load(&dir);
    assert_eq!(depth::path(&graph, QUESTION, &[]).last().map(String::as_str), Some(QUESTION));
    assert!(reads::weak_pages(&graph).len() <= graph.thoughts.len());
    let _: Option<Vec<report::Line>> = report::load(&dir);
    assert!(page::may_make_page(None).is_ok(), "outside a run every page may be made");
    assert!(graph::FORMAT.contains("---"), "the page format travels with the library");
    assert!(navigator::MAX_ACTIONS > 0 && !navigator::DEFAULT_MODEL.is_empty());
    assert!(health::BIGGEST > 0 && health::WEEK.as_secs() > 0);
    assert!(debrief::Grade::Strong < debrief::Grade::FollowUp);
    let _ = fs::remove_dir_all(dir);
}

/// The `[dependencies]` table of a Cargo.toml: its dependency names.
fn dependency_names(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[dependencies]";
        } else if inside && !line.is_empty() && !line.starts_with('#') {
            if let Some((name, _)) = line.split_once('=') {
                names.push(name.trim().to_string());
            }
        }
    }
    names
}

/// The `[dependencies]` of a Cargo.toml that aren't `optional = true`.
fn required_dependencies(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[dependencies]";
        } else if inside && !line.is_empty() && !line.starts_with('#') && !line.replace(' ', "").contains("optional=true") {
            if let Some((name, _)) = line.split_once('=') {
                names.push(name.trim().to_string());
            }
        }
    }
    names
}

/// Refactor 2c (Dec 3 2026): drawing, text, themes, looks, the plex,
/// motion and the editor are their own workspace crate
/// (`crates/delve-render`), so an edit to the window's scene doesn't
/// rebuild them. The crate has no window, sound or explainer crates.
#[test]
fn the_render_modules_are_their_own_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let members = workspace.lines().find(|l| l.trim_start().starts_with("members")).unwrap_or("");
    assert!(members.contains("\"crates/delve-render\""), "a workspace member: {members}");
    let manifest = fs::read_to_string(root.join("crates/delve-render/Cargo.toml")).unwrap_or_default();
    let deps = dependency_names(&manifest);
    // Not `delve` itself: the program depends on this crate, and cargo
    // refuses a package cycle. The library's marks, state folder and Label
    // come from the leaf crate `delve-base` instead.
    assert!(deps.iter().any(|d| d == "delve-base"), "it uses the leaf crate: {deps:?}");
    assert!(members.contains("\"crates/delve-base\""), "delve-base is a workspace member: {members}");
    let base = fs::read_to_string(root.join("crates/delve-base/Cargo.toml")).unwrap_or_default();
    // Step 8.5a: an optional `serde` only, off unless
    // the `serde` feature asks for it.
    assert!(base.contains("name = \"delve-base\"") && required_dependencies(&base).is_empty(), "delve-base has no required dependencies: {:?}", required_dependencies(&base));
    for kept_out in ["delve", "winit", "tiny-skia", "ns-audio", "delve-explainer"] {
        assert!(!deps.iter().any(|d| d == kept_out), "no {kept_out} in delve-render: {deps:?}");
    }
    let moved = ["gpu.rs", "shader.wgsl", "text.rs", "theme.rs", "themes.rs", "looks/mod.rs", "looks/silicon.rs", "looks/silicon_rig.rs", "plex.rs", "motion.rs", "editor.rs"];
    for file in moved {
        assert!(root.join("crates/delve-render/src").join(file).is_file(), "{file} lives in crates/delve-render/src");
        assert!(!root.join("src").join(file).exists(), "{file} is gone from the program's src/");
    }
}

/// Refactor 2c: the looks don't reach back into the window's scene. A cap's
/// colours (`CapLook`) are the looks' own, and no source in the render
/// crate names `scene::`.
#[test]
fn the_render_crate_does_not_reach_into_the_scene() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let looks = fs::read_to_string(root.join("crates/delve-render/src/looks/mod.rs")).unwrap_or_default();
    assert!(looks.contains("pub struct CapLook"), "CapLook is defined in delve_render::looks");
    let (seen, wrong) = render_files_naming_the_scene(root);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(seen > 0, "crates/delve-render/src has sources");
}

/// How many `.rs` files under `crates/delve-render/src` of `repo` it read
/// (whole, tests too), and one `FILE names scene::` line for each that
/// names it.
fn render_files_naming_the_scene(repo: &Path) -> (usize, Vec<String>) {
    let files = crate::source_tree::rust_files_in(repo, &["crates/delve-render/src"]);
    let wrong = files.iter().filter(|rel| crate::source_tree::read_in(repo, rel).contains("scene::")).map(|rel| format!("{} names scene::", repo.join(rel).display())).collect();
    (files.len(), wrong)
}

/// 10.5a: `scene::` planted three folders down, after a `mod tests;`
/// line, is reported, and so is one inside an inline test block (the
/// rule reads files whole).
#[test]
fn the_render_rule_reads_nested_files_and_test_blocks() {
    let dir = crate::testdir::TestDir::new("render-plant");
    let named = concat!("scene", "::Scene");
    let files = [
        ("crates/delve-render/src/a/b/c.rs", format!("#[cfg(test)]\nmod tests;\nuse crate::{named};\n")),
        ("crates/delve-render/src/a/b/d.rs", format!("fn a() {{}}\n#[cfg(test)]\nmod tests {{\n    use crate::{named};\n}}\n")),
        ("crates/delve-render/src/e.rs", String::new()),
    ];
    for (rel, text) in &files {
        fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        fs::write(dir.join(rel), text).unwrap();
    }
    let (seen, wrong) = render_files_naming_the_scene(&dir);
    assert_eq!(seen, 3);
    let shown = |rel: &str| format!("{} names scene::", dir.join(rel).display());
    assert_eq!(wrong, vec![shown("crates/delve-render/src/a/b/c.rs"), shown("crates/delve-render/src/a/b/d.rs")]);
}

/// The docs name only code paths that exist. A code span that is (or starts
/// with) a repo path, such as `` `src/…` ``, `` `crates/…` `` or
/// `` `bin/test` ``, must be on disk.
#[test]
fn docs_name_only_paths_that_exist() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let live = ["README.md", "GUIDE.md", "docs/explainer-cues.md"];
    // Not in the open-source export, which strips both.
    let optional = ["AGENTS.md", "docs/panes.md"];
    let mut docs: Vec<_> = live.iter().map(|f| root.join(f)).collect();
    for f in optional {
        let p = root.join(f);
        if p.is_file() {
            docs.push(p);
        }
    }
    for rel in crate::source_tree::files_in(root, &["docs/reference"]) {
        if rel.ends_with(".md") {
            docs.push(root.join(rel));
        }
    }
    let prefixes = ["src/", "crates/", "bin/", "scripts/", "share/", "themes/", "fixtures/", "demo/", "design/", "docs/"];
    // Placeholder for any look's file, plus external script referenced in optional internal docs.
    let elsewhere = ["crates/delve-render/src/looks/NAME.rs"];
    let path_char = |c: char| c.is_ascii_alphanumeric() || "_./-".contains(c);
    let mut missing = Vec::new();
    for doc in &docs {
        let is_optional = doc.file_name().is_some_and(|n| n == "AGENTS.md");
        let text = fs::read_to_string(doc).unwrap();
        // Every second piece between backticks is inside a code span.
        for span in text.split('`').skip(1).step_by(2) {
            // A command's first word is its path (`bin/test`).
            let span = span.split(' ').next().unwrap_or_default();
            let named = prefixes.iter().any(|p| span.starts_with(p)) && span.chars().all(path_char);
            let allowed_external = is_optional && span == "scripts/install-shared-rules.sh";
            if named && !elsewhere.contains(&span) && !allowed_external && !root.join(span).exists() {
                missing.push(format!("{}: {span}", doc.strip_prefix(root).unwrap().display()));
            }
        }
    }
    assert!(missing.is_empty(), "docs name paths that aren't on disk:\n{}", missing.join("\n"));
}

// ---- Step 8.5a (Phase 5a): serde, enriched pages, status, libraries ----

/// The `[dependencies]` line of `name` in a Cargo.toml, spaces taken out.
fn dependency_line(manifest: &str, name: &str) -> Option<String> {
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[dependencies]";
        } else if inside && line.split_once('=').is_some_and(|(n, _)| n.trim() == name) {
            return Some(line.replace(' ', ""));
        }
    }
    None
}

/// Test 1 (the manifests): the library depends on
/// `serde` with `derive` directly, and turns on `delve-base`'s `serde`
/// feature; `delve-base` keeps `serde` optional, behind that feature.
#[test]
fn serde_is_a_direct_dependency_and_optional_in_delve_base() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let library = fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let serde = dependency_line(&library, "serde").expect("serde in the library's [dependencies]");
    assert!(serde.contains("features=[\"derive\"]") && !serde.contains("optional=true"), "{serde}");
    let base = dependency_line(&library, "delve-base").unwrap();
    assert!(base.contains("features=[\"serde\"]"), "the library turns on delve-base's serde: {base}");
    let manifest = fs::read_to_string(root.join("crates/delve-base/Cargo.toml")).unwrap();
    let own = dependency_line(&manifest, "serde").expect("an optional serde in delve-base");
    assert!(own.contains("optional=true") && own.contains("\"derive\""), "{own}");
    assert!(manifest.replace(' ', "").contains("serde=[\"dep:serde\"]"), "delve-base's serde feature: {manifest}");
    assert!(required_dependencies(&manifest).is_empty(), "nothing else: {:?}", required_dependencies(&manifest));
}

/// Test 5 (the parts that need no new field): a `[libraries]` table
/// parses; a bad name or a relative path is refused in words; a
/// config.toml without one reads as before.
#[test]
fn a_libraries_table_parses_and_bad_entries_are_refused() {
    let home = Path::new("/home/alice");
    let ok = crate::config::parse("library_dir = \"~/notes\"\n\n[libraries]\nstore = \"~/lib/store\"\nwork_2 = \"/srv/work\"\nmy-lab = \"~\"\n", home);
    assert!(ok.is_ok(), "{ok:?}");
    for bad in ["Store", "my store", "a/b", "..", ""] {
        let text = format!("[libraries]\n\"{bad}\" = \"/srv/x\"\n");
        let err = crate::config::parse(&text, home).unwrap_err();
        assert!(err.contains(&format!("'{bad}' isn't a library name")) && err.contains("a-z, 0-9, _ and -"), "{bad:?}: {err}");
    }
    let err = crate::config::parse("[libraries]\nstore = \"lib/store\"\n", home).unwrap_err();
    assert!(err.contains("'libraries.store' must be an absolute path"), "{err}");
    let err = crate::config::parse("libraries = \"~/lib\"\n", home).unwrap_err();
    assert!(err.contains("'libraries' must be a table"), "{err}");
    // No [libraries]: the same Config as before it existed.
    let plain = crate::config::parse("library_dir = \"~/notes\"\ncost_ledger = \"/srv/cost.jsonl\"\n", home).unwrap();
    let before = crate::config::Config { library_dir: Some("/home/alice/notes".into()), cost_ledger: Some("/srv/cost.jsonl".into()), ..crate::config::Config::default() };
    assert_eq!(plain, before);
    assert_eq!(crate::config::parse("", home).unwrap(), crate::config::Config::default());
}

/// Test 3 (where the code lives): `pieces` is the library's
/// (`src/wiki.rs`), and the phone server's `body.rs` only calls it.
#[test]
fn the_body_pieces_live_in_the_core_wiki() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wiki = fs::read_to_string(root.join("src/wiki.rs")).unwrap();
    assert!(wiki.contains("pub struct Piece") && wiki.contains("pub fn pieces(graph: &Graph, text: &str) -> Vec<Piece>"), "src/wiki.rs has Piece and pieces");
    let body = fs::read_to_string(root.join("src/serve/body.rs")).unwrap();
    assert!(body.contains("delve::wiki::pieces") || body.contains("wiki::pieces("), "body.rs calls delve::wiki::pieces");
    assert!(!body.contains("fn plain_with_urls") && !body.contains("wiki::mentions"), "body.rs keeps no copy of the splitting");
    let web_lib = fs::read_to_string(root.join("crates/delve-web/src/lib.rs")).unwrap();
    assert!(web_lib.contains("pub use delve::serve::{") && web_lib.contains("body"), "delve-web re-exports serve::body");
}

/// Test 6 (where the code lives): `Session` and `UndoStack` are in
/// `src/session.rs`, under 600 lines, and the window's scene keeps its
/// undo steps in that `UndoStack`, not a list of its own.
#[test]
fn the_scene_keeps_its_undo_in_the_shared_stack() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let session = fs::read_to_string(root.join("src/session.rs")).unwrap_or_default();
    assert!(session.contains("pub struct Session") && session.contains("pub struct UndoStack") && session.contains("pub const MAX_UNDO: usize = 50;"), "src/session.rs has Session, UndoStack and MAX_UNDO");
    assert!(session.lines().count() < 600, "src/session.rs is {} lines", session.lines().count());
    let scene = fs::read_to_string(root.join("src/scene.rs")).unwrap();
    assert!(scene.contains("undo: delve::session::UndoStack"), "the scene holds an UndoStack");
    assert!(!scene.contains("const UNDO") && !scene.contains("undo: Vec<Change>"), "no cap or list of its own");
    let lib = fs::read_to_string(root.join("src/lib.rs")).unwrap();
    for name in ["Session", "UndoStack", "LibraryEvent", "MutationOutcome"] {
        assert!(lib.contains(name) && lib.contains("pub mod session;"), "src/lib.rs re-exports {name}");
    }
}

/// Step 8.5a, docs: the crate's own docs describe `Session`,
/// `UndoStack`, `pages_status`, `wiki::pieces` and serde, and name no
/// module that's gone (`migrate`, `used`).
#[test]
fn the_crate_docs_describe_the_session_and_name_no_removed_module() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lib = fs::read_to_string(root.join("src/lib.rs")).unwrap();
    let docs: String = lib.lines().filter(|l| l.starts_with("//!")).collect::<Vec<_>>().join("\n");
    for named in ["Session", "UndoStack", "pages_status", "wiki::pieces", "serde", "poll_changes", "[libraries]"] {
        assert!(docs.contains(named), "the crate docs name {named}");
    }
    for gone in ["`migrate`", "`used`"] {
        assert!(!docs.contains(gone), "the crate docs still name {gone}");
        let module = gone.trim_matches('`');
        assert!(!root.join(format!("src/{module}.rs")).exists(), "{module} came back");
    }
}

// ---- Step 8.6 (Phase 4): OSS hygiene and safe loopback defaults ----

/// Returns true if `haystack` (already ASCII-lowercased) contains `word`
/// bounded on both sides by non-ASCII-alphabetic characters (also treating
/// Rust string escapes `\n`, `\r`, `\t` immediately before `word` as a left
/// boundary, without matching unrelated words like `monotony` or `stony`).
fn contains_whole_word(haystack: &str, word: &str) -> bool {
    let bytes = haystack.as_bytes();
    let mut offset = 0;
    while let Some(pos) = haystack[offset..].find(word) {
        let start = offset + pos;
        let end = start + word.len();
        let escaped_break = start >= 2
            && bytes[start - 2] == b'\\'
            && matches!(bytes[start - 1], b'n' | b'r' | b't');
        let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphabetic() || escaped_break;
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphabetic();
        if left_ok && right_ok {
            return true;
        }
        offset = start + 1;
    }
    false
}

/// Audits the open-source source, crate, test, doc, example, fixture, theme,
/// script, and CI tree for zero personal references.
#[test]
fn oss_tree_contains_no_personal_references() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let dirs = [
        "src",
        "crates",
        "tests",
        "docs",
        "examples",
        "fixtures/explainers",
        "themes",
        ".github",
    ];
    let files = [
        "share/delve.desktop",
        "README.md",
        "GUIDE.md",
        "FORMAT.md",
        "CONTRIBUTING.md",
        "Cargo.toml",
        "bin/build",
        "bin/install",
        "bin/test",
    ];

    // Constructed with `concat!` so this audit file itself never triggers a
    // literal-text grep over the exported repository.
    let substrings: &[&str] = &[
        concat!("arrt", "-os"),
        concat!("mini", "server"),
        concat!("big", "bargain", "barn"),
        concat!("officer ", "gno", "mie"),
        concat!("gno", "mie"),
        concat!("development/", "music"),
        concat!("development/", "library"),
        concat!("omar", "chy"),
        concat!("delve.", "arrt", ".io"),
        concat!("arrt", ".io"),
        concat!("10.77", ".0."),
        concat!("75.134", "."),
        concat!("73ab", "ba22"),
        concat!("home/", "arrt"),
        concat!("mini", "-pc"),
        concat!("mini", "_pc"),
        concat!("back", "stock"),
        concat!("scripts/", "model-cost"),
    ];
    let whole_words: &[&str] = &[concat!("to", "ny"), concat!("to", "nys")];

    let mut targets = Vec::new();
    for rel in files {
        let p = root.join(rel);
        if p.is_file() {
            targets.push(p);
        }
    }
    // Every file of any kind under the folders that are there (an export
    // may lack one), through the shared walk (`source_tree`, which skips
    // `target/` and `.git/`), less the archive and the internal docs.
    let present: Vec<&str> = dirs.iter().copied().filter(|d| root.join(d).is_dir()).collect();
    for rel in crate::source_tree::files_in(root, &present) {
        let is_internal_doc = rel == "docs/oss-plan.md"
            || rel == "docs/plan.json"
            || rel == "docs/usability-audit-2026-12.md"
            || rel.strip_prefix("docs/").is_some_and(|n| !n.contains('/') && n.starts_with("brief-") && n.ends_with(".md"));
        if rel.starts_with("docs/archive/") || is_internal_doc {
            continue;
        }
        targets.push(root.join(rel));
    }
    targets.sort();

    let mut hits = Vec::new();
    for path in &targets {
        let Ok(bytes) = fs::read(path) else { continue };
        let Ok(text) = std::str::from_utf8(&bytes) else { continue };
        let rel = path.strip_prefix(root).unwrap_or(path);
        for (idx, line) in text.lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            let mut matched = None;
            for pat in substrings {
                if lower.contains(pat) {
                    matched = Some(*pat);
                    break;
                }
            }
            if matched.is_none() {
                for word in whole_words {
                    if contains_whole_word(&lower, word) {
                        matched = Some(*word);
                        break;
                    }
                }
            }
            if let Some(pat) = matched {
                hits.push(format!("{}:{} [{}]: {}", rel.display(), idx + 1, pat, line.trim()));
            }
        }
    }

    assert!(
        hits.is_empty(),
        "found {} personal reference(s) in the OSS tree:\n{}",
        hits.len(),
        hits.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[cfg(feature = "serve")]
#[test]
fn serve_cli_defaults_to_loopback_listen_address() {
    assert_eq!(crate::serve::cli::resolved_listen(&[]), Ok("127.0.0.1:8790".to_string()));
}

/// Step 7.5g: the phone's "Link it here" reads `aka:` names too, and its
/// add refuses one already linked under another name.
#[test]
fn the_phone_matches_an_aka_name() {
    let dir = crate::testdir::TestDir::new("api-aka");
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/p.md"), "---\ntitle: Edward Bernays\naka: Eddie Bernays, Bernays\nkind: person\n---\n").unwrap();
    fs::write(dir.join("pages/centre.md"), "---\ntitle: Public relations\n---\n").unwrap();
    fs::write(dir.join("pages/linked.md"), "---\ntitle: Spin\nchildren:\n  - p\n---\n").unwrap();
    let mut library = Library::open(&dir);
    assert_eq!(library.likely_same("centre", "Eddie Bernays").map(|f| f.id).as_deref(), Some("p"));
    assert_eq!(library.add_under("linked", "Eddie Bernays").map(|(id, _)| id), Err("\"Edward Bernays\" is already a child here".to_string()));
    assert!(!dir.join("pages/eddie-bernays.md").exists());
}
