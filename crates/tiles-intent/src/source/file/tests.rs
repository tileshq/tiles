//! The file source's path checks and its CSV, JSON and JSON lines readers
//! (ADR-170): every refusal names a key and a fix and never a value, and
//! hostile text in a cell or a header is refused or dropped, never kept.

use serde_json::Value;

use super::{FileFormat, FileSource, MAX_FILE_BYTES, MAX_PATH_CHARS, read_rows};
use crate::source::{Cell, ColumnKind, MAX_COLUMNS, MAX_NAME_CHARS, MAX_ROWS, MAX_TEXT_CHARS};
use crate::text::is_unsafe_char;

fn csv(text: &str) -> Result<crate::source::Table, super::DataError> {
    read_rows(text.as_bytes(), FileFormat::Csv)
}

fn refusal(result: Result<crate::source::Table, super::DataError>) -> String {
    result.expect_err("refused").to_string()
}

#[test]
fn the_extension_picks_the_format() {
    for (path, format) in [
        ("rows.csv", Some(FileFormat::Csv)),
        ("out/p95.CSV", Some(FileFormat::Csv)),
        ("rows.json", Some(FileFormat::Json)),
        ("rows.jsonl", Some(FileFormat::JsonLines)),
        ("rows.ndjson", None),
        ("rows.tsv", None),
        (".env", None),
        (".csv", None),
        ("rows", None),
        ("rows.csv/", None),
        ("dir.csv/rows", None),
    ] {
        assert_eq!(FileFormat::of(path), format, "{path}");
    }
}

#[test]
fn a_hostile_or_odd_path_is_refused_without_being_echoed() {
    let source = |path: &str| FileSource { path: path.into() };
    for path in [
        "",
        "   ",
        "rows.txt",
        "id_rsa",
        ".env",
        "rows\u{1b}]52;c;eA==\u{7}.csv",
        "rows\u{202e}vsc.csv",
        "rows\0.csv",
    ] {
        let e = source(path).validate().expect_err(path);
        assert_eq!(e.key(), "data.file.path", "{path:?}");
        let text = e.to_string();
        assert!(!text.chars().any(is_unsafe_char), "{text:?}");
        if !path.trim().is_empty() {
            assert!(!text.contains(path), "{text}");
        }
    }
    let long = format!("{}.csv", "a".repeat(MAX_PATH_CHARS));
    assert!(source(&long).validate().is_err());
    let fits = format!("{}.csv", "a".repeat(MAX_PATH_CHARS - 4));
    assert_eq!(source(&fits).validate(), Ok(FileFormat::Csv));
}

#[test]
fn a_csv_reads_numbers_text_and_empty_cells_in_header_order() {
    let table =
        csv("window,p50,p95,host\r\n00:00,12.5,48,web-1\r\n00:05,,51.25,\"web-2, east\"\r\n")
            .expect("table");
    let names: Vec<&str> = table.columns().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["window", "p50", "p95", "host"]);
    let kinds: Vec<ColumnKind> = table.columns().iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds,
        [
            ColumnKind::Text,
            ColumnKind::Number,
            ColumnKind::Number,
            ColumnKind::Text
        ]
    );
    assert_eq!(table.rows()[1][1], Cell::Null);
    assert_eq!(table.rows()[1][2], Cell::Number(51.25));
    assert_eq!(table.rows()[1][3], Cell::Text("web-2, east".into()));
}

#[test]
fn a_csv_quote_holds_commas_doubled_quotes_and_a_bom_is_dropped() {
    let table = csv("\u{feff}name,n\n\"say \"\"hi\"\"\",1\n\"\",2\nplain,3").expect("table");
    assert_eq!(table.columns()[0].name, "name");
    assert_eq!(table.rows()[0][0], Cell::Text("say \"hi\"".into()));
    assert_eq!(table.rows()[1][0], Cell::Null);
    assert_eq!(table.rows()[2][1], Cell::Number(3.0));
}

