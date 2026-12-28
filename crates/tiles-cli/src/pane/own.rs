//! Asking before a file runs its queries, and saying what a saved file
//! holds (ADR-198).
//!
//! Opening a saved dashboard or a chart call file asks Omni or a warehouse
//! for its rows with the login of whoever opens it. A file from someone
//! else therefore runs their queries as you. Every save notes the file's
//! SHA-256 and the dashboard's id in Tiles' state folder ([`Own`]); a
//! dashboard whose bytes are not noted there was saved elsewhere or
//! changed since, and [`admit`] shows what it would ask and waits for a
//! yes before the screen is taken and before anything is asked for. Nothing notes a chart call file, so [`admit_call`] asks the same
//! at every open. With no terminal to ask on either refuses. A file whose
//! rows are all in it, or in a data file on this machine, asks nothing, so
//! it opens without the question.
//!
//! [`holds`] is the list a save prints: the titles and notes that are in
//! the file, how many typed rows travel with it, and that no fetched row,
//! host or key does.

use std::fmt::Write as _;
use std::io::Read as _;
use std::path::PathBuf;

use tiles_intent::document::{Card, Document};
use tiles_intent::source::{DEFAULT_OMNI_LIMIT, DataSource, OmniSource, WarehouseSource};
use tiles_term::sanitize;

/// The file in Tiles' state folder that lists the dashboards saved here.
const FILE: &str = "saved-dashboards";
/// Most saves it lists; the oldest go first.
const MOST: usize = 512;
/// Most bytes read from it: every line is 98 bytes.
const MAX_BYTES: u64 = 64 * 1024;
/// Most characters of a title, a name or a note shown on one line.
const MAX_SHOWN: usize = 200;

/// Where the list of dashboards saved on this machine is kept: beside the
/// update check's state, never in the card cache, which `tiles cache
/// clear` empties.
#[must_use]
pub fn path(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    Some(crate::update::state_path(env)?.parent()?.join(FILE))
}

/// The dashboards Tiles saved on this machine: one line a save, the
/// file's SHA-256 and the dashboard's id.
#[derive(Debug, Clone, Default)]
pub struct Own {
    path: Option<PathBuf>,
}

/// What [`Own`] says of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Known {
    /// These bytes were saved here.
    Saved,
    /// The dashboard was saved here, with other bytes: it changed since.
    Changed,
    /// Nothing saved here has this id.
    Elsewhere,
}

fn hash(text: &str) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, text.as_bytes());
    digest.as_ref().iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

impl Own {
    /// The list kept in the file at `path`; with none, nothing is noted
    /// and every file with a query is asked about.
    #[must_use]
    pub fn at(path: Option<PathBuf>) -> Self {
        Self { path }
    }

    /// The lines of the list that read as one: a hash and an id.
    fn lines(&self) -> Vec<(String, String)> {
        let Some(path) = &self.path else {
            return Vec::new();
        };
        let mut bytes = Vec::new();
        let read =
            std::fs::File::open(path).and_then(|f| f.take(MAX_BYTES).read_to_end(&mut bytes));
        if read.is_err() {
            return Vec::new();
        }
        let hex = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit());
        String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|line| line.split_once(' '))
            .filter(|(hash, id)| hex(hash, 64) && hex(id, 32))
            .map(|(hash, id)| (hash.to_string(), id.to_string()))
            .collect()
    }

    /// Notes that Tiles saved `text`, dashboard `id`, on this machine.
    ///
    /// # Errors
    ///
    /// When the list cannot be written; the dashboard is saved all the
    /// same, and opening it asks first.
    pub fn saved(&self, text: &str, id: &str) -> Result<(), String> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let hash = hash(text);
        let mut lines = self.lines();
        lines.retain(|(h, _)| *h != hash);
        lines.push((hash, id.to_string()));
        let from = lines.len().saturating_sub(MOST);
        let text = lines[from..].iter().fold(String::new(), |mut s, (h, id)| {
            let _ = writeln!(s, "{h} {id}");
            s
        });
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| {
                format!(
                    "cannot make {}: {e}",
                    sanitize::line(&dir.display().to_string(), 400)
                )
            })?;
        }
        crate::write_atomic_mode(path, text.as_bytes(), super::saved::MODE)
    }

    /// Whether `text`, dashboard `id`, was saved here.
    #[must_use]
    pub fn knows(&self, text: &str, id: &str) -> Known {
        let hash = hash(text);
        let lines = self.lines();
        if lines.iter().any(|(h, _)| *h == hash) {
            Known::Saved
        } else if lines.iter().any(|(_, known)| known == id) {
            Known::Changed
        } else {
            Known::Elsewhere
        }
    }
}

