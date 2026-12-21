//! delve-web: Delve's paired phone web server. Thin wrapper over
//! `delve::serve`, preserving the paired phone server's binary, API, and
//! static musl build.

use std::collections::BTreeMap;
use std::path::PathBuf;

pub use delve::serve::{auth, body, capture, pages, pair, reset, save, Running, FIND_LIMIT};

/// Where the phone server listens and what it serves.
#[derive(Debug, Clone)]
pub struct Config {
    /// `ADDR:PORT`; defaults to `127.0.0.1:8790`.
    pub listen: String,
    /// Other addresses the pages are served from, whose writes are taken
    /// too (for example `https://delve.example.com` behind a reverse proxy).
    /// The first one is the one a refusal names.
    pub origins: Vec<String>,
    /// The library's working clone.
    pub library: PathBuf,
    /// Token and session hashes, and kept drafts.
    pub state: PathBuf,
    /// Agent runs (what Put back reads its copies from).
    pub agents: PathBuf,
}

/// Starts the paired phone server on its own thread.
pub fn start(config: Config) -> Result<Running, String> {
    delve::serve::start(delve::serve::Config {
        listen: config.listen,
        origins: config.origins,
        cors: Vec::new(),
        library: config.library,
        libraries: BTreeMap::new(),
        state: config.state,
        agents: config.agents,
        local: false,
        ui_dir: None,
        allow_agents: false,
    })
}

#[cfg(test)]
mod tests {
    use delve::graph::Graph;

    use super::*;

    #[test]
    fn query_values_are_decoded() {
        assert_eq!(delve::serve::query_value("q=luis+alvarez&x=1", "q").as_deref(), Some("luis alvarez"));
        assert_eq!(delve::serve::query_value("id=caf%C3%A9", "id").as_deref(), Some("café"));
        assert_eq!(delve::serve::query_value("q=100%", "q").as_deref(), Some("100%"));
        assert_eq!(delve::serve::query_value("q=%4", "q").as_deref(), Some("%4"));
        assert_eq!(delve::serve::query_value("x=1", "q"), None);
    }

    #[test]
    fn a_cookie_is_found_among_others() {
        assert_eq!(auth::cookie_value("a=1; delve_session=abc ; b=2"), Some("abc"));
        assert_eq!(auth::cookie_value("a=1"), None);
    }

    #[test]
    fn a_session_must_look_like_one() {
        let state = delve::testdir::TestDir::unmade("web-auth");
        assert!(!auth::known(&state, "short"));
        assert!(!auth::known(&state, &"z".repeat(64)));
    }

    #[test]
    fn addresses_are_their_own_pieces() {
        let out = body::pieces(&Graph::default(), "See https://doi.org/10.1/x. And (http://a.b/c) too");
        let urls: Vec<&str> = out.iter().filter_map(|p| p["url"].as_str()).collect();
        assert_eq!(urls, ["https://doi.org/10.1/x", "http://a.b/c"]);
        let all: String = out.iter().map(|p| p["text"].as_str().unwrap()).collect();
        assert_eq!(all, "See https://doi.org/10.1/x. And (http://a.b/c) too", "nothing lost");
    }

    #[test]
    fn mentions_and_urls_match_core_json_shape() {
        let dir = delve::testdir::TestDir::new("web-body-pieces");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Research\n").unwrap();
        std::fs::write(dir.join("pages/macy.md"), "---\ntitle: Macy\n---\n").unwrap();
        let graph = delve::graph::load(&dir);
        let out = body::pieces(&graph, "See [[Macy]] and [[Missing]] at https://a.b/c.");
        assert_eq!(
            out,
            vec![
                serde_json::json!({ "text": "See " }),
                serde_json::json!({ "text": "Macy", "page": "macy" }),
                serde_json::json!({ "text": " and " }),
                serde_json::json!({ "text": "Missing" }),
                serde_json::json!({ "text": " at " }),
                serde_json::json!({ "text": "https://a.b/c", "url": "https://a.b/c" }),
                serde_json::json!({ "text": "." }),
            ]
        );
    }

    #[test]
    fn a_link_is_one_web_address_alone() {
        assert_eq!(capture::link_in(" https://x.com/a/status/1 "), Some("https://x.com/a/status/1"));
        assert_eq!(capture::link_in("see https://x.com"), None);
        assert_eq!(capture::link_in("https://"), None);
        assert_eq!(capture::link_in("ftp://x"), None);
    }

    #[test]
    fn only_an_x_post_link_is_cleaned() {
        let post = |u: &str| capture::x_post(u).map(|(link, _)| link);
        assert_eq!(post("https://x.com/a_b/status/123?s=09#m"), Some("https://x.com/a_b/status/123".into()));
        assert_eq!(post("https://mobile.twitter.com/a/status/9"), Some("https://x.com/a/status/9".into()));
        assert_eq!(capture::x_post("https://x.com/a/status/12345678901").unwrap().1, "X post by @a (…5678901)");
        assert_eq!(post("https://x.com/a/status/12/photo/1"), Some("https://x.com/a/status/12".into()), "a photo link is its post");
        assert_eq!(post("https://x.com/heydamir"), None, "a profile isn't a post");
        assert_eq!(post("https://x.com/i/status/notdigits"), None);
        assert_eq!(capture::x_post("https://x.com/i/status/2127852614994075657?s=09"), Some(("https://x.com/i/status/2127852614994075657".into(), "X post (…4075657)".into())));
        assert_eq!(capture::x_post("https://x.com/i/web/status/2127852614994075657?s=09"), Some(("https://x.com/i/status/2127852614994075657".into(), "X post (…4075657)".into())));
        assert_eq!(post("https://xx.com/a/status/1"), None);
        assert_eq!(post("https://example.org/a/status/1"), None);
    }

    #[test]
    fn the_title_is_the_first_line_and_the_note_keeps_the_rest() {
        assert_eq!(capture::title_and_note("Sharks  came through"), ("Sharks came through".into(), None));
        let (title, note) = capture::title_and_note("Crocodiles survived\nThey eat little.");
        assert_eq!(title, "Crocodiles survived");
        assert_eq!(note.as_deref(), Some("They eat little."));
        assert_eq!(capture::title_and_note("\n  First\n\nSecond").1.as_deref(), Some("Second"), "blank lines before the title don't count");
        let long = "word ".repeat(40);
        let (title, note) = capture::title_and_note(&long);
        assert!(title.chars().count() <= 101 && title.ends_with('…'), "{title}");
        assert!(note.is_some(), "nothing lost");
    }

    #[test]
    fn values_are_escaped() {
        let page = pages::draft(&serde_json::json!({ "action": "capture", "text": "<script>x</script> & more", "why": "a \"clash\"" }));
        assert!(page.contains("&lt;script&gt;x&lt;/script&gt; &amp; more"));
        assert!(!page.contains("<script>x"));
        assert!(page.contains(save::COULDNT_SAVE));
    }
}
