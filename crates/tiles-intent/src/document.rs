//! A dashboard saved as a file (ADR-198): what `tiles pane --save` writes
//! and `tiles pane <file>` opens again.
//!
//! A document holds what the dashboard means, never what it fetched: its
//! kind and format version, a random id, the heading's title and note, and
//! its cards, each with a stable id, its intent and either the query that
//! fetches its rows (Omni or a warehouse) or the rows the call itself typed.
//! Rows fetched from Omni or a warehouse never reach it (ADR-027), and nor
//! do hosts, machine paths, keys or tokens: a card that reads a file
//! (ADR-170) names a path, so it cannot be saved. The cards stand in rows,
//! as a chart call lays them out, and the view keeps what was focused or
//! hidden only on cards whose rows were typed, since a label picked from
//! fetched rows is a fetched value. A title is a finding about the rows it
//! was written over (ADR-003), and the rows of a card with a query are
//! asked for again at every open, so the document keeps the day it was
//! first saved ([`Document::saved`]) and counts the titles that day dates
//! ([`Document::dated_titles`]).
//!
//! [`Document::read`] is strict, unlike the intent reader that loosens what
//! a model sent: it refuses an unknown kind, version or key at any level,
//! input over [`MAX_DOCUMENT_BYTES`] or nested deeper than [`MAX_DEPTH`], a
//! card that is no chart or whose intent the chart reader would change or
//! leave part of, and any text that holds a web address, a machine
//! path or what looks like a token. [`Document::from_call`] writes only what
//! [`Document::read`] takes back, and [`Document::to_call`] gives the chart
//! call the pane draws.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{IntentError, KEYS, MAX_SUBTITLE_CHARS, MAX_TITLE_CHARS, parse_request, text};

/// The `kind` every dashboard file names.
pub const KIND: &str = "tiles-dashboard";
/// The format version this build reads and writes.
pub const VERSION: u32 = 1;
/// Largest document read, in bytes: twice the largest chart call, since a
/// call's every card is written out with its rows, indented.
pub const MAX_DOCUMENT_BYTES: usize = 2 * crate::MAX_PAYLOAD_BYTES;
/// Deepest nesting of lists and objects a document may hold. A card's
/// typed rows sit six levels down.
pub const MAX_DEPTH: usize = 16;
/// Most cards a document holds, as a chart call (ADR-003).
pub const MAX_CARDS: usize = 8;
/// Most rows of cards, and most cards in one row, as a chart call.
pub const MAX_ROWS: usize = 4;
/// Most cards one row holds.
pub const MAX_ROW_CARDS: usize = 4;
/// Longest card id.
const MAX_CARD_ID_CHARS: usize = 32;
/// The document id's length: 128 random bits in lowercase hex.
const ID_CHARS: usize = 32;
/// The document's own keys.
const DOCUMENT_KEYS: [&str; 9] = [
    "kind", "version", "id", "saved", "title", "note", "cards", "layout", "view",
];
/// A card's keys.
const CARD_KEYS: [&str; 4] = ["id", "intent", "query", "rows"];
/// The view's keys.
const VIEW_KEYS: [&str; 2] = ["focus", "hidden"];
/// The focus's keys.
const FOCUS_KEYS: [&str; 3] = ["card", "column", "value"];
/// The fix every refusal of the document's shape gives.
const SHAPE_FIX: &str = "open a file Tiles saved with tiles pane --save";

/// A saved dashboard.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// Always [`KIND`].
    pub kind: String,
    /// Always [`VERSION`] in a document this build reads.
    pub version: u32,
    /// 32 lowercase hex digits, random, made when the dashboard was first
    /// saved and kept on every save after.
    pub id: String,
    /// The day the dashboard was first saved, as `YYYY-MM-DD` in UTC, kept
    /// on every save after: the day its titles were written. `None` in a
    /// document no save has dated yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved: Option<String>,
    /// The heading's title, when the dashboard has a heading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The heading's note under its title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The cards, in the order the layout reads them.
    pub cards: Vec<Card>,
    /// Rows of card ids, top to bottom, each left to right.
    pub layout: Vec<Vec<String>>,
    /// What was focused and hidden, on cards with typed rows only.
    #[serde(default, skip_serializing_if = "View::is_empty")]
    pub view: View,
}

/// One card of a saved dashboard: its intent without `data`, and either
/// its query or its typed rows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    /// Stable within the document: lowercase letters, digits and `-`.
    pub id: String,
    /// The intent's keys but `v` and `data`, as the call sent them.
    pub intent: Map<String, Value>,
    /// `{"omni": ...}` or `{"warehouse": ...}`: what fetches the rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<Map<String, Value>>,
    /// The rows the call typed, each an object keyed by column name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<Vec<Map<String, Value>>>,
}

