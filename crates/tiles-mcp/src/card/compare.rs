//! Cards of one call that show one measure: charts of the same form, unit
//! and measure share one scale, whatever their titles, so their marks compare
//! to the pixel. Others never do, and say what they show.

use std::collections::BTreeMap;

use tiles_engine::{Align, is_other};
use tiles_intent::{Intent, Unit};

use super::Tile;

/// Forms whose value scale can be shared: one plain measure an axis.
const FORMS: [&str; 6] = [
    "column",
    "bar",
    "line",
    "area",
    "area-labelled",
    "multi-line",
];

/// Words that say which of several a thing is, not what it is.
const WHICH: &[&str] = &[
    "before",
    "after",
    "pre",
    "post",
    "avant",
    "apr\u{e8}s",
    "apres",
    "then",
    "now",
    "today",
    "yesterday",
    "baseline",
    "control",
    "variant",
    "treatment",
    "old",
    "test",
    "\u{524d}",
    "\u{5f8c}",
];

/// Words that do so with a period after them: last month, this year.
const WHEN: &[&str] = &[
    "last", "this", "next", "previous", "prior", "past", "current",
];
const PERIODS: &[&str] = &["day", "week", "month", "quarter", "year", "period"];

/// Two of those words that name the two sides of one comparison.
const SIDES: &[[&str; 2]] = &[
    ["before", "after"],
    ["pre", "post"],
    ["avant", "apr\u{e8}s"],
    ["avant", "apres"],
    ["\u{524d}", "\u{5f8c}"],
    ["baseline", "now"],
    ["then", "now"],
    ["control", "variant"],
    ["control", "treatment"],
    ["control", "test"],
    ["last", "this"],
    ["previous", "current"],
];

/// How often a measure is taken: two of them are two measures, one beside
/// none is not.
const OFTEN: &[&str] = &[
    "hourly",
    "daily",
    "weekly",
    "monthly",
    "quarterly",
    "yearly",
    "annual",
];

/// How far cards whose columns name nothing may be apart, upwards, downwards
/// and, for lines, end to end, and be taken for one measure under different
/// titles.
const ALIKE: f64 = 3.0;

/// Column names that name no measure by themselves.
const NOTHING: &[&str] = &[
    "value", "values", "n", "y", "x", "v", "num", "number", "count", "total", "amount", "sum",
    "metric", "measure", "data", "result",
];

/// What each card of a call shares with others; the default shares nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Shared {
    /// The values its scale reaches, lowest and highest.
    pub reach: Option<(f64, f64)>,
    /// Where its bars begin and how long its scale is at most, in CSS
    /// pixels.
    pub bars: Option<(f32, f32)>,
    /// It stands among charts of its form that show something else, so it
    /// says what it shows: the measure under its title, and its own axis.
    pub own: bool,
    /// Its bar chart's categories recur in another card of the call, so it
    /// keeps each category's own colour keyed to the call's category order
    /// (ADR-257), which is `None` when they do not.
    pub hues: Option<Vec<String>>,
}

impl Shared {
    /// Lays a card out so.
    pub(super) fn set(&self, align: &mut Align) {
        align.reach = self.reach;
        align.bars = self.bars;
        align.own = self.own;
        align.hues.clone_from(&self.hues);
    }
}

