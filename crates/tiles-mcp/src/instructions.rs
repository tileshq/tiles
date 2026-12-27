//! The session instruction that makes the model choose the tile.
//!
//! Harnesses rank their own tools' instructions (Claude Code's Artifact tool,
//! for one) above an MCP tool's description, so a model asked for a chart
//! builds a web page unless the session itself says to use Tiles. In the
//! prototype, three coding tools each picked the tile 0 of 2 times without
//! this text and nearly always with it. Every harness gets the same words
//! through its own launch option: the MCP `instructions` field, Claude Code's
//! `--append-system-prompt`, Codex's `developer_instructions`, `OpenCode`'s
//! `instructions` file and Pi's system prompt section. `OpenCode`'s file
//! goes on with what its models would otherwise search for ([`code_mode`]).

use crate::source::Reach;
use std::fmt::Write as _;

use tiles_intent::schema::FormEntry;
use tiles_intent::{ClaimKind, Tone, Unit};

#[cfg(debug_assertions)]
use crate::card::PANE_KEY;
#[cfg(debug_assertions)]
use crate::pane::OPEN_TOOL;
use crate::{OMNI_FIELDS_TOOL, OMNI_TOPICS_TOOL, TOOL_NAME};

/// How the card reaches the user, which changes what the model must do with
/// the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draw {
    /// An add-on draws the saved card beside the tool result (Pi's
    /// extension, the Claude Code mod); the result itself carries no image.
    Image,
    /// `tiles run` draws over the placeholder block the model copies into
    /// its reply.
    Block,
    /// The terminal shows no pictures: the user gets the summary and the
    /// saved PNG's path.
    Text,
}

impl Draw {
    /// The value of `TILES_DRAW`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Draw::Image => "image",
            Draw::Block => "block",
            Draw::Text => "text",
        }
    }

    /// The mode `TILES_DRAW` names; `image` when unset or unknown.
    #[must_use]
    pub fn from_name(name: Option<&str>) -> Draw {
        match name {
            Some("block") => Draw::Block,
            Some("text") => Draw::Text,
            _ => Draw::Image,
        }
    }
}

/// Who reads a chart result, which says whether it names the saved file
/// (ADR-084).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reader {
    /// Claude Code, whose mod finds a resumed session's cards by the path
    /// whatever drew them; the person who ran `tiles open`; and any client
    /// Tiles does not know.
    ByPath,
    /// `OpenCode`, Codex and Pi, where the card is found by its id or by Pi's
    /// extension from the card's JSON.
    ById,
}

impl Reader {
    /// Whether the result names the saved file: always for
    /// [`Reader::ByPath`], and on the plain text route, where the person is
    /// given it.
    #[must_use]
    pub fn given_path(self, draw: Draw, companion: bool) -> bool {
        self == Reader::ByPath || (draw == Draw::Text && !companion)
    }
}

/// How the session's model opens the pane beside the terminal, which says
/// what the instruction tells it of the pane. A build without the pane
/// (ADR-070) is told nothing whichever this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// No pane's tools are offered: Pi's extension in a build without the
    /// pane's tools.
    None,
    /// Through the pane's own tool, on a card the chart tool drew, unless
    /// the chart tool lists the `pane` key: a server given a pane outside
    /// `tiles run`, where opening it asks (ADR-202), an install's
    /// `OpenCode` file, which a `tiles run` session reads beside its own
    /// ([`Pane::Key`], ADR-203), and Pi's extension, whose chart tool lists
    /// no key (ADR-213).
    Tool,
    /// Through the chart call's `pane` key, with no drawing in the
    /// conversation: a session `tiles run` started (ADR-203).
    Key,
}

/// The exception to the block sentence where the chart call's `pane` key
/// opens the pane ([`Pane::Key`]): such a call returns no block (ADR-203),
/// so a model told to copy one does not look for it or make one up.
#[cfg(debug_assertions)]
const PANE_HAS_NO_BLOCK: &str = " A call that opened in the pane beside the terminal returns \
    no block: put none in your reply for it.";

