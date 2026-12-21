//! `delve pdf`'s four forms, as lines: what the PDF holds, its text, the
//! hits of a find, a page written to a PNG.

use std::path::Path;

use delve::pdf::{Hit, Pdf};

use super::PdfOptions;

/// "page 3 (p. 1)", or "page 3" when it has no printed label.
fn page_words(page: usize, label: Option<&str>) -> String {
    match label {
        Some(label) => format!("page {page} (p. {label})"),
        None => format!("page {page}"),
    }
}

/// A size in points: whole when it's whole, else one decimal.
fn points(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 { format!("{:.0}", v.round()) } else { format!("{v:.1}") }
}

/// `delve pdf FILE`.
pub fn info(pdf: &Pdf, path: &Path) -> Result<Vec<String>, String> {
    let pages = pdf.pages();
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = vec![name, format!("  {pages} page{}", if pages == 1 { "" } else { "s" })];
    out.push(format!("  title: {}", pdf.title().unwrap_or_else(|| "none".into())));
    if pages > 0 {
        let (w, h) = pdf.size(1)?;
        out.push(format!("  first page: {} x {} pt", points(w), points(h)));
        out.push(labels(pdf, pages)?);
    }
    let size = std::fs::metadata(path).map(|m| m.len()).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    out.push(format!("  file: {}", crate::cli::files::size_words(size)));
    Ok(out)
}

/// The printed labels' line: the first labelled page's and the last's,
/// with the pages they run over when that isn't every page (a cover or
/// an index with none). Looks from each end until it meets a label.
fn labels(pdf: &Pdf, pages: usize) -> Result<String, String> {
    let mut first = None;
    for page in 1..=pages {
        if let Some(label) = pdf.label(page)? {
            first = Some((page, label));
            break;
        }
    }
    let Some((a, from)) = first else {
        return Ok("  printed page labels: none (pages go by number)".into());
    };
    let mut last = (a, from.clone());
    for page in (a..=pages).rev() {
        if let Some(label) = pdf.label(page)? {
            last = (page, label);
            break;
        }
    }
    let (b, to) = last;
    let over = if (a, b) == (1, pages) { String::new() } else { format!(" (pages {a} to {b})") };
    Ok(format!("  printed page labels: {from} to {to}{over}"))
}

/// `delve pdf FILE text --page N [--to M]`.
pub fn text(pdf: &Pdf, page: usize, to: Option<usize>) -> Result<Vec<String>, String> {
    let last = to.unwrap_or(page);
    // Refused before any text when M is past the end.
    pdf.size(last)?;
    let mut out = Vec::new();
    for n in page..=last {
        out.push(format!("--- {} ---", page_words(n, pdf.label(n)?.as_deref())));
        out.extend(pdf.text(n)?.lines().map(str::to_string));
    }
    Ok(out)
}

/// `delve pdf FILE find WORDS`.
pub fn find(pdf: &Pdf, words: &str, limit: usize, json: bool) -> Result<Vec<String>, String> {
    let hits = pdf.find(words)?;
    let shown: &[Hit] = &hits[..hits.len().min(limit)];
    if json {
        let list: Vec<serde_json::Value> = shown
            .iter()
            .map(|h| {
                let boxes: Vec<serde_json::Value> = h.boxes.iter().map(|b| serde_json::json!({ "left": b.left, "top": b.top, "right": b.right, "bottom": b.bottom })).collect();
                serde_json::json!({ "page": h.page, "label": h.label, "context": h.context, "boxes": boxes })
            })
            .collect();
        let value = serde_json::json!({ "words": words, "total": hits.len(), "hits": list });
        return Ok(vec![serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?]);
    }
    let mut out: Vec<String> = shown.iter().map(|h| format!("{}: {}", page_words(h.page, h.label.as_deref()), h.context)).collect();
    let total = hits.len();
    let more = if total > shown.len() { format!(", the first {} shown (--limit)", shown.len()) } else { String::new() };
    out.push(format!("{total} hit{} for \"{words}\" in {} pages{more}", if total == 1 { "" } else { "s" }, pdf.pages()));
    Ok(out)
}

/// `delve pdf FILE render --page N [--width W] OUT.png`.
pub fn render(pdf: &Pdf, p: &PdfOptions, path: &Path) -> Result<Vec<String>, String> {
    let page = p.page.unwrap_or(1);
    let out = p.out.as_deref().ok_or("render needs OUT.png")?;
    let image = pdf.render(page, p.width)?;
    image::save_buffer_with_format(out, &image.bytes, image.width, image.height, image::ColorType::Rgba8, image::ImageFormat::Png).map_err(|e| format!("can't write {}: {e}", out.display()))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(vec![format!("Wrote {} of {name}, {} x {} px, to {}", page_words(page, pdf.label(page)?.as_deref()), image.width, image.height, out.display())])
}
