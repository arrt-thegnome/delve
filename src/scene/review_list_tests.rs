//! The review list's live preview (the map follows ↑↓), its RUN grouping
//! (G), the OLDER RUNS fold (Space), and ⇧Enter / ⇧Delete keeping or
//! putting back a run's set. One assertion per case.

use super::*;
use delve_render::shared_gpu::test_gpu as gpu;
use winit::keyboard::{Key, NamedKey};

const DAY: u64 = 86_400;

fn page(front: &str) -> String {
    format!("---\n{front}\n---\nText.\n")
}

fn alpha() -> String {
    page("title: Alpha\nkind: claim\nfrom: agent\nlabel: agent: DOCUMENTED\nparents:\n  - topic")
}
fn bravo() -> String {
    page("title: Bravo\nkind: hunch\nfrom: agent\nparents:\n  - topic")
}
fn charlie(label: bool) -> String {
    page(&format!("title: Charlie\nkind: claim\n{}parents:\n  - topic", if label { "label: agent: DISPUTED\n" } else { "" }))
}
fn delta(label: bool) -> String {
    page(&format!("title: Delta\nkind: claim\nparents:\n  - topic\njumps:\n  - charlie{}", if label { " | agent: FALSE" } else { "" }))
}
fn echo(mark: bool) -> String {
    page(&format!("title: Echo\nkind: hunch\n{}parents:\n  - topic", if mark { "merge: agent: sib\n" } else { "" }))
}
fn foxtrot() -> String {
    page("title: Foxtrot\nkind: claim\nfrom: agent\nlabel: agent: FALSE\nparents:\n  - topic")
}
fn golf() -> String {
    page("title: Golf\nkind: claim\nlabel: agent: DISPUTED\nparents:\n  - topic")
}
fn hotel(label: Option<&str>) -> String {
    page(&format!("title: Hotel\nkind: claim\n{}parents:\n  - topic", label.map(|l| format!("label: agent: {l}\n")).unwrap_or_default()))
}

/// A finished run in the scene's agents folder, as `delve` leaves it:
/// its request, a copy of each file before (or `.new`) and after, the
/// written log and its exit.
fn run(dir: &Path, name: &str, started: u64, meta: serde_json::Value, files: &[(&str, Option<String>, String)]) {
    let folder = dir.join("agents").join(name);
    std::fs::create_dir_all(folder.join("before")).unwrap();
    std::fs::create_dir_all(folder.join("after")).unwrap();
    let mut log = String::new();
    for (id, before, after) in files {
        match before {
            Some(text) => std::fs::write(folder.join(format!("before/{id}.md")), text).unwrap(),
            None => std::fs::write(folder.join(format!("before/{id}.md.new")), "").unwrap(),
        }
        std::fs::write(folder.join(format!("after/{id}.md")), after).unwrap();
        if before.is_none() {
            log.push_str(&format!("added\t{id}\n"));
        }
        log.push_str(&format!("wrote\t{}\n", dir.join(format!("pages/{id}.md")).display()));
    }
    std::fs::write(folder.join("written.log"), log).unwrap();
    let mut meta = meta;
    meta["research"] = serde_json::json!(dir);
    meta["started"] = serde_json::json!(started);
    meta["focus"] = serde_json::json!("topic");
    meta["focus_title"] = serde_json::json!("Topic");
    std::fs::write(folder.join("request.json"), meta.to_string()).unwrap();
    std::fs::write(folder.join("exit"), "0").unwrap();
}

/// The question each made-up run asked.
const NEW_Q: &str = "Expand Topic";
const MID_Q: &str = "Why does Charlie matter?";
const OLD_Q: &str = "An older look at Foxtrot";

/// Three runs and a label no run set, on `caps::test_scene`'s library:
/// NEW (a day old) made Alpha (its label waits) and Bravo (waits for
/// Keep) and relabelled Hotel; MID (13 days) labelled Charlie and Delta's
/// jump to Charlie and marked Echo to merge into Sibling; OLD (15 days)
/// made Foxtrot and first labelled Hotel. Golf's label is no run's.
pub(crate) fn runs_scene(name: &str) -> (Scene, delve::testdir::TestDir) {
    let (mut scene, dir) = super::caps::test_scene(&format!("sets-{name}"), 1440.0, 900.0);
    let pages = [("alpha", alpha()), ("bravo", bravo()), ("charlie", charlie(true)), ("delta", delta(true)), ("echo", echo(true)), ("foxtrot", foxtrot()), ("golf", golf()), ("hotel", hotel(Some("DOCUMENTED")))];
    for (id, text) in &pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    let now = crate::clock::wall();
    run(&dir, "100", now - 15 * DAY, serde_json::json!({ "request": OLD_Q }), &[("foxtrot", None, foxtrot()), ("hotel", Some(hotel(None)), hotel(Some("DISPUTED")))]);
    run(&dir, "200", now - 13 * DAY, serde_json::json!({ "request": MID_Q, "question": MID_Q, "mode": "ask" }), &[("charlie", Some(charlie(false)), charlie(true)), ("delta", Some(delta(false)), delta(true)), ("echo", Some(echo(false)), echo(true))]);
    run(&dir, "300", now - DAY, serde_json::json!({ "request": NEW_Q, "mode": "expand" }), &[("alpha", None, alpha()), ("bravo", None, bravo()), ("hotel", Some(hotel(Some("DISPUTED"))), hotel(Some("DOCUMENTED")))]);
    scene.reload();
    (scene, dir)
}