#[test]
fn only_a_plain_decimal_is_a_number() {
    let numbers = csv("a,b,c,d\n-1.5,+2,3e2,.5\n0,1.,-0.25E-1,9\n").expect("table");
    assert!(
        numbers
            .columns()
            .iter()
            .all(|c| c.kind == ColumnKind::Number)
    );
    // `007` is a code, not seven.
    let text = csv("e,f,g,h\n007,1_000,0x1F,NaN\n00,1e,inf,1 000\n").expect("table");
    assert!(text.columns().iter().all(|c| c.kind == ColumnKind::Text));
}

#[test]
fn a_huge_number_is_refused_not_read_as_infinity() {
    let e = csv("a,b\nx,1e400\n").expect_err("too large");
    assert_eq!(e.key(), "data.file line 2 column 2");
    assert!(e.problem().contains("too large"), "{e}");
}

#[test]
fn a_broken_csv_names_its_line_and_the_fix() {
    for (text, key, said) in [
        ("a,b\n1,2,3\n", "data.file line 2", "3 cells for 2 columns"),
        ("a,b\n1\n", "data.file line 2", "1 cells for 2 columns"),
        ("a,b\n\"1,2\n", "data.file line 2", "never closes"),
        (
            "a,b\n\"1\"x,2\n",
            "data.file line 2",
            "after a closing quote",
        ),
        (
            "a,b\n1\"x,2\n",
            "data.file line 2",
            "does not start with one",
        ),
        ("a,,c\n1,2,3\n", "data.file line 1 column 2", "no name"),
        ("a,b,a\n1,2,3\n", "data.file line 1 column 3", "repeats"),
        ("a,b\n", "data.file", "holds no rows"),
        ("", "data.file", "holds no rows"),
        ("\n\n", "data.file", "holds no rows"),
    ] {
        let e = csv(text).expect_err(text);
        assert_eq!(e.key(), key, "{text:?}");
        assert!(e.problem().contains(said), "{text:?}: {e}");
        assert!(e.fix().len() > 3, "{e}");
    }
}

#[test]
fn a_quoted_line_break_counts_toward_the_line_named() {
    let e = csv("a,b\n\"x\ny\",1\n1,2,3\n").expect_err("ragged");
    assert_eq!(e.key(), "data.file line 4");
}

#[test]
fn blank_lines_are_skipped_and_crlf_cr_and_lf_all_end_a_line() {
    let table = csv("a,b\r\n\r\n1,2\r3,4\n\n5,6").expect("table");
    assert_eq!(table.rows().len(), 3);
}

#[test]
fn a_mixed_column_is_refused_naming_the_line_and_column_not_the_value() {
    let text = "a,b\nx,1\ny,secret-token\n";
    let e = csv(text).expect_err(text);
    assert_eq!(e.key(), "data.file line 3 column 2", "{text:?}");
    assert!(!e.to_string().contains("secret-token"), "{text:?}: {e}");
}

/// A CSV refusal names the line as an editor shows it, from 1 with the
/// header as line 1 and blank lines counted, and the column from 1.
#[test]
fn a_csv_refusal_names_the_line_an_editor_shows_and_the_column() {
    for (text, key, said) in [
        (
            "a,b\nx,1\ny,z\n",
            "data.file line 3 column 2",
            "is text in a number column",
        ),
        (
            "a,b\n\nx,1\n\ny,z\n",
            "data.file line 5 column 2",
            "is text in a number column",
        ),
        (
            "a,b\r\nx,1\r\ny,z\r\n",
            "data.file line 3 column 2",
            "is text in a number column",
        ),
        (
            "\u{feff}a,b\nx,1\ny,z\n",
            "data.file line 3 column 2",
            "is text in a number column",
        ),
        (
            "\n\na,b\nx,1\ny,z\n",
            "data.file line 5 column 2",
            "is text in a number column",
        ),
        (
            "a,b\nx,1\ny\u{7},2\n",
            "data.file line 3 column 1",
            "control character",
        ),
        (
            "a,b\u{7}\nx,1\n",
            "data.file line 1 column 2",
            "has a name that",
        ),
        ("\n\na,,c\n1,2,3\n", "data.file line 3 column 2", "no name"),
    ] {
        let e = csv(text).expect_err(text);
        assert_eq!(e.key(), key, "{text:?}");
        assert!(e.problem().contains(said), "{text:?}: {e}");
    }
    let text = format!("a,b\nx,1\n{},2\n", "y".repeat(MAX_TEXT_CHARS + 1));
    let e = csv(&text).expect_err("too long");
    assert_eq!(e.key(), "data.file line 3 column 1", "key {:?}", e.key());
    assert!(e.problem().contains("over 1000"), "{:?}", e.key());
}

