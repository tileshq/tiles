//! The chart intent language: what a model sends to ask for a chart.
//!
//! ADR-003 fixes the shape (form, fields, claim, highlight, title) and ADR-009
//! the limits. [`parse_request`] turns untrusted JSON into a validated
//! [`Request`] or a one-line [`IntentError`] that names the key, the problem
//! and the fix; it never panics, whatever the input. A request's `data` is
//! inline rows, an Omni topic (ADR-008), a warehouse query (ADR-031) or a
//! file inside the working folder (ADR-170):
//! [`Request::into_intent`] finishes an inline one, [`Request::with_table`]
//! one whose rows were fetched, and [`parse`] does both steps for inline
//! rows. [`source`] holds the `data` key and the typed [`source::Table`] the
//! fetched sources produce; [`text`] holds the
//! plain text rules every input and output path shares (ADR-009); [`schema`]
//! is the JSON Schema of the intent that the MCP tool publishes.
//!
//! Which roles a form has, and which columns fill them, is checked by the
//! engine against the form's definition file ([`Intent::column`] and
//! [`Intent::require_category_values`] are the helpers it uses).

mod marks;
mod rows;
pub mod schema;
mod shape;
pub mod source;
pub mod text;

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;
use serde_json::Value;

pub use rows::what;

/// The intent schema version this crate speaks.
pub const SCHEMA_VERSION: u32 = 1;
/// The Tiles release this build is: `TILES_VERSION` at compile time, which
/// the release job sets to the tag without its `v`, else the workspace's
/// 0.0.0 for a development build.
pub const TILES_VERSION: &str = match option_env!("TILES_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};
/// Largest intent accepted, in bytes of JSON (ADR-009).
pub const MAX_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;
/// Most rows an inline intent may carry (ADR-003).
pub const MAX_ROWS: usize = 10_000;
/// Most columns a row may carry.
pub const MAX_COLUMNS: usize = 32;
/// Most measure columns a `fields.y` list may name: the most series any
/// form draws from one, small-multiples' panels.
pub const MAX_Y_MEASURES: usize = 12;
/// The roles that take a list of columns, each with the most it may name:
/// a table's other columns in the order it shows them, and the periods of
/// its rows' small trend line, oldest first (ADR-168).
pub const LIST_ROLES: &[(&str, usize)] = &[("columns", 4), ("trend", 24)];
/// Most measures colour tells apart on a card: the shortest categorical
/// list of any theme, which the engine checks against its palettes.
pub const MEASURES_TOLD_APART: usize = 5;
/// Longest title, in characters (ADR-003).
pub const MAX_TITLE_CHARS: usize = 90;
/// Longest subtitle, in characters (ADR-003).
pub const MAX_SUBTITLE_CHARS: usize = 120;
/// Longest form name, field name, cell text or highlight value, in characters.
pub const MAX_TEXT_CHARS: usize = 120;
/// Most highlight values.
pub const MAX_HIGHLIGHT: usize = 50;
/// Longest note, in characters (ADR-012): a short callout, not a caption.
pub const MAX_NOTE_CHARS: usize = 48;
/// Longest axis title, in characters: a few words under a value axis, such
/// as `Minutes` or `€ thousand`.
pub const MAX_AXIS_CHARS: usize = 40;
/// Longest target label, in characters: a few letters before the value,
/// such as `SLO` in `SLO 300 ms`.
pub const MAX_TARGET_LABEL_CHARS: usize = 16;
/// Longest name of a scatter's quarter, in characters: a few words in a
/// corner of the plot, such as `slow and failing` (ADR-177).
pub const MAX_QUARTER_CHARS: usize = 32;
/// The keys of `quadrants` that name a quarter, in the order
/// [`Quadrants::names`] holds them (ADR-177).
pub const QUARTERS: [&str; 4] = ["top_left", "top_right", "bottom_left", "bottom_right"];
/// Largest magnitude a number cell may hold. Sums of up to 60 categories of
/// 5 series stay exact enough to draw and short enough to print; 1.7e308
/// stacked twice overflowed to infinity and drew a silently wrong chart.
pub const MAX_MAGNITUDE: f64 = 1e15;

/// Why an intent was refused: the key, the problem and the fix, printed on one
/// line because the reader is often a model that will retry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentError {
    /// The key that failed, as a path such as `data.rows[3].week`.
    pub key: String,
    /// What is wrong with it.
    pub problem: String,
    /// What to send instead.
    pub fix: String,
}

impl IntentError {
    /// Builds an error; every part is cleaned to one line of plain text.
    #[must_use]
    pub fn new(key: impl AsRef<str>, problem: impl AsRef<str>, fix: impl AsRef<str>) -> Self {
        Self {
            key: one_line(key.as_ref()),
            problem: one_line(problem.as_ref()),
            fix: one_line(fix.as_ref()),
        }
    }
}

impl fmt::Display for IntentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}; {}", self.key, self.problem, self.fix)
    }
}

impl std::error::Error for IntentError {}

/// What kind of finding the title states (ADR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClaimKind {
    /// One item stands out in an ordering.
    Rank,
    /// A value moved between periods.
    Change,
    /// Two or more groups differ.
    Compare,
    /// A direction over time.
    Trend,
    /// A part of a whole.
    Share,
    /// How values spread.
    Distribution,
    /// Two measures move together.
    Relation,
    /// Progress against a goal.
    Target,
}

impl ClaimKind {
    /// Every kind, in the order the schema lists them.
    pub const ALL: [ClaimKind; 8] = [
        ClaimKind::Rank,
        ClaimKind::Change,
        ClaimKind::Compare,
        ClaimKind::Trend,
        ClaimKind::Share,
        ClaimKind::Distribution,
        ClaimKind::Relation,
        ClaimKind::Target,
    ];

    /// The kind as an intent spells it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            ClaimKind::Rank => "rank",
            ClaimKind::Change => "change",
            ClaimKind::Compare => "compare",
            ClaimKind::Trend => "trend",
            ClaimKind::Share => "share",
            ClaimKind::Distribution => "distribution",
            ClaimKind::Relation => "relation",
            ClaimKind::Target => "target",
        }
    }
}

/// Whether the finding is good, bad or neither; it picks the accent colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    /// A good result: the accent colour.
    Good,
    /// A bad result: the red accent (playbook K2).
    Bad,
    /// Neither: the accent colour.
    Neutral,
}

impl Tone {
    /// Every tone, in the order the schema lists them.
    pub const ALL: [Tone; 3] = [Tone::Good, Tone::Bad, Tone::Neutral];

    /// The tone as an intent spells it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Tone::Good => "good",
            Tone::Bad => "bad",
            Tone::Neutral => "neutral",
        }
    }
}

/// What the measure counts, so every number on the card carries it
/// (ADR-012). Percent values are given in points: 31 reads 31%. Times and
/// sizes are given in the unit named, and written on the step that reads
/// best (ADR-164): 1500 ms reads 1.5 s, 1840000 bytes 1.84 MB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    /// Percent points, written 31%.
    Percent,
    /// Euros, written €8.2M.
    Eur,
    /// US dollars, written $8.2M.
    Usd,
    /// Pounds sterling, written £8.2M.
    Gbp,
    /// Milliseconds, written 250 ms, or 1.5 s from a second up.
    Ms,
    /// Seconds, written 42 s.
    S,
    /// Bytes, written 840 B, 1.84 MB: steps of 1,000.
    Bytes,
}

impl Unit {
    /// Every unit, in the order the schema lists them.
    pub const ALL: [Unit; 7] = [
        Unit::Percent,
        Unit::Eur,
        Unit::Usd,
        Unit::Gbp,
        Unit::Ms,
        Unit::S,
        Unit::Bytes,
    ];

    /// The unit as an intent spells it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Unit::Percent => "percent",
            Unit::Eur => "eur",
            Unit::Usd => "usd",
            Unit::Gbp => "gbp",
            Unit::Ms => "ms",
            Unit::S => "s",
            Unit::Bytes => "bytes",
        }
    }
}

/// How the value axis runs, when not evenly (ADR-164).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scale {
    /// Powers of ten evenly apart, for values that span several of them,
    /// such as a loss falling from 2 to 0.02.
    Log,
}

impl Scale {
    /// Every scale, in the order the schema lists them.
    pub const ALL: [Scale; 1] = [Scale::Log];

    /// The scale as an intent spells it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Scale::Log => "log",
        }
    }
}

/// The row a scorecard's change is set against, when not the row before
/// the last (ADR-223).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Against {
    /// The first row that holds a number: the change over every row sent,
    /// such as a quarter from September to December.
    First,
}

impl Against {
    /// Every row a change can be set against, in the order the schema
    /// lists them.
    pub const ALL: [Against; 1] = [Against::First];

    /// The row as an intent spells it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Against::First => "first",
        }
    }
}

/// The finding the title states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    /// The kind of finding.
    pub kind: ClaimKind,
    /// Its tone.
    pub tone: Tone,
}

/// One cell of the data table.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// A finite number.
    Number(f64),
    /// Plain text with no control characters.
    Text(String),
    /// A missing value.
    Null,
}

impl Cell {
    /// The cell as a number, if it is one.
    #[must_use]
    pub fn number(&self) -> Option<f64> {
        match self {
            Cell::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// The cell as a number, or the number its text spells as written
    /// (`"48600"`, not `"48,600"`), which Tiles reads in its place.
    #[must_use]
    pub fn plain_number(&self) -> Option<f64> {
        match self {
            Cell::Number(n) => Some(*n),
            Cell::Text(t) => t.trim().parse::<f64>().ok().filter(|n| n.is_finite()),
            Cell::Null => None,
        }
    }

    /// The cell as a category label: text as given, whole numbers without a
    /// decimal point, a missing value as an empty string.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Cell::Text(s) => s.clone(),
            Cell::Number(n) => number_label(*n),
            Cell::Null => String::new(),
        }
    }
}

fn number_label(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{n:.0}")
    } else {
        format!("{n}")
    }
}

