//! Chart forms as data (ADR-002, ADR-003). Each file in `assets/forms/`
//! names a form, the roles a model fills and the layout that draws it. The
//! release binary only uses the embedded copies, sealed at build time and
//! opened in memory at load (ADR-022); a debug build reads them
//! from `$TILES_DEV_ASSETS/forms/` when that variable is set and the
//! directory exists, so a form can be tried without a recompile.

use serde::Deserialize;
use tiles_intent::Intent;

/// The embedded form files, name and sealed JSON.
pub const EMBEDDED: &[(&str, &[u8])] = &[
    ("column", crate::seal::sealed!("forms/column.json")),
    ("bar", crate::seal::sealed!("forms/bar.json")),
    ("line", crate::seal::sealed!("forms/line.json")),
    ("area", crate::seal::sealed!("forms/area.json")),
    (
        "area-labelled",
        crate::seal::sealed!("forms/area-labelled.json"),
    ),
    ("big-number", crate::seal::sealed!("forms/big-number.json")),
    ("multi-line", crate::seal::sealed!("forms/multi-line.json")),
    (
        "grouped-bar",
        crate::seal::sealed!("forms/grouped-bar.json"),
    ),
    (
        "stacked-bar",
        crate::seal::sealed!("forms/stacked-bar.json"),
    ),
    (
        "stacked-100-bar",
        crate::seal::sealed!("forms/stacked-100-bar.json"),
    ),
    ("lollipop", crate::seal::sealed!("forms/lollipop.json")),
    ("dot-plot", crate::seal::sealed!("forms/dot-plot.json")),
    ("slope", crate::seal::sealed!("forms/slope.json")),
    ("dumbbell", crate::seal::sealed!("forms/dumbbell.json")),
    ("bullet", crate::seal::sealed!("forms/bullet.json")),
    ("waterfall", crate::seal::sealed!("forms/waterfall.json")),
    ("scatter", crate::seal::sealed!("forms/scatter.json")),
    ("histogram", crate::seal::sealed!("forms/histogram.json")),
    ("box-plot", crate::seal::sealed!("forms/box-plot.json")),
    (
        "range-bands",
        crate::seal::sealed!("forms/range-bands.json"),
    ),
    ("funnel", crate::seal::sealed!("forms/funnel.json")),
    (
        "diverging-bar",
        crate::seal::sealed!("forms/diverging-bar.json"),
    ),
    ("bump", crate::seal::sealed!("forms/bump.json")),
    (
        "small-multiples",
        crate::seal::sealed!("forms/small-multiples.json"),
    ),
    (
        "calendar-heatmap",
        crate::seal::sealed!("forms/calendar-heatmap.json"),
    ),
    ("bar-line", crate::seal::sealed!("forms/bar-line.json")),
    ("donut", crate::seal::sealed!("forms/donut.json")),
    ("matrix", crate::seal::sealed!("forms/matrix.json")),
    ("timeline", crate::seal::sealed!("forms/timeline.json")),
    ("table", crate::seal::sealed!("forms/table.json")),
    ("band-line", crate::seal::sealed!("forms/band-line.json")),
    ("flow", crate::seal::sealed!("forms/flow.json")),
];

