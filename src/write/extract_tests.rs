//! Tests for step 10.2e-4a (PDF 9, case 2): `write::extract_claim`.

use std::fs;

use crate::graph::{self, Label, What};
use crate::highlights;
use crate::reads;
use crate::testdir::TestDir;
use crate::write;

fn setup(name: &str, work_fm: &str, hl_text: &str) -> TestDir {
    let dir = TestDir::new(&format!("extract-{name}"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::create_dir_all(dir.join(highlights::FOLDER)).unwrap();
    fs::write(dir.join("README.md"), "# Library\n").unwrap();
    fs::write(dir.join("pages/work-a.md"), work_fm).unwrap();
    // An unrelated agent-labelled page that must never be touched or confirmed.
    fs::write(
        dir.join("pages/agent-page.md"),
        "---\ntitle: Agent Page\nkind: claim\nlabel: agent: DOCUMENTED\nfrom: agent\nsources:\n  - Archive Vol 1 (read: full)\n---\nUnconfirmed.\n",
    )
    .unwrap();
    fs::write(dir.join("files/book.pdf"), "%PDF-1.4\n").unwrap();
    fs::write(highlights::path(&dir, "book.pdf"), hl_text).unwrap();
    dir
}

/// PDF 9, case 2: extract_claim creates a valid user-draft claim page, records
/// `  claim: <id>` atomically, undoes both in one step, never confirms agent
/// labels, refuses under `by_agent()`, refuses duplicate live claims, and
/// allows re-extracting after the old claim page is deleted.
#[test]
fn extract_claim_creates_draft_claim_and_undoes_atomically() {
    let work_fm = "---\ntitle: Harbour History\nkind: work\nby: A. Author\nwhen: 1924\nfile: book.pdf\n---\nA book.\n";
    let hl_start = "# Highlights: book.pdf\n\n- p. 11 (15): Harbour fees rose sharply after the storm.\n  note: Check municipal ledger\n- p. 16: Second passage without printed label.\n";
    let dir = setup("main", work_fm, hl_start);
    let agent_before = fs::read_to_string(dir.join("pages/agent-page.md")).unwrap();
    let g0 = graph::load(&dir);

    // Extract line 3 (with printed label + margin note).
    let (id, change) = write::extract_claim(&dir, &g0, "book.pdf", 3, "Harbour fees rose in 1922", None).unwrap();
    assert_eq!(id, "harbour-fees-rose-in-1922");

    let page_path = dir.join("pages").join(format!("{id}.md"));
    let page_text = fs::read_to_string(&page_path).expect("claim page created");
    assert!(!page_text.contains("label:"), "user draft has no label: {page_text}");
    assert!(!page_text.contains("from: agent"), "user draft has no from: agent: {page_text}");
    assert!(page_text.contains("kind: claim"), "{page_text}");
    assert!(page_text.contains("> Harbour fees rose sharply after the storm."), "{page_text}");
    assert!(page_text.contains("Check municipal ledger"), "margin note included: {page_text}");

    // Highlights file has `  claim: <id>` under line 3, preserving note and line 5.
    let hl_after = fs::read_to_string(highlights::path(&dir, "book.pdf")).unwrap();
    let want_hl = "# Highlights: book.pdf\n\n- p. 11 (15): Harbour fees rose sharply after the storm.\n  note: Check municipal ledger\n  claim: harbour-fees-rose-in-1922\n- p. 16: Second passage without printed label.\n";
    assert_eq!(hl_after, want_hl);

    // Graph loads with 0 problems and 0 weak reads; source and parent match.
    let g1 = graph::load(&dir);
    assert!(g1.problems.is_empty(), "problems: {:?}", g1.problems);
    assert!(reads::weak_pages(&g1).is_empty(), "weak reads");
    let claim = g1.get(&id).expect("claim loaded");
    assert_eq!(claim.what, What::Claim);
    assert_eq!(claim.label, Label::None);
    assert!(!claim.proposed);
    assert_eq!(claim.sources, vec!["Harbour History (A. Author, 1924), p. 11 (read: excerpts)"]);
    assert!(g1.links.iter().any(|l| l.from == "work-a" && l.to == id), "parent link to work-a");

    // Agent page untouched.
    assert_eq!(fs::read_to_string(dir.join("pages/agent-page.md")).unwrap(), agent_before);

    // Duplicate extraction on the same highlight while claim exists is refused without writing.
    let dup = write::extract_claim(&dir, &g1, "book.pdf", 3, "Another title", None).unwrap_err();
    assert!(dup.contains("Harbour fees rose in 1922"), "{dup}");
    assert!(dup.contains(&id), "{dup}");
    assert_eq!(fs::read_to_string(highlights::path(&dir, "book.pdf")).unwrap(), want_hl);

    // One undo removes pages/<id>.md and restores highlights/book.pdf.md byte-for-byte.
    change.undo().unwrap();
    assert!(!page_path.exists(), "claim page removed on undo");
    assert_eq!(fs::read_to_string(highlights::path(&dir, "book.pdf")).unwrap(), hl_start);
}

#[test]
fn extract_claim_fallbacks_stale_claim_and_agent_refusal() {
    // Work with empty by/when, and fallback when no work has file: <pdf>.
    let work_fm = "---\ntitle: Plain Work\nkind: work\n---\nNo file line.\n";
    let hl_start = "# Highlights: book.pdf\n\n- p. 7: Quoted passage here.\n  claim: deleted-old-claim\n";
    let dir = setup("fallback", work_fm, hl_start);
    let g0 = graph::load(&dir);

    // Refuses empty title.
    assert!(write::extract_claim(&dir, &g0, "book.pdf", 3, "   ", Some("work-a")).is_err());

    // Refuses when write::by_agent() is true (run on a separate thread so FOR_REVIEW stays isolated).
    let dir_path = dir.to_path_buf();
    let agent_err = std::thread::spawn(move || {
        write::for_review();
        let g = graph::load(&dir_path);
        write::extract_claim(&dir_path, &g, "book.pdf", 3, "Agent Attempt", Some("work-a")).unwrap_err()
    })
    .join()
    .unwrap();
    assert!(!agent_err.is_empty());
    assert_eq!(fs::read_to_string(highlights::path(&dir, "book.pdf")).unwrap(), hl_start);

    // Stale `  claim: deleted-old-claim` (not in graph) allows extracting a fresh claim and replaces the stale line.
    let (id, _change) = write::extract_claim(&dir, &g0, "book.pdf", 3, "Fresh Claim", Some("work-a")).unwrap();
    let g1 = graph::load(&dir);
    let claim = g1.get(&id).expect("fresh claim loaded");
    assert_eq!(claim.sources, vec!["book.pdf, p. 7 (read: excerpts)"]);
    assert!(g1.links.iter().any(|l| l.from == "work-a" && l.to == id), "fallback_parent linked");
    let hl_after = fs::read_to_string(highlights::path(&dir, "book.pdf")).unwrap();
    assert!(hl_after.contains(&format!("  claim: {id}\n")), "{hl_after}");
    assert!(!hl_after.contains("deleted-old-claim"), "stale claim replaced: {hl_after}");
}
