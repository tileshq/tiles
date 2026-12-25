//! The refusal of a row that is no object, such as `["W1", 90]` (ADR-081),
//! and of a card that is no object (ADR-195). A list row or card is never
//! read: nothing in a call says for certain which of its values is which, and
//! a wrong chart is the worst fault.

use std::collections::BTreeSet;

use serde_json::{Map, Value};

use crate::{IntentError, one_line};

/// Most characters of column names a refusal lists, so that the whole of it
/// stays under the 300 [`one_line`] keeps.
const MAX_LISTED_CHARS: usize = 132;

/// Refuses a card that is no object, such as data rows sent where a card
/// goes, in plain words: serde's would name an internal type and repeat the
/// value, and it reads a struct from a list by position (ADR-195). When
/// `as_sent`, `card` is the card as the model sent it, so one that is a lone
/// `intent` key holding no object is refused the same way, named by
/// `intent`: [`crate::unnest`] lifts such a card from under `intent`, and no
/// card is there (ADR-045). A card whose other keys the caller took out is
/// not as sent, and an `intent` key left in it stays a key Tiles does not
/// take.
///
/// # Errors
///
/// A card, or what a lone `intent` key holds when `as_sent`, that is a
/// list, text, a number, true or false, or null.
pub(crate) fn card(card: &Value, as_sent: bool) -> Result<(), IntentError> {
    let (key, found) = match card {
        Value::Object(o) => match o.get("intent") {
            Some(inner) if as_sent && o.len() == 1 && !inner.is_object() => ("intent", inner),
            _ => return Ok(()),
        },
        card => (crate::ARGUMENTS, card),
    };
    Err(IntentError::new(
        key,
        format!(
            "is {}, but a card is an object, so Tiles drew nothing",
            what(found)
        ),
        "send each card as an object of its own keys, such as form, title, claim, fields and \
         data; row is a list of such cards, rows a list of lists of them, and a card's own rows \
         go under its data.rows",
    ))
}

/// Refuses a card whose `data` is no object, whose `data.rows` is no list, or
/// that holds a row that is no object. Rows beside another source are left
/// to the refusal of two sources ([`crate::shape`]).
///
/// # Errors
///
/// The first such row.
pub(crate) fn check(card: &Value) -> Result<(), IntentError> {
    let data = card.get("data");
    let source = |key: &str| data.and_then(|d| d.get(key)).is_some_and(|s| !s.is_null());
    let other = ["omni", "warehouse", "file"].into_iter().any(source);
    let (key, found) = match data {
        Some(Value::Object(d)) if !other => match d.get("rows") {
            Some(Value::Array(rows)) => {
                let Some((i, row)) = rows.iter().enumerate().find(|(_, r)| !r.is_object()) else {
                    return Ok(());
                };
                (
                    format!("data.rows[{i}]"),
                    format!("{}, but a row is an object", what(row)),
                )
            }
            Some(rows) => (
                "data.rows".to_string(),
                format!("{}, but rows is a list of objects", what(rows)),
            ),
            None => return Ok(()),
        },
        None | Some(Value::Object(_)) => return Ok(()),
        Some(data) => (
            "data".to_string(),
            format!(
                "{}, but data is an object holding rows, omni, warehouse or file",
                what(data)
            ),
        ),
    };
    Err(IntentError::new(
        key,
        format!("is {found}, so Tiles drew nothing"),
        send_rows(card),
    ))
}

/// The fix for a `data` that holds no rows Tiles can read: the shape rows
/// take, and the columns `card` names for them.
pub(crate) fn send_rows(card: &Value) -> String {
    format!(
        "send data as {{\"rows\": [{{\"name\": \"A\", \"group\": \"B\", \"value\": 1}}]}} with \
         your own rows, each an object keyed by column name{}",
        columns(card)
    )
}

/// The columns `fields` names, each once, cleaned and quoted whole, in an
/// order the list names so that none is read into it; one that has no room in
/// [`MAX_LISTED_CHARS`] is counted instead.
fn columns(card: &Value) -> String {
    let fields = card.get("fields").and_then(Value::as_object);
    // Cleaned before it is quoted, so a control byte shows as ?.
    let names: BTreeSet<(String, String)> = fields
        .into_iter()
        .flat_map(Map::values)
        .flat_map(|v| match v {
            Value::String(s) => vec![s.as_str()],
            Value::Array(list) => list.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        })
        .map(one_line)
        .map(|c| (c.to_lowercase(), Value::String(c).to_string()))
        .collect();
    let mut room = MAX_LISTED_CHARS;
    let (mut listed, mut left) = (Vec::new(), 0);
    for (_, name) in names {
        let length = name.chars().count() + ", ".len();
        if length <= room {
            room -= length;
            listed.push(name);
        } else {
            left += 1;
        }
    }
    if left > 0 {
        listed.push(format!("{left} not shown for length"));
    }
    if listed.is_empty() {
        return String::new();
    }
    format!("; your columns A-Z: {}", listed.join(", "))
}

/// What kind of value `v` is, in the words a refusal says it in: never the
/// value itself.
#[must_use]
pub fn what(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}
