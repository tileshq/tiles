//! The file source (ADR-170): rows the model wrote to a CSV, JSON or JSON
//! lines file inside the working folder, which Tiles reads itself so the
//! rows never pass through the model's call.
//!
//! This module checks the path's text and reads the file's bytes into a
//! [`Table`]; it opens nothing. `tiles-cli` finds the file inside the
//! working folder, refuses anything that is not a regular file there, and
//! hands the bytes to [`read_rows`]. Tiles never runs a command for a file
//! source.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};

use super::{DataError, MAX_COLUMNS, MAX_ROWS, Spot, Table};
use crate::text::first_unsafe;

/// Most bytes a file source takes: the 2 MB a chart call's own rows may
/// take ([`crate::MAX_PAYLOAD_BYTES`]).
pub const MAX_FILE_BYTES: usize = crate::MAX_PAYLOAD_BYTES;
/// Longest path a file source names, in characters.
pub const MAX_PATH_CHARS: usize = 1_000;

/// The key every refusal of the path names.
const PATH_KEY: &str = "data.file.path";
/// The key every refusal of the file's contents names.
const FILE_KEY: &str = "data.file";

/// Rows in a file inside the working folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileSource {
    /// The file, relative to the working folder, or an absolute path inside
    /// it. Its extension says how it is read: `.csv`, `.json` (one array of
    /// row objects) or `.jsonl` (one row object a line).
    pub path: String,
}

/// How a file's rows are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    /// Comma-separated values with a header line (RFC 4180).
    Csv,
    /// One JSON array of row objects.
    Json,
    /// One JSON row object on each line.
    JsonLines,
}

impl FileFormat {
    /// The format a file name's extension says, case ignored.
    #[must_use]
    pub fn of(path: &str) -> Option<Self> {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let (stem, ext) = name.rsplit_once('.')?;
        if stem.is_empty() {
            return None;
        }
        match ext.to_ascii_lowercase().as_str() {
            "csv" => Some(Self::Csv),
            "json" => Some(Self::Json),
            "jsonl" => Some(Self::JsonLines),
            _ => None,
        }
    }

    /// The format's name as messages print it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Csv => "CSV",
            Self::Json => "JSON",
            Self::JsonLines => "JSON lines",
        }
    }
}

impl FileSource {
    /// Checks the path's text, without touching the file system: not empty,
    /// within [`MAX_PATH_CHARS`], plain text, and a `.csv`, `.json` or
    /// `.jsonl` file. No refusal echoes the path.
    ///
    /// # Errors
    ///
    /// The first problem found, naming the key and the fix.
    pub fn validate(&self) -> Result<FileFormat, DataError> {
        let chars = self.path.chars().count();
        if self.path.trim().is_empty() {
            return Err(DataError::new(
                PATH_KEY,
                "is empty",
                "name a CSV, JSON or JSON lines file inside the working folder",
            ));
        }
        if chars > MAX_PATH_CHARS {
            return Err(DataError::new(
                PATH_KEY,
                format!("is {chars} characters, over {MAX_PATH_CHARS}"),
                "name the file by a shorter path inside the working folder",
            ));
        }
        if first_unsafe(&self.path).is_some() {
            return Err(DataError::new(
                PATH_KEY,
                "holds a control or invisible character",
                "name the file in plain text",
            ));
        }
        FileFormat::of(&self.path).ok_or_else(|| {
            DataError::new(
                PATH_KEY,
                "is not a .csv, .json or .jsonl file",
                "write the rows to a file with one of those extensions",
            )
        })
    }
}

/// The rows of a file's `bytes`, read as `format` says, checked as fetched
/// rows are ([`Table::from_json_rows`]): at most [`MAX_ROWS`] rows and
/// [`MAX_COLUMNS`] columns, one kind of value a column, finite numbers,
/// plain text within its limit with its format characters dropped. A CSV
/// cell that is a plain decimal number is a number, an empty one is null,
/// and any other is text.
///
/// # Errors
///
/// The first problem found, never a value: a CSV refusal names the file line
/// (from 1, the header being line 1) and the column (from 1), and a JSON or
/// JSON lines refusal names the line (from 1) or the row object (from 0).
pub fn read_rows(bytes: &[u8], format: FileFormat) -> Result<Table, DataError> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_big(bytes.len()));
    }
    let text = std::str::from_utf8(bytes).map_err(|e| {
        DataError::new(
            FILE_KEY,
            format!("is not UTF-8 text (byte {})", e.valid_up_to()),
            "save the file as UTF-8",
        )
    })?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let table = match format {
        FileFormat::Csv => csv(text)?,
        FileFormat::Json => json_array(text)?,
        FileFormat::JsonLines => json_lines(text)?,
    };
    if table.rows().is_empty() {
        return Err(DataError::new(
            FILE_KEY,
            "holds no rows",
            match format {
                FileFormat::Csv => "write a header line and at least one row under it",
                FileFormat::Json | FileFormat::JsonLines => "write at least one row object",
            },
        ));
    }
    Ok(table)
}

