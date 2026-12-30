//! The refusal of a card key that holds the wrong kind of value, and of a
//! `data` that is not exactly one source (ADR-207). Each names the key by
//! its path, says what kind of value was sent and never the value, and says
//! the shape that passes. The checks run on a card before serde reads it:
//! serde's own words name a type of this crate, repeat a value and give no
//! path, and a model that reads them probes for the key instead of fixing it.

use serde_json::{Map, Value};

use crate::rows::{send_rows, what};
use crate::source::{FileSource, MAX_ROWS, OmniSource, Sort, WarehouseSource};
use crate::{ARGUMENTS, IntentError, clip};

/// The keys `data` takes, exactly one of them.
pub(crate) const SOURCES: [&str; 4] = ["rows", "omni", "warehouse", "file"];
/// The keys `data.omni` takes.
pub(crate) const OMNI_KEYS: [&str; 4] = ["topic", "fields", "sorts", "limit"];
/// The keys one of `data.omni.sorts` takes.
pub(crate) const SORT_KEYS: [&str; 2] = ["field", "desc"];
/// The keys `data.warehouse` takes.
pub(crate) const WAREHOUSE_KEYS: [&str; 3] = ["sql", "target", "limit"];
/// The keys `data.file` takes.
pub(crate) const FILE_KEYS: [&str; 1] = ["path"];

/// What a refusal of the whole card asks for (ADR-045).
pub(crate) const SEND_KEYS: &str = "send v, form, title, claim, fields and data as keys of this \
     object itself, not nested under another key, and optionally subtitle, highlight, unit, \
     line_unit, scale, note, axis, total, today, target, step, quadrants and against";

/// What every refusal of `data`'s own keys says `data` holds.
const ONE_SOURCE: &str = "data holds exactly one of rows, omni, warehouse or file";
/// The fix for a `data.omni` that is no object.
const SEND_OMNI: &str = "send data.omni as {\"topic\": \"orders\", \"fields\": \
     [\"orders.count\"]}, with the topic and fields `tiles omni topics` and `tiles omni fields` \
     list";
/// The fix for a `data.omni.sorts` of the wrong shape.
const SEND_SORTS: &str = "send sorts as a list such as [{\"field\": \"orders.count\", \"desc\": \
     true}], or leave sorts out";
/// The fix for a `data.warehouse` that is no object.
const SEND_WAREHOUSE: &str = "send data.warehouse as {\"sql\": \"SELECT ...\"}, one GoogleSQL \
     SELECT in plain text";
/// The fix for a `data.file` that is no object or names no path.
const SEND_FILE: &str = "send data.file as {\"path\": \"rows.csv\"}, naming a CSV, JSON or JSON \
     lines file inside the working folder";

type Checked = Result<(), IntentError>;

/// Whether a key may be left out, and whether null is leaving it out.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Take {
    /// The key must hold a value.
    Needed,
    /// The key may be absent, but not null.
    Sent,
    /// The key may be absent or null.
    Optional,
}

/// Refuses the first key of `card` that holds the wrong kind of value, is
/// missing, or is a key its place does not take. `card` is an object whose
/// unknown top-level keys [`crate::loosen`] has left out and whose rows
/// [`crate::rows::check`] has read.
///
/// # Errors
///
/// That key, by its path.
pub(crate) fn check(card: &Value) -> Checked {
    let Value::Object(o) = card else {
        return Ok(());
    };
    let absent: Vec<&str> = ["form", "fields", "data"]
        .into_iter()
        .filter(|key| !o.contains_key(*key))
        .collect();
    if absent.len() > 1 {
        return Err(IntentError::new(
            ARGUMENTS,
            format!("has no {}", listed(&absent, "or")),
            SEND_KEYS,
        ));
    }
    text(
        o,
        "",
        "form",
        Take::Needed,
        "name one chart form, such as \"column\"",
    )?;
    text(
        o,
        "",
        "title",
        Take::Sent,
        "send the finding as one short sentence",
    )?;
    for key in ["subtitle", "note", "axis"] {
        text(
            o,
            "",
            key,
            Take::Optional,
            &format!("send a few words, or leave {key} out"),
        )?;
    }
    fields(o)?;
    match o.get("highlight") {
        None | Some(Value::Null | Value::Array(_)) => {}
        Some(v) => {
            return Err(wrong(
                "highlight",
                v,
                "highlight is a list of names or numbers",
                "send the values as they appear in the data, such as [\"W3\"], or leave \
                 highlight out",
            ));
        }
    }
    data(card, o)
}

