//! The timeline's data (Lanes): whose timeline T opens, its rows and their
//! groups, and the broken axis. No drawing here: the view is
//! `scene/timeline.rs`, which also draws lineage on this same axis.
//!
//! A question's timeline is its children, one row each, read by
//! `dates::parse`. FOR rows come first (above the line), NO STANCE rows on
//! the line, AGAINST rows below; inside each, oldest start first, then
//! title. A page with no `when:`, or one Delve can't read, is a NO DATE
//! row, last, saying why: none is dropped.
//!
//! The axis keeps a linear scale inside each stretch of dated pages; a gap
//! longer than a tenth of the whole span and at least 40 years is cut to a
//! fixed-width break that says how long it is ("579 YEARS CUT · NONE OF
//! ITS PAGES"). Ported from the mock-up's `brokenAxis` (`dirs.js`).

use crate::dates::When;
use crate::graph::{Graph, Label};

pub const NO_ROWS: &str = "No pages to put on a timeline here";
pub const NO_LEVELS: &str = "No levels on the timeline: T goes back to the map";
/// Why L does nothing on a timeline (step 6.8a): no row's lineage has an
/// influence link.
pub const NO_LINKS_HERE: &str = "No influence links on this timeline";

/// A row's group, in drawn order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum Group {
    For,
    NoStance,
    Against,
    NoDate,
    /// The lineage layer's pages with no row of their own (step 6.8a):
    /// below NO DATE, there only while the layer is on.
    Lineage,
}

impl Group {
    pub const ALL: [Group; 5] = [Group::For, Group::NoStance, Group::Against, Group::NoDate, Group::Lineage];

    pub fn word(self) -> &'static str {
        match self {
            Group::For => "FOR",
            Group::NoStance => "NO STANCE",
            Group::Against => "AGAINST",
            Group::NoDate => "NO DATE",
            Group::Lineage => "LINEAGE",
        }
    }

    /// Where its rows sit, said beside the heading.
    pub fn place(self) -> &'static str {
        match self {
            Group::For => "above the line",
            Group::NoStance => "on the line",
            Group::Against => "below the line",
            Group::NoDate => "beside the axis: no when: Delve can read",
            Group::Lineage => "the lines reach them; no row of this question's",
        }
    }
}

/// A date as a stretch of years: a year covers itself, a month itself, an
/// open end runs to now.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Span {
    pub from: f64,
    pub to: f64,
    /// One year or one month (a diamond), not a span (a bar).
    pub single: bool,
    /// `2002–`: still going.
    pub open: bool,
    pub circa_from: bool,
    pub circa_to: bool,
}

/// How a row's date is drawn.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub enum Mark {
    /// A single year or month, at its middle; `soft`: "c.".
    Diamond { at: f64, soft: bool },
    /// A span: soft ends for "c.", an open end runs to now and trails off.
    Bar { from: f64, to: f64, soft_from: bool, soft_to: bool, open: bool },
}

/// One page on the timeline.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Row {
    pub id: String,
    pub title: String,
    pub group: Group,
    /// The `when:` as the page wrote it ("" for none).
    pub when_text: String,
    pub when: Option<When>,
    pub span: Option<Span>,
    /// The kind, as the map's cell says it ("CLAIM").
    pub kind: &'static str,
    /// The link's label (else the page's own), its sources, and whether
    /// it's an agent's, not confirmed.
    pub label: Label,
    pub sources: usize,
    pub label_by_agent: bool,
    /// The page's kind takes a label (not a question, hunch or position).
    pub takes_label: bool,
    /// `from: agent`.
    pub agent_page: bool,
    /// The stance on the question, said in an undated row's words.
    pub stance: crate::graph::Stance,
}

impl Row {
    /// The label in words, as on the map.
    pub fn label_words(&self) -> String {
        let plural = |k: usize| if k == 1 { "" } else { "S" };
        match self.label {
            Label::None if !self.takes_label => "TAKES NO LABEL".into(),
            Label::None => "NO LABEL".into(),
            label if self.label_by_agent => format!("AGENT SAYS {}", label.word()),
            label if self.sources > 0 => format!("{}, {} SOURCE{}", label.word(), self.sources, plural(self.sources)),
            label => label.word().into(),
        }
    }

    /// Why a NO DATE row has no place on the axis.
    pub fn why_undated(&self) -> Option<String> {
        if self.span.is_some() {
            return None;
        }
        Some(if self.when_text.trim().is_empty() { "no when: on the page".into() } else { format!("when: \"{}\" · Delve can't read it", self.when_text.trim()) })
    }

    /// The row's words beside its mark, in order: the date as written (or
    /// why it's undated), the stance for an undated row, the kind, the
    /// label, AGENT'S.
    pub fn words(&self) -> Vec<String> {
        let mut out = vec![self.why_undated().unwrap_or_else(|| self.when_text.trim().to_string())];
        if self.group == Group::NoDate {
            match self.stance {
                crate::graph::Stance::For => out.push("FOR".into()),
                crate::graph::Stance::Against => out.push("AGAINST".into()),
                crate::graph::Stance::None => {}
            }
        }
        out.push(self.kind.into());
        out.push(self.label_words());
        if self.agent_page {
            out.push("AGENT'S".into());
        }
        out
    }

    pub fn mark(&self) -> Option<Mark> {
        let s = self.span?;
        Some(if s.single { Mark::Diamond { at: (s.from + s.to) / 2.0, soft: s.circa_from } } else { Mark::Bar { from: s.from, to: s.to, soft_from: s.circa_from, soft_to: s.circa_to, open: s.open } })
    }

    /// How the date was read, for the side pane ("200 (c.) to 500, a span").
    pub fn read_as(&self) -> String {
        match (self.when, self.span) {
            (Some(w), Some(_)) => read_words(&w),
            _ if self.when_text.trim().is_empty() => "no when: on the page".into(),
            _ => "Delve can't read it: listed with the undated".into(),
        }
    }
}

