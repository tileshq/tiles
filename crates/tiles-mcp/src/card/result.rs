//! The card's text result.

use std::fmt::Write as _;

use super::{Card, Face};
use crate::instructions::{Draw, Reader};

/// The result's first sentence: what was drawn, its id and its cells.
/// `adapters/claude/hooks/card.ts` reads it, so a new wording changes there
/// too; `fixtures/claude/results.json` holds both sides to the same words.
fn opening(card: &Card) -> String {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let (cols, rows) = card.cells;
    match card.faces.as_slice() {
        [face] => format!(
            "Tiles drew \"{}\" as a {} card (id {}, {cols}x{rows} cells).",
            clean(&face.title),
            face.form,
            card.id,
        ),
        faces => {
            let list: Vec<String> = faces
                .iter()
                .map(|f| format!("\"{}\" ({})", clean(&f.title), f.form))
                .collect();
            let what = match &card.heading {
                Some(title) => format!(
                    "a dashboard \"{}\" of {} cards in {} rows",
                    clean(title),
                    faces.len(),
                    card.lines
                ),
                None if card.lines == 1 => {
                    format!("{} cards side by side in one row", faces.len())
                }
                None if card.lines == faces.len() => {
                    format!("{} cards one above the other", faces.len())
                }
                None => format!("{} cards in {} rows", faces.len(), card.lines),
            };
            format!(
                "Tiles drew {what} as one picture (id {}, {cols}x{rows} cells): {}.",
                card.id,
                list.join(", ")
            )
        }
    }
}

/// The values on the card, or why a fetched card's are not listed.
fn list_values(
    out: &mut String,
    card: &Card,
    path: &str,
    shared: &dyn Fn(&Face) -> bool,
    names_file: bool,
) {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let one = card.faces.len() == 1;
    for face in &card.faces {
        let summary = tiles_term::fallback::summary(&face.title, &face.values, path);
        if shared(face) {
            if one {
                out.push_str("\nValues on the card:\n");
            } else {
                let _ = writeln!(out, "\nValues on \"{}\":", clean(&face.title));
            }
            for line in &summary[1..summary.len() - 1] {
                // The mod takes the last `PNG:` line for Tiles' own, so with
                // none to come a value line is not left to stand as one.
                if !names_file && line.trim_start().starts_with("PNG: /") {
                    out.push_str("  - ");
                    out.push_str(line.trim_start());
                } else {
                    out.push_str(line);
                }
                out.push('\n');
            }
        } else if one {
            let _ = writeln!(
                out,
                "\nThe rows came from {}, so the values on the card stay on this machine and \
                 are not in this result.",
                clean(face.fetched.as_deref().unwrap_or_default())
            );
        } else {
            let _ = writeln!(
                out,
                "\nThe rows of \"{}\" came from {}, so its values stay on this machine and are \
                 not in this result.",
                clean(&face.title),
                clean(face.fetched.as_deref().unwrap_or_default())
            );
        }
    }
}

/// The card's text result: what every host shows when it draws no image,
/// and what the model reads. It never holds the picture. The values on the
/// card are listed for rows the model sent (ADR-005); for rows Tiles
/// fetched from Omni or a warehouse, or read from a file, they stay on this
/// machine unless the origin is in `shared` (`TILES_OMNI_VALUES_TO_MODEL=1`
/// shares Omni's, `TILES_WAREHOUSE_VALUES_TO_MODEL=1` the warehouse's,
/// `TILES_FILE_VALUES_TO_MODEL=1` a file's, ADR-170), so the model sees
/// only the title it wrote, the form and the id. Under [`Draw::Block`] it
/// asks the model to copy the placeholder block that `tiles run` draws over.
/// With `companion`, where `tiles run`'s companion window already shows the
/// card ([`crate::companion_from_env`], ADR-046), it sends the person to no
/// `tiles open` window (ADR-201). It ends with the PNG's path only for a `reader` given one; another is told what answers where the file is
/// (ADR-084). Its reply note asks for no number of the card, but on the
/// plain text route, and where a card drawn as text in its block's place has
/// no window to show it (ADR-244), where the person sees no chart, it asks
/// for the title's claim and its key numbers, or for a dashboard or row of
/// cards each card's label with its key number (ADR-155), and for a card
/// whose values stay here names no chart to reply after (ADR-195). Its notes to
/// the model come before its last two lines, which are for the person
/// ([`closing`]). A card that takes the text route ([`Card::text_route`])
/// gets the [`Draw::Text`] result: with `companion`, it says the card is in
/// the window beside the terminal and sends the person to no other window.
#[must_use]
pub fn text_result(
    card: &Card,
    draw: Draw,
    companion: bool,
    shared: &[String],
    reader: Reader,
) -> String {
    result(card, draw, companion, shared, reader, None, card.window)
}