/// The rows as a table: columns in order of first appearance.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    /// Column names.
    pub columns: Vec<String>,
    /// One entry per row, one cell per column.
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    /// The index of a column by name.
    #[must_use]
    pub fn index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == name)
    }
}

/// What a call named, kept while a surface focuses another value on its
/// card (ADR-078).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lead {
    /// The call's highlight.
    pub highlight: Vec<String>,
    /// The call's tone.
    pub tone: Tone,
}

/// A validated chart intent.
#[derive(Debug, Clone, PartialEq)]
pub struct Intent {
    /// The form name, checked by the engine against its form list.
    pub form: String,
    /// The headline: the finding in words.
    pub title: String,
    /// The optional second line.
    pub subtitle: Option<String>,
    /// The kind and tone of the finding.
    pub claim: Claim,
    /// Role name to column name.
    pub fields: BTreeMap<String, String>,
    /// When `fields.y` listed several measure columns, their resolved names in
    /// order; empty when `fields.y` named a single column.
    pub y_measures: Vec<String>,
    /// The columns each role of [`LIST_ROLES`] names, in the order named:
    /// a table's other columns, and the periods of its trend line, oldest
    /// first (ADR-168). A role the intent does not name has no entry. They
    /// are not in `fields`, which maps a role to one column.
    pub lists: BTreeMap<String, Vec<String>>,
    /// The values the title names, as category labels.
    pub highlight: Vec<String>,
    /// What the measure counts (ADR-012).
    pub unit: Option<Unit>,
    /// What the `line` measure counts, on a form that draws a line on its
    /// own scale beside its bars.
    pub line_unit: Option<Unit>,
    /// How the value axis runs, when not evenly: a log scale (ADR-164).
    pub scale: Option<Scale>,
    /// A short callout drawn beside the first mark the call named (ADR-012).
    pub note: Option<String>,
    /// The value axis's title, such as `Minutes`, written under the axis of
    /// a form that draws one along the bottom.
    pub axis: Option<String>,
    /// What the intent says of a waterfall's last row: the closing total
    /// it names, or that every row is a step (ADR-135). Without it the
    /// engine reads the last row from the values.
    pub total: Option<Total>,
    /// Where today falls on a timeline, on the scale of its start and end
    /// columns: a number, or text the engine reads as an ISO date or time.
    /// The engine draws a dashed rule there.
    pub today: Option<Cell>,
    /// A value to draw as a dashed rule with a short label, such as a
    /// 300 ms service level objective (ADR-165).
    pub target: Option<Target>,
    /// Whether a line holds each value until the next one, drawn as steps
    /// rather than slopes (ADR-165).
    pub step: bool,
    /// Two rules that cut a scatter's plot into named quarters (ADR-177).
    pub quadrants: Option<Quadrants>,
    /// The row a scorecard among others sets its change against: its first
    /// row, or with `None` the row before the last (ADR-223).
    pub against: Option<Against>,
    /// The rows.
    pub table: Table,
    /// What Tiles corrected or left out of the intent rather than refusing
    /// it, one sentence each, for the result text (ADR-020).
    pub notes: Vec<String>,
    /// What the call named, while `highlight` and the claim's tone hold a
    /// focused value instead: the card is laid out by this and coloured by
    /// those (ADR-078). `None` when nothing is focused, as in every parsed
    /// intent.
    pub lead: Option<Lead>,
}

/// A value drawn as a dashed rule across the plot, with a short label
/// before the value, such as `SLO 300 ms` (ADR-165).
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// Where the rule sits, in the measure's own terms.
    pub value: f64,
    /// The few words written before the value, such as `SLO`; `Target`
    /// when the intent sends none.
    pub label: Option<String>,
}

/// Two dashed rules that cut a scatter's plot into four quarters, each
/// with an optional name (ADR-177).
#[derive(Debug, Clone, PartialEq)]
pub struct Quadrants {
    /// The x value the upright rule stands at.
    pub x: f64,
    /// The y value the level rule runs at.
    pub y: f64,
    /// Each quarter's name in the order of [`QUARTERS`]: top left, top
    /// right, bottom left, bottom right. An empty name names nothing.
    pub names: [String; 4],
}

/// What an intent says of a waterfall's last row (ADR-135).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Total {
    /// The closing total: the last row, by its x value as a label.
    Row(String),
    /// `false`: every row is a step, whatever the rows add up to.
    Steps,
}

impl Intent {
    /// The columns a role of [`LIST_ROLES`] names, in order; empty when the
    /// intent names none.
    #[must_use]
    pub fn list(&self, role: &str) -> &[String] {
        self.lists.get(role).map_or(&[], Vec::as_slice)
    }

    /// Whether the call named `label`: what a card's order and room follow,
    /// focused or not.
    #[must_use]
    pub fn leads(&self, label: &str) -> bool {
        let named = self.lead.as_ref().map_or(&self.highlight, |l| &l.highlight);
        named.iter().any(|h| h == label)
    }

    /// The call's tone, focused or not.
    #[must_use]
    pub fn lead_tone(&self) -> Tone {
        self.lead.as_ref().map_or(self.claim.tone, |l| l.tone)
    }

    /// The column index that fills `role`, if the intent names one.
    #[must_use]
    pub fn column(&self, role: &str) -> Option<usize> {
        self.fields.get(role).and_then(|c| self.table.index(c))
    }

    /// The position in the rows as sent of table row `row`: where `fields.y`
    /// listed several measures, each sent row became one row per measure.
    #[must_use]
    pub fn sent_row(&self, row: usize) -> usize {
        row / self.y_measures.len().max(1)
    }

    /// Where the cell at table row `row` and column `col` was sent: its
    /// `fields` key and column name. A listed measure's value is named by
    /// `fields.y[i]` and its own column rather than the column that holds it
    /// once its rows are split per measure.
    #[must_use]
    pub fn sent_column(&self, role: &str, row: usize, col: usize) -> (String, &str) {
        if role == "y" && !self.y_measures.is_empty() {
            let i = row % self.y_measures.len();
            return (format!("fields.y[{i}]"), self.y_measures[i].as_str());
        }
        (format!("fields.{role}"), self.table.columns[col].as_str())
    }

    /// Refuses a highlight value that names no category in `column`: no
    /// silent wrong highlight (ADR-003).
    ///
    /// # Errors
    ///
    /// The first highlight value that occurs in no row of that column.
    pub fn require_category_values(&self, columns: &[usize]) -> Result<(), IntentError> {
        for (i, h) in self.highlight.iter().enumerate() {
            let found = self
                .table
                .rows
                .iter()
                .any(|row| columns.iter().any(|&c| row[c].label() == *h));
            if !found {
                let names: Vec<&str> = columns
                    .iter()
                    .map(|&c| self.table.columns[c].as_str())
                    .collect();
                return Err(IntentError::new(
                    format!("highlight[{i}]"),
                    format!("\"{}\" occurs in no row of {}", clip(h), names.join(" or ")),
                    "name values exactly as they appear in the data, or drop highlight",
                ));
            }
        }
        Ok(())
    }
}

enum FieldValue {
    One(String),
    Many(Vec<String>),
}

impl<'de> Deserialize<'de> for FieldValue {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Visit;
        impl<'de> serde::de::Visitor<'de> for Visit {
            type Value = FieldValue;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a column name, or for y a list of column names")
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<FieldValue, E> {
                Ok(FieldValue::One(v.to_string()))
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> Result<FieldValue, A::Error> {
                let mut list = Vec::new();
                while let Some(column) = seq.next_element::<String>()? {
                    list.push(column);
                }
                Ok(FieldValue::Many(list))
            }
        }
        d.deserialize_any(Visit)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawIntent {
    form: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    subtitle: Option<String>,
    claim: Claim,
    fields: BTreeMap<String, FieldValue>,
    #[serde(default)]
    highlight: Vec<Value>,
    #[serde(default, deserialize_with = "blank_unit")]
    unit: Option<Unit>,
    #[serde(default, deserialize_with = "blank_unit")]
    line_unit: Option<Unit>,
    #[serde(default)]
    scale: Option<Scale>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    axis: Option<String>,
    #[serde(default)]
    total: Option<Value>,
    #[serde(default)]
    today: Option<Value>,
    target: Option<Value>,
    #[serde(default)]
    step: Option<Value>,
    #[serde(default)]
    quadrants: Option<Value>,
    #[serde(default)]
    against: Option<Against>,
    data: source::DataSource,
}

/// A unit, with an empty string read as none: told to leave the unit out
/// for a count, a model sent `"unit": ""` and the refusal cost a retry.
fn blank_unit<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Unit>, D::Error> {
    match Option::<String>::deserialize(d)?.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(name) => Unit::deserialize(serde::de::value::StrDeserializer::new(name)).map(Some),
    }
}

/// A validated intent whose rows may still have to be fetched: every rule
/// that does not need the rows has been checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// The form name, checked by the engine against its form list.
    pub form: String,
    /// The headline: the finding in words.
    pub title: String,
    /// The optional second line.
    pub subtitle: Option<String>,
    /// The kind and tone of the finding.
    pub claim: Claim,
    /// Role name to column name.
    pub fields: BTreeMap<String, String>,
    /// When `fields.y` listed two or more measure columns, their names in
    /// order; empty when `fields.y` named a single column.
    pub y_columns: Vec<String>,
    /// The columns each role of [`LIST_ROLES`] names (ADR-168).
    pub lists: BTreeMap<String, Vec<String>>,
    /// The values the title names, as category labels.
    pub highlight: Vec<String>,
    /// What the measure counts (ADR-012).
    pub unit: Option<Unit>,
    /// What the `line` measure counts.
    pub line_unit: Option<Unit>,
    /// How the value axis runs, when not evenly.
    pub scale: Option<Scale>,
    /// A short callout beside the first highlighted mark (ADR-012).
    pub note: Option<String>,
    /// The value axis's title.
    pub axis: Option<String>,
    /// What the intent says of a waterfall's last row (ADR-135).
    pub total: Option<Total>,
    /// Where today falls on a timeline.
    pub today: Option<Cell>,
    /// A value drawn as a dashed rule with a short label (ADR-165).
    pub target: Option<Target>,
    /// Whether a line is drawn as steps (ADR-165).
    pub step: bool,
    /// Two rules that cut a scatter's plot into named quarters (ADR-177).
    pub quadrants: Option<Quadrants>,
    /// The row a scorecard's change is set against (ADR-223).
    pub against: Option<Against>,
    /// Where the rows come from.
    pub data: source::DataSource,
    /// What Tiles corrected or left out so far, one sentence each.
    pub notes: Vec<String>,
    /// The lone highlight text read as the list it holds, until the rows
    /// show whether it names a category.
    listed: Option<Listed>,
}

