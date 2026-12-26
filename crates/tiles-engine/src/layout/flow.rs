//! The flow (Sankey): how a count splits and joins across two to four
//! stages. Each node is a grey bar as tall as its count on one scale shared
//! by every stage, written with its count and its share of the first stage;
//! each flow is a ribbon as thick as its count from one stage to the next,
//! stacked within the nodes it leaves and reaches. The flow the title names
//! takes the accent, or red for a bad finding, and the rest are track grey
//! (playbook M25, ADR-169).

use skia_safe::Rect;
use tiles_intent::{Intent, IntentError};

use super::{Ctx, MIDDLE, PAD, f, overlaps, text_rect};
use crate::color::Rgba;
use crate::format::NumberFormat;
use crate::scene::{Anchor, Corners, Emphasis, Grow, Item, Part, PathOp, Shape};
use crate::text::Style;

/// The most stages a flow draws.
pub(crate) const MAX_STAGES: usize = 4;

/// The most nodes one stage labels.
pub(crate) const MAX_NODES: usize = 8;

/// The plot's height when its labels need no more.
const HEIGHT: f32 = 220.0;

/// A node bar's width.
const NODE_W: f32 = 10.0;

/// Room between two nodes of a stage.
const NODE_GAP: f32 = 12.0;

/// The thinnest node bar drawn, so a node of almost nothing still shows.
const MIN_NODE: f32 = 2.0;

/// Line height of a node's two label lines, in units of their type size.
const LEADING: f32 = 1.3;

/// Room between two label blocks pushed apart.
const LABEL_GAP: f32 = 2.0;

/// The least run of ribbon left clear between a stage's labels and the
/// next stage's, so a gap is never all text.
const MIN_RUN: f32 = 24.0;

/// Steps a ribbon's edge is sampled at, to test text against it.
const SAMPLES: usize = 48;

/// One node: a name in one stage, with the count through it.
#[derive(Debug, Clone)]
struct Node {
    label: String,
    stage: usize,
    inflow: f64,
    outflow: f64,
}

impl Node {
    /// The count through the node: what enters it, or what leaves a node
    /// nothing enters.
    fn value(&self) -> f64 {
        self.inflow.max(self.outflow)
    }
}

/// One flow between two nodes of neighbouring stages, summed over the rows
/// that send it.
#[derive(Debug, Clone)]
struct Link {
    from: usize,
    to: usize,
    value: f64,
    rows: Vec<usize>,
    label: Option<String>,
}

/// The nodes and flows an intent sends.
#[derive(Debug, Clone)]
struct Graph {
    nodes: Vec<Node>,
    links: Vec<Link>,
    stages: usize,
}

impl Graph {
    /// Each stage's nodes, in the order their names first appear.
    fn stage(&self, s: usize) -> Vec<usize> {
        (0..self.nodes.len())
            .filter(|&n| self.nodes[n].stage == s)
            .collect()
    }
}

fn refuse(key: &str, problem: String, fix: &str) -> IntentError {
    IntentError::new(key, problem, fix)
}

/// Reads the flows: one link per pair of nodes, nodes in the order their
/// names first appear, each in the stage of its longest path from a node
/// nothing enters.
fn graph(intent: &Intent) -> Result<Graph, IntentError> {
    let (Some(xc), Some(tc), Some(yc)) =
        (intent.column("x"), intent.column("to"), intent.column("y"))
    else {
        return Err(refuse(
            "fields",
            "a flow needs x, to and y".into(),
            "name the columns a flow leaves, reaches and counts",
        ));
    };
    let lc = intent.column("label");
    let mut nodes: Vec<Node> = Vec::new();
    let mut links: Vec<Link> = Vec::new();
    let node = |name: String, nodes: &mut Vec<Node>| -> usize {
        if let Some(i) = nodes.iter().position(|n| n.label == name) {
            return i;
        }
        nodes.push(Node {
            label: name,
            stage: 0,
            inflow: 0.0,
            outflow: 0.0,
        });
        nodes.len() - 1
    };
    for (r, row) in intent.table.rows.iter().enumerate() {
        let Some(v) = row[yc].number() else {
            continue;
        };
        let (from, to) = (row[xc].label(), row[tc].label());
        if v < 0.0 {
            return Err(refuse(
                "data.rows",
                format!(
                    "row {} sends a count below zero from \"{from}\" to \"{to}\"",
                    intent.sent_row(r)
                ),
                "send how many went each way, a count of zero or more",
            ));
        }
        if from == to {
            return Err(refuse(
                "data.rows",
                format!("row {} flows from \"{from}\" to itself", intent.sent_row(r)),
                "send each flow between two different nodes",
            ));
        }
        let a = node(from, &mut nodes);
        let b = node(to, &mut nodes);
        if nodes.len() > MAX_STAGES * MAX_NODES {
            return Err(refuse(
                "data.rows",
                format!(
                    "more than {} nodes is more than a flow can label",
                    MAX_STAGES * MAX_NODES
                ),
                "group the smaller flows as Other",
            ));
        }
        nodes[a].outflow += v;
        nodes[b].inflow += v;
        let label = lc.map(|c| row[c].label()).filter(|l| !l.is_empty());
        match links.iter_mut().find(|l| l.from == a && l.to == b) {
            // Rows for one pair of nodes draw as one ribbon, so they sum
            // only under one label: a ribbon written with one row's label
            // and the sum of two would state a count no row has.
            Some(l) if l.label != label => {
                return Err(two_labels(
                    intent,
                    (l, r),
                    (&nodes[a], &nodes[b]),
                    label.as_deref(),
                ));
            }
            Some(l) => {
                l.value += v;
                l.rows.push(r);
            }
            None => links.push(Link {
                from: a,
                to: b,
                value: v,
                rows: vec![r],
                label,
            }),
        }
    }
    let stages = place(&mut nodes, &links)?;
    Ok(Graph {
        nodes,
        links,
        stages,
    })
}

