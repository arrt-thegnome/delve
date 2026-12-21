//! The phone app as an installable web app (Dec 1 2026): served over HTTPS
//! by the Cloudflare tunnel at its own name, behind Access. Android installs
//! it only with a manifest, icons and a service worker, and lists it in the
//! share menu through the manifest's `share_target`.

mod common;

use common::*;
use serde_json::json;

const PUBLIC: &str = "https://delve.example";

#[test]
fn the_manifest_is_open_and_says_how_to_install() {
    let scratch = Scratch::new("pwa-manifest");
    let server = scratch.start();
    // Open without a session, like style.css: Access guards the name, and
    // the manifest holds nothing from the library.
    let answer = request(server.addr(), "GET", "/manifest.webmanifest", &[], "");
    assert_eq!(answer.status, 200, "{answer:?}");
    assert_eq!(answer.header("content-type"), Some("application/manifest+json"));
    let manifest = answer.json();
    assert_eq!(manifest["name"], "Delve");
    assert_eq!(manifest["start_url"], "/");
    assert_eq!(manifest["scope"], "/");
    assert_eq!(manifest["display"], "standalone");
    let icons = manifest["icons"].as_array().expect("icons");
    for size in ["192x192", "512x512"] {
        assert!(icons.iter().any(|i| i["sizes"] == size && i["type"] == "image/png" && i["purpose"].as_str().unwrap_or("any").contains("any")), "an any-purpose {size} icon: {icons:?}");
    }
    assert!(icons.iter().any(|i| i["purpose"] == "maskable"), "a maskable icon for Android's round launcher: {icons:?}");
    // In the share menu: Share from X lands in Capture, under its own names
    // (`title` on /capture is the parent's).
    let share = &manifest["share_target"];
    assert_eq!(share["action"], "/capture");
    assert_eq!(share["method"], "GET");
    assert_eq!(share["params"], json!({ "title": "share_title", "text": "share_text", "url": "share_url" }));
    server.stop();
}

#[test]
fn the_icons_the_service_worker_and_the_offline_page_are_served() {
    let scratch = Scratch::new("pwa-files");
    let server = scratch.start();
    for icon in ["/static/icon-192.png", "/static/icon-512.png", "/static/icon-maskable.png"] {
        let answer = request(server.addr(), "GET", icon, &[], "");
        assert_eq!(answer.status, 200, "{icon}");
        assert_eq!(answer.header("content-type"), Some("image/png"), "{icon}");
        assert!(answer.body.contains("PNG") && answer.body.contains("IHDR"), "{icon} is a PNG");
    }
    let worker = request(server.addr(), "GET", "/sw.js", &[], "");
    assert_eq!(worker.status, 200);
    assert_eq!(worker.header("content-type"), Some("text/javascript; charset=utf-8"));
    assert!(worker.body.contains("addEventListener('fetch'"), "Chrome installs only with a fetch handler");
    let offline = request(server.addr(), "GET", "/offline", &[], "");
    assert_eq!(offline.status, 200);
    assert!(offline.body.contains("can't reach"), "{offline:?}");
    assert!(!offline.body.contains("Not paired"));
    server.stop();
}

#[test]
fn every_page_links_the_manifest_with_its_cookie() {
    let scratch = Scratch::new("pwa-links");
    let server = scratch.start();
    let phone = Phone::pair(&scratch, &server);
    // `use-credentials`: without the cookie, Access turns the manifest's
    // fetch into a sign-in page and Chrome can't install.
    let link = r#"<link rel="manifest" href="/manifest.webmanifest" crossorigin="use-credentials">"#;
    for path in ["/", "/capture", "/review", &format!("/page/{QUESTION}")] {
        let answer = phone.get(path);
        assert!(answer.body.contains(link), "{path} links the manifest");
        assert!(answer.body.contains(r#"<meta name="theme-color""#), "{path} has a theme colour");
    }
    let unpaired = request(server.addr(), "GET", "/", &[], "");
    assert!(unpaired.body.contains(link), "the not-paired page too");
    let csp = phone.get("/").header("content-security-policy").unwrap().to_string();
    assert!(csp.contains("manifest-src 'self'"), "default-src 'none' would block the manifest: {csp}");
    assert!(csp.contains("worker-src 'self'"), "{csp}");
    let app = phone.get("/static/app.js");
    assert!(app.body.contains("serviceWorker.register('/sw.js'"), "every page registers the worker");
    server.stop();
}

#[test]
fn a_write_from_the_public_https_name_is_accepted() {
    let scratch = Scratch::new("pwa-origin");
    let mut config = scratch.config();
    config.origins = vec![PUBLIC.into()];
    let server = delve_web::start(config).expect("the server starts");
    let phone = Phone::pair(&scratch, &server);
    let body = json!({ "id": MAMMALS }).to_string();
    let foreign = request(phone.addr, "POST", "/api/keep", &[("Cookie", &phone.cookie), ("Origin", "https://evil.example")], &body);
    assert_eq!(foreign.status, 400, "{foreign:?}");
    assert!(foreign.json()["refused"].as_str().is_some_and(|w| w.contains(PUBLIC)), "the refusal names the public address: {foreign:?}");
    let public = request(phone.addr, "POST", "/api/keep", &[("Cookie", &phone.cookie), ("Origin", PUBLIC), ("Content-Type", "application/json")], &body);
    assert_eq!(public.status, 200, "{public:?}");
    assert!(!scratch.page_text(MAMMALS).unwrap().contains("from: agent"), "kept");
    // The tunnel address still writes.
    let own = phone.post("/api/keep", json!({ "id": DUST }));
    assert_eq!(own.status, 200, "{own:?}");
    server.stop();
}
