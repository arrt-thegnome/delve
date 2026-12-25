use super::*;
use crate::testdir::TestDir;
use std::path::Path;

/// The fixture, opened (a missing PDFium fails here with get-pdfium's sentence).
fn fixture(name: &str) -> (TestDir, Pdf) {
    let dir = TestDir::new(&format!("pdf-{name}"));
    let path = fixture::write(&dir, "f.pdf");
    let pdf = Pdf::open(&path).unwrap_or_else(|e| panic!("{e}"));
    (dir, pdf)
}

fn exists_in(files: &[PathBuf]) -> impl Fn(&Path) -> bool + '_ {
    move |p: &Path| files.iter().any(|f| f == p)
}

/// Case 1, the lookup: DELVE_PDFIUM wins, a missing one is refused by name, the
/// per-user folder next, then the system's, then the get-pdfium sentence.
#[test]
fn the_library_lookup_goes_variable_user_folder_system() {
    let data = TestDir::new("pdf-lookup");
    let name = pdfium_render::prelude::Pdfium::pdfium_platform_library_name();
    // XDG_DATA_HOME is the test folder: Delve's data folder is in it.
    let delve_data = crate::config::data_dir_from(Some(data.as_os_str()), Path::new("/home/nobody"));
    let user = user_folder(&delve_data).join(&name);
    assert!(user.starts_with(data.path()), "under XDG_DATA_HOME: {}", user.display());
    let data = delve_data;
    let own = PathBuf::from("/opt/mine/libpdfium.so");
    let never = &mut || panic!("the system isn't tried when a file is found");

    // The variable names a file that's there: it wins over the user folder.
    let both = [own.clone(), user.clone()];
    assert_eq!(locate(Some(own.as_os_str()), &data, &exists_in(&both), never), Ok(Source::File(own.clone())));
    // The variable names a file that isn't there: refused, naming it.
    let err = locate(Some(OsStr::new("/nowhere/libpdfium.so")), &data, &exists_in(&both), never).unwrap_err();
    assert!(err.contains("/nowhere/libpdfium.so") && err.contains("DELVE_PDFIUM"), "{err}");
    // No variable: the user folder.
    let only_user = [user.clone()];
    assert_eq!(locate(None, &data, &exists_in(&only_user), never), Ok(Source::File(user.clone())));
    // An empty variable counts as none.
    assert_eq!(locate(Some(OsStr::new("")), &data, &exists_in(&only_user), never), Ok(Source::File(user)));
    // Nothing in the folder: the system's, when it loads.
    assert_eq!(locate(None, &data, &exists_in(&[]), &mut || true), Ok(Source::System));
    // Nothing anywhere: the sentence with the fix.
    assert_eq!(locate(None, &data, &exists_in(&[]), &mut || false), Err(MISSING.to_string()));
    assert_eq!(MISSING, "PDFium isn't installed: run scripts/get-pdfium (about 4 MB, once).");
}

/// Case 2: the fixture opens: 3 pages, its title, labels i, 1, 2 and each size.
#[test]
fn the_fixture_opens_with_pages_title_labels_and_sizes() {
    let _pdf = test_lock();
    let (_dir, pdf) = fixture("open");
    assert_eq!(pdf.pages(), 3);
    assert_eq!(pdf.title().as_deref(), Some(fixture::TITLE));
    let labels: Vec<Option<String>> = (1..=3).map(|p| pdf.label(p).unwrap()).collect();
    assert_eq!(labels, [Some("i".to_string()), Some("1".to_string()), Some("2".to_string())]);
    for (page, size) in (1..=3).zip(fixture::SIZES) {
        assert_eq!(pdf.size(page).unwrap(), size, "page {page}");
    }
    assert!(pdf.size(4).is_err() && pdf.label(0).is_err());
}