/// A lone highlight text [`loosen`] read as the list it holds. Only the
/// rows can tell whether the text is itself a category's label, such as a
/// closed bin `[10, 20]`: then it is that category, read as any lone value.
#[derive(Debug, Clone, PartialEq)]
struct Listed {
    /// The text, trimmed.
    text: String,
    /// The highlight the list gave.
    read: Vec<String>,
    /// The notes reading the list's values added.
    notes: Vec<String>,
    /// Why a value of the list was refused, when one was: the refusal
    /// stands only if the text names no category.
    refused: Option<IntentError>,
}

/// The note for a lone highlight text read as the list it holds.
const LISTED: &str = "Tiles read the highlight text as the list it holds.";
/// The note for any other lone highlight value.
const ONE: &str = "Tiles read highlight as a list of one value.";
/// The note for a note left out with no highlighted mark to carry it.
const NO_MARK: &str = "Tiles left the note out, since no highlighted mark carries it.";

/// The note for highlight values left out that named nothing drawable.
fn left_out(dropped: usize) -> String {
    format!(
        "Tiles left out {dropped} highlight value{} that named nothing it can draw.",
        if dropped == 1 { "" } else { "s" }
    )
}

impl Request {
    /// Leaves the highlight out, with the note it carries and what Tiles
    /// read it from, so that reading the rows brings neither back.
    pub fn clear_highlight(&mut self) {
        self.highlight.clear();
        self.note = None;
        self.listed = None;
    }

    /// The Omni query the rows come from, when they are not inline.
    #[must_use]
    pub fn omni(&self) -> Option<&source::OmniSource> {
        match &self.data {
            source::DataSource::Omni(omni) => Some(omni),
            source::DataSource::Rows(_)
            | source::DataSource::Warehouse(_)
            | source::DataSource::File(_) => None,
        }
    }

    /// The warehouse query the rows come from, when they are not inline.
    #[must_use]
    pub fn warehouse(&self) -> Option<&source::WarehouseSource> {
        match &self.data {
            source::DataSource::Warehouse(warehouse) => Some(warehouse),
            source::DataSource::Rows(_)
            | source::DataSource::Omni(_)
            | source::DataSource::File(_) => None,
        }
    }

    /// The file the rows are read from, when they are not inline.
    #[must_use]
    pub fn file(&self) -> Option<&source::FileSource> {
        match &self.data {
            source::DataSource::File(file) => Some(file),
            source::DataSource::Rows(_)
            | source::DataSource::Omni(_)
            | source::DataSource::Warehouse(_) => None,
        }
    }

    /// The intent with its inline rows checked and typed.
    ///
    /// # Errors
    ///
    /// When a row breaks a rule, a field names a missing column, or the rows
    /// live in Omni, a warehouse or a file (use [`Request::with_table`] once
    /// they are fetched or read).
    pub fn into_intent(mut self) -> Result<Intent, IntentError> {
        let rows = match &mut self.data {
            source::DataSource::Rows(rows) => std::mem::take(rows),
            source::DataSource::Omni(_) => {
                return Err(IntentError::new(
                    "data.omni",
                    "needs its rows fetched from Omni first",
                    "configure Omni (see tiles doctor) or send the rows inline as data.rows",
                ));
            }
            source::DataSource::Warehouse(_) => {
                return Err(IntentError::new(
                    "data.warehouse",
                    "needs its rows fetched from the warehouse first",
                    "configure the warehouse (see tiles doctor) or send the rows inline as data.rows",
                ));
            }
            source::DataSource::File(_) => {
                return Err(IntentError::new(
                    "data.file",
                    "needs its rows read from the file first",
                    "draw it through the chart tool, tiles card or tiles render, or send the rows inline as data.rows",
                ));
            }
        };
        if rows.is_empty() {
            return Err(IntentError::new(
                "data.rows",
                "is empty",
                "send at least one row",
            ));
        }
        if rows.len() > MAX_ROWS {
            return Err(IntentError::new(
                "data.rows",
                format!("{} rows is over the {MAX_ROWS} row limit", rows.len()),
                "aggregate the rows first",
            ));
        }
        let table = table(rows)?;
        self.finish(table, "the rows")
    }

    /// The intent drawn from rows fetched for its Omni or warehouse query,
    /// or read from its file. Booleans become the labels `true` and `false`.
    ///
    /// # Errors
    ///
    /// When a field names a column the query did not return, or the result has
    /// no rows.
    pub fn with_table(self, fetched: &source::Table) -> Result<Intent, IntentError> {
        let (key, fix, origin) = match self.data {
            source::DataSource::Warehouse(_) => (
                "data.warehouse",
                "check the query's filters and joins, or chart another table",
                "the query's columns",
            ),
            source::DataSource::File(_) => (
                "data.file",
                "write the rows to the file, under a header line for CSV",
                "the file's columns",
            ),
            _ => (
                "data.omni",
                "check the topic's default filters in Omni, or chart another field",
                "the Omni fields",
            ),
        };
        if fetched.rows().is_empty() {
            return Err(IntentError::new(key, "returned no rows", fix));
        }
        let table = Table {
            columns: fetched.columns().iter().map(|c| c.name.clone()).collect(),
            rows: fetched
                .rows()
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| match cell {
                            source::Cell::Null => Cell::Null,
                            source::Cell::Bool(b) => Cell::Text(b.to_string()),
                            source::Cell::Number(n) => Cell::Number(*n),
                            source::Cell::Text(t) => Cell::Text(t.clone()),
                        })
                        .collect()
                })
                .collect(),
        };
        self.finish(table, origin)
    }

    fn resolve_columns(&mut self, table: &Table, origin: &str) -> Result<(), IntentError> {
        let notes = &mut self.notes;
        for (role, column) in &mut self.fields {
            resolve_column(
                table,
                origin,
                &format!("fields.{}", clip(role)),
                column,
                notes,
            )?;
        }
        for (i, column) in self.y_columns.iter_mut().enumerate() {
            resolve_column(table, origin, &format!("fields.y[{i}]"), column, notes)?;
        }
        for (role, list) in &mut self.lists {
            for (i, column) in list.iter_mut().enumerate() {
                resolve_column(table, origin, &format!("fields.{role}[{i}]"), column, notes)?;
            }
            for (i, column) in list.iter().enumerate() {
                if list[..i].contains(column) {
                    return Err(IntentError::new(
                        format!("fields.{role}"),
                        format!("lists column \"{}\" more than once", clip(column)),
                        "list each column once",
                    ));
                }
            }
        }
        for (i, column) in self.y_columns.iter().enumerate() {
            if self.y_columns[..i].contains(column) {
                return Err(IntentError::new(
                    "fields.y",
                    format!("lists column \"{}\" more than once", clip(column)),
                    "list each measure column once",
                ));
            }
            // A listed column becomes a series of the reshaped rows, so a
            // role that also names it would find no such column.
            if let Some((role, _)) = self.fields.iter().find(|(_, c)| *c == column) {
                return Err(IntentError::new(
                    format!("fields.y[{i}]"),
                    format!(
                        "lists column \"{}\", which fields.{} also names",
                        clip(column),
                        clip(role)
                    ),
                    format!(
                        "leave \"{}\" out of fields.y; a column takes one role",
                        clip(column)
                    ),
                ));
            }
        }
        if !self.y_columns.is_empty() {
            let expanded = table.rows.len().saturating_mul(self.y_columns.len());
            if expanded > MAX_ROWS {
                let key = match self.data {
                    source::DataSource::Omni(_) => "data.omni",
                    source::DataSource::Warehouse(_) => "data.warehouse",
                    source::DataSource::File(_) => "data.file",
                    source::DataSource::Rows(_) => "data.rows",
                };
                return Err(IntentError::new(
                    key,
                    format!(
                        "{expanded} unpivoted rows ({} rows x {} measures) is over the {MAX_ROWS} row limit",
                        table.rows.len(),
                        self.y_columns.len()
                    ),
                    "aggregate to fewer rows or list fewer measure columns in fields.y",
                ));
            }
        }
        Ok(())
    }

    fn finish(mut self, mut table: Table, origin: &str) -> Result<Intent, IntentError> {
        self.resolve_columns(&table, origin)?;
        let fetched = match self.data {
            source::DataSource::Omni(_) => Some("data.omni"),
            source::DataSource::Warehouse(_) => Some("data.warehouse"),
            source::DataSource::File(_) => Some("data.file"),
            source::DataSource::Rows(_) => None,
        };
        magnitudes(&table, fetched)?;
        if self.y_columns.is_empty() {
            prescaled(&self.title, &table, self.fields.get("y"))?;
        } else {
            for col in &self.y_columns {
                prescaled(&self.title, &table, Some(col))?;
            }
        }
        if fetched.is_none() {
            let mut y_cols: Vec<&str> = if self.y_columns.is_empty() {
                self.fields
                    .get("y")
                    .into_iter()
                    .map(String::as_str)
                    .collect()
            } else {
                self.y_columns.iter().map(String::as_str).collect()
            };
            for role in ["lo", "hi"] {
                if let Some(col) = self.fields.get(role) {
                    y_cols.push(col.as_str());
                }
            }
            let line_cols: Vec<&str> = self
                .fields
                .get("line")
                .into_iter()
                .map(String::as_str)
                .collect();
            fractions(
                &self.title,
                &table,
                &[(self.unit, &y_cols), (self.line_unit, &line_cols)],
            )?;
        }
        let y_reaches_thousand = if self.y_columns.is_empty() {
            counts_as_percent(self.unit, &table, self.fields.get("y"))
        } else {
            self.y_columns
                .iter()
                .any(|col| counts_as_percent(self.unit, &table, Some(col)))
        };
        if y_reaches_thousand {
            self.unit = None;
            self.notes.push(
                "The measure reaches 1,000 or more, so Tiles drew it as a count, not a percentage."
                    .into(),
            );
        }
        if counts_as_percent(self.line_unit, &table, self.fields.get("line")) {
            self.line_unit = None;
            self.notes.push(
                "The line's measure reaches 1,000 or more, so Tiles drew it as a count, not a \
                 percentage."
                    .into(),
            );
        }
        let y_measures = if self.y_columns.is_empty() {
            Vec::new()
        } else {
            let (unpivoted, series_col, value_col) = unpivot(&table, &self.y_columns);
            table = unpivoted;
            self.fields.insert("series".into(), series_col);
            self.fields.insert("y".into(), value_col);
            std::mem::take(&mut self.y_columns)
        };
        if let Some(listed) = self.listed.take() {
            self.unlist(listed, &table)?;
        }
        Ok(Intent {
            form: self.form,
            title: self.title,
            subtitle: self.subtitle,
            claim: self.claim,
            fields: self.fields,
            y_measures,
            lists: self.lists,
            highlight: self.highlight,
            unit: self.unit,
            line_unit: self.line_unit,
            scale: self.scale,
            note: self.note,
            axis: self.axis,
            total: self.total,
            today: self.today,
            target: self.target,
            step: self.step,
            quadrants: self.quadrants,
            against: self.against,
            table,
            notes: self.notes,
            lead: None,
        })
    }

    /// Settles a highlight text read as a list once the rows are known: a
    /// text that names a category in a column the card draws is that
    /// category, with the note any lone value gets; otherwise the list
    /// stands, a value of it that was refused is refused now, and a note
    /// with no highlight left to carry it is left out.
    fn unlist(&mut self, listed: Listed, table: &Table) -> Result<(), IntentError> {
        // A caller that changed the highlight since, such as a drill, keeps
        // its own.
        if self.highlight != listed.read {
            return Ok(());
        }
        let drawn: Vec<usize> = self
            .fields
            .values()
            .filter_map(|c| table.index(c))
            .collect();
        let names = table
            .rows
            .iter()
            .any(|row| drawn.iter().any(|&c| row[c].label() == listed.text));
        if names {
            for n in &listed.notes {
                if let Some(i) = self.notes.iter().position(|m| m == n) {
                    self.notes.remove(i);
                }
            }
            let at = self.notes.iter().position(|n| n == LISTED);
            if let Some(at) = at {
                ONE.clone_into(&mut self.notes[at]);
            }
            if listed.text.chars().count() > MAX_TEXT_CHARS {
                self.highlight.clear();
                let at = at.map_or(self.notes.len(), |at| at + 1);
                self.notes.insert(at, left_out(1));
            } else {
                self.highlight = vec![listed.text];
            }
            return Ok(());
        }
        if let Some(e) = listed.refused {
            return Err(e);
        }
        if self.highlight.is_empty() && self.note.take().is_some() {
            self.notes.push(NO_MARK.into());
        }
        Ok(())
    }
}

