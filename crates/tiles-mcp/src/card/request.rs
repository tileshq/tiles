//! Reading a call: its cards, rows and `dashboard` heading, then each
//! card's rows fetched and its width asked for.

use std::time::Instant;

use tiles_intent::{Intent, IntentError, Request, parse_beside, parse_request};

use super::{
    Asked, Fetch, Fetched, Heading, MAX_CARDS, MAX_ROWS, MAX_TILES, Painter, Query, Refusal, within,
};
use crate::board;

/// One dashboard text: plain, within `max` characters, its fillers spaces,
/// `None` when nothing of it can be seen.
fn heading_text(
    key: &str,
    v: Option<&serde_json::Value>,
    max: usize,
    notes: &mut Vec<String>,
) -> Result<Option<String>, IntentError> {
    let s = match v {
        None | Some(serde_json::Value::Null) => return Ok(None),
        Some(serde_json::Value::String(s)) => s.trim(),
        Some(v) => {
            return Err(IntentError::new(
                key,
                format!("is {}, but {key} is text", tiles_intent::what(v)),
                "send a short string",
            ));
        }
    };
    if let Some(c) = tiles_intent::text::first_refused(s) {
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
    let s = tiles_intent::text::drawable_noted(key, s, notes);
    let n = s.chars().count();
    if n > max {
        return Err(IntentError::new(
            key,
            format!("{n} characters is over the {max} character limit"),
            "shorten it",
        ));
    }
    Ok((!s.is_empty()).then_some(s))
}

/// Whether `v` is a text that is not empty, so a title the call sent, whether
/// or not any of it can be seen.
fn was_sent(v: &serde_json::Value) -> bool {
    v.as_str().is_some_and(|s| !s.is_empty())
}

/// One card under `row` or `rows`, its refusals named by `key`. A card
/// nested under one `intent` key is lifted before any other check.
fn card_request(key: String, v: &serde_json::Value) -> Result<(String, Request), IntentError> {
    let mut v = v.clone();
    let unnested = tiles_intent::unnest(&mut v);
    for nested in ["row", "rows", "dashboard"] {
        if v.get(nested).is_some() {
            return Err(IntentError::new(
                format!("{key}.{nested}"),
                format!("a card in a row cannot hold its own {nested}"),
                "list every row under the call's own rows",
            ));
        }
    }
    let request = read(&key, &v, unnested, parse_request)?;
    Ok((key, request))
}

/// One card's request read by `parse`, its refusals named by `key`, noted
/// when its keys came nested under `intent`.
fn read(
    key: &str,
    v: &serde_json::Value,
    unnested: bool,
    parse: fn(&str) -> Result<Request, IntentError>,
) -> Result<Request, IntentError> {
    let mut request = parse(&v.to_string()).map_err(|e| within(key, e))?;
    if unnested {
        request.notes.insert(0, tiles_intent::UNNESTED.into());
    }
    Ok(request)
}

/// The note a call carries when its `dashboard` was text and Tiles read
/// that text as the dashboard's title (ADR-207).
pub const BARE_TITLE: &str =
    "Tiles read the text under dashboard as dashboard.title; send the title under dashboard.title.";

/// The fix for a dashboard of several cards sent with no title (ADR-202).
const TITLE_IT: &str = "give the dashboard a short title";

/// What a call's `dashboard` key gave.
struct Board {
    /// Its heading, or none when the key is absent, null or empty.
    heading: Option<Heading>,
    /// What was changed in it, one sentence each.
    notes: Vec<String>,
    /// A title was sent and none of it can be seen (ADR-085).
    blank: bool,
}

/// The `dashboard` key ([`Board`]). Text under it can only be the title, so
/// it is read as one (ADR-207), and [`BARE_TITLE`] says so; empty text is
/// no title, as an empty `dashboard.title` is, and nothing is said of it.
/// A note with no title is refused, and where
/// the call holds `several` cards its fix no longer offers to leave the key
/// out, since such a call always has a title (ADR-202).
fn dashboard(v: Option<serde_json::Value>, several: bool) -> Result<Board, IntentError> {
    use serde_json::Value;
    let mut notes = Vec::new();
    let bare = matches!(&v, Some(Value::String(text)) if !text.is_empty());
    let v = match v {
        Some(title @ Value::String(_)) => Some(serde_json::json!({ "title": title })),
        v => v,
    };
    let mut blank = false;
    let heading = match v {
        None | Some(Value::Null) => None,
        Some(Value::Object(d)) => {
            if let Some(k) = d.keys().find(|k| !matches!(k.as_str(), "title" | "note")) {
                return Err(IntentError::new(
                    format!("dashboard.{}", tiles_intent::one_line(k)),
                    "is not a dashboard key",
                    "send dashboard with title and optionally note",
                ));
            }
            let title = heading_text(
                "dashboard.title",
                d.get("title"),
                tiles_intent::MAX_TITLE_CHARS,
                &mut notes,
            )?;
            let note = heading_text(
                "dashboard.note",
                d.get("note"),
                tiles_intent::MAX_SUBTITLE_CHARS,
                &mut notes,
            )?;
            match (title, note) {
                (Some(title), note) => Some(Heading {
                    title,
                    note,
                    give: 0,
                }),
                (None, note) if d.get("title").is_some_and(was_sent) => {
                    blank = true;
                    notes.clear();
                    notes.push(format!(
                        "The dashboard's title had nothing to see, so Tiles drew no heading{}.",
                        if note.is_some() {
                            " and left its note out"
                        } else {
                            ""
                        }
                    ));
                    None
                }
                (None, None) => None,
                (None, Some(_)) => {
                    return Err(IntentError::new(
                        "dashboard.title",
                        "a dashboard note needs a title",
                        if several {
                            TITLE_IT.to_string()
                        } else {
                            format!("{TITLE_IT}, or leave dashboard out")
                        },
                    ));
                }
            }
        }
        Some(v) => {
            return Err(IntentError::new(
                "dashboard",
                format!("is {}, but dashboard is an object", tiles_intent::what(&v)),
                "send dashboard as {\"title\": \"...\"}, with a note beside the title if \
                 it needs one",
            ));
        }
    };
    if bare {
        notes.insert(0, BARE_TITLE.into());
    }
    Ok(Board {
        heading,
        notes,
        blank,
    })
}

/// The cards a call Tiles drew and saved asks for, read to draw it again
/// (`tiles open`, a change of theme, the pane): its own intent first, up to
/// three more beside it under `row`, further rows under `rows`, and an
/// optional `dashboard` heading. An empty or null `row` or `rows` is none.
/// A call nested under one `intent` key is lifted before any other check.
/// No title is asked of several cards here, so a dashboard drawn before
/// ADR-202 still opens.
pub(super) fn requests(json: &str) -> Result<Asked, IntentError> {
    read_call(json, false)
}

/// The cards a new call asks for, as [`requests`] reads them, and with
/// several cards a `dashboard` title that can be seen (ADR-202): a call with
/// cards under `row` or `rows` and none is refused under `dashboard.title`,
/// after every card was read, so a card's own fault is named first.
pub(super) fn new_requests(json: &str) -> Result<Asked, IntentError> {
    read_call(json, true)
}

/// [`requests`], or with `titled` [`new_requests`].
#[allow(clippy::too_many_lines)] // One call read top to bottom, each limit with its own refusal.
fn read_call(json: &str, titled: bool) -> Result<Asked, IntentError> {
    use serde_json::Value;
    let one = |request| Asked {
        rows: vec![vec![(String::new(), request)]],
        heading: None,
        notes: Vec::new(),
    };
    let Ok(mut value) = serde_json::from_str::<Value>(json) else {
        return Ok(one(parse_request(json)?));
    };
    let unnested = tiles_intent::unnest(&mut value);
    let mut object = match value {
        Value::Object(o)
            if ["row", "rows", "dashboard"]
                .iter()
                .any(|k| o.contains_key(*k)) =>
        {
            o
        }
        value => return Ok(one(read("", &value, unnested, parse_request)?)),
    };
    let list = |key: &str, v: Option<Value>, what: &str| match v {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => Ok(a),
        Some(v) => Err(IntentError::new(
            key,
            format!(
                "is {}, but {key} is a list of {what}",
                tiles_intent::what(&v)
            ),
            format!("put {what} in a list under {key}"),
        )),
    };
    let held: Vec<&str> = ["row", "rows", "dashboard"]
        .into_iter()
        .filter(|k| object.contains_key(*k))
        .collect();
    let row = list("row", object.remove("row"), "cards")?;
    let rows = list("rows", object.remove("rows"), "rows of cards")?;
    let several = titled && !(row.is_empty() && rows.is_empty());
    let Board {
        heading,
        notes,
        blank,
    } = dashboard(object.remove("dashboard"), several)?;
    if row.len() + 1 > MAX_CARDS {
        return Err(IntentError::new(
            "row",
            format!(
                "a row holds 1 to {MAX_CARDS} cards and this one has {}",
                row.len() + 1
            ),
            "send at most 3 cards under row, and put the others in a row under rows",
        ));
    }
    if rows.len() + 1 > MAX_ROWS {
        return Err(IntentError::new(
            "rows",
            format!(
                "a dashboard holds 1 to {MAX_ROWS} rows and this one has {}",
                rows.len() + 1
            ),
            "send at most 3 rows under rows",
        ));
    }
    // The call's own keys are the first card. A call that holds only the
    // dashboard's keys has none, and is told where its first card goes.
    if object.is_empty() {
        let held = match held.as_slice() {
            [rest @ .., end] if !rest.is_empty() => format!("{} and {end}", rest.join(", ")),
            held => held.concat(),
        };
        return Err(IntentError::new(
            tiles_intent::ARGUMENTS,
            format!("holds only {held}, and no card of its own"),
            "send the first card's form, title, claim, fields and data as keys of the call \
             itself, beside row, rows and dashboard, and only the other cards under row or rows",
        ));
    }
    let mut first = vec![(
        String::new(),
        read("", &Value::Object(object), unnested, parse_beside)?,
    )];
    for (i, v) in row.iter().enumerate() {
        first.push(card_request(format!("row[{i}]"), v)?);
    }
    let mut out = vec![first];
    for (r, line) in rows.iter().enumerate() {
        let key = format!("rows[{r}]");
        let cards = match line {
            Value::Array(a) if (1..=MAX_CARDS).contains(&a.len()) => a,
            Value::Array(a) => {
                return Err(IntentError::new(
                    key,
                    format!(
                        "a row holds 1 to {MAX_CARDS} cards and this one has {}",
                        a.len()
                    ),
                    "send each row as a list of 1 to 4 cards",
                ));
            }
            line => {
                return Err(IntentError::new(
                    key,
                    format!(
                        "is {}, but each row is a list of cards",
                        tiles_intent::what(line)
                    ),
                    "send rows as a list of lists of cards",
                ));
            }
        };
        out.push(
            cards
                .iter()
                .enumerate()
                .map(|(i, v)| card_request(format!("rows[{r}][{i}]"), v))
                .collect::<Result<_, _>>()?,
        );
    }
    let total: usize = out.iter().map(Vec::len).sum();
    if total > MAX_TILES {
        return Err(IntentError::new(
            "rows",
            format!("a dashboard holds at most {MAX_TILES} cards and this one has {total}"),
            "send the metrics that matter most, at most 8 cards",
        ));
    }
    if several && heading.is_none() {
        return Err(IntentError::new(
            "dashboard.title",
            if blank {
                "the title has nothing to see, and a dashboard of several cards needs one"
            } else {
                "a dashboard of several cards needs a title"
            },
            TITLE_IT,
        ));
    }
    Ok(Asked {
        rows: out,
        heading,
        notes,
    })
}

/// What [`load`] gives: each card's refusal key, its intent, and the rows
/// fetched for it (`None` when the model sent them).
type Loaded = (Vec<String>, Vec<Intent>, Vec<Option<Fetched>>);

/// The intents asked for, in order, with their refusal keys and the rows
/// fetched for each (`None` when the model sent them): each request's rows
/// fetched when it names an Omni topic, a warehouse query or a file, all within one
/// time budget from `started`, then corrected by [`Painter::mend`].
pub(super) fn load(
    rows: Vec<Vec<(String, Request)>>,
    painter: &dyn Painter,
    fetch: &Fetch<'_>,
) -> Result<Loaded, Refusal> {
    load_naming(rows, painter, fetch).map_err(|(_, refusal)| refusal)
}

/// [`load`], a refusal with the place, in the order asked, of the card
/// whose rows or intent it is about.
pub(super) fn load_naming(
    rows: Vec<Vec<(String, Request)>>,
    painter: &dyn Painter,
    fetch: &Fetch<'_>,
) -> Result<Loaded, (usize, Refusal)> {
    let started = Instant::now();
    let mut keys = Vec::new();
    let mut intents = Vec::new();
    let mut tables = Vec::new();
    for (at, (key, request)) in rows.into_iter().flatten().enumerate() {
        let fetched = if let Some(source) = request.omni() {
            Some(fetch(Query::Omni(source), started).map_err(Refusal::Omni))
        } else if let Some(source) = request.warehouse() {
            Some(fetch(Query::Warehouse(source), started).map_err(Refusal::Warehouse))
        } else {
            request
                .file()
                .map(|source| fetch(Query::File(source), started).map_err(Refusal::File))
        };
        let fetched = fetched.transpose().map_err(|e| (at, e))?;
        let mut intent = match &fetched {
            Some(f) => request.with_table(&f.table),
            None => request.into_intent(),
        }
        .map_err(|e| (at, Refusal::Intent(within(&key, e))))?;
        if let Some(f) = &fetched {
            intent.notes.extend(f.notes.iter().cloned());
        }
        tables.push(fetched);
        painter.mend(&mut intent);
        keys.push(key);
        intents.push(intent);
    }
    Ok((keys, intents, tables))
}

/// Writes where fetched rows were read from on the picture: as a lone
/// card's subtitle when it has none, or as a dashboard's note when it has
/// none and every fetched card shares the label ([`Fetched::label`]).
pub(super) fn label(
    intents: &mut [Intent],
    heading: Option<&mut Heading>,
    tables: &[Option<Fetched>],
) {
    let clean =
        |l: &str| tiles_intent::text::sanitize_truncated(l, tiles_intent::MAX_SUBTITLE_CHARS);
    let labels: Vec<&str> = tables
        .iter()
        .flatten()
        .filter_map(|f| f.label.as_deref())
        .collect();
    let Some(first) = labels.first() else {
        return;
    };
    match (heading, intents) {
        (None, [only]) if only.subtitle.is_none() => only.subtitle = Some(clean(first)),
        (Some(heading), _)
            if heading.note.is_none()
                && labels.len() == tables.iter().flatten().count()
                && labels.iter().all(|l| l == first) =>
        {
            heading.note = Some(clean(first));
        }
        _ => {}
    }
}

/// The cards as [`board::plan`] takes them, rows of `shape` cards each.
pub(super) fn asks(
    intents: &[Intent],
    keys: &[String],
    shape: &[usize],
    painter: &dyn Painter,
    look: &super::Look,
) -> Result<Vec<Vec<board::Ask>>, Refusal> {
    let among = intents.len() > 1;
    let unlike = if look.beside {
        super::compare::unlike(intents)
    } else {
        Vec::new()
    };
    let mut at = 0..;
    let mut cards = intents.iter().zip(keys).map(|(i, k)| {
        Ok(board::Ask {
            fit: painter
                .fit(i, among)
                .map_err(|e| Refusal::Intent(within(k, e)))?,
            scorecard: painter.scorecard(i),
            table: painter.table(i),
            trend: painter.trend(i),
            tile: 0,
            alone: at.next().is_some_and(|n| unlike.contains(&n)) && !painter.scorecard(i),
        })
    });
    shape
        .iter()
        .map(|n| cards.by_ref().take(*n).collect())
        .collect()
}
