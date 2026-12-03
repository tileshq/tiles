//! The short block: a whole token on the first row, the last and every
//! [`block::ANCHOR_EVERY`]th between, and `[t07]` on the others
//! ([`block::short_lines`]). A model types it in half the time.
//!
//! Only the invisible screen reads it, and only here: the memory terminal
//! writes each short row back as the token it stands for, so everything
//! after it reads one form. A row no whole token vouches for is blank, as
//! another session's is, and never shows its mark.

use super::super::types::{Cell, Text};
use crate::block::{self, SHORT_LEN, TOKEN_LEN};

/// A row that names its place in a block.
#[derive(Clone)]
struct Mark {
    row: usize,
    col: usize,
    /// The block's row, from 1.
    number: u16,
    /// The card and its row count, on a whole token.
    card: Option<(String, u16)>,
}

/// Writes the short rows of a screen of `cols` columns as whole tokens.
pub fn expand(cells: &mut [Cell], cols: usize) {
    if cols < SHORT_LEN {
        return;
    }
    let mut marks: Vec<Mark> = Vec::new();
    let mut short = false;
    // Rows that a token is being typed on, by column.
    let mut typed: Vec<(usize, usize, String)> = Vec::new();
    for (row, line) in cells.chunks(cols).enumerate() {
        // A row with no `[` holds neither form.
        if !line.iter().any(|c| c.text.as_str() == "[") {
            continue;
        }
        let chars = super::super::types::chars(line);
        marks.extend(block::find(&chars).into_iter().map(|t| Mark {
            row,
            col: t.col,
            number: t.row,
            card: Some((t.id, t.rows)),
        }));
        // Alone on its row, as a block's row is: a mark in a sentence is
        // somebody's text.
        let from = chars
            .iter()
            .position(|c| !matches!(c, ' ' | '│' | '┃' | '▎' | '┆'));
        let Some(col) = from.filter(|at| chars[*at] == '[') else {
            continue;
        };
        let end = chars[col..(col + TOKEN_LEN).min(cols)]
            .iter()
            .rposition(|c| *c != ' ')
            .map_or(col, |n| col + n + 1);
        let word: String = chars[col..end].iter().collect();
        if let Some(number) = block::short_row(&word) {
            short = true;
            marks.push(Mark {
                row,
                col,
                number,
                card: None,
            });
        } else if block::short_typed(&word) {
            typed.push((row, col, word));
        }
    }
    if !short && typed.is_empty() {
        return;
    }
    vouch(&mut marks);
    for (n, mark) in marks.iter().enumerate() {
        let at = mark.row * cols + mark.col;
        let room = (cols - mark.col).min(TOKEN_LEN);
        let line = &mut cells[at..at + room];
        if line[0].text.as_str() != "[" || !is_short(line) {
            continue;
        }
        match &mark.card {
            Some((id, rows)) if room == TOKEN_LEN => {
                write(line, &format!("[tile:{id} {:02}/{rows:02}]", mark.number));
            }
            Some(_) => write(line, ""),
            // Two in a row are a block's; one alone may be a footnote.
            None if beside(&marks, n) => write(line, ""),
            None => {}
        }
    }
    for (row, col, word) in typed {
        let above = marks
            .iter()
            .find(|m| m.row + 1 == row && m.col == col)
            .and_then(|m| m.card.as_ref().map(|card| (m.number, card)));
        let Some((number, (id, rows))) = above else {
            continue;
        };
        let digits = &word[2..];
        if number < *rows && format!("{:02}", number + 1).starts_with(digits) {
            let at = row * cols + col;
            let room = (cols - col).min(TOKEN_LEN);
            write(&mut cells[at..at + room], &format!("[tile:{id} {digits}"));
        }
    }
}

/// Whether `line` starts with a short mark and holds nothing after it.
fn is_short(line: &[Cell]) -> bool {
    let word: String = line.iter().map(|c| c.text.as_str()).collect();
    block::short_row(&word).is_some() && line.iter().skip(SHORT_LEN).all(|c| c.text.is_blank())
}

/// Gives each short mark the card of the nearest whole token its numbers
/// lead to, up its column first and then down.
fn vouch(marks: &mut [Mark]) {
    marks.sort_by_key(|m| (m.col, m.row));
    for n in 1..marks.len() {
        if let (Some(card), true) = (marks[n - 1].card.clone(), follows(&marks[n - 1], &marks[n])) {
            marks[n].card.get_or_insert(card);
        }
    }
    for n in (1..marks.len()).rev() {
        if let (Some(card), true) = (marks[n].card.clone(), follows(&marks[n - 1], &marks[n])) {
            marks[n - 1].card.get_or_insert(card);
        }
    }
    // A number past the card's last row is no row of it.
    for m in marks {
        let number = m.number;
        m.card.take_if(|(_, rows)| number > *rows);
    }
}

fn follows(above: &Mark, below: &Mark) -> bool {
    above.col == below.col && above.row + 1 == below.row && above.number + 1 == below.number
}

fn beside(marks: &[Mark], n: usize) -> bool {
    n.checked_sub(1)
        .is_some_and(|p| follows(&marks[p], &marks[n]))
        || marks.get(n + 1).is_some_and(|m| follows(&marks[n], m))
}

/// Writes `text` over `line` in the look of its first cell, blank after it.
fn write(line: &mut [Cell], text: &str) {
    let style = line[0].style;
    let mut chars = text.chars();
    for cell in line {
        let mut next = Cell {
            text: Text::default(),
            style,
            width: 1,
        };
        if let Some(c) = chars.next().filter(|c| *c != ' ') {
            next.text.push(c);
        }
        *cell = next;
    }
}

#[cfg(test)]
#[path = "short_tests.rs"]
mod tests;