/// The mark layouts the compiled core provides. A form picks one; a form
/// that needs a new kind of mark is Rust work (ADR-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// Vertical bars from zero.
    Columns,
    /// Horizontal bars from zero.
    Bars,
    /// Lines with points, optionally filled, optionally several series.
    Line,
    /// One big number.
    Kpi,
    /// Side-by-side columns per category.
    Grouped,
    /// Stacked columns.
    Stacked,
    /// Horizontal bars of shares stacked to 100%.
    Shares,
    /// Horizontal stems with a dot.
    Lollipop,
    /// Horizontal dots on tracks.
    Dots,
    /// Two-period slopes.
    Slope,
    /// Two dots joined per row.
    Dumbbell,
    /// A bar on a track with a target tick.
    Bullet,
    /// Floating signed steps.
    Waterfall,
    /// Points on two measures.
    Scatter,
    /// Touching columns that count values into bins.
    Histogram,
    /// Boxes and whiskers per group, from each group's values.
    Boxes,
    /// Horizontal bands from low to high per row, with an inner band and a
    /// middle dot.
    Bands,
    /// Steps in order, each bar over the one before as a ghost.
    Funnel,
    /// Signed bars either side of a zero rule.
    Diverging,
    /// Lines of ranks across periods.
    Bump,
    /// One small line panel per series on a shared scale.
    Multiples,
    /// A grid of cells shaded by value.
    Heatmap,
    /// Columns side by side per category, one per series, under a line of
    /// a second measure on its own scale.
    BarLine,
    /// A ring of two to five parts of a whole, the total in its centre and
    /// each part's amount and share listed beside it.
    Donut,
    /// One bar per row from its start to its end, with an optional
    /// progress fill and today rule.
    Timeline,
    /// A small table: a row per name, sorted by one measure that carries a
    /// bar, with the rows' other columns, a trend line and a chip
    /// (ADR-168).
    Table,
    /// A middle line over time inside a darker inner band and a lighter
    /// outer band, from percentiles or from one row per value.
    BandLine,
    /// Nodes in two to four stages joined by ribbons as thick as the
    /// count that flows between them.
    Flow,
}

impl Layout {
    /// The roles this layout reads, with kind and whether a form must
    /// require them.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One arm per layout's roles.
    pub fn roles(self) -> &'static [(&'static str, RoleKind, bool)] {
        use RoleKind::{Category, Number};
        match self {
            Layout::Columns
            | Layout::Bars
            | Layout::Dots
            | Layout::Waterfall
            | Layout::Boxes
            | Layout::Funnel
            | Layout::Diverging
            | Layout::Donut => &[("x", Category, true), ("y", Number, true)],
            Layout::Histogram => &[
                ("x", Number, true),
                ("y", Number, false),
                ("threshold", Number, false),
            ],
            Layout::Bands => &[
                ("x", Category, true),
                ("lo", Number, true),
                ("hi", Number, true),
                ("mid", Number, false),
                ("inner_lo", Number, false),
                ("inner_hi", Number, false),
            ],
            Layout::BandLine => &[
                ("x", Category, true),
                ("y", Number, true),
                ("lo", Number, false),
                ("hi", Number, false),
                ("inner_lo", Number, false),
                ("inner_hi", Number, false),
            ],
            Layout::Heatmap => &[
                ("x", Category, true),
                ("row", Category, true),
                ("y", Number, true),
            ],
            Layout::Lollipop => &[
                ("x", Category, true),
                ("y", Number, true),
                ("average", Number, false),
            ],
            Layout::Line => &[
                ("x", Category, true),
                ("y", Number, true),
                ("series", Category, false),
            ],
            Layout::BarLine => &[
                ("x", Category, true),
                ("y", Number, true),
                ("series", Category, false),
                ("line", Number, true),
            ],
            Layout::Table => &[
                ("x", Category, true),
                ("y", Number, true),
                ("columns", Category, false),
                ("trend", Number, false),
                ("chip", Category, false),
            ],
            Layout::Grouped
            | Layout::Stacked
            | Layout::Shares
            | Layout::Slope
            | Layout::Bump
            | Layout::Multiples => &[
                ("x", Category, true),
                ("y", Number, true),
                ("series", Category, true),
            ],
            Layout::Kpi => &[
                ("y", Number, true),
                ("x", Category, false),
                ("target", Number, false),
            ],
            Layout::Dumbbell => &[
                ("x", Category, true),
                ("lo", Number, true),
                ("hi", Number, true),
            ],
            Layout::Bullet => &[
                ("x", Category, true),
                ("y", Number, true),
                ("target", Number, true),
            ],
            Layout::Scatter => &[
                ("x", Number, true),
                ("y", Number, true),
                ("label", Category, false),
                ("size", Number, false),
            ],
            Layout::Timeline => &[
                ("x", Category, true),
                ("start", Category, true),
                ("end", Category, true),
                ("progress", Number, false),
            ],
            Layout::Flow => &[
                ("x", Category, true),
                ("to", Category, true),
                ("y", Number, true),
                ("label", Category, false),
            ],
        }
    }

    /// The roles whose values this layout colours when highlighted, so a
    /// highlight it cannot show is refused (ADR-003).
    #[must_use]
    pub fn highlight_roles(self) -> &'static [&'static str] {
        match self {
            Layout::Kpi | Layout::Histogram => &[],
            Layout::Stacked | Layout::Shares | Layout::Slope | Layout::Bump | Layout::Multiples => {
                &["series"]
            }
            Layout::Heatmap => &["x", "row"],
            Layout::Line | Layout::Grouped | Layout::BarLine => &["series", "x"],
            Layout::Scatter => &["label"],
            Layout::Flow => &["label", "x", "to"],
            Layout::Columns
            | Layout::Bars
            | Layout::Lollipop
            | Layout::Dots
            | Layout::Bullet
            | Layout::Waterfall
            | Layout::Dumbbell
            | Layout::Boxes
            | Layout::Bands
            | Layout::BandLine
            | Layout::Funnel
            | Layout::Diverging
            | Layout::Donut
            | Layout::Timeline
            | Layout::Table => &["x"],
        }
    }
}