#[test]
fn limits_are_those_of_inline_rows() {
    let header: Vec<String> = (0..=MAX_COLUMNS).map(|i| format!("c{i}")).collect();
    let e = refusal(csv(&format!("{}\n", header.join(","))));
    assert!(e.contains("columns, over 16"), "{e}");
    let rows = format!("n\n{}", "1\n".repeat(MAX_ROWS));
    assert_eq!(csv(&rows).expect("at the limit").rows().len(), MAX_ROWS);
    let over = format!("n\n{}", "1\n".repeat(MAX_ROWS + 1));
    assert!(refusal(csv(&over)).contains("over 10000 rows"));
    let lines = "{\"n\":1}\n".repeat(MAX_ROWS + 1);
    assert!(
        refusal(read_rows(lines.as_bytes(), FileFormat::JsonLines)).contains("over 10000 rows")
    );
    let big = vec![b'a'; MAX_FILE_BYTES + 1];
    for format in [FileFormat::Csv, FileFormat::Json, FileFormat::JsonLines] {
        let e = refusal(read_rows(&big, format));
        assert!(e.contains("byte limit"), "{e}");
    }
}

/// An over-long CSV header name is refused with the name limit as its fix.
#[test]
fn an_over_long_header_column_name_is_told_the_limit() {
    let at = "n".repeat(MAX_NAME_CHARS);
    assert!(csv(&format!("a,{at}\n1,2\n")).is_ok());
    let over = "n".repeat(MAX_NAME_CHARS + 1);
    let e = refusal(csv(&format!("a,{over}\n1,2\n")));
    assert!(
        e.contains("shorten column names to at most 200 characters"),
        "{e}"
    );
    assert!(!e.contains("plain text"), "{e}");
}

#[test]
fn a_long_cell_is_refused_and_one_at_the_limit_is_read() {
    let at = "x".repeat(MAX_TEXT_CHARS);
    assert!(csv(&format!("a\n{at}\n")).is_ok());
    let over = format!("a\n{at}x\n");
    let e = refusal(csv(&over));
    assert!(e.contains("over 1000"), "{e}");
    assert!(!e.contains(&at), "a refusal never echoes the cell");
    let line = format!("{{\"a\": \"{}\"}}\n", "y".repeat(MAX_FILE_BYTES / 2));
    let e = refusal(read_rows(line.as_bytes(), FileFormat::JsonLines));
    assert!(e.len() < 300, "{e}");
}

#[test]
fn bytes_that_are_not_utf8_are_refused() {
    for bytes in [
        &b"a,b\n\xff,1\n"[..],
        b"\xff\xfea\0,\0b\0",
        b"[{\"a\": \"\xc3\x28\"}]",
    ] {
        let e = read_rows(bytes, FileFormat::Json).expect_err("not UTF-8");
        assert!(e.problem().contains("not UTF-8"), "{e}");
    }
}

#[test]
fn json_and_json_lines_read_row_objects() {
    let array = br#"[{"week": "W1", "signups": 412}, {"week": "W2", "signups": null}]"#;
    let table = read_rows(array, FileFormat::Json).expect("array");
    assert_eq!(table.rows().len(), 2);
    assert_eq!(table.column_index("signups"), Some(0));
    let lines = b"{\"week\": \"W1\", \"signups\": 412}\n\n{\"week\": \"W2\", \"signups\": 380}\r\n";
    let table = read_rows(lines, FileFormat::JsonLines).expect("lines");
    assert_eq!(table.rows()[1][0], Cell::Number(380.0));
}

