//! `pane_open` and `pane_state` (ADR-073): the agent opens the
//! interactive pane beside itself on a card it drew, and reads what the user
//! picked there. Only a build that has the pane compiles them: a nightly
//! build and one with debug assertions (ADR-197).
//!
//! Opening takes a card id and nothing else, so a chart call has one way in,
//! the chart tool. Reading returns columns, positions and counts of picks,
//! never a label read from a row, unless the user opted in to that card's
//! origin ([`crate::server::Server::shared`], ADR-013).

use std::collections::BTreeSet;

use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::cache::Cache;
use crate::card;
use crate::failure::Failure;
use crate::server::{Panes, Server, tool_text};

/// The tool that opens the pane on a card.
pub const OPEN_TOOL: &str = "pane_open";
/// The tool that reads what the user picked on the pane.
pub const STATE_TOOL: &str = "pane_state";

/// Longest result text, but for the JSON that ends a read of one card.
const MAX_RESULT_CHARS: usize = 8000;
/// What ends words cut to fit.
pub const CUT: &str = "\n(The rest was cut: the answer was too long.)";

/// When the model calls `pane_open` where it is the one way to the pane
/// (ADR-202): after a dashboard, and to explore a chart.
const OPEN_AFTER_DRAWING: &str = "Call it at once, without asking, right after drawing a dashboard \
    (a chart call with row or rows) the user asked for, and when the user asks to explore, click \
    into or keep a chart open. Draw it with the chart tool first and pass that result's card id.";
/// When the model calls `pane_open` where the chart call's `pane` key
/// opens a new dashboard there itself (ADR-203): only for a chart already
/// in the conversation.
const OPEN_AN_EARLIER_CHART: &str = "Call it when the user asks to explore, click into or keep \
    open a chart already drawn, and pass that chart result's card id. A new dashboard needs no \
    call to this tool: its own chart call opens it in the pane with pane: true.";

