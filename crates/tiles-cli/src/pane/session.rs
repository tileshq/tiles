//! `tiles pane --session` (ADR-213): the session's side of the pane for an
//! add-on that has no MCP server. Pi's extension draws each card with
//! `tiles card`, one process a card, and a pane needs one that lasts: it
//! holds the pane's line, and one pane at a time belongs to a session
//! ([`super::agent`]). So the extension keeps this command running while Pi
//! runs, as the other harnesses keep their server, and sends it the pane
//! tools' calls, which are answered by the code the MCP server answers them
//! with ([`tiles_mcp::pane::told`]).
//!
//! One JSON object a line each way, at most [`MAX_LINE_BYTES`] in. A call is
//! `{"n", "tool", "arguments", "drew"}`: a number the answer repeats, the
//! server's name of the tool, its arguments as the model sent them, and the
//! ids of the cards the session's chart tool drew, the only ones a pane
//! opens (ADR-073). Every call names them all: the list is the add-on's to
//! keep, and this command keeps none. The answer is `{"n", "text",
//! "isError"}`. The line [`NEW_SESSION`] says Pi began another session, and
//! is not answered: from then on reading the pane says no pane was opened
//! and tells nothing picked before, and the next card opened takes the split
//! of the pane that is open ([`Sessions::forget`]). It ends when its input
//! does, and the pane, which is the user's, stays open.

use std::collections::BTreeSet;
use std::io::{self, BufRead, Read as _, Write};

use serde_json::{Value, json};
use tiles_mcp::cache::Cache;
use tiles_mcp::failure::Failure;
use tiles_mcp::pane::{Session, told};
use tiles_mcp::server::Panes;

/// The word after `tiles pane` that starts it.
pub const FLAG: &str = "--session";

/// The line that says the add-on began another session.
pub const NEW_SESSION: &str = r#"{"session":"new"}"#;

/// The pane of an add-on's sessions, one after another.
pub trait Sessions: Panes {
    /// Another session begins: what was picked on the pane before it, and
    /// which card that showed, are none of its, and its first card takes
    /// that pane's split.
    fn forget(&self);
}

/// Longest line read: a call's few words and the ids of a session's cards,
/// of which the extension names its last thousand.
const MAX_LINE_BYTES: usize = 64 * 1024;

/// Answers each call read from `input` on `output`, until `input` ends.
/// With `block`, where the session's chart call returns a block for the
/// reply ([`tiles_mcp::instructions::Draw::Block`]), an answer is the
/// server's on that route too.
///
/// # Errors
///
/// When `input` cannot be read or `output` written.
pub fn serve(
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    panes: &dyn Sessions,
    cache: &Result<Cache, Failure>,
    shared: &[String],
    block: bool,
) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        // One byte past the limit tells a line that is too long from one
        // that just fits.
        let limit = MAX_LINE_BYTES as u64 + 1;
        if (&mut *input).take(limit).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        let whole = line.ends_with(b"\n");
        let answer = if !whole && line.len() > MAX_LINE_BYTES {
            skip_line(input)?;
            refusal(&Value::Null, "the call's line is too long")
        } else if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        } else {
            match answer(&line, panes, cache, shared, block) {
                Some(answer) => answer,
                None => continue,
            }
        };
        writeln!(output, "{answer}")?;
        output.flush()?;
    }
}

/// Reads past the rest of a line that was too long.
fn skip_line(input: &mut dyn BufRead) -> io::Result<()> {
    loop {
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            return Ok(());
        }
        let (used, done) = match buf.iter().position(|&b| b == b'\n') {
            Some(i) => (i + 1, true),
            None => (buf.len(), false),
        };
        input.consume(used);
        if done {
            return Ok(());
        }
    }
}

fn refusal(n: &Value, why: &str) -> Value {
    json!({ "n": n, "text": why, "isError": true })
}