/// What a role's column holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoleKind {
    /// Labels: text, or numbers read as labels.
    Category,
    /// Numbers.
    Number,
}

/// One role a model fills with a column name.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    /// The key under `fields`.
    pub name: String,
    /// What the column must hold.
    pub kind: RoleKind,
    /// Whether the intent must name it.
    pub required: bool,
    /// What it means, for the form list a model reads.
    pub doc: String,
}

/// How rows are ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    /// As given: periods stay in time order.
    #[default]
    Data,
    /// Largest first, for rankings.
    ValueDesc,
}

/// Form options a layout reads.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    /// Row order.
    #[serde(default)]
    pub sort: Sort,
    /// Fill under the line from zero.
    #[serde(default)]
    pub area: bool,
    /// The named variant: edge the fill with its line and write the value
    /// at each highlighted period, which the approved card leaves unwritten.
    #[serde(default)]
    pub label_highlight: bool,
    /// The matrix variant of the heatmap: column names above the grid,
    /// every cell's value written when every one fits its cell (else the
    /// named cells' values over a key, in the headline's two figures where
    /// the full value does not fit; a named cell too small for those is
    /// ringed, and the key reads its shade), a missing cell left empty and a
    /// ring round each named cell (ADR-166).
    #[serde(default)]
    pub matrix: bool,
}

/// How wide a card of the form wants to be, in terminal columns: `min`, plus
/// `per_point` for each distinct `x` value, `per_column` for each column mark
/// (`x` × `series`), or on a table for each column it shows, and
/// `per_label_char` for each character of the longest `x` label, up to `max`.
/// A big number needs few columns whatever its rows; a column chart widens
/// with its periods, a bar chart with its labels, and a bar-line chart with
/// its columns.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Width {
    /// Narrowest card that still reads.
    pub min: u16,
    /// Widest card worth drawing.
    pub max: u16,
    /// Columns each distinct `x` value adds.
    #[serde(default)]
    pub per_point: f32,
    /// Columns each column mark (`x` × column series) adds, or on a table
    /// each column it shows.
    #[serde(default)]
    pub per_column: f32,
    /// Columns each character of the longest `x` label adds.
    #[serde(default)]
    pub per_label_char: f32,
    /// Whether a single card of this form may ask past the default 72-column
    /// cap up to `max`, bounded by the terminal's room.
    #[serde(default)]
    pub wide_single: bool,
}

impl Default for Width {
    /// The width every card had before forms stated one.
    fn default() -> Self {
        Self {
            min: 40,
            max: 72,
            per_point: 0.0,
            per_column: 0.0,
            per_label_char: 0.0,
            wide_single: false,
        }
    }
}

/// A form's width for one intent: the narrowest card that reads and the one
/// its content asks for, in columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    /// The form's minimum.
    pub min: u16,
    /// What this intent's content asks for, within the form's range.
    pub ideal: u16,
    /// The form's maximum.
    pub max: u16,
    /// Whether a single card of this form may pass the default 72-column cap
    /// up to `max`.
    pub wide: bool,
}