/// Adds the sentence that says how to show a dashboard in the pane, for
/// [`session`]: by the chart call's key ([`Pane::Key`], ADR-203) or by the
/// pane's tool after the drawing ([`Pane::Tool`], ADR-202).
#[cfg(debug_assertions)]
fn say_pane(text: &mut String, pane: Pane) {
    match pane {
        Pane::None => {}
        Pane::Tool => {
            let _ = write!(
                text,
                " When the user asks for a dashboard, or for an overview, report or several \
                 metrics to explore or keep open, show it in the pane beside this terminal, \
                 without asking. Where the {TOOL_NAME} tool lists a {PANE_KEY} key, send \
                 {PANE_KEY}: true at the top level of that one {TOOL_NAME} call and do not call \
                 Tiles' {OPEN_TOOL} tool for it. Where it lists none, draw it with that one \
                 {TOOL_NAME} call, then at once call Tiles' {OPEN_TOOL} tool with the card id from \
                 the {TOOL_NAME} result. A single chart or a short answer stays inline, with no \
                 pane."
            );
        }
        Pane::Key => {
            let _ = write!(
                text,
                " When the user asks for a dashboard, or for an overview, report or several \
                 metrics to explore or keep open, show it in the pane beside this terminal: send \
                 {PANE_KEY}: true at the top level of that one {TOOL_NAME} call, without asking, \
                 and it opens there with nothing drawn in the conversation, so do not draw it a \
                 second time. A chart already drawn opens there with Tiles' {OPEN_TOOL} tool and \
                 its card id. A single chart or a short answer stays inline, with no pane."
            );
        }
    }
}