/// `key` holds `found` where `wanted` goes.
fn wrong(key: &str, found: &Value, wanted: &str, fix: &str) -> IntentError {
    IntentError::new(key, format!("is {}, but {wanted}", what(found)), fix)
}

fn missing(key: &str, fix: &str) -> IntentError {
    IntentError::new(key, "is missing", fix)
}

/// `names` as words, the last joined by `last`: `form, fields or data`.
fn listed(names: &[&str], last: &str) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [most @ .., end] => format!("{} {last} {end}", most.join(", ")),
    }
}

/// The first four of `names`, each cut short, and how many more there are.
fn named(names: &[&str]) -> String {
    let mut shown: Vec<String> = names.iter().take(4).map(|n| clip(n)).collect();
    if names.len() > shown.len() {
        shown.push(format!("{} more", names.len() - shown.len()));
    }
    shown.join(", ")
}

/// `under.key`, or `key` at the card's top level.
fn path(under: &str, key: &str) -> String {
    if under.is_empty() {
        key.to_string()
    } else {
        format!("{under}.{key}")
    }
}

/// Refuses `o[key]`, a key under `under`, unless it is text.
fn text(o: &Map<String, Value>, under: &str, key: &str, take: Take, fix: &str) -> Checked {
    match o.get(key) {
        Some(Value::String(_)) => Ok(()),
        None if take != Take::Needed => Ok(()),
        Some(Value::Null) if take == Take::Optional => Ok(()),
        None => Err(missing(&path(under, key), fix)),
        Some(v) => Err(wrong(&path(under, key), v, &format!("{key} is text"), fix)),
    }
}

/// `v`, the value at `at`, as an object that holds none but `keys`.
fn object<'a>(
    at: &str,
    v: &'a Value,
    keys: &[&str],
    fix: &str,
) -> Result<&'a Map<String, Value>, IntentError> {
    let Value::Object(o) = v else {
        return Err(wrong(at, v, &format!("{at} is an object"), fix));
    };
    match o.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(extra) => Err(IntentError::new(
            path(at, &clip(extra)),
            format!("is not a key of {at}"),
            format!("use {}", listed(keys, "and")),
        )),
        None => Ok(o),
    }
}

/// Whether `v` is a list that serde reads as a `T`: a source sent as a list
/// of its values in order, such as `{"warehouse": ["SELECT 1"]}`, has always
/// been read, so it still is. Any other list is refused by its kind.
fn in_order<T: serde::de::DeserializeOwned>(v: &Value) -> bool {
    v.is_array() && serde_json::from_value::<T>(v.clone()).is_ok()
}

/// `fields`: an object whose every value is a column name or a list of them.
fn fields(o: &Map<String, Value>) -> Checked {
    const FIX: &str = "send fields as an object naming a column of your rows for each role of \
         the form, such as {\"x\": \"month\", \"y\": \"revenue\"}";
    let fields = match o.get("fields") {
        Some(Value::Object(fields)) => fields,
        None => return Err(missing("fields", FIX)),
        Some(v) => return Err(wrong("fields", v, "fields is an object", FIX)),
    };
    for (role, v) in fields {
        let at = path("fields", &clip(role));
        match v {
            Value::String(_) => {}
            Value::Array(list) => {
                if let Some((i, v)) = list.iter().enumerate().find(|(_, v)| !v.is_string()) {
                    return Err(wrong(
                        &format!("{at}[{i}]"),
                        v,
                        "a column name is text",
                        "name each column of the list as text",
                    ));
                }
            }
            v => {
                return Err(wrong(
                    &at,
                    v,
                    "a field is a column name as text, or for y, columns and trend a list of \
                     them",
                    "name a column of your rows",
                ));
            }
        }
    }
    Ok(())
}

