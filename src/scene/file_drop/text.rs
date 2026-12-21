//! Pure raw-body byte-offset mapping and line-boundary insertion for file drops
//! (step 10.7b). Maps rendered reading-piece slots directly against the on-disk
//! body after frontmatter, respecting long-note `# Heading` and `## Sources`
//! sections as well as `![[name]]` embed lines split by `embeds_as_blocks`.

use crate::scene::write_at::block_ranges;

/// Byte range `[lo, hi)` of the writable body inside on-disk `raw_body`.
/// For `long: true` notes, `lo` starts after the first `# ` heading line (if
/// any) and `hi` stops at the start of the `## Sources` heading line (if any),
/// matching `graph::note_text::note_parts`.
pub(super) fn writable_body_bounds(raw_body: &str, long: bool) -> (usize, usize) {
    if !long {
        return (0, raw_body.len());
    }
    let mut lo = 0;
    let mut hi = raw_body.len();
    let mut seen_title = false;
    let mut offset = 0;
    for chunk in raw_body.split_inclusive('\n') {
        let line = chunk.trim_end_matches(['\r', '\n']);
        if let Some(heading) = line.strip_prefix("## ") {
            if heading.trim().eq_ignore_ascii_case("sources") {
                hi = offset;
                break;
            }
        }
        if !seen_title && line.starts_with("# ") {
            seen_title = true;
            lo = offset + chunk.len();
        }
        offset += chunk.len();
    }
    (lo.min(hi), hi)
}

/// Splits `editable` into `(start, end)` byte ranges matching the reading
/// pane's pieces: starts from `block_ranges(editable)` and further splits any
/// block around `![[...]]` lines (which `file_chips::embeds_as_blocks` renders
/// as separate pieces).
fn embed_aware_blocks(editable: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for block in block_ranges(editable) {
        let slice = &editable[block.start..block.end];
        if !slice.contains("![[") {
            out.push((block.start, block.end));
            continue;
        }
        let mut cur_start: Option<usize> = None;
        let mut cur_end = block.start;
        let mut off = block.start;
        for chunk in slice.split_inclusive('\n') {
            let trimmed = chunk.trim();
            let line_end = off + chunk.trim_end_matches(['\r', '\n']).len();
            if is_embed_line(trimmed) {
                if let Some(s) = cur_start.take() {
                    out.push((s, cur_end));
                }
                out.push((off, line_end));
            } else if !trimmed.is_empty() {
                cur_start.get_or_insert(off);
                cur_end = line_end;
            }
            off += chunk.len();
        }
        if let Some(s) = cur_start {
            out.push((s, cur_end));
        }
    }
    out
}

fn is_embed_line(trimmed: &str) -> bool {
    trimmed.starts_with("![[") && trimmed.ends_with("]]") && trimmed.len() > 5 && !trimmed[3..trimmed.len() - 2].contains("]]")
}

/// Resolves the byte offset in on-disk `raw_body` for either a map drop
/// (`insert_slot == None`, appending at the end of the writable body) or a
/// reading-mode drop (`Some((slot, total_slots))`). Always returns a line
/// boundary inside `[body_lo, body_hi]`.
pub(super) fn resolve_drop_byte(raw_body: &str, long: bool, insert_slot: Option<(usize, usize)>) -> usize {
    let (lo, hi) = writable_body_bounds(raw_body, long);
    let editable = &raw_body[lo..hi];
    let end_byte = lo + editable.trim_end().len();
    let Some((slot, total_slots)) = insert_slot else {
        return end_byte;
    };
    let blocks = embed_aware_blocks(editable);
    if editable.trim().is_empty() || blocks.is_empty() || total_slots == 0 {
        return end_byte;
    }
    if slot == 0 {
        lo + blocks[0].0
    } else if slot >= total_slots {
        end_byte
    } else if blocks.len() == total_slots {
        lo + blocks[slot - 1].1
    } else {
        let mapped = ((slot * blocks.len() + total_slots / 2) / total_slots).clamp(1, blocks.len());
        lo + blocks[mapped - 1].1
    }
}

/// Inserts `lines` at byte offset `byte` in `body`, keeping clean line boundaries.
pub(super) fn insert_at_line(body: &str, byte: usize, lines: &str) -> String {
    let mut at = byte.min(body.len());
    while at > 0 && !body.is_char_boundary(at) {
        at -= 1;
    }
    let before = body[..at].trim_end();
    let after = body[at..].trim_start_matches(['\n', '\r']);
    match (before.is_empty(), after.trim().is_empty()) {
        (true, true) => format!("{lines}\n"),
        (true, false) => format!("{lines}\n\n{after}"),
        (false, true) => format!("{before}\n\n{lines}\n"),
        (false, false) => format!("{before}\n\n{lines}\n\n{after}"),
    }
}