/// The instruction text, with a sentence for Omni and each configured
/// source in `reach`. Under [`Draw::Text`] with `companion`, where `tiles
/// run`'s companion window shows the cards ([`crate::companion_from_env`],
/// ADR-046), it says the chart shows there and asks for no PNG path, which
/// [`Reader::ByPath`] alone is told is there for reference. With a `pane`,
/// where the harness is offered the pane tools ([`crate::PANE_TOOLS`]), it
/// asks for a dashboard to be shown in the pane. Under
/// [`Pane::Key`] the dashboard's own chart call opens it there, with
/// `pane: true` and nothing drawn in the conversation (ADR-203), and the
/// pane's tool is for a chart drawn before; under [`Pane::Tool`] the
/// dashboard is drawn and then opened with the pane's tool (ADR-202), or
/// sent with the key where the chart tool lists it (ADR-203). Pi's
/// extension is offered the pane's tools under [`Pane::Tool`] (ADR-213).
/// The sentence names the key or the tool, since a harness that loads tool
/// descriptions only on a search never reads the tool's own. A build
/// without the pane (ADR-070) ignores `pane` and never names it.
#[must_use]
pub fn session(
    draw: Draw,
    companion: bool,
    reader: Reader,
    reach: &Reach,
    #[cfg_attr(not(debug_assertions), allow(unused_variables))] pane: Pane,
) -> String {
    let mut text = format!(
        "This terminal session runs with Tiles, which draws chart cards inline in the user's \
         terminal. Answer with Tiles' {TOOL_NAME} tool whenever your answer would show figures \
         that compare, rank, break down or change over time: a chart, graph, plot or other data \
         visual, and also a plain ask to show, compare or list numbers, such as \"show me sales by \
         month\" or \"what are the revenue numbers by region?\", even when the user names no tool \
         and asks for no chart. One value or a yes or no stays text. The user never needs to name \
         Tiles. Send its keys (title, form, claim, fields, data, in that order) at the top \
         level of the call, never nested under another key; pick the form that fits the finding, name \
         the column for each role the form declares, write the finding itself as the title, set \
         the claim's kind and tone, and highlight only when the title makes a claim about items it \
         names: \"Berlin leads\" highlights Berlin, while a plain trend or overview such as \
         \"Weekly signups\" gets no highlight, so one series draws every mark in the accent and \
         several series keep their category colours. One measure over a run of periods for a few \
         series, such as revenue by month for each region, goes on a line (multi-line) rather than \
         a grid of cells, even when the user asks for the numbers; a grid of cells (matrix, \
         calendar-heatmap) is for values where two categories or two time scales meet, such as a \
         cohort by month since signup. Pass small, \
         already aggregated rows inline as objects under data.rows, in full units (128000, not 128 for a \
         title's $128K). Rows already in a CSV, JSON or JSON lines file inside the working folder \
         go as data.file.path, the file's path, instead of being typed into the call; Tiles reads the file \
         itself and runs no command, so write a command's output to a file first. \
         When the user asks for several metrics at once, such as KPI scorecards, \
         a dashboard or an overview, or for cards side by side, draw them all with one \
         {TOOL_NAME} call as a dashboard: the first card's keys at the top level, up to 3 more cards beside it under \
         row, further rows under rows (scorecards together in one row, a wider chart such as a \
         line over months in its own row), and always dashboard {{title, note}} with the shared title and, when there \
         is one, a note (data source, date range). Give every scorecard the metric's \
         recent periods (12 months for a year), not one value, so it shows its change and \
         trend. Title each card with a short metric label of a few words, such as Monthly \
         revenue, and give it no subtitle; the dashboard title \
         and note are written once, so do not repeat them on every card. Do not build an \
         Artifact, web dashboard, web page, HTML or image file, or an ASCII chart for it, \
         unless the user asks for a link, a shareable page or a file. If the tool refuses the call, fix the key it names and call \
         it again."
    );
    #[cfg(debug_assertions)]
    say_pane(&mut text, pane);
    if reach.omni {
        let _ = write!(
            text,
            " When the data lives in Omni, pass data.omni with a topic and its fields instead of \
             rows; find them with Tiles' {OMNI_TOPICS_TOOL} and {OMNI_FIELDS_TOOL} tools, and name the \
             same fully qualified fields under fields. Tiles fetches the rows itself, so do not \
             query them first."
        );
    }
    for offer in &reach.offers {
        text.push(' ');
        text.push_str(offer.instruction.trim());
    }
    match draw {
        Draw::Block => {
            text.push_str(
                " The tool returns a block of [tile:] lines inside a ```tiles code fence: put the \
                 fenced block in your reply exactly as written, fence lines included. The chart \
                 shows in place of the block, so do not tell the user it might not appear.",
            );
            #[cfg(debug_assertions)]
            if pane == Pane::Key {
                text.push_str(PANE_HAS_NO_BLOCK);
            }
        }
        Draw::Text if companion => {
            text.push_str(
                " This terminal shows no pictures, but the Tiles window beside it shows each \
                 chart the tool draws: tell the user in two or three lines what it shows and \
                 that it is in that window, and do not ask them to open anything.",
            );
            if reader == Reader::ByPath {
                text.push_str(" The PNG path in the result is for reference.");
            }
        }
        Draw::Text => text.push_str(
            " This terminal shows no pictures: after the tool draws the chart, tell the user in \
             two or three lines what it shows and give the PNG path from the result, so they can \
             open or share it.",
        ),
        Draw::Image => text.push_str(
            " The chart shows in the tool result, so do not tell the user it might not appear \
             and do not repeat its numbers.",
        ),
    }
    text
}

/// The name `OpenCode`'s configuration gives the Tiles server, so the name
/// its code calls Tiles' tools under.
pub const OPENCODE_SERVER: &str = "tiles";