/// Each run of digits a title writes, as its words, its value and the index
/// of the character after it: "1,250.5" is 1250.5.
fn digit_runs(chars: &[char]) -> Vec<(String, f64, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let starts = chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_alphanumeric());
        if !starts {
            i += 1;
            continue;
        }
        let mut end = i;
        while end < chars.len()
            && (chars[end].is_ascii_digit()
                || (matches!(chars[end], ',' | '.')
                    && chars.get(end + 1).is_some_and(char::is_ascii_digit)))
        {
            end += 1;
        }
        let digits: String = chars[i..end].iter().filter(|c| **c != ',').collect();
        if let Ok(n) = digits.parse::<f64>() {
            out.push((chars[i..end].iter().collect(), n, end));
        }
        i = end;
    }
    out
}

/// The numbers a title writes, each with its step (1 for none) and its full
/// value: "$128K" is 128 on a step of 1000, 128000 in full.
fn title_numbers(title: &str) -> Vec<(String, f64, f64)> {
    let chars: Vec<char> = title.chars().collect();
    digit_runs(&chars)
        .into_iter()
        .filter_map(|(word, n, end)| {
            let rest: String = chars[end..].iter().take(3).collect();
            let step = [("bn", 1e9), ("K", 1e3), ("k", 1e3), ("M", 1e6), ("B", 1e9)]
                .into_iter()
                .find(|(s, _)| {
                    rest.starts_with(s)
                        && !rest[s.len()..]
                            .chars()
                            .next()
                            .is_some_and(char::is_alphanumeric)
                });
            let plain = !rest.chars().next().is_some_and(char::is_alphanumeric);
            match step {
                Some((s, scale)) => Some((format!("{word}{s}"), scale, n * scale)),
                None if plain => Some((word, 1.0, n)),
                None => None,
            }
        })
        .collect()
}

/// Refuses rows given in thousands or millions when the title writes the
/// full figure: a title of "$128K" over a value of 128 drew $128 (ADR-016).
/// A stepped number in the title must read as the headline (the measure's
/// last value) written on its own step, and no number in the title may match
/// a row as written; "NPS among 50K customers held at 48" passes on its 48.
/// The refusal names the title's words and never a row's value (ADR-013).
fn prescaled(title: &str, table: &Table, y: Option<&String>) -> Result<(), IntentError> {
    let Some(c) = y.and_then(|y| table.index(y)) else {
        return Ok(());
    };
    let values: Vec<f64> = table
        .rows
        .iter()
        .filter_map(|row| row[c].plain_number())
        .map(f64::abs)
        .collect();
    let Some(&headline) = values.last() else {
        return Ok(());
    };
    let near = |a: f64, b: f64| (0.8..=1.25).contains(&(a / b));
    let numbers = title_numbers(title);
    if numbers
        .iter()
        .any(|(_, _, n)| values.iter().any(|v| near(*n, *v)))
    {
        return Ok(());
    }
    match numbers
        .iter()
        .find(|(_, step, n)| *step > 1.0 && near(n / step, headline))
    {
        Some((word, _, _)) => Err(IntentError::new(
            "data.rows",
            format!(
                "values look pre-scaled: the title says {} but the rows hold it without its step",
                clip(word)
            ),
            "give full values (128000, not 128 for $128K); Tiles abbreviates them",
        )),
        None => Ok(()),
    }
}

/// The percents a title writes, such as 4.1 for "4.1%" or "4.1 percent".
fn title_percents(title: &str) -> Vec<f64> {
    let chars: Vec<char> = title.chars().collect();
    digit_runs(&chars)
        .into_iter()
        .filter(|(_, _, end)| {
            let rest: String = chars[*end..]
                .iter()
                .skip_while(|c| **c == ' ')
                .take(7)
                .collect::<String>()
                .to_lowercase();
            rest.starts_with('%') || rest.starts_with("percent") || rest.starts_with("pct")
        })
        .map(|(_, n, _)| n)
        .collect()
}

/// Refuses a percent measure given as fractions of 1: a model sent 0.041 for
/// a 4.1% conversion and the card read 0.041%. When every value lies between
/// -1 and 1, the title or that measure's column name decides, never a row:
/// points or a written percent of 1 or less mark small points, while a
/// written percent above 1, or a rate, share or percent word, marks
/// fractions. Each measure a percent unit is written on (`checks` pairs a
/// unit with its roles: `unit` on y, or lo and hi on a dumbbell, and
/// `line_unit` on the line) is checked on its own, and the one refusal names
/// every one that fails. Tiles never multiplies, and the refusal names no row
/// value (ADR-048).
fn fractions(
    title: &str,
    table: &Table,
    checks: &[(Option<Unit>, &[&str])],
) -> Result<(), IntentError> {
    let percents = title_percents(title);
    let share = [
        "rate",
        "rates",
        "share",
        "percent",
        "percentage",
        "pct",
        "ratio",
    ];
    let refused: Vec<String> = checks
        .iter()
        .filter(|(unit, _)| *unit == Some(Unit::Percent))
        .flat_map(|(_, cols)| cols.iter().copied())
        .filter_map(|column| Some((column, table.index(column)?)))
        .filter(|(column, c)| {
            let values: Vec<f64> = table
                .rows
                .iter()
                .filter_map(|row| row[*c].plain_number())
                .collect();
            if values.iter().all(|v| *v == 0.0) || values.iter().any(|v| v.abs() > 1.0) {
                return false;
            }
            let words = format!("{title} {column}").to_lowercase();
            let has = |list: &[&str]| {
                words
                    .split(|c: char| !c.is_alphanumeric())
                    .map(|w| w.trim_start_matches(|c: char| c.is_ascii_digit()))
                    .any(|w| list.contains(&w))
            };
            if has(&["point", "points", "pts", "pp", "bps"]) || percents.iter().any(|p| *p <= 1.0) {
                return false;
            }
            !percents.is_empty() || words.contains('%') || has(&share)
        })
        .map(|(column, _)| format!("\"{}\"", clip(column)))
        .collect();
    if refused.is_empty() {
        return Ok(());
    }
    Err(IntentError::new(
        "data.rows",
        format!(
            "every {} value lies between -1 and 1, so the rows look like fractions of 1 \
             where the percent unit takes points",
            refused.join(" and ")
        ),
        "resend the values in points (4.1, not 0.041); if they are points under 1, \
         say so in the title (0.4%, or 0.5 points)",
    ))
}