fn press(scene: &mut Scene, key: Key, shift: bool) {
    scene.find_key(&key, None, false, shift, false, Instant::now(), &|| None);
}
fn down(scene: &mut Scene) {
    press(scene, Key::Named(NamedKey::ArrowDown), false);
}
fn letter(scene: &mut Scene, c: &str) {
    press(scene, Key::Character(c.into()), false);
}
fn said(scene: &Scene) -> String {
    scene.said_text().unwrap_or_default().to_string()
}
fn pages_of(scene: &Scene) -> Vec<String> {
    scene.review_rows().iter().map(|r| r.page.clone()).collect()
}
fn at(scene: &Scene, page: &str) -> usize {
    pages_of(scene).iter().position(|p| p == page).unwrap_or_else(|| panic!("no row for {page} in {:?}", pages_of(scene)))
}
/// Chooses the row for `page` by arrows, as the user would: up to the
/// top, then down to it.
fn walk_to(scene: &mut Scene, page: &str) {
    for _ in 0..40 {
        if scene.review_chosen().is_some_and(|r| r.page == page) {
            return;
        }
        press(scene, Key::Named(NamedKey::ArrowUp), false);
    }
    for _ in 0..40 {
        if scene.review_chosen().is_some_and(|r| r.page == page) {
            return;
        }
        down(scene);
    }
    panic!("↓ never reached {page}: {:?}", pages_of(scene));
}
/// Every page file, for "byte for byte".
fn files(dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir.join("pages")).unwrap().map(|e| e.unwrap().path()).map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap())).collect();
    out.sort();
    out
}

// ---- 1. the map follows ↑↓ ----

#[test]
fn the_map_follows_the_chosen_row_and_the_list_stays_open() {
    let (mut scene, _dir) = runs_scene("follow");
    scene.start_review();
    let first = scene.review_rows()[0].page.clone();
    // The first row's page may already be the centre; ↓ goes to the second.
    down(&mut scene);
    let row = scene.review_chosen().expect("a row");
    assert_eq!(scene.focus, row.page, "↓ onto a row makes its page the map's focus");
    assert!(scene.find.as_ref().is_some_and(|f| f.mode == Mode::Review), "the list stays open");
    assert_ne!(row.page, first, "↓ moved");
}

#[test]
fn a_link_row_selects_its_other_end_and_a_merge_row_its_drop() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = runs_scene("follow-link");
    scene.start_review();
    // Delta → Charlie: Delta in the centre, Charlie selected. (It may be
    // the first row, chosen as the list opens: ↓ then ↑ lands on it by key.)
    down(&mut scene);
    press(&mut scene, Key::Named(NamedKey::ArrowUp), false);
    for _ in 0..40 {
        if scene.review_chosen().is_some_and(|r| r.page == "delta" && r.other.as_deref() == Some("charlie")) {
            break;
        }
        down(&mut scene);
    }
    assert_eq!(scene.focus, "delta");
    assert_eq!(scene.selected_id(scene.selection).as_deref(), Some("charlie"), "the link's other end is selected");
    // Echo → Sibling, merge: Echo (DROP) in the centre, the pane still says what merging does.
    walk_to(&mut scene, "echo");
    assert!(scene.review_chosen().is_some_and(|r| r.merge));
    assert_eq!(scene.focus, "echo", "a merge row focuses its DROP page");
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("MERGE · WHAT HAPPENS"), "the side pane's merge strip is unchanged");
}

#[test]
fn only_the_first_move_is_remembered_and_esc_leaves_the_map() {
    let (mut scene, _dir) = runs_scene("follow-back");
    let now = Instant::now();
    scene.go("sib", now, true);
    scene.start_review();
    down(&mut scene);
    down(&mut scene);
    down(&mut scene);
    let last = scene.review_chosen().expect("a row").page;
    assert_eq!(scene.focus, last);
    // Esc closes the list; the map stays on the last chosen row's page.
    press(&mut scene, Key::Named(NamedKey::Escape), false);
    assert!(scene.find.is_none(), "Esc closes the list");
    assert_eq!(scene.focus, last, "Esc leaves the map where it is");
    // One Back returns to the page the list opened on.
    scene.back(now);
    assert_eq!(scene.focus, "sib", "one Back returns to where the list opened");
}