/// The note that opens a card's notes once the composed screen gave its
/// session up ([`after_give_up`]).
pub const GAVE_UP: &str = "Tiles stopped drawing cards in this terminal for the rest of this \
    session, so write no ```tiles block for this chart or any later one.";

/// How `card`, made for `tiles run` session `session`, reaches the user:
/// `draw`, unless that is [`Draw::Block`] and the composed screen gave the
/// session up ([`crate::cache::Cache::gave_up`], ADR-230). The harness's
/// bytes then reach the terminal untouched and a block's rows would show
/// as raw `[tile:]` rows, so the card takes [`Draw::Text`] and its notes
/// open with [`GAVE_UP`].
pub fn after_give_up(
    card: &mut Card,
    draw: Draw,
    cache: &crate::cache::Cache,
    session: Option<u64>,
) -> Draw {
    if draw != Draw::Block || !session.is_some_and(|s| cache.gave_up(s)) {
        return draw;
    }
    card.notes.insert(0, GAVE_UP.to_string());
    Draw::Text
}

/// [`text_result`] for a card that was asked for the pane and drawn inline
/// instead, since no pane came up (ADR-203): the same result, with `why` as
/// a paragraph of its own before the reply note, so it is read as a note to
/// the model and the last two lines stay the person's. `why` says that the
/// pane is not up and holds the pane's own words, the command the user may
/// run among them on a line of its own ([`gives_command`]). The person
/// reads `why` only in the reply, since a harness folds the result away, so
/// the reply note asks for it after the model's own lines: the reason in
/// plain words, and the command as written where there is one. That is all
/// the result asks the reply to tell: it does not also ask for `tiles
/// open`, which a short reply gave in place of the command.
#[must_use]
pub fn inline_instead(
    card: &Card,
    draw: Draw,
    companion: bool,
    shared: &[String],
    reader: Reader,
    why: &str,
) -> String {
    result(
        card,
        draw,
        companion,
        shared,
        reader,
        Some(why),
        card.window,
    )
}

/// Whether `why`, the pane's words on why it is not up, hold a command for
/// the user to run: a line of its own after words that end in a colon, as
/// every opener writes it (ADR-073).
fn gives_command(why: &str) -> bool {
    let mut parts = why.split("\n\n").map(str::trim);
    let mut before = parts.next().unwrap_or_default();
    parts.any(|part| {
        let command = before.ends_with(':') && !part.is_empty() && !part.contains('\n');
        before = part;
        command
    })
}