/// Whether a percent unit sits on a measure that reaches 1,000 or more: a
/// model gave monthly active users of 48,600 the percent unit, and the card
/// read 48.6K%. The card drops the unit and draws the count.
fn counts_as_percent(unit: Option<Unit>, table: &Table, y: Option<&String>) -> bool {
    let Some(c) = y
        .and_then(|y| table.index(y))
        .filter(|_| unit == Some(Unit::Percent))
    else {
        return false;
    };
    table
        .rows
        .iter()
        .filter_map(|row| row[c].plain_number())
        .any(|v| v.abs() >= 1000.0)
}

/// Parses and validates an intent with inline rows from JSON text.
///
/// # Errors
///
/// An [`IntentError`] naming the first key that breaks a rule, including an
/// intent whose rows live in Omni.
pub fn parse(json: &str) -> Result<Intent, IntentError> {
    parse_request(json)?.into_intent()
}

/// Parses and validates an intent from JSON text, leaving an Omni source's
/// rows to be fetched.
///
/// # Errors
///
/// An [`IntentError`] naming the first key that breaks a rule.
pub fn parse_request(json: &str) -> Result<Request, IntentError> {
    read_request(json, true)
}

/// Parses and validates a call's own card whose other keys the caller took
/// out, such as the MCP server's `row`, `rows` and `dashboard`. An `intent`
/// key left alone in it was sent beside them, so it is a key Tiles does not
/// take (ADR-045), not a card that is no object.
///
/// # Errors
///
/// An [`IntentError`] naming the first key that breaks a rule.
pub fn parse_beside(json: &str) -> Result<Request, IntentError> {
    read_request(json, false)
}

/// [`parse_request`] and [`parse_beside`]: `as_sent` says whether `json` is
/// the card as the model sent it.
fn read_request(json: &str, as_sent: bool) -> Result<Request, IntentError> {
    if json.len() > MAX_PAYLOAD_BYTES {
        return Err(IntentError::new(
            ARGUMENTS,
            format!(
                "{} bytes is over the {MAX_PAYLOAD_BYTES} byte limit",
                json.len()
            ),
            "send fewer rows or aggregate them first",
        ));
    }
    // Text that is no JSON is refused in the JSON reader's words, which name
    // a line and a column and no type of this crate.
    let mut value: Value = serde_json::from_str(json).map_err(|e| {
        IntentError::new(
            ARGUMENTS,
            format!("not a valid chart: {e}"),
            shape::SEND_KEYS,
        )
    })?;
    rows::card(&value, as_sent)?;
    let mut notes = Vec::new();
    let mut listed = None;
    let left_out = loosen(&mut value, &mut notes, &mut listed);
    // A refusal names the keys Tiles left out, since the model may have put
    // a key it needs under one of them.
    let naming = |mut e: IntentError| {
        if !left_out.is_empty() {
            e.problem = one_line(&format!(
                "{}, and Tiles left out the keys it does not take: {}",
                e.problem,
                left_out.join(", ")
            ));
        }
        e
    };
    rows::check(&value).map_err(naming)?;
    shape::check(&value).map_err(naming)?;
    // The checks above refuse every shape serde would, each by its key
    // (ADR-207); serde's own words name a type of this crate and repeat a
    // value, so none of them is passed on.
    let raw: RawIntent = serde_json::from_value(value)
        .map_err(|_| naming(IntentError::new(ARGUMENTS, NOT_A_CHART, shape::SEND_KEYS)))?;
    let mut request = validate(raw, notes, listed).map_err(naming)?;
    if let Some(listed) = &mut request.listed {
        listed.refused = listed.refused.take().map(naming);
    }
    Ok(request)
}

/// The key a refusal names when it is about the whole call rather than
/// one key in it.
pub const ARGUMENTS: &str = "arguments";

/// What is wrong with a card that passes every check of its shape and that
/// serde still cannot read. No call is known to reach it.
const NOT_A_CHART: &str = "not a valid chart";

/// The note a card carries when its `data.file` was text and Tiles read
/// that text as the file's path (ADR-207).
pub const BARE_PATH: &str =
    "Tiles read the text under data.file as data.file.path; send the path under data.file.path.";

/// The note a call carries when its keys came nested under one `intent`
/// key and Tiles read them as the call's own (ADR-045).
pub const UNNESTED: &str = "Tiles read the keys under intent as the call's own; send them at the top level, not under intent.";

/// Lifts a call sent as exactly one `intent` key holding an object to that
/// object, and says whether it did. A model that read the tool's text as a
/// "chart intent" nested its keys under `intent` (ADR-045). [`parse_request`]
/// does not lift; the MCP server lifts each card before reading it. Pi's
/// extension lifts by the same rule before it asks about a fetch, and
/// `fixtures/intent/unnest.json` holds the two to one list (ADR-128).
pub fn unnest(value: &mut Value) -> bool {
    let Value::Object(o) = value else {
        return false;
    };
    if o.len() != 1 || !o.get("intent").is_some_and(Value::is_object) {
        return false;
    }
    if let Some(inner) = o.remove("intent") {
        *value = inner;
    }
    true
}

/// The keys an intent takes.
const KEYS: [&str; 19] = [
    "v",
    "form",
    "title",
    "subtitle",
    "claim",
    "fields",
    "highlight",
    "unit",
    "line_unit",
    "scale",
    "note",
    "axis",
    "total",
    "today",
    "target",
    "step",
    "quadrants",
    "against",
    "data",
];

/// Reads what a model meant where nothing it sent can make a number wrong,
/// noting each change: keys Tiles does not know are left out, any version
/// is read as 1, a claim kind or tone is read in lower case and a missing
/// or unknown one takes the default, claim keys Tiles does not know are
/// left out, a unit spelled as a symbol or a word is read as that unit and
/// an unknown one is left out, a scale or a row to set a change against
/// spelled in other words is read as it and an unknown one is left out,
/// text under `data.file` is the file's path (ADR-207), highlight text
/// holding a JSON list of names and numbers is that list (the trimmed text
/// is put in `read`, since the rows may show it is a category's own label),
/// and any other lone highlight value is a list of one.
/// Returns the keys it left out, as the note names them.
fn loosen(value: &mut Value, notes: &mut Vec<String>, read: &mut Option<String>) -> Vec<String> {
    let Value::Object(o) = value else {
        return Vec::new();
    };
    let unknown: Vec<String> = o
        .keys()
        .filter(|k| !KEYS.contains(&k.as_str()))
        .cloned()
        .collect();
    let names: Vec<String> = unknown.iter().map(|k| clip(k)).collect();
    if !unknown.is_empty() {
        for k in &unknown {
            o.remove(k);
        }
        notes.push(format!(
            "Tiles left out the keys it does not take: {}.",
            names.join(", ")
        ));
    }
    // The version has been checked here and is not kept.
    match o.remove("v") {
        None | Some(Value::Null) => {}
        Some(v) if v.as_u64() == Some(u64::from(SCHEMA_VERSION)) => {}
        Some(_) => notes.push(format!("Tiles read v as {SCHEMA_VERSION}.")),
    }
    let mut claim = match o.remove("claim") {
        Some(Value::Object(c)) => c,
        _ => serde_json::Map::new(),
    };
    for (key, names, default) in [
        (
            "kind",
            ClaimKind::ALL.map(ClaimKind::name).to_vec(),
            "compare",
        ),
        ("tone", vec!["good", "bad", "neutral"], "neutral"),
    ] {
        let sent = claim.get(key).and_then(Value::as_str).map(str::to_string);
        let given = sent.as_deref().map(|s| s.trim().to_lowercase());
        let known = given.as_deref().filter(|g| names.contains(g));
        if let Some(k) = known {
            if sent.as_deref() != Some(k) {
                notes.push(format!("Tiles read claim.{key} as {k}."));
            }
            claim.insert(key.into(), k.into());
        } else {
            claim.insert(key.into(), default.into());
            notes.push(format!("Tiles read claim.{key} as {default}."));
        }
    }
    let extra: Vec<String> = claim
        .keys()
        .filter(|k| *k != "kind" && *k != "tone")
        .map(|k| clip(k))
        .collect();
    if !extra.is_empty() {
        claim.retain(|k, _| k == "kind" || k == "tone");
        notes.push(format!(
            "Tiles left out the claim keys it does not take: {}.",
            extra.join(", ")
        ));
    }
    o.insert("claim".into(), Value::Object(claim));
    // Text under data.file can only be the file's path (ADR-207).
    if let Some(file) = o.get_mut("data").and_then(|data| data.get_mut("file"))
        && file.is_string()
    {
        *file = serde_json::json!({ "path": file.take() });
        notes.push(BARE_PATH.into());
    }
    loosen_unit(o, "unit", notes);
    loosen_unit(o, "line_unit", notes);
    loosen_scale(o, notes);
    loosen_against(o, notes);
    match o.get("highlight").cloned() {
        Some(Value::Null) => {
            o.remove("highlight");
        }
        Some(single @ (Value::String(_) | Value::Number(_))) => {
            // A schema that lets highlight be text gets `"[\"W3\"]"` from
            // some models: the list it holds is what they meant.
            if let Some(list) = single.as_str().and_then(listed) {
                *read = single.as_str().map(|s| s.trim().to_string());
                o.insert("highlight".into(), Value::Array(list));
                notes.push(LISTED.into());
            } else {
                o.insert("highlight".into(), Value::Array(vec![single]));
                notes.push(ONE.into());
            }
        }
        _ => {}
    }
    names
}

/// The values of `text` when it is a JSON list of names and numbers only.
fn listed(text: &str) -> Option<Vec<Value>> {
    match serde_json::from_str(text) {
        Ok(Value::Array(list)) if list.iter().all(|v| v.is_string() || v.is_number()) => Some(list),
        _ => None,
    }
}

