//! A file source's bytes as a CSV, JSON or JSON lines file holds them:
//! `tiles_intent::source::read_rows`, the reader behind `data.file`
//! (ADR-170). Its first byte picks the format. No panic; a refusal's text
//! never carries a character that can drive a terminal or hide text; and
//! a table it reads keeps the limits rows have (rows, columns, plain text)
//! with one cell a column in every row.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tiles_intent::source::{Cell, FileFormat, MAX_COLUMNS, MAX_ROWS, MAX_TEXT_CHARS, read_rows};
use tiles_intent::text::is_unsafe_char;

fuzz_target!(|data: &[u8]| {
    let Some((&first, bytes)) = data.split_first() else {
        return;
    };
    let format = match first % 3 {
        0 => FileFormat::Csv,
        1 => FileFormat::Json,
        _ => FileFormat::JsonLines,
    };
    match read_rows(bytes, format) {
        Err(e) => {
            let text = e.to_string();
            assert!(!text.chars().any(is_unsafe_char), "{text:?}");
        }
        Ok(table) => {
            assert!(!table.rows().is_empty());
            assert!(table.rows().len() <= MAX_ROWS);
            assert!(table.columns().len() <= MAX_COLUMNS);
            for column in table.columns() {
                assert!(
                    !column.name.chars().any(is_unsafe_char),
                    "{:?}",
                    column.name
                );
            }
            for row in table.rows() {
                assert_eq!(row.len(), table.columns().len());
                for cell in row {
                    match cell {
                        Cell::Text(t) => {
                            assert!(t.chars().count() <= MAX_TEXT_CHARS);
                            assert!(
                                t.chars().all(|c| !is_unsafe_char(c) || c == '\u{200d}'),
                                "{t:?}"
                            );
                        }
                        Cell::Number(n) => assert!(n.is_finite()),
                        Cell::Null | Cell::Bool(_) => {}
                    }
                }
            }
        }
    }
});