/// `data`: an object that holds exactly one of [`SOURCES`], of that
/// source's own shape. One that is no object is [`crate::rows::check`]'s.
fn data(card: &Value, o: &Map<String, Value>) -> Checked {
    let data = match o.get("data") {
        Some(Value::Object(data)) => data,
        None => return Err(missing("data", &send_rows(card))),
        Some(_) => return Ok(()),
    };
    let keys: Vec<&str> = data.keys().map(String::as_str).collect();
    match keys.as_slice() {
        ["rows"] => Ok(()),
        ["omni"] => omni(&data["omni"]),
        ["warehouse"] => warehouse(&data["warehouse"]),
        ["file"] => file(&data["file"]),
        _ => Err(sources(card, &keys)),
    }
}

/// The refusal of a `data` whose keys are not exactly one source.
fn sources(card: &Value, keys: &[&str]) -> IntentError {
    if keys.contains(&"data") {
        let others: Vec<&str> = keys.iter().copied().filter(|k| *k != "data").collect();
        let beside = if others.is_empty() {
            String::new()
        } else {
            format!(" beside {}", named(&others))
        };
        return IntentError::new(
            "data.data",
            format!("is data nested inside data{beside}, and {ONE_SOURCE}"),
            "send what data.data holds as data itself, such as {\"rows\": [...]}, and keep a \
             card's other keys, such as fields, beside data",
        );
    }
    let known: Vec<&str> = keys
        .iter()
        .copied()
        .filter(|k| SOURCES.contains(k))
        .collect();
    match (keys, known.as_slice()) {
        ([], _) => IntentError::new(
            "data",
            format!("is an empty object, but {ONE_SOURCE}"),
            send_rows(card),
        ),
        ([only], _) => IntentError::new(
            path("data", &clip(only)),
            format!("is not a source, and {ONE_SOURCE}"),
            send_rows(card),
        ),
        (_, known) => IntentError::new(
            "data",
            format!(
                "holds {} keys ({}), but {ONE_SOURCE}",
                keys.len(),
                named(keys)
            ),
            match known {
                [] => send_rows(card),
                [one] => format!(
                    "leave {one} alone under data, and put a card's other keys, such as fields, \
                     beside data"
                ),
                _ => "keep one source under data and take the others out; one set to null \
                      still counts"
                    .to_string(),
            },
        ),
    }
}

/// `data.omni`: a topic, its fields, and optionally sorts and a limit.
fn omni(v: &Value) -> Checked {
    const AT: &str = "data.omni";
    const FIELDS: &str = "data.omni.fields";
    const NAME_FIELDS: &str = "list field names exactly as `tiles omni fields` lists them, such \
         as [\"orders.count\"]";
    if in_order::<OmniSource>(v) {
        return Ok(());
    }
    let o = object(AT, v, &OMNI_KEYS, SEND_OMNI)?;
    text(
        o,
        AT,
        "topic",
        Take::Needed,
        "use a topic name exactly as `tiles omni topics` lists it",
    )?;
    match o.get("fields") {
        Some(Value::Array(list)) => {
            if let Some((i, v)) = list.iter().enumerate().find(|(_, v)| !v.is_string()) {
                return Err(wrong(
                    &format!("{FIELDS}[{i}]"),
                    v,
                    "a field name is text",
                    NAME_FIELDS,
                ));
            }
        }
        None => return Err(missing(FIELDS, NAME_FIELDS)),
        Some(v) => {
            return Err(wrong(
                FIELDS,
                v,
                "fields is a list of field names",
                NAME_FIELDS,
            ));
        }
    }
    match o.get("sorts") {
        None => {}
        Some(Value::Array(list)) => {
            for (i, sort) in list.iter().enumerate() {
                if in_order::<Sort>(sort) {
                    continue;
                }
                let at = format!("data.omni.sorts[{i}]");
                let sort = object(&at, sort, &SORT_KEYS, SEND_SORTS)?;
                text(
                    sort,
                    &at,
                    "field",
                    Take::Needed,
                    "sort only by a field you fetch",
                )?;
                match sort.get("desc") {
                    None | Some(Value::Bool(_)) => {}
                    Some(v) => {
                        return Err(wrong(
                            &path(&at, "desc"),
                            v,
                            "desc is true or false",
                            "send true for largest first, or leave desc out",
                        ));
                    }
                }
            }
        }
        Some(v) => return Err(wrong("data.omni.sorts", v, "sorts is a list", SEND_SORTS)),
    }
    limit(o, AT)
}

