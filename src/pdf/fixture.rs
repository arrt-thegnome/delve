//! A small hand-made PDF for tests, written in code so the repo holds no
//! binary and no outside text: three pages of Helvetica with known words,
//! printed page labels `i`, `1`, `2`, a title, a line-end hyphen, a phrase
//! across two lines and an accented word. `pub` (not `#[cfg(test)]`) for
//! the program's tests, like `testdir`. `write_odd` writes a second one
//! whose pages are shown other than as drawn: a crop box, a quarter turn,
//! a tall narrow page, and no label on the first page. `write_gaps` writes
//! a page with glyphs that have no text and a page with no text at all.

use std::path::{Path, PathBuf};

/// The title in its Info dictionary.
pub const TITLE: &str = "Harbour Notes";

/// Each page's size in points (width, height): the third is landscape.
pub const SIZES: [(f32, f32); 3] = [(400.0, 600.0), (400.0, 600.0), (600.0, 400.0)];

/// Each page's lines of text, top down (WinAnsi bytes: `\u{e9}` is é).
pub const LINES: [&[&str]; 3] = [
    &["Preface in roman numerals", "Before the story begins"],
    &["Lantern keepers watch the quiet", "harbour every night. The black-", "mail letters stayed hidden.", "A caf\u{e9} stands by the water."],
    &["Closing words at the end", "Nothing more to say here"],
];

/// The odd fixture's pages as shown (width, height in points): a 400x600
/// page cropped to 250x350, a 400x600 page turned a quarter (600x400), and
/// a 100x1000 strip. Each holds the one word "Lantern".
pub const ODD_SIZES: [(f32, f32); 3] = [(250.0, 350.0), (600.0, 400.0), (100.0, 1000.0)];

/// Writes the fixture as `dir/name` and returns its path.
#[doc(hidden)]
pub fn write(dir: &Path, name: &str) -> PathBuf {
    put(dir, name, bytes(false))
}

/// The same pages with an `/Encrypt` dictionary whose user password isn't
/// empty, so it opens only with a password.
#[doc(hidden)]
pub fn write_locked(dir: &Path, name: &str) -> PathBuf {
    put(dir, name, bytes(true))
}

/// The odd fixture (`ODD_SIZES`): page 1 has no printed label, pages 2
/// and 3 are labelled `1` and `2`.
#[doc(hidden)]
pub fn write_odd(dir: &Path, name: &str) -> PathBuf {
    let word: &[&str] = &["Lantern"];
    let pages = [
        Page { lines: word, media: (400.0, 600.0), at: (150.0, 400.0), extra: "/CropBox [100 150 350 500]", head: "" },
        Page { lines: word, media: (400.0, 600.0), at: (40.0, 540.0), extra: "/Rotate 90", head: "" },
        Page { lines: word, media: (100.0, 1000.0), at: (10.0, 900.0), extra: "", head: "" },
    ];
    // A range with no style is how a PDF leaves pages unlabelled.
    put(dir, name, build(&pages, "/PageLabels << /Nums [0 << >> 1 << /S /D >>] >>", false))
}

/// The fixture's pages with no printed labels at all.
#[doc(hidden)]
pub fn write_unlabelled(dir: &Path, name: &str) -> PathBuf {
    let pages: Vec<Page> = LINES.iter().zip(SIZES).map(|(lines, (w, h))| Page { lines, media: (w, h), at: (40.0, h - 60.0), extra: "", head: "" }).collect();
    put(dir, name, build(&pages, "", false))
}

/// The gaps fixture's first page: a line, then a line whose first two
/// glyphs (byte 0, which its font names with a glyph name that has no
/// letter and gives a width) have no text, so PDFium reads each as U+FFFD.
pub const GAPS_LINES: [&str; 2] = ["Lantern keepers watch", "\u{0}\u{0} stands by the water."];

/// Two pages with gaps in their text: the first `GAPS_LINES` (two glyphs
/// with no text), the second no text at all (a scan's page has none).
/// No printed labels.
#[doc(hidden)]
pub fn write_gaps(dir: &Path, name: &str) -> PathBuf {
    // Every code a width (PDFium takes a code the table leaves out as 0
    // wide), the glyph name for 0 one with no letter.
    let widths = vec!["556"; 256].join(" ");
    let font = format!("/Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [0 /gx00] >> /FirstChar 0 /LastChar 255 /Widths [{widths}] >> >> >>");
    let pages = [
        Page { lines: &GAPS_LINES, media: (400.0, 600.0), at: (40.0, 540.0), extra: &font, head: "" },
        Page { lines: &[], media: (400.0, 600.0), at: (40.0, 540.0), extra: "", head: "" },
    ];
    put(dir, name, build(&pages, "", false))
}