#[test]
fn enter_and_delete_still_act_and_the_map_follows_the_next_row() {
    let (mut scene, dir) = runs_scene("follow-act");
    scene.start_review();
    walk_to(&mut scene, "golf");
    press(&mut scene, Key::Named(NamedKey::Enter), false);
    assert!(std::fs::read_to_string(dir.join("pages/golf.md")).unwrap().contains("label: DISPUTED"), "Enter confirmed the chosen row");
    let next = scene.review_chosen().expect("a row after").page;
    assert_eq!(scene.focus, next, "the map follows the row that became chosen");
    walk_to(&mut scene, "charlie");
    press(&mut scene, Key::Named(NamedKey::Delete), false);
    assert!(!std::fs::read_to_string(dir.join("pages/charlie.md")).unwrap().contains("DISPUTED"), "Delete took the label away");
    let next = scene.review_chosen().expect("a row after").page;
    assert_eq!(scene.focus, next, "the map follows the row that became chosen");
}

// ---- 2. G toggles RISK / RUN ----

#[test]
fn g_groups_the_rows_by_run_newest_first() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = runs_scene("by-run");
    scene.start_review();
    let risk = pages_of(&scene);
    letter(&mut scene, "g");
    let rows = pages_of(&scene);
    // NEW's rows (Alpha, Bravo and Hotel, which NEW relabelled after OLD), then MID's, then Golf.
    let new: Vec<usize> = ["alpha", "bravo", "hotel"].iter().map(|p| at(&scene, p)).collect();
    let mid: Vec<usize> = ["charlie", "delta", "echo"].iter().map(|p| at(&scene, p)).collect();
    assert!(new.iter().all(|n| mid.iter().all(|m| n < m)), "the newest run first: {rows:?}");
    assert!(mid.iter().all(|m| *m < at(&scene, "golf")), "NOT FROM A RUN after every run: {rows:?}");
    assert_eq!(rows.last().map(String::as_str), Some("golf"), "{rows:?}");
    // Inside a run, today's risk order.
    let risk_at = |p: &str| risk.iter().position(|r| r == p).unwrap();
    let mut by_risk = ["alpha", "bravo", "hotel"];
    by_risk.sort_by_key(|p| risk_at(p));
    let mut by_run = ["alpha", "bravo", "hotel"];
    by_run.sort_by_key(|p| at(&scene, p));
    assert_eq!(by_run, by_risk, "inside a run, rows keep the risk order");
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew(&format!("{MID_Q} · 3")), "a run's heading: its question and count");
    assert!(scene.drew(&format!("{NEW_Q} · 3")));
    assert!(scene.drew("NOT FROM A RUN · 1"));
    assert!(!scene.drew("THE REST"), "RUN draws no risk headings");
    // G again: RISK, as today.
    letter(&mut scene, "g");
    assert_eq!(pages_of(&scene), risk, "G again returns to RISK");
    scene.frame(&gpu, Instant::now());
    assert!(!scene.drew("NOT FROM A RUN"), "RISK draws no run headings");
}

#[test]
fn the_list_opens_in_risk_every_time() {
    let (mut scene, _dir) = runs_scene("opens-risk");
    let now = Instant::now();
    scene.start_review();
    let risk = pages_of(&scene);
    letter(&mut scene, "g");
    assert_ne!(pages_of(&scene), risk, "RUN orders differently on this library");
    press(&mut scene, Key::Named(NamedKey::Escape), false);
    scene.toggle_box(Mode::Review);
    assert_eq!(pages_of(&scene), risk, "Ctrl+R opens in RISK");
    letter(&mut scene, "g");
    scene.close_find();
    scene.apply_deep_link(&delve::deeplink::DeepLink::Review { pages: Vec::new(), library: None }, now);
    assert_eq!(pages_of(&scene), risk, "delve://review opens in RISK");
}

#[test]
fn a_focused_queue_keeps_its_filter_in_run() {
    let (mut scene, _dir) = runs_scene("focused");
    scene.start_review_filtered(vec!["charlie".into(), "golf".into()]);
    letter(&mut scene, "g");
    let rows = scene.review_rows();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|r| ["charlie", "golf"].contains(&r.page.as_str()) || r.other.as_deref() == Some("charlie")), "{rows:?}");
}

#[test]
fn a_row_goes_to_the_newest_run_that_set_it() {
    let (mut scene, _dir) = runs_scene("newest-wins");
    scene.start_review();
    letter(&mut scene, "g");
    // Hotel: OLD set DISPUTED, NEW set DOCUMENTED. It sits with NEW's rows, before MID's.
    assert!(at(&scene, "hotel") < at(&scene, "charlie"), "{:?}", pages_of(&scene));
}

// ---- 3. older runs fold ----