/// Case 3: a page's text holds its words; page 0 and 4 are refused in words.
#[test]
fn text_reads_a_page_and_refuses_pages_out_of_range() {
    let _pdf = test_lock();
    let (_dir, pdf) = fixture("text");
    let text = pdf.text(2).unwrap();
    for word in ["Lantern keepers", "harbour every night", "The black-\nmail letters", "hidden"] {
        assert!(text.contains(word), "{word:?} in {text:?}");
    }
    assert!(!text.contains("Preface"), "page 1's words aren't on page 2");
    for page in [0, 4] {
        let err = pdf.text(page).unwrap_err();
        assert!(err.contains(&format!("no page {page}")) && err.contains("1 to 3"), "{err}");
    }
    let chars = pdf.chars(2).unwrap();
    assert!(chars.iter().any(|c| c.c == 'L' && c.rect.is_some()), "chars carry their boxes");
}

/// Case 4, rendering: widths 16 to 8192, the page's aspect, white paper, dark text.
#[test]
fn render_keeps_the_aspect_on_white_paper_with_dark_text() {
    let _pdf = test_lock();
    let (_dir, pdf) = fixture("render");
    for width in [16, 8192] {
        let image = pdf.render(1, width).unwrap_or_else(|e| panic!("{width}: {e}"));
        assert_eq!(image.width, width);
    }
    for width in [15, 8193, 0] {
        let err = pdf.render(1, width).unwrap_err();
        assert!(err.contains("16 to 8192"), "{width}: {err}");
    }
    let image = pdf.render(2, 600).unwrap();
    assert_eq!((image.width, image.height), (600, 900), "400x600 pt at 600 px wide");
    assert_eq!(image.bytes.len(), 600 * 900 * 4);
    let landscape = pdf.render(3, 600).unwrap();
    assert_eq!((landscape.width, landscape.height), (600, 400));
    let pixel = |x: u32, y: u32| {
        let i = ((y * image.width + x) * 4) as usize;
        &image.bytes[i..i + 4]
    };
    assert_eq!(pixel(2, 2), [255, 255, 255, 255], "white paper");
    let hits = pdf.find("Lantern").unwrap();
    let b = hits[0].boxes[0];
    let scale = 600.0 / 400.0;
    let dark = (b.left as u32..b.right as u32).flat_map(|x| (b.top as u32..b.bottom as u32).map(move |y| (x, y))).any(|(x, y)| {
        let p = pixel((x as f32 * scale) as u32, (y as f32 * scale) as u32);
        (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3 < 128
    });
    assert!(dark, "some pixel under Lantern's box is dark: {b:?}");
}

/// Case 5, find: page and label, case and accents, a line-end hyphen, a phrase
/// across a line, and nothing.
#[test]
fn find_matches_case_accents_hyphens_and_lines() {
    let _pdf = test_lock();
    let (_dir, pdf) = fixture("find");
    let hits = pdf.find("Lantern").unwrap();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!((hits[0].page, hits[0].label.as_deref()), (2, Some("1")));
    let b = hits[0].boxes[0];
    assert!(hits[0].boxes.len() == 1 && 0.0 <= b.left && b.left < b.right && b.right <= 400.0 && 0.0 <= b.top && b.top < b.bottom && b.bottom <= 600.0, "{b:?}");
    assert!(b.top < 100.0, "top-left origin: the first line is near the top: {b:?}");
    assert_eq!(pdf.find("LANTERN keepers").unwrap().len(), 1, "case");
    let cafe = pdf.find("CAFE").unwrap();
    assert_eq!(cafe.len(), 1, "a missing accent");
    assert_eq!(pdf.find("café").unwrap(), cafe, "the accent as written");
    let split = pdf.find("blackmail letters").unwrap();
    assert_eq!(split.len(), 1, "a line-end hyphen joins: {split:?}");
    assert_eq!(split[0].boxes.len(), 2, "on two lines");
    let across = pdf.find("the quiet   harbour").unwrap();
    assert_eq!(across.len(), 1, "whitespace runs are one space: {across:?}");
    assert_eq!(across[0].boxes.len(), 2, "a hit across a line has two boxes");
    assert!(across[0].boxes[0].top < across[0].boxes[1].top, "first line first");
    assert!(pdf.find("zeppelin").unwrap().is_empty());
    assert!(pdf.find("   ").unwrap_err().contains("words"));
}

/// Case 6, refusals in words: no file, not a PDF, cut in half, a password.
#[test]
fn bad_files_are_refused_in_words() {
    let _pdf = test_lock();
    let dir = TestDir::new("pdf-bad");
    let err = Pdf::open(&dir.join("gone.pdf")).err().unwrap();
    assert!(err.contains("no file") && err.contains("gone.pdf"), "{err}");
    std::fs::write(dir.join("notes.pdf"), "just some text\n").unwrap();
    let err = Pdf::open(&dir.join("notes.pdf")).err().unwrap();
    assert!(err.contains("isn't a PDF"), "{err}");
    let whole = fixture::bytes(false);
    std::fs::write(dir.join("half.pdf"), &whole[..whole.len() / 2]).unwrap();
    // PDFium repairs some damage: a half that opens anyway reads or
    // refuses each page in words, and never panics.
    match Pdf::open(&dir.join("half.pdf")) {
        Err(err) => assert!(err.contains("damaged"), "{err}"),
        Ok(pdf) => {
            for page in 1..=pdf.pages() {
                let _ = (pdf.text(page), pdf.render(page, 100), pdf.find("harbour"));
            }
        }
    }
    std::fs::write(dir.join("stub.pdf"), "%PDF-1.4\n%%EOF\n").unwrap();
    let err = Pdf::open(&dir.join("stub.pdf")).err().unwrap();
    assert!(err.contains("damaged"), "{err}");
    let locked = fixture::write_locked(&dir, "locked.pdf");
    let err = Pdf::open(&locked).err().unwrap();
    assert!(err.contains("password"), "{err}");
}

/// Review round 1: every refusal is one line of words, never PDFium's
/// error dumped in Rust's debug form; a cut PDFium can't repair is refused,
/// and a cut it repairs reads or refuses each page in one line.
#[test]
fn every_refusal_is_one_plain_line() {
    let _pdf = test_lock();
    use pdfium_render::prelude::{PdfiumError, PdfiumInternalError};
    let plain = |w: &str| !w.is_empty() && !w.contains('\n') && !w.contains('{') && !w.contains("::") && !w.contains("Error");
    for e in [
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FormatError),
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FileError),
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PageError),
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::Unknown),
        PdfiumError::PageIndexOutOfBounds,
        PdfiumError::IoError(std::io::Error::other("first\nsecond")),
    ] {
        let words = error_words(&e);
        assert!(plain(&words), "{e:?} reads {words:?}");
    }
    assert_eq!(error_words(&PdfiumError::PageIndexOutOfBounds), "page index out of bounds");
    assert_eq!(error_words(&PdfiumError::IoError(std::io::Error::other("first\nsecond"))), "first second");

    let dir = TestDir::new("pdf-one-line");
    let whole = fixture::bytes(false);
    std::fs::write(dir.join("head.pdf"), &whole[..64]).unwrap();
    let err = Pdf::open(&dir.join("head.pdf")).err().expect("64 bytes of a PDF don't open");
    assert!(err.contains("damaged") && !err.contains('\n'), "{err:?}");
    for cut in [whole.len() / 4, whole.len() / 2, whole.len() * 3 / 4] {
        std::fs::write(dir.join("cut.pdf"), &whole[..cut]).unwrap();
        match Pdf::open(&dir.join("cut.pdf")) {
            Err(err) => assert!(!err.contains('\n'), "cut at {cut}: {err:?}"),
            Ok(pdf) => {
                for page in 1..=pdf.pages() {
                    for result in [pdf.text(page).map(drop), pdf.render(page, 100).map(drop), pdf.chars(page).map(drop), pdf.label(page).map(drop)] {
                        if let Err(err) = result {
                            assert!(!err.contains('\n'), "cut at {cut}, page {page}: {err:?}");
                        }
                    }
                }
            }
        }
    }
    for err in [pdf_err(Pdf::open(&dir.join("gone.pdf"))), pdf_err(Pdf::open(&fixture::write_locked(&dir, "locked.pdf")))] {
        assert!(!err.contains('\n'), "{err:?}");
    }
}