/// The refusal of a file of `bytes` bytes, over [`MAX_FILE_BYTES`].
#[must_use]
pub fn too_big(bytes: usize) -> DataError {
    DataError::new(
        FILE_KEY,
        format!("is {bytes} bytes, over the {MAX_FILE_BYTES} byte limit"),
        "aggregate the rows or keep only the columns the chart uses",
    )
}

fn too_many_rows() -> DataError {
    DataError::new(
        FILE_KEY,
        format!("has over {MAX_ROWS} rows"),
        "aggregate the rows first",
    )
}

/// A CSV file: a header line naming the columns, then one line a row.
fn csv(text: &str) -> Result<Table, DataError> {
    let mut records = Records::new(text);
    let Some((header_line, header)) = records.next().transpose()? else {
        return Table::from_json_rows(Vec::new(), None, FILE_KEY);
    };
    if header.len() > MAX_COLUMNS {
        return Err(DataError::new(
            FILE_KEY,
            format!("has {} columns, over {MAX_COLUMNS}", header.len()),
            "keep only the columns the chart uses",
        ));
    }
    for (i, name) in header.iter().enumerate() {
        if name.trim().is_empty() {
            return Err(DataError::new(
                &format!("{FILE_KEY} line {header_line} column {}", i + 1),
                "has no name in the header line",
                "name every column in the first line",
            ));
        }
        if header[..i].contains(name) {
            return Err(DataError::new(
                &format!("{FILE_KEY} line {header_line} column {}", i + 1),
                "repeats an earlier column's name",
                "name each column once in the first line",
            ));
        }
    }
    let mut rows = Vec::new();
    let mut lines = Vec::new();
    for record in records {
        let (line, cells) = record?;
        if rows.len() == MAX_ROWS {
            return Err(too_many_rows());
        }
        if cells.len() != header.len() {
            return Err(DataError::new(
                &format!("{FILE_KEY} line {line}"),
                format!("has {} cells for {} columns", cells.len(), header.len()),
                "give every row one cell per column, quoting a cell that holds a comma",
            ));
        }
        let mut row = Map::new();
        for (c, (name, cell)) in header.iter().zip(cells).enumerate() {
            row.insert(name.clone(), csv_value(cell, line, c)?);
        }
        rows.push(row);
        lines.push(line);
    }
    Table::from_json_rows_keyed(rows, Some(&header), FILE_KEY, |spot| match spot {
        Spot::Name(c) => format!("{FILE_KEY} line {header_line} column {}", c + 1),
        Spot::Row(r) => format!("{FILE_KEY} line {}", lines[r]),
        Spot::Cell(r, c, _) => format!("{FILE_KEY} line {} column {}", lines[r], c + 1),
    })
}

/// One CSV cell's value: null when empty, a number when it is a plain
/// decimal number, else text.
fn csv_value(cell: String, line: usize, column: usize) -> Result<Value, DataError> {
    if cell.is_empty() {
        return Ok(Value::Null);
    }
    let trimmed = cell.trim_matches(' ');
    if is_decimal(trimmed) {
        let n: f64 = trimmed.parse().unwrap_or(f64::INFINITY);
        return Number::from_f64(n).map(Value::Number).ok_or_else(|| {
            DataError::new(
                &format!("{FILE_KEY} line {line} column {}", column + 1),
                "holds a number too large to read",
                "write the values in a larger unit, such as millions",
            )
        });
    }
    Ok(Value::String(cell))
}

/// Whether `s` is a plain decimal number: an optional sign, digits with
/// an optional fraction, and an optional exponent. A whole part of more
/// than one digit that starts with `0` (`007`, a code) is not one.
fn is_decimal(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = usize::from(matches!(b.first(), Some(b'-' | b'+')));
    let whole = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    if whole > 1 && b[i] == b'0' {
        return false;
    }
    i += whole;
    let mut fraction = 0;
    if b.get(i) == Some(&b'.') {
        i += 1;
        fraction = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        i += fraction;
    }
    if whole + fraction == 0 {
        return false;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        i += usize::from(matches!(b.get(i), Some(b'-' | b'+')));
        let exponent = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        if exponent == 0 {
            return false;
        }
        i += exponent;
    }
    i == b.len()
}

/// The records of a CSV text, each with the line it starts on (from 1):
/// cells split at commas, a quoted cell holding commas and doubled quotes.
/// A line break inside a quoted cell is kept here, so the cell is refused
/// like any control character when its row is checked. Lines end in LF,
/// CRLF or CR. Blank lines are skipped.
struct Records<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    line: usize,
}