#[test]
fn older_runs_fold_and_space_opens_them() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir) = runs_scene("older");
    scene.start_review();
    letter(&mut scene, "g");
    // 15 days: folded away; 13 days: not.
    assert!(!pages_of(&scene).contains(&"foxtrot".to_string()), "a run 15 days old is folded: {:?}", pages_of(&scene));
    assert!(pages_of(&scene).contains(&"charlie".to_string()), "a run 13 days old is not folded");
    scene.frame(&gpu, Instant::now());
    assert!(scene.drew("OLDER RUNS · 1"), "OLDER RUNS with its row count");
    // ↓ never lands on a folded run's row; it reaches the OLDER RUNS heading.
    let mut on_head = false;
    for _ in 0..20 {
        down(&mut scene);
        assert_ne!(scene.review_chosen().map(|r| r.page).as_deref(), Some("foxtrot"));
        if scene.review_chosen().is_none() {
            on_head = true;
            break;
        }
    }
    assert!(on_head, "↓ reaches the OLDER RUNS heading");
    press(&mut scene, Key::Character(" ".into()), false);
    assert!(pages_of(&scene).contains(&"foxtrot".to_string()), "Space opens OLDER RUNS");
    assert!(at(&scene, "foxtrot") < at(&scene, "golf"), "older runs before NOT FROM A RUN");
    press(&mut scene, Key::Character(" ".into()), false);
    assert!(!pages_of(&scene).contains(&"foxtrot".to_string()), "Space again folds it");
}

// ---- 4. ⇧Enter keeps a run's set ----

#[test]
fn shift_enter_keeps_the_runs_set_and_one_undo_puts_it_back() {
    let (mut scene, dir) = runs_scene("keep-set");
    let before = files(&dir);
    scene.start_review();
    letter(&mut scene, "g");
    walk_to(&mut scene, "alpha");
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    let text = |id: &str| std::fs::read_to_string(dir.join(format!("pages/{id}.md"))).unwrap();
    assert!(!text("alpha").contains("agent:") && !text("alpha").contains("from: agent"), "{}", text("alpha"));
    assert!(!text("bravo").contains("from: agent"), "the page it made is kept");
    assert!(text("hotel").contains("label: DOCUMENTED"), "{}", text("hotel"));
    assert!(text("charlie").contains("agent: DISPUTED"), "another run's rows are left alone");
    let rows = pages_of(&scene);
    assert!(!rows.iter().any(|p| ["alpha", "bravo", "hotel"].contains(&p.as_str())), "the run's rows leave the list: {rows:?}");
    assert!(said(&scene).starts_with("Kept"), "Just changed says what was kept: {}", said(&scene));
    assert!(scene.find.as_ref().is_some_and(|f| f.mode == Mode::Review), "the list stays open");
    assert!(scene.review_chosen().is_some(), "the chosen row is a real row");
    // One Ctrl+Z: every file back byte for byte, and the rows return.
    scene.find_key(&Key::Character("z".into()), None, true, false, false, Instant::now(), &|| None);
    assert_eq!(files(&dir), before, "one undo puts every file back");
    assert!(pages_of(&scene).contains(&"alpha".to_string()), "the rows return");
}

#[test]
fn shift_enter_refuses_in_risk_and_on_a_row_from_no_run() {
    let (mut scene, dir) = runs_scene("keep-refuse");
    let before = files(&dir);
    scene.start_review();
    walk_to(&mut scene, "alpha");
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    assert_eq!(files(&dir), before, "RISK: nothing written");
    assert!(said(&scene).contains("G"), "RISK says G groups by run first: {}", said(&scene));
    letter(&mut scene, "g");
    walk_to(&mut scene, "golf");
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    assert_eq!(files(&dir), before, "NOT FROM A RUN: nothing written");
    assert!(said(&scene).contains("run"), "says so in words: {}", said(&scene));
}

// ---- 5. ⇧Delete puts the run back, asked twice ----

#[test]
fn shift_delete_asks_then_puts_the_run_back_and_one_undo_returns_it() {
    let (mut scene, dir) = runs_scene("put-back-set");
    let before = files(&dir);
    scene.start_review();
    letter(&mut scene, "g");
    walk_to(&mut scene, "bravo");
    assert_eq!(scene.focus, "bravo", "the map stands on a page the run made");
    press(&mut scene, Key::Named(NamedKey::Delete), true);
    assert_eq!(files(&dir), before, "the first ⇧Delete writes nothing");
    assert!(said(&scene).contains(&format!("⇧Delete again puts back 2 pages and 2 labels from {NEW_Q}")), "{}", said(&scene));
    press(&mut scene, Key::Named(NamedKey::Delete), true);
    assert!(!dir.join("pages/bravo.md").exists() && dir.join("archives/bravo.md").exists(), "a page it made goes to the archive");
    assert!(std::fs::read_to_string(dir.join("pages/hotel.md")).unwrap().contains("agent: DISPUTED"), "Hotel back as before the run");
    assert_ne!(scene.focus, "bravo", "the map moves off a page put back");
    assert!(!pages_of(&scene).iter().any(|p| ["alpha", "bravo"].contains(&p.as_str())));
    scene.find_key(&Key::Character("z".into()), None, true, false, false, Instant::now(), &|| None);
    assert_eq!(files(&dir), before, "one undo puts it all back");
}