/// [`loosen`] for a unit key (`unit` or `line_unit`): a symbol or a word is
/// read as that unit, and an unknown one, or one that is not text, is left
/// out.
fn loosen_unit(o: &mut serde_json::Map<String, Value>, key: &str, notes: &mut Vec<String>) {
    let line = if key == "unit" { "" } else { "line's " };
    match o.get(key).cloned() {
        None | Some(Value::Null) => {}
        Some(Value::String(u)) => {
            let shown = clip(&one_line(&u));
            let read = match u.trim().to_lowercase().as_str() {
                "" | "count" | "number" | "none" => {
                    notes.push(format!("Tiles read {key} \"{shown}\" as no unit."));
                    None
                }
                "%" | "percent" | "percentage" | "pct" | "pp" | "points" => Some("percent"),
                "$" | "usd" | "dollar" | "dollars" | "us$" => Some("usd"),
                "€" | "eur" | "euro" | "euros" => Some("eur"),
                "£" | "gbp" | "pound" | "pounds" => Some("gbp"),
                "ms" | "msec" | "millisecond" | "milliseconds" => Some("ms"),
                "s" | "sec" | "secs" | "second" | "seconds" => Some("s"),
                "byte" | "bytes" => Some("bytes"),
                _ => {
                    let names: Vec<&str> = Unit::ALL.iter().map(|u| u.name()).collect();
                    notes.push(format!(
                        "Tiles drew the {line}values without a unit, since \"{shown}\" is not \
                         one it writes ({}).",
                        names.join(", ")
                    ));
                    None
                }
            };
            if let Some(name) = read.filter(|name| *name != u) {
                notes.push(format!("Tiles read {key} \"{shown}\" as {name}."));
            }
            match read {
                Some(name) => o.insert(key.into(), name.into()),
                None => o.remove(key),
            };
        }
        Some(_) => {
            o.remove(key);
            notes.push(format!(
                "Tiles drew the {line}values without a unit, since {key} was not text."
            ));
        }
    }
}

/// [`loosen`] for `scale`: a word for a log scale is one, a word for an
/// even scale is none, and any other value is left out, each noted.
fn loosen_scale(o: &mut serde_json::Map<String, Value>, notes: &mut Vec<String>) {
    match o.get("scale").cloned() {
        None | Some(Value::Null) => {}
        Some(Value::String(sent)) => {
            let shown = clip(&one_line(&sent));
            let read = match sent.trim().to_lowercase().as_str() {
                "log" => Some("log"),
                "log10" | "logarithmic" | "log scale" | "logscale" => {
                    notes.push(format!("Tiles read scale \"{shown}\" as log."));
                    Some("log")
                }
                "" | "linear" | "lin" | "none" => {
                    notes.push(format!("Tiles read scale \"{shown}\" as an even scale."));
                    None
                }
                _ => {
                    notes.push(format!(
                        "Tiles drew an even scale, since \"{shown}\" is not one it draws (log)."
                    ));
                    None
                }
            };
            match read {
                Some(name) => o.insert("scale".into(), name.into()),
                None => o.remove("scale"),
            };
        }
        Some(_) => {
            o.remove("scale");
            notes.push("Tiles drew an even scale, since scale was not text.".into());
        }
    }
}

/// [`loosen`] for `against`: a word for the first row is that row, a word
/// for the row before the last is none, and any other value is left out,
/// each noted (ADR-223).
fn loosen_against(o: &mut serde_json::Map<String, Value>, notes: &mut Vec<String>) {
    match o.get("against").cloned() {
        None | Some(Value::Null) => {}
        Some(Value::String(sent)) => {
            let shown = clip(&one_line(&sent));
            let read = match sent.trim().to_lowercase().as_str() {
                "first" => Some("first"),
                "first row" | "the first row" | "start" => {
                    notes.push(format!("Tiles read against \"{shown}\" as first."));
                    Some("first")
                }
                "" | "previous" | "previous row" | "the previous row" | "prev" | "none" => {
                    notes.push(format!(
                        "Tiles read against \"{shown}\" as the row before the last."
                    ));
                    None
                }
                _ => {
                    notes.push(format!(
                        "Tiles set the change against the row before the last, since \
                         \"{shown}\" is not a row it takes (first)."
                    ));
                    None
                }
            };
            match read {
                Some(name) => o.insert("against".into(), name.into()),
                None => o.remove("against"),
            };
        }
        Some(_) => {
            o.remove("against");
            notes.push(
                "Tiles set the change against the row before the last, since against was not \
                 text."
                    .into(),
            );
        }
    }
}

/// Text a model wrote for the card, trimmed and cut at a word with an
/// ellipsis past `max` characters, the cut noted. Control and bidi
/// characters are still refused (ADR-009): they never come from a model
/// writing a chart, only from hostile data.
fn mend_text(
    key: &str,
    s: &str,
    max: usize,
    notes: &mut Vec<String>,
) -> Result<String, IntentError> {
    text(key, s, usize::MAX)?;
    let mut out = text::drawable_noted(key, s, notes);
    if out.chars().count() > max {
        let cut: String = out.chars().take(max.saturating_sub(1)).collect();
        let cut = match cut.rfind(' ') {
            Some(at) if at > cut.len() / 2 => cut[..at].trim_end().to_string(),
            _ => cut,
        };
        out = format!("{cut}…");
        notes.push(format!("Tiles cut {key} to {max} characters."));
    }
    Ok(out)
}

/// A note, trimmed; blank is none. It sits beside a highlighted mark, so
/// [`validate`] leaves it out when no highlight value is kept (ADR-012).
fn note(note: Option<&str>, notes: &mut Vec<String>) -> Result<Option<String>, IntentError> {
    let Some(n) = note.map(str::trim).filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    let n = mend_text("note", n, MAX_NOTE_CHARS, notes)?;
    Ok(Some(n).filter(|n| !n.is_empty()))
}