/// Both tools' `tools/list` entries. Opening starts a program in the user's
/// terminal, so it is never marked read-only; a server that holds a login
/// (`fetches`) marks it open-world, since the pane may ask for the card's rows
/// again, and a client that goes by the hints asks. With `key`, where the
/// chart tool lists its `pane` key, opening is described as the way to the
/// pane for a chart drawn before, and otherwise as the step after a
/// dashboard.
#[must_use]
pub fn tools(fetches: bool, key: bool) -> Vec<Value> {
    let when = if key {
        OPEN_AN_EARLIER_CHART
    } else {
        OPEN_AFTER_DRAWING
    };
    vec![
        json!({
            "name": OPEN_TOOL,
            "title": "Open a card in the pane",
            "description": format!("Opens a card you drew with Tiles' chart tool as an interactive pane beside \
                this terminal, where the user can hover, highlight a value, hide series, sort and \
                drill. {when} \
                One pane at a time: another card takes the place of the one in the pane this \
                session opened before, and the result says what the user had picked there. When \
                nothing can be opened, the result holds the reason and one command; \
                show the user both, the command exactly as written."),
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
                highlighted value, hidden series, sorts and drills, each by card and column. Use it \
                when the user refers to what they clicked or selected in the pane. A pick on a \
                card whose rows you sent names the rows by their position in data.rows, from 1; \
                labels read from fetched rows stay on the user's machine unless they opted in. \
                Given a card id, the answer ends with that card's picks as JSON keyed by the \
                id: highlight, hidden, sort and drill.",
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

/// Adds what a server with a pane lists to `listed`, a `tools/list` result
/// whose first tool is the chart tool: both pane tools and, with `key`, in
/// a session `tiles run` started, the chart call's `pane` key (ADR-203). A
/// server without a pane lists none of it. The schema Pi checks its chart
/// calls against lists no key, and Pi's add-on lists the pane tools itself
/// (ADR-213).
pub(crate) fn list(listed: &mut Value, fetches: bool, key: bool) {
    if key
        && let Some(keys) = listed
            .pointer_mut("/tools/0/inputSchema/properties")
            .and_then(Value::as_object_mut)
    {
        keys.insert(
            card::PANE_KEY.into(),
            json!({
                "type": "boolean",
                "description": "true opens the call's cards in the interactive pane beside this terminal instead of drawing them in the conversation, for a dashboard or an overview the user wants to explore or keep open. Leave it out for a chart that answers a question in the conversation",
            }),
        );
    }
    if let Some(list) = listed["tools"].as_array_mut() {
        list.extend(tools(fetches, key));
    }
}

/// Answers a chart call made for the pane (ADR-203): `call`, the chart
/// tool's arguments without the pane key, is read, checked and saved as any
/// chart call, then opened in the pane and drawn nowhere in the
/// conversation. The card is saved for no session and with no entrance, so
/// the wrapper neither sends it ahead nor draws it, and fitted to the
/// screen's rows where the route knows them. Where no pane is up
/// after that, the same card is given to the session and its inline result
/// says why it is here: never both unsaid, and never nothing.
pub(crate) fn chart(
    call: &Value,
    panes: &dyn Panes,
    server: &Server<'_>,
    cache: &crate::cache::Cache,
    log: &mut dyn std::io::Write,
) -> Value {
    let look = (server.look)();
    // Fitted to the screen wherever the terminal can show it so: the pane
    // lays the call out itself, and a card that falls back is seen whole.
    let unseen = card::Look {
        session: None,
        frames: 0,
        term_rows: look.term_rows.or(look.screen_rows),
        ..look
    };
    let made = card::make(
        &call.to_string(),
        server.painter,
        server.fetch,
        cache,
        &unseen,
    );
    let mut card = match made {
        Ok(card) => card,
        Err(refusal) => return crate::server::refused(&refusal, log),
    };
    let _ = writeln!(
        log,
        "tiles: drew card {} ({}) for the pane",
        card.id,
        card.forms()
    );
    server.drawn.borrow_mut().insert(card.id.clone());
    let opened = {
        let drawn = server.drawn.borrow();
        let session = Session {
            drawn: &drawn,
            cache: &server.cache,
            shared: &server.shared,
            block: server.draw == crate::instructions::Draw::Block,
        };
        open(&card.id, panes, &session)
    };
    let why = match opened {
        Ok(said) if panes.shows(&card.id) => {
            return tool_text(
                card::pane_result(&card, &clean(&said), &server.shared),
                false,
            );
        }
        Ok(said) => format!(
            "No pane came up beside this terminal, so Tiles drew this here instead.\n{}",
            clean(&said)
        ),
        Err(e) => format!(
            "Tiles could not open the pane, so it drew this here instead: {}",
            tiles_term::sanitize::line(&e, 600)
        ),
    };
    let _ = writeln!(
        log,
        "tiles: no pane is up, so card {} is drawn inline",
        card.id
    );
    if let Some(session) = look.session
        && let Err(e) = card::give_to_session(cache, &card.id, session)
    {
        return crate::server::refused(&card::Refusal::Cache(e), log);
    }
    let draw = card::after_give_up(&mut card, server.draw, cache, look.session);
    tool_text(
        card::inline_instead(
            &card,
            draw,
            crate::companion_from_env(server.env),
            &server.shared,
            server.reader(),
            &why,
        ),
        false,
    )
}

/// What a call of either tool reads of its session: the server's own
/// ([`crate::server::Server`]), or that of an add-on with no server, whose
/// chart tool is `tiles card` (ADR-213).
pub struct Session<'a> {
    /// The ids of the cards the session drew, the only ones it may open.
    pub drawn: &'a BTreeSet<String>,
    /// The card cache, or why it could not be opened.
    pub cache: &'a Result<Cache, Failure>,
    /// The origins whose rows' values go to the model
    /// ([`crate::server::Server::shared`]).
    pub shared: &'a [String],
    /// Whether the session's chart call returned a block for the reply
    /// ([`crate::instructions::Draw::Block`]), which a card opened in the
    /// pane leaves out (ADR-203).
    pub block: bool,
}

/// Answers a call of either tool for a session with no server (ADR-213):
/// the text its model reads, and whether it is a refusal. The words are the
/// server's own, a refusal of the arguments included.
#[must_use]
pub fn told(name: &str, args: &Value, panes: &dyn Panes, session: &Session<'_>) -> (String, bool) {
    if !crate::PANE_TOOLS.contains(&name) {
        return (
            format!("unknown tool {}", tiles_term::sanitize::line(name, 60)),
            true,
        );
    }
    match call(name, args, panes, session) {
        Ok(result) => (
            result["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            result["isError"] == true,
        ),
        Err((_, why)) => (why, true),
    }
}

/// Answers a call of either tool.
pub(crate) fn call(
    name: &str,
    args: &Value,
    panes: &dyn Panes,
    session: &Session<'_>,
) -> Result<Value, (i64, String)> {
    let Some(args) = args.as_object() else {
        return Err((
            -32602,
            format!(
                "arguments are {}, but {name} takes an object: {}",
                tiles_intent::what(args),
                takes(name)
            ),
        ));
    };
    let result = if name == OPEN_TOOL {
        match (args.get("card"), args.len()) {
            (Some(Value::String(id)), 1) => open(id, panes, session).map(|mut text| {
                // The card's chart call returned a block for the reply; the
                // pane shows the card now, so a second copy in the
                // conversation is not wanted (ADR-203).
                if session.block && panes.shows(id) {
                    let _ = write!(
                        text,
                        "\nCard {id} now shows in the pane: leave its [tile:] block out of \
                         your reply."
                    );
                }
                (text, None)
            }),
            _ => return Err((-32602, not_a_card(name, args))),
        }
    } else {
        match (args.get("card"), args.len()) {
            (None, 0) => panes.state(None, session.shared),
            (Some(Value::String(id)), 1) if tiles_term::block::is_card_id(id) => {
                panes.state(Some(id), session.shared)
            }
            _ => return Err((-32602, not_a_card(name, args))),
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

/// What tool `name` takes, as the fix a refusal of its arguments ends with.
fn takes(name: &str) -> &'static str {
    if name == OPEN_TOOL {
        "send {\"card\": \"<id>\"} with the six-character card id from a chart result"
    } else {
        "send {} for the card the pane shows, or {\"card\": \"<id>\"} with the \
         six-character card id from a chart result"
    }
}

/// Why `args` are not what tool `name` takes, which is a card id and
/// nothing else (ADR-073): the keys that are extra by name, a card that is
/// missing, or the kind of value under `card`, never the value (ADR-207).
/// The id sent under another key, such as `id`, is both: that key is named
/// and the card is said to be missing.
fn not_a_card(name: &str, args: &serde_json::Map<String, Value>) -> String {
    let extra: Vec<String> = args
        .keys()
        .filter(|k| *k != "card")
        .take(4)
        .map(|k| tiles_term::sanitize::line(k, 40))
        .collect();
    let more = args.len() - usize::from(args.contains_key("card")) - extra.len();
    let problem = if extra.is_empty() {
        match args.get("card") {
            None => format!("arguments hold no card, and {name} takes only card"),
            Some(Value::String(_)) => {
                "card is text, but not the six-character card id from a chart result".to_string()
            }
            Some(v) => format!("card is {}, but a card id is text", tiles_intent::what(v)),
        }
    } else {
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        let extra = extra.join(", ");
        let card = usize::from(args.contains_key("card"));
        if name == OPEN_TOOL && card == 0 {
            format!("arguments hold {extra}{more} and no card, but {name} takes only card")
        } else if args.len() - card == 1 {
            format!("arguments hold the extra key {extra}, but {name} takes only card")
        } else {
            format!("arguments hold the extra keys {extra}{more}, but {name} takes only card")
        }
    };
    format!("{problem}; {}", takes(name))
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
fn open(id: &str, panes: &dyn Panes, session: &Session<'_>) -> Result<String, String> {
    if !session.drawn.contains(id) {
        return Err(format!(
            "no card {} drawn in this session; draw it with the chart tool and pass that \
             result's card id",
            tiles_term::sanitize::line(id, 40),
        ));
    }
    let cache = session.cache.as_ref().map_err(ToString::to_string)?;
    let call = card::saved_call(cache, id)?;
    let asks = card::call_asks(&call).map_err(|e| e.to_string())?;
    panes.open(id, asks, session.shared)
}