#[test]
fn any_other_key_calls_the_ask_off_and_risk_refuses() {
    let (mut scene, dir) = runs_scene("put-back-cancel");
    let before = files(&dir);
    scene.start_review();
    walk_to(&mut scene, "alpha");
    press(&mut scene, Key::Named(NamedKey::Delete), true);
    assert_eq!(files(&dir), before, "RISK: nothing written");
    assert!(said(&scene).contains("G"), "RISK says G groups by run first: {}", said(&scene));
    letter(&mut scene, "g");
    walk_to(&mut scene, "alpha");
    press(&mut scene, Key::Named(NamedKey::Delete), true);
    down(&mut scene);
    press(&mut scene, Key::Named(NamedKey::ArrowUp), false);
    walk_to(&mut scene, "alpha");
    press(&mut scene, Key::Named(NamedKey::Delete), true);
    assert_eq!(files(&dir), before, "another key between the presses called it off: this press only asks");
}

// ---- the hint line and the docs ----

#[test]
fn the_hints_name_g_and_in_run_the_sets_keys() {
    let (mut scene, _dir) = runs_scene("hints");
    scene.start_review();
    let (_, risk) = scene.find_hints().unwrap();
    assert!(risk.contains("G by run"), "{risk}");
    letter(&mut scene, "g");
    // (The bar draws Shift+ as ⇧: `bar::face`.)
    let run = scene.find_hints().unwrap().1.replace("Shift+", "⇧");
    assert!(run.contains("⇧Enter keeps the run") && run.contains("⇧Del puts it back"), "{run}");
}

#[test]
fn the_docs_name_the_new_keys() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let views = std::fs::read_to_string(root.join("docs/reference/ui-and-views.md")).unwrap();
    let start = views.find("The review list").expect("its section");
    let section = &views[start..];
    let section = &section[..section[1..].find("\n## ").map_or(section.len(), |n| n + 1)];
    for words in ["↑↓", "G", "OLDER RUNS", "⇧Enter", "⇧Delete"] {
        assert!(section.contains(words), "ui-and-views.md's review list names {words}");
    }
    assert!(!views.contains("There's no keep-all here"), "the old sentence goes");
    // (The guide writes headings in lowercase: its label check flags capitals.)
    let guide = std::fs::read_to_string(root.join("GUIDE.md")).unwrap().to_lowercase();
    for words in ["older runs", "`g`", "`space`", "⇧enter", "⇧delete"] {
        assert!(guide.contains(words), "GUIDE.md names {words}");
    }
}

// ---- every new row seen whole, the longest text ----

/// Ten one-page runs (an hour apart, the newest with a 300-character
/// question), more than fit at 560x480.
fn many_runs_scene(name: &str) -> (Scene, delve::testdir::TestDir, String) {
    let (mut scene, dir) = super::caps::test_scene(&format!("sets-{name}"), 560.0, 480.0);
    let long: String = "Why does this question run on and on ".repeat(9).chars().take(300).collect();
    let now = crate::clock::wall();
    for n in 0..10u64 {
        let id = format!("made-{n}");
        let text = page(&format!("title: Made {n}\nkind: claim\nfrom: agent\nlabel: agent: DOCUMENTED\nparents:\n  - topic"));
        std::fs::write(dir.join(format!("pages/{id}.md")), &text).unwrap();
        let question = if n == 9 { long.clone() } else { format!("Run number {n}") };
        run(&dir, &format!("{}", 100 + n), now - (10 - n) * 3600, serde_json::json!({ "request": question, "mode": "expand" }), &[(&id, None, text)]);
    }
    scene.reload();
    (scene, dir, long)
}

#[test]
fn the_last_runs_last_row_shows_whole_at_560() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir, _) = many_runs_scene("last-row");
    scene.start_review();
    letter(&mut scene, "g");
    let last = scene.review_rows().last().expect("rows").page.clone();
    walk_to(&mut scene, &last);
    scene.frame(&gpu, Instant::now());
    let b = scene.find_box.expect("drawn");
    let (r, _) = scene.found.iter().find(|(_, id)| *id == last).expect("the last row's hit rect is drawn");
    assert!(r.y >= b.y && r.bottom() <= b.bottom(), "inside the box: {r:?} in {b:?}");
    assert!(r.bottom() <= scene.layout.panel.y, "above the machine panel: {r:?}");
}

#[test]
fn a_300_character_question_is_cut_with_an_ellipsis() {
    let Some(gpu) = gpu() else { return };
    let (mut scene, _dir, long) = many_runs_scene("long-question");
    scene.start_review();
    letter(&mut scene, "g");
    // G keeps the chosen row (Made 0, the oldest run's); its newest run is at the top.
    walk_to(&mut scene, "made-9");
    scene.frame(&gpu, Instant::now());
    assert!(!scene.drew(&long), "never drawn whole");
    assert!(scene.drew(&long[..20]), "its heading drawn: {:?}", scene.made);
    let head = scene.made.iter().find(|m| m.starts_with(&long[..20])).unwrap();
    // Cut with "…", and its count kept whole after it.
    assert!(head.ends_with("… · 1"), "cut with …, count kept: {head}");
}