/// The cards of `doc` in the order the pane shows them.
fn placed(doc: &Document) -> Vec<&Card> {
    doc.layout
        .iter()
        .flatten()
        .filter_map(|id| doc.cards.iter().find(|c| &c.id == id))
        .collect()
}

fn shown(text: &str) -> String {
    sanitize::line(text, MAX_SHOWN)
}

fn titled(title: Option<&str>) -> String {
    title
        .filter(|t| !t.is_empty())
        .map_or_else(|| "(no title)".to_string(), shown)
}

fn title(card: &Card) -> String {
    titled(card.intent.get("title").and_then(serde_json::Value::as_str))
}

fn rows(n: usize) -> String {
    if n == 1 {
        "1 row".to_string()
    } else {
        format!("{n} rows")
    }
}

fn most(limit: Option<u32>) -> u32 {
    limit.unwrap_or(DEFAULT_OMNI_LIMIT)
}

/// The line that says what an Omni query asks for.
fn omni_asks(omni: &OmniSource) -> String {
    let fields: Vec<String> = omni.fields.iter().map(|f| shown(f)).collect();
    let mut line = format!(
        "Omni topic {}; fields {}",
        shown(&omni.topic),
        fields.join(", ")
    );
    if !omni.sorts.is_empty() {
        let sorts: Vec<String> = omni
            .sorts
            .iter()
            .map(|s| {
                let way = if s.desc { " (largest first)" } else { "" };
                format!("{}{way}", shown(&s.field))
            })
            .collect();
        let _ = write!(line, "; sorted by {}", sorts.join(", "));
    }
    let _ = write!(line, "; at most {} rows", most(omni.limit));
    line
}

/// The lines that say what a warehouse query asks for: the first names
/// it, the rest are its whole text.
fn warehouse_asks(sql: &WarehouseSource) -> Vec<String> {
    let build = sql
        .target
        .as_deref()
        .map(|t| format!(" on the dbt build {}", shown(t)))
        .unwrap_or_default();
    let mut lines = vec![format!(
        "a warehouse query{build}, at most {} rows:",
        most(sql.limit)
    )];
    // The whole query, however long: a yes is to all of it.
    lines.extend(sanitize::lines(&sql.sql).lines().map(str::to_string));
    lines
}

/// What card `card` asks a source for, as lines: the first names its
/// source, any after it are a warehouse query's text. Every string from
/// the file is made printable ([`sanitize`]).
fn asks(card: &Card) -> Vec<String> {
    let Some(query) = &card.query else {
        let typed = card.rows.as_ref().map_or(0, Vec::len);
        return vec![format!("{} in the file, nothing asked", rows(typed))];
    };
    let of = |key: &str| query.get(key).cloned();
    if let Some(Ok(omni)) = of("omni").map(serde_json::from_value::<OmniSource>) {
        return vec![omni_asks(&omni)];
    }
    if let Some(Ok(sql)) = of("warehouse").map(serde_json::from_value::<WarehouseSource>) {
        return warehouse_asks(&sql);
    }
    let text = serde_json::Value::Object(query.clone()).to_string();
    vec![format!("a query: {}", tiles_intent::text::sanitize(&text))]
}

/// [`asks`] for a card of a chart call, as the chart tool reads it.
fn source_asks(data: &DataSource) -> Vec<String> {
    match data {
        DataSource::Omni(omni) => vec![omni_asks(omni)],
        DataSource::Warehouse(sql) => warehouse_asks(sql),
        DataSource::Rows(typed) => {
            vec![format!("{} in the file, nothing asked", rows(typed.len()))]
        }
        DataSource::File(_) => vec!["rows from a data file on this machine, nothing asked".into()],
    }
}

/// What a file asked about is: a saved dashboard, with what [`Own`] says
/// of it, or a chart call, which nothing notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Dashboard(Known),
    Call,
}