/// A chart form, loaded from its data file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Form {
    /// The name a model puts in `form`.
    pub name: String,
    /// One sentence on when to use it.
    pub summary: String,
    /// The layout that draws it.
    pub layout: Layout,
    /// How wide its card wants to be.
    #[serde(default)]
    pub width: Width,
    /// The roles in `fields`.
    pub roles: Vec<Role>,
    /// Layout options.
    #[serde(default)]
    pub options: Options,
}

impl Form {
    /// Whether the form is a scorecard (one headline number), which a row
    /// of cards draws compact.
    #[must_use]
    pub fn is_scorecard(&self) -> bool {
        self.layout == Layout::Kpi
    }

    /// Whether the form is a table, whose columns must fit side by side
    /// (ADR-168): a row of cards cannot draw it under its own minimum.
    #[must_use]
    pub fn is_table(&self) -> bool {
        self.layout == Layout::Table
    }

    /// Whether the form draws a measure along its periods as a line, the
    /// kind of chart a dashboard on the pane puts under its scorecards
    /// (ADR-204).
    #[must_use]
    pub fn is_trend(&self) -> bool {
        matches!(
            self.layout,
            Layout::Line | Layout::Multiples | Layout::BandLine | Layout::BarLine
        )
    }

    /// Whether the form is drawn on a plot of the theme's plot height,
    /// which a pane may shorten to fit its page ([`crate::Align::shorter`]):
    /// the charts with a value axis, and bars and dots, whose few rows fill
    /// that height.
    #[must_use]
    pub fn has_plot(&self) -> bool {
        matches!(
            self.layout,
            Layout::Columns
                | Layout::Line
                | Layout::Stacked
                | Layout::Grouped
                | Layout::Waterfall
                | Layout::Slope
                | Layout::Scatter
                | Layout::BarLine
                | Layout::BandLine
                | Layout::Bars
                | Layout::Dots
        )
    }

    /// Whether the form colours the values `highlight` names; a big number
    /// ignores a highlight rather than refusing it.
    #[must_use]
    pub fn takes_highlight(&self) -> bool {
        self.layout != Layout::Kpi
    }

    /// The columns of `intent` a highlight names values in: its category
    /// roles among those the layout colours.
    #[must_use]
    pub fn highlight_columns(&self, intent: &Intent) -> Vec<usize> {
        self.layout
            .highlight_roles()
            .iter()
            .filter(|r| {
                self.roles
                    .iter()
                    .any(|role| role.name == **r && role.kind == RoleKind::Category)
            })
            .filter_map(|r| intent.column(r))
            .collect()
    }

    /// The width a card of this form wants for `intent`'s rows.
    #[must_use]
    pub fn fit(&self, intent: &Intent) -> Fit {
        let w = self.width;
        let (points, longest) = intent.column("x").map_or((0, 0), |x| {
            let labels: std::collections::BTreeSet<String> =
                intent.table.rows.iter().map(|r| r[x].label()).collect();
            let longest = labels.iter().map(|l| l.chars().count()).max();
            (labels.len(), longest.unwrap_or(0))
        });
        let columns = if w.per_column > 0.0 && self.layout == Layout::Table {
            crate::layout::table_columns(intent)
        } else if w.per_column > 0.0 {
            let series = intent.column("series").map_or(1, |s| {
                let yc = intent.column("y");
                let labels: std::collections::BTreeSet<String> = intent
                    .table
                    .rows
                    .iter()
                    .filter(|r| yc.is_none_or(|y| r[y].number().is_some()))
                    .map(|r| r[s].label())
                    .collect();
                labels.len().max(1)
            });
            points.saturating_mul(series)
        } else {
            0
        };
        #[allow(clippy::cast_precision_loss)] // Row and label counts are small.
        let want = f32::from(w.min)
            + w.per_point * points as f32
            + w.per_column * columns as f32
            + w.per_label_char * longest as f32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped to u16 range.
        let ideal = (want.ceil().clamp(0.0, f32::from(u16::MAX)) as u16).clamp(w.min, w.max);
        Fit {
            min: w.min,
            ideal,
            max: w.max,
            wide: w.wide_single,
        }
    }