/// How a `when:` was read, for the side pane: "200 (c.) to 500, a
/// span", "from 2010 (c.), still going", "one month, Feb 2005". A row's
/// and a Meanwhile page's alike.
pub fn read_words(w: &When) -> String {
    let c = |circa: bool| if circa { " (c.)" } else { "" };
    let point = |p: crate::dates::Point| match p.month {
        Some(m) => format!("{} {}", MONTH_WORDS[(m as usize).clamp(1, 12) - 1], year_words(p.year as f64)),
        None => year_words(p.year as f64),
    };
    match w.end {
        None => format!("one {}, {}{}", if w.start.month.is_some() { "month" } else { "year" }, point(w.start), c(w.start.circa)),
        Some(crate::dates::End::Ongoing) => format!("from {}{}, still going", point(w.start), c(w.start.circa)),
        // (A decade reads as its ten years: "1940 to 1949, a span".)
        Some(crate::dates::End::At(e)) => format!("{}{} to {}{}, a span", point(w.start), c(w.start.circa), point(e), c(e.circa)),
    }
}

const MONTH_WORDS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A `when:` read as a stretch of years. A year covers itself, a month
/// itself; an open end runs to `now`.
pub fn span_of(w: &When, now: f64) -> Span {
    let at = |p: crate::dates::Point, end: bool| p.year as f64 + p.month.map_or(if end { 1.0 } else { 0.0 }, |m| (m as f64 - if end { 0.0 } else { 1.0 }) / 12.0);
    let from = at(w.start, false);
    match w.end {
        None => Span { from, to: at(w.start, true), single: true, open: false, circa_from: w.start.circa, circa_to: w.start.circa },
        Some(crate::dates::End::Ongoing) => Span { from, to: now.max(from), single: false, open: true, circa_from: w.start.circa, circa_to: false },
        Some(crate::dates::End::At(e)) => Span { from, to: at(e, true), single: false, open: false, circa_from: w.start.circa, circa_to: e.circa },
    }
}

/// A question's timeline.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Timeline {
    pub question: String,
    pub rows: Vec<Row>,
    /// Now, in years: where open ends run to.
    pub now: f64,
}

impl Timeline {
    /// The question's children as rows; None when it has none. A crux
    /// (step 7.6a) is in no group: it splits the question, it isn't
    /// evidence, so it has no row and no count.
    pub fn build(graph: &Graph, question: &str, now: f64) -> Option<Timeline> {
        graph.get(question)?;
        let mut kids = graph.neighbours(question).children;
        kids.retain(|n| !n.crux);
        if kids.is_empty() {
            return None;
        }
        let mut rows: Vec<Row> = kids
            .iter()
            .filter_map(|n| {
                let t = graph.get(&n.id)?;
                let when = crate::dates::parse(&t.dates);
                let span = when.as_ref().map(|w| span_of(w, now));
                let group = match (span, n.stance) {
                    (None, _) => Group::NoDate,
                    (_, crate::graph::Stance::For) => Group::For,
                    (_, crate::graph::Stance::Against) => Group::Against,
                    (_, crate::graph::Stance::None) => Group::NoStance,
                };
                // The link's label, else the page's own (as the map's plate).
                let (label, sources, label_by_agent) = if n.label != Label::None { (n.label, n.sources, n.label_by_agent) } else { (t.label, 0, t.label_by_agent) };
                Some(Row {
                    id: n.id.clone(),
                    title: t.title.clone(),
                    group,
                    when_text: t.dates.clone(),
                    when,
                    span,
                    kind: crate::wording::kind_word(t),
                    label,
                    sources,
                    label_by_agent,
                    takes_label: t.what.takes_label() && t.question.is_none(),
                    agent_page: t.proposed,
                    stance: n.stance,
                })
            })
            .collect();
        rows.sort_by(|a, b| {
            let from = |r: &Row| r.span.map_or(0.0, |s| s.from);
            a.group.cmp(&b.group).then(from(a).total_cmp(&from(b))).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        Some(Timeline { question: question.to_string(), rows, now })
    }

    /// The layer's LINEAGE rows added, after NO DATE (step 6.8a).
    pub fn add_layer(&mut self, layer: &Layer) {
        self.drop_layer();
        self.rows.extend(layer.rows.iter().cloned());
    }

    /// The LINEAGE rows taken out again.
    pub fn drop_layer(&mut self) {
        self.rows.retain(|r| r.group != Group::Lineage);
    }

    pub fn count(&self, group: Group) -> usize {
        self.rows.iter().filter(|r| r.group == group).count()
    }

    /// "15 FOR · 0 AGAINST · 1 NO STANCE · 1 NO DATE".
    pub fn counts_words(&self) -> String {
        [Group::For, Group::Against, Group::NoStance, Group::NoDate].iter().map(|g| format!("{} {}", self.count(*g), g.word())).collect::<Vec<_>>().join(" · ")
    }

    /// The dated rows' stretches, open ends run to now.
    pub fn stretches(&self) -> Vec<(f64, f64)> {
        self.rows.iter().filter_map(|r| r.span).map(|s| (s.from, s.to.min(self.now.max(s.from + 1.0 / 12.0)))).collect()
    }

    /// The first start and the last end, in years (None: nothing dated).
    pub fn years(&self) -> Option<(f64, f64)> {
        let st = self.stretches();
        let a = st.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
        let b = st.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
        a.is_finite().then_some((a, b))
    }
}

/// Whose timeline T opens from `centre`: the centre's own when it has
/// children (nothing selected), else its parent's with the centre
/// selected. `came_in` is the parent it came in through (the trail's);
/// else its first parent. None: no rows anywhere.
pub fn whose(graph: &Graph, centre: &str, came_in: Option<&str>) -> Option<(String, Option<String>)> {
    let n = graph.neighbours(centre);
    // A crux child has no row (step 7.6a).
    if n.children.iter().any(|k| !k.crux) {
        return Some((centre.to_string(), None));
    }
    // A crux has no row on its question's timeline, so that parent never counts.
    let mut parents = n.parents.iter().filter(|p| !p.crux);
    let parent = came_in.filter(|p| n.parents.iter().any(|x| x.id == *p && !x.crux)).map(str::to_string).or_else(|| parents.next().map(|p| p.id.clone()))?;
    // The centre is one of its children, so it has rows.
    graph.neighbours(&parent).children.iter().any(|k| k.id == centre && !k.crux).then(|| (parent, Some(centre.to_string())))
}

/// Why T can't open a timeline on `centre` (None: it can).
pub fn refusal(graph: &Graph, centre: &str, came_in: Option<&str>) -> Option<&'static str> {
    whose(graph, centre, came_in).is_none().then_some(NO_ROWS)
}

/// The lineage layer on a timeline (step 6.8a, lineage direction C): every
/// influence link in the lineage of every page with a row (the question
/// too), each once, and a LINEAGE row for each page they reach that has
/// none.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Layer {
    /// (earlier, later, the link's words), each pair once.
    pub links: Vec<(String, String, crate::lineage::Step)>,
    /// The pages with no earlier influence link: their lines stop there.
    pub roots: Vec<String>,
    /// The LINEAGE rows, oldest first (undated last).
    pub rows: Vec<Row>,
}