/// What a file asks its sources for: the dashboard's title, each card's
/// title with the lines that say what it asks, and how many cards ask
/// Omni or a warehouse.
struct Asked {
    title: Option<String>,
    cards: Vec<(String, Vec<String>)>,
    queries: usize,
}

impl Asked {
    fn of_document(doc: &Document) -> Self {
        Self {
            title: doc.title.clone(),
            cards: placed(doc)
                .into_iter()
                .map(|card| (title(card), asks(card)))
                .collect(),
            queries: doc.cards.iter().filter(|c| c.query.is_some()).count(),
        }
    }

    /// The chart call `json` as the chart tool reads it; `None` where it
    /// refuses the call, which then asks no source for anything.
    fn of_call(json: &str) -> Option<Self> {
        let (title, cards) = tiles_mcp::card::call_requests(json).ok()?;
        Some(Self {
            title,
            queries: cards
                .iter()
                .filter(|r| r.omni().is_some() || r.warehouse().is_some())
                .count(),
            cards: cards
                .iter()
                .map(|r| (titled(Some(&r.title)), source_asks(&r.data)))
                .collect(),
        })
    }

    /// What is shown before the file shown as `file` is opened: why it is
    /// asked about, and what opening it asks of Omni or a warehouse, card
    /// by card. The question's own last line is not in it.
    fn question(&self, file: &str, kind: Kind) -> Vec<String> {
        let file = shown(file);
        let (why, whose) = match kind {
            Kind::Dashboard(Known::Changed) => (
                format!("tiles pane: {file} was changed after Tiles saved it on this machine."),
                "saved",
            ),
            Kind::Dashboard(Known::Saved | Known::Elsewhere) => (
                format!("tiles pane: {file} was not saved by Tiles on this machine."),
                "saved",
            ),
            Kind::Call => (
                format!("tiles pane: {file} is a chart call, and Tiles cannot tell who wrote it."),
                "wrote",
            ),
        };
        let mut out = vec![
            why,
            format!(
                "Opening it asks for these rows with your own Omni or warehouse login, not with \
                 the login of whoever {whose} it:"
            ),
        ];
        if let Some(title) = &self.title {
            out.push(format!("  dashboard: {}", shown(title)));
        }
        for (i, (title, lines)) in self.cards.iter().enumerate() {
            let mut lines = lines.iter();
            let first = lines.next().map_or("", String::as_str);
            out.push(format!("  card {}, {title}: {first}", i + 1));
            out.extend(lines.map(|line| format!("      {line}")));
        }
        out
    }

    /// Whether the file shown as `file` may be opened: at once when it
    /// asks no source for anything, else only after `ask`, given the
    /// question, answers `y` or `yes`.
    fn admit(&self, file: &str, kind: Kind, ask: Option<Ask<'_>>) -> Result<bool, String> {
        if self.queries == 0 {
            return Ok(true);
        }
        let Some(ask) = ask else {
            let them = if self.queries == 1 {
                "1 query".to_string()
            } else {
                format!("{} queries", self.queries)
            };
            let what = match kind {
                Kind::Dashboard(_) => "was not saved by Tiles on this machine as it is",
                Kind::Call => "is a chart call",
            };
            return Err(format!(
                "{} {what}, and opening it runs {them} with your login; open it from a \
                 terminal, which shows them and asks first",
                shown(file)
            ));
        };
        let mut asked = self.question(file, kind).join("\n");
        asked.push('\n');
        asked.push_str(ASKS);
        let answer = ask(&asked).unwrap_or_default();
        Ok(matches!(
            answer.trim().to_ascii_lowercase().as_str(),
            "y" | "yes"
        ))
    }
}

/// The question's last line, which the answer is typed after.
pub const ASKS: &str = "Open it and ask for these rows? [y/N] ";
/// What is said after any answer but yes.
pub const NOT_OPENED: &str = "tiles pane: not opened, and nothing was asked for";

/// What asks the person: given the question, the line they typed, or
/// `None` where nothing could be read.
pub type Ask<'a> = &'a mut dyn FnMut(&str) -> Option<String>;

