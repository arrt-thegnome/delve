//! `delve relies`'s text: the asked page, then each page that relies on
//! it, grouped by hops and by id, with its chain, its other evidence pages
//! that lead back and its other support; then what wasn't followed and the totals. Every value
//! from a page is escaped (`wording::shown`).

use super::{Entry, Trace};
use crate::page_words::{count, facts, record_tail};
use crate::wording::shown;

pub fn report(trace: &Trace) -> String {
    let asked = format!("[{}]", shown(&trace.asked.id));
    let mut out = format!("What relies on {asked}: the pages whose for or against evidence leads back to it, hop by hop.\n");
    out += &format!("If {asked} is wrong, these are the pages to look at again. Delve changed nothing and flagged nothing.\n");
    out += &format!("\nASKED\n{}", head(trace.asked));
    let mut group = 0;
    for entry in &trace.entries {
        let hops = entry.chain.len();
        if hops != group {
            group = hops;
            let n = trace.entries.iter().filter(|e| e.chain.len() == hops).count();
            out += &format!("\n{} {} ({n})\n", hops, if hops == 1 { "HOP" } else { "HOPS" });
        }
        out += &head(entry.page);
        out += &chain(entry);
        out += &match entry.other_routes {
            0 => format!("    its other evidence pages that lead back to {asked}: none\n"),
            n => format!("    its other evidence pages that lead back to {asked}: {n}\n"),
        };
        // A for-line on an influence or tie link is in no chain and no
        // count, so "every for-line" and "no for-lines" aren't said of it.
        // The same goes for a for-line another line on its link calls against.
        let tied = entry.tied_fors + entry.mixed_fors;
        out += &match (entry.support, entry.for_lines) {
            (0, 0) if tied == 0 => "    other support: none: it has no for-lines".to_string(),
            (0, 0) => "    other support: none counted".to_string(),
            (0, _) if tied == 0 => format!("    other support: none: every for-line it has rests on {asked}"),
            (0, _) => format!("    other support: none: every for-line counted rests on {asked}"),
            (n, _) => format!("    other support: {} that {} rest on {asked}", count(n, "for-line"), if n == 1 { "doesn't" } else { "don't" }),
        };
        for (n, why) in [(entry.tied_fors, "on an influence or tie link"), (entry.mixed_fors, "that another line on the same link calls against")] {
            if n > 0 {
                out += &format!("; {} {why} {} counted", count(n, "for-line"), if n == 1 { "isn't" } else { "aren't" });
            }
        }
        out += "\n";
    }
    if trace.entries.is_empty() {
        out += &format!("\nNothing relies on {asked}: no for or against link that a chain follows leads to it.\n");
    }
    let s = &trace.skipped;
    let words = [(s.jumps, "jump", "jumps"), (s.bare, "child link with no stance", "child links with no stance"), (s.ties, "tie or influence link", "ties or influence links"), (s.down, "link down to its own evidence", "links down to its own evidence")];
    let kinds: Vec<String> = words.iter().filter(|(n, ..)| *n > 0).map(|(n, one, many)| format!("{n} {}", if *n == 1 { one } else { many })).collect();
    out += &match s.total() {
        0 => format!("\nNot followed: no other links at {asked}. A chain follows only a for or against on a child link.\n"),
        n => format!("\nNot followed: {} at {asked} ({}). A chain follows only a for or against on a child link.\n", count(n, "link"), kinds.join(", ")),
    };
    let deepest = trace.entries.last().map_or(0, |e| e.chain.len());
    out += &format!("Totals: {} listed, deepest {}, {} not followed.\n", count(trace.entries.len(), "page"), count(deepest, "hop"), count(s.total(), "link"));
    out += "Follow any [id] with delve show ID or delve relies ID.\n";
    out
}

/// "  Title [id] · claim · DOCUMENTED".
fn head(t: &crate::graph::Thought) -> String {
    format!("  {} [{}] · {}\n", shown(&t.title), shown(&t.id), facts(t))
}

/// "    hop 1: [ledger] is for [bridge] · written on bridge · no source cited",
/// a line for each record.
fn chain(entry: &Entry) -> String {
    let mut out = String::new();
    for (n, hop) in entry.chain.iter().enumerate() {
        for link in &hop.records {
            let mut parts = vec![format!("hop {}: [{}] is {} [{}]", n + 1, shown(hop.evidence), link.stance.word(), shown(hop.page))];
            parts.extend(record_tail(link));
            out += &format!("    {}\n", parts.join(" · "));
        }
    }
    out
}