/// The families of a call's cards, each as the cards' places in it: charts of
/// one form that show one measure in one unit on one scale. In doubt they
/// are two.
fn families(cards: &[&Intent]) -> Vec<Vec<usize>> {
    let mut alike: BTreeMap<(&str, Measure), Vec<usize>> = BTreeMap::new();
    let mut unnamed: BTreeMap<(&str, Vec<&str>), Vec<usize>> = BTreeMap::new();
    for (i, card) in cards.iter().enumerate() {
        if let Some(m) = measure(card) {
            alike.entry((&card.form, m)).or_default().push(i);
        } else {
            let names = values(card).map(String::as_str).collect();
            unnamed.entry((&card.form, names)).or_default().push(i);
        }
    }
    let named = alike
        .into_values()
        .flat_map(|f| apart(f, |i| often(cards[i])));
    // Columns that name nothing: the titles do, unless the numbers are alike.
    let titled = unnamed.into_values().flat_map(|family| {
        if near(&family.iter().map(|i| cards[*i]).collect::<Vec<_>>()) {
            return vec![family];
        }
        if let [a, b] = family[..]
            && sides(&cards[a].title, &cards[b].title)
        {
            return vec![family];
        }
        let mut by: BTreeMap<Vec<String>, Vec<usize>> = BTreeMap::new();
        for i in family {
            by.entry(what(&cards[i].title)).or_default().push(i);
        }
        by.into_values().collect()
    });
    named
        .chain(titled)
        .flat_map(|family| {
            // A percent is never left out, a currency may be.
            let percent = family.iter().any(|i| cards[*i].unit == Some(Unit::Percent));
            apart(family, |i| match cards[i].unit {
                None if percent => Some(None),
                None => None,
                unit => Some(unit),
            })
        })
        .flat_map(|family| apart(family, |i| Some(cards[i].scale)))
        .collect()
}

/// `family` in parts that say one thing each; where only one thing is said,
/// those that say nothing say it too.
fn apart<T: PartialEq>(family: Vec<usize>, said: impl Fn(usize) -> Option<T>) -> Vec<Vec<usize>> {
    let mut things = family.iter().filter_map(|i| said(*i));
    let first = things.next();
    if things.all(|t| Some(&t) == first.as_ref()) {
        return vec![family];
    }
    let mut out = Vec::new();
    let mut rest = family;
    while let Some(one) = rest.first().map(|i| said(*i)) {
        out.push(rest.iter().copied().filter(|i| said(*i) == one).collect());
        rest.retain(|i| said(*i) != one);
    }
    out
}

/// What a card measures by its value columns' names, without the words for
/// which; `None` where one names nothing: `value` is revenue in one card and
/// users in the next.
type Measure = Vec<Vec<String>>;

fn measure(card: &Intent) -> Option<Measure> {
    let unit = match card.unit {
        Some(Unit::Usd) => "usd",
        Some(Unit::Eur) => "eur",
        Some(Unit::Gbp) => "gbp",
        _ => "",
    };
    let words = |column: &String| {
        let mut words = what(column);
        words.retain(|w| w != unit && !OFTEN.contains(&w.as_str()));
        words
    };
    let columns: Vec<Vec<String>> = values(card).map(words).collect();
    let nothing = |words: &Vec<String>| words.iter().all(|w| NOTHING.contains(&w.as_str()));
    (!columns.iter().any(nothing)).then_some(columns)
}

/// A card's value columns.
fn values(card: &Intent) -> impl Iterator<Item = &String> {
    card.fields
        .iter()
        .filter(|(role, _)| !matches!(role.as_str(), "x" | "series"))
        .flat_map(|(role, column)| {
            if role == "y" && !card.y_measures.is_empty() {
                card.y_measures.as_slice()
            } else {
                std::slice::from_ref(column)
            }
        })
}

/// How often a card's measure is taken, where its columns say.
fn often(card: &Intent) -> Option<String> {
    values(card)
        .flat_map(|c| what(c))
        .find(|w| OFTEN.contains(&w.as_str()))
}

/// Whether no card is so much smaller than another, upwards, downwards or,
/// for lines, end to end, that its marks would be flat beside it.
fn near(family: &[&Intent]) -> bool {
    let Some(ends) = family.iter().map(|i| range(i)).collect::<Option<Vec<_>>>() else {
        return false;
    };
    let close = |size: &dyn Fn(&(f64, f64)) -> f64| {
        let (low, high) = ends
            .iter()
            .map(size)
            .fold((f64::INFINITY, 0.0_f64), |(lo, hi), s| {
                (lo.min(s), hi.max(s))
            });
        high <= low * ALIKE
    };
    let line = family.iter().any(|i| i.form.ends_with("line"));
    close(&|(_, hi)| hi.max(0.0))
        && close(&|(lo, _)| (-lo).max(0.0))
        && (!line || close(&|(lo, hi)| hi - lo))
}