// ---- review round 1 (Dec 8 2026): the reviewer's CHANGES ----

/// Golf before and after a run labels it.
fn golf_plain() -> String {
    page("title: Golf\nkind: claim\nparents:\n  - topic")
}
/// India, with an agent's DOCUMENTED on an exposure link to Alpha: a held
/// mark, which no confirm can clear.
fn india() -> String {
    page("title: India\nkind: claim\nparents:\n  - topic\nchildren:\n  - alpha | influence | exposure | agent: DOCUMENTED")
}

/// A `/` agent run (no mode: a free request, OLD's kind) has no KEEP ALL or
/// PUT BACK ALL on its card, so ⇧Enter and ⇧Delete refuse it in words.
#[test]
fn shift_enter_and_shift_delete_refuse_a_slash_run() {
    let (mut scene, dir) = runs_scene("slash-run");
    let before = files(&dir);
    scene.start_review();
    letter(&mut scene, "g");
    walk_to_older(&mut scene);
    press(&mut scene, Key::Character(" ".into()), false);
    walk_to(&mut scene, "foxtrot");
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    assert_eq!(files(&dir), before, "⇧Enter on a / run wrote nothing");
    assert!(said(&scene).contains('/'), "says a / run has no keep all: {}", said(&scene));
    press(&mut scene, Key::Named(NamedKey::Delete), true);
    press(&mut scene, Key::Named(NamedKey::Delete), true);
    assert_eq!(files(&dir), before, "⇧Delete twice on a / run wrote nothing");
    assert!(said(&scene).contains('/'), "says a / run has no put back all: {}", said(&scene));
}

/// ↓ to the OLDER RUNS heading, as the user would.
fn walk_to_older(scene: &mut Scene) {
    for _ in 0..40 {
        if scene.review.on_older {
            return;
        }
        down(scene);
    }
    panic!("↓ never reached OLDER RUNS");
}

/// A run that ends while the list is open in RUN: its rows go under it
/// once the library reloads, not under NOT FROM A RUN.
#[test]
fn a_run_that_ends_while_the_list_is_open_claims_its_rows() {
    let (mut scene, dir) = runs_scene("stale-runs");
    scene.start_review();
    letter(&mut scene, "g");
    // Run 400 (an Expand, an hour old) labels Golf, written while the list is open.
    run(&dir, "400", crate::clock::wall() - 3600, serde_json::json!({ "request": "Expand Golf", "mode": "expand" }), &[("golf", Some(golf_plain()), golf())]);
    std::fs::write(dir.join("pages/golf.md"), golf()).unwrap();
    scene.reload();
    walk_to(&mut scene, "golf");
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    let text = std::fs::read_to_string(dir.join("pages/golf.md")).unwrap();
    assert!(!text.contains("agent:"), "⇧Enter kept run 400's set, so Golf's row was under it: {text} / {}", said(&scene));
}

// ---- review round 2 (Dec 8 2026, the merge review) ----

/// A run still at work when G read it (an open outside run: no `exit`)
/// that ends while the list is open: ⇧Enter reads it fresh, so it keeps the
/// set instead of saying it's still running. Its last page write comes
/// before its `exit`, so no reload marks the end.
#[test]
fn a_run_that_finishes_while_the_list_is_open_can_be_kept() {
    let (mut scene, dir) = runs_scene("finishes-open");
    run(&dir, "400", crate::clock::wall() - 3600, serde_json::json!({ "request": "Expand Golf", "mode": "expand" }), &[("golf", Some(golf_plain()), golf())]);
    let folder = dir.join("agents").join("400");
    std::fs::remove_file(folder.join("exit")).unwrap();
    std::fs::write(folder.join(crate::agents::OUTSIDE), "").unwrap();
    std::fs::write(dir.join("pages/golf.md"), golf()).unwrap();
    scene.reload();
    scene.start_review();
    letter(&mut scene, "g");
    walk_to(&mut scene, "golf");
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    assert_eq!(std::fs::read_to_string(dir.join("pages/golf.md")).unwrap(), golf(), "still running: nothing kept");
    // It ends: `exit` is written, and nothing in the library changes.
    std::fs::write(folder.join("exit"), "0").unwrap();
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    let text = std::fs::read_to_string(dir.join("pages/golf.md")).unwrap();
    assert!(!text.contains("agent:"), "⇧Enter kept the finished run's set: {text} / {}", said(&scene));
}

/// The top line's count in RUN is the whole list's, as in RISK: folded
/// older runs' rows still count (one value, one source).
#[test]
fn the_run_tag_counts_the_whole_list_with_older_runs_folded() {
    let (mut scene, _dir) = runs_scene("run-count");
    scene.start_review();
    let whole = crate::review::count_words(&scene.review_rows(), "  ·  ");
    letter(&mut scene, "g");
    assert!(!pages_of(&scene).contains(&"foxtrot".to_string()), "OLD is folded");
    let tag = scene.review_run_tag(100_000.0);
    assert!(tag.contains(&whole), "RUN's count is the whole list's ({whole}): {tag}");
}

