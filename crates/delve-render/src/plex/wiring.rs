//! The buses as a graph (`Wiring`): the way from a card along them to the
//! page (`way_to`, `Layout::way_home`) and how an agent's pulses run along
//! them (`flow`, `Layout::flow`).

use super::{Group, Layout, Rect};

/// The way along the buses from `port` (where a card's trace meets its
/// bus) to the page (`hub`): the points of the shortest route through
/// `paths`, starting at `port` and ending where a bus meets the hub's
/// edge. Buses join where one ends on another, or where they cross. Empty
/// when `port` isn't on a bus or no bus reaches the hub.
pub fn way_to(paths: &[&[[f32; 2]]], port: [f32; 2], hub: Rect) -> Vec<[f32; 2]> {
    let Wiring { nodes, edges } = wiring(paths, &[port]);
    let Some(start) = wiring_index(&nodes, port) else { return Vec::new() };
    if edges[start].is_empty() {
        return Vec::new();
    }
    // Dijkstra: a handful of nodes, so a plain scan is enough.
    let mut best = vec![f32::INFINITY; nodes.len()];
    let mut prev = vec![usize::MAX; nodes.len()];
    let mut done = vec![false; nodes.len()];
    best[start] = 0.0;
    loop {
        let Some(u) = (0..nodes.len()).filter(|i| !done[*i] && best[*i].is_finite()).min_by(|a, b| best[*a].total_cmp(&best[*b])) else { return Vec::new() };
        if at_hub(hub, nodes[u]) {
            let mut way = vec![nodes[u]];
            let mut at = u;
            while prev[at] != usize::MAX {
                at = prev[at];
                way.push(nodes[at]);
            }
            way.reverse();
            way[0] = port;
            return way;
        }
        done[u] = true;
        for &(v, d) in &edges[u] {
            if best[u] + d < best[v] {
                best[v] = best[u] + d;
                prev[v] = u;
            }
        }
    }
}

/// How an agent's pulses run along one side's buses: the lines to draw,
/// each a polyline in the direction the pulses travel, with the dash phase
/// it starts at (so the train carries on unbroken where buses branch), and
/// for each of `ports`, its distance along the buses from the page. Out
/// from the page, unless `inward` (the parents: toward it). None when no
/// bus reaches the page.
pub struct Flow {
    pub lines: Vec<(Vec<[f32; 2]>, f32)>,
    pub ports: Vec<Option<f32>>,
}

/// Distances run over all of `paths`; only the wires on `drawn` and not
/// on `left` (another side's, running its own way) are lines.
pub fn flow(paths: &[&[[f32; 2]]], drawn: &[&[[f32; 2]]], left: &[&[[f32; 2]]], ports: &[[f32; 2]], hub: Rect, inward: bool) -> Option<Flow> {
    let Wiring { nodes, edges } = wiring(paths, ports);
    let n = nodes.len();
    // Distance from the page along the buses: from every place a bus meets it.
    let mut best: Vec<f32> = nodes.iter().map(|p| if at_hub(hub, *p) { 0.0 } else { f32::INFINITY }).collect();
    if !best.contains(&0.0) {
        return None;
    }
    let mut done = vec![false; n];
    while let Some(u) = (0..n).filter(|i| !done[*i] && best[*i].is_finite()).min_by(|a, b| best[*a].total_cmp(&best[*b])) {
        done[u] = true;
        for &(v, d) in &edges[u] {
            best[v] = best[v].min(best[u] + d);
        }
    }
    // Each wire runs from its nearer end to its farther one.
    let shown = |a: [f32; 2], b: [f32; 2]| {
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let on = |set: &[&[[f32; 2]]]| set.iter().flat_map(|p| p.windows(2)).any(|w| near_segment(m, w[0], w[1]));
        on(drawn) && !on(left)
    };
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut ins = vec![0usize; n];
    for u in 0..n {
        for &(v, _) in &edges[u] {
            if best[u].is_finite() && best[v].is_finite() && (best[u] < best[v] || (best[u] == best[v] && u < v)) && !out[u].contains(&v) && shown(nodes[u], nodes[v]) {
                out[u].push(v);
                ins[v] += 1;
            }
        }
    }
    // Chains: unbroken through a place with one wire in and one out, split
    // where a bus branches.
    let through = |i: usize| ins[i] == 1 && out[i].len() == 1;
    let mut lines = Vec::new();
    for u in (0..n).filter(|u| !through(*u)) {
        for &first in &out[u] {
            let mut chain = vec![u, first];
            let mut at = first;
            while through(at) && chain.len() <= n {
                at = out[at][0];
                chain.push(at);
            }
            let mut points: Vec<[f32; 2]> = chain.iter().map(|i| nodes[*i]).collect();
            let phase = if inward {
                points.reverse();
                -best[*chain.last().unwrap()]
            } else {
                best[u]
            };
            lines.push((points, phase));
        }
    }
    let ports = ports.iter().map(|p| wiring_index(&nodes, *p).map(|i| best[i]).filter(|d| d.is_finite())).collect();
    Some(Flow { lines, ports })
}

const EPS: f32 = 0.75;

/// Buses as a graph: one node per place a bus ends, bends, meets another
/// or crosses one (and each of `extra`), joined along the buses.
struct Wiring {
    nodes: Vec<[f32; 2]>,
    edges: Vec<Vec<(usize, f32)>>,
}

