//! Reading a picture file: its pixels at the size it draws at, or why not.

use std::path::Path;

use crate::text::Bitmap;

/// Why a picture can't be shown, in a few plain words.
pub(super) fn reason(e: &image::ImageError, name: &str) -> String {
    let kind = name.rsplit_once('.').map(|(_, e)| e.to_uppercase()).unwrap_or_default();
    match e {
        image::ImageError::Decoding(_) => format!("it doesn't read as a {kind}"),
        image::ImageError::Unsupported(_) => "not a format Delve draws".into(),
        image::ImageError::Limits(_) => "too big to decode".into(),
        image::ImageError::IoError(e) => e.to_string(),
        other => other.to_string(),
    }
}

/// The file decoded (an animation's first frame), shrunk to `w`×`h` if
/// it's bigger, premultiplied as the GPU takes it.
pub(super) fn decode(path: &Path, w: u32, h: u32) -> Result<Bitmap, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Tests: a decoder that panics (`a_decoder_panic_…`).
    #[cfg(test)]
    if name.starts_with("panic-") {
        panic!("a test's decoder panic");
    }
    let reader = image::ImageReader::open(path).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    let mut img = reader.decode().map_err(|e| reason(&e, &name))?;
    if img.width() > w || img.height() > h {
        img = img.resize_exact(w.max(1), h.max(1), image::imageops::FilterType::Triangle);
    }
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    let mut data = rgba.into_raw();
    for px in data.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        for c in &mut px[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    Ok(Bitmap { w, h, data })
}