/// The refusal of rows for one pair of nodes under different labels: they
/// draw as one ribbon, so they sum only under one label, and a ribbon
/// written with one row's label over the sum of two would state a count no
/// row has.
fn two_labels(
    intent: &Intent,
    (link, row): (&Link, usize),
    (from, to): (&Node, &Node),
    label: Option<&str>,
) -> IntentError {
    let named = |l: Option<&str>| l.map_or_else(|| "no label".to_string(), |t| format!("\"{t}\""));
    refuse(
        "data.rows",
        format!(
            "rows {} and {} both run from \"{}\" to \"{}\" but carry {} and {}",
            intent.sent_row(link.rows[0]),
            intent.sent_row(row),
            from.label,
            to.label,
            named(link.label.as_deref()),
            named(label)
        ),
        "send one row for each pair of nodes, or give its rows one label",
    )
}

/// Puts each node in the stage of its longest path from a node nothing
/// enters, and returns how many stages there are: a loop never settles, and
/// a flow must run from one stage to the next, through at most
/// [`MAX_STAGES`] stages of at most [`MAX_NODES`] nodes.
fn place(nodes: &mut [Node], links: &[Link]) -> Result<usize, IntentError> {
    // Longest path from a node nothing enters. Without a loop no path
    // passes more nodes than there are; with one, a node climbs that far,
    // and walking back that many steps along what raised each node lands
    // on the loop.
    let count = nodes.len();
    let mut raised_by: Vec<Option<usize>> = vec![None; count];
    loop {
        let mut moved = false;
        for l in links {
            if nodes[l.to].stage < nodes[l.from].stage + 1 {
                nodes[l.to].stage = nodes[l.from].stage + 1;
                raised_by[l.to] = Some(l.from);
                moved = true;
            }
        }
        if !moved {
            break;
        }
        if let Some(mut at) = (0..count).find(|&n| nodes[n].stage >= count) {
            for _ in 0..count {
                at = raised_by[at].unwrap_or(at);
            }
            return Err(refuse(
                "data.rows",
                format!("the flows run in a loop through \"{}\"", nodes[at].label),
                "send flows that only run forward, from one stage to the next",
            ));
        }
    }
    if let Some(l) = links
        .iter()
        .find(|l| nodes[l.to].stage != nodes[l.from].stage + 1)
    {
        return Err(refuse(
            "data.rows",
            format!(
                "the flow from \"{}\" to \"{}\" skips a stage",
                nodes[l.from].label, nodes[l.to].label
            ),
            "send each flow from one stage to the next, through a node between them",
        ));
    }
    let stages = nodes.iter().map(|n| n.stage + 1).max().unwrap_or(0);
    if stages > MAX_STAGES {
        return Err(refuse(
            "data.rows",
            format!("{stages} stages is more than a flow can draw ({MAX_STAGES})"),
            "join stages so the flow runs through two to four",
        ));
    }
    for s in 0..stages {
        let n = nodes.iter().filter(|n| n.stage == s).count();
        if n > MAX_NODES {
            return Err(refuse(
                "data.rows",
                format!(
                    "{n} nodes in stage {} is more than a flow can label ({MAX_NODES})",
                    s + 1
                ),
                "group the smaller flows as Other",
            ));
        }
    }
    Ok(stages)
}

/// Checks a flow's rows: counts of zero or more between two different
/// nodes, running forward one stage at a time through two to four stages,
/// at most [`MAX_NODES`] nodes in each.
pub(super) fn check(intent: &Intent) -> Result<(), IntentError> {
    graph(intent).map(|_| ())
}