/// What the dashboard showed picked when it was saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// The value a click focused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<Focus>,
    /// The series hidden through each card's legend, by card id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hidden: BTreeMap<String, Vec<String>>,
}

impl View {
    /// Whether nothing is picked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.focus.is_none() && self.hidden.is_empty()
    }
}

/// A focused value: the card it was clicked on, its column and its label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Focus {
    /// The card's id.
    pub card: String,
    /// The column's name.
    pub column: String,
    /// The label, as the card's rows hold it.
    pub value: String,
}

/// A view by card position, the layout read top to bottom and left to
/// right, as the pane keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlacedView {
    /// The focused card's position, column and label.
    pub focus: Option<(usize, String, String)>,
    /// The hidden series of each card by position.
    pub hidden: BTreeMap<usize, BTreeSet<String>>,
}

fn refused(key: impl AsRef<str>, problem: impl AsRef<str>, fix: impl AsRef<str>) -> IntentError {
    IntentError::new(key, problem, fix)
}

/// A key name for a refusal, cut short.
fn named(key: &str) -> String {
    let short: String = key.chars().take(40).collect();
    if key.chars().count() > 40 {
        format!("{short}…")
    } else {
        short
    }
}

/// The first key of `o` that is not in `allowed`, refused under `at`,
/// named only when [`leak`] finds nothing in it.
fn only(o: &Map<String, Value>, allowed: &[&str], at: &str, what: &str) -> Result<(), IntentError> {
    match o.keys().find(|k| !allowed.contains(&k.as_str())) {
        None => Ok(()),
        Some(k) if leak(k).is_some() => Err(refused(
            if at.is_empty() { crate::ARGUMENTS } else { at },
            format!("holds a key that is not a key of {what}"),
            SHAPE_FIX,
        )),
        Some(k) => {
            let key = if at.is_empty() {
                named(k)
            } else {
                format!("{at}.{}", named(k))
            };
            let fetched = matches!(k.as_str(), "fetched" | "origin" | "table" | "omni_rows");
            Err(refused(
                key,
                if fetched {
                    format!("is not a key of {what}: a dashboard file keeps no fetched rows")
                } else {
                    format!("is not a key of {what}")
                },
                SHAPE_FIX,
            ))
        }
    }
}

/// How deep `text` nests lists and objects, counted outside strings; stops
/// counting past `limit`.
fn depth(text: &str, limit: usize) -> usize {
    let (mut now, mut most, mut in_string, mut escaped) = (0usize, 0usize, false, false);
    for b in text.bytes() {
        if in_string {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' | b'{' => {
                now += 1;
                most = most.max(now);
                if most > limit {
                    return most;
                }
            }
            b']' | b'}' => now = now.saturating_sub(1),
            _ => {}
        }
    }
    most
}

/// What `s` holds that a dashboard file must not: a web address, a path on
/// a machine, or what looks like a key or token. The text itself is never
/// repeated in the refusal, since it may be a secret.
fn leak(s: &str) -> Option<&'static str> {
    if s.contains("://") {
        return Some("a web address");
    }
    let lower = s.to_ascii_lowercase();
    if lower.contains("omniapp.co") {
        return Some("a host name");
    }
    let path_starts = [
        "/users/",
        "/root/",
        "/private/",
        "/tmp/",
        "/var/",
        "/etc/",
        "~/",
        "~\\",
        "\\\\",
    ];
    let drive = {
        let b = s.as_bytes();
        b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
    };
    if drive
        || path_starts.iter().any(|p| lower.starts_with(p))
        || lower.contains("/users/")
        || holds_home(&lower)
    {
        return Some("a path on a machine");
    }
    if s.contains("-----BEGIN") {
        return Some("a key");
    }
    let mut words = s
        .split(|c: char| {
            !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '/' | '=' | '.'))
        })
        .filter(|w| !w.is_empty())
        .peekable();
    let bearer = lower.contains("bearer ");
    while let Some(word) = words.next() {
        if token_like(word) {
            return Some("what looks like a token or key");
        }
        if bearer
            && word.eq_ignore_ascii_case("bearer")
            && words.peek().is_some_and(|w| w.len() >= 16)
        {
            return Some("what looks like a token or key");
        }
    }
    None
}

/// Whether `lower` holds the path of a Linux home folder, anywhere in it.
/// The six bytes looked for are written here from the last to the first:
/// a release build's binary is refused if it holds that path as text
/// (ADR-022), since a builder's own folder would show in it that way, and a
/// nightly build carries this reader (ADR-197).
fn holds_home(lower: &str) -> bool {
    const FROM_ITS_END: &[u8] = b"/emoh/";
    lower
        .as_bytes()
        .windows(FROM_ITS_END.len())
        .any(|w| w.iter().rev().eq(FROM_ITS_END))
}