#[test]
fn broken_json_names_where_and_never_what() {
    for (bytes, format, key) in [
        (&br#"{"a": 1}"#[..], FileFormat::Json, "data.file"),
        (br#"[{"a": 1}, 2]"#, FileFormat::Json, "data.file[1]"),
        (
            br#"[{"a": "secret"#,
            FileFormat::Json,
            "data.file line 1 column 14",
        ),
        (
            b"{\"a\": 1}\n{\"a\": \"secret\" oops}\n",
            FileFormat::JsonLines,
            "data.file line 2 column 16",
        ),
        (
            b"{\"a\": 1}\n[1]\n",
            FileFormat::JsonLines,
            "data.file line 2",
        ),
        (
            br#"[{"a": {"nested": "secret"}}]"#,
            FileFormat::Json,
            "data.file[0].a",
        ),
        (br#"[{"a": 1}, {"b": 1}]"#, FileFormat::Json, "data.file[1]"),
    ] {
        let e = read_rows(bytes, format).expect_err("broken");
        assert_eq!(e.key(), key, "{}", String::from_utf8_lossy(bytes));
        assert!(!e.to_string().contains("secret"), "{e}");
    }
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    assert!(read_rows(deep.as_bytes(), FileFormat::Json).is_err());
}

/// The hostile corpus as a CSV cell, a CSV header, a JSON value and a
/// JSON key: control and escape text is refused, format characters in a
/// cell are dropped as in any fetched row, and no refusal carries an
/// unsafe character or the entry.
#[test]
fn hostile_text_in_a_file_is_refused_or_dropped_never_kept() {
    let corpus: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    )))
    .unwrap();
    let entries: Vec<String> = corpus["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert!(entries.len() > 10);
    let quoted = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    for entry in &entries {
        let cell = format!("name,n\n{},1\n", quoted(entry));
        let header = format!("{},n\nx,1\n", quoted(entry));
        let value = serde_json::to_string(&serde_json::json!([{ "name": entry, "n": 1 }])).unwrap();
        let mut keyed = serde_json::Map::new();
        keyed.insert(entry.clone(), "x".into());
        keyed.insert("n".into(), 1.into());
        let key = serde_json::to_string(&[keyed]).unwrap();
        let line = format!("{}\n", serde_json::json!({ "name": entry, "n": 1 }));
        for (bytes, format) in [
            (cell.as_bytes(), FileFormat::Csv),
            (header.as_bytes(), FileFormat::Csv),
            (value.as_bytes(), FileFormat::Json),
            (key.as_bytes(), FileFormat::Json),
            (line.as_bytes(), FileFormat::JsonLines),
        ] {
            match read_rows(bytes, format) {
                Ok(table) => {
                    for column in table.columns() {
                        assert!(!column.name.chars().any(is_unsafe_char), "{entry:?}");
                    }
                    for row in table.rows() {
                        for cell in row {
                            if let Cell::Text(t) = cell {
                                assert!(
                                    t.chars().all(|c| !is_unsafe_char(c) || c == '\u{200d}'),
                                    "{entry:?} kept as {t:?}"
                                );
                            }
                        }
                    }
                }
                Err(e) => {
                    let text = e.to_string();
                    assert!(!text.chars().any(is_unsafe_char), "{entry:?}: {text:?}");
                    assert!(!text.contains(entry.as_str()), "{entry:?}: {text:?}");
                }
            }
        }
    }
}

#[test]
fn raw_control_bytes_in_a_csv_cell_or_header_are_refused() {
    for text in [
        "a,b\nx\u{1b}[2J,1\n",
        "a,b\nx\u{7},1\n",
        "a,b\nx\u{0},1\n",
        "a,b\n\"x\ry\",1\n",
        "a\u{1b}]0;t\u{7},b\nx,1\n",
        "a\u{9b}31m,b\nx,1\n",
        "a,b\nx\ty,1\n",
    ] {
        let e = csv(text).expect_err(text);
        let said = e.to_string();
        assert!(!said.chars().any(is_unsafe_char), "{said:?}");
    }
}

#[test]
fn a_bidi_override_in_a_cell_is_dropped_and_in_a_header_refused() {
    let table = csv("host,n\nweb\u{202e}1,1\n").expect("cell");
    assert_eq!(table.rows()[0][0], Cell::Text("web1".into()));
    assert!(csv("ho\u{202e}st,n\nweb,1\n").is_err());
}