/// What `OpenCode`'s instruction file says after [`session`] (ADR-202).
/// `OpenCode` 2 runs MCP tools from code in its `execute` tool and keeps
/// each tool's description behind a search of its catalogue, and a model
/// that reads Tiles' long description in slices before its first chart
/// leaves the user waiting. So the file writes the call as that code makes
/// it and gives what the description and schema would: the claim's kinds
/// and tones, the units, the other keys by name and each of `forms` with
/// its roles. With a `pane`, it writes the pane's call too, as a call form
/// alone: when to open the pane is said only by [`session`]. Under
/// [`Pane::Key`] that is the chart call with the key, then the pane's tool
/// for a chart drawn before (ADR-203); under [`Pane::Tool`], the chart
/// call with the key where the chart tool lists it, and otherwise the
/// pane's tool. A build without the pane (ADR-070) ignores `pane` and never
/// names it.
#[must_use]
pub fn code_mode(
    forms: &[FormEntry],
    #[cfg_attr(not(debug_assertions), allow(unused_variables))] pane: Pane,
) -> String {
    let server = OPENCODE_SERVER;
    let mut text = format!(
        " Where you call tools from code in an execute tool, the {TOOL_NAME} call is `await \
         tools.{server}.{TOOL_NAME}({{title, form, claim, fields, data}})`, its keys the \
         object's own"
    );
    #[cfg(debug_assertions)]
    match pane {
        Pane::None => {}
        Pane::Tool => {
            let _ = write!(
                text,
                ", a call for the pane adds `{PANE_KEY}: true` to them where the {TOOL_NAME} \
                 tool lists that key, and otherwise the pane's is `await \
                 tools.{server}.{OPEN_TOOL}({{card}})`"
            );
        }
        Pane::Key => {
            let _ = write!(
                text,
                ", a call for the pane adds `{PANE_KEY}: true` to them, and a chart already \
                 drawn opens there with `await tools.{server}.{OPEN_TOOL}({{card}})`"
            );
        }
    }
    let names = |all: &[&str]| all.join(", ");
    let kinds: Vec<&str> = ClaimKind::ALL.iter().map(|k| k.name()).collect();
    let tones: Vec<&str> = Tone::ALL.iter().map(|t| t.name()).collect();
    let units: Vec<&str> = Unit::ALL.iter().map(|u| u.name()).collect();
    let schema = tiles_intent::schema::intent_schema(forms);
    let told = ["v", "title", "form", "claim", "fields", "data", "unit"];
    let others: Vec<&str> = schema["properties"]
        .as_object()
        .map(|p| {
            p.keys()
                .map(String::as_str)
                .filter(|k| !told.contains(k))
                .collect()
        })
        .unwrap_or_default();
    let _ = write!(
        text,
        ". This text holds all such a call needs, so make it without searching for the tool \
         first; search only for a key this text names and does not explain. claim is {{kind, \
         tone}}: kind is one of {}, and tone one of {}. unit, for values that have one, is one \
         of {}, with the values in full units and a percent in points. The other keys, all \
         optional: {}. The forms, each with the roles fields names a column for (? marks an \
         optional role): ",
        names(&kinds),
        names(&tones),
        names(&units),
        names(&others),
    );
    let forms: Vec<String> = forms
        .iter()
        .map(|f| {
            let roles: Vec<String> = f
                .roles
                .iter()
                .map(|r| format!("{}{}", r.name, if r.required { "" } else { "?" }))
                .collect();
            format!("{} ({})", f.name, roles.join(", "))
        })
        .collect();
    text.push_str(&forms.join("; "));
    text.push('.');
    text
}

#[cfg(test)]
mod tests {
    use super::session as session_for;
    use super::{Draw, Pane, Reader};
    use crate::source::{Offer, Reach};

    /// The instruction a reader given no path gets, with no pane.
    fn session(draw: Draw, companion: bool, reach: &Reach) -> String {
        session_for(draw, companion, Reader::ById, reach, Pane::None)
    }

    /// The pane's sentence where the pane's tool opens it (ADR-202), which
    /// gives way to the chart call's key where the chart tool lists it
    /// (ADR-203).
    const PANE: &str = " When the user asks for a dashboard, or for an overview, report or \
        several metrics to explore or keep open, show it in the pane beside this terminal, \
        without asking. Where the chart tool lists a pane key, send pane: true at the top level \
        of that one chart call and do not call Tiles' pane_open tool for it. Where it lists \
        none, draw it with that one chart call, then at once call Tiles' pane_open tool with the \
        card id from the chart result. A single chart or a short answer stays inline, with no \
        pane.";

