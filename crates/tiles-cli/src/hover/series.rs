//! The series a card draws, and a card without some of them: shared by the
//! pane's legend (ADR-065) and the legend of a card in the conversation
//! (ADR-173).

use std::collections::BTreeSet;

use tiles_intent::{Cell, Intent};

/// The distinct labels of `intent`'s series column, in row order. On a
/// card with a line of its own, a row that gives only the line's value is
/// no series.
#[must_use]
pub fn series(intent: &Intent) -> Vec<String> {
    let Some(c) = intent.column("series") else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    for row in &intent.table.rows {
        if only_line(intent, row) {
            continue;
        }
        let label = row.get(c).map(Cell::label).unwrap_or_default();
        if !seen.contains(&label) {
            seen.push(label);
        }
    }
    seen
}

/// The series a legend entry drawn as `label` names on `intent`: the one
/// with that name, or the one name a label cut with an ellipsis begins.
#[must_use]
pub fn legend_series(intent: &Intent, label: &str) -> Option<String> {
    let names = series(intent);
    if let Some(exact) = names.iter().find(|n| *n == label) {
        return Some(exact.clone());
    }
    let stem = label.strip_suffix('…')?;
    let mut starts = names.iter().filter(|n| n.starts_with(stem));
    match (starts.next(), starts.next()) {
        (Some(one), None) => Some(one.clone()),
        _ => None,
    }
}

/// Whether `row` gives `intent`'s line a value and its columns none.
fn only_line(intent: &Intent, row: &[Cell]) -> bool {
    let number = |role| {
        intent
            .column(role)
            .and_then(|c| row.get(c))
            .is_some_and(|v| matches!(v, Cell::Number(_)))
    };
    intent.column("line").is_some() && !number("y")
}

/// `intent` without the rows of the series `names`, and without the
/// highlights only those rows held. On a card with a line of its own, a
/// hidden row that carries the line's value keeps it, with no column, and a
/// highlight naming the line stays.
#[must_use]
pub fn without(intent: &Intent, names: &BTreeSet<String>) -> Intent {
    let Some(c) = intent.column("series") else {
        return intent.clone();
    };
    let mut out = intent.clone();
    let line = intent.column("line");
    let y = intent.column("y");
    out.table.rows.retain_mut(|r| {
        if r.get(c).is_none_or(|cell| !names.contains(&cell.label())) {
            return true;
        }
        let keeps = line.is_some_and(|l| matches!(r.get(l), Some(Cell::Number(_))));
        if keeps {
            for i in [Some(c), y].into_iter().flatten() {
                if let Some(cell) = r.get_mut(i) {
                    *cell = Cell::Null;
                }
            }
        }
        keeps
    });
    out.highlight.retain(|h| {
        (line.is_some() && intent.fields.get("line") == Some(h))
            || !names.contains(h)
                && out
                    .table
                    .rows
                    .iter()
                    .any(|r| r.iter().any(|v| v.label() == *h))
    });
    out
}
