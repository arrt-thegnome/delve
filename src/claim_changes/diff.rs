//! A bounded word diff for the claim changes report: the shared start and
//! end are trimmed in one pass, then Myers' O((N+M)D) search runs on the
//! rest with D capped, so a large or scattered rewrite costs at most
//! `MAX_EDITS` rounds and comes back as one span marked not itemized.

use std::ops::Range;

/// The most word edits itemized on one page.
pub(crate) const MAX_EDITS: usize = 256;
/// Changes this many shared words apart or fewer read as one.
const JOIN_GAP: usize = 3;

/// One change: the words it spans in each copy (an empty range: none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hunk {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op { Same, Del, Ins }

/// The changes from `a` to `b`, and whether they were itemized (false: more
/// than `MAX_EDITS` edits, given as the one span between the shared ends).
pub(crate) fn diff(a: &[&str], b: &[&str]) -> (Vec<Hunk>, bool) {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suf = a[pre..].iter().rev().zip(b[pre..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[pre..a.len() - suf], &b[pre..b.len() - suf]);
    if x.is_empty() && y.is_empty() {
        return (Vec::new(), true);
    }
    match myers(x, y) {
        Some(ops) => (group(&ops, pre), true),
        None => (vec![Hunk { old: pre..a.len() - suf, new: pre..b.len() - suf }], false),
    }
}

/// The edit script, or None past `MAX_EDITS`. Keeps one diagonal row per
/// round, so memory is O(D²) plus the script.
fn myers(a: &[&str], b: &[&str]) -> Option<Vec<Op>> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = MAX_EDITS.min(a.len() + b.len()) as isize;
    let off = max + 1;
    let mut v = vec![0isize; 2 * max as usize + 3];
    let mut trace = Vec::new();
    for d in 0..=max {
        trace.push(v.clone());
        for k in (-d..=d).step_by(2) {
            let at = (k + off) as usize;
            let mut x = if k == -d || (k != d && v[at - 1] < v[at + 1]) { v[at + 1] } else { v[at - 1] + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[at] = x;
            if x >= n && y >= m {
                return Some(backtrack(&trace, n, m, off));
            }
        }
    }
    None
}

fn backtrack(trace: &[Vec<isize>], n: isize, m: isize, off: isize) -> Vec<Op> {
    let (mut x, mut y, mut ops) = (n, m, Vec::new());
    for (d, v) in trace.iter().enumerate().rev() {
        let (d, k) = (d as isize, x - y);
        let prev_k = if k == -d || (k != d && v[(k - 1 + off) as usize] < v[(k + 1 + off) as usize]) { k + 1 } else { k - 1 };
        let prev_x = v[(prev_k + off) as usize];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            ops.push(Op::Same);
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            ops.push(if x == prev_x { Op::Ins } else { Op::Del });
        }
        (x, y) = (prev_x, prev_y);
    }
    ops.reverse();
    ops
}

/// The script as changes, from word `base` of each copy, joining changes
/// at most `JOIN_GAP` shared words apart.
fn group(ops: &[Op], base: usize) -> Vec<Hunk> {
    let (mut hunks, mut i, mut j, mut at) = (Vec::new(), base, base, 0);
    while at < ops.len() {
        if ops[at] == Op::Same {
            (i, j, at) = (i + 1, j + 1, at + 1);
            continue;
        }
        let (start_i, start_j) = (i, j);
        let (mut end_i, mut end_j) = (i, j);
        while at < ops.len() {
            match ops[at] {
                Op::Del => i += 1,
                Op::Ins => j += 1,
                Op::Same => {
                    let run = ops[at..].iter().take_while(|o| **o == Op::Same).count();
                    if run > JOIN_GAP || at + run == ops.len() {
                        break;
                    }
                    (i, j, at) = (i + run, j + run, at + run);
                    continue;
                }
            }
            at += 1;
            (end_i, end_j) = (i, j);
        }
        hunks.push(Hunk { old: start_i..end_i, new: start_j..end_j });
    }
    hunks
}