/// Whether `doc`, read as `text` from the file shown as `file`, may be
/// opened: at once when it asks no source for anything or `own` holds
/// these bytes, else only after `ask`, given what it would ask, answers
/// `y` or `yes`.
///
/// # Errors
///
/// With no `ask`, which is no terminal to ask on: the file is not opened.
pub fn admit(
    doc: &Document,
    file: &str,
    text: &str,
    own: &Own,
    ask: Option<Ask<'_>>,
) -> Result<bool, String> {
    let asked = Asked::of_document(doc);
    if asked.queries == 0 {
        return Ok(true);
    }
    match own.knows(text, &doc.id) {
        Known::Saved => Ok(true),
        known => asked.admit(file, Kind::Dashboard(known), ask),
    }
}

/// Whether the chart call `json`, read from the file shown as `file`, may
/// be opened: at once when it asks no source for anything, else only after
/// `ask` answers `y` or `yes` to what its cards ask Omni or a warehouse
/// for. Nothing notes a chart call as saved here and a yes is not kept, so
/// every open asks. A call the chart tool refuses asks no source either.
///
/// # Errors
///
/// With no `ask`, which is no terminal to ask on: the file is not opened.
pub fn admit_call(json: &str, file: &str, ask: Option<Ask<'_>>) -> Result<bool, String> {
    Asked::of_call(json).map_or(Ok(true), |asked| asked.admit(file, Kind::Call, ask))
}