/// A share of the first stage as written: whole percent, and `<1` or `>99`
/// where it only rounds to 0 or 100, as shares read (playbook M12).
fn share_text(s: f64) -> String {
    if s > 0.0 && s < 0.5 {
        "<1%".into()
    } else if (99.5..100.0).contains(&s) {
        ">99%".into()
    } else {
        format!("{}%", NumberFormat::for_values(&[0.0]).format(s.round()))
    }
}

/// Tops for blocks `h` tall that want to centre on `centres` (in order, top
/// to bottom), at least `gap` apart and within `lo` to `hi` where they fit:
/// each as near its centre as the ones before and after it allow.
pub(super) fn spread(centres: &[f32], h: f32, gap: f32, lo: f32, hi: f32) -> Vec<f32> {
    let mut tops: Vec<f32> = Vec::with_capacity(centres.len());
    for (i, c) in centres.iter().enumerate() {
        let want = (c - h / 2.0).max(lo);
        let top = match i.checked_sub(1) {
            Some(p) => want.max(tops[p] + h + gap),
            None => want,
        };
        tops.push(top);
    }
    let mut limit = hi;
    for top in tops.iter_mut().rev() {
        if *top + h > limit {
            *top = limit - h;
        }
        limit = *top - gap;
    }
    let mut floor = lo;
    for top in &mut tops {
        if *top < floor {
            *top = floor;
        }
        floor = *top + h + gap;
    }
    tops
}

/// A ribbon from the band `(y0, h)` at `x0` to the band `(y1, h)` at `x1`,
/// its edges eased into and out of the horizontal.
fn ribbon(x0: f32, x1: f32, y0: f32, y1: f32, h: f32) -> Vec<PathOp> {
    let xm = f32::midpoint(x0, x1);
    vec![
        PathOp::Move(x0, y0),
        PathOp::Cubic((xm, y0), (xm, y1), (x1, y1)),
        PathOp::Line(x1, y1 + h),
        PathOp::Cubic((xm, y1 + h), (xm, y0 + h), (x0, y0 + h)),
        PathOp::Close,
    ]
}

/// The rows of a target at least `least` tall, clear of every span in
/// `blocked`, that covers as much of `own` as any clear run near it can,
/// with how much of `own` it covers; none where no clear run that tall
/// meets `own`.
fn clear_run(own: (f32, f32), least: f32, mut blocked: Vec<(f32, f32)>) -> Option<(f32, f32, f32)> {
    blocked.sort_by(|a, b| a.0.total_cmp(&b.0));
    let hi = own.1 + least;
    let mut from = own.0 - least;
    let mut best: Option<(f32, f32, f32)> = None;
    for (top, bottom) in blocked.into_iter().chain([(hi, hi)]) {
        let to = top.min(hi);
        let (a, b) = (from.max(own.0), to.min(own.1));
        if to - from >= least && b > a && best.is_none_or(|(covered, _, _)| b - a > covered) {
            let tall = (b - a).max(least);
            let start = (f32::midpoint(a, b) - tall / 2.0).max(from).min(to - tall);
            best = Some((b - a, start, start + tall));
        }
        from = from.max(bottom);
    }
    best
}

/// A placed ribbon, kept to test text against.
struct Band {
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    h: f32,
}

impl Band {
    /// The point `t` of the way along the ribbon's top edge.
    fn at(&self, t: f32) -> (f32, f32) {
        let u = 1.0 - t;
        let xm = f32::midpoint(self.x0, self.x1);
        let x =
            u * u * u * self.x0 + 3.0 * u * u * t * xm + 3.0 * u * t * t * xm + t * t * t * self.x1;
        let y = (u * u * u + 3.0 * u * u * t) * self.y0 + (3.0 * u * t * t + t * t * t) * self.y1;
        (x, y)
    }

    /// The ribbon's top at `x`, from its sampled edge.
    fn top_at(&self, x: f32) -> Option<f32> {
        if x < self.x0 || x > self.x1 {
            return None;
        }
        let mut prev = self.at(0.0);
        for i in 1..=SAMPLES {
            let p = self.at(f(i) / f(SAMPLES));
            if x <= p.0 {
                let span = p.0 - prev.0;
                let k = if span > 0.0 { (x - prev.0) / span } else { 0.0 };
                return Some(prev.1 + (p.1 - prev.1) * k);
            }
            prev = p;
        }
        Some(self.y1)
    }