impl<'a> Records<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            chars: text.chars().peekable(),
            line: 1,
        }
    }

    fn fail(line: usize, problem: &str, fix: &str) -> DataError {
        DataError::new(&format!("{FILE_KEY} line {line}"), problem, fix)
    }

    /// The next record, or `None` at the end of the text.
    fn record(&mut self) -> Option<Result<(usize, Vec<String>), DataError>> {
        loop {
            let start = self.line;
            let mut cells = Vec::new();
            let mut cell = String::new();
            let mut quoted = false;
            let mut closed = false;
            let mut seen = false;
            loop {
                let Some(c) = self.chars.next() else {
                    if quoted && !closed {
                        return Some(Err(Self::fail(
                            start,
                            "opens a quote that never closes",
                            "close every quoted cell with a quote",
                        )));
                    }
                    if !seen {
                        return None;
                    }
                    cells.push(cell);
                    return Some(Ok((start, cells)));
                };
                seen = true;
                if quoted && !closed {
                    match c {
                        '"' if self.chars.peek() == Some(&'"') => {
                            self.chars.next();
                            cell.push('"');
                        }
                        '"' => closed = true,
                        c => {
                            if c == '\n' || (c == '\r' && self.chars.peek() != Some(&'\n')) {
                                self.line += 1;
                            }
                            cell.push(c);
                        }
                    }
                    continue;
                }
                match c {
                    ',' => {
                        cells.push(std::mem::take(&mut cell));
                        quoted = false;
                        closed = false;
                    }
                    '\r' | '\n' => {
                        if c == '\r' && self.chars.peek() == Some(&'\n') {
                            self.chars.next();
                        }
                        self.line += 1;
                        break;
                    }
                    '"' if cell.is_empty() && !quoted => quoted = true,
                    _ if closed => {
                        return Some(Err(Self::fail(
                            self.line,
                            "has text after a closing quote",
                            "quote the whole cell, doubling each quote inside it",
                        )));
                    }
                    '"' => {
                        return Some(Err(Self::fail(
                            self.line,
                            "has a quote inside a cell that does not start with one",
                            "quote the whole cell, doubling each quote inside it",
                        )));
                    }
                    c => cell.push(c),
                }
            }
            if cells.is_empty() && cell.is_empty() && !quoted {
                continue;
            }
            cells.push(cell);
            return Some(Ok((start, cells)));
        }
    }
}

impl Iterator for Records<'_> {
    type Item = Result<(usize, Vec<String>), DataError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.record()
    }
}

/// Where in a JSON text serde stopped, as a refusal's key, with no part
/// of the text itself.
fn json_error(e: &serde_json::Error, line_offset: usize) -> DataError {
    let what = match e.classify() {
        serde_json::error::Category::Eof => "ends before its JSON does",
        _ => "is not valid JSON",
    };
    DataError::new(
        &format!(
            "{FILE_KEY} line {} column {}",
            e.line() + line_offset,
            e.column()
        ),
        what,
        "write plain JSON, as a JSON tool writes it",
    )
}

/// One JSON array of row objects.
fn json_array(text: &str) -> Result<Table, DataError> {
    let value: Value = serde_json::from_str(text).map_err(|e| json_error(&e, 0))?;
    let Value::Array(items) = value else {
        return Err(DataError::new(
            FILE_KEY,
            "is not one JSON array",
            "write the rows as one array of objects, or name a .jsonl file with one object a line",
        ));
    };
    if items.len() > MAX_ROWS {
        return Err(too_many_rows());
    }
    let mut rows = Vec::with_capacity(items.len());
    for (r, item) in items.into_iter().enumerate() {
        match item {
            Value::Object(row) => rows.push(row),
            _ => {
                return Err(DataError::new(
                    &format!("{FILE_KEY}[{r}]"),
                    "is not an object",
                    "write each row as an object keyed by column name",
                ));
            }
        }
    }
    Table::from_json_rows(rows, None, FILE_KEY)
}

/// One JSON row object a line; blank lines are skipped.
fn json_lines(text: &str) -> Result<Table, DataError> {
    let mut rows = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        if rows.len() == MAX_ROWS {
            return Err(too_many_rows());
        }
        match serde_json::from_str::<Value>(line).map_err(|e| json_error(&e, i))? {
            Value::Object(row) => rows.push(row),
            _ => {
                return Err(DataError::new(
                    &format!("{FILE_KEY} line {}", i + 1),
                    "is not an object",
                    "write each row as an object keyed by column name, one a line",
                ));
            }
        }
    }
    Table::from_json_rows(rows, None, FILE_KEY)
}

#[cfg(test)]
mod tests;