/// Whether two titles are the two sides of one comparison, one of which may
/// say more: `Before` and `After the price change`.
fn sides(a: &str, b: &str) -> bool {
    let (said, left) = ([words(a), words(b)], [what(a), what(b)]);
    // A side's word counts only where it says which, not what.
    let says = |n: usize, w: &str| {
        let is = |v: &String| v == w;
        said[n].iter().any(is) && !left[n].iter().any(is)
    };
    let within = |n: usize, m: usize| left[n].iter().all(|w| left[m].contains(w));
    let facing =
        |[one, other]: &[&str; 2]| says(0, one) && says(1, other) || says(0, other) && says(1, one);
    SIDES.iter().any(facing) && (within(0, 1) || within(1, 0))
}

/// A name's words, in small letters.
fn words(name: &str) -> Vec<String> {
    let mut spaced = String::new();
    let mut lower = false;
    for c in name.chars() {
        if c.is_uppercase() && lower {
            spaced.push(' ');
        }
        lower = c.is_lowercase();
        spaced.push(if c.is_alphanumeric() { c } else { ' ' });
    }
    let spaced = spaced.to_lowercase();
    spaced.split_whitespace().map(str::to_string).collect()
}

/// The words of a name that say what it is, not which of several.
fn what(name: &str) -> Vec<String> {
    let words = words(name);
    let mut out = Vec::new();
    let mut skip = false;
    for (i, word) in words.iter().enumerate() {
        let period = words
            .get(i + 1)
            .is_some_and(|w| PERIODS.contains(&w.as_str()));
        if std::mem::take(&mut skip) {
            continue;
        }
        if WHEN.contains(&word.as_str()) && period {
            skip = true;
        } else if !WHICH.contains(&word.as_str()) && !word.chars().all(|c| c.is_ascii_digit()) {
            out.push(word.clone());
        }
    }
    out
}

/// The labels of a card's `x` and `series` columns.
fn labels(i: &Intent) -> Vec<String> {
    let mut out = Vec::new();
    for role in ["x", "series"] {
        let Some(c) = i.column(role) else { continue };
        for row in &i.table.rows {
            let Some(cell) = row.get(c) else { continue };
            let label = cell.label();
            if !out.contains(&label) {
                out.push(label);
            }
        }
    }
    out
}