/// After ⇧Delete twice puts back the run whose page the map stood on,
/// one Back still returns to the page the list opened on.
#[test]
fn after_a_put_back_one_back_returns_to_where_the_list_opened() {
    let (mut scene, _dir) = runs_scene("put-back-history");
    let opened_on = scene.focus.clone();
    scene.start_review();
    letter(&mut scene, "g");
    walk_to(&mut scene, "bravo");
    press(&mut scene, Key::Named(NamedKey::Delete), true);
    press(&mut scene, Key::Named(NamedKey::Delete), true);
    assert!(!scene.graph.thoughts.contains_key("bravo"), "the run was put back");
    press(&mut scene, Key::Named(NamedKey::Escape), false);
    scene.back(Instant::now());
    assert_eq!(scene.focus, opened_on, "one Back returns to where the list opened");
}

// ---- review round 2, Gemini's extras (Dec 8 2026) ----

/// ↓ from a merge row onto OLDER RUNS: the side pane stops showing that
/// merge (one source for the chosen row: `review_chosen`).
#[test]
fn the_side_pane_drops_the_merge_once_older_runs_is_chosen() {
    let (mut scene, _dir) = runs_scene("merge-older");
    scene.start_review();
    letter(&mut scene, "g");
    walk_to(&mut scene, "echo");
    assert!(scene.merge_shown().is_some(), "on Echo's merge row the side pane shows it");
    down(&mut scene);
    assert!(scene.review.on_older, "↓ reached OLDER RUNS");
    assert!(scene.merge_shown().is_none(), "the merge is no longer shown");
}

/// When every unfolded row has left, OLDER RUNS is the chosen line, so its
/// hint shows and Space opens it.
#[test]
fn when_only_older_runs_are_left_its_heading_is_chosen() {
    let (mut scene, _dir) = runs_scene("only-older");
    scene.start_review();
    letter(&mut scene, "g");
    walk_to(&mut scene, "golf");
    press(&mut scene, Key::Named(NamedKey::Enter), false);
    walk_to(&mut scene, "echo");
    press(&mut scene, Key::Named(NamedKey::Delete), false);
    walk_to(&mut scene, "alpha");
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    walk_to(&mut scene, "charlie");
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    assert!(pages_of(&scene).is_empty(), "only folded rows are left: {:?}", pages_of(&scene));
    assert!(scene.review.on_older, "OLDER RUNS is chosen");
    press(&mut scene, Key::Character(" ".into()), false);
    assert!(pages_of(&scene).contains(&"foxtrot".to_string()), "Space opens it");
}

/// A heading that goes (Ctrl+Z, a reload) while it's chosen: a real row is
/// chosen again.
#[test]
fn when_older_runs_goes_a_real_row_is_chosen() {
    let (mut scene, dir) = runs_scene("older-goes");
    scene.start_review();
    letter(&mut scene, "g");
    walk_to_older(&mut scene);
    // Foxtrot's label is confirmed outside the list: OLDER RUNS has no rows.
    std::fs::write(dir.join("pages/foxtrot.md"), page("title: Foxtrot\nkind: claim\nlabel: FALSE\nparents:\n  - topic")).unwrap();
    scene.reload();
    // The next frame, no key pressed.
    let Some(gpu) = gpu() else { return };
    scene.frame(&gpu, Instant::now());
    assert!(!scene.review.on_older, "no OLDER RUNS heading to stand on");
    assert!(scene.review_chosen().is_some(), "a real row is chosen");
}

/// A link labelled by an older run in one end's file and by a newer run in
/// the other's goes to the newer run, whichever end the row names.
#[test]
fn a_link_row_goes_to_the_newest_run_from_either_end() {
    use crate::agents::{Record, RunLabel, RunMode};
    let record = |run: &str, page: &str, other: &str| Record {
        run: run.into(),
        mode: RunMode::Expand,
        model: None,
        request: run.into(),
        focus: String::new(),
        focus_title: String::new(),
        started: 0,
        ended: None,
        running: false,
        pages: Vec::new(),
        changed: Vec::new(),
        labels: vec![RunLabel { page: page.into(), other: Some(other.into()), label: Label::Disputed, waiting: true }],
        links: Vec::new(),
        files: Vec::new(),
    };
    // Newest first: run 0 wrote it in Charlie's file, run 1 in Delta's.
    let records = vec![record("new", "charlie", "delta"), record("old", "delta", "charlie")];
    let index = crate::scene::review_list::review_sets::RunIndex::of(&records);
    let row = crate::review::ReviewRow { page: "delta".into(), other: Some("charlie".into()), label: Label::Disputed, model: None, merge: false, keep: false, group: crate::review::Group::Disputed };
    assert_eq!(crate::scene::review_list::review_sets::runs_of(&[row], &index), [Some(0)], "the newest run claims it");
}