fn wiring_index(nodes: &[[f32; 2]], p: [f32; 2]) -> Option<usize> {
    nodes.iter().position(|u| (u[0] - p[0]).abs() < EPS && (u[1] - p[1]).abs() < EPS)
}

pub(super) fn near_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> bool {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-9 {
        return false;
    }
    let u = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2;
    let foot = [a[0] + dx * u, a[1] + dy * u];
    (-0.001..=1.001).contains(&u) && ((p[0] - foot[0]).powi(2) + (p[1] - foot[1]).powi(2)).sqrt() < EPS
}

fn at_hub(hub: Rect, p: [f32; 2]) -> bool {
    let dx = (hub.x - p[0]).max(p[0] - hub.right()).max(0.0);
    let dy = (hub.y - p[1]).max(p[1] - hub.bottom()).max(0.0);
    dx.max(dy) < 1.5
}

fn wiring(paths: &[&[[f32; 2]]], extra: &[[f32; 2]]) -> Wiring {
    let segments: Vec<([f32; 2], [f32; 2])> = paths.iter().flat_map(|p| p.windows(2).map(|w| (w[0], w[1]))).collect();
    let mut nodes: Vec<[f32; 2]> = paths.iter().flat_map(|p| p.iter().copied()).collect();
    nodes.extend_from_slice(extra);
    // Crossings join buses too.
    for (i, &(a, b)) in segments.iter().enumerate() {
        for &(c, d) in &segments[i + 1..] {
            let (r, q) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
            let den = r[0] * q[1] - r[1] * q[0];
            if den.abs() < 1e-6 {
                continue;
            }
            let (u, v) = (((c[0] - a[0]) * q[1] - (c[1] - a[1]) * q[0]) / den, ((c[0] - a[0]) * r[1] - (c[1] - a[1]) * r[0]) / den);
            if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                nodes.push([a[0] + r[0] * u, a[1] + r[1] * u]);
            }
        }
    }
    // One node per place.
    let mut unique: Vec<[f32; 2]> = Vec::new();
    for n in nodes {
        if !unique.iter().any(|u| (u[0] - n[0]).abs() < EPS && (u[1] - n[1]).abs() < EPS) {
            unique.push(n);
        }
    }
    let nodes = unique;
    let dist = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    // Along each segment, the nodes on it in order are joined.
    let mut edges: Vec<Vec<(usize, f32)>> = vec![Vec::new(); nodes.len()];
    for &(a, b) in &segments {
        let len = dist(a, b);
        if len < 1e-6 {
            continue;
        }
        let mut on: Vec<(f32, usize)> = nodes
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let u = ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (len * len);
                let foot = [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
                ((-0.001..=1.001).contains(&u) && dist(*p, foot) < EPS).then_some((u, i))
            })
            .collect();
        on.sort_by(|x, y| x.0.total_cmp(&y.0));
        for w in on.windows(2) {
            let (i, j) = (w[0].1, w[1].1);
            let d = dist(nodes[i], nodes[j]);
            edges[i].push((j, d));
            edges[j].push((i, d));
        }
    }
    Wiring { nodes, edges }
}

impl Layout {
    /// How an agent's pulses run along `group`'s buses (see `flow`): its
    /// own buses first and, for a side that hangs off another's bus, every
    /// bus. Into the page from the parents; out of it to everything else.
    /// Where the siblings' bus runs along the parents', the parents' pulses
    /// have it while they run (`parents_pulsing`): the siblings' start where
    /// their bus leaves. Otherwise the siblings' run the whole way.
    pub fn flow(&self, group: Group, ports: &[[f32; 2]], parents_pulsing: bool) -> Option<Flow> {
        let inward = group == Group::Parents;
        let paths_of = |g: Group| -> Vec<&[[f32; 2]]> { self.group(g).into_iter().flat_map(|g| g.branches.iter().flat_map(|b| b.paths.iter().map(|p| p.as_slice()))).collect() };
        let own = paths_of(group);
        let left = if group == Group::Siblings && parents_pulsing { paths_of(Group::Parents) } else { Vec::new() };
        flow(&own, &own, &left, ports, self.hub, inward).or_else(|| {
            let all: Vec<&[[f32; 2]]> = self.groups.iter().flat_map(|g| g.branches.iter().flat_map(|b| b.paths.iter().map(|p| p.as_slice()))).collect();
            flow(&all, &own, &left, ports, self.hub, inward)
        })
    }

    /// The way from a card's port to the page, along its own side's buses
    /// first and, for a side that hangs off another's bus (siblings, off
    /// the parents' bus), along every bus.
    pub fn way_home(&self, group: Group, port: [f32; 2]) -> Vec<[f32; 2]> {
        let own: Vec<&[[f32; 2]]> = self.group(group).into_iter().flat_map(|g| g.branches.iter().flat_map(|b| b.paths.iter().map(|p| p.as_slice()))).collect();
        let way = way_to(&own, port, self.hub);
        if !way.is_empty() {
            return way;
        }
        let all: Vec<&[[f32; 2]]> = self.groups.iter().flat_map(|g| g.branches.iter().flat_map(|b| b.paths.iter().map(|p| p.as_slice()))).collect();
        way_to(&all, port, self.hub)
    }
}
