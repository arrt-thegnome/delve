//! delve-web, the phone server, case by case: what it serves, what it
//! writes and how it syncs. Each test runs on its own scratch library and
//! remote.

mod common;

use std::fs;

use common::*;
use delve::Library;
use serde_json::json;

const COULDNT_SAVE: &str = "couldn't save, kept your draft";

fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

// ---- pairing ----

#[test]
fn an_unpaired_request_gets_the_not_paired_page() {
    let scratch = Scratch::new("unpaired");
    let server = scratch.start();
    for path in ["/", "/capture", "/review", &format!("/page/{QUESTION}"), "/no-such-page"] {
        let answer = request(server.addr(), "GET", path, &[], "");
        assert!(answer.body.contains("Not paired"), "{path}: {answer:?}");
        assert!(!answer.body.contains("What killed the dinosaurs"), "{path} leaks nothing");
    }
    for path in ["/api/find?q=alvarez", &format!("/api/page?id={QUESTION}"), "/api/review"] {
        let answer = request(server.addr(), "GET", path, &[], "");
        assert_eq!(answer.status, 403, "{path}");
        assert!(answer.body.contains("Not paired"), "{path}: {answer:?}");
    }
    let origin = server.origin();
    let write = request(server.addr(), "POST", "/api/keep", &[("Origin", &origin)], &json!({ "id": MAMMALS }).to_string());
    assert_eq!(write.status, 403);
    let wrong = request(server.addr(), "GET", "/", &[("Cookie", "delve_session=0000")], "");
    assert!(wrong.body.contains("Not paired"), "a made-up cookie isn't a session");
    assert!(scratch.page_text(MAMMALS).unwrap().contains("from: agent"), "nothing written");
    server.stop();
}

#[test]
fn the_pairing_link_works_once() {
    let scratch = Scratch::new("pair-once");
    let server = scratch.start();
    let url = delve_web::pair(&scratch.state, &server.origin()).unwrap();
    let path = url.strip_prefix(&server.origin()).unwrap().to_string();
    let token = path.rsplit('/').next().unwrap();
    assert!(token.len() >= 43, "a long random token: {} chars", token.len());
    let first = request(server.addr(), "GET", &path, &[], "");
    // A page, not a redirect: the user taps on from it.
    assert_eq!(first.status, 200, "{first:?}");
    assert!(first.body.contains("Paired"), "{first:?}");
    let cookie = first.header("set-cookie").expect("a cookie").to_string();
    // Lax, not Strict: Cloudflare Access signs in on its own site and sends
    // the phone back, and a Strict cookie isn't sent on that way back, so
    // every new Access session opened on "Not paired" (Dec 1 2026). Writes
    // still need the page's own Origin.
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"), "{cookie}");
    assert!(!cookie.contains("Secure"), "no Secure yet: the tunnel is plain HTTP");
    assert!(cookie.contains("Max-Age="), "long-lived: {cookie}");
    let pair = cookie.split(';').next().unwrap().trim().to_string();
    let home = request(server.addr(), "GET", "/", &[("Cookie", &pair)], "");
    assert_eq!(home.status, 200);
    assert!(!home.body.contains("Not paired"));
    let again = request(server.addr(), "GET", &path, &[], "");
    assert!(again.header("set-cookie").is_none(), "a second use is refused");
    assert!(again.body.contains("Not paired"), "{again:?}");
    // reset drops the session too.
    delve_web::reset(&scratch.state).unwrap();
    assert!(request(server.addr(), "GET", "/", &[("Cookie", &pair)], "").body.contains("Not paired"));
    server.stop();
}

#[test]
fn the_state_folder_holds_hashes_not_the_token_or_cookie() {
    let scratch = Scratch::new("hashes");
    let server = scratch.start();
    let url = delve_web::pair(&scratch.state, &server.origin()).unwrap();
    let token = url.rsplit('/').next().unwrap().to_string();
    let files = scratch.state_files();
    assert!(files.iter().any(|(_, text)| text.contains(&sha256_hex(&token))), "the token's hash is kept: {files:?}");
    assert!(!files.iter().any(|(_, text)| text.contains(&token)), "never the token itself");
    let answer = request(server.addr(), "GET", url.strip_prefix(&server.origin()).unwrap(), &[], "");
    let cookie = answer.header("set-cookie").unwrap().split(';').next().unwrap().to_string();
    let value = cookie.split_once('=').unwrap().1.to_string();
    let files = scratch.state_files();
    assert!(files.iter().any(|(_, text)| text.contains(&sha256_hex(&value))), "the session's hash is kept");
    assert!(!files.iter().any(|(_, text)| text.contains(&value) || text.contains(&token)), "neither the cookie nor the token: {files:?}");
    server.stop();
}