/// The answer to the call on `line`, or nothing where it is
/// [`NEW_SESSION`]. The cards its session drew are the ids under `drew` that
/// read as a card's id; anything else there is no card.
fn answer(
    line: &[u8],
    panes: &dyn Sessions,
    cache: &Result<Cache, Failure>,
    shared: &[String],
    block: bool,
) -> Option<Value> {
    let call = serde_json::from_slice::<Value>(line).ok();
    if call == serde_json::from_str(NEW_SESSION).ok() {
        panes.forget();
        return None;
    }
    let Some(Value::Object(call)) = call else {
        return Some(refusal(&Value::Null, "the call is not one JSON object"));
    };
    let n = match call.get("n") {
        Some(n) if n.is_u64() => n.clone(),
        _ => Value::Null,
    };
    let Some(tool) = call.get("tool").and_then(Value::as_str) else {
        return Some(refusal(&n, "the call names no tool"));
    };
    let drawn: BTreeSet<String> = call
        .get("drew")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|id| tiles_term::block::is_card_id(id))
        .map(str::to_string)
        .collect();
    let args = call.get("arguments").cloned().unwrap_or_else(|| json!({}));
    let session = Session {
        drawn: &drawn,
        cache,
        shared,
        block,
    };
    let (text, is_error) = told(tool, &args, panes, &session);
    Some(json!({ "n": n, "text": text, "isError": is_error }))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use serde_json::{Value, json};
    use tiles_mcp::cache::Cache;
    use tiles_mcp::card::Asks;
    use tiles_mcp::failure::Failure;
    use tiles_mcp::server::Panes;

    use super::{MAX_LINE_BYTES, NEW_SESSION, Sessions, serve};

    /// A pane that says what it was asked.
    #[derive(Default)]
    struct Asked(RefCell<Vec<String>>);

    impl Panes for Asked {
        fn open(&self, id: &str, _: Asks, shared: &[String]) -> Result<String, String> {
            self.0.borrow_mut().push(format!("open {id} {shared:?}"));
            Ok(format!("The pane is open on card {id}."))
        }

        fn shows(&self, id: &str) -> bool {
            let opened = format!("open {id} ");
            self.0.borrow().iter().any(|a| a.starts_with(&opened))
        }

        fn state(
            &self,
            card: Option<&str>,
            _: &[String],
        ) -> Result<(String, Option<Value>), String> {
            self.0.borrow_mut().push(format!("state {card:?}"));
            match card {
                Some("ffffff") => Err("the pane shows another card, not card ffffff".into()),
                Some(id) => Ok(("Picked.".into(), Some(json!({ id: { "highlight": null } })))),
                None => Ok(("The user has picked nothing.".into(), None)),
            }
        }
    }

    impl Sessions for Asked {
        fn forget(&self) {
            self.0.borrow_mut().push("forget".into());
        }
    }

    /// A call with rows of its own.
    const CALL: &str = r#"{
      "v": 1, "form": "column", "title": "Signups dipped in W3",
      "claim": { "kind": "change", "tone": "bad" },
      "fields": { "x": "week", "y": "signups" }, "highlight": ["W3"],
      "data": { "rows": [ { "week": "W1", "signups": 412 }, { "week": "W3", "signups": 298 } ] }
    }"#;

    /// A cache holding one card, drawn as `tiles card` draws it, and that
    /// card's id.
    fn drawn(name: &str) -> (std::path::PathBuf, Result<Cache, Failure>, String) {
        let dir = std::env::temp_dir().join(format!("tiles-session-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = Cache::open(&dir.join("cache")).unwrap();
        let painter = tiles_mcp::card::EnginePainter::new().unwrap();
        let fetch = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| {
            Err::<tiles_mcp::card::Fetched, String>("no source".into())
        };
        let look = tiles_mcp::look_from_env(&|_| None);
        let card = tiles_mcp::card::make(CALL, &painter, &fetch, &cache, &look).unwrap();
        (dir, Ok(cache), card.id)
    }

    /// What `lines` are answered with, and what the pane was asked.
    fn answers(lines: &[String], cache: &Result<Cache, Failure>) -> (Vec<Value>, Vec<String>) {
        let panes = Asked::default();
        let mut out = Vec::new();
        let input = lines.join("\n") + "\n";
        serve(
            &mut input.as_bytes(),
            &mut out,
            &panes,
            cache,
            &["Omni".to_string()],
            false,
        )
        .unwrap();
        let said = String::from_utf8(out).unwrap();
        (
            said.lines()
                .map(|l| serde_json::from_str(l).unwrap())
                .collect(),
            panes.0.into_inner(),
        )
    }

    /// ADR-213: a call is answered through the server's own pane code, with
    /// its number: a card the call names as drawn by the session's chart
    /// tool opens, among others or alone, and the pane is read with and
    /// without a card.
    #[test]
    fn a_session_with_no_server_opens_and_reads_the_pane_by_the_servers_own_calls() {
        let (dir, cache, id) = drawn("calls");
        let (said, asked) = answers(
            &[
                json!({ "n": 1, "tool": "pane_open", "arguments": { "card": id }, "drew": [id] })
                    .to_string(),
                json!({
                    "n": 2, "tool": "pane_open", "arguments": { "card": id },
                    "drew": ["0a0a0a", id, "0b0b0b"],
                })
                .to_string(),
                json!({ "n": 3, "tool": "pane_state", "arguments": {}, "drew": [] }).to_string(),
                json!({ "n": 4, "tool": "pane_state", "arguments": { "card": id } }).to_string(),
                json!({ "n": 5, "tool": "pane_state", "arguments": { "card": "ffffff" } })
                    .to_string(),
            ],
            &cache,
        );
        let open =
            json!({ "n": 1, "text": format!("The pane is open on card {id}."), "isError": false });
        assert_eq!(said[0], open);
        assert_eq!(said[1]["n"], 2);
        assert_eq!(said[1]["text"], open["text"]);
        assert_eq!(
            said[2],
            json!({ "n": 3, "text": "The user has picked nothing.", "isError": false })
        );
        let read = said[3]["text"].as_str().unwrap();
        assert!(read.starts_with("Picked.\nAs JSON: {"), "{read}");
        assert_eq!(
            said[4],
            json!({
                "n": 5,
                "text": "Tiles' pane_state refused: the pane shows another card, not card ffffff",
                "isError": true,
            })
        );
        assert_eq!(
            asked,
            [
                format!("open {id} [\"Omni\"]"),
                format!("open {id} [\"Omni\"]"),
                "state None".to_string(),
                format!("state Some(\"{id}\")"),
                "state Some(\"ffffff\")".to_string(),
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The call `fixtures/pi/pane.json` holds, which Pi's extension is
    /// tested to send, is one this command answers, with the keys of the
    /// answer the extension is tested to read.
    #[test]
    fn the_call_the_extension_sends_is_answered_as_the_extension_reads_it() {
        let (dir, cache, id) = drawn("fixture");
        let fixture: Value =
            serde_json::from_str(include_str!("../../../../fixtures/pi/pane.json")).unwrap();
        let theirs = fixture["call"]["arguments"]["card"].as_str().unwrap();
        let call = fixture["call"].to_string().replace(theirs, &id);
        let (said, asked) = answers(&[call], &cache);
        let answer = fixture["answer"].to_string().replace(theirs, &id);
        assert_eq!(said, [serde_json::from_str::<Value>(&answer).unwrap()]);
        assert_eq!(asked, [format!("open {id} [\"Omni\"]")]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A pane the user has yet to run: it says what to run, and no pane
    /// shows a card beside the terminal.
    struct Waiting;

    impl Panes for Waiting {
        fn open(&self, _: &str, _: Asks, _: &[String]) -> Result<String, String> {
            Ok("Run tiles pane in a terminal to see it.".into())
        }

        fn shows(&self, _: &str) -> bool {
            false
        }

        fn state(&self, _: Option<&str>, _: &[String]) -> Result<(String, Option<Value>), String> {
            Ok(("The user has picked nothing.".into(), None))
        }
    }

    impl Sessions for Waiting {
        fn forget(&self) {}
    }

    /// ADR-203: on the block route, where the card's chart call returned a
    /// block for the reply, an open the pane shows ends as the server's
    /// does, telling the model to leave that block out; off that route, or
    /// where no pane shows the card, the answer says no such thing.
    #[test]
    fn an_open_the_pane_shows_on_the_block_route_leaves_the_cards_block_out() {
        let (dir, cache, id) = drawn("block");
        let call = json!({ "n": 1, "tool": "pane_open", "arguments": { "card": id }, "drew": [id] })
            .to_string() + "\n";
        let opened = |panes: &dyn Sessions, block: bool| {
            let mut out = Vec::new();
            serve(&mut call.as_bytes(), &mut out, panes, &cache, &[], block).unwrap();
            let said: Value = serde_json::from_slice(&out).unwrap();
            assert_eq!(said["isError"], false, "{said}");
            said["text"].as_str().unwrap().to_string()
        };
        let open = format!("The pane is open on card {id}.");
        assert_eq!(
            opened(&Asked::default(), true),
            format!(
                "{open}\nCard {id} now shows in the pane: leave its [tile:] block out of your \
                 reply."
            )
        );
        assert_eq!(opened(&Asked::default(), false), open);
        assert_eq!(
            opened(&Waiting, true),
            "Run tiles pane in a terminal to see it."
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// ADR-213: the line `fixtures/pi/pane.json` holds, which Pi's extension
    /// is tested to send as Pi begins another session, has the pane forget
    /// the session before and is not answered; the calls on either side of
    /// it are. The same words with anything more are no such line.
    #[test]
    fn the_line_of_a_new_session_has_the_pane_forget_and_is_not_answered() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../../fixtures/pi/pane.json")).unwrap();
        assert_eq!(
            fixture["newSession"],
            serde_json::from_str::<Value>(NEW_SESSION).unwrap()
        );
        let cache = Err(Failure::from("no cache"));
        let (said, asked) = answers(
            &[
                json!({ "n": 1, "tool": "pane_state" }).to_string(),
                fixture["newSession"].to_string(),
                NEW_SESSION.to_string(),
                json!({ "n": 2, "tool": "pane_state" }).to_string(),
                json!({ "n": 3, "session": "new" }).to_string(),
            ],
            &cache,
        );
        let ns: Vec<&Value> = said.iter().map(|s| &s["n"]).collect();
        assert_eq!(ns, [&json!(1), &json!(2), &json!(3)]);
        assert_eq!(said[2]["text"], "the call names no tool");
        assert_eq!(asked, ["state None", "forget", "forget", "state None"]);
    }

    /// ADR-073: the cache holds every session's cards, so a card the call
    /// does not name as drawn by its session is refused as the server
    /// refuses it, whatever else the call names and whatever a call before
    /// it named, and no pane is asked.
    #[test]
    fn a_card_the_session_did_not_draw_is_refused_and_no_pane_is_asked() {
        let (dir, cache, id) = drawn("refused");
        let refused = format!(
            "Tiles' pane_open refused: no card {id} drawn in this session; draw it with the \
             chart tool and pass that result's card id"
        );
        let (said, asked) = answers(
            &[
                json!({ "n": 1, "tool": "pane_open", "arguments": { "card": id } }).to_string(),
                json!({
                    "n": 2, "tool": "pane_open", "arguments": { "card": id },
                    "drew": ["ffffff", "../x", 7, null, format!("{id}0"), format!(" {id}")],
                })
                .to_string(),
                json!({ "n": 3, "tool": "pane_open", "arguments": { "card": id }, "drew": id })
                    .to_string(),
                json!({ "n": 4, "tool": "pane_state", "arguments": {}, "drew": [id] }).to_string(),
                json!({ "n": 5, "tool": "pane_open", "arguments": { "card": id }, "drew": [] })
                    .to_string(),
                // What is no card's id is no card drawn, named as drawn or not.
                json!({ "n": 6, "tool": "pane_open", "arguments": { "card": "../x" }, "drew": ["../x"] })
                    .to_string(),
            ],
            &cache,
        );
        for (i, said) in said.iter().enumerate().take(5).filter(|(i, _)| *i != 3) {
            assert_eq!(
                *said,
                json!({ "n": i + 1, "text": refused, "isError": true })
            );
        }
        assert_eq!(
            said[5],
            json!({ "n": 6, "text": refused.replace(&id, "../x"), "isError": true })
        );
        assert_eq!(asked, ["state None"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A call the server would refuse for its arguments is refused in the
    /// server's words (ADR-207), and a line that is no call says so and
    /// ends nothing: the calls after it are still answered. A tool's name
    /// that is no tool's comes back with nothing in it that drives a
    /// terminal.
    #[test]
    fn a_line_that_is_no_call_is_refused_and_the_next_is_answered() {
        let cache = Err(Failure::from("no cache"));
        let long = format!(
            "{{\"n\":9,\"tool\":\"pane_state\",\"pad\":\"{}\"}}",
            "x".repeat(MAX_LINE_BYTES)
        );
        let (said, asked) = answers(
            &[
                "not json".to_string(),
                "[1]".to_string(),
                String::new(),
                json!({ "n": 1 }).to_string(),
                json!({ "n": "one", "tool": "pane_state" }).to_string(),
                json!({ "n": 2, "tool": "chart", "arguments": {} }).to_string(),
                json!({ "n": 3, "tool": "pane_open", "arguments": { "id": "a1b2c3" } }).to_string(),
                json!({ "n": 4, "tool": "pane_state", "arguments": [] }).to_string(),
                long,
                json!({ "n": 5, "tool": "pane_state" }).to_string(),
                json!({ "n": 6, "tool": "\u{1b}[2Jchart\u{202e}" }).to_string(),
            ],
            &cache,
        );
        let texts: Vec<(&Value, &str)> = said
            .iter()
            .map(|s| (&s["n"], s["text"].as_str().unwrap()))
            .collect();
        let null = Value::Null;
        assert_eq!(
            texts,
            [
                (&null, "the call is not one JSON object"),
                (&null, "the call is not one JSON object"),
                (&json!(1), "the call names no tool"),
                (&null, "The user has picked nothing."),
                (&json!(2), "unknown tool chart"),
                (
                    &json!(3),
                    "arguments hold id and no card, but pane_open takes only card; send \
                     {\"card\": \"<id>\"} with the six-character card id from a chart result"
                ),
                (
                    &json!(4),
                    "arguments are a list, but pane_state takes an object: send {} for the card \
                     the pane shows, or {\"card\": \"<id>\"} with the six-character card id from \
                     a chart result"
                ),
                (&null, "the call's line is too long"),
                (&json!(5), "The user has picked nothing."),
                (&json!(6), "unknown tool [2Jchart"),
            ]
        );
        assert!(
            said.iter()
                .enumerate()
                .all(|(i, s)| s["isError"] == ![3, 8].contains(&i))
        );
        assert_eq!(asked, ["state None", "state None"]);
    }
}