/// What each card of a call shares, row by row; bars come after a layout
/// ([`bars`]).
pub(super) fn shared(rows: &[Vec<Tile<'_>>]) -> Vec<Vec<Shared>> {
    let cards: Vec<&Intent> = rows.iter().flatten().map(|t| t.intent).collect();
    let mut out = vec![Shared::default(); cards.len()];
    let seen: Vec<Vec<String>> = cards.iter().map(|c| labels(c)).collect();
    let mut kept = Vec::new();
    let mut order: Vec<String> = Vec::new();
    for (i, card) in cards.iter().enumerate() {
        if card.form != "bar" {
            continue;
        }
        let Some(x) = card.column("x") else { continue };
        let mut cats: Vec<String> = Vec::new();
        for row in &card.table.rows {
            let Some(cell) = row.get(x) else { continue };
            let label = cell.label();
            if is_other(&label) || cats.contains(&label) {
                continue;
            }
            cats.push(label);
        }
        let recur = cats
            .iter()
            .filter(|label| {
                seen.iter()
                    .enumerate()
                    .any(|(j, ls)| j != i && cards[j].form == "bar" && ls.contains(label))
            })
            .count();
        let need = if cats.len() < 2 { cats.len() } else { 2 };
        if !cats.is_empty() && recur >= need {
            kept.push(i);
            for label in cats {
                if !order.contains(&label) {
                    order.push(label);
                }
            }
        }
    }
    for i in kept {
        out[i].hues = Some(order.clone());
    }
    let families = families(&cards);
    for family in &families {
        let form = &cards[family[0]].form;
        if !FORMS.contains(&form.as_str()) {
            continue;
        }
        let others = cards.iter().filter(|c| c.form == *form).count() > family.len();
        let ends: Vec<(f64, f64)> = family.iter().filter_map(|i| range(cards[*i])).collect();
        let reach = (ends.len() == family.len() && ends.len() > 1)
            .then(|| {
                ends.iter()
                    .copied()
                    .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            })
            .flatten();
        for i in family {
            out[*i].reach = reach;
            out[*i].own = others;
        }
    }
    let mut out = out.into_iter();
    rows.iter()
        .map(|row| out.by_ref().take(row.len()).collect())
        .collect()
}

/// Whether any bar chart of a call shares its scale.
pub(super) fn any_bars(rows: &[Vec<Tile<'_>>], shared: &[Vec<Shared>]) -> bool {
    let cards = rows.iter().flatten().zip(shared.iter().flatten());
    cards
        .into_iter()
        .any(|(t, s)| t.intent.form == "bar" && s.reach.is_some())
}

/// Gives the bar charts of a family one place to begin, the furthest right,
/// and one length, the shortest, from `plots`, each card's left edge and
/// width as laid out.
pub(super) fn bars(rows: &[Vec<Tile<'_>>], shared: &mut [Vec<Shared>], plots: &[(f32, f32)]) {
    let cards: Vec<&Intent> = rows.iter().flatten().map(|t| t.intent).collect();
    let mut all: Vec<&mut Shared> = shared.iter_mut().flatten().collect();
    for family in families(&cards) {
        if cards[family[0]].form != "bar" || family.iter().any(|i| all[*i].reach.is_none()) {
            continue;
        }
        let of = family.iter().filter_map(|i| plots.get(*i).copied());
        let one = of.reduce(|a, b| (a.0.max(b.0), a.1.min(b.1)));
        for i in family {
            all[i].bars = one;
        }
    }
}

/// Cards that show one measure in a form whose scale cannot be shared:
/// beside each other they would look as if it were.
pub(super) fn unlike(cards: &[Intent]) -> Vec<usize> {
    let cards: Vec<&Intent> = cards.iter().collect();
    families(&cards)
        .into_iter()
        .filter(|f| {
            let can = FORMS.contains(&cards[f[0]].form.as_str());
            f.len() > 1 && !(can && f.iter().all(|i| range(cards[*i]).is_some()))
        })
        .flatten()
        .collect()
}

/// The lowest and highest value of a card's measure as it is drawn: rows of
/// one label are one mark, their sum, and a target's rule is held too.
fn range(i: &Intent) -> Option<(f64, f64)> {
    if !FORMS.contains(&i.form.as_str()) {
        return None;
    }
    let y = i.column("y")?;
    let parts: Vec<usize> = ["x", "series"].iter().filter_map(|r| i.column(r)).collect();
    let mut sums: BTreeMap<Vec<String>, f64> = BTreeMap::new();
    for row in &i.table.rows {
        let Some(v) = row.get(y).and_then(tiles_intent::Cell::number) else {
            continue;
        };
        let key = parts.iter().filter_map(|c| Some(row.get(*c)?.label()));
        *sums.entry(key.collect()).or_default() += v;
    }
    let target = i
        .target
        .as_ref()
        .map(|t| t.value)
        .filter(|_| !sums.is_empty());
    let ends = sums
        .values()
        .chain(&target)
        .fold(None, |at: Option<(f64, f64)>, v| {
            Some(at.map_or((*v, *v), |(lo, hi)| (lo.min(*v), hi.max(*v))))
        });
    ends.filter(|(lo, hi)| lo.is_finite() && hi.is_finite())
}

/// How much lower each card of a row begins its plot so that all stand on
/// one line, for `feet` the plots' ends as laid out and whether each stands
/// on one at all: a plot whose rows are its height has no line to share.
pub(super) fn drops(feet: &[Option<f32>]) -> Vec<f32> {
    let lowest = feet.iter().flatten().copied().fold(0.0, f32::max);
    let most = |foot: &f32| lowest - foot;
    feet.iter()
        .map(|f| f.as_ref().map_or(0.0, most))
        .map(|d| if d <= STEP { d } else { 0.0 })
        .collect()
}

/// Most CSS pixels a plot is lowered by: the room for values over the bars,
/// not another height.
const STEP: f32 = 32.0;

/// Whether a form's plot stands on a line under it.
pub(super) fn stands(form: &str) -> bool {
    matches!(
        form,
        "column" | "line" | "area" | "multi-line" | "grouped-bar" | "stacked-bar" | "bar-line"
    )
}
