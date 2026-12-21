use crate::text::{is_safe_web_url, url_host, TextEngine, LINK_CLOSE, LINK_OPEN};
use crate::theme::Theme;
use delve_base::marks::link_mark;

#[test]
fn safe_web_url_allows_only_http_and_https() {
    assert_eq!(is_safe_web_url("https://example.com/a?b=1#c").as_deref(), Some("https://example.com/a?b=1#c"));
    assert_eq!(is_safe_web_url("  http://example.com  ").as_deref(), Some("http://example.com"));
    assert_eq!(is_safe_web_url("HTTPS://Example.Org/Path").as_deref(), Some("HTTPS://Example.Org/Path"));
    assert_eq!(url_host("https://docs.example.com/a/b"), "docs.example.com");
    assert_eq!(url_host("http://example.org:8080/x"), "example.org:8080");

    for bad in [
        "",
        "   ",
        "javascript:alert(1)",
        "JAVASCRIPT:alert(1)",
        "file:///etc/passwd",
        "data:text/html,<script>alert(1)</script>",
        "/etc/passwd",
        "relative/path.md",
        "https://",
        "http://",
        "https://example.com/a\nb",
        "https://example.com/with space",
        "mailto:test@example.com",
        "ftp://example.com/file",
    ] {
        assert!(is_safe_web_url(bad).is_none(), "must reject unsafe or invalid URL: {bad:?}");
    }
}

#[test]
fn markdown_populates_line_and_glyph_geometry_across_wraps_unicode_and_lists() {
    let mut engine = TextEngine::new();
    let theme = Theme::dark();
    let md = "Café résumé naïve words that wrap cleanly across narrow columns.\n\n- First list item\n- Second list item\n";
    let pieces = engine.markdown(md, 160.0, 15.5, &theme);
    assert_eq!(pieces.len(), 3, "paragraph + two list items");

    // Paragraph wraps into multiple visual lines and rejoins to the exact original text.
    assert!(pieces[0].lines.len() >= 2, "narrow width must wrap paragraph into 2+ lines");
    let mut rejoined = String::new();
    for line in &pieces[0].lines {
        assert!(!line.glyphs.is_empty(), "every non-empty visual line has glyph spans");
        for g in &line.glyphs {
            assert!(g.start <= g.end && g.end <= line.text.len());
            assert!(line.text.is_char_boundary(g.start) && line.text.is_char_boundary(g.end));
        }
        rejoined.push_str(&line.text);
        rejoined.push_str(&line.after);
    }
    assert_eq!(rejoined, "Café résumé naïve words that wrap cleanly across narrow columns.");

    // List items also carry line geometry.
    assert_eq!(pieces[1].lines[0].text, "First list item");
    assert_eq!(pieces[2].lines[0].text, "Second list item");
}

#[test]
fn markdown_url_links_parse_safely_and_never_collide_with_wiki_links_or_code() {
    let mut engine = TextEngine::new();
    let theme = Theme::dark();

    // 1. Safe http/https Markdown links emit visible label text (not raw syntax) + UrlBox.
    let md = "Read [Source Paper](https://example.com/a) and [Mirror](http://example.org/b).";
    let pieces = engine.markdown(md, 600.0, 15.5, &theme);
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].lines[0].text, "Read Source Paper and Mirror.");
    assert!(pieces[0].links.is_empty(), "web URLs must not appear in wiki links");
    assert_eq!(pieces[0].urls.len(), 2);
    assert_eq!(pieces[0].urls[0].url, "https://example.com/a");
    assert_eq!(pieces[0].urls[1].url, "http://example.org/b");
    assert!(pieces[0].urls[0].rect[2] > 20.0 && pieces[0].urls[0].rect[3] > 10.0);
    assert!(pieces[0].urls[1].rect[0] > pieces[0].urls[0].rect[0]);

    // 2. Unsafe schemes are rejected and emit zero UrlBoxes.
    let unsafe_md = "[js](javascript:alert(1)) [file](file:///etc/passwd) [data](data:text/html,hi) [rel](/etc/passwd)";
    let unsafe_pieces = engine.markdown(unsafe_md, 600.0, 15.5, &theme);
    assert_eq!(unsafe_pieces.len(), 1);
    assert!(unsafe_pieces[0].urls.is_empty(), "unsafe URL schemes must never emit UrlBoxes");
    assert_eq!(unsafe_pieces[0].lines[0].text, "js file data rel");

    // 3. Markdown links inside inline code and fenced code blocks stay plain literal text.
    let code_md = "Inline `[x](https://a.example)` stays code.\n\n```\n[y](https://b.example)\n```\n";
    let code_pieces = engine.markdown(code_md, 600.0, 15.5, &theme);
    assert!(code_pieces.iter().all(|p| p.urls.is_empty()), "links inside code must not emit UrlBoxes");
    assert!(code_pieces[0].lines[0].text.contains("[x](https://a.example)"));
    assert!(code_pieces[1].lines[0].text.contains("[y](https://b.example)"));

    // 4. Adjacent [[Wiki Link]] and [External](https://example.com) keep independent hit boxes.
    let mixed = format!("See {LINK_OPEN}{}Wiki Link{LINK_CLOSE} and [External](https://example.com) here.", link_mark(0));
    let mixed_pieces = engine.markdown(&mixed, 600.0, 15.5, &theme);
    assert_eq!(mixed_pieces.len(), 1);
    assert_eq!(mixed_pieces[0].lines[0].text, "See Wiki Link and External here.");
    assert_eq!(mixed_pieces[0].links.len(), 1, "wiki link box preserved");
    assert_eq!(mixed_pieces[0].links[0].0, 0, "wiki link index preserved");
    assert_eq!(mixed_pieces[0].urls.len(), 1, "web URL box preserved");
    assert_eq!(mixed_pieces[0].urls[0].url, "https://example.com");
    let wiki_r = mixed_pieces[0].links[0].1;
    let url_r = mixed_pieces[0].urls[0].rect;
    assert!(
        wiki_r[0] + wiki_r[2] < url_r[0],
        "wiki box {wiki_r:?} and URL box {url_r:?} must not overlap or collide"
    );
}