fn pdf_err(result: Result<Pdf, String>) -> String {
    result.err().expect("refused")
}

/// Review round 1: on a cropped page, a page turned a quarter and a tall
/// strip, each box sits where the word is drawn: inside the page as shown,
/// over the word's ink, and every dark pixel of the picture inside it.
#[test]
fn boxes_line_up_with_the_drawn_page_when_cropped_or_turned() {
    let _pdf = test_lock();
    let dir = TestDir::new("pdf-odd");
    let pdf = Pdf::open(&fixture::write_odd(&dir, "odd.pdf")).unwrap_or_else(|e| panic!("{e}"));
    let hits = pdf.find("Lantern").unwrap();
    assert_eq!(hits.iter().map(|h| h.page).collect::<Vec<_>>(), [1, 2, 3], "{hits:?}");
    for (hit, (w, h)) in hits.iter().zip(fixture::ODD_SIZES) {
        let page = hit.page;
        assert_eq!(pdf.size(page).unwrap(), (w, h), "page {page} as shown");
        assert_eq!(hit.boxes.len(), 1, "page {page}: {hit:?}");
        let b = hit.boxes[0];
        assert!(0.0 <= b.left && b.left < b.right && b.right <= w && 0.0 <= b.top && b.top < b.bottom && b.bottom <= h, "page {page}: {b:?} inside {w}x{h}");
        let first = pdf.chars(page).unwrap().into_iter().find(|c| c.c == 'L').and_then(|c| c.rect).expect("L has a box");
        assert!(first.left >= b.left - 0.01 && first.right <= b.right + 0.01 && first.top >= b.top - 0.01 && first.bottom <= b.bottom + 0.01, "page {page}: chars use the same boxes: {first:?} in {b:?}");
        let image = pdf.render(page, 500).unwrap();
        let scale = image.width as f32 / w;
        let (mut inside, mut outside) = (0, 0);
        for y in 0..image.height {
            for x in 0..image.width {
                let i = ((y * image.width + x) * 4) as usize;
                let p = &image.bytes[i..i + 3];
                if (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3 >= 128 {
                    continue;
                }
                let (px, py) = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
                if px >= b.left - 2.0 && px <= b.right + 2.0 && py >= b.top - 2.0 && py <= b.bottom + 2.0 {
                    inside += 1;
                } else {
                    outside += 1;
                }
            }
        }
        assert!(inside > 0 && outside == 0, "page {page}: {inside} dark pixels in {b:?}, {outside} outside it");
    }
}

/// Review round 1: a page is drawn at most 16384 pixels tall, so a tall
/// strip at a wide width is refused in words, not given gigabytes.
#[test]
fn render_refuses_a_picture_taller_than_the_cap() {
    let _pdf = test_lock();
    let dir = TestDir::new("pdf-tall");
    let pdf = Pdf::open(&fixture::write_odd(&dir, "odd.pdf")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(MAX_HEIGHT, 16384);
    // The strip is 100x1000 pt: ten times as tall as wide.
    let image = pdf.render(3, 1638).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((image.width, image.height), (1638, 16380));
    for width in [1639, 8192] {
        let err = pdf.render(3, width).err().unwrap_or_else(|| panic!("{width} px wide drew"));
        assert!(err.contains("16384") && err.contains("--width") && !err.contains('\n'), "{width}: {err}");
    }
    let (_dir, plain) = fixture("tall-plain");
    assert_eq!(plain.render(1, 8192).unwrap().height, 12288, "an ordinary page at the widest still draws");
}

/// The gaps fixture: page 1's two unmapped glyphs read U+FFFD, each with a
/// box; page 2 has no characters.
#[test]
fn the_gaps_fixture_has_glyphs_without_text_and_a_page_without_any() {
    let _pdf = test_lock();
    let dir = TestDir::new("pdf-gaps");
    let pdf = Pdf::open(&fixture::write_gaps(&dir, "g.pdf")).unwrap_or_else(|e| panic!("{e}"));
    let chars = pdf.chars(1).unwrap();
    let unknown: Vec<&Char> = chars.iter().filter(|c| c.c == '\u{fffd}').collect();
    assert_eq!(unknown.len(), 2, "{chars:?}");
    assert!(unknown.iter().all(|c| c.rect.is_some()), "each has a box: {unknown:?}");
    assert!(pdf.chars(2).unwrap().is_empty(), "page 2 has no text");
}

/// Case 1 (10.2d-2): `Pdf::outline` reads bookmarks (titles, 1-based pages,
/// nested child depth >= 1) from `book_bytes(24)` and returns empty for a PDF
/// without `/Outlines` (`write_unlabelled`).
#[test]
fn outline_reads_book_bookmarks_and_empty_for_unlabelled() {
    let _pdf = test_lock();
    let dir = TestDir::new("pdf-outline");
    let book_path = fixture::write_book(&dir, "book.pdf", 24);
    let book = Pdf::open(&book_path).unwrap_or_else(|e| panic!("{e}"));
    let items = book.outline();
    assert!(!items.is_empty(), "book_bytes(24) must carry a non-empty /Outlines tree");
    assert!(items.iter().any(|i| i.depth == 0), "must have top-level items: {items:?}");
    assert!(items.iter().any(|i| i.depth >= 1), "must have nested child bookmarks: {items:?}");
    assert!(items.iter().any(|i| i.title == "Preface" && i.page == Some(2) && i.depth >= 1), "Preface child at page 2: {items:?}");
    assert!(items.iter().any(|i| i.title.starts_with("Chapter 1") && i.page == Some(5) && i.depth == 0), "Chapter 1 at page 5: {items:?}");
    assert!(items.iter().any(|i| i.title.starts_with("Chapter 5") && i.page == Some(9) && i.depth == 0), "Chapter 5 at page 9: {items:?}");
    assert!(items.iter().all(|i| !i.title.trim().is_empty()), "no blank titles");

    let plain_path = fixture::write_unlabelled(&dir, "plain.pdf");
    let plain = Pdf::open(&plain_path).unwrap_or_else(|e| panic!("{e}"));
    assert!(plain.outline().is_empty(), "PDF without /Outlines returns empty Vec");
}

/// Case 1 (10.2c-4): `Pdf::find_page` returns the same hits per page as
/// `Pdf::find` and refuses page 0 and page M+1 in words.
#[test]
fn find_page_matches_find_and_refuses_out_of_range() {
    let _pdf = test_lock();
    let (_dir, pdf) = fixture("find-page");
    assert!(FindQuery::parse("   ").is_err(), "empty query refused in words");
    for words in ["Lantern", "blackmail", "cafe", "the"] {
        let q = FindQuery::parse(words).unwrap_or_else(|e| panic!("{words}: {e}"));
        let mut by_page = Vec::new();
        for p in 1..=pdf.pages() {
            by_page.extend(pdf.find_page(p, &q).unwrap_or_else(|e| panic!("page {p}: {e}")));
        }
        let whole = pdf.find(words).unwrap();
        assert_eq!(by_page, whole, "{words}: find_page matches find");
    }
    let q = FindQuery::parse("Lantern").unwrap();
    for bad in [0, pdf.pages() + 1] {
        let err = pdf.find_page(bad, &q).unwrap_err();
        assert!(err.contains(&format!("no page {bad}")) && err.contains("1 to 3"), "{err}");
    }
}