    /// Parses a form file and checks it against its layout.
    ///
    /// # Errors
    ///
    /// A one-line reason naming the file.
    pub fn from_json(file: &str, json: &str) -> Result<Self, String> {
        let form: Form = serde_json::from_str(json).map_err(|e| format!("{file}: {e}"))?;
        if form.width.min == 0
            || form.width.min > form.width.max
            || !(form.width.per_point >= 0.0
                && form.width.per_column >= 0.0
                && form.width.per_label_char >= 0.0)
        {
            return Err(format!(
                "{file}: width needs 0 < min <= max and steps of 0 or more"
            ));
        }
        if form.name.is_empty()
            || !form
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(format!(
                "{file}: name must be lowercase letters, digits and dashes"
            ));
        }
        for (role, kind, required) in form.layout.roles() {
            match form.roles.iter().find(|r| r.name == *role) {
                Some(r) if r.kind != *kind => {
                    return Err(format!("{file}: role {role} must be {kind:?}"));
                }
                Some(r) if *required && !r.required => {
                    return Err(format!(
                        "{file}: role {role} must be required for this layout"
                    ));
                }
                None if *required => return Err(format!("{file}: layout needs role {role}")),
                _ => {}
            }
        }
        for r in &form.roles {
            if !form
                .layout
                .roles()
                .iter()
                .any(|(name, _, _)| *name == r.name)
            {
                return Err(format!(
                    "{file}: layout {:?} has no role {}",
                    form.layout, r.name
                ));
            }
        }
        Ok(form)
    }
}

/// Chart kinds a model asks for by a name Tiles has no form for, each with
/// the form nearest it and what that form draws, for the fix of an unknown
/// form's refusal (ADR-176). A kind that later becomes a form of its own is
/// found by its name before this list is read.
const NEAREST: &[(&[&str], &str, &str)] = &[
    (
        &["pie", "doughnut", "ring"],
        "donut",
        "it splits a whole into two to five parts",
    ),
    (
        &["heatmap", "heat-map"],
        "calendar-heatmap",
        "it shades one value by row and column",
    ),
    (
        &["cohort"],
        "matrix",
        "it writes each value where a row and a column meet",
    ),
    (
        &["sankey", "alluvial"],
        "flow",
        "it draws how counts split through two to four stages",
    ),
    (
        &["gantt"],
        "timeline",
        "it draws each row from its start to its end",
    ),
    (
        &["treemap", "tree-map"],
        "bar",
        "it lists one labelled value per row",
    ),
    (&["violin"], "box-plot", "it draws each group's spread"),
    (&["bubble"], "scatter", "it plots one value against another"),
    (
        &["kpi", "number", "metric", "stat"],
        "big-number",
        "it shows one figure",
    ),
    (&["sparkline"], "line", "it draws one value over time"),
];

/// The form nearest an unknown form name, and what it draws: the form the
/// name spells once case, spaces, underscores, a trailing `chart`, `graph`
/// or `plot` and a plural `s` are set aside (a suffix written without its
/// hyphen is also tried with it, so `boxplot` spells `box-plot`), else the
/// form [`NEAREST`] lists for it with what it draws. `None` when neither
/// names a form in `forms`.
#[must_use]
pub fn nearest<'a>(name: &str, forms: &'a [Form]) -> Option<(&'a str, Option<&'static str>)> {
    let spelled = name
        .trim()
        .to_lowercase()
        .replace(['_', ' '], "-")
        .trim_matches('-')
        .to_string();
    let one = |t: &str| t.strip_suffix('s').map(str::to_string);
    let mut tries = vec![spelled.clone()];
    tries.extend(one(&spelled));
    for t in tries.clone() {
        let bare = ["chart", "graph", "plot"]
            .iter()
            .find_map(|s| Some((t.strip_suffix(s)?.trim_end_matches('-'), s)))
            .filter(|(b, _)| !b.is_empty());
        if let Some((b, s)) = bare {
            tries.push(format!("{b}-{s}"));
            tries.push(b.to_string());
            tries.extend(one(b));
        }
    }
    let form = |n: &str| forms.iter().find(|f| f.name == n).map(|f| f.name.as_str());
    if let Some(f) = tries.iter().find_map(|t| form(t)) {
        return Some((f, None));
    }
    tries.iter().find_map(|t| {
        NEAREST
            .iter()
            .find(|(kinds, ..)| kinds.contains(&t.as_str()))
            .and_then(|(_, to, why)| form(to).map(|f| (f, Some(*why))))
    })
}