impl Layer {
    /// How many links can't be drawn because a page at either end has no
    /// date (no mark on the axis), looking in `t`'s rows and the layer's.
    pub fn undated(&self, t: &Timeline) -> usize {
        let dated = |id: &str| t.rows.iter().chain(&self.rows).find(|r| r.id == id).is_some_and(|r| r.mark().is_some());
        self.links.iter().filter(|(a, b, _)| !(dated(a) && dated(b))).count()
    }

    /// The links drawn on `t` (both ends dated), in the layer's order.
    pub fn drawn<'a>(&'a self, t: &'a Timeline) -> impl Iterator<Item = &'a (String, String, crate::lineage::Step)> + 'a {
        let dated = move |id: &str| t.rows.iter().chain(&self.rows).find(|r| r.id == id).is_some_and(|r| r.mark().is_some());
        self.links.iter().filter(move |(a, b, _)| dated(a) && dated(b))
    }

    /// The drawn lines' counts (6.8b): the top bar's pushed, pulled and
    /// unsaid, and Just changed's how-known and carriers.
    pub fn tally(&self, t: &Timeline) -> crate::lineage::Tally {
        crate::lineage::Tally::of(self.drawn(t).map(|(_, _, s)| s))
    }

    /// The small window's list (6.8b): every page a line reaches, oldest
    /// first, each with its lines in (undated pages last; their lines
    /// aren't drawn, so they're said here).
    pub fn list(&self, graph: &Graph) -> Vec<crate::lineage::ListPage> {
        let pages: Vec<String> = self.links.iter().flat_map(|(a, b, _)| [a.clone(), b.clone()]).collect();
        crate::lineage::list_of(&pages, &self.links, |id| crate::lineage::start_of(graph, id))
    }

    /// The counts' words: the drawn links, and the rest named.
    pub fn count_words(&self, t: &Timeline, noun: &str) -> String {
        let undated = self.undated(t);
        let n = self.links.len() - undated;
        let mut s = format!("{n} {noun}{}", if n == 1 { "" } else { "s" });
        if undated > 0 {
            s.push_str(&format!(" · {undated} not drawn: no date"));
        }
        s
    }

    /// The LINEAGE rows' words: "1 page under LINEAGE", "7 pages under
    /// LINEAGE", or that every page the lines reach has a row.
    pub fn rows_words(&self) -> String {
        match self.rows.len() {
            0 => "every page they reach has a row".to_string(),
            1 => "1 page under LINEAGE".to_string(),
            k => format!("{k} pages under LINEAGE"),
        }
    }

    /// The layer on `t`; None when no row's lineage has an influence link
    /// (L is dimmed, saying `NO_LINKS_HERE`).
    pub fn build(graph: &Graph, influence: &crate::lineage::Influence, t: &Timeline) -> Option<Layer> {
        let mut links: Vec<(String, String, crate::lineage::Step)> = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut roots: Vec<String> = Vec::new();
        let ids = std::iter::once(t.question.as_str()).chain(t.rows.iter().map(|r| r.id.as_str()));
        for id in ids {
            let Some(lineage) = crate::lineage::Lineage::build(graph, influence, id) else { continue };
            for (a, b, step) in lineage.links {
                if seen.insert((a.clone(), b.clone())) {
                    links.push((a, b, step));
                }
            }
            for r in lineage.roots {
                if !roots.contains(&r) {
                    roots.push(r);
                }
            }
        }
        if links.is_empty() {
            return None;
        }
        // Only the roots a drawn line leaves from (a hub's lineage lists
        // its own pages' roots, each one a line's start).
        roots.retain(|r| links.iter().any(|(a, _, _)| a == r));
        let has_row = |id: &str| t.rows.iter().any(|r| r.id == id);
        let mut ends: Vec<&str> = Vec::new();
        for (a, b, _) in &links {
            for id in [a.as_str(), b.as_str()] {
                if !has_row(id) && !ends.contains(&id) {
                    ends.push(id);
                }
            }
        }
        let mut rows: Vec<Row> = ends
            .into_iter()
            .filter_map(|id| {
                let p = graph.get(id)?;
                let when = crate::dates::parse(&p.dates);
                let span = when.as_ref().map(|w| span_of(w, t.now));
                Some(Row {
                    id: id.to_string(),
                    title: p.title.clone(),
                    group: Group::Lineage,
                    when_text: p.dates.clone(),
                    when,
                    span,
                    kind: crate::wording::kind_word(p),
                    // No link to the question: the page's own label.
                    label: p.label,
                    sources: 0,
                    label_by_agent: p.label_by_agent,
                    takes_label: p.what.takes_label() && p.question.is_none(),
                    agent_page: p.proposed,
                    stance: crate::graph::Stance::None,
                })
            })
            .collect();
        // Oldest first, undated last, then by title.
        rows.sort_by(|a, b| {
            let from = |r: &Row| r.span.map_or(f64::INFINITY, |s| s.from);
            from(a).total_cmp(&from(b)).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        // Roots in date order, as the rows.
        let start = |id: &str| graph.get(id).and_then(|p| crate::dates::parse(&p.dates)).map_or(f64::INFINITY, |w| span_of(&w, t.now).from);
        roots.sort_by(|a, b| start(a).total_cmp(&start(b)).then_with(|| a.cmp(b)));
        Some(Layer { links, roots, rows })
    }
}

/// Now as a year with its fraction (2026.92 in December 2026), from
/// `clock::wall()`, so a shot draws at its pinned day.
pub fn now_year() -> f64 {
    year_at(crate::clock::wall())
}

/// Seconds since 1970 as a year with its fraction.
pub fn year_at(secs: u64) -> f64 {
    1970.0 + secs as f64 / (365.2425 * 86400.0)
}

/// "375 BC", "1932".
pub fn year_words(year: f64) -> String {
    let y = year.floor() as i64;
    if y < 0 {
        format!("{} BC", -y)
    } else {
        y.to_string()
    }
}

/// A cut's words: "579 YEARS CUT · NONE OF ITS PAGES", or short
/// ("579 YRS CUT") where two cuts sit close or the window is small.
pub fn cut_words(years: f64, short: bool) -> String {
    let n = years.round().max(0.0) as u64;
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    if short {
        format!("{grouped} YRS CUT")
    } else {
        format!("{grouped} YEARS CUT · NONE OF ITS PAGES")
    }
}

/// Tick steps, in years, the smallest that keeps ticks `min_gap` apart.
const STEPS: [f64; 13] = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0];