/// Joins `names` in plain prose: `a`, `a and b`, `a, b and c`.
fn join_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// Picks `base` if no column in `taken` uses it, else `base_1`, `base_2`, ...
fn fresh_name(taken: &[String], base: &str) -> String {
    if !taken.iter().any(|c| c == base) {
        return base.to_string();
    }
    let mut n = 1usize;
    loop {
        let candidate = format!("{base}_{n}");
        if !taken.iter().any(|c| c == &candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Reshapes wide rows whose measures sit in `y_columns` into long rows with
/// a collision-free series column holding each measure's name and a value
/// column holding its cell, preserving every other column on each row.
fn unpivot(table: &Table, y_columns: &[String]) -> (Table, String, String) {
    let y_indices: Vec<(usize, &String)> = y_columns
        .iter()
        .filter_map(|col| Some((table.index(col)?, col)))
        .collect();
    let keep: Vec<usize> = (0..table.columns.len())
        .filter(|c| !y_indices.iter().any(|(yc, _)| yc == c))
        .collect();
    let mut taken = table.columns.clone();
    let series_col = fresh_name(&taken, "measure");
    taken.push(series_col.clone());
    let value_col = fresh_name(&taken, "value");
    let mut columns: Vec<String> = keep.iter().map(|&c| table.columns[c].clone()).collect();
    columns.push(series_col.clone());
    columns.push(value_col.clone());
    let mut rows = Vec::with_capacity(table.rows.len().saturating_mul(y_indices.len()));
    for row in &table.rows {
        for &(m_idx, m_name) in &y_indices {
            let mut out = Vec::with_capacity(columns.len());
            for &k in &keep {
                out.push(row[k].clone());
            }
            out.push(Cell::Text(m_name.clone()));
            out.push(row[m_idx].clone());
            rows.push(out);
        }
    }
    (Table { columns, rows }, series_col, value_col)
}

/// Resolves `column`, named at `key`, to a column of `table`: as named, or
/// one named with other capitals or spaces, which is that column, with a
/// note; else refuses with the columns there are.
fn resolve_column(
    table: &Table,
    origin: &str,
    key: &str,
    column: &mut String,
    notes: &mut Vec<String>,
) -> Result<(), IntentError> {
    if table.index(column).is_some() {
        return Ok(());
    }
    let fold = |s: &str| s.trim().to_lowercase();
    match table.columns.iter().find(|c| fold(c) == fold(column)) {
        Some(found) => {
            notes.push(format!(
                "Tiles read {key} \"{}\" as the column \"{}\".",
                clip(column),
                clip(found)
            ));
            found.clone_into(column);
            Ok(())
        }
        None => Err(IntentError::new(
            key,
            format!("column \"{}\" is not in {origin}", clip(column)),
            format!("use one of: {}", table.columns.join(", ")),
        )),
    }
}

/// The columns a role of [`LIST_ROLES`] names, one name or a list of at
/// most `most` (ADR-168).
fn list_columns(role: &str, most: usize, value: FieldValue) -> Result<Vec<String>, IntentError> {
    let key = format!("fields.{role}");
    let list = match value {
        FieldValue::One(column) => vec![column],
        FieldValue::Many(list) => list,
    };
    if list.is_empty() {
        return Err(IntentError::new(
            key,
            "is empty; name at least one column",
            format!("list the columns in the order the table shows them, or drop fields.{role}"),
        ));
    }
    if list.len() > most {
        return Err(IntentError::new(
            key,
            format!(
                "lists {} columns, more than a table shows ({most})",
                list.len()
            ),
            format!("keep at most {most} columns in fields.{role}"),
        ));
    }
    for (i, col) in list.iter().enumerate() {
        let at = format!("fields.{role}[{i}]");
        text(&at, col, MAX_TEXT_CHARS)?;
        if col.trim().is_empty() {
            return Err(IntentError::new(
                at,
                "is empty",
                format!("name a column in fields.{role}"),
            ));
        }
    }
    Ok(list)
}

/// The columns each role names: single-column `fields`, the multi-measure
/// `y_columns` when `fields.y` lists several, and the [`LIST_ROLES`]
/// lists.
type Fields = (
    BTreeMap<String, String>,
    Vec<String>,
    BTreeMap<String, Vec<String>>,
);

/// Checks `raw` field mappings into single-column `fields` plus optional
/// multi-measure `y_columns` and the [`LIST_ROLES`] lists.
fn parse_fields(raw: BTreeMap<String, FieldValue>) -> Result<Fields, IntentError> {
    let mut fields = BTreeMap::new();
    let mut y_columns = Vec::new();
    let mut lists = BTreeMap::new();
    for (role, value) in raw {
        let role_key = format!("fields.{}", clip(&role));
        text(&role_key, &role, MAX_TEXT_CHARS)?;
        if let Some(&(_, most)) = LIST_ROLES.iter().find(|(r, _)| *r == role) {
            let list = list_columns(&role, most, value)?;
            lists.insert(role, list);
            continue;
        }
        match value {
            FieldValue::One(column) => {
                text(&role_key, &column, MAX_TEXT_CHARS)?;
                fields.insert(role, column);
            }
            FieldValue::Many(list) => {
                if role != "y" {
                    return Err(IntentError::new(
                        role_key,
                        "takes one column name, not a list",
                        "send a single column name; only fields.y, fields.columns and fields.trend take a list",
                    ));
                }
                if list.is_empty() {
                    return Err(IntentError::new(
                        "fields.y",
                        "is empty; name at least one column",
                        "send a column name or a list of measure columns",
                    ));
                }
                if list.len() > MAX_Y_MEASURES {
                    return Err(IntentError::new(
                        "fields.y",
                        format!(
                            "lists {} measure columns, more than any form draws ({MAX_Y_MEASURES})",
                            list.len()
                        ),
                        format!(
                            "keep at most {MEASURES_TOLD_APART} measure columns in the list, or \
                             up to {MAX_Y_MEASURES} on small-multiples"
                        ),
                    ));
                }
                for (i, col) in list.iter().enumerate() {
                    let key = format!("fields.y[{i}]");
                    text(&key, col, MAX_TEXT_CHARS)?;
                    if col.trim().is_empty() {
                        return Err(IntentError::new(
                            key,
                            "is empty",
                            "name a measure column in fields.y",
                        ));
                    }
                }
                if list.len() == 1 {
                    if let Some(only) = list.into_iter().next() {
                        fields.insert(role, only);
                    }
                } else {
                    y_columns = list;
                }
            }
        }
    }
    if !y_columns.is_empty() && fields.contains_key("series") {
        return Err(IntentError::new(
            "fields.y",
            "cannot list several columns while fields.series is also set",
            "omit fields.series when listing measure columns in fields.y, or name one column in fields.y",
        ));
    }
    Ok((fields, y_columns, lists))
}

/// What `total` says of a waterfall's last row: a name or a number names
/// the closing total row, as a highlight value names a category, and
/// `false` says every row is a step (ADR-135).
fn total(raw: Option<&Value>) -> Result<Option<Total>, IntentError> {
    let row = match raw {
        Some(Value::String(t)) => {
            let t = t.trim();
            text("total", t, MAX_TEXT_CHARS)?;
            Some(t.to_string()).filter(|t| !t.is_empty())
        }
        Some(Value::Number(n)) => n.as_f64().filter(|f| f.is_finite()).map(number_label),
        Some(Value::Bool(false)) => return Ok(Some(Total::Steps)),
        Some(Value::Null) | None => None,
        Some(_) => {
            return Err(IntentError::new(
                "total",
                "is neither a name, a number nor false",
                "name the closing total row's x value, write false when every row is a step, \
                 or drop total",
            ));
        }
    };
    Ok(row.map(Total::Row))
}

/// Whether `n` is a number a card can draw: finite and within
/// [`MAX_MAGNITUDE`].
fn in_reach(n: f64) -> bool {
    n.is_finite() && n.abs() <= MAX_MAGNITUDE
}

/// Where `today` falls on a timeline: a number, text that spells one as
/// written, as a cell's is read, or other text, such as an ISO date, which
/// the engine reads on the scale of the timeline's start and end.
fn today(raw: Option<&Value>) -> Result<Option<Cell>, IntentError> {
    let refused = || {
        IntentError::new(
            "today",
            "is neither a number a card can draw nor a date",
            "send today as a number or an ISO date such as 2026-12-22, as start and end are \
             sent, or drop today",
        )
    };
    match raw {
        Some(Value::Number(n)) => n
            .as_f64()
            .filter(|f| in_reach(*f))
            .map(|f| Some(Cell::Number(f)))
            .ok_or_else(refused),
        Some(Value::String(t)) if t.trim().is_empty() => Ok(None),
        Some(Value::String(t)) => {
            let t = t.trim();
            text("today", t, MAX_TEXT_CHARS)?;
            match t.parse::<f64>() {
                Ok(f) if in_reach(f) => Ok(Some(Cell::Number(f))),
                Ok(_) => Err(refused()),
                Err(_) => Ok(Some(Cell::Text(t.to_string()))),
            }
        }
        Some(Value::Null) | None => Ok(None),
        Some(_) => Err(refused()),
    }
}

/// What `target` asks for: a number is the rule's value, and an object
/// gives the value and a short label; text holding only a number is read
/// as that number, with a note (ADR-165).
fn target(raw: Option<&Value>, notes: &mut Vec<String>) -> Result<Option<Target>, IntentError> {
    let fix = "send a number, such as 300, or {\"value\": 300, \"label\": \"SLO\"}, or drop target";
    let number = |key: &str, v: &Value, notes: &mut Vec<String>| -> Result<f64, IntentError> {
        let n = match v {
            Value::Number(n) => n.as_f64(),
            Value::String(t) => {
                let read = t.trim().parse::<f64>().ok();
                if read.is_some() {
                    notes.push(format!("Tiles read {key} \"{}\" as a number.", clip(t)));
                }
                read
            }
            _ => None,
        };
        match n.filter(|n| n.is_finite()) {
            Some(n) if n.abs() <= MAX_MAGNITUDE => Ok(n),
            Some(_) => Err(IntentError::new(
                key,
                format!("is beyond {MAX_MAGNITUDE:e} in size"),
                "send the target in the measure's own terms",
            )),
            None => Err(IntentError::new(key, "is not a number", fix)),
        }
    };
    let (value, label) = match raw {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Object(o)) => {
            if let Some(extra) = o.keys().find(|k| *k != "value" && *k != "label") {
                return Err(IntentError::new(
                    "target",
                    format!("has a key {} Tiles does not take", clip(extra)),
                    fix,
                ));
            }
            let Some(v) = o.get("value") else {
                return Err(IntentError::new("target.value", "is missing", fix));
            };
            let value = number("target.value", v, notes)?;
            let label = match o.get("label") {
                None | Some(Value::Null) => None,
                Some(Value::String(l)) => Some(mend_text(
                    "target.label",
                    l.trim(),
                    MAX_TARGET_LABEL_CHARS,
                    notes,
                )?),
                Some(_) => {
                    return Err(IntentError::new(
                        "target.label",
                        "is not text",
                        "send a few words, such as \"SLO\", or drop the label",
                    ));
                }
            };
            (value, label.filter(|l| !l.is_empty()))
        }
        Some(v) => (number("target", v, notes)?, None),
    };
    Ok(Some(Target { value, label }))
}

/// Whether `step` asks for steps: true or false, with text holding either
/// read as it, with a note (ADR-165).
fn step(raw: Option<&Value>, notes: &mut Vec<String>) -> Result<bool, IntentError> {
    match raw {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(Value::String(t)) if matches!(t.trim(), "true" | "false") => {
            notes.push(format!("Tiles read step \"{}\" as {}.", clip(t), t.trim()));
            Ok(t.trim() == "true")
        }
        Some(_) => Err(IntentError::new(
            "step",
            "is neither true nor false",
            "send true to hold each value until the next, or drop step",
        )),
    }
}

/// What `quadrants` says: the x and y values its two rules stand at, each
/// a number within [`MAX_MAGNITUDE`], and the name of each quarter in
/// [`QUARTERS`] it names, cut to [`MAX_QUARTER_CHARS`] (ADR-177).
fn quadrants(
    raw: Option<&Value>,
    notes: &mut Vec<String>,
) -> Result<Option<Quadrants>, IntentError> {
    let o = match raw {
        Some(Value::Object(o)) => o,
        Some(Value::Null) | None => return Ok(None),
        Some(_) => {
            return Err(IntentError::new(
                "quadrants",
                "is not an object",
                "send {\"x\": <number>, \"y\": <number>} with any of top_left, top_right, \
                 bottom_left and bottom_right naming a quarter, or drop quadrants",
            ));
        }
    };
    if let Some(key) = o
        .keys()
        .find(|k| !matches!(k.as_str(), "x" | "y") && !QUARTERS.contains(&k.as_str()))
    {
        return Err(IntentError::new(
            format!("quadrants.{}", clip(key)),
            "is not a key of quadrants",
            "use x, y, top_left, top_right, bottom_left and bottom_right",
        ));
    }
    let at = |axis: &str| -> Result<f64, IntentError> {
        let key = format!("quadrants.{axis}");
        match o.get(axis) {
            None | Some(Value::Null) => Err(IntentError::new(
                key,
                "is missing",
                format!("give the {axis} value the rule that cuts the plot stands at"),
            )),
            Some(Value::Number(n)) => match n.as_f64() {
                Some(v) if v.is_finite() && v.abs() <= MAX_MAGNITUDE => Ok(v),
                _ => Err(IntentError::new(
                    key,
                    format!("is larger than {MAX_MAGNITUDE:e}"),
                    "give a value within the data's range",
                )),
            },
            Some(_) => Err(IntentError::new(
                key,
                "is not a number",
                "send the value as a plain number, with no separators, symbols or units",
            )),
        }
    };
    let (x, y) = (at("x")?, at("y")?);
    let mut names: [String; 4] = Default::default();
    for (name, key) in names.iter_mut().zip(QUARTERS) {
        let at = format!("quadrants.{key}");
        match o.get(key) {
            None | Some(Value::Null) => {}
            Some(Value::String(s)) => {
                *name = mend_text(&at, s, MAX_QUARTER_CHARS, notes)?;
            }
            Some(_) => {
                return Err(IntentError::new(
                    at,
                    "is not text",
                    "name the quarter in a few words, or leave the key out",
                ));
            }
        }
    }
    Ok(Some(Quadrants { x, y, names }))
}

/// `listed` is the lone highlight text [`loosen`] read as a list, if it
/// read one: its note is kept, and a value of it Tiles refuses is held,
/// until the rows show whether the text names a category.
fn validate(
    raw: RawIntent,
    mut notes: Vec<String>,
    listed: Option<String>,
) -> Result<Request, IntentError> {
    text("form", &raw.form, MAX_TEXT_CHARS)?;
    let mut title = mend_text("title", &raw.title, MAX_TITLE_CHARS, &mut notes)?;
    if title.is_empty() {
        title = raw
            .fields
            .get("y")
            .map(|y| {
                let raw_name = match y {
                    FieldValue::One(col) => text::drawable(col),
                    FieldValue::Many(cols) => {
                        let names: Vec<String> = cols
                            .iter()
                            .map(|c| text::drawable(c))
                            .filter(|s| !s.is_empty())
                            .collect();
                        join_list(&names)
                    }
                };
                raw_name.chars().take(MAX_TITLE_CHARS).collect::<String>()
            })
            .filter(|t| !t.is_empty() && text::first_refused(t).is_none())
            .unwrap_or_else(|| raw.form.clone());
        notes.push(format!(
            "The call had no title, so Tiles titled the card \"{}\".",
            clip(&title)
        ));
    }
    let subtitle = match raw.subtitle.as_deref() {
        Some(s) => Some(mend_text("subtitle", s, MAX_SUBTITLE_CHARS, &mut notes)?),
        None => None,
    }
    .filter(|s| !s.is_empty());
    let note = note(raw.note.as_deref(), &mut notes)?;
    let axis = match raw.axis.as_deref() {
        Some(a) => Some(mend_text("axis", a, MAX_AXIS_CHARS, &mut notes)?),
        None => None,
    }
    .filter(|a| !a.is_empty());
    let total = total(raw.total.as_ref())?;
    let today = today(raw.today.as_ref())?;
    let target = target(raw.target.as_ref(), &mut notes)?;
    let step = step(raw.step.as_ref(), &mut notes)?;
    let quadrants = quadrants(raw.quadrants.as_ref(), &mut notes)?;
    let (fields, y_columns, lists) = parse_fields(raw.fields)?;
    let checked = match &raw.data {
        source::DataSource::Omni(omni) => omni.validate(),
        source::DataSource::Warehouse(warehouse) => warehouse.validate(),
        source::DataSource::File(file) => file.validate().map(|_| ()),
        source::DataSource::Rows(_) => Ok(()),
    };
    checked.map_err(|e| IntentError::new(e.key(), e.problem(), e.fix()))?;
    let start = notes.len();
    let (highlight, refused) = match highlight_values(&raw.highlight, &mut notes) {
        Ok(highlight) => (highlight, None),
        Err(e) if listed.is_some() => (Vec::new(), Some(e)),
        Err(e) => return Err(e),
    };
    // The note follows the highlight values kept, not those sent: blank,
    // too long or not a name, a value left out carries no note. A text read
    // as a list settles its note once the rows are known.
    let note = match note {
        Some(_) if highlight.is_empty() && listed.is_none() => {
            notes.push(NO_MARK.into());
            None
        }
        note => note,
    };
    let listed = listed.map(|text| Listed {
        text,
        read: highlight.clone(),
        notes: notes[start..].to_vec(),
        refused,
    });
    Ok(Request {
        form: raw.form,
        title,
        subtitle,
        claim: raw.claim,
        fields,
        y_columns,
        lists,
        highlight,
        unit: raw.unit,
        line_unit: raw.line_unit,
        scale: raw.scale,
        note,
        axis,
        total,
        today,
        target,
        step,
        quadrants,
        against: raw.against,
        data: raw.data,
        notes,
        listed,
    })
}

/// The highlight values as category labels, noting those kept out: past
/// the first [`MAX_HIGHLIGHT`], blank, too long or not a name or a number.
fn highlight_values(values: &[Value], notes: &mut Vec<String>) -> Result<Vec<String>, IntentError> {
    if values.len() > MAX_HIGHLIGHT {
        notes.push(format!(
            "Tiles kept the first {MAX_HIGHLIGHT} highlight values of {}.",
            values.len()
        ));
    }
    let mut highlight = Vec::with_capacity(values.len().min(MAX_HIGHLIGHT));
    let mut dropped = 0;
    for (i, v) in values.iter().take(MAX_HIGHLIGHT).enumerate() {
        match v {
            Value::String(s) => {
                text(&format!("highlight[{i}]"), s, usize::MAX)?;
                let s = s.trim();
                if s.is_empty() || s.chars().count() > MAX_TEXT_CHARS {
                    dropped += 1;
                } else {
                    highlight.push(s.to_string());
                }
            }
            Value::Number(n) => match n.as_f64() {
                Some(f) if f.is_finite() => highlight.push(number_label(f)),
                _ => dropped += 1,
            },
            _ => dropped += 1,
        }
    }
    if dropped > 0 {
        notes.push(left_out(dropped));
    }
    Ok(highlight)
}

fn table(rows: Vec<serde_json::Map<String, Value>>) -> Result<Table, IntentError> {
    let mut columns: Vec<String> = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for name in row.keys() {
            if !columns.iter().any(|c| c == name) {
                text(&format!("data.rows[{r}]"), name, MAX_TEXT_CHARS)?;
                if name.is_empty() {
                    return Err(IntentError::new(
                        format!("data.rows[{r}]"),
                        "has an empty column name",
                        "name every column",
                    ));
                }
                if columns.len() == MAX_COLUMNS {
                    return Err(IntentError::new(
                        format!("data.rows[{r}]"),
                        format!("more than {MAX_COLUMNS} columns"),
                        "send only the columns the chart uses",
                    ));
                }
                columns.push(name.clone());
            }
        }
    }
    let mut out = Vec::with_capacity(rows.len());
    for (r, row) in rows.into_iter().enumerate() {
        let mut cells = vec![Cell::Null; columns.len()];
        for (name, value) in row {
            let key = format!("data.rows[{r}].{}", clip(&name));
            let c = columns.iter().position(|c| *c == name).unwrap_or(0);
            cells[c] = match value {
                Value::Null => Cell::Null,
                Value::Number(n) => match n.as_f64() {
                    Some(f) if f.is_finite() => Cell::Number(f),
                    _ => {
                        return Err(IntentError::new(
                            key,
                            "is not a finite number",
                            "send finite numbers only",
                        ));
                    }
                },
                Value::String(s) => {
                    text(&key, &s, MAX_TEXT_CHARS)?;
                    Cell::Text(s)
                }
                Value::Bool(_) => {
                    return Err(IntentError::new(
                        key,
                        "is true or false",
                        "send a number or text",
                    ));
                }
                Value::Array(_) | Value::Object(_) => {
                    return Err(IntentError::new(
                        key,
                        "is a nested value",
                        "flatten each row to plain numbers and text",
                    ));
                }
            };
        }
        out.push(cells);
    }
    Ok(Table { columns, rows: out })
}

/// Refuses a number cell larger than [`MAX_MAGNITUDE`], naming its row and
/// column, so no stack, running total or label overflows (ADR-003: no silent
/// wrong chart). Fetched rows are named by their source's key, `fetched`.
fn magnitudes(table: &Table, fetched: Option<&str>) -> Result<(), IntentError> {
    for (r, row) in table.rows.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            let Cell::Number(n) = cell else { continue };
            if n.abs() <= MAX_MAGNITUDE {
                continue;
            }
            return Err(too_large(&table.columns[c], r, fetched));
        }
    }
    Ok(())
}