/// The text result of a card opened in the pane beside the terminal and
/// drawn nowhere in the conversation (ADR-203). It holds nothing a surface
/// draws a card from: no placeholder block, no `PNG:` line and no cells
/// clause, which `adapters/claude/hooks/card.ts` reads. It opens with what
/// was opened and `said`, the pane's own words on where it is; lists the
/// values as [`text_result`] does, under the same rule for fetched rows;
/// gives the notes that are true of the call, not those of the picture's
/// layout, which the pane does not use; and ends with the reply note and
/// two lines for the person (ADR-121). Only a build with the pane writes
/// one, and only it holds the name of the tool that reads the pane
/// (ADR-070).
#[cfg(any(debug_assertions, feature = "nightly"))]
#[must_use]
pub fn pane_result(card: &Card, said: &str, shared: &[String]) -> String {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let shared = |f: &Face| f.fetched.as_ref().is_none_or(|o| shared.contains(o));
    let id = &card.id;
    let (what, short) = match (card.faces.as_slice(), &card.dashboard) {
        ([face], _) => {
            let one = format!("\"{}\" as a {} card", clean(&face.title), face.form);
            (one.clone(), one)
        }
        (faces, Some(heading)) => (
            format!(
                "the dashboard \"{}\" of {} cards",
                clean(heading),
                faces.len()
            ),
            format!(
                "the dashboard \"{}\", {} cards,",
                clean(heading),
                faces.len()
            ),
        ),
        (faces, None) => (
            format!("{} cards", faces.len()),
            format!("{} cards", faces.len()),
        ),
    };
    let mut out = format!("Tiles opened {what} in the pane beside this terminal (card {id})");
    if card.faces.len() > 1 {
        let list: Vec<String> = card
            .faces
            .iter()
            .map(|f| format!("\"{}\" ({})", clean(&f.title), f.form))
            .collect();
        let _ = write!(out, ": {}", list.join(", "));
    }
    out.push_str(".\n");
    if !said.trim().is_empty() {
        out.push_str(said.trim_end());
        out.push('\n');
    }
    list_values(&mut out, card, "", &shared, false);
    out.push('\n');
    let faces = card.faces.iter().flat_map(|f| &f.notes);
    let mut notes: Vec<&str> = Vec::new();
    for note in card.notes.iter().chain(faces) {
        if !notes.contains(&note.as_str()) {
            notes.push(note);
        }
    }
    for note in notes {
        out.push_str(&clean(note));
        out.push(' ');
    }
    let _ = writeln!(
        out,
        "The user sees it in the pane and not in this conversation, so put no block, picture \
         or file path in your reply. {} reads what the user picks there.",
        crate::pane::STATE_TOOL
    );
    if card.faces.iter().all(shared) {
        out.push_str("\nReply: 1 own line that says it is open in the pane, none of its numbers\n");
    } else {
        out.push_str(
            "\nReply: 1 own line that says it is open in the pane, none of its numbers, none \
             guessed\n",
        );
    }
    let _ = write!(
        out,
        "\nTiles opened {short} in the pane.\nIt is beside this terminal."
    );
    out
}