#[test]
fn a_write_from_another_site_is_refused() {
    let scratch = Scratch::new("origin");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let body = json!({ "id": MAMMALS }).to_string();
    // Not 403: the pages reload on a 403 (the session is gone), which would
    // hide the reason. A paired phone with the wrong Origin sees why.
    let foreign = request(phone.addr, "POST", "/api/keep", &[("Cookie", &phone.cookie), ("Origin", "http://evil.example")], &body);
    assert_eq!(foreign.status, 400, "{foreign:?}");
    assert!(foreign.json()["refused"].as_str().is_some_and(|w| w.contains("Delve's own pages")), "{foreign:?}");
    let none = request(phone.addr, "POST", "/api/keep", &[("Cookie", &phone.cookie)], &body);
    assert_eq!(none.status, 400, "no Origin, no write");
    assert!(none.json()["refused"].as_str().is_some(), "{none:?}");
    // A same-origin POST under `no-referrer` may carry `Origin: null`.
    assert_eq!(foreign.header("Referrer-Policy"), Some("same-origin"));
    assert!(scratch.page_text(MAMMALS).unwrap().contains("from: agent"), "nothing written");
    // A body that isn't one JSON object is refused, and the server goes on.
    for bad in ["[]", "\"keep\"", "not json", ""] {
        let answer = request(phone.addr, "POST", "/api/keep", &[("Cookie", &phone.cookie), ("Origin", &phone.origin())], bad);
        assert_eq!(answer.status, 400, "{bad}: {answer:?}");
    }
    let own = phone.post("/api/keep", json!({ "id": MAMMALS }));
    assert_eq!(own.status, 200, "{own:?}");
    assert!(!scratch.page_text(MAMMALS).unwrap().contains("from: agent"));
    server.stop();
}

// ---- reading ----

#[test]
fn find_returns_what_the_library_finds_in_order() {
    let scratch = Scratch::new("find");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let library = Library::open(&scratch.library);
    for query in ["alvarez", "dinosaurs", "boundary", "zzzz"] {
        let answer = phone.get(&format!("/api/find?q={query}"));
        assert_eq!(answer.status, 200);
        let got: Vec<String> = answer.json()["results"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_string()).collect();
        let want: Vec<String> = library.find(query, delve_web::FIND_LIMIT).into_iter().map(|f| f.id).collect();
        assert_eq!(got, want, "{query}");
        assert_eq!(got.is_empty(), query == "zzzz", "{query}");
    }
    let first = &phone.get("/api/find?q=chicxulub").json()["results"][0];
    assert_eq!((first["title"].as_str(), first["kind"].as_str(), first["label"].as_str()), (Some("An asteroid struck Chicxulub 66 million years ago"), Some("CLAIM"), Some("DOCUMENTED")));
    server.stop();
}

