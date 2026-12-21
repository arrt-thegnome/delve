use super::links_in;
use crate::web::only_web;

/// Case 1: the web links in real source lines, in the order written.
#[test]
fn a_source_lines_links_in_the_order_written() {
    let cases: [(&str, &[&str]); 4] = [
        (
            "National Security Archive Electronic Briefing Book No. 75 (Oct 31 2002), https://nsarchive2.gwu.edu/NSAEBB/NSAEBB75/ [primary / archival] (read: excerpts)",
            &["https://nsarchive2.gwu.edu/NSAEBB/NSAEBB75/"],
        ),
        (
            "Arms Control Today (Oct 2017), https://www.armscontrol.org/act/2017-10/news-briefs/man-who-saved-world-dies-77, with National Security Archive EBB No. 426, https://nsarchive2.gwu.edu/NSAEBB/NSAEBB426/ [secondary & archival] (read: full)",
            &["https://www.armscontrol.org/act/2017-10/news-briefs/man-who-saved-world-dies-77", "https://nsarchive2.gwu.edu/NSAEBB/NSAEBB426/"],
        ),
        ("The verses on Quran.com. https://quran.com/4/171 and https://quran.com/5/73", &["https://quran.com/4/171", "https://quran.com/5/73"]),
        ("A newspaper piece (the old wp-srv URL failed to fetch) (read: refused)", &[]),
    ];
    for (line, want) in cases {
        assert_eq!(links_in(line), want, "{line}");
    }
}

#[test]
fn a_link_ends_where_the_words_round_it_start() {
    for (line, want) in [
        ("(https://a.example/x)", "https://a.example/x"),
        ("[a page](http://a.example/x) and more", "http://a.example/x"),
        ("<https://a.example/x>", "https://a.example/x"),
        ("see https://a.example/x.", "https://a.example/x"),
        ("see https://a.example/x;", "https://a.example/x"),
        ("see https://a.example/x.:", "https://a.example/x"),
        ("https://a.example/x\tnext", "https://a.example/x"),
        // A quote round the link isn't part of it (a real source line).
        ("its description opens \"Update: posted here: https://www.youtube.com/watch?v=Z6_ENp_fO_Y\" (yt-dlp)", "https://www.youtube.com/watch?v=Z6_ENp_fO_Y"),
        ("\u{201c}https://a.example/x\u{201d} he said", "https://a.example/x"),
        // Nor is a code mark.
        ("a copy at `https://a.example/x/` (read: full)", "https://a.example/x/"),
        // A `)` the link itself opened stays in it (a real source line);
        // one it didn't open ends it.
        ("https://www.oalj.dol.gov/DECISIONS/GROVE_2006SOX00099_(JUL_02_2007)_111537_CADEC_SD.PDF [primary]", "https://www.oalj.dol.gov/DECISIONS/GROVE_2006SOX00099_(JUL_02_2007)_111537_CADEC_SD.PDF"),
        ("(see https://a.example/wiki/Thing_(1962))", "https://a.example/wiki/Thing_(1962)"),
        ("(see https://a.example/a(b)", "https://a.example/a(b)"),
        ("https://web.example/2020/https://a.example/x end", "https://web.example/2020/https://a.example/x"),
    ] {
        assert_eq!(links_in(line), [want], "{line}");
    }
}

/// Only `http://` and `https://` are links, one that names no site isn't,
/// and one written twice is one link.
#[test]
fn what_isnt_a_web_link_is_never_one() {
    for line in ["ftp://a.example/x", "file:///etc/passwd", "www.a.example/x", "https:/a.example", "https://", "http:// a.example", "https:///x", "an http link", "HTTPS://A.EXAMPLE", ""] {
        assert_eq!(links_in(line), Vec::<String>::new(), "{line}");
    }
    assert_eq!(links_in("https://a.example/x, again https://a.example/x"), ["https://a.example/x"]);
    assert!(links_in("http://a.example ftp://b.example https://c.example").iter().all(|l| only_web(l).is_ok()));
}