    /// The rows the ribbon covers between `left` and `right`, if it runs
    /// there.
    fn span(&self, left: f32, right: f32) -> Option<(f32, f32)> {
        let (lo, hi) = (left.max(self.x0), right.min(self.x1));
        if lo >= hi {
            return None;
        }
        (0..=SAMPLES)
            .filter_map(|i| self.top_at(lo + (hi - lo) * f(i) / f(SAMPLES)))
            .map(|top| (top, top + self.h))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// Whether the ribbon crosses `r`.
    fn crosses(&self, r: &Rect) -> bool {
        let (lo, hi) = (r.left.max(self.x0), r.right.min(self.x1));
        if lo >= hi {
            return false;
        }
        (0..=SAMPLES).any(|i| {
            let x = lo + (hi - lo) * f(i) / f(SAMPLES);
            self.top_at(x)
                .is_some_and(|top| top < r.bottom && r.top < top + self.h)
        })
    }

    /// Whether `r` lies wholly within the ribbon.
    fn holds(&self, r: &Rect) -> bool {
        if r.left < self.x0 || r.right > self.x1 {
            return false;
        }
        (0..=SAMPLES).all(|i| {
            let x = r.left + (r.right - r.left) * f(i) / f(SAMPLES);
            self.top_at(x)
                .is_some_and(|top| r.top >= top && r.bottom <= top + self.h)
        })
    }
}

/// One line of a node's label: its text, baseline, style, part and colour.
type Line = (String, f32, Style, Part, (Emphasis, Rgba));

/// The nodes as bars in their stages and the flows as ribbons between them,
/// each node labelled with its name over its count and share of the first
/// stage, the labels of a stage spread apart where small nodes crowd them.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are positions and sizes.
pub(super) fn flow(c: &mut Ctx) -> f32 {
    let Ok(g) = graph(c.intent) else {
        return 0.0;
    };
    let ls = c.label_style();
    let vs = c.row_value_style();
    let off = c.t.marks.label_padding;
    let s_n = g.stages.max(2);
    let stages: Vec<Vec<usize>> = (0..s_n).map(|s| g.stage(s)).collect();
    let values: Vec<f64> = g.nodes.iter().map(Node::value).collect();
    let start: f64 = stages[0].iter().map(|&n| values[n]).sum();
    let shares: Vec<Option<f64>> = values
        .iter()
        .map(|v| (start > 0.0).then(|| v / start * 100.0))
        .collect();
    let unit = c.intent.unit;
    let full = NumberFormat::for_values(&values).with_unit(unit);
    let compact = NumberFormat::for_headline(&values).with_unit(unit);
    // A count in the compact form takes the headline's step from a
    // thousand up; a smaller count keeps its full form, as the title
    // writes it.
    let count_nf = |short: bool, v: f64| {
        if short && v.abs() >= 1000.0 {
            compact
        } else {
            full
        }
    };
    let value_line = |short: bool, with_share: bool, n: usize| {
        let count = count_nf(short, values[n]).format(values[n]);
        match shares[n] {
            Some(s) if with_share => format!("{count} · {}", share_text(s)),
            _ => count,
        }
    };

    // The flows a set of names picks: by their own label, or by both nodes.
    let picks = |any: bool, named: &dyn Fn(&str) -> bool| -> Vec<bool> {
        g.links
            .iter()
            .map(|l| {
                any && (l.label.as_deref().is_some_and(named)
                    || named(&g.nodes[l.from].label) && named(&g.nodes[l.to].label))
            })
            .collect()
    };
    // The flows the highlight names take the accent; the flows the call
    // named order the ribbons, keep the targets and the label sides and
    // write their counts, so a value focused on the pane only recolours
    // the card (ADR-078).
    let named_flow = picks(c.any_highlight(), &|t| c.is_highlight(t));
    let led_flow = picks(c.any_lead(), &|t| c.leads(t));

    // Across: the last stage's labels in a gutter on the right, the rest
    // in the gaps between stages; the first stage's to the right of its
    // bars and each middle stage's on the side its named flow leaves free.
    let left = c.left + PAD;
    let right = c.left + c.width - PAD;
    let last = s_n - 1;
    let widest = stages[last]
        .iter()
        .map(|&n| {
            c.width_of(&g.nodes[n].label, ls)
                .max(c.width_of(&value_line(false, true, n), vs))
        })
        .fold(0.0, f32::max);
    let cap = c.width * super::LABEL_SHARE;
    let gutter = widest.min(cap) + off;
    let bars = right - gutter;
    let gap = ((bars - left - f(s_n) * NODE_W) / f(last)).max(0.0);
    let xs: Vec<f32> = (0..s_n).map(|s| left + f(s) * (NODE_W + gap)).collect();
    // A stage's labels take the gap on their side of its bars, or half of
    // it where another stage's labels share it.
    let room_in = |on_right: &[bool], s: usize| -> f32 {
        if s == last {
            return gutter - off;
        }
        let gap_of = |t: usize| if on_right[t] { t } else { t - 1 };
        if (0..last).filter(|&t| gap_of(t) == gap_of(s)).count() > 1 {
            (gap / 2.0 - 1.5 * off).max(0.0)
        } else {
            (gap - 2.0 * off - MIN_RUN).max(0.0)
        }
    };
    let fits_in = |on_right: &[bool], short: bool, with_share: bool, s: usize| {
        stages[s]
            .iter()
            .all(|&n| c.width_of(&value_line(short, with_share, n), vs) <= room_in(on_right, s))
    };
    // A middle stage writes on the side of its bars away from the named
    // flow: right of them where a named flow reaches it, left where one
    // only leaves it. Beside no named flow it writes left where every
    // label then fits whole, and otherwise right, into the gap before the
    // next stage. Stages are placed in order, each on the sides already
    // chosen.
    let whole_in = |on_right: &[bool]| {
        (0..s_n).all(|s| {
            let room = room_in(on_right, s);
            stages[s].iter().all(|&n| {
                c.width_of(&g.nodes[n].label, ls) <= room
                    && c.width_of(&value_line(false, true, n), vs) <= room
            })
        })
    };
    let named_at = |s: usize, end: fn(&Link) -> usize| {
        g.links
            .iter()
            .zip(&led_flow)
            .any(|(l, &led)| led && g.nodes[end(l)].stage == s)
    };
    let mut on_right: Vec<bool> = (0..s_n).map(|s| s == 0 || s == last).collect();
    for s in 1..last {
        on_right[s] = named_at(s, |l| l.to) || !named_at(s, |l| l.from) && !whole_in(&on_right);
    }
    let room = |s: usize| room_in(&on_right, s);
    // Full counts where every count and share fits its room, else the
    // compact form a headline writes. A stage whose counts and shares
    // still miss their room writes its counts alone.
    let short = !(0..s_n).all(|s| fits_in(&on_right, false, true, s));
    let with_share: Vec<bool> = (0..s_n)
        .map(|s| fits_in(&on_right, short, true, s))
        .collect();

    // Down: one scale for every stage. Each node takes a slot at least as
    // tall as its label block less the gap beside it, so a stage of small
    // nodes spreads out until every label centres on its own node.
    let line = (ls.size.max(vs.size) * LEADING).round();
    let block = 2.0 * line;
    let least = (block + LABEL_GAP - NODE_GAP).max(MIN_NODE);
    let top = c.top + PAD;
    let height = c.plot_height(HEIGHT);
    let k = stages
        .iter()
        .filter_map(|st| {
            let sum: f64 = st.iter().map(|&n| values[n]).sum();
            let room = height - f(st.len().saturating_sub(1)) * NODE_GAP - f(st.len()) * MIN_NODE;
            #[allow(clippy::cast_possible_truncation)] // A pixel scale.
            (sum > 0.0).then(|| (f64::from(room.max(1.0)) / sum) as f32)
        })
        .reduce(f32::min)
        .unwrap_or(0.0);
    #[allow(clippy::cast_possible_truncation)] // Counts drawn at pixel scale.
    let tall = |v: f64| (v as f32 * k).max(0.0);
    let slots: Vec<Vec<f32>> = stages
        .iter()
        .map(|st| st.iter().map(|&n| tall(values[n]).max(least)).collect())
        .collect();
    let span = |sl: &[f32]| sl.iter().sum::<f32>() + f(sl.len().saturating_sub(1)) * NODE_GAP;
    let h_plot = slots.iter().map(|sl| span(sl)).fold(height, f32::max);
    let bottom = top + h_plot;
    let mut y0 = vec![0.0_f32; g.nodes.len()];
    let mut y1 = vec![0.0_f32; g.nodes.len()];
    for (st, sl) in stages.iter().zip(&slots) {
        let mut y = top + (h_plot - span(sl)) / 2.0;
        for (&n, slot) in st.iter().zip(sl) {
            let h = tall(values[n]).max(MIN_NODE);
            y0[n] = y + (slot - h) / 2.0;
            y1[n] = y0[n] + h;
            y += slot + NODE_GAP;
        }
    }

    // Ribbons, stacked within each node in the order of the nodes at their
    // other ends.
    let position = |n: usize| stages[g.nodes[n].stage].iter().position(|&m| m == n);
    let mut order: Vec<usize> = (0..g.links.len()).collect();
    order.sort_by_key(|&i| (position(g.links[i].from), position(g.links[i].to)));
    let mut out_at: Vec<f32> = y0.clone();
    let mut by_target = order.clone();
    by_target.sort_by_key(|&i| (position(g.links[i].to), position(g.links[i].from)));
    let mut in_at: Vec<f32> = y0.clone();
    let mut enter = vec![0.0_f32; g.links.len()];
    for &i in &by_target {
        let l = &g.links[i];
        enter[i] = in_at[l.to];
        in_at[l.to] += tall(l.value);
    }
    let mut bands: Vec<(usize, Band)> = Vec::new();
    for &i in &order {
        let l = &g.links[i];
        let h = tall(l.value);
        let leave = out_at[l.from];
        out_at[l.from] += h;
        if h <= 0.0 {
            continue;
        }
        bands.push((
            i,
            Band {
                x0: xs[g.nodes[l.from].stage] + NODE_W,
                x1: xs[g.nodes[l.to].stage],
                y0: leave,
                y1: enter[i],
                h,
            },
        ));
    }
    let (named_links, grey_links): (Vec<_>, Vec<_>) =
        bands.into_iter().partition(|&(i, _)| led_flow[i]);
    for (i, band) in grey_links.iter().chain(&named_links) {
        let named = named_flow[*i];
        let (e, col) = if named {
            c.named()
        } else {
            (Emphasis::Track, c.pal.track)
        };
        c.items.push(
            Item::new(
                Part::Mark,
                Shape::Path {
                    ops: ribbon(band.x0, band.x1, band.y0, band.y1, band.h),
                },
                e,
                col,
            )
            .highlighted(named)
            .lifted(c.lifts(named))
            .grow(Grow::Wipe),
        );
    }
    let target = |band: &Band| {
        let (mx, my) = band.at(0.5);
        Rect::from_ltrb(mx - 6.0, my, mx + 6.0, my + band.h)
    };
    let reach = |r: &Rect| {
        let grow = (crate::hit::MIN_TARGET - r.height()).max(0.0) / 2.0;
        Rect::from_ltrb(r.left, r.top - grow, r.right, r.bottom + grow)
    };
    let named_hits: Vec<Rect> = named_links
        .iter()
        .map(|(_, band)| reach(&target(band)))
        .collect();
    let least = crate::hit::MIN_TARGET;
    for (i, band) in named_links.iter().chain(&grey_links) {
        let l = &g.links[*i];
        let named = named_flow[*i];
        let (e, col) = if named {
            c.named()
        } else {
            (Emphasis::Track, c.pal.track)
        };
        let hit = if led_flow[*i] {
            Some(target(band))
        } else {
            let candidates = [0.5, 0.25, 0.75, 0.0, 1.0]
                .into_iter()
                .flat_map(|t| [12.0, least].map(|w| (band.at(t), w)))
                .filter_map(|((mx, my), w)| {
                    let left = (mx - w / 2.0).min(band.x1 - w).max(band.x0);
                    let (l1, r1) = (left - 1.0, left + w + 1.0);
                    let blocked = named_links
                        .iter()
                        .filter_map(|(_, nb)| nb.span(l1, r1))
                        .chain(
                            named_hits
                                .iter()
                                .filter(|n| n.left < r1 && l1 < n.right)
                                .map(|n| (n.top, n.bottom)),
                        )
                        .map(|(top, bottom)| (top - 1.0, bottom + 1.0))
                        .collect();
                    let (covered, top, bottom) = clear_run((my, my + band.h), least, blocked)?;
                    Some((covered, Rect::from_ltrb(left, top, left + w, bottom)))
                });
            let mut best: Option<(f32, Rect)> = None;
            for (covered, r) in candidates {
                if best.is_none_or(|(most, _)| covered > most + 0.01) {
                    best = Some((covered, r));
                }
                if covered >= band.h - 0.01 {
                    break;
                }
            }
            best.map(|(_, r)| r)
        };
        let Some(hit) = hit else {
            continue;
        };
        let tip = c.tip(&l.rows, &count_nf(short, l.value));
        c.items.push(
            Item::new(
                Part::Hit,
                Shape::Rect {
                    rect: hit,
                    radius: 0.0,
                    corners: Corners::All,
                },
                e,
                col,
            )
            .datum(l.rows[0], tip)
            .highlighted(named),
        );
    }

    // Node bars.
    let first = match stages[0].as_slice() {
        [one] => g.nodes[*one].label.clone(),
        _ => "the first stage".to_string(),
    };
    for (n, node) in g.nodes.iter().enumerate() {
        let hl = c.is_highlight(&node.label);
        let (e, col) = c.mark_color(hl);
        let rect = Rect::from_ltrb(xs[node.stage], y0[n], xs[node.stage] + NODE_W, y1[n]);
        let mut tip = format!(
            "{}: {}",
            node.label,
            count_nf(short, values[n]).format(values[n])
        );
        if let Some(s) = shares[n] {
            tip = format!("{tip}\nof {first}: {}", share_text(s));
        }
        // A node's row is one that leaves it, whose `x` is this node, so a
        // click in the pane focuses the node itself; a node no row leaves
        // keeps its hover text and carries no row.
        let leaving = g
            .links
            .iter()
            .filter(|l| l.from == n)
            .flat_map(|l| l.rows.iter().copied())
            .min();
        let mut bar = Item::new(
            Part::Mark,
            Shape::Rect {
                rect,
                radius: c.t.marks.bar_radius.min(NODE_W / 2.0),
                corners: Corners::All,
            },
            e,
            col,
        )
        .highlighted(hl)
        .grow(Grow::Fade);
        match leaving {
            Some(r) => bar = bar.datum(r, tip),
            None => bar.tip = Some(tip),
        }
        c.items.push(bar);
    }

    // Labels: each node's block level with its node, a stage's blocks
    // spread apart in node order. A block that level with its node would
    // cross a named flow is left to the node's hover and holds no place in
    // the spread; a block the spread pushes off its own node, or onto a
    // named flow, is left to the hover too. Labels never move to dodge the
    // named flow, so none covers it or sits beside another node. A line
    // that misses its room is left to the hover as well.
    let name_dy = line / 2.0 + (MIDDLE * ls.size).round();
    let value_dy = line * 1.5 + (MIDDLE * vs.size).round();
    let clear = |r: &Rect| {
        !named_links
            .iter()
            .any(|(_, b)| b.crosses(&r.with_outset((1.0, 1.0))))
    };
    // A focused ribbon is painted under the labels it meets, which keep
    // their places; one of these reads in whichever of the card colour and
    // ink reads more against both that ribbon and, unless the ribbon holds
    // it whole, the card beside it.
    let focused: Vec<&Band> = named_links
        .iter()
        .chain(&grey_links)
        .filter(|(i, _)| c.lifts(named_flow[*i]))
        .map(|(_, b)| b)
        .collect();
    let (lit, card_col, ink_col) = (c.named().1, c.pal.card, c.pal.ink);
    let on_focus = |r: &Rect, under: Rgba, color: (Emphasis, Rgba)| {
        if !focused.iter().any(|b| b.crosses(r)) {
            return color;
        }
        let held = focused.iter().any(|b| b.holds(r));
        let reads = |text: Rgba| {
            let on = text.contrast(lit);
            if held {
                on
            } else {
                on.min(text.contrast(under))
            }
        };
        if reads(card_col) >= reads(ink_col) {
            (Emphasis::Card, card_col)
        } else {
            (Emphasis::Ink, ink_col)
        }
    };
    let mut boxes: Vec<Rect> = Vec::new();
    for (s, st) in stages.iter().enumerate() {
        let (x, anchor) = if on_right[s] {
            (xs[s] + NODE_W + off, Anchor::Start)
        } else {
            (xs[s] - off, Anchor::End)
        };
        let space = room(s);
        let names: Vec<String> = st.iter().map(|&n| g.nodes[n].label.clone()).collect();
        let share = if c.width > 0.0 { space / c.width } else { 0.0 };
        let shown = c.fit_all(&names, ls, share);
        // Each node's two lines with their widths, a line too wide for its
        // room taking none. A name cut to its ellipsis alone keeps no start,
        // so it has missed its room too and is left to the node's hover.
        let texts: Vec<[(String, f32); 2]> = st
            .iter()
            .enumerate()
            .map(|(j, &n)| {
                let measured = |text: String, style: Style| {
                    let w = c.width_of(&text, style);
                    if text.is_empty() || text.trim() == "…" || w > space {
                        (String::new(), 0.0)
                    } else {
                        (text, w)
                    }
                };
                [
                    measured(shown[j].clone(), ls),
                    measured(value_line(short, with_share[s], n), vs),
                ]
            })
            .collect();
        let line_rect = |w: f32, y: f32, style: Style| text_rect(w, x, y, style, anchor);
        let block_clear = |j: usize, top: f32| {
            let [(name, nw), (value, vw)] = &texts[j];
            (name.is_empty() || clear(&line_rect(*nw, top + name_dy, ls)))
                && (value.is_empty() || clear(&line_rect(*vw, top + value_dy, vs)))
        };
        // Whether a block at `top` has its count overlap its own node's
        // height and crosses no named flow.
        let written = |j: usize, top: f32| {
            let n = st[j];
            (y0[n] - block..=y1[n] - line).contains(&top) && block_clear(j, top)
        };
        let level: Vec<f32> = st
            .iter()
            .map(|&n| f32::midpoint(y0[n], y1[n]) - block / 2.0)
            .collect();
        let kept: Vec<usize> = (0..st.len()).filter(|&j| written(j, level[j])).collect();
        let centres: Vec<f32> = kept.iter().map(|&j| level[j] + block / 2.0).collect();
        let mut tops: Vec<Option<f32>> = vec![None; st.len()];
        for (&j, top) in kept
            .iter()
            .zip(spread(&centres, block, LABEL_GAP, c.top, bottom + PAD))
        {
            tops[j] = written(j, top).then_some(top);
        }
        for (j, &n) in st.iter().enumerate() {
            let Some(top) = tops[j] else {
                continue;
            };
            let hl = c.is_highlight(&g.nodes[n].label);
            let [(name, nw), (value, vw)] = texts[j].clone();
            let lines: [(Line, f32); 2] = [
                (
                    (
                        name,
                        top + name_dy,
                        ls,
                        Part::AxisLabel,
                        (Emphasis::Muted, c.pal.muted),
                    ),
                    nw,
                ),
                (
                    (value, top + value_dy, vs, Part::Value, c.value_color(hl)),
                    vw,
                ),
            ];
            for ((text, y, style, part, color), w) in lines {
                let r = text_rect(w, x, y, style, anchor);
                if text.is_empty() {
                    continue;
                }
                boxes.push(r);
                let color = on_focus(&r, c.pal.card, color);
                let at = c.items.len();
                c.text(part, text, x, y, style, anchor, color);
                c.items[at].grow = Grow::Fade;
                c.items[at].lifted = c.intent.lead.is_some();
            }
        }
    }

    // The named flow's count on its ribbon, where it fits clear of the
    // node labels and of another named flow's count. The flows the call
    // named write theirs first, in the same places whatever is focused; a
    // count only a focus writes takes a place left clear of them, or none.
    let focus_only = grey_links.iter().filter(|(i, _)| named_flow[*i]);
    for (i, band) in named_links.iter().chain(focus_only) {
        let l = &g.links[*i];
        let named = named_flow[*i];
        let text = match &l.label {
            Some(t) => format!("{} {t}", count_nf(short, l.value).format(l.value)),
            None => count_nf(short, l.value).format(l.value),
        };
        let col = if named { c.named().1 } else { c.pal.track };
        let ink = if col.contrast(c.pal.card) >= col.contrast(c.pal.ink) {
            (Emphasis::Card, c.pal.card)
        } else {
            (Emphasis::Ink, c.pal.ink)
        };
        let w = c.width_of(&text, vs);
        let spot = [0.5, 0.6, 0.4, 0.7, 0.3].into_iter().find_map(|t| {
            let (x, y) = band.at(t);
            let base = y + band.h / 2.0 + (MIDDLE * vs.size).round();
            let r = text_rect(w, x, base, vs, Anchor::Middle);
            (band.holds(&r.with_outset((2.0, 1.0))) && !boxes.iter().any(|b| overlaps(b, &r)))
                .then_some((x, base, r))
        });
        if let Some((x, base, r)) = spot {
            boxes.push(r);
            let ink = on_focus(&r, col, ink);
            let at = c.items.len();
            c.text(Part::Value, text, x, base, vs, Anchor::Middle, ink);
            c.items[at].grow = Grow::Fade;
            c.items[at].lifted = c.intent.lead.is_some();
        }
    }

    c.plot = Rect::from_ltrb(left, top, right, bottom);
    bottom - top + 2.0 * PAD
}

#[cfg(test)]
mod tests {
    use super::{share_text, spread};

    #[test]
    fn a_share_that_only_rounds_to_an_end_says_so() {
        assert_eq!(share_text(75.0), "75%");
        assert_eq!(share_text(0.2), "<1%");
        assert_eq!(share_text(99.8), ">99%");
        assert_eq!(share_text(100.0), "100%");
    }

    #[test]
    fn blocks_that_crowd_are_pushed_apart_in_order_within_the_room() {
        // Three small nodes at the bottom of a 100 px plot, 20 px blocks.
        let tops = spread(&[95.0, 97.0, 99.0], 20.0, 2.0, 0.0, 100.0);
        for w in tops.windows(2) {
            assert!(w[1] >= w[0] + 22.0 - 1e-3, "{tops:?}");
        }
        assert!(tops[2] + 20.0 <= 100.0 + 1e-3, "{tops:?}");
        assert!(tops[0] >= 0.0, "{tops:?}");
        // Blocks with room stay centred on their nodes.
        let tops = spread(&[20.0, 60.0], 20.0, 2.0, 0.0, 100.0);
        assert_eq!(tops, vec![10.0, 50.0]);
    }
}