/// `data.warehouse`: the SQL, and optionally a target and a limit.
fn warehouse(v: &Value) -> Checked {
    const AT: &str = "data.warehouse";
    if in_order::<WarehouseSource>(v) {
        return Ok(());
    }
    let o = object(AT, v, &WAREHOUSE_KEYS, SEND_WAREHOUSE)?;
    text(
        o,
        AT,
        "sql",
        Take::Needed,
        "send one GoogleSQL SELECT in plain text, at most 256 KiB",
    )?;
    text(
        o,
        AT,
        "target",
        Take::Optional,
        "name prod, dev, mr:<iid> or mr:<iid>:full, or leave target out",
    )?;
    limit(o, AT)
}

/// `data.file`: an object holding the path. A bare path was read as one
/// before this check ([`crate::loosen`]).
fn file(v: &Value) -> Checked {
    const AT: &str = "data.file";
    if in_order::<FileSource>(v) {
        return Ok(());
    }
    let o = object(AT, v, &FILE_KEYS, SEND_FILE)?;
    text(
        o,
        AT,
        "path",
        Take::Needed,
        "name a CSV, JSON or JSON lines file inside the working folder",
    )
}

/// The `limit` of the source at `under`: absent, null, or a whole number
/// that a row count holds.
fn limit(o: &Map<String, Value>, under: &str) -> Checked {
    let key = path(under, "limit");
    let fix = format!("use a limit between 1 and {MAX_ROWS}, or leave limit out");
    match o.get("limit") {
        None | Some(Value::Null) => Ok(()),
        Some(Value::Number(n)) if n.as_u64().is_some_and(|n| u32::try_from(n).is_ok()) => Ok(()),
        Some(Value::Number(_)) => Err(IntentError::new(key, "is not a whole number of rows", fix)),
        Some(v) => Err(wrong(&key, v, "limit is a whole number", &fix)),
    }
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;
    use serde_json::json;

    use super::{FILE_KEYS, OMNI_KEYS, SORT_KEYS, SOURCES, WAREHOUSE_KEYS};
    use crate::source::{DataSource, FileSource, OmniSource, Sort, WarehouseSource};

    /// The keys serde reads for `T`, from its own refusal of a key it does
    /// not know.
    fn serde_keys<T: for<'de> Deserialize<'de>>() -> Vec<String> {
        let Err(e) = serde_json::from_value::<T>(json!({ "zz_probe": 1 })) else {
            panic!("a probe key is refused");
        };
        let said = e.to_string();
        let list = said
            .split("expected one of ")
            .nth(1)
            .or_else(|| said.split("expected ").nth(1))
            .unwrap_or_else(|| panic!("{said}"));
        list.split(", ")
            .flat_map(|k| k.split(" or "))
            .map(|k| k.trim_matches('`').to_string())
            .collect()
    }

    /// The lists these checks go by are the keys serde reads, in its order,
    /// so a key added to a source fails here until its check knows it.
    #[test]
    fn the_checked_keys_are_the_keys_serde_reads() {
        assert_eq!(serde_keys::<DataSource>(), SOURCES);
        assert_eq!(serde_keys::<OmniSource>(), OMNI_KEYS);
        assert_eq!(serde_keys::<Sort>(), SORT_KEYS);
        assert_eq!(serde_keys::<WarehouseSource>(), WAREHOUSE_KEYS);
        assert_eq!(serde_keys::<FileSource>(), FILE_KEYS);
    }
}