/// What the file of `doc` holds, as the lines a save prints under the one
/// that names the file: the titles and notes in it, how many rows the call
/// typed travel with it, and what never does.
#[must_use]
pub fn holds(doc: &Document) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(title) = &doc.title {
        let note = doc
            .note
            .as_deref()
            .map(|n| format!("; note: {}", shown(n)))
            .unwrap_or_default();
        out.push(format!("  the heading: {}{note}", shown(title)));
    }
    let text = |card: &Card, key: &str| {
        card.intent
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(shown)
    };
    let mut typed = 0;
    for (i, card) in placed(doc).into_iter().enumerate() {
        let mut line = format!("  card {}: {}", i + 1, title(card));
        for (key, name) in [("subtitle", "subtitle"), ("note", "note")] {
            if let Some(said) = text(card, key) {
                let _ = write!(line, "; {name}: {said}");
            }
        }
        match (&card.rows, &card.query) {
            (Some(rows), _) => {
                typed += rows.len();
                let _ = write!(line, " ({} typed in the call)", self::rows(rows.len()));
            }
            (None, Some(query)) if query.contains_key("warehouse") => {
                line.push_str(" (its warehouse query, no rows)");
            }
            (None, _) => line.push_str(" (its Omni query, no rows)"),
        }
        out.push(line);
    }
    out.push(format!(
        "  {} the call typed, in all; no fetched row, no host and no key",
        rows(typed)
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::{ASKS, Asked, Kind, Known, Own, admit, holds};
    use tiles_intent::document::Document;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    /// An Omni card, a warehouse card and a typed one, under a heading.
    fn call() -> serde_json::Value {
        serde_json::json!({"v":1,"form":"column","title":"July was the busiest month",
            "claim":{"kind":"rank","tone":"good"},
            "fields":{"x":"orders.created_at[month]","y":"orders.count"},
            "data":{"omni":{"topic":"orders",
                "fields":["orders.created_at[month]","orders.count"],
                "sorts":[{"field":"orders.count","desc":true}],"limit":6}},
            "row":[
                {"form":"column","title":"Refunds rose in March",
                 "claim":{"kind":"trend","tone":"bad"},"fields":{"x":"month","y":"refunds"},
                 "data":{"warehouse":{"sql":"SELECT month, refunds\nFROM `shop.sales.refunds`",
                    "limit":12}}},
                {"form":"column","title":"Germany places the most orders",
                 "subtitle":"Orders by region",
                 "claim":{"kind":"rank","tone":"good"},"fields":{"x":"region","y":"orders"},
                 "data":{"rows":[{"region":"Germany","orders":5},{"region":"France","orders":3}]}}
            ],
            "dashboard":{"title":"Orders","note":"Three cards"}})
    }

    /// What is shown before `doc`, read from the file shown as `file`, is
    /// opened.
    fn question(doc: &Document, file: &str, known: Known) -> Vec<String> {
        Asked::of_document(doc).question(file, Kind::Dashboard(known))
    }

    fn doc() -> Document {
        Document::from_call(&call().to_string(), ID).unwrap()
    }

    fn list(name: &str) -> (std::path::PathBuf, Own) {
        let dir = std::env::temp_dir().join(format!("tiles-own-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        (
            dir.clone(),
            Own::at(Some(dir.join("state").join("saved-dashboards"))),
        )
    }

    // ADR-198: the question names the dashboard, every card's source, the
    // Omni topic, fields, sorts and limit, and a warehouse query's whole
    // text, and says whose login answers.
    #[test]
    fn the_question_shows_what_the_file_asks_and_with_whose_login() {
        let lines = question(&doc(), "weekly.tiles", Known::Elsewhere);
        assert_eq!(
            lines,
            [
                "tiles pane: weekly.tiles was not saved by Tiles on this machine.",
                "Opening it asks for these rows with your own Omni or warehouse login, not \
                 with the login of whoever saved it:",
                "  dashboard: Orders",
                "  card 1, July was the busiest month: Omni topic orders; fields \
                 orders.created_at[month], orders.count; sorted by orders.count (largest \
                 first); at most 6 rows",
                "  card 2, Refunds rose in March: a warehouse query, at most 12 rows:",
                "      SELECT month, refunds",
                "      FROM `shop.sales.refunds`",
                "  card 3, Germany places the most orders: 2 rows in the file, nothing asked",
            ]
        );
        let changed = question(&doc(), "weekly.tiles", Known::Changed);
        assert_eq!(
            changed[0],
            "tiles pane: weekly.tiles was changed after Tiles saved it on this machine."
        );
    }

    // ADR-198: a file Tiles saved here opens without the question; the same
    // dashboard with other bytes, or one from elsewhere, is asked about;
    // only `y` or `yes` opens it; and with no terminal it is refused.
    #[test]
    fn own_file_opens_without_asking_and_an_edited_or_unknown_one_asks() {
        let (dir, own) = list("admit");
        let doc = doc();
        let text = doc.to_json();
        let mut never = |_: &str| -> Option<String> { panic!("asked") };
        assert_eq!(own.knows(&text, ID), Known::Elsewhere);
        own.saved(&text, ID).unwrap();
        assert_eq!(own.knows(&text, ID), Known::Saved);
        assert_eq!(
            admit(&doc, "own.tiles", &text, &own, Some(&mut never)),
            Ok(true)
        );
        assert_eq!(admit(&doc, "own.tiles", &text, &own, None), Ok(true));
        // The list is its owner's alone.
        {
            use std::os::unix::fs::PermissionsExt as _;
            let list = dir.join("state").join("saved-dashboards");
            let mode = std::fs::metadata(list).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{mode:o}");
        }

        // One byte changed: asked again, as a file that changed.
        let edited = text.replacen("\"limit\": 6", "\"limit\": 7", 1);
        assert_ne!(edited, text);
        let edited_doc = Document::read(&edited).unwrap();
        assert_eq!(own.knows(&edited, ID), Known::Changed);
        for (answer, opens) in [
            (Some("y"), true),
            (Some(" YES\n"), true),
            (Some("n"), false),
            (Some(""), false),
            (Some("yes please"), false),
            (Some("ye"), false),
            (None, false),
        ] {
            let mut asked = Vec::new();
            let mut ask = |q: &str| {
                asked.push(q.to_string());
                answer.map(str::to_string)
            };
            let opened = admit(&edited_doc, "own.tiles", &edited, &own, Some(&mut ask));
            assert_eq!(opened, Ok(opens), "{answer:?}");
            assert_eq!(asked.len(), 1);
            assert!(
                asked[0].starts_with("tiles pane: own.tiles was changed"),
                "{}",
                asked[0]
            );
            assert!(asked[0].contains("at most 7 rows"), "{}", asked[0]);
            assert!(asked[0].ends_with(ASKS), "{}", asked[0]);
        }
        // A yes is not kept: the same bytes are asked about again.
        assert_eq!(own.knows(&edited, ID), Known::Changed);

        // From elsewhere, and no terminal: refused, naming no query text.
        let other = text.replace(ID, "fedcba9876543210fedcba9876543210");
        let other_doc = Document::read(&other).unwrap();
        assert_eq!(own.knows(&other, &other_doc.id), Known::Elsewhere);
        let refused = admit(&other_doc, "theirs.tiles", &other, &own, None).unwrap_err();
        assert!(
            refused.starts_with(
                "theirs.tiles was not saved by Tiles on this machine as it is, and opening \
                 it runs 2 queries with your login"
            ),
            "{refused}"
        );
        assert!(!refused.contains("SELECT"), "{refused}");
        // With no list at all, every file with a query is asked about.
        assert!(admit(&doc, "own.tiles", &text, &Own::at(None), None).is_err());
        Own::at(None).saved(&text, ID).unwrap();

        // Rows that are all in the file ask nothing, so nothing is asked.
        let mut typed = call()["row"][1].clone();
        typed["v"] = 1.into();
        let typed = Document::from_call(&typed.to_string(), ID).unwrap();
        let text = typed.to_json();
        assert_eq!(
            admit(&typed, "typed.tiles", &text, &Own::at(None), None),
            Ok(true)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-198: the list keeps the newest saves, and a line that is no hash
    // and id is not read.
    #[test]
    fn the_list_keeps_the_newest_saves_and_skips_what_is_no_line_of_it() {
        let (dir, own) = list("most");
        let path = dir.join("state").join("saved-dashboards");
        for n in 0..super::MOST + 3 {
            own.saved(&format!("file {n}"), ID).unwrap();
        }
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), super::MOST);
        assert_eq!(
            own.knows("file 2", "ffffffffffffffffffffffffffffffff"),
            Known::Elsewhere
        );
        assert_eq!(own.knows("file 3", ID), Known::Saved);
        // Saved again: one line, moved to the end.
        own.saved("file 3", ID).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text.lines().count(), super::MOST);
        assert!(
            text.lines()
                .last()
                .unwrap()
                .starts_with(&super::hash("file 3"))
        );

        std::fs::write(&path, "not a line\nabc def\n\u{1b}[2J\n").unwrap();
        assert_eq!(own.knows("file 3", ID), Known::Elsewhere);
        own.saved("file 3", ID).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-198 and ADR-009: every string the question shows is from a file
    // someone else wrote, so none of it can drive the terminal or hide
    // text, and a long one is cut.
    #[test]
    fn hostile_strings_in_the_question_are_sanitized() {
        let mut doc = doc();
        doc.title = Some("Orders\u{1b}[2J\u{202e}".into());
        let long = "x".repeat(5_000);
        for card in &mut doc.cards {
            card.intent.insert(
                "title".into(),
                format!("Totals\u{1b}]0;gone\u{7}\r\n\u{9b}31m{long}").into(),
            );
            if let Some(serde_json::Value::Object(omni)) =
                card.query.as_mut().and_then(|q| q.get_mut("omni"))
            {
                omni.insert("topic".into(), "ord\u{1b}[8mers\u{200f}".into());
                omni.insert(
                    "fields".into(),
                    serde_json::json!(["a.b\u{1b}[1A", "c.d\u{202e}"]),
                );
                omni.insert(
                    "sorts".into(),
                    serde_json::json!([{"field": "a.b\u{1b}[1A", "desc": true}]),
                );
            }
            if let Some(serde_json::Value::Object(sql)) =
                card.query.as_mut().and_then(|q| q.get_mut("warehouse"))
            {
                sql.insert(
                    "sql".into(),
                    "SELECT 1\u{1b}[2K\r\n-- \u{202e}hidden\u{8}\u{8}\nFROM t".into(),
                );
                sql.insert("target".into(), "prod\u{1b}c".into());
            }
        }
        let file = "the\u{1b}[31mirs\n.tiles";
        for lines in [question(&doc, file, Known::Elsewhere), holds(&doc)] {
            for line in &lines {
                assert!(
                    !line.chars().any(tiles_intent::text::is_unsafe_char),
                    "{line:?}"
                );
                assert!(!line.contains('\n') && !line.contains('\r'), "{line:?}");
                assert!(line.chars().count() < 1_000, "{}", line.chars().count());
            }
        }
        // What is left of each is plain text (a timeframe reads lowercased).
        let asked = question(&doc, file, Known::Elsewhere).join("\n");
        assert!(asked.contains("the[31mirs .tiles"), "{asked}");
        assert!(
            asked.contains("Omni topic ord[8mers; fields a.b[1a, c.d;"),
            "{asked}"
        );
        assert!(asked.contains("on the dbt build prodc,"), "{asked}");
        assert!(
            asked.contains("\n      SELECT 1[2K\n      -- hidden\n      FROM t"),
            "{asked}"
        );
        let mut ask = |_: &str| Some("n".to_string());
        let text = "not what was saved";
        assert_eq!(
            admit(&doc, file, text, &Own::at(None), Some(&mut ask)),
            Ok(false)
        );
        let refused = admit(&doc, file, text, &Own::at(None), None).unwrap_err();
        assert!(
            !refused.chars().any(tiles_intent::text::is_unsafe_char),
            "{refused:?}"
        );
    }

    // ADR-198: a save lists the titles and notes that are in the file, how
    // many typed rows travel with it, and what never does.
    #[test]
    fn a_save_lists_what_the_file_holds() {
        assert_eq!(
            holds(&doc()),
            [
                "  the heading: Orders; note: Three cards",
                "  card 1: July was the busiest month (its Omni query, no rows)",
                "  card 2: Refunds rose in March (its warehouse query, no rows)",
                "  card 3: Germany places the most orders; subtitle: Orders by region (2 rows \
                 typed in the call)",
                "  2 rows the call typed, in all; no fetched row, no host and no key",
            ]
        );
    }

    // Definition of done 20: the hostile-text corpus runs through the
    // question asked before a file opens, for a saved dashboard and for a
    // chart call, and through the list a save prints, wherever a file's own
    // text reaches them.
    #[test]
    fn the_hostile_corpus_prints_plain_in_the_question_and_the_save_list() {
        let corpus: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/hostile/text.json"
            ))
            .unwrap(),
        )
        .unwrap();
        let plain = |e: &str, lines: &[String]| {
            assert!(!lines.is_empty(), "{e:?}");
            for line in lines {
                assert!(
                    !line.chars().any(tiles_intent::text::is_unsafe_char),
                    "{e:?}: {line:?}"
                );
            }
        };
        for e in corpus["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.as_str().unwrap())
        {
            let mut doc = doc();
            doc.title = Some(e.into());
            doc.note = Some(e.into());
            for card in &mut doc.cards {
                for key in ["title", "subtitle", "note"] {
                    card.intent.insert(key.into(), e.into());
                }
                if let Some(serde_json::Value::Object(omni)) =
                    card.query.as_mut().and_then(|q| q.get_mut("omni"))
                {
                    omni.insert("topic".into(), e.into());
                    omni.insert("fields".into(), serde_json::json!([e, "orders.count"]));
                    omni.insert("sorts".into(), serde_json::json!([{"field": e}]));
                }
                if let Some(serde_json::Value::Object(sql)) =
                    card.query.as_mut().and_then(|q| q.get_mut("warehouse"))
                {
                    sql.insert("sql".into(), format!("SELECT 1 -- {e}\nFROM t").into());
                    sql.insert("target".into(), e.into());
                }
            }
            plain(e, &question(&doc, e, Known::Elsewhere));
            plain(e, &question(&doc, e, Known::Changed));
            plain(e, &holds(&doc));

            // A chart call: its file's name, and each string of it the
            // chart tool reads rather than refuses (a refused call asks
            // nothing, so nothing is shown).
            let mut calls = vec![call()];
            for (at, key, value) in [
                ("/data/omni", "topic", e.into()),
                (
                    "/data/omni",
                    "fields",
                    serde_json::json!([e, "orders.count"]),
                ),
                ("/data/omni", "sorts", serde_json::json!([{"field": e}])),
                (
                    "/row/0/data/warehouse",
                    "sql",
                    format!("SELECT 1 -- {e}\nFROM t").into(),
                ),
                ("/row/0/data/warehouse", "target", e.into()),
            ] {
                let mut call = call();
                call.pointer_mut(at).unwrap()[key] = value;
                calls.push(call);
            }
            for (i, call) in calls.iter().enumerate() {
                match Asked::of_call(&call.to_string()) {
                    Some(asked) => plain(e, &asked.question(e, Kind::Call)),
                    None => assert_ne!(i, 0, "the plain call is read"),
                }
            }
        }
    }
}