/// A one-row list with the map elsewhere: ↓ still shows the row.
#[test]
fn a_one_row_list_follows_on_the_first_arrow() {
    let (mut scene, _dir) = runs_scene("one-row");
    scene.start_review_filtered(vec!["golf".into()]);
    assert_eq!(pages_of(&scene), ["golf"]);
    assert_ne!(scene.focus, "golf");
    down(&mut scene);
    assert_eq!(scene.focus, "golf", "↓ previews the only row");
}

/// A click on a row after ↓ stopped on the OLDER RUNS heading goes to
/// that row (the heading no longer chosen).
#[test]
fn a_click_on_a_row_after_the_older_heading_goes_there() {
    let (mut scene, _dir) = runs_scene("click-after-older");
    scene.start_review();
    letter(&mut scene, "g");
    walk_to_older(&mut scene);
    let golf = at(&scene, "golf");
    if let Some(find) = scene.find.as_mut() {
        find.chosen = golf;
    }
    scene.find_choose(Instant::now());
    assert_eq!(scene.focus, "golf", "the click went to Golf");
    assert!(!scene.review.on_older, "the heading is no longer chosen");
}

/// ⇧Enter keeps a run's set, but a held mark (an agent's DOCUMENTED on an
/// exposure link) stays on the list, as the card's KEEP ALL leaves it.
#[test]
fn shift_enter_leaves_a_held_mark_on_the_list() {
    let (mut scene, dir) = runs_scene("held-mark");
    std::fs::write(dir.join("pages/golf.md"), golf()).unwrap();
    run(&dir, "350", crate::clock::wall() - 3600, serde_json::json!({ "request": "Expand India", "mode": "expand" }), &[("golf", Some(golf_plain()), golf()), ("india", None, india())]);
    std::fs::write(dir.join("pages/india.md"), india()).unwrap();
    scene.reload();
    scene.start_review();
    letter(&mut scene, "g");
    walk_to(&mut scene, "golf");
    press(&mut scene, Key::Named(NamedKey::Enter), true);
    let golf_text = std::fs::read_to_string(dir.join("pages/golf.md")).unwrap();
    assert!(!golf_text.contains("agent:"), "the run's label was kept: {golf_text}");
    assert!(std::fs::read_to_string(dir.join("pages/india.md")).unwrap().contains("agent: DOCUMENTED"), "the held mark is written as it was");
    let held = scene.review_rows().iter().any(|r| (r.page == "india" && r.other.as_deref() == Some("alpha")) || (r.page == "alpha" && r.other.as_deref() == Some("india")));
    assert!(held, "the held mark's row is still listed: {:?}", pages_of(&scene));
}

// ---- polish 5f review (Dec 9 2026): the app's own writes keep page mode ----

/// `act` in the review list (RUN) on `on`, once on the map and once in
/// page mode, on `runs_scene`'s library. The write takes `on` away; page
/// mode stays on, on a page that's there, the page the map goes on to,
/// with the line the map shows (never "Page mode closed").
fn page_mode_follows_its_own_write(name: &str, on: &str, act: impl Fn(&mut Scene)) {
    let mut seen = Vec::new();
    for page_mode in [false, true] {
        let (mut scene, _dir) = runs_scene(&format!("{name}-{page_mode}"));
        scene.go(on, Instant::now(), true);
        if page_mode {
            assert!(scene.open_page_mode(), "{name}: page mode opens");
        }
        scene.start_review();
        letter(&mut scene, "g");
        walk_to(&mut scene, on);
        assert_eq!(scene.focus, on, "{name}: on {on}");
        act(&mut scene);
        assert!(!scene.graph.thoughts.contains_key(on), "{name}: the write took {on} away");
        assert_eq!(scene.page_mode_on(), page_mode, "{name}: page mode stays as it was ({page_mode}): {}", said(&scene));
        assert!(scene.graph.thoughts.contains_key(&scene.focus), "{name}: on a page that's there, not {}", scene.focus);
        assert!(!said(&scene).contains("Page mode closed"), "{name}: {}", said(&scene));
        seen.push((scene.focus.clone(), said(&scene)));
    }
    assert_eq!(seen[0], seen[1], "{name}: page mode goes on to the map's page, with the map's line");
}

/// Enter on a merge row with its DROP page in the centre.
#[test]
fn a_merge_from_the_review_list_keeps_page_mode() {
    page_mode_follows_its_own_write("merge-page-mode", "echo", |scene| press(scene, Key::Named(NamedKey::Enter), false));
}

/// ⇧Delete twice (Put back all) while on a page that run made.
#[test]
fn a_put_back_all_on_its_page_keeps_page_mode() {
    page_mode_follows_its_own_write("put-back-page-mode", "bravo", |scene| {
        press(scene, Key::Named(NamedKey::Delete), true);
        press(scene, Key::Named(NamedKey::Delete), true);
    });
}