    /// The pane's sentence where the chart call's own key opens it
    /// (ADR-203).
    const KEY: &str = " When the user asks for a dashboard, or for an overview, report or \
        several metrics to explore or keep open, show it in the pane beside this terminal: send \
        pane: true at the top level of that one chart call, without asking, and it opens there \
        with nothing drawn in the conversation, so do not draw it a second time. A chart already \
        drawn opens there with Tiles' pane_open tool and its card id. A single chart or a short \
        answer stays inline, with no pane.";

    /// What the block sentence goes on with where the key opens the pane
    /// (ADR-203).
    const NO_BLOCK: &str = " A call that opened in the pane beside the terminal returns no \
        block: put none in your reply for it.";

    /// ADR-202: a plain ask for numbers is answered with a chart, the user
    /// never names Tiles, and a dashboard always has its title.
    #[test]
    fn a_plain_ask_for_numbers_is_answered_with_the_chart_tool() {
        for draw in [Draw::Image, Draw::Block, Draw::Text] {
            let t = session(draw, false, &Reach::default());
            assert!(
                t.contains(
                    "Answer with Tiles' chart tool whenever your answer would show figures that \
                     compare, rank, break down or change over time"
                ) && t.contains("\"show me sales by month\"")
                    && t.contains("\"what are the revenue numbers by region?\"")
                    && t.contains("even when the user names no tool and asks for no chart.")
                    && t.contains("One value or a yes or no stays text.")
                    && t.contains("The user never needs to name Tiles."),
                "{t}"
            );
            assert!(
                t.contains("and always dashboard {title, note} with the shared title"),
                "{t}"
            );
            assert!(!t.contains("When the user asks for a chart, graph"), "{t}");
        }
    }

    /// A guard kept since the owner's look 1b (26 Dec 2026). Asked "What
    /// were our monthly revenue numbers by region over the past year?", a
    /// build without these two points mostly answered with a plain table
    /// and no chart, or drew the chart and then repeated every number as a
    /// table; with them, every run charted and none repeated a table. So on
    /// the composed block route the session instruction, the text Codex's
    /// `developer_instructions` and `OpenCode`'s `instructions.md` are both
    /// built from, must still send a plain ask for numbers to the chart
    /// tool, and the chart's result must still ask for a reply of the
    /// model's own line or two with none of the chart's numbers. `OpenCode`
    /// adding [`super::code_mode`] after that text is covered in
    /// `tiles-cli`'s `addons.rs`. Only the phrases that carry those points
    /// are matched, so rewording elsewhere leaves this test alone.
    #[test]
    fn a_plain_numbers_ask_is_charted_and_no_table_follows_the_chart() {
        for pane in [Pane::None, Pane::Tool, Pane::Key] {
            let text = session_for(Draw::Block, false, Reader::ById, &Reach::default(), pane);
            let ask = text
                .split(". ")
                .find(|s| s.contains("a plain ask to show, compare or list numbers"));
            assert!(
                ask.is_some_and(|s| s.contains("Answer with Tiles' chart tool")
                    && s.contains("even when the user names no tool")),
                "{text}"
            );
        }
        let mut kept = crate::card::tests::card();
        kept.faces[0].fetched = Some("file".into());
        for card in [crate::card::tests::card(), kept] {
            let result = crate::card::text_result(&card, Draw::Block, false, &[], Reader::ById);
            let reply = result
                .lines()
                .find(|l| l.starts_with("Reply after the chart:"));
            assert!(
                reply.is_some_and(|l| l.contains(" own line") && l.contains("none of its numbers")),
                "{result}"
            );
        }
    }

