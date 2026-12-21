//! LIKE THIS's test library: a centre (Claim) with a page in each place
//! on the map, a list page and a page merging into Claim, and a meaning
//! index built by the fake embedder into the test's own state folder.

use super::*;
use delve::local::fake::Fake;
use delve::testdir::TestDir;

/// The pages, each with its words for the fake embedder.
pub const PAGES: [(&str, &str); 13] = [
    ("topic", "---\ntitle: Topic\nparents:\n  - library\n---\nkw-topic\n"),
    ("claim", "---\ntitle: Claim\nkind: claim\nparents:\n  - topic\nchildren:\n  - kid\njumps:\n  - jump\n---\nkw-claim\n"),
    ("kid", "---\ntitle: Kid\nkind: claim\n---\nkw-kid\n"),
    ("jump", "---\ntitle: Jump\nkind: claim\n---\nkw-jump\n"),
    ("sib", "---\ntitle: Sibling\nparents:\n  - topic\n---\nkw-sib\n"),
    ("two", "---\ntitle: Two steps\nparents:\n  - kid\n---\nkw-two\n"),
    ("other", "---\ntitle: Other topic\nparents:\n  - library\n---\nkw-other\n"),
    ("far", "---\ntitle: Far page\nparents:\n  - other\n---\nkw-farone\n"),
    ("far2", "---\ntitle: Second far page\nparents:\n  - other\n---\nkw-fartwo\n"),
    ("to-read", "---\ntitle: To read\nlong: true\nlist: true\n---\n# To read\n\nkw-list\n"),
    ("m", "---\ntitle: Merging\nmerge: agent: claim\nfrom: agent\n---\nkw-m\n"),
    ("lone", "---\ntitle: Lone\nparents:\n  - other\n---\nkw-lone\n"),
    ("lone2", "---\ntitle: Lone again\nparents:\n  - other\n---\nkw-ltwo\n"),
];

/// Claim is [1, 0, 0]; the rest step away from it, so the order is Far
/// page, Kid, Jump, Sibling, Two steps, Topic, Second far page, Lone,
/// Lone again, Other topic. The list page and the merging page sit on
/// Claim itself.
pub const TABLE: [(&str, [f32; 3]); 13] = [
    ("kw-claim", [1.0, 0.0, 0.0]),
    ("kw-farone", [0.95, 0.312, 0.0]),
    ("kw-kid", [0.9, 0.436, 0.0]),
    ("kw-jump", [0.8, 0.6, 0.0]),
    ("kw-sib", [0.7, 0.714, 0.0]),
    ("kw-two", [0.6, 0.8, 0.0]),
    ("kw-topic", [0.5, 0.0, 0.866]),
    ("kw-fartwo", [0.4, 0.0, 0.917]),
    ("kw-lone", [0.3, 0.954, 0.0]),
    ("kw-ltwo", [0.2, 0.98, 0.0]),
    ("kw-other", [0.0, 1.0, 0.0]),
    ("kw-list", [1.0, 0.0, 0.0]),
    ("kw-m", [1.0, 0.0, 0.0]),
];

/// The ten rows LIKE THIS shows on Claim, best first.
pub const ROWS: [&str; 10] = ["far", "kid", "jump", "sib", "two", "topic", "far2", "lone", "lone2", "other"];

/// The test library (and its state folder, this thread's from now on),
/// with no index yet, and a scene on Claim at `w`x`h`.
pub fn like_scene(name: &str, w: f32, h: f32) -> (Scene, TestDir) {
    let (mut scene, dir) = super::super::caps::test_scene(&format!("like-{name}"), w, h);
    delve_base::state::set_home(Some(dir.join("state")));
    for (id, text) in PAGES {
        std::fs::write(dir.join(format!("pages/{id}.md")), text).unwrap();
    }
    scene.reload();
    scene.go("topic", Instant::now(), true);
    scene.go("claim", Instant::now(), true);
    (scene, dir)
}

/// Builds the index for `dir` with the fake embedder, as `delve index`
/// would, into this thread's state folder.
pub fn build_index(dir: &std::path::Path) {
    let fake = Fake::new("fake-model", &TABLE);
    delve::local::update(dir, &graph::load(dir), &fake, false, &mut |_, _| {}).expect("the index builds");
}

/// The test library with its index built, and the scene on Claim.
pub fn indexed_scene(name: &str, w: f32, h: f32) -> (Scene, TestDir) {
    let (mut scene, dir) = like_scene(name, w, h);
    build_index(&dir);
    scene.relayout();
    (scene, dir)
}