fn nice_ticks(a: f64, b: f64, px: f32, min_gap: f32) -> Vec<f64> {
    let per = px as f64 / (b - a).max(1e-6);
    let step = STEPS.iter().copied().find(|s| s * per >= min_gap as f64).unwrap_or(5000.0);
    let mut out = Vec::new();
    let mut y = (a / step).ceil() * step;
    while y <= b {
        out.push(y);
        y += step;
    }
    out
}

/// One stretch of the axis with a linear scale.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Seg {
    pub from: f64,
    pub to: f64,
    pub xa: f32,
    pub xb: f32,
}

/// A cut between two stretches: fixed width, its years said in words.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Break {
    pub xa: f32,
    pub xb: f32,
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct Tick {
    pub year: f64,
    pub x: f32,
}

/// The broken axis.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize)]
pub struct Axis {
    pub segs: Vec<Seg>,
    pub breaks: Vec<Break>,
    pub ticks: Vec<Tick>,
}

impl Axis {
    /// From dated stretches and the axis's left and right edges, with
    /// breaks `break_w` wide.
    pub fn build(stretches: &[(f64, f64)], x0: f32, x1: f32, break_w: f32) -> Axis {
        let mut iv: Vec<(f64, f64)> = stretches.to_vec();
        if iv.is_empty() {
            return Axis::default();
        }
        iv.sort_by(|p, q| p.0.total_cmp(&q.0));
        let lo = iv.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
        let hi = iv.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
        // A gap longer than a tenth of the whole and at least 40 years.
        let g = (0.1 * (hi - lo)).max(40.0);
        let mut cl: Vec<(f64, f64)> = Vec::new();
        for (a, b) in iv {
            match cl.last_mut() {
                Some(c) if a - c.1 <= g => c.1 = c.1.max(b),
                _ => cl.push((a, b)),
            }
        }
        for c in &mut cl {
            let pad = ((c.1 - c.0) * 0.04).max(1.0);
            c.0 -= pad;
            c.1 += pad;
        }
        let room = (x1 - x0 - (cl.len() - 1) as f32 * break_w).max(1.0);
        // Each stretch's width grows with its years^0.6, at least a few.
        let wt: Vec<f64> = cl.iter().map(|c| (c.1 - c.0).powf(0.6).max(6.0)).collect();
        let sum: f64 = wt.iter().sum();
        let mut segs = Vec::new();
        let mut x = x0;
        for (c, w) in cl.iter().zip(&wt) {
            let w = room * (*w / sum) as f32;
            segs.push(Seg { from: c.0, to: c.1, xa: x, xb: x + w });
            x += w + break_w;
        }
        let breaks = segs.windows(2).map(|p| Break { xa: p[0].xb, xb: p[1].xa, from: p[0].to, to: p[1].from }).collect();
        let mut axis = Axis { segs, breaks, ticks: Vec::new() };
        let ticks: Vec<Tick> = axis.segs.iter().flat_map(|s| nice_ticks(s.from, s.to, s.xb - s.xa, 72.0)).map(|year| Tick { year, x: 0.0 }).collect();
        axis.ticks = ticks.into_iter().map(|t| Tick { year: t.year, x: axis.x(t.year) }).collect();
        axis
    }

    /// Where `year` is on the axis.
    pub fn x(&self, year: f64) -> f32 {
        for (i, s) in self.segs.iter().enumerate() {
            if year > s.to {
                continue;
            }
            if year >= s.from {
                return s.xa + ((year - s.from) / (s.to - s.from)) as f32 * (s.xb - s.xa);
            }
            if i == 0 {
                return s.xa;
            }
            // Inside a break: across its fixed width.
            let p = self.segs[i - 1];
            return p.xb + ((year - p.to) / (s.from - p.to)) as f32 * (s.xa - p.xb);
        }
        self.segs.last().map_or(0.0, |s| s.xb)
    }
}