    /// One measure over periods for a few series is steered to a line, even
    /// when the user asks for the numbers: asked for revenue numbers by region
    /// over 12 months, a model drew a grid of 48 values where four lines would
    /// show the rise. A grid stays for two categories or two time scales. The
    /// sentence comes with the form choice, before the rows, and every form
    /// it names is one the build has.
    #[test]
    fn a_measure_over_periods_goes_on_a_line_not_a_grid() {
        const STEER: &str = " One measure over a run of periods for a few series, such as \
            revenue by month for each region, goes on a line (multi-line) rather than a grid of \
            cells, even when the user asks for the numbers; a grid of cells (matrix, \
            calendar-heatmap) is for values where two categories or two time scales meet, such \
            as a cohort by month since signup.";
        for draw in [Draw::Image, Draw::Block, Draw::Text] {
            for reach in [Reach::default(), Reach::omni(true)] {
                let t = session(draw, false, &reach);
                assert_eq!(t.matches(STEER).count(), 1, "{t}");
                let at = t.find(STEER).unwrap();
                assert!(
                    t[..at].contains("pick the form that fits the finding"),
                    "{t}"
                );
                assert!(
                    t[at..].contains("Pass small, already aggregated rows"),
                    "{t}"
                );
            }
        }
        let forms: Vec<&str> = tiles_engine::forms::EMBEDDED
            .iter()
            .map(|(name, _)| *name)
            .collect();
        for name in ["multi-line", "matrix", "calendar-heatmap"] {
            assert!(forms.contains(&name), "{name} is not a form");
        }
    }

    /// ADR-202: the pane's sentence names its tool, and only where the
    /// harness has the pane tools; every other word stays the same. A build
    /// without the pane (ADR-070) never names it.
    #[test]
    fn the_pane_is_named_only_where_its_tools_are() {
        for draw in [Draw::Image, Draw::Block, Draw::Text] {
            for reach in [Reach::default(), Reach::omni(true)] {
                for reader in [Reader::ById, Reader::ByPath] {
                    let without = session_for(draw, true, reader, &reach, Pane::None);
                    let with = session_for(draw, true, reader, &reach, Pane::Tool);
                    assert!(!without.contains("pane"), "{without}");
                    if !cfg!(debug_assertions) {
                        assert_eq!(with, without);
                        continue;
                    }
                    assert_eq!(with.matches(PANE).count(), 1, "{with}");
                    assert_eq!(with.replacen(PANE, "", 1), without);
                    assert!(with.contains("call it again. When the user asks for a dashboard"));
                }
            }
        }
    }

    /// ADR-203: where the chart call's own key opens the pane, the pane's
    /// sentence says to send the key on the dashboard's one call and never
    /// to draw it first, and names the pane's tool only for a chart already
    /// drawn; where a reply is told to carry the tool's block, it goes on
    /// to say such a call has none. Every other word stays the same, and a
    /// build without the pane (ADR-070) says none of it.
    #[test]
    fn the_key_is_named_where_the_chart_call_opens_the_pane() {
        for draw in [Draw::Image, Draw::Block, Draw::Text] {
            for reach in [Reach::default(), Reach::omni(true)] {
                for reader in [Reader::ById, Reader::ByPath] {
                    let without = session_for(draw, true, reader, &reach, Pane::None);
                    let with = session_for(draw, true, reader, &reach, Pane::Key);
                    if !cfg!(debug_assertions) {
                        assert_eq!(with, without);
                        continue;
                    }
                    assert_eq!(with.matches(KEY).count(), 1, "{with}");
                    assert!(with.contains("call it again. When the user asks for a dashboard"));
                    assert!(!with.contains("draw it with that one chart call"), "{with}");
                    assert!(!with.contains("then at once call"), "{with}");
                    let rest = with.replacen(KEY, "", 1);
                    if draw == Draw::Block {
                        assert!(rest.ends_with(NO_BLOCK), "{rest}");
                        assert_eq!(rest.replacen(NO_BLOCK, "", 1), without);
                    } else {
                        assert_eq!(rest, without);
                    }
                }
            }
        }
    }