/// [`text_result`], with `aside` as a paragraph of its own before the reply
/// note, which then asks for it ([`inline_instead`]). With `window`, `tiles
/// open` shows a card in a window of its own ([`Card::window`]).
pub(super) fn result(
    card: &Card,
    draw: Draw,
    companion: bool,
    shared: &[String],
    reader: Reader,
    aside: Option<&str>,
    window: bool,
) -> String {
    let draw = if card.text_route { Draw::Text } else { draw };
    let no_window = draw == Draw::Block && card.drawn_as_text && !companion && !window;
    let names_file = if draw == Draw::Text && companion {
        reader == Reader::ByPath
    } else {
        reader.given_path(draw)
    };
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let shared = |f: &Face| f.fetched.as_ref().is_none_or(|o| shared.contains(o));
    // First what the person may read: what was drawn, where else to see
    // it, its values and, for a reader given one, its file: a person who
    // opens Claude Code's full transcript reads a result's first lines
    // before the rest (ADR-121).
    let mut out = opening(card);
    out.push('\n');
    out.push_str(&seen_at(card, draw, companion, window));
    out.push('\n');
    let path = card.path.display().to_string();
    list_values(&mut out, card, &path, &shared, names_file);
    if names_file && let Some(png) = tiles_term::fallback::summary("", &[], &path).last() {
        out.push_str(png);
        out.push('\n');
    }
    // Then the notes to the model.
    let mut said = String::new();
    let mut notes: Vec<&str> = card.stacked.iter().map(String::as_str).collect();
    let faces = card.faces.iter().flat_map(|f| &f.notes);
    for note in card.notes.iter().chain(&card.unheaded).chain(faces) {
        if !notes.contains(&note.as_str()) {
            notes.push(note);
        }
    }
    for note in notes {
        said.push(' ');
        said.push_str(&clean(note));
    }
    said.push_str(&drawn_note(card, draw, companion, names_file, no_window));
    out.push('\n');
    out.push_str(said.trim_start());
    if window && aside.is_none() && !companion {
        // `tiles open` shows the card in a window of its own (ADR-023). A
        // card drawn here for want of a pane has `aside` to tell instead.
        let _ = write!(
            out,
            "The user can open this card in a window of its own by running `tiles open {}`.",
            card.id
        );
        if card.faces.len() > 1 || draw == Draw::Text {
            out.push_str(" Tell them so in a few words.");
        }
        out.push('\n');
    }
    if !names_file {
        let _ = writeln!(
            out,
            "If the user asks where its file is, tell them to run `tiles open {}`, which prints \
             the path.",
            card.id
        );
    }
    out.push_str(&copy_note(card));
    if let Some(aside) = aside {
        let _ = writeln!(out, "\n{}", aside.trim_end());
    }
    let all = card.faces.iter().all(shared);
    out.push('\n');
    out.push_str(&reply_note(card, draw, companion, all, no_window, aside));
    out.push_str("\n\n");
    out.push_str(&closing(card, draw, companion, window));
    out
}

/// The one sentence that has the model copy or save the card when the user
/// asks it to, by running the commands itself, and keeps them out of every
/// other reply (ADR-217): card ids are not on screen, so in a coding tool
/// "copy that chart" is how a person gets the picture. A card drawn from
/// fetched rows the commands refuse inside a `tiles run` session
/// ([`super::needs_its_session`]), so for it the model sends the person to
/// their own terminal instead.
fn copy_note(card: &Card) -> String {
    let id = &card.id;
    if super::redraw::drawn_from_fetched(card) {
        return format!(
            "If the user asks to copy or save this chart, tell them to run `tiles copy {id}` or \
             `tiles save {id}` in their own terminal; do not mention them otherwise.\n"
        );
    }
    format!(
        "If the user asks to copy or save this chart, run `tiles copy {id}` or `tiles save \
         {id}` yourself; do not mention them otherwise.\n"
    )
}

/// The note on what the reply holds, in one line. On the plain text route,
/// and where a card drawn as text in its block's place has no window to show
/// it (ADR-244), the person sees no chart, so the reply carries what it
/// would have shown them (ADR-155); `shared` says whether every card's
/// values are in the result. With `aside`, the pane's words on why a card asked for the pane
/// is drawn here, the note then asks for them: the person reads the reason,
/// and the command that opens the pane, only where the reply says them
/// (ADR-203).
fn reply_note(
    card: &Card,
    draw: Draw,
    companion: bool,
    shared: bool,
    no_window: bool,
    aside: Option<&str>,
) -> String {
    let no_chart = (draw == Draw::Text && !companion) || no_window;
    let note = if shared && no_chart {
        if card.faces.len() == 1 {
            "Reply: 1-2 own lines stating the title's claim and its 1-2 key numbers, since the \
             user sees no chart"
        } else {
            "Reply: each card's label with its key number, in 1 short line or a compact list, \
             plus 1 own line of takeaway if the cards share one, since the user sees no chart"
        }
    } else if shared {
        "Reply after the chart: 1-2 own lines, none of its numbers"
    } else if no_chart {
        // No chart to reply after, and no numbers to give (ADR-195).
        "Reply: 1 own line, none of its numbers, none guessed"
    } else {
        "Reply after the chart: 1 own line, none of its numbers, none guessed"
    };
    let mut note = note.to_string();
    if let Some(aside) = aside {
        note.push_str("; then tell the user in plain words why it is not in the pane");
        if gives_command(aside) {
            note.push_str(
                ", and give them the command to run in a split, on a line of its own, exactly \
                 as written above",
            );
        }
    }
    note
}