/// Whether one word looks like a secret: a known key or token prefix with
/// a long tail, a JSON web token, or a long run of letters and digits in
/// both cases, or of hex digits, as keys are written.
fn token_like(word: &str) -> bool {
    const PREFIXES: [&str; 16] = [
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "sk-",
        "sk_live_",
        "rk_live_",
        "AKIA",
        "ASIA",
        "AIza",
    ];
    if PREFIXES
        .iter()
        .any(|p| word.starts_with(p) && word.len() >= p.len() + 16)
    {
        return true;
    }
    if word.starts_with("eyJ") && word.matches('.').count() == 2 && word.len() >= 30 {
        return true;
    }
    // Field names such as `orders.created_at[month]` and dotted table names
    // are split here; one part of them is never this long.
    word.split('.').any(|part| {
        let digits = part.bytes().any(|b| b.is_ascii_digit());
        let upper = part.bytes().any(|b| b.is_ascii_uppercase());
        let lower = part.bytes().any(|b| b.is_ascii_lowercase());
        let hex = part.bytes().all(|b| b.is_ascii_hexdigit());
        (part.len() >= 32 && digits && upper && lower)
            || (part.len() >= 40 && hex && digits && (upper || lower))
    })
}

/// Every string in `v`, keys included, checked by [`leak`].
fn scan(v: &Value, at: &str) -> Result<(), IntentError> {
    let found = |s: &str| {
        leak(s).map(|what| {
            refused(
                at,
                format!("holds {what}, which a dashboard file never keeps"),
                "take it out of the chart and save again",
            )
        })
    };
    match v {
        Value::String(s) => found(s).map_or(Ok(()), Err),
        Value::Array(a) => a.iter().try_for_each(|v| scan(v, at)),
        Value::Object(o) => o.iter().try_for_each(|(k, v)| {
            if let Some(e) = found(k) {
                return Err(e);
            }
            scan(v, at)
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) => Ok(()),
    }
}

/// A heading text: trimmed, plain, within `max` characters.
fn heading_text(key: &str, s: &str, max: usize) -> Result<(), IntentError> {
    if s.trim() != s || s.is_empty() {
        return Err(refused(
            key,
            "is empty or starts or ends with a space",
            SHAPE_FIX,
        ));
    }
    if let Some(c) = text::first_refused(s) {
        return Err(refused(
            key,
            format!("contains the character U+{:04X}", u32::from(c)),
            "use plain text without control, escape, bidi or invisible characters",
        ));
    }
    let n = s.chars().count();
    if n > max {
        return Err(refused(
            key,
            format!("{n} characters is over the {max} character limit"),
            "shorten it",
        ));
    }
    Ok(())
}

/// Whether `day` is a day of the calendar written as `YYYY-MM-DD`.
#[must_use]
pub fn is_day(day: &str) -> bool {
    let b = day.as_bytes();
    let digits = |r: std::ops::Range<usize>| -> Option<u32> {
        b[r].iter().try_fold(0u32, |n, c| {
            c.is_ascii_digit().then(|| n * 10 + u32::from(c - b'0'))
        })
    };
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let (Some(year), Some(month), Some(d)) = (digits(0..4), digits(5..7), digits(8..10)) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}

/// The day `seconds` after the start of 1970 in UTC falls on, written as
/// `YYYY-MM-DD`: what [`Document::saved`] holds.
#[must_use]
pub fn day_of(seconds: u64) -> String {
    // Days to a civil date, after Howard Hinnant's `civil_from_days`.
    let z = seconds / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Whether `id` is a card id: 1 to 32 lowercase letters, digits or `-`,
/// starting with a letter or digit.
fn is_card_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_CARD_ID_CHARS
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether `id` is a document id: 32 lowercase hex digits.
#[must_use]
pub fn is_document_id(id: &str) -> bool {
    id.len() == ID_CHARS
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `name` is a column of `rows` or a value in one: what a focus or
/// a hidden series on a card with typed rows names.
fn in_rows(rows: &[Map<String, Value>], column: Option<&str>, name: &str) -> bool {
    rows.iter().any(|row| match column {
        Some(c) => row.get(c).is_some_and(|v| label_is(v, name)),
        None => row.contains_key(name) || row.values().any(|v| label_is(v, name)),
    })
}

fn label_is(v: &Value, name: &str) -> bool {
    match v {
        Value::String(s) => s == name,
        Value::Number(n) => n.to_string() == name,
        Value::Bool(b) => b.to_string() == name,
        Value::Null | Value::Array(_) | Value::Object(_) => false,
    }
}

/// The first key, nested keys within, whose value `held` and `read`
/// differ on.
fn changed(held: &Map<String, Value>, read: &Map<String, Value>) -> Option<String> {
    let key = held
        .keys()
        .chain(read.keys())
        .find(|key| held.get(*key) != read.get(*key))?;
    Some(match (held.get(key), read.get(key)) {
        (Some(Value::Object(held)), Some(Value::Object(read))) => changed(held, read)
            .map_or_else(|| named(key), |inner| format!("{}.{inner}", named(key))),
        _ => named(key),
    })
}

/// The intent key a note of the chart reader is about: the first key it
/// names outside quoted text, or the unit of a measure drawn as a count.
fn noted(note: &str) -> Option<String> {
    match note {
        crate::COUNTED => return Some("unit".into()),
        crate::LINE_COUNTED => return Some("line_unit".into()),
        _ => {}
    }
    note.split('"')
        .step_by(2)
        .flat_map(str::split_whitespace)
        .map(|w| w.trim_end_matches(['.', ',']))
        .find(|w| {
            let head = w.split(['.', '[']).next().unwrap_or(w);
            KEYS.contains(&head) && !matches!(head, "v" | "data")
        })
        .map(named)
}

/// A refusal from the chart reader about a card's intent rebuilt as a
/// call, named by where its key stands in the document.
fn in_card(i: usize, mut e: IntentError) -> IntentError {
    let key = e.key.clone();
    let rest = if key == crate::ARGUMENTS {
        "intent".to_string()
    } else if let Some(r) = key.strip_prefix("data.rows") {
        format!("rows{r}")
    } else if let Some(r) = key.strip_prefix("data.") {
        format!("query.{r}")
    } else if key == "data" {
        "query".to_string()
    } else {
        format!("intent.{key}")
    };
    e.key = format!("cards[{i}].{rest}");
    e
}

impl Card {
    /// The card as a chart call's card: its intent with its `data`.
    #[must_use]
    pub fn to_intent(&self) -> Map<String, Value> {
        let mut o = self.intent.clone();
        let data = match (&self.query, &self.rows) {
            (Some(q), _) => Value::Object(q.clone()),
            (None, Some(rows)) => {
                let mut d = Map::new();
                d.insert(
                    "rows".into(),
                    Value::Array(rows.iter().cloned().map(Value::Object).collect()),
                );
                Value::Object(d)
            }
            (None, None) => Value::Null,
        };
        o.insert("data".into(), data);
        o
    }

    /// Whether the call typed this card's rows.
    #[must_use]
    pub fn typed(&self) -> bool {
        self.query.is_none() && self.rows.is_some()
    }

    fn check(&self, i: usize) -> Result<(), IntentError> {
        let at = format!("cards[{i}]");
        if !is_card_id(&self.id) {
            return Err(refused(
                format!("{at}.id"),
                format!("is not 1 to {MAX_CARD_ID_CHARS} lowercase letters, digits or -"),
                SHAPE_FIX,
            ));
        }
        let allowed: Vec<&str> = KEYS
            .iter()
            .copied()
            .filter(|k| !matches!(*k, "v" | "data"))
            .collect();
        only(
            &self.intent,
            &allowed,
            &format!("{at}.intent"),
            "a card's intent",
        )?;
        match (&self.query, &self.rows) {
            (Some(_), Some(_)) | (None, None) => {
                return Err(refused(
                    &at,
                    "needs exactly one of query and rows",
                    SHAPE_FIX,
                ));
            }
            (Some(q), None) => {
                if q.contains_key("file") {
                    return Err(refused(
                        format!("{at}.query.file"),
                        "reads its rows from a file, and a dashboard file names no paths",
                        "send the rows in the chart, or ask Omni or a warehouse for them",
                    ));
                }
                only(q, &["omni", "warehouse"], &format!("{at}.query"), "a query")?;
                if q.len() != 1 {
                    return Err(refused(
                        format!("{at}.query"),
                        "names no source, or more than one",
                        SHAPE_FIX,
                    ));
                }
            }
            (None, Some(_)) => {}
        }
        scan(&Value::Object(self.intent.clone()), &format!("{at}.intent"))?;
        if let Some(q) = &self.query {
            scan(&Value::Object(q.clone()), &format!("{at}.query"))?;
        }
        if let Some(rows) = &self.rows {
            for (r, row) in rows.iter().enumerate() {
                scan(&Value::Object(row.clone()), &format!("{at}.rows[{r}]"))?;
            }
        }
        // A card with rows of its own is read whole, as it would be drawn;
        // a query's rules are checked without its rows.
        let json = Value::Object(self.to_intent()).to_string();
        let request = parse_request(&json).map_err(|e| in_card(i, e))?;
        let notes = if self.typed() {
            request.into_intent().map_err(|e| in_card(i, e))?.notes
        } else {
            request.notes
        };
        let mut read = Value::Object(self.intent.clone());
        crate::loosen(&mut read, &mut Vec::new(), &mut None);
        let key = read
            .as_object()
            .and_then(|read| changed(&self.intent, read))
            .or_else(|| notes.iter().find_map(|n| noted(n)));
        if key.is_none() && notes.is_empty() {
            return Ok(());
        }
        Err(refused(
            key.map_or_else(|| format!("{at}.intent"), |k| format!("{at}.intent.{k}")),
            "is not written as Tiles writes a card: reading it would change it or leave it out",
            "write it as the card draws it, within its length and in plain text, as a list, \
             a number or a column's own name where one is due, or leave it out",
        ))
    }
}

impl Document {
    /// Reads a dashboard file, refusing anything it does not know.
    ///
    /// # Errors
    ///
    /// The first rule `text` breaks, naming its key and the fix, never
    /// repeating text that may be a secret.
    pub fn read(text: &str) -> Result<Self, IntentError> {
        if text.len() > MAX_DOCUMENT_BYTES {
            return Err(refused(
                crate::ARGUMENTS,
                format!(
                    "{} bytes is over the {MAX_DOCUMENT_BYTES} byte limit of a dashboard file",
                    text.len()
                ),
                SHAPE_FIX,
            ));
        }
        if depth(text, MAX_DEPTH) > MAX_DEPTH {
            return Err(refused(
                crate::ARGUMENTS,
                format!("nests lists and objects deeper than {MAX_DEPTH} levels"),
                SHAPE_FIX,
            ));
        }
        let value: Value = serde_json::from_str(text).map_err(|e| {
            refused(
                crate::ARGUMENTS,
                format!("is not JSON (line {}, column {})", e.line(), e.column()),
                SHAPE_FIX,
            )
        })?;
        let Value::Object(o) = &value else {
            return Err(refused(
                crate::ARGUMENTS,
                "is not a dashboard file: it is no object",
                SHAPE_FIX,
            ));
        };
        match o.get("kind") {
            Some(Value::String(k)) if k == KIND => {}
            Some(_) => {
                return Err(refused("kind", format!("is not {KIND}"), SHAPE_FIX));
            }
            None => return Err(refused("kind", "is missing", SHAPE_FIX)),
        }
        match o.get("version") {
            Some(v) if v.as_u64() == Some(u64::from(VERSION)) => {}
            Some(v) if v.as_u64().is_some_and(|n| n > u64::from(VERSION)) => {
                return Err(refused(
                    "version",
                    format!("is {v}, newer than this Tiles reads (version {VERSION})"),
                    "update Tiles to open it",
                ));
            }
            Some(_) => {
                return Err(refused(
                    "version",
                    format!("is not a version this Tiles reads (version {VERSION})"),
                    SHAPE_FIX,
                ));
            }
            None => return Err(refused("version", "is missing", SHAPE_FIX)),
        }
        only(o, &DOCUMENT_KEYS, "", "a dashboard file")?;
        if let Some(Value::Array(cards)) = o.get("cards") {
            for (i, card) in cards.iter().enumerate() {
                if let Value::Object(c) = card {
                    only(c, &CARD_KEYS, &format!("cards[{i}]"), "a card")?;
                }
            }
        }
        if let Some(Value::Object(view)) = o.get("view") {
            only(view, &VIEW_KEYS, "view", "the view")?;
            if let Some(Value::Object(focus)) = view.get("focus") {
                only(focus, &FOCUS_KEYS, "view.focus", "a focus")?;
            }
        }
        let doc: Self = serde_json::from_value(value).map_err(|_| {
            refused(
                crate::ARGUMENTS,
                "is not a dashboard file: a key is missing or holds the wrong kind of value",
                SHAPE_FIX,
            )
        })?;
        doc.check()?;
        Ok(doc)
    }

    /// Checks every rule [`Document::read`] holds a parsed document to.
    ///
    /// # Errors
    ///
    /// The first rule broken.
    pub fn check(&self) -> Result<(), IntentError> {
        if self.kind != KIND {
            return Err(refused("kind", format!("is not {KIND}"), SHAPE_FIX));
        }
        if self.version != VERSION {
            return Err(refused(
                "version",
                format!("is not a version this Tiles reads (version {VERSION})"),
                SHAPE_FIX,
            ));
        }
        if !is_document_id(&self.id) {
            return Err(refused(
                "id",
                format!("is not {ID_CHARS} lowercase hex digits"),
                SHAPE_FIX,
            ));
        }
        if self.saved.as_deref().is_some_and(|day| !is_day(day)) {
            return Err(refused(
                "saved",
                "is not a day written as YYYY-MM-DD",
                SHAPE_FIX,
            ));
        }
        if let Some(t) = &self.title {
            heading_text("title", t, MAX_TITLE_CHARS)?;
            scan(&Value::String(t.clone()), "title")?;
        }
        if let Some(n) = &self.note {
            if self.title.is_none() {
                return Err(refused("note", "a dashboard note needs a title", SHAPE_FIX));
            }
            heading_text("note", n, MAX_SUBTITLE_CHARS)?;
            scan(&Value::String(n.clone()), "note")?;
        }
        if self.cards.is_empty() || self.cards.len() > MAX_CARDS {
            return Err(refused(
                "cards",
                format!(
                    "a dashboard holds 1 to {MAX_CARDS} cards and this one has {}",
                    self.cards.len()
                ),
                SHAPE_FIX,
            ));
        }
        let mut ids = BTreeSet::new();
        for (i, card) in self.cards.iter().enumerate() {
            card.check(i)?;
            if !ids.insert(card.id.as_str()) {
                return Err(refused(
                    format!("cards[{i}].id"),
                    "repeats another card's id",
                    SHAPE_FIX,
                ));
            }
        }
        self.check_layout(&ids)?;
        self.check_view()
    }

    fn check_layout(&self, ids: &BTreeSet<&str>) -> Result<(), IntentError> {
        if self.layout.is_empty() || self.layout.len() > MAX_ROWS {
            return Err(refused(
                "layout",
                format!(
                    "a dashboard holds 1 to {MAX_ROWS} rows and this one has {}",
                    self.layout.len()
                ),
                SHAPE_FIX,
            ));
        }
        let mut placed = BTreeSet::new();
        for (r, row) in self.layout.iter().enumerate() {
            if row.is_empty() || row.len() > MAX_ROW_CARDS {
                return Err(refused(
                    format!("layout[{r}]"),
                    format!(
                        "a row holds 1 to {MAX_ROW_CARDS} cards and this one has {}",
                        row.len()
                    ),
                    SHAPE_FIX,
                ));
            }
            for (c, id) in row.iter().enumerate() {
                if !ids.contains(id.as_str()) {
                    return Err(refused(
                        format!("layout[{r}][{c}]"),
                        "names no card of the file",
                        SHAPE_FIX,
                    ));
                }
                if !placed.insert(id.as_str()) {
                    return Err(refused(
                        format!("layout[{r}][{c}]"),
                        "places a card twice",
                        SHAPE_FIX,
                    ));
                }
            }
        }
        if placed.len() != ids.len() {
            return Err(refused("layout", "leaves a card out", SHAPE_FIX));
        }
        Ok(())
    }

    fn check_view(&self) -> Result<(), IntentError> {
        let typed_rows = |key: &str, id: &str| -> Result<&[Map<String, Value>], IntentError> {
            let card = self
                .cards
                .iter()
                .find(|c| c.id == id)
                .ok_or_else(|| refused(key, "names no card of the file", SHAPE_FIX))?;
            match (&card.query, &card.rows) {
                (None, Some(rows)) => Ok(rows),
                _ => Err(refused(
                    key,
                    "names a card whose rows are fetched, and a label from fetched rows is never saved",
                    SHAPE_FIX,
                )),
            }
        };
        if let Some(f) = &self.view.focus {
            let rows = typed_rows("view.focus.card", &f.card)?;
            if !in_rows(rows, Some(&f.column), &f.value) {
                return Err(refused(
                    "view.focus",
                    "names a value its card's rows do not hold",
                    SHAPE_FIX,
                ));
            }
        }
        for (id, names) in &self.view.hidden {
            let key = if self.cards.iter().any(|c| &c.id == id) {
                format!("view.hidden.{id}")
            } else {
                "view.hidden".to_string()
            };
            let rows = typed_rows(&key, id)?;
            if names.is_empty() {
                return Err(refused(&key, "hides nothing", SHAPE_FIX));
            }
            let mut seen = BTreeSet::new();
            for name in names {
                if !seen.insert(name.as_str()) {
                    return Err(refused(&key, "names a series twice", SHAPE_FIX));
                }
                if !in_rows(rows, None, name) {
                    return Err(refused(
                        &key,
                        "names a series its card's rows do not hold",
                        SHAPE_FIX,
                    ));
                }
            }
        }
        Ok(())
    }

    /// The document for a chart call as `tiles_chart` takes it: one card,
    /// or a dashboard of `row`, `rows` and a `dashboard` heading, read as
    /// the chart tool reads it: text is its title, and a title with nothing
    /// to see draws no heading, so its note is left out. Its cards
    /// get the ids `c1`, `c2`, … in layout order, its view is empty, and
    /// each card is written as the chart tool reads it: keys Tiles does not
    /// take are left out, and a claim, a unit or a lone highlight value is
    /// written as Tiles spells it.
    ///
    /// # Errors
    ///
    /// The call is no chart call; a card reads its rows from a file, whose
    /// path a dashboard file never keeps; or the call holds something
    /// [`Document::read`] refuses, such as a web address, or a card the
    /// chart reader would still change, such as one with a title it cuts.
    pub fn from_call(json: &str, id: &str) -> Result<Self, IntentError> {
        let mut value: Value = serde_json::from_str(json).map_err(|e| {
            refused(
                crate::ARGUMENTS,
                format!("is not JSON: {e}"),
                "save a chart call",
            )
        })?;
        crate::unnest(&mut value);
        let Value::Object(mut first) = value else {
            return Err(refused(
                crate::ARGUMENTS,
                "is not a chart call",
                "save a chart call",
            ));
        };
        let list = |key: &str, v: Option<Value>| -> Result<Vec<Value>, IntentError> {
            match v {
                None | Some(Value::Null) => Ok(Vec::new()),
                Some(Value::Array(a)) => Ok(a),
                Some(_) => Err(refused(key, "is not a list", "save a chart call")),
            }
        };
        let row = list("row", first.remove("row"))?;
        let rows = list("rows", first.remove("rows"))?;
        let (title, note) = match first.remove("dashboard") {
            None | Some(Value::Null) => (None, None),
            Some(Value::String(t)) => {
                let t = t.trim();
                ((!t.is_empty()).then(|| t.to_string()), None)
            }
            Some(Value::Object(d)) => {
                let text = |k: &str| {
                    d.get(k)
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                };
                let title = text("title");
                let blank = title.is_none()
                    && d.get("title")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.is_empty());
                let note = text("note").filter(|_| !blank);
                (title, note)
            }
            Some(_) => {
                return Err(refused(
                    "dashboard",
                    "is not an object",
                    "save a chart call",
                ));
            }
        };
        let mut layout_cards = vec![
            std::iter::once(Value::Object(first))
                .chain(row)
                .collect::<Vec<_>>(),
        ];
        for line in rows {
            layout_cards.push(list("rows[]", Some(line))?);
        }
        let mut cards = Vec::new();
        let mut layout = Vec::new();
        for line in layout_cards {
            let mut ids = Vec::new();
            for card in line {
                let i = cards.len();
                let id = format!("c{}", i + 1);
                cards.push(card_of(i, card, &id)?);
                ids.push(id);
            }
            layout.push(ids);
        }
        let doc = Self {
            kind: KIND.into(),
            version: VERSION,
            id: id.into(),
            saved: None,
            title,
            note,
            cards,
            layout,
            view: View::default(),
        };
        doc.check()?;
        Ok(doc)
    }

    /// How many cards' titles the day in [`Document::saved`] dates: those
    /// of the cards with a query. A title says what its rows showed
    /// (ADR-003); typed rows are in the file and stay as they were, and
    /// fetched rows are asked for again at every open, so only the title
    /// over those can stop being true.
    #[must_use]
    pub fn dated_titles(&self) -> usize {
        self.cards.iter().filter(|c| c.query.is_some()).count()
    }

    /// The cards in layout order: top row first, each left to right.
    fn placed(&self) -> Vec<&Card> {
        self.layout
            .iter()
            .flatten()
            .filter_map(|id| self.cards.iter().find(|c| &c.id == id))
            .collect()
    }

    /// The chart call that draws this dashboard, its cards in layout
    /// order.
    #[must_use]
    pub fn to_call(&self) -> String {
        let card = |id: &String| {
            self.cards
                .iter()
                .find(|c| &c.id == id)
                .map_or(Value::Null, |c| Value::Object(c.to_intent()))
        };
        let mut rows = self.layout.iter();
        let first_row: Vec<Value> = rows
            .next()
            .map_or_else(Vec::new, |r| r.iter().map(card).collect());
        let mut first_row = first_row.into_iter();
        let mut call = match first_row.next() {
            Some(Value::Object(o)) => o,
            _ => Map::new(),
        };
        let beside: Vec<Value> = first_row.collect();
        let below: Vec<Value> = rows
            .map(|r| Value::Array(r.iter().map(card).collect()))
            .collect();
        if !beside.is_empty() {
            call.insert("row".into(), Value::Array(beside));
        }
        if !below.is_empty() {
            call.insert("rows".into(), Value::Array(below));
        }
        if let Some(title) = &self.title {
            let mut d = Map::new();
            d.insert("title".into(), Value::String(title.clone()));
            if let Some(note) = &self.note {
                d.insert("note".into(), Value::String(note.clone()));
            }
            call.insert("dashboard".into(), Value::Object(d));
        }
        Value::Object(call).to_string()
    }

    /// The document as the file holds it: indented JSON, ending in a new
    /// line.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).unwrap_or_default();
        s.push('\n');
        s
    }

    /// The view by card position, as the pane keeps it.
    #[must_use]
    pub fn placed_view(&self) -> PlacedView {
        let placed = self.placed();
        let at = |id: &str| placed.iter().position(|c| c.id == id);
        PlacedView {
            focus: self
                .view
                .focus
                .as_ref()
                .and_then(|f| Some((at(&f.card)?, f.column.clone(), f.value.clone()))),
            hidden: self
                .view
                .hidden
                .iter()
                .filter_map(|(id, names)| Some((at(id)?, names.iter().cloned().collect())))
                .collect(),
        }
    }

    /// Sets the view from the pane's, keeping only what was picked on a
    /// card whose rows were typed and that its rows hold: a label from
    /// fetched rows never reaches the file.
    pub fn set_view(&mut self, view: &PlacedView) {
        let placed = self.placed();
        let typed = |i: usize| {
            placed
                .get(i)
                .filter(|c| c.typed())
                .and_then(|c| Some((c.id.clone(), c.rows.as_deref()?)))
        };
        let focus = view.focus.as_ref().and_then(|(i, column, value)| {
            let (id, rows) = typed(*i)?;
            in_rows(rows, Some(column), value).then(|| Focus {
                card: id,
                column: column.clone(),
                value: value.clone(),
            })
        });
        let hidden = view
            .hidden
            .iter()
            .filter_map(|(i, names)| {
                let (id, rows) = typed(*i)?;
                let kept: Vec<String> = names
                    .iter()
                    .filter(|n| in_rows(rows, None, n))
                    .cloned()
                    .collect();
                (!kept.is_empty()).then_some((id, kept))
            })
            .collect();
        self.view = View { focus, hidden };
    }
}

/// One card of a call as a document's card `id`: read as the chart tool
/// reads it, so `v` and keys Tiles does not take are left out and a claim,
/// a unit or a lone highlight value is written as Tiles writes it, and its
/// `data` split into a query or typed rows. A highlight text holding a
/// list is kept as sent, since only the rows tell what it names, so the
/// reader refuses it and the card is not saved.
fn card_of(i: usize, mut card: Value, id: &str) -> Result<Card, IntentError> {
    crate::unnest(&mut card);
    let sent = card.get("highlight").cloned();
    let mut listed = None;
    crate::loosen(&mut card, &mut Vec::new(), &mut listed);
    let Value::Object(mut o) = card else {
        return Err(refused(
            format!("cards[{i}]"),
            "is not a chart: a card is an object",
            "save a chart call",
        ));
    };
    if let (Some(_), Some(h)) = (listed, sent) {
        o.insert("highlight".into(), h);
    }
    let (query, rows) = match o.remove("data") {
        Some(Value::Object(mut d)) if d.len() == 1 => match d.remove("rows") {
            Some(Value::Array(rows)) => (
                None,
                Some(
                    rows.into_iter()
                        .map(|r| match r {
                            Value::Object(r) => Ok(r),
                            _ => Err(refused(
                                format!("cards[{i}].rows"),
                                "holds a row that is no object",
                                "save a chart call",
                            )),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                ),
            ),
            Some(_) => {
                return Err(refused(
                    format!("cards[{i}].rows"),
                    "is not a list of rows",
                    "save a chart call",
                ));
            }
            None if d.contains_key("file") => {
                return Err(refused(
                    format!("cards[{i}]"),
                    "reads its rows from a file (data.file), and a dashboard file never keeps a \
                     path, so this dashboard cannot be saved",
                    "send the rows in the chart, or ask Omni or a warehouse for them",
                ));
            }
            None => (Some(d), None),
        },
        _ => {
            return Err(refused(
                format!("cards[{i}].data"),
                "is not one source",
                "save a chart call",
            ));
        }
    };
    Ok(Card {
        id: id.into(),
        intent: o,
        query,
        rows,
    })
}

#[cfg(test)]
mod tests;