/// Writes the test library the timeline tests, shots and walks use into
/// `dir` (a fresh folder): a question with stances, a BC page and a cut,
/// an open span, an agent's page and label, two undated pages, a page
/// with no children, a question with 24 pages, and a page on its own.
#[doc(hidden)]
pub fn write_fixture(dir: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir.join("pages"))?;
    std::fs::write(dir.join("README.md"), "# Library\n\nThe truth rules.\n")?;
    let page = |title: &str, when: &str, kind: &str, extra: &str| {
        let when = if when.is_empty() { String::new() } else { format!("when: {when}\n") };
        format!("---\ntitle: {title}\nkind: {kind}\n{when}{extra}---\nText for {title}.\n")
    };
    let mut pages = vec![
        ("topic", "---\ntitle: Minds\nparents:\n  - library\n---\nA topic.\n".to_string()),
        (
            "q",
            page(
                "Does the mind run on stories?",
                "",
                "question\nstate: open",
                "sources:\n  - Plato, Republic VII\n  - Bartlett, Remembering (1932)\nparents:\n  - topic\nchildren:\n  - cave | for | DOCUMENTED | 1\n  - bartlett | for | DOCUMENTED | 1, 2\n  - script | for | DISPUTED\n  - narr | for | agent: DOCUMENTED | 1\n  - frame\n  - prime | against | DISPUTED\n  - replic | against | DOCUMENTED | 1\n  - undated | for | DOCUMENTED | 1\n  - renaiss\n",
            ),
        ),
        ("cave", page("Plato's cave: prisoners take shadows for the world", "c. 375 BC", "claim", "")),
        ("bartlett", page("Bartlett's War of the Ghosts: memory rebuilds a story", "1932", "claim", "")),
        ("script", page("Schank and Abelson: scripts run everyday understanding", "1977–1990", "claim", "from: agent\n")),
        ("narr", page("Narrative psychology: a self is a story it tells", "c. 1990–", "claim", "")),
        ("frame", page("Goffman's frame analysis", "1974", "position", "")),
        ("prime", page("Priming studies fail to replicate", "2016", "claim", "")),
        ("replic", page("The replication drive starts", "Feb 2005", "claim", "")),
        ("undated", page("A story with no date on it", "", "claim", "")),
        ("renaiss", page("The Renaissance tells itself stories", "the Renaissance", "thing", "")),
        ("orphan", page("A page on its own", "1999", "claim", "")),
        // Meanwhile (step 6.7a): pages from q's years, linked or not, with
        // subjects of their own, from a parent, or none; a parent loop; a
        // page in q's cut; and pages it leaves out.
        ("mw-tech", page("Valves give way to transistors", "1950", "claim", "subjects: [technology]\njumps:\n  - mw-hub\n")),
        ("mw-hub", page("Hub: the page with the most links", "1990", "claim", "subjects: [technology]\njumps:\n  - mw-tech\n  - mw-bc\n  - mw-linked\n")),
        ("mw-linked", page("Linked: a jump to the question", "1985", "claim", "subjects: [psychology]\njumps:\n  - q\n")),
        ("mw-parent", page("A parent with subjects, music first", "", "topic", "subjects: [music, history]\n")),
        ("mw-kid", page("Kid: its subject comes from its parent", "1960", "claim", "parents:\n  - mw-parent\n")),
        ("mw-nosub", page("A parent with no subjects", "", "topic", "")),
        ("mw-nosub-kid", page("No subject anywhere up its parents", "1970", "claim", "parents:\n  - mw-nosub\n")),
        ("loop-a", page("Loop A: its parent is its child", "1980", "claim", "parents:\n  - loop-b\n")),
        ("loop-b", page("Loop B: its parent is its child", "1981", "claim", "parents:\n  - loop-a\n")),
        ("mw-bc", page("A page inside the cut", "c. 300 BC", "claim", "subjects: [history]\n")),
        ("mw-recent", page("Recent: starts this year", "2026", "claim", "subjects: [technology]\n")),
        ("mw-early", page("Early: a year before the first start", "376 BC", "claim", "subjects: [history]\n")),
        ("mw-nowhen", page("No when: at all", "", "claim", "subjects: [history]\n")),
        ("mw-unread", page("A when: Delve can't read", "the Middle Ages", "claim", "subjects: [history]\n")),
        // A dated question, so leaving the question out shows.
        ("q2", page("Did the nineties overlap?", "1995", "question\nstate: open", "parents:\n  - topic\nchildren:\n  - kid2 | for | DOCUMENTED | 1\n")),
        ("kid2", page("The nineties' page", "1995–2000", "claim", "")),
    ];
    let kids: String = (1..=24).map(|i| format!("  - b{i:02} | for | DOCUMENTED | 1\n")).collect();
    pages.push(("big", page("Twenty-four pages: a crowded question", "", "question\nstate: open", &format!("parents:\n  - topic\nchildren:\n{kids}"))));
    for i in 1..=24 {
        let id = format!("b{i:02}");
        let text = page(&format!("Crowded page {i:02}, with a long title that runs past its column"), &format!("{}", 2000 + i), "claim", "");
        std::fs::write(dir.join(format!("pages/{id}.md")), text)?;
    }
    for (id, text) in pages {
        std::fs::write(dir.join(format!("pages/{id}.md")), text)?;
    }
    Ok(())
}

