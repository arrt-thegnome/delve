//! Markdown stripping, 1-line body/source snippet extraction, and filter metadata summaries for `src/search.rs`.

use crate::graph::Thought;
use crate::matching;
use crate::reads;
use crate::wording;

pub(super) fn strip_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let (mut i, mut last_space) = (0, true);
    while i < chars.len() {
        // A file line `![[name]]` reads as its name: drop the `!` here and
        // let the `[[` below take the rest.
        if chars[i] == '!' && chars.get(i + 1) == Some(&'[') && chars.get(i + 2) == Some(&'[') {
            i += 1;
            continue;
        }
        if chars[i] == '[' && i + 1 < chars.len() && chars[i + 1] == '[' {
            if let Some(end) = (i + 2..chars.len().saturating_sub(1)).find(|&j| chars[j] == ']' && chars[j + 1] == ']') {
                let inner: String = chars[i + 2..end].iter().collect();
                let shown = inner.rsplit_once('|').map_or(inner.as_str(), |(_, label)| label);
                for ch in shown.chars() {
                    push_collapsed(&mut out, ch, &mut last_space);
                }
                i = end + 2;
                continue;
            }
        }
        if chars[i] == '[' {
            if let Some(close_br) = (i + 1..chars.len()).find(|&j| chars[j] == ']') {
                if close_br + 1 < chars.len() && chars[close_br + 1] == '(' {
                    if let Some(close_par) = (close_br + 2..chars.len()).find(|&j| chars[j] == ')') {
                        for &ch in &chars[i + 1..close_br] {
                            push_collapsed(&mut out, ch, &mut last_space);
                        }
                        i = close_par + 1;
                        continue;
                    }
                }
            }
        }
        match chars[i] {
            '*' | '`' => {}
            '#' | '>' => push_collapsed(&mut out, ' ', &mut last_space),
            ch => push_collapsed(&mut out, ch, &mut last_space),
        }
        i += 1;
    }
    out.trim().to_string()
}

fn push_collapsed(out: &mut String, ch: char, last_space: &mut bool) {
    if ch.is_whitespace() {
        if !*last_space {
            out.push(' ');
            *last_space = true;
        }
    } else {
        out.push(ch);
        *last_space = false;
    }
}

pub(super) fn clean_single_line(text: &str, max_chars: usize) -> String {
    let clean = strip_markdown(text);
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= max_chars {
        return clean;
    }
    let cut: String = chars[..max_chars.saturating_sub(1)].iter().collect();
    format!("{}…", cut.trim_end())
}

pub(super) fn body_snippet(body: &str, words: &[String]) -> Option<String> {
    if words.is_empty() || body.trim().is_empty() {
        return None;
    }
    let clean = strip_markdown(body);
    if clean.is_empty() {
        return None;
    }
    let chars: Vec<char> = clean.chars().collect();
    let mut folded = String::with_capacity(clean.len());
    let mut byte_to_char: Vec<usize> = Vec::with_capacity(clean.len());
    for (ci, &ch) in chars.iter().enumerate() {
        if ch.is_ascii() {
            folded.push(if ch.is_ascii_alphanumeric() { ch.to_ascii_lowercase() } else { ' ' });
            byte_to_char.push(ci);
        } else {
            let mut buf = [0u8; 4];
            let piece = matching::fold(ch.encode_utf8(&mut buf));
            folded.push_str(&piece);
            byte_to_char.extend(std::iter::repeat_n(ci, piece.len()));
        }
    }
    let hit_byte = words.iter().filter_map(|w| folded.find(w.as_str())).min()?;
    let hit_char = byte_to_char.get(hit_byte).copied().unwrap_or(0);
    const WINDOW: usize = 136;
    const LEAD: usize = 44;
    if chars.len() <= WINDOW {
        return Some(clean);
    }
    let mut start = hit_char.saturating_sub(LEAD);
    if start > 0 {
        if let Some(sp) = (start..(start + 16).min(hit_char)).find(|&i| chars[i] == ' ') {
            start = sp + 1;
        }
    }
    let mut end = (start + WINDOW).min(chars.len());
    if end < chars.len() {
        if let Some(sp) = ((hit_char + 1)..=end).rev().take(16).find(|&i| chars[i] == ' ') {
            end = sp;
        }
    }
    let slice: String = chars[start..end].iter().collect();
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < chars.len() { "…" } else { "" };
    Some(format!("{prefix}{}{suffix}", slice.trim()))
}

pub(super) fn metadata_summary(t: &Thought) -> String {
    let mut parts = vec![wording::kind_word(t).to_lowercase()];
    if let Some(lbl) = wording::label_words(t.label, t.label_by_agent) {
        parts.push(lbl);
    }
    if reads::is_weak(t) {
        parts.push(reads::reads_words(t));
    } else if !t.sources.is_empty() {
        let n = t.sources.len();
        parts.push(format!("{n} {}", if n == 1 { "source" } else { "sources" }));
    }
    if t.proposed {
        parts.push("from agent".into());
    }
    parts.join(" · ")
}
