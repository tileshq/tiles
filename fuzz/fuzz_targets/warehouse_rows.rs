//! What a data source sends back and the names it is asked for: rows through
//! `Table::from_json_rows`, with the columns asked for or keyed by the first
//! row; Omni topic and field names through their checks and
//! `OmniSource::validate`; and the dbt model names a warehouse query's
//! `{{ ref(...) }}` placeholders give.
//!
//! Input: a JSON object. `rows` (row objects), with `columns` (strings) when
//! present; `names` (strings), each checked as a topic and as a field;
//! `omni`, read as an Omni source; `sql`, read as a warehouse query. No
//! panic; a table holds at most the rows and columns allowed, every row has
//! every column, each column one kind of value, finite numbers only, and no
//! name or text a terminal acts on; a name that passes its check is plain
//! ASCII within its length; a refusal's text carries no character that can
//! drive a terminal or hide text.
#![no_main]

use libfuzzer_sys::fuzz_target;
use serde_json::{Map, Value};
use tiles_intent::source::{
    Cell, ColumnKind, DataError, MAX_COLUMNS, MAX_NAME_CHARS, MAX_ROWS, MAX_TEXT_CHARS, OmniSource,
    Table, WarehouseSource, check_field_name, check_topic_name,
};
use tiles_intent::text::{first_refused, is_unsafe_char};

fn safe(e: &DataError) {
    let text = e.to_string();
    assert!(!text.chars().any(is_unsafe_char), "{text:?}");
}

fn table(rows: &[Value], columns: Option<&[Value]>) {
    let Some(rows) = rows
        .iter()
        .map(|r| r.as_object().cloned())
        .collect::<Option<Vec<Map<String, Value>>>>()
    else {
        return;
    };
    let columns = columns.map(|c| {
        c.iter()
            .filter_map(|n| n.as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    });
    let count = rows.len();
    let table = match Table::from_json_rows(rows, columns.as_deref(), "data.rows") {
        Ok(table) => table,
        Err(e) => return safe(&e),
    };
    assert!(table.rows().len() == count && count <= MAX_ROWS);
    assert!(table.columns().len() <= MAX_COLUMNS);
    if let Some(asked) = &columns {
        let names: Vec<&str> = table.columns().iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, asked.iter().map(String::as_str).collect::<Vec<_>>());
    }
    for column in table.columns() {
        let chars = column.name.chars().count();
        assert!((1..=MAX_NAME_CHARS).contains(&chars), "{column:?}");
        assert!(!column.name.chars().any(is_unsafe_char), "{column:?}");
    }
    for row in table.rows() {
        assert_eq!(row.len(), table.columns().len());
        for (cell, column) in row.iter().zip(table.columns()) {
            let kind = cell.kind();
            assert!(
                kind == ColumnKind::Empty || kind == column.kind,
                "{cell:?} {column:?}"
            );
            match cell {
                Cell::Number(n) => assert!(n.is_finite()),
                Cell::Text(t) => {
                    assert!(t.chars().count() <= MAX_TEXT_CHARS);
                    assert_eq!(first_refused(t), None, "{t:?}");
                }
                Cell::Null | Cell::Bool(_) => {}
            }
        }
    }
}

fn plain_name(name: &str, extra: &[u8]) {
    assert!(
        (1..=MAX_NAME_CHARS).contains(&name.chars().count()),
        "{name:?}"
    );
    assert!(
        name.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || extra.contains(&b)),
        "{name:?}"
    );
}

fn names(names: &[Value]) {
    for name in names.iter().filter_map(Value::as_str) {
        if check_topic_name(name).is_ok() {
            plain_name(name, b"-");
            assert!(!name.starts_with('-'));
        }
        if check_field_name(name).is_ok() {
            plain_name(name, b".[]");
        }
    }
}

fn sql(text: &str) {
    let source = WarehouseSource {
        sql: text.to_owned(),
        target: None,
        limit: None,
    };
    match source.references() {
        Ok(refs) => {
            for r in refs {
                assert!(r.span.end <= text.len() && text.is_char_boundary(r.span.start));
                let model = r.model_name();
                assert!(
                    model
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b)),
                    "{model:?}"
                );
            }
        }
        Err(e) => safe(&e),
    }
}

fuzz_target!(|data: &[u8]| {
    let Ok(sent) = serde_json::from_slice::<Value>(data) else {
        return;
    };
    if let Some(rows) = sent.get("rows").and_then(Value::as_array) {
        let columns = sent.get("columns").and_then(Value::as_array);
        table(rows, columns.map(Vec::as_slice));
    }
    if let Some(list) = sent.get("names").and_then(Value::as_array) {
        names(list);
    }
    if let Some(omni) = sent.get("omni")
        && let Ok(source) = serde_json::from_value::<OmniSource>(omni.clone())
        && let Err(e) = source.validate()
    {
        safe(&e);
    }
    if let Some(text) = sent.get("sql").and_then(Value::as_str) {
        sql(text);
    }
});