/// Loads the forms: from the dev directory's `forms/` in a debug build
/// when it has one, else embedded.
///
/// # Errors
///
/// The first form file that fails to parse or check, or a duplicate name.
pub fn load(dev_dir: Option<&std::path::Path>) -> Result<Vec<Form>, String> {
    let mut forms = Vec::new();
    match dev_dir.map(|d| d.join("forms")).filter(|d| d.is_dir()) {
        Some(dir) => {
            let mut paths: Vec<_> = std::fs::read_dir(&dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect();
            // By form name, so `area` comes before `area-labelled` as in EMBEDDED order checks.
            paths.sort_by(|a, b| a.file_stem().cmp(&b.file_stem()));
            for p in paths {
                let text =
                    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                forms.push(Form::from_json(&p.display().to_string(), &text)?);
            }
        }
        None => {
            for (name, sealed) in EMBEDDED {
                let path = format!("forms/{name}.json");
                forms.push(Form::from_json(&path, &crate::seal::open(&path, sealed)?)?);
            }
        }
    }
    for (i, f) in forms.iter().enumerate() {
        if forms[..i].iter().any(|g| g.name == f.name) {
            return Err(format!("form {} is defined twice", f.name));
        }
    }
    Ok(forms)
}

#[cfg(test)]
mod tests {
    use super::{EMBEDDED, Form, NEAREST, load, nearest};

    #[test]
    fn every_embedded_form_loads_and_is_named_after_its_file() {
        let forms = load(None).unwrap();
        assert_eq!(forms.len(), EMBEDDED.len());
        for (f, (file, _)) in forms.iter().zip(EMBEDDED) {
            assert_eq!(f.name, *file);
        }
    }

    /// A scorecard among other cards writes its change from the row before
    /// the last and names that row, and its summary, which the chart tool's
    /// description prints, says so and how to show the change over a longer
    /// span. Asked for the change over a quarter, a model sent twelve
    /// months and wrote a dashboard note of September against December
    /// over scorecards that each said "vs Nov".
    #[test]
    fn the_big_number_summary_says_what_a_scorecards_change_is_against() {
        let forms = load(None).unwrap();
        let summary = &forms
            .iter()
            .find(|f| f.name == "big-number")
            .unwrap()
            .summary;
        assert!(
            summary.contains("its change from the row before the last and names that row")
                && summary.contains("for the change over a longer span send rows that far apart"),
            "{summary}"
        );
        // And so the card does: months name the month before, quarters the
        // quarter before.
        let engine = crate::Engine::new().unwrap();
        let against = |periods: &[&str]| {
            let rows: Vec<String> = periods
                .iter()
                .zip(0_u32..)
                .map(|(period, i)| {
                    format!(
                        r#"{{"period":"{period}","revenue":{}}}"#,
                        368_000 + 4_000 * i
                    )
                })
                .collect();
            let json = format!(
                r#"{{"v":1,"form":"big-number","title":"Revenue","unit":"usd",
                "claim":{{"kind":"trend","tone":"good"}},
                "fields":{{"x":"period","y":"revenue"}},
                "data":{{"rows":[{}]}}}}"#,
                rows.join(",")
            );
            let intent = tiles_intent::parse(&json).unwrap();
            let among = crate::Align {
                compact: true,
                among: true,
                ..crate::Align::default()
            };
            let scene = engine
                .scene_aligned(&intent, &crate::Options::default(), among)
                .unwrap();
            scene
                .items
                .iter()
                .filter_map(|i| i.text().map(|t| t.trim().to_string()))
                .filter(|t| t.starts_with("vs "))
                .collect::<Vec<String>>()
        };
        assert_eq!(against(&["Sep", "Oct", "Nov", "Dec"]), ["vs Nov"]);
        assert_eq!(against(&["Mar", "Jun", "Sep", "Dec"]), ["vs Sep"]);
    }

    /// Each nearest form is a form the build embeds and no listed kind is
    /// itself a form, so a mistyped or stale entry fails here (ADR-176).
    #[test]
    fn every_nearest_form_is_embedded_and_no_listed_kind_is_a_form() {
        let names: Vec<&str> = EMBEDDED.iter().map(|(n, _)| *n).collect();
        for (kinds, to, why) in NEAREST {
            assert!(names.contains(to), "{kinds:?}: {to} is not a form");
            assert!(!why.is_empty(), "{to}: says what it draws");
            for kind in *kinds {
                assert!(!names.contains(kind), "{kind} is a form of its own");
            }
        }
    }

    /// A listed form missing from the forms loaded is not named: the kind
    /// falls back to the list (ADR-176).
    #[test]
    fn a_nearest_form_missing_from_the_build_is_skipped() {
        let forms = load(None).unwrap();
        assert_eq!(
            nearest("pie", &forms),
            Some(("donut", Some("it splits a whole into two to five parts")))
        );
        let without: Vec<Form> = forms.into_iter().filter(|f| f.name != "donut").collect();
        assert_eq!(nearest("pie", &without), None);
        assert_eq!(nearest("bars", &without), Some(("bar", None)));
    }

    #[test]
    fn a_card_is_as_wide_as_its_content_within_the_form_range() {
        let forms = load(None).unwrap();
        let form = |name: &str| forms.iter().find(|f| f.name == name).unwrap();
        let intent = |name: &str| {
            let path = format!("{}/tests/intents/{name}.json", env!("CARGO_MANIFEST_DIR"));
            tiles_intent::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
        };
        // Seven quarters: 35 + 0.5 x 7, rounded up.
        let big = form("big-number").fit(&intent("big-number"));
        assert_eq!((big.min, big.ideal), (35, 39));
        for name in ["column", "bar", "line", "bullet"] {
            let fit = form(name).fit(&intent(name));
            assert!(fit.ideal > big.ideal, "{name}: {fit:?}");
            assert!(fit.ideal <= form(name).width.max, "{name}: {fit:?}");
            assert!(!fit.wide, "{name} stays within the default 72-column cap");
        }
        // bar-line widens with its column count (categories x series) and opts
        // into wider single cards up to 120 columns; no other form opts in.
        let bl = form("bar-line").fit(&intent("bar-line"));
        assert_eq!((bl.min, bl.ideal, bl.max, bl.wide), (52, 88, 120, true));
        for f in &forms {
            assert_eq!(
                f.width.wide_single,
                f.name == "bar-line",
                "{}: only bar-line opts in past 72 columns",
                f.name
            );
        }
    }

    #[test]
    fn a_form_width_out_of_order_is_refused() {
        let json = r#"{"name":"x","summary":"s","layout":"columns","width":{"min":50,"max":40},"roles":[
            {"name":"x","kind":"category","required":true,"doc":"d"},
            {"name":"y","kind":"number","required":true,"doc":"d"}]}"#;
        assert!(
            Form::from_json("x.json", json)
                .unwrap_err()
                .contains("width")
        );
    }

    #[test]
    fn a_form_missing_a_layout_role_is_refused() {
        let json = r#"{"name":"x","summary":"s","layout":"columns","roles":[
            {"name":"x","kind":"category","required":true,"doc":"d"}]}"#;
        assert!(
            Form::from_json("x.json", json)
                .unwrap_err()
                .contains("needs role y")
        );
    }

    #[test]
    fn a_form_with_an_unknown_key_or_role_is_refused() {
        let json = r#"{"name":"x","summary":"s","layout":"columns","roles":[],"extra":1}"#;
        assert!(
            Form::from_json("x.json", json)
                .unwrap_err()
                .contains("unknown field")
        );
        let json = r#"{"name":"x","summary":"s","layout":"columns","roles":[
            {"name":"x","kind":"category","required":true,"doc":"d"},
            {"name":"y","kind":"number","required":true,"doc":"d"},
            {"name":"z","kind":"number","required":false,"doc":"d"}]}"#;
        assert!(
            Form::from_json("x.json", json)
                .unwrap_err()
                .contains("no role z")
        );
    }
}
