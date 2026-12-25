//! The session instruction that makes the model choose the tile.
//!
//! Harnesses rank their own tools' instructions (Claude Code's Artifact tool,
//! for one) above an MCP tool's description, so a model asked for a chart
//! builds a web page unless the session itself says to use Tiles. In the
//! prototype, three coding tools each picked the tile 0 of 2 times without
//! this text and nearly always with it. Every harness gets the same words
//! through its own launch option: the MCP `instructions` field, Claude Code's
//! `--append-system-prompt`, Codex's `developer_instructions`, `OpenCode`'s
//! `instructions` file and Pi's system prompt section.

use crate::source::Reach;
use std::fmt::Write as _;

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

/// The exception to the block sentence in a build that has the pane: a
/// chart call that opened there returns no block (ADR-203), so a model told
/// to copy one does not look for it or make one up.
#[cfg(debug_assertions)]
pub const PANE_HAS_NO_BLOCK: &str = " A call that opened in the pane beside the terminal returns \
    no block: put none in your reply for it.";
/// A build without the pane opens nothing there, and says nothing of it.
#[cfg(not(debug_assertions))]
pub const PANE_HAS_NO_BLOCK: &str = "";

/// The instruction text, with a sentence for Omni and each configured
/// source in `reach`. Under [`Draw::Text`] with `companion`, where `tiles
/// run`'s companion window shows the cards ([`crate::companion_from_env`],
/// ADR-046), it says the chart shows there and asks for no PNG path, which
/// [`Reader::ByPath`] alone is told is there for reference.
#[must_use]
pub fn session(draw: Draw, companion: bool, reader: Reader, reach: &Reach) -> String {
    let mut text = format!(
        "This terminal session runs with Tiles, which draws chart cards inline in the user's \
         terminal. When the user asks for a chart, graph, plot or other data visual, answer with \
         Tiles' {TOOL_NAME} tool. Send its keys (title, form, claim, fields, data, in that order) at the top \
         level of the call, never nested under another key; pick the form that fits the finding, name \
         the column for each role the form declares, write the finding itself as the title, set \
         the claim's kind and tone, and highlight only when the title makes a claim about items it \
         names: \"Berlin leads\" highlights Berlin, while a plain trend or overview such as \
         \"Weekly signups\" gets no highlight, so one series draws every mark in the accent and \
         several series keep their category colours. Pass small, \
         already aggregated rows inline as objects under data.rows, in full units (128000, not 128 for a \
         title's $128K). Rows already in a CSV, JSON or JSON lines file inside the working folder \
         go as data.file with its path instead of being typed into the call; Tiles reads the file \
         itself and runs no command, so write a command's output to a file first. \
         When the user asks for several metrics at once, such as KPI scorecards, \
         a dashboard or an overview, or for cards side by side, draw them all with one \
         {TOOL_NAME} call as a dashboard: the first card's keys at the top level, up to 3 more cards beside it under \
         row, further rows under rows (scorecards together in one row, a wider chart such as a \
         line over months in its own row), and dashboard with the shared title and, when there \
         is one, a note (data source, date range). Give every scorecard the metric's \
         recent periods (12 months for a year), not one value, so it shows its change and \
         trend. Title each card with a short metric label of a few words, such as Monthly \
         revenue, and give it no subtitle; the dashboard title \
         and note are written once, so do not repeat them on every card. Do not build an \
         Artifact, web dashboard, web page, HTML or image file, or an ASCII chart for it, \
         unless the user asks for a link, a shareable page or a file. If the tool refuses the call, fix the key it names and call \
         it again."
    );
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
            text.push_str(PANE_HAS_NO_BLOCK);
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

#[cfg(test)]
mod tests {
    use super::session as session_for;
    use super::{Draw, Reader};
    use crate::source::{Offer, Reach};

    /// The instruction a reader given no path gets.
    fn session(draw: Draw, companion: bool, reach: &Reach) -> String {
        session_for(draw, companion, Reader::ById, reach)
    }

    // ADR-203: where a reply is told to carry the tool's block, a build
    // with the pane says a call that opened there has none. No other route
    // is told to copy anything, and a build without the pane says nothing.
    #[test]
    fn the_block_sentence_excepts_a_call_that_opened_in_the_pane() {
        const EXCEPT: &str = "returns no block: put none in your reply for it.";
        let block = session(Draw::Block, false, &Reach::default());
        assert_eq!(block.contains(EXCEPT), cfg!(debug_assertions), "{block}");
        if cfg!(debug_assertions) {
            assert!(
                block.find("put the fenced block in your reply") < block.find(EXCEPT),
                "{block}"
            );
        }
        for (draw, companion) in [
            (Draw::Image, false),
            (Draw::Text, false),
            (Draw::Text, true),
        ] {
            assert!(!session(draw, companion, &Reach::default()).contains("no block"));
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
                assert_eq!(session_for(draw, companion, Reader::ByPath, &reach), told);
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
            t.contains("go as data.file with its path instead of being typed into the call")
                && t.contains("runs no command"),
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
