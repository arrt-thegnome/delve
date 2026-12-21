//! The raw text's blocks, one per drawn piece of the notes, for the
//! double-click mapping in `write_at.rs` (plan 9.3d).

use std::ops::Range;

/// The byte ranges of `markdown`'s blocks, one per drawn piece, split as
/// `delve_render::text`'s `blocks_of` splits them: blank lines end a
/// block, a heading or a list item is its own, a fenced block is one.
pub(in crate::scene) fn block_ranges(markdown: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let mut current: Option<Range<usize>> = None;
    let mut fenced = false;
    let flush = |out: &mut Vec<Range<usize>>, current: &mut Option<Range<usize>>| {
        if let Some(block) = current.take() {
            if !markdown[block.clone()].trim().is_empty() {
                out.push(block);
            }
        }
    };
    let mut offset = 0;
    for full in markdown.split_inclusive('\n') {
        let start = offset;
        offset += full.len();
        let line = full.trim_end_matches('\n').trim_end_matches('\r');
        let end = start + line.len();
        let is_fence = line.trim_start().starts_with("```");
        if is_fence {
            if !fenced {
                flush(&mut out, &mut current);
                current = Some(start..start);
            }
            fenced = !fenced;
        }
        if fenced || is_fence {
            if let Some(block) = &mut current {
                block.end = end;
            }
            if !fenced {
                flush(&mut out, &mut current);
            }
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut out, &mut current);
        } else if line.starts_with('#') {
            flush(&mut out, &mut current);
            out.push(start..end);
        } else if is_list_item(line) {
            flush(&mut out, &mut current);
            current = Some(start..end);
        } else if let Some(block) = &mut current {
            block.end = end;
        } else {
            current = Some(start..end);
        }
    }
    flush(&mut out, &mut current);
    out
}

/// A list item's line, as `delve_render::text`'s `list_item` reads one.
fn is_list_item(line: &str) -> bool {
    let rest = line.trim_start();
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    rest.starts_with("- ") || rest.starts_with("* ") || (digits > 0 && rest[digits..].starts_with(". "))
}