    /// ADR-202: `OpenCode`'s file writes the call as its code makes it and
    /// holds what a search of the tool would give, every form with its
    /// roles, every claim kind, tone and unit and every other key by name,
    /// so it can say to make the call without a search; the pane's call is
    /// there only with the pane, and never in a build without it (ADR-070).
    #[test]
    fn opencode_is_given_the_call_and_its_forms_so_it_need_not_search() {
        use tiles_intent::schema::{FormEntry, RoleEntry};
        let role = |name: &str, required| RoleEntry {
            name: name.into(),
            required,
            doc: "what it holds".into(),
        };
        let forms = [
            FormEntry {
                name: "column".into(),
                summary: "Vertical bars".into(),
                roles: vec![role("x", true), role("y", true)],
            },
            FormEntry {
                name: "big-number".into(),
                summary: "One headline number".into(),
                roles: vec![role("y", true), role("x", false), role("target", false)],
            },
        ];
        let without = super::code_mode(&forms, Pane::None);
        let with = super::code_mode(&forms, Pane::Tool);
        let keyed = super::code_mode(&forms, Pane::Key);
        assert!(
            without.starts_with(
                " Where you call tools from code in an execute tool, the chart call is `await \
                 tools.tiles.chart({title, form, claim, fields, data})`, its keys the object's \
                 own. This text holds all such a call needs, so make it without searching for \
                 the tool first; search only for a key this text names and does not explain."
            ),
            "{without}"
        );
        assert!(
            without.ends_with(
                " The forms, each with the roles fields names a column for (? marks an optional \
                 role): column (x, y); big-number (y, x?, target?)."
            ),
            "{without}"
        );
        assert!(
            without.contains(
                " claim is {kind, tone}: kind is one of rank, change, compare, trend, share, \
                 distribution, relation, target, and tone one of good, bad, neutral. unit, for \
                 values that have one, is one of percent, eur, usd, gbp, ms, s, bytes,"
            ),
            "{without}"
        );
        // Every key of the schema is the call's own five, or is named.
        let schema = tiles_intent::schema::intent_schema(&forms);
        for key in schema["properties"].as_object().unwrap().keys() {
            assert!(
                key == "v" || without.contains(key.as_str()),
                "{key} is not named: {without}"
            );
        }
        assert!(!without.contains("pane"), "{without}");
        let pane = ", a call for the pane adds `pane: true` to them where the chart tool lists \
            that key, and otherwise the pane's is `await tools.tiles.pane_open({card})`";
        // ADR-203: where the chart call's key opens the pane, the call for
        // the pane is the chart call with the key.
        let key = ", a call for the pane adds `pane: true` to them, and a chart already drawn \
            opens there with `await tools.tiles.pane_open({card})`";
        if cfg!(debug_assertions) {
            assert_eq!(with.matches(pane).count(), 1, "{with}");
            assert_eq!(with.replacen(pane, "", 1), without);
            assert_eq!(keyed.matches(key).count(), 1, "{keyed}");
            assert_eq!(keyed.replacen(key, "", 1), without);
            assert!(
                keyed.contains("its keys the object's own, a call for the pane adds"),
                "{keyed}"
            );
        } else {
            assert_eq!(with, without);
            assert_eq!(keyed, without);
        }
        for text in [&with, &without, &keyed] {
            assert!(!text.to_lowercase().contains("intent"), "{text}");
            // No form's summary: the file is read on every turn.
            assert!(!text.contains("Vertical bars"), "{text}");
        }
    }

    // ADR-203: where a reply is told to carry the tool's block and the
    // chart call's key opens the pane, the instruction says a call that
    // opened there has none. A session whose chart calls never open the
    // pane is not told so, no other route is told to copy anything, and a
    // build without the pane says nothing.
    #[test]
    fn the_block_sentence_excepts_a_call_that_opened_in_the_pane() {
        const EXCEPT: &str = "returns no block: put none in your reply for it.";
        let told = |draw, companion, pane| {
            session_for(draw, companion, Reader::ById, &Reach::default(), pane)
        };
        let block = told(Draw::Block, false, Pane::Key);
        assert_eq!(block.contains(EXCEPT), cfg!(debug_assertions), "{block}");
        if cfg!(debug_assertions) {
            assert!(
                block.find("put the fenced block in your reply") < block.find(EXCEPT),
                "{block}"
            );
        }
        for pane in [Pane::None, Pane::Tool] {
            assert!(!told(Draw::Block, false, pane).contains("no block"));
        }
        for (draw, companion) in [
            (Draw::Image, false),
            (Draw::Text, false),
            (Draw::Text, true),
        ] {
            assert!(!told(draw, companion, Pane::Key).contains("no block"));
        }
    }