/// The lineage fixture (`lineage::write_fixture`) plus a question whose
/// rows reach pages it doesn't hold (step 6.8a): "Did feedback come from
/// war work?" has Wiener (1948, from Maxwell 1868 and Teleology c. 350 BC
/// by influence links), a 1960 page and an undated one, so Teleology
/// and Maxwell get LINEAGE rows. Its hub's own timeline (`hub`, Bernays)
/// holds six of its cluster's pages as rows.
#[doc(hidden)]
pub fn write_lineage_fixture(dir: &std::path::Path) -> std::io::Result<()> {
    crate::lineage::write_fixture(dir)?;
    std::fs::write(dir.join("pages/fq.md"), "---\ntitle: Did feedback come from war work?\nkind: question\nstate: open\nparents:\n  - topic\nchildren:\n  - wiener | for | DOCUMENTED | 1\n  - fq-1960\n  - fq-nodate | against | DISPUTED\n---\nA question.\n")?;
    std::fs::write(dir.join("pages/fq-1960.md"), "---\ntitle: Feedback reaches the factory floor\nkind: claim\nwhen: 1960\n---\nText.\n")?;
    std::fs::write(dir.join("pages/fq-nodate.md"), "---\ntitle: A war story with no date\nkind: claim\n---\nText.\n")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 2026.9;

    fn lineage_library(name: &str) -> (Graph, crate::testdir::TestDir) {
        let dir = crate::testdir::TestDir::unmade(&format!("timeline-lineage-{name}"));
        write_lineage_fixture(&dir).unwrap();
        (crate::graph::load(&dir), dir)
    }

    /// 6.8a test 3: a page the lines reach with no row (Teleology and
    /// Maxwell on "Did feedback come from war work?") gets a LINEAGE row,
    /// oldest first, after NO DATE; with the layer off it has none.
    #[test]
    fn lineage_rows_for_pages_with_no_row() {
        let (g, _dir) = lineage_library("rows");
        let influence = crate::lineage::Influence::of(&g);
        let mut t = Timeline::build(&g, "fq", NOW).unwrap();
        let off: Vec<String> = t.rows.iter().map(|r| r.id.clone()).collect();
        assert_eq!(off, ["wiener", "fq-1960", "fq-nodate"], "the question's own rows");
        let layer = Layer::build(&g, &influence, &t).expect("Wiener's lineage has influence links");
        let ids: Vec<&str> = layer.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["teleo", "gov"], "oldest first");
        assert!(layer.rows.iter().all(|r| r.group == Group::Lineage));
        t.add_layer(&layer);
        let on: Vec<&str> = t.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(on, ["wiener", "fq-1960", "fq-nodate", "teleo", "gov"], "after NO DATE");
        assert_eq!(t.count(Group::Lineage), 2);
        t.drop_layer();
        let back: Vec<String> = t.rows.iter().map(|r| r.id.clone()).collect();
        assert_eq!(back, off, "with the layer off it has none");
        // A row the lines reach keeps its own row: none twice.
        let hub = Timeline::build(&g, "hub", NOW).unwrap();
        let layer = Layer::build(&g, &influence, &hub).unwrap();
        for r in &layer.rows {
            assert!(!hub.rows.iter().any(|h| h.id == r.id), "{} has a row already", r.id);
        }
        assert!(layer.rows.iter().any(|r| r.id == "prop"), "Propaganda isn't a child of the hub: a LINEAGE row");
    }

    /// 6.8a test 4: the axis with the layer on spans the LINEAGE rows too:
    /// Teleology (c. 350 BC) adds a cut; with it off the axis is as before.
    #[test]
    fn the_axis_spans_the_lineage_rows() {
        let (g, _dir) = lineage_library("axis");
        let influence = crate::lineage::Influence::of(&g);
        let mut t = Timeline::build(&g, "fq", NOW).unwrap();
        let before = Axis::build(&t.stretches(), 300.0, 1500.0, 74.0);
        assert!(before.breaks.is_empty(), "1948 to 1990: no cut");
        let layer = Layer::build(&g, &influence, &t).unwrap();
        t.add_layer(&layer);
        let on = Axis::build(&t.stretches(), 300.0, 1500.0, 74.0);
        assert!(!on.breaks.is_empty(), "Teleology's gap is cut: {on:?}");
        assert!(on.segs[0].from < -300.0, "the axis starts at Teleology");
        assert!(on.breaks.iter().any(|b| b.to - b.from > 2000.0), "the cut says Teleology's years: {:?}", on.breaks);
        t.drop_layer();
        assert_eq!(Axis::build(&t.stretches(), 300.0, 1500.0, 74.0), before, "off: as before");
    }

    /// 6.8a test 1 (data): every influence link of the rows' lineages
    /// (and the question's), each once; none where there are none.
    #[test]
    fn the_layer_holds_every_link_once() {
        let (g, _dir) = lineage_library("links");
        let influence = crate::lineage::Influence::of(&g);
        let t = Timeline::build(&g, "fq", NOW).unwrap();
        let layer = Layer::build(&g, &influence, &t).unwrap();
        let mut pairs: Vec<(&str, &str)> = layer.links.iter().map(|(a, b, _)| (a.as_str(), b.as_str())).collect();
        pairs.sort();
        assert_eq!(pairs, [("gov", "wiener"), ("teleo", "wiener")]);
        assert_eq!(layer.roots, ["teleo", "gov"]);
        // The hub's timeline: its whole cluster (the question's lineage),
        // each link once, as the lineage view counts it.
        let hub = Timeline::build(&g, "hub", NOW).unwrap();
        let layer = Layer::build(&g, &influence, &hub).unwrap();
        let cluster = crate::lineage::Lineage::build(&g, &influence, "hub").unwrap();
        let mut got: Vec<(String, String)> = layer.links.iter().map(|(a, b, _)| (a.clone(), b.clone())).collect();
        let n = got.len();
        got.sort();
        got.dedup();
        assert_eq!(got.len(), n, "each link once");
        for (a, b, _) in &cluster.links {
            assert!(got.contains(&(a.clone(), b.clone())), "{a} → {b}");
        }
        // No influence link anywhere on it: no layer.
        let (g2, _dir2) = library("no-links");
        let t = Timeline::build(&g2, "q", NOW).unwrap();
        assert_eq!(Layer::build(&g2, &crate::lineage::Influence::of(&g2), &t), None);
    }

    fn library(name: &str) -> (Graph, crate::testdir::TestDir) {
        let dir = crate::testdir::TestDir::unmade(&format!("timeline-{name}"));
        write_fixture(&dir).unwrap();
        (crate::graph::load(&dir), dir)
    }

    fn row<'a>(t: &'a Timeline, id: &str) -> &'a Row {
        t.rows.iter().find(|r| r.id == id).unwrap_or_else(|| panic!("no row {id}"))
    }

    /// Now comes from `clock::wall()`, which a shot pins, so open ends and
    /// padding don't move between runs of `bin/shots` (review, Dec 2 2026).
    #[test]
    fn now_is_the_clock_a_shot_pins() {
        let shot = year_at(crate::clock::SHOT_NOW);
        assert!((2026.9..2026.92).contains(&shot), "Nov 29 2026: {shot}");
        let src = include_str!("timeline.rs");
        let body = src.split("pub fn now_year()").nth(1).and_then(|s| s.split("\n}").next()).unwrap();
        assert!(body.contains("clock::wall()") && !body.contains("SystemTime"), "now_year reads clock::wall(): {body}");
    }

    /// Test 1: the rows are the question's children, one row each, read by
    /// `dates::parse`; none is dropped.
    #[test]
    fn the_rows_are_the_questions_children_none_dropped() {
        let (g, _) = library("rows");
        let t = Timeline::build(&g, "q", NOW).expect("q has children");
        let mut ids: Vec<&str> = t.rows.iter().map(|r| r.id.as_str()).collect();
        ids.sort();
        assert_eq!(ids, ["bartlett", "cave", "frame", "narr", "prime", "renaiss", "replic", "script", "undated"]);
        for r in &t.rows {
            assert_eq!(r.when, crate::dates::parse(&g.get(&r.id).unwrap().dates), "{}", r.id);
        }
        let big = Timeline::build(&g, "big", NOW).unwrap();
        assert_eq!(big.rows.len(), 24);
        assert_eq!(Timeline::build(&g, "orphan", NOW), None, "no children: no timeline of its own");
    }

    /// Test 2: FOR first, NO STANCE on the line, AGAINST below; inside
    /// each, oldest start first, then title. NO DATE last.
    #[test]
    fn groups_in_order_oldest_first() {
        let (g, _) = library("order");
        let t = Timeline::build(&g, "q", NOW).unwrap();
        let ids: Vec<&str> = t.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["cave", "bartlett", "script", "narr", "frame", "replic", "prime", "undated", "renaiss"]);
        let groups: Vec<Group> = t.rows.iter().map(|r| r.group).collect();
        use Group::*;
        assert_eq!(groups, [For, For, For, For, NoStance, Against, Against, NoDate, NoDate]);
        // Same start: by title.
        let big = Timeline::build(&g, "big", NOW).unwrap();
        assert!(big.rows.windows(2).all(|w| w[0].span.unwrap().from <= w[1].span.unwrap().from));
    }

    /// Test 3: no `when:` and an unreadable one are both NO DATE rows,
    /// after AGAINST, each saying why; the counts say NO DATE 2.
    #[test]
    fn undated_rows_say_why_and_are_counted() {
        let (g, _) = library("undated");
        let t = Timeline::build(&g, "q", NOW).unwrap();
        assert_eq!(row(&t, "undated").group, Group::NoDate);
        assert_eq!(row(&t, "renaiss").group, Group::NoDate);
        assert_eq!(row(&t, "undated").why_undated().as_deref(), Some("no when: on the page"));
        assert_eq!(row(&t, "renaiss").why_undated().as_deref(), Some("when: \"the Renaissance\" · Delve can't read it"));
        assert_eq!(row(&t, "cave").why_undated(), None);
        assert_eq!(t.count(Group::NoDate), 2);
        assert_eq!(t.counts_words(), "4 FOR · 2 AGAINST · 1 NO STANCE · 2 NO DATE");
        // The undated row's words start with why, then its stance.
        assert_eq!(row(&t, "undated").words(), ["no when: on the page", "FOR", "CLAIM", "DOCUMENTED, 1 SOURCE"]);
    }

    /// Test 4: the broken axis.
    #[test]
    fn a_long_gap_is_cut_and_stretches_stay_linear() {
        let (g, _) = library("axis");
        let t = Timeline::build(&g, "q", NOW).unwrap();
        // c. 375 BC, then 1932 to now: one cut.
        let ax = Axis::build(&t.stretches(), 300.0, 1500.0, 74.0);
        assert_eq!(ax.breaks.len(), 1, "{ax:?}");
        assert_eq!(ax.segs.len(), 2);
        let b = ax.breaks[0];
        assert!((b.xb - b.xa - 74.0).abs() < 0.01, "a fixed-width break");
        assert!(b.from < -300.0 && b.to > 1900.0 && b.to < 1932.0, "{b:?}");
        // Linear inside a stretch: equal years, equal widths.
        let d1 = ax.x(1950.0) - ax.x(1940.0);
        let d2 = ax.x(2010.0) - ax.x(2000.0);
        assert!(d1 > 0.0 && (d1 - d2).abs() < 0.01, "{d1} {d2}");
        // The axis spans its edges; ticks sit inside their stretch.
        assert!((ax.segs[0].xa - 300.0).abs() < 0.01 && (ax.segs[1].xb - 1500.0).abs() < 0.01);
        assert!(!ax.ticks.is_empty());
        for tick in &ax.ticks {
            assert!(ax.segs.iter().any(|s| tick.x >= s.xa - 0.01 && tick.x <= s.xb + 0.01), "{tick:?}");
        }
        // A gap under 40 years isn't cut, even past a tenth of the span.
        let ax = Axis::build(&[(1900.0, 1901.0), (1935.0, 1936.0), (1950.0, 2016.0)], 0.0, 1000.0, 74.0);
        assert!(ax.breaks.is_empty(), "{ax:?}");
        // A gap of 99 years under a tenth of 2,000 isn't cut; 1,399 is.
        let ax = Axis::build(&[(0.0, 1.0), (100.0, 101.0), (1500.0, 2000.0)], 0.0, 1000.0, 74.0);
        assert_eq!(ax.breaks.len(), 1);
        // Its words.
        assert_eq!(cut_words(579.4, false), "579 YEARS CUT · NONE OF ITS PAGES");
        assert_eq!(cut_words(254.0, true), "254 YRS CUT");
        assert_eq!(cut_words(2306.0, false), "2,306 YEARS CUT · NONE OF ITS PAGES");
    }

    /// Test 5: the marks and the row's words.
    #[test]
    fn marks_and_words() {
        let (g, _) = library("marks");
        let t = Timeline::build(&g, "q", NOW).unwrap();
        assert_eq!(row(&t, "cave").mark(), Some(Mark::Diamond { at: -374.5, soft: true }));
        assert_eq!(row(&t, "bartlett").mark(), Some(Mark::Diamond { at: 1932.5, soft: false }));
        assert_eq!(row(&t, "script").mark(), Some(Mark::Bar { from: 1977.0, to: 1991.0, soft_from: false, soft_to: false, open: false }));
        assert_eq!(row(&t, "narr").mark(), Some(Mark::Bar { from: 1990.0, to: NOW, soft_from: true, soft_to: false, open: true }));
        match row(&t, "replic").mark() {
            Some(Mark::Diamond { at, soft: false }) => assert!((at - (2005.0 + 1.5 / 12.0)).abs() < 1e-9),
            other => panic!("a month is a diamond: {other:?}"),
        }
        assert_eq!(row(&t, "undated").mark(), None);
        // The date as written, the kind, the label in words, AGENT'S.
        assert_eq!(row(&t, "cave").words(), ["c. 375 BC", "CLAIM", "DOCUMENTED, 1 SOURCE"]);
        assert_eq!(row(&t, "bartlett").words(), ["1932", "CLAIM", "DOCUMENTED, 2 SOURCES"]);
        assert_eq!(row(&t, "script").words(), ["1977–1990", "CLAIM", "DISPUTED", "AGENT'S"]);
        assert_eq!(row(&t, "narr").words(), ["c. 1990–", "CLAIM", "AGENT SAYS DOCUMENTED"]);
        assert_eq!(row(&t, "frame").words(), ["1974", "POSITION", "TAKES NO LABEL"]);
        // How each was read, for the side pane.
        assert_eq!(row(&t, "narr").read_as(), "from 1990 (c.), still going");
        assert_eq!(row(&t, "script").read_as(), "1977 to 1990, a span");
        assert_eq!(row(&t, "cave").read_as(), "one year, 375 BC (c.)");
        assert_eq!(row(&t, "replic").read_as(), "one month, Feb 2005");
        assert_eq!(row(&t, "renaiss").read_as(), "Delve can't read it: listed with the undated");
    }

    /// Whose timeline: the centre's with children; else its parent's,
    /// with the centre selected; none on a page with neither.
    #[test]
    fn whose_timeline_t_opens() {
        let (g, _) = library("whose");
        assert_eq!(whose(&g, "q", None), Some(("q".into(), None)));
        assert_eq!(whose(&g, "bartlett", None), Some(("q".into(), Some("bartlett".into()))));
        assert_eq!(whose(&g, "bartlett", Some("q")), Some(("q".into(), Some("bartlett".into()))));
        assert_eq!(whose(&g, "orphan", None), None);
        assert_eq!(refusal(&g, "orphan", None), Some(NO_ROWS));
        assert_eq!(refusal(&g, "q", None), None);
    }

    /// 7.6a test 9: a crux child is in no group, not NO STANCE and not NO
    /// DATE: the count line counts 1 for and 1 no stance, and the crux has
    /// no row. It's still the question's child on the map.
    #[test]
    fn a_crux_has_no_row_and_no_count() {
        let dir = crate::testdir::TestDir::new("timeline-crux");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        let pages = [
            ("q", "title: Q?\nkind: question\nchildren:\n  - f | for\n  - n\n  - c | crux\n"),
            ("f", "title: F\nkind: claim\nwhen: 1990\n"),
            ("n", "title: N\nkind: claim\nwhen: 2000\n"),
            ("c", "title: C?\nkind: question\nwhen: 2010\n"),
        ];
        for (id, lines) in pages {
            std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
        }
        let g = crate::graph::load(&dir);
        assert!(g.neighbours("q").children.iter().any(|n| n.id == "c"), "the crux is q's child: {:?}", g.problems);
        let t = Timeline::build(&g, "q", NOW).unwrap();
        assert_eq!(t.counts_words(), "1 FOR · 0 AGAINST · 1 NO STANCE · 0 NO DATE");
        assert!(!t.rows.iter().any(|r| r.id == "c"), "no row for the crux: {:?}", t.rows);
    }

    /// 7.6a review: a crux with no children that is also a plain child of
    /// a topic opens the topic's timeline with itself selected, whichever
    /// parent it came in through and whichever parent sorts first; its
    /// question never counts as the parent, since the crux has no row there.
    /// A crux whose only parent is its question still has nowhere to go.
    #[test]
    fn t_on_a_crux_skips_its_question() {
        let dir = crate::testdir::TestDir::new("timeline-crux-parents");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        let pages = [
            ("a-question", "title: Q?\nkind: question\nchildren:\n  - c | crux\n  - lone | crux\n"),
            ("z-topic", "title: Topic\nchildren:\n  - c\n"),
            ("c", "title: C?\nkind: question\nwhen: 2010\n"),
            ("lone", "title: Lone?\nkind: question\nwhen: 2011\n"),
        ];
        for (id, lines) in pages {
            std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
        }
        let g = crate::graph::load(&dir);
        assert!(g.problems.is_empty(), "{:?}", g.problems);
        let topic = Some(("z-topic".to_string(), Some("c".to_string())));
        assert_eq!(whose(&g, "c", None), topic, "first parent is the question");
        assert_eq!(whose(&g, "c", Some("a-question")), topic, "came in from the question");
        assert_eq!(whose(&g, "c", Some("z-topic")), topic, "came in from the topic");
        assert_eq!(refusal(&g, "c", Some("a-question")), None);
        assert_eq!(whose(&g, "lone", None), None);
        assert_eq!(whose(&g, "lone", Some("a-question")), None);
        assert_eq!(refusal(&g, "lone", None), Some(NO_ROWS));
        // A question whose only children are cruxes is a page with no
        // children: with no plain parent it has nowhere to go.
        assert_eq!(whose(&g, "a-question", None), None);
        assert_eq!(refusal(&g, "a-question", None), Some(NO_ROWS));
    }

    /// 7.6a review: a question whose only children are cruxes, under a
    /// topic, opens the topic's timeline with itself selected.
    #[test]
    fn a_crux_only_question_opens_its_parents_timeline() {
        let dir = crate::testdir::TestDir::new("timeline-crux-only");
        std::fs::create_dir_all(dir.join("pages")).unwrap();
        std::fs::write(dir.join("README.md"), "# Library\n").unwrap();
        let pages = [
            ("topic", "title: Topic\nchildren:\n  - q\n"),
            ("q", "title: Q?\nkind: question\nwhen: 2000\nchildren:\n  - c | crux\n"),
            ("c", "title: C?\nkind: question\n"),
        ];
        for (id, lines) in pages {
            std::fs::write(dir.join(format!("pages/{id}.md")), format!("---\n{lines}---\nText.\n")).unwrap();
        }
        let g = crate::graph::load(&dir);
        assert!(g.problems.is_empty(), "{:?}", g.problems);
        assert_eq!(whose(&g, "q", None), Some(("topic".into(), Some("q".into()))));
        assert_eq!(refusal(&g, "q", None), None);
    }
}