/// The refusal for a number larger than [`MAX_MAGNITUDE`] in `column` of
/// row `r`, named by the row and column, or by `fetched`, the key of the
/// source fetched rows came from.
#[must_use]
pub fn too_large(column: &str, r: usize, fetched: Option<&str>) -> IntentError {
    let column = clip(column);
    let key = fetched.map_or_else(|| format!("data.rows[{r}].{column}"), str::to_string);
    IntentError::new(
        key,
        format!("{column} holds a number larger than 1e15 in row {r}"),
        "chart the values in a larger unit, such as millions",
    )
}

/// Refuses text that is too long or carries control, bidi or invisible
/// characters other than a joiner between two emoji
/// ([`text::first_refused`]).
fn text(key: &str, s: &str, max: usize) -> Result<(), IntentError> {
    let n = s.chars().count();
    if n > max {
        return Err(IntentError::new(
            key,
            format!("{n} characters is over the {max} character limit"),
            "shorten it",
        ));
    }
    if let Some(c) = text::first_refused(s) {
        return Err(IntentError::new(
            key,
            format!(
                "contains the {} character U+{:04X}",
                if c.is_control() {
                    "control"
                } else {
                    "invisible"
                },
                u32::from(c)
            ),
            "send plain text without control, escape, bidi or invisible characters",
        ));
    }
    Ok(())
}

/// C0 and C1 controls, DEL, and the characters that reorder or hide text:
/// [`text::is_unsafe_char`], the one list input and output share.
#[must_use]
pub fn forbidden(c: char) -> bool {
    text::is_unsafe_char(c)
}

/// Cleans text for a one-line message: forbidden characters become `?` and
/// the result is cut to 300 characters.
#[must_use]
pub fn one_line(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if forbidden(c) { '?' } else { c })
        .take(300)
        .collect();
    if s.chars().count() > 300 {
        out.push('…');
    }
    out
}

fn clip(s: &str) -> String {
    let short: String = s.chars().take(40).collect();
    if s.chars().count() > 40 {
        format!("{short}…")
    } else {
        short
    }
}

#[cfg(test)]
mod tests;