/// The note to the model on how the card reaches the person: the block to
/// copy, the window beside the terminal that shows a card on the text
/// route, the PNG's path to give, or the chart below the result. Where no
/// window shows a card drawn as text, the block's note says the terminal
/// draws its one line, not the chart (ADR-244).
fn drawn_note(
    card: &Card,
    draw: Draw,
    companion: bool,
    names_file: bool,
    no_window: bool,
) -> String {
    if draw == Draw::Block {
        let rows = card.block.1;
        let lines = block_lines(card, &|k| std::env::var(k).ok());
        let draws = if no_window {
            "the terminal draws the card's one line in their place"
        } else {
            "the terminal draws the chart in their place"
        };
        format!(
            " Put all {rows} lines of this block in your reply exactly as written and in order, \
             inside the ```tiles code fence shown, fence lines included; {draws}, so no link, \
             file or artifact is needed.\n\n```tiles\n{}\n```\n",
            lines.join("\n")
        )
    } else if draw == Draw::Text && companion {
        let mut note =
            " The user already sees the card in the Tiles window beside this terminal; say \
                        so in one line and do not ask them to open anything."
                .to_string();
        if names_file {
            note.push_str(" The PNG path above is for reference.");
        }
        note.push('\n');
        note
    } else if draw == Draw::Text && card.notes.iter().any(|n| n == GAVE_UP) {
        " The card was saved as a PNG; give the user its path.\n".to_string()
    } else if draw == Draw::Text {
        " This terminal shows no pictures, so the card was saved as a PNG; give the user its path.\n"
            .to_string()
    } else {
        " The user sees the chart below this result.\n".to_string()
    }
}

/// The result's last two lines, written for the person: Codex shows a
/// result's last two lines under its `Called` row, so they say what was
/// drawn and where to see it, and nothing to the model (ADR-121).
fn closing(card: &Card, draw: Draw, companion: bool, window: bool) -> String {
    let clean = |s: &str| tiles_term::sanitize::line(s, 200);
    let what = match (card.faces.as_slice(), &card.heading) {
        ([face], _) => format!(
            "Tiles drew \"{}\" as a {} card.",
            clean(&face.title),
            face.form
        ),
        (faces, Some(heading)) => format!(
            "Tiles drew the dashboard \"{}\", {} cards.",
            clean(heading),
            faces.len()
        ),
        (faces, None) => format!("Tiles drew {} cards as one picture.", faces.len()),
    };
    format!("{what}\n{}", seen_at(card, draw, companion, window))
}

/// Where the person sees the card besides the terminal, in one line: with
/// `window`, in a window of its own ([`Card::window`]).
fn seen_at(card: &Card, draw: Draw, companion: bool, window: bool) -> String {
    if draw == Draw::Text && companion {
        "It is in the Tiles window beside this terminal.".to_string()
    } else if companion {
        "It is drawn as text in this terminal.".to_string()
    } else if window {
        format!("`tiles open {}` shows it in a window of its own.", card.id)
    } else {
        format!("`tiles open {}` prints its file's path.", card.id)
    }
}

/// The block the model copies, as `env` asks for it: a composed run alone
/// asks for tokens without the title ([`crate::BARE_BLOCK_ENV`]) and for the
/// short rows ([`crate::SHORT_ROWS_ENV`]).
pub(super) fn block_lines(card: &Card, env: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let (cols, rows) = card.block;
    let lines = if crate::short_rows_from_env(env) {
        tiles_term::block::short_lines
    } else {
        tiles_term::block::lines
    };
    let mut lines = lines(&card.id, rows, &card.title, usize::from(cols));
    if crate::bare_block_from_env(env)
        && let Some(first) = lines.first_mut()
    {
        first.truncate(tiles_term::block::TOKEN_LEN);
    }
    lines
}