/// The book fixture's title, page size in points, and how many of its
/// pages are front matter (labelled `i`, `ii`, ...; the rest `1`, `2`, ...).
pub const BOOK_TITLE: &str = "The Harbour Book";
pub const BOOK_SIZE: (f32, f32) = (432.0, 648.0);
pub const BOOK_FRONT: usize = 4;

/// A longer made-up book (`fixtures/pdf-library/files/harbour-book.pdf`):
/// `pages` pages of `BOOK_SIZE`, each a heading and paragraphs of made-up
/// text, labelled `i` to `iv`, then `1`, `2`, ...
#[doc(hidden)]
pub fn write_book(dir: &Path, name: &str, pages: usize) -> PathBuf {
    put(dir, name, book_bytes(pages))
}

/// The book fixture's bytes (the same every time), including a clean `/Outlines`
/// bookmark tree with a nested "Front Matter" section and one chapter per body page.
pub fn book_bytes(pages: usize) -> Vec<u8> {
    let texts: Vec<(String, Vec<String>)> = (0..pages).map(book_page).collect();
    let lines: Vec<Vec<&str>> = texts.iter().map(|(_, l)| l.iter().map(String::as_str).collect()).collect();
    let (w, h) = BOOK_SIZE;
    let page_specs: Vec<Page> = texts.iter().zip(&lines).map(|((head, _), lines)| Page { lines, media: (w, h), at: (54.0, h - 72.0), extra: "", head }).collect();
    let labels = format!("/PageLabels << /Nums [0 << /S /r >> {BOOK_FRONT} << /S /D >>] >>");
    let mut outline: Vec<OutlineEntry<'_>> = Vec::new();
    if pages > 0 {
        let front_n = pages.min(BOOK_FRONT);
        let front_kids: Vec<(&str, usize)> = (0..front_n).map(|n| (texts[n].0.as_str(), n)).collect();
        outline.push(OutlineEntry { title: "Front Matter", page: 0, children: front_kids });
        for (n, (head, _)) in texts.iter().enumerate().skip(BOOK_FRONT) {
            outline.push(OutlineEntry { title: head.as_str(), page: n, children: Vec::new() });
        }
    }
    build_titled(&page_specs, &labels, false, BOOK_TITLE, &outline)
}

/// Page `n` (from 0) of the book: its heading and its lines, made up from
/// a few words so the text is the same every time.
fn book_page(n: usize) -> (String, Vec<String>) {
    const WORDS: [&str; 24] = ["the", "harbour", "lantern", "keeper", "tide", "ferry", "rope", "quiet", "water", "night", "boat", "bell", "fog", "pier", "gull", "salt", "light", "wind", "slow", "north", "stone", "chart", "mast", "shore"];
    let head = if n < BOOK_FRONT { ["Contents", "Preface", "A note on the charts", "Acknowledgements"][n].to_string() } else { format!("Chapter {} . The {} {}", n - BOOK_FRONT + 1, WORDS[(n * 5) % 24], WORDS[(n * 7 + 3) % 24]) };
    let mut lines = Vec::new();
    let mut seed = n * 31 + 7;
    for line in 0..30 {
        if line % 8 == 7 {
            lines.push(String::new());
            continue;
        }
        let mut text = String::new();
        while text.len() < 58 {
            seed = (seed * 1103 + 12345) % 9973;
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(WORDS[seed % 24]);
        }
        lines.push(text);
    }
    (head, lines)
}

fn put(dir: &Path, name: &str, bytes: Vec<u8>) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap_or_else(|e| panic!("can't write {}: {e}", path.display()));
    path
}

/// One page: its lines, its media box, where the first line starts (from
/// the bottom left, as PDF counts) and more of its dictionary.
struct Page<'a> {
    lines: &'a [&'a str],
    media: (f32, f32),
    at: (f32, f32),
    extra: &'a str,
    /// A heading drawn larger above the lines (the book's; "" for none),
    /// the lines then smaller.
    head: &'a str,
}

/// The fixture's bytes.
pub fn bytes(locked: bool) -> Vec<u8> {
    let pages: Vec<Page> = LINES.iter().zip(SIZES).map(|(lines, (w, h))| Page { lines, media: (w, h), at: (40.0, h - 60.0), extra: "", head: "" }).collect();
    build(&pages, "/PageLabels << /Nums [0 << /S /r >> 1 << /S /D >>] >>", locked)
}

fn build(pages: &[Page], catalog: &str, locked: bool) -> Vec<u8> {
    build_titled(pages, catalog, locked, TITLE, &[])
}

fn pdf_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '(' | ')' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

struct OutlineEntry<'a> {
    title: &'a str,
    page: usize,
    children: Vec<(&'a str, usize)>,
}

