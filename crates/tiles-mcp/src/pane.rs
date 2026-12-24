//! `pane_open` and `pane_state` (ADR-073): the agent opens the
//! interactive pane beside itself on a card it drew, and reads what the user
//! picked there. Every build has them since the pane launched (ADR-197).
//!
//! Opening takes a card id and nothing else, so a chart call has one way in,
//! the chart tool. Reading returns columns, positions and counts of picks,
//! never a label read from a row, unless the user opted in to that card's
//! origin ([`Server::shared`], ADR-013).

use serde_json::{Value, json};

use crate::card;
use crate::server::{Panes, Server, tool_text};

/// The tool that opens the pane on a card.
pub const OPEN_TOOL: &str = "pane_open";
/// The tool that reads what the user picked on the pane.
pub const STATE_TOOL: &str = "pane_state";

/// Longest result text, but for the JSON that ends a read of one card.
const MAX_RESULT_CHARS: usize = 8000;
/// What ends words cut to fit.
pub const CUT: &str = "\n(The rest was cut: the answer was too long.)";

/// Both tools' `tools/list` entries. Opening starts a program in the user's
/// terminal, so it is never marked read-only; a server that holds a login
/// (`fetches`) marks it open-world, since the pane may ask for the card's rows
/// again, and a client that goes by the hints asks.
#[must_use]
pub fn tools(fetches: bool) -> Vec<Value> {
    vec![
        json!({
            "name": OPEN_TOOL,
            "title": "Open a card in the pane",
            "description": "Opens a card you drew with Tiles' chart tool as an interactive pane beside \
                this terminal, where the user can hover, focus a value, hide series, sort and \
                drill. Use it when the user asks to explore, click into or keep a chart or \
                dashboard open. Draw it with the chart tool first and pass that result's card id. \
                One pane at a time: another card takes the place of the one in the pane this \
                session opened before, and the result says what the user had picked there. When \
                nothing can be opened, the result holds the reason and one command; \
                show the user both, the command exactly as written.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "required": ["card"],
                "properties": { "card": {
                    "type": "string",
                    "pattern": "^[0-9a-f]{6}$",
                    "description": "The card id from a chart result",
                } },
            },
            "annotations": {
                "title": "Open pane",
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": false,
                "openWorldHint": fetches,
            },
        }),
        json!({
            "name": STATE_TOOL,
            "title": "Read the pane",
            "description": "Reads what the user picked on the pane that pane_open opened: the \
                focused mark, hidden series, sorts and drills, each by card and column. Use it \
                when the user refers to what they clicked or selected in the pane. A pick on a \
                card whose rows you sent names the rows by their position in data.rows, from 1; \
                labels read from fetched rows stay on the user's machine unless they opted in. \
                Given a card id, the answer ends with that card's picks as JSON keyed by the \
                id: focus, hidden, sort and drill.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": { "card": {
                    "type": "string",
                    "pattern": "^[0-9a-f]{6}$",
                    "description": "Only this card's picks; leave out for the card the pane shows",
                } },
            },
            "annotations": {
                "title": "Read pane",
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false,
            },
        }),
    ]
}

/// Answers a call of either tool.
pub(crate) fn call(
    name: &str,
    args: &Value,
    panes: &dyn Panes,
    server: &Server<'_>,
) -> Result<Value, (i64, String)> {
    let Some(args) = args.as_object() else {
        return Err((-32602, "arguments must be an object".into()));
    };
    let result = if name == OPEN_TOOL {
        match (args.get("card").and_then(Value::as_str), args.len()) {
            (Some(id), 1) => open(id, panes, server).map(|text| (text, None)),
            _ => return Err((-32602, "arguments need a card id and nothing else".into())),
        }
    } else {
        match (args.get("card"), args.len()) {
            (None, 0) => panes.state(None, &server.shared),
            (Some(Value::String(id)), 1) if tiles_term::block::is_card_id(id) => {
                panes.state(Some(id), &server.shared)
            }
            _ => {
                return Err((
                    -32602,
                    format!("{STATE_TOOL} takes nothing, or a card id and nothing else"),
                ));
            }
        }
    };
    Ok(match result {
        Ok((words, json)) => tool_text(answer(&words, json.as_ref()), false),
        Err(e) => tool_text(
            clean(&format!(
                "Tiles' {name} refused: {}",
                tiles_term::sanitize::line(&e, 600)
            )),
            true,
        ),
    })
}

/// `words`, cut where the result would be too long, and then `json` whole.
fn answer(words: &str, json: Option<&Value>) -> String {
    let Some(json) = json else {
        return clean(words);
    };
    let json = after(json);
    let mut out = fit(words, MAX_RESULT_CHARS.saturating_sub(json.chars().count()));
    out.push_str(&json);
    out
}

/// What ends a read of one card: its picks as `json`.
fn after(json: &Value) -> String {
    format!(
        "\nAs JSON: {}",
        tiles_term::sanitize::lines(&json.to_string())
    )
}

/// The characters a result's words have before `json`, if it ends with one;
/// longer words are cut to fit and end with [`CUT`].
#[must_use]
pub fn room(json: Option<&Value>) -> usize {
    MAX_RESULT_CHARS.saturating_sub(json.map_or(0, |json| after(json).chars().count()))
}

fn clean(text: &str) -> String {
    fit(text, MAX_RESULT_CHARS)
}

/// `text` cleaned in at most `room` characters; where it is longer, cut, and
/// [`CUT`] says so.
fn fit(text: &str, room: usize) -> String {
    let text = tiles_term::sanitize::lines(text);
    if text.chars().count() <= room {
        return text;
    }
    let mut out: String = text
        .chars()
        .take(room.saturating_sub(CUT.chars().count()))
        .collect();
    out.push_str(CUT);
    out
}

/// Opens card `id` when this session drew it and its call is still in the
/// cache. The cache holds other sessions' cards too, whose titles, columns
/// and rows this model never saw, so none of them opens: a pick's title and
/// row positions say only what the model itself sent, and a card's source is
/// one this session has (ADR-013).
fn open(id: &str, panes: &dyn Panes, server: &Server<'_>) -> Result<String, String> {
    if !server.drawn.borrow().contains(id) {
        return Err(format!(
            "no card {} drawn in this session; draw it with the chart tool and pass that \
             result's card id",
            tiles_term::sanitize::line(id, 40),
        ));
    }
    let cache = server.cache.as_ref().map_err(ToString::to_string)?;
    let call = card::saved_call(cache, id)?;
    let asks = card::call_asks(&call).map_err(|e| e.to_string())?;
    panes.open(id, asks, &server.shared)
}