    /// ADR-084: Claude Code's result keeps the path, so its instruction still
    /// says what it is there for; every other word is the same.
    #[test]
    fn the_companion_instruction_names_the_path_to_claude_code_alone() {
        for draw in [Draw::Image, Draw::Block, Draw::Text] {
            for companion in [false, true] {
                let reach = Reach::default();
                let by_id = session(draw, companion, &reach);
                let told = if draw == Draw::Text && companion {
                    format!("{by_id} The PNG path in the result is for reference.")
                } else {
                    by_id
                };
                assert_eq!(
                    session_for(draw, companion, Reader::ByPath, &reach, Pane::None),
                    told
                );
            }
        }
    }

    #[test]
    fn the_block_instruction_asks_for_the_block() {
        let t = session(Draw::Block, false, &Reach::default());
        assert!(t.contains("Tiles' chart tool") && t.contains("block of [tile:] lines"));
        // OpenCode draws a bare [tile:] line as a link without its brackets,
        // so the block must reach every harness inside a fence (ADR-052).
        assert!(
            t.contains("inside a ```tiles code fence") && t.contains("fence lines included"),
            "{t}"
        );
        assert!(
            !t.contains("plain lines") && !t.contains("never inside"),
            "{t}"
        );
        assert!(t.contains("rows inline as objects under data.rows"), "{t}");
        // A file's rows are read by Tiles, never typed into the call, and
        // Tiles runs no command for them (ADR-170).
        assert!(
            t.contains(
                "go as data.file.path, the file's path, instead of being typed into the call"
            ) && t.contains("runs no command"),
            "{t}"
        );
        assert!(t.contains("several metrics at once"), "{t}");
        assert!(t.contains("further rows under rows"), "{t}");
        assert!(t.contains("12 months for a year"), "{t}");
        assert!(t.contains("short metric label"), "{t}");
        assert!(!t.contains("data.omni"));
    }

    #[test]
    fn the_text_route_names_the_companion_window_only_when_it_is_on() {
        let off = session(Draw::Text, false, &Reach::default());
        assert!(
            off.ends_with("give the PNG path from the result, so they can open or share it."),
            "{off}"
        );
        assert!(!off.contains("Tiles window"), "{off}");
        let on = session(Draw::Text, true, &Reach::default());
        assert!(
            on.ends_with(
                " This terminal shows no pictures, but the Tiles window beside it shows each \
                 chart the tool draws: tell the user in two or three lines what it shows and \
                 that it is in that window, and do not ask them to open anything."
            ),
            "{on}"
        );
        assert!(
            !on.contains("so they can open") && !on.contains("PNG"),
            "{on}"
        );
        for draw in [Draw::Image, Draw::Block] {
            assert_eq!(
                session(draw, true, &Reach::default()),
                session(draw, false, &Reach::default()),
                "{draw:?} has no companion window"
            );
        }
    }

    #[test]
    fn omni_is_mentioned_only_when_configured() {
        assert!(session(Draw::Image, false, &Reach::omni(true)).contains("Tiles' omni_topics"));
        assert!(!session(Draw::Image, false, &Reach::omni(true)).contains("```tiles"));
    }

    #[test]
    fn a_configured_source_adds_its_own_sentences() {
        let reach = Reach {
            omni: false,
            offers: vec![Offer {
                name: "warehouse",
                origin: "BigQuery",
                tools: Vec::new(),
                instruction: " Pass data.warehouse for warehouse rows. ".into(),
                chart_line: String::new(),
                tool_timeout: std::time::Duration::from_secs(300),
            }],
        };
        let t = session(Draw::Image, false, &reach);
        assert!(
            t.contains("call it again. Pass data.warehouse for warehouse rows. The chart"),
            "{t}"
        );
        assert!(!t.contains("data.omni"));
        assert!(!session(Draw::Image, false, &Reach::default()).contains("data.warehouse"));
    }
}