/// A PDF: objects 1 catalog, 2 pages, 3 font, 4 info, then a page and its
/// content stream for each page (5 and 6, 7 and 8, ...), optional `/Outlines`
/// objects, and last the encryption dictionary when locked.
fn build_titled(pages: &[Page], catalog: &str, locked: bool, title: &str, outline: &[OutlineEntry<'_>]) -> Vec<u8> {
    let kids: Vec<String> = (0..pages.len()).map(|n| format!("{} 0 R", 5 + 2 * n)).collect();
    let outline_root = (!outline.is_empty()).then_some(5 + 2 * pages.len());
    let outlines_ref = outline_root.map(|id| format!(" /Outlines {id} 0 R")).unwrap_or_default();
    let mut objects: Vec<Vec<u8>> = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog}{outlines_ref} >>").into_bytes(),
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len()).into_bytes(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec(),
        format!("<< /Title ({title}) >>").into_bytes(),
    ];
    for (n, page) in pages.iter().enumerate() {
        let content = 6 + 2 * n;
        let (w, h) = page.media;
        // (A page whose `extra` names its own resources keeps those.)
        let resources = if page.extra.contains("/Resources") { "" } else { " /Resources << /Font << /F1 3 0 R >> >>" };
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] {}{resources} /Contents {content} 0 R >>", page.extra).into_bytes());
        let mut text = if page.head.is_empty() {
            format!("BT /F1 18 Tf {} {} Td 24 TL", page.at.0, page.at.1).into_bytes()
        } else {
            format!("BT /F1 18 Tf {x} {y} Td ({}) Tj ET BT /F1 11 Tf {x} {} Td 15 TL", page.head, page.at.1 - 40.0, x = page.at.0, y = page.at.1).into_bytes()
        };
        for line in page.lines.iter() {
            text.extend_from_slice(b" (");
            text.extend(line.chars().map(|c| c as u32 as u8));
            text.extend_from_slice(b") Tj T*");
        }
        text.extend_from_slice(b" ET");
        let mut stream = format!("<< /Length {} >>\nstream\n", text.len()).into_bytes();
        stream.extend(text);
        stream.extend_from_slice(b"\nendstream");
        objects.push(stream);
    }
    if let Some(root_id) = outline_root {
        let mut next_id = root_id + 1;
        let mut top_ids = Vec::with_capacity(outline.len());
        let mut kid_ids: Vec<Vec<usize>> = Vec::with_capacity(outline.len());
        let mut total = 0usize;
        for entry in outline {
            top_ids.push(next_id);
            next_id += 1;
            total += 1;
            let mut ids = Vec::with_capacity(entry.children.len());
            for _ in &entry.children {
                ids.push(next_id);
                next_id += 1;
                total += 1;
            }
            kid_ids.push(ids);
        }
        objects.push(format!("<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {total} >>", top_ids[0], top_ids[top_ids.len() - 1]).into_bytes());
        for (i, entry) in outline.iter().enumerate() {
            let page_obj = 5 + 2 * entry.page;
            let mut dict = format!("<< /Title ({}) /Parent {root_id} 0 R /Dest [{page_obj} 0 R /Fit]", pdf_str(entry.title));
            if i > 0 {
                dict.push_str(&format!(" /Prev {} 0 R", top_ids[i - 1]));
            }
            if i + 1 < top_ids.len() {
                dict.push_str(&format!(" /Next {} 0 R", top_ids[i + 1]));
            }
            if !entry.children.is_empty() {
                dict.push_str(&format!(" /First {} 0 R /Last {} 0 R /Count {}", kid_ids[i][0], kid_ids[i][entry.children.len() - 1], entry.children.len()));
            }
            dict.push_str(" >>");
            objects.push(dict.into_bytes());
            for (j, (ktitle, kpage)) in entry.children.iter().enumerate() {
                let kpage_obj = 5 + 2 * kpage;
                let mut kdict = format!("<< /Title ({}) /Parent {} 0 R /Dest [{kpage_obj} 0 R /Fit]", pdf_str(ktitle), top_ids[i]);
                if j > 0 {
                    kdict.push_str(&format!(" /Prev {} 0 R", kid_ids[i][j - 1]));
                }
                if j + 1 < entry.children.len() {
                    kdict.push_str(&format!(" /Next {} 0 R", kid_ids[i][j + 1]));
                }
                kdict.push_str(" >>");
                objects.push(kdict.into_bytes());
            }
        }
    }
    if locked {
        let fill = |b: u8| (0..32).map(|i| format!("{:02x}", b.wrapping_add(i * 7))).collect::<String>();
        objects.push(format!("<< /Filter /Standard /V 1 /R 2 /O <{}> /U <{}> /P -4 >>", fill(0x31), fill(0x5a)).into_bytes());
    }
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        out.extend(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).into_bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").into_bytes());
    }
    let encrypt = if locked { format!(" /Encrypt {} 0 R /ID [<{id}> <{id}>]", objects.len(), id = "0123456789abcdef0123456789abcdef") } else { String::new() };
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R /Info 4 0 R{encrypt} >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).into_bytes());
    out
}