#[test]
fn a_page_shows_its_parents_children_and_jumps() {
    let scratch = Scratch::new("read");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let page = phone.get(&format!("/api/page?id={QUESTION}")).json();
    assert_eq!(page["title"], "What killed the dinosaurs?");
    assert_eq!(page["kind"], "OPEN QUESTION");
    let ids = |key: &str| page[key].as_array().unwrap().iter().map(|l| l["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(ids("parents"), ["topic-earth-history"]);
    assert_eq!(ids("jumps"), ["extraterrestrial-cause-paper"]);
    assert!(ids("children").contains(&MAMMALS.to_string()));
    let child = |id: &str| page["children"].as_array().unwrap().iter().find(|l| l["id"] == id).unwrap().clone();
    let asteroid = child("an-asteroid-struck-chicxulub");
    assert_eq!((asteroid["title"].as_str(), asteroid["kind"].as_str(), asteroid["label"].as_str()), (Some("An asteroid struck Chicxulub 66 million years ago"), Some("CLAIM"), Some("DOCUMENTED")));
    let jump = &page["jumps"][0];
    assert_eq!((jump["title"].as_str(), jump["kind"].as_str(), jump["label"].as_str()), (Some("Extraterrestrial cause for the Cretaceous-Tertiary extinction"), Some("WORK"), Some("DOCUMENTED")));
    // The words are the library's (wording), one case each.
    assert_eq!(child("deccan-traps-eruptions-were-the-main-cause")["label"], "agent says DISPUTED", "a link's agent label");
    let mammals = phone.get(&format!("/api/page?id={MAMMALS}")).json();
    assert_eq!(mammals["label"], "agent says DOCUMENTED");
    let dust = phone.get(&format!("/api/page?id={DUST}")).json();
    assert_eq!(dust["from_agent"], "from an agent");
    assert!(phone.get(&format!("/api/page?id={BIRDS}")).json()["from_agent"].is_null());
    // The text, with its links tappable.
    let body = page["body"].as_array().unwrap();
    assert!(body.iter().any(|s| s["text"].as_str().is_some_and(|t| t.contains("66 million years ago"))), "{body:?}");
    assert_eq!(phone.get("/api/page?id=no-such-page").status, 404);
    // The page itself is the reading page.
    let html = phone.get(&format!("/page/{QUESTION}"));
    assert_eq!(html.status, 200);
    server.stop();
}

#[test]
fn the_review_list_has_the_agents_pages_and_labels() {
    let scratch = Scratch::new("review-list");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let review = phone.get("/api/review").json();
    let pages = review["pages"].as_array().unwrap();
    let mammals = pages.iter().find(|p| p["id"] == MAMMALS).expect("an agent's page waits");
    assert_eq!(mammals["from_agent"], "from an agent");
    let labels = mammals["labels"].as_array().unwrap();
    assert!(labels.iter().any(|l| l["other"].is_null() && l["words"] == "agent says DOCUMENTED"), "{labels:?}");
    assert!(pages.iter().any(|p| p["id"] == DUST), "a page from an agent with no label waits too");
    assert!(!pages.iter().any(|p| p["id"] == BIRDS), "user pages don't");
    assert!(review["count"].as_str().unwrap().contains("AN AGENT SET"), "Ctrl+R's words: {}", review["count"]);
    server.stop();
}

/// The phone's list is Ctrl+R's (Dec 3 2026): the same pages as
/// `review::rows`, in the same order, so the two can't drift apart.
#[test]
fn the_phones_review_pages_are_ctrl_rs() {
    let scratch = Scratch::new("review-same");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let review = phone.get("/api/review").json();
    let shown: Vec<String> = review["pages"].as_array().unwrap().iter().map(|p| p["id"].as_str().unwrap().to_string()).collect();
    let mut rows: Vec<String> = Vec::new();
    for row in Library::open(&scratch.library).review_rows().into_iter().filter(|r| !r.merge) {
        if !rows.contains(&row.page) {
            rows.push(row.page);
        }
    }
    assert_eq!(shown, rows);
    server.stop();
}

/// The phone has no music folder: the desktop's order with nothing used,
/// FALSE, weak read, DISPUTED, the rest, each heading in the desktop's words.
#[test]
fn the_review_list_comes_in_the_desktops_groups() {
    let scratch = Scratch::new("review-groups");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let review = phone.get("/api/review").json();
    let order = ["FALSE", "WEAK READ", "DISPUTED", "THE REST"];
    let groups: Vec<String> = review["groups"].as_array().expect("the groups").iter().map(|g| g["heading"].as_str().unwrap().to_string()).collect();
    assert!(!groups.is_empty() && groups.iter().all(|g| order.contains(&g.as_str())), "{groups:?}");
    let pages = review["pages"].as_array().unwrap();
    let at: Vec<usize> = pages.iter().map(|p| order.iter().position(|o| p["group"] == *o).expect("each page in a group")).collect();
    assert!(at.windows(2).all(|w| w[0] <= w[1]), "pages in group order: {at:?}");
    for g in review["groups"].as_array().unwrap() {
        assert_eq!(g["count"].as_u64().unwrap() as usize, pages.iter().filter(|p| p["group"] == g["heading"]).count(), "{g}");
    }
    server.stop();
}

// ---- capture ----

#[test]
fn a_capture_with_no_parent_lands_in_the_inbox() {
    let scratch = Scratch::new("inbox");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    assert!(scratch.page_text("phone-inbox").is_none());
    let answer = phone.post("/api/capture", json!({ "text": "Ammonites died out at the boundary too" }));
    assert_eq!(answer.status, 200, "{answer:?}");
    let id = answer.json()["id"].as_str().unwrap().to_string();
    let inbox = scratch.page_text("phone-inbox").expect("made on first use");
    assert!(!inbox.contains("from: agent"), "user write, not an agent's: {inbox}");
    let library = Library::open(&scratch.library);
    assert_eq!(library.page(&id).unwrap().parents[0].id, "phone-inbox");
    let again = phone.post("/api/capture", json!({ "text": "Pterosaurs too" })).json();
    let library = Library::open(&scratch.library);
    assert_eq!(library.page(again["id"].as_str().unwrap()).unwrap().parents[0].id, "phone-inbox", "the same inbox");
    assert_eq!(library.find("inbox", 10).len(), 1, "one inbox");
    server.stop();
}

#[test]
fn a_capture_with_a_parent_lands_under_it() {
    let scratch = Scratch::new("parent");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let answer = phone.post("/api/capture", json!({ "text": "Volcanic winter came first", "parent": QUESTION })).json();
    let library = Library::open(&scratch.library);
    let page = library.page(answer["id"].as_str().unwrap()).unwrap();
    assert_eq!(page.title, "Volcanic winter came first");
    assert_eq!(page.parents[0].id, QUESTION);
    assert!(scratch.page_text("phone-inbox").is_none(), "no inbox needed");
    server.stop();
}

#[test]
fn a_capture_becomes_a_work_a_plain_page_or_a_question() {
    let scratch = Scratch::new("kinds");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let kind = |body: serde_json::Value| {
        let answer = phone.post("/api/capture", body);
        assert_eq!(answer.status, 200, "{answer:?}");
        let id = answer.json()["id"].as_str().unwrap().to_string();
        Library::open(&scratch.library).page(&id).unwrap()
    };
    let link = kind(json!({ "text": "https://www.youtube.com/watch?v=abc123" }));
    assert_eq!(link.kind, "WORK");
    assert!(scratch.page_text(&link.id).unwrap().contains("link: https://www.youtube.com/watch?v=abc123"), "the link is kept as the work's link (FORMAT.md)");
    // Plain text is a plain page (step 7.7a): the user picks hunch.
    let plain = kind(json!({ "text": "Sharks came through it fine" }));
    assert_eq!(plain.kind, "THING");
    assert!(!scratch.page_text(&plain.id).unwrap().contains("kind:"), "no kind: line");
    assert_eq!(kind(json!({ "text": "Did sharks come through it", "question": true })).kind, "OPEN QUESTION");
    // A longer note keeps every word: its first line is the title.
    let long = kind(json!({ "text": "Crocodiles survived\nThey live in water and eat little, which may have helped." }));
    assert_eq!(long.title, "Crocodiles survived");
    assert!(long.body.contains("eat little"), "{}", long.body);
    server.stop();
}

#[test]
fn a_shared_x_post_is_named_for_its_author_and_loses_the_tracking() {
    // Dec 1 2026: X's Share sends the link alone, with tracking on it, and
    // the page came out titled with the whole address.
    let scratch = Scratch::new("x-post");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let capture = |text: &str| {
        let answer = phone.post("/api/capture", json!({ "text": text }));
        assert_eq!(answer.status, 200, "{answer:?}");
        assert!(answer.json()["exists"].is_null(), "a new page, not an offer: {answer:?}");
        let id = answer.json()["id"].as_str().unwrap().to_string();
        (id.clone(), scratch.page_text(&id).unwrap(), Library::open(&scratch.library).page(&id).unwrap())
    };
    let (id, text, page) = capture("https://x.com/heydamir/status/2127852614994075657?a=j50TbstyPEGW47c6FyA&s=09");
    assert_eq!(page.title, "X post by @heydamir (…4075657)");
    assert_eq!(page.kind, "WORK");
    assert!(text.contains("link: https://x.com/heydamir/status/2127852614994075657\n"), "the tracking is gone: {text}");
    assert!(!id.contains("j50") && !text.contains("s=09"), "{id}: {text}");
    // Another post by the same author is its own page, not "already in the library".
    let (_, _, second) = capture("https://twitter.com/heydamir/status/2127852614994011111?s=20");
    assert_eq!(second.title, "X post by @heydamir (…4011111)");
    assert!(scratch.page_text(&second.id).unwrap().contains("link: https://x.com/heydamir/status/2127852614994011111\n"), "twitter.com becomes x.com");
    // Any other site's link is kept exactly as it came.
    let (_, other, _) = capture("https://www.youtube.com/watch?v=abc123&t=42");
    assert!(other.contains("link: https://www.youtube.com/watch?v=abc123&t=42"), "{other}");
    server.stop();
}

#[test]
fn a_title_already_elsewhere_offers_link_it_here_or_new_page_anyway() {
    let scratch = Scratch::new("exists");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let commits = scratch.remote_log().len();
    let offer = phone.post("/api/capture", json!({ "text": "Luis Alvarez", "parent": QUESTION }));
    assert_eq!(offer.status, 200);
    let offer = offer.json();
    assert_eq!(offer["exists"]["id"], "luis-alvarez");
    assert_eq!(offer["words"], "already in the library: Luis Alvarez");
    assert_eq!(scratch.remote_log().len(), commits, "nothing written yet");
    // Link it here: the existing page becomes a child of the parent.
    let linked = phone.post("/api/capture", json!({ "text": "Luis Alvarez", "parent": QUESTION, "choice": "link", "existing": "luis-alvarez" }));
    assert_eq!(linked.status, 200, "{linked:?}");
    let library = Library::open(&scratch.library);
    assert!(library.page(QUESTION).unwrap().children.iter().any(|l| l.id == "luis-alvarez"));
    assert_eq!(library.find("luis alvarez", 10).len(), 1, "no second page");
    // New page anyway: a second page with that title.
    let offer = phone.post("/api/capture", json!({ "text": "Walter Alvarez" })).json();
    assert_eq!(offer["exists"]["id"], "walter-alvarez", "under the inbox too");
    let new = phone.post("/api/capture", json!({ "text": "Walter Alvarez", "choice": "new" })).json();
    let id = new["id"].as_str().unwrap();
    assert_ne!(id, "walter-alvarez");
    let library = Library::open(&scratch.library);
    assert_eq!(library.page(id).unwrap().title, "Walter Alvarez");
    assert_eq!(library.page(id).unwrap().parents[0].id, "phone-inbox");
    server.stop();
}

// ---- review writes ----

#[test]
fn keep_put_back_and_confirm_each_make_one_pushed_phone_commit() {
    let scratch = Scratch::new("review-writes");
    scratch.agent_made(DUST);
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let mut commits = scratch.remote_log().len();
    let mut check = |path: &str, body: serde_json::Value| {
        let answer = phone.post(path, body);
        assert_eq!(answer.status, 200, "{path}: {answer:?}");
        let log = scratch.remote_log();
        assert_eq!(log.len(), commits + 1, "{path}: one commit, pushed: {log:?}");
        assert!(log[0].contains("(phone)"), "{path}: {}", log[0]);
        assert_eq!(git(&scratch.library, &["rev-parse", "HEAD"]).trim(), scratch.remote_head(), "nothing left unpushed");
        commits += 1;
        answer.json()
    };
    let confirmed = check("/api/confirm", json!({ "id": MAMMALS }));
    assert_eq!(confirmed["what"], "Confirmed \"Mammals recovered within a million years\" is DOCUMENTED");
    check("/api/confirm", json!({ "id": QUESTION, "other": "deccan-traps-eruptions-were-the-main-cause" }));
    let kept = check("/api/keep", json!({ "id": MAMMALS }));
    assert_eq!(kept["what"], "Accepted \"Mammals recovered within a million years\"");
    let put = check("/api/put-back", json!({ "id": DUST }));
    assert!(put["what"].as_str().unwrap().starts_with("Archived \"The dust killed the plants first\""), "{put}");
    assert!(scratch.page_text(DUST).is_none());
    // A capture is one commit too.
    check("/api/capture", json!({ "text": "Sharks came through it fine" }));
    server.stop();
}

#[test]
fn a_refused_write_shows_the_windows_reason() {
    let scratch = Scratch::new("refused");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    let commits = scratch.remote_log().len();
    let keep = phone.post("/api/keep", json!({ "id": BIRDS }));
    assert_eq!(keep.status, 422);
    assert_eq!(keep.json()["refused"], "\"Birds are living dinosaurs\" isn't waiting for review");
    let confirm = phone.post("/api/confirm", json!({ "id": BIRDS })).json();
    assert_eq!(confirm["refused"], "\"Birds are living dinosaurs\" has no agent's label to confirm");
    let put = phone.post("/api/put-back", json!({ "id": BIRDS })).json();
    assert_eq!(put["refused"], "No agent change to put back here");
    let taken = phone.post("/api/capture", json!({ "text": "What killed the dinosaurs?", "parent": QUESTION })).json();
    assert_eq!(taken["refused"], "\"What killed the dinosaurs?\" is the thought you're on");
    assert_eq!(scratch.remote_log().len(), commits, "nothing committed");
    server.stop();
}

// ---- conflicts ----

/// Every draft kept in the state folder, as text.
fn drafts(scratch: &Scratch) -> Vec<String> {
    scratch.state_files().into_iter().filter(|(p, _)| p.to_string_lossy().contains("drafts")).map(|(_, t)| t).collect()
}

#[test]
fn a_push_that_fails_keeps_the_draft_and_leaves_the_remote_alone() {
    let scratch = Scratch::new("push-conflict");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    delve::testdir::script(&scratch.remote.join("hooks"), "pre-receive", "#!/bin/sh\necho 'rejected for the test' >&2\nexit 1\n");
    let head = scratch.remote_head();
    // Someone's edit in the clone, not committed: taking the write back leaves it.
    let readme = scratch.library.join("README.md");
    let edited = format!("{}\nAn edit made by hand on the server.\n", fs::read_to_string(&readme).unwrap());
    fs::write(&readme, &edited).unwrap();
    let answer = phone.post("/api/capture", json!({ "text": "Sharks came through it fine", "parent": QUESTION }));
    assert_eq!(answer.status, 409, "{answer:?}");
    assert_eq!(fs::read_to_string(&readme).unwrap(), edited, "an uncommitted edit that isn't the phone's stays");
    let reply = answer.json();
    assert_eq!(reply["words"], COULDNT_SAVE);
    let why = reply["why"].as_str().unwrap();
    assert!(why.contains("rejected for the test") && !why.contains("will sync later"), "the reason, without the window's promise to retry: {why}");
    assert_eq!(scratch.remote_head(), head, "the remote's history is untouched");
    assert!(drafts(&scratch).iter().any(|d| d.contains("Sharks came through it fine")), "the draft is kept: {:?}", drafts(&scratch));
    assert!(scratch.page_text("sharks-came-through-it-fine").is_none(), "the clone is back where the remote is");
    assert_eq!(git(&scratch.library, &["rev-parse", "HEAD"]).trim(), head);
    let page = phone.get(reply["page"].as_str().expect("a page for the draft"));
    assert_eq!(page.status, 200);
    assert!(page.body.contains(COULDNT_SAVE) && page.body.contains("Sharks came through it fine"), "{}", page.body);
    // A tap is kept the same way.
    let keep = phone.post("/api/keep", json!({ "id": MAMMALS }));
    assert_eq!(keep.status, 409);
    assert!(scratch.page_text(MAMMALS).unwrap().contains("from: agent"), "the clone is back");
    assert_eq!(drafts(&scratch).len(), 2);
    server.stop();
}

#[test]
fn a_commit_that_fails_keeps_the_draft_leaves_nothing_staged_and_says_why() {
    let scratch = Scratch::new("commit-fails");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    // Stands in for a clone that can't commit (no git name or email set).
    delve::testdir::script(&scratch.library.join(".git/hooks"), "pre-commit", "#!/bin/sh\necho 'no identity for the test' >&2\nexit 1\n");
    let head = scratch.remote_head();
    let answer = phone.post("/api/capture", json!({ "text": "Rays came through it too", "parent": QUESTION }));
    assert_eq!(answer.status, 409, "{answer:?}");
    assert!(scratch.page_text("rays-came-through-it-too").is_none(), "the file is taken back");
    assert_eq!(git(&scratch.library, &["diff", "--cached", "--name-only"]).trim(), "", "nothing left staged");
    assert_eq!(scratch.remote_head(), head);
    let keep = phone.post("/api/keep", json!({ "id": MAMMALS }));
    assert_eq!(keep.status, 409, "{keep:?}");
    assert!(scratch.page_text(MAMMALS).unwrap().contains("from: agent"), "the clone is back");
    assert_eq!(git(&scratch.library, &["diff", "--cached", "--name-only"]).trim(), "", "nothing left staged");
    let page = phone.get(answer.json()["page"].as_str().expect("a page for the draft"));
    assert!(page.body.contains("couldn't commit"), "says the clone can't commit: {}", page.body);
    assert!(!page.body.contains("out of step"), "not blamed on the desktop: {}", page.body);
    server.stop();
}

#[test]
fn a_push_that_fails_says_the_libraries_are_out_of_step() {
    let scratch = Scratch::new("push-words");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    delve::testdir::script(&scratch.remote.join("hooks"), "pre-receive", "#!/bin/sh\nexit 1\n");
    let answer = phone.post("/api/capture", json!({ "text": "Turtles came through it too", "parent": QUESTION }));
    assert_eq!(answer.status, 409, "{answer:?}");
    let page = phone.get(answer.json()["page"].as_str().expect("a page for the draft"));
    assert!(page.body.contains("out of step") && !page.body.contains("couldn't commit"), "{}", page.body);
    server.stop();
}

#[test]
fn a_pull_that_clashes_keeps_the_draft_and_leaves_the_remote_alone() {
    let scratch = Scratch::new("pull-conflict");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    // The desktop changes the mammals page's label line and pushes...
    let desktop = scratch.other_clone();
    let file = format!("pages/{MAMMALS}.md");
    let text = fs::read_to_string(desktop.join(&file)).unwrap();
    fs::write(desktop.join(&file), text.replace("label: agent: DOCUMENTED", "label: DISPUTED")).unwrap();
    git(&desktop, &["commit", "-q", "-am", "desktop: disputed"]);
    git(&desktop, &["push", "-q"]);
    // ...while the phone's clone has its own unpushed change to the same line.
    let mine = scratch.library.join(&file);
    fs::write(&mine, fs::read_to_string(&mine).unwrap().replace("label: agent: DOCUMENTED", "label: FALSE")).unwrap();
    git(&scratch.library, &["commit", "-q", "-am", "an earlier phone edit"]);
    let head = scratch.remote_head();
    let answer = phone.post("/api/capture", json!({ "text": "Sharks came through it fine" }));
    assert_eq!(answer.status, 409, "{answer:?}");
    assert_eq!(answer.json()["words"], COULDNT_SAVE);
    assert_eq!(scratch.remote_head(), head, "the remote's history is untouched");
    assert!(drafts(&scratch).iter().any(|d| d.contains("Sharks came through it fine")));
    server.stop();
}

// ---- no agents ----

#[test]
fn no_route_starts_an_agent_or_a_model() {
    // Nothing in the server's code can: it never names a way to start one.
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        for banned in ["start_expand", "start_ask", "start_garden", "start_outside", "start_reply", ".start(", "models::", "for_review", "Command::new(\"claude"] {
            assert!(!text.contains(banned), "{} names {banned}", path.display());
        }
    }
    // And every route, called, leaves no run behind.
    let scratch = Scratch::new("no-agents");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    for path in ["/", "/capture", "/review", &format!("/page/{QUESTION}"), "/api/find?q=a", &format!("/api/page?id={QUESTION}"), "/api/review"] {
        phone.get(path);
    }
    phone.post("/api/capture", json!({ "text": "Ask an agent about sharks" }));
    phone.post("/api/keep", json!({ "id": MAMMALS }));
    assert_eq!(fs::read_dir(&scratch.agents).unwrap().count(), 0, "no agent run");
    server.stop();
}
