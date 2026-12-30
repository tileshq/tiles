# ADR-244: On the text route a card is one line, its title and where it is

- Status: Accepted (SAI-517, main's decision of 30 Dec 2026); amends [ADR-004](ADR-004-surfaces.md) and [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md)
- Date: 2026-12-30
- Decision: On the text route a card is one line, `▍ ` + its title + ` · ` + where the card is, wrapped to the block's width, with no value rows, no count of those left out and no file path; the chart result the model reads is unchanged

## Context

In a recording of OpenCode in herdr in Rex, a chart card drawn as text in its block's place printed its title, 12 value rows, `... 6 more` and `PNG: /Users/<name>/Library/Caches/tiles/cards/<id>.png` into the conversation. The reply then repeated the numbers that had been printed under the chart.

The text came from `crates/tiles-mcp/src/card/save.rs`: `text_of` built it from `tiles_term::fallback::summary` (title, values and PNG line), and `save` wrote it into the card's geometry as `"text"`, wrapped by `tiles_term::fallback::block` to the room the terminal leaves when `look.text` is set. The text sink in `tiles-term` draws whatever `"text"` holds.

## Decision

- **One line.** On the text route a card is `▍ ` + its title + ` · ` + where the card is, built by `tiles_term::fallback::line`, wrapped to the block's width as any text line is, so no row is wider than the room.
- **The three places.** Where the card is, exactly one of: `in the Tiles window beside this terminal` when the server's environment has `TILES_COMPANION=1` ([ADR-046](ADR-046-companion-window-on-the-text-route.md)); else on macOS `tiles open <id> shows it in a window of its own`; else `tiles open <id> prints its file's path`.
- **No values, no count, no path.** The text drawn in the block's place holds no value rows, no `… N more` count of values left out and no file path. `tiles_term::fallback::block` wraps every line and keeps the first `MAX_TEXT_LINES - 1` rows, then a count of the rows left out.
- **The result the model reads is unchanged.** `text_result`, `list_values`, the `PNG:` line and the reply notes do not change; the result still lists the values and, for a reader given one, the path. Only its note on the block to copy reads `Put the 1 line of this block in your reply exactly as written, ...` where the block is one line, as a card drawn as text now often is, in place of `Put all 1 lines of this block ... and in order`. `tiles_term::fallback::summary` and `MAX_VALUE_LINES` stay as they are for it. The line is drawn by the composed screen into the terminal and never reaches the model.
- **The text route for characters the text card cannot write.** It is decided on the line alone: a Korean title still takes the text route, while a value label the text card cannot write no longer does, since no value is drawn; such a card keeps its block.

## Consequences

- With the companion window open, the person sees in the terminal that the card is in the Tiles window beside this terminal. On macOS without it, the line says `tiles open <id>` shows it in a window of its own. Elsewhere it says `tiles open <id>` prints its file's path. In every case the card takes one line, wrapped at the terminal's width, and the reply goes on right under it.
- The person no longer sees the card's values or a cache path printed in the conversation on the text route. The model's chart result is as before: in a session that draws each card as text it still lists the values the model sent, and its reply note still asks for none of the card's numbers. Whether a real model then leaves the numbers out is shown only by a real model, as in ADR-081.
- A card with a Korean title still takes the text route and keeps the result that gives its title and values in the person's own script, while a card whose only character the text card cannot write was in a value label is drawn as its one line, in a block of that line's rows.
- Tests: `crates/tiles-term/src/fallback.rs` (`a_chart_on_the_text_route_is_one_line_with_no_values_and_no_path`, `a_block_is_every_line_wrapped_and_at_most_its_most_rows`), `crates/tiles-mcp/src/card/save.rs` (`a_cards_text_is_one_line_of_its_title_and_where_it_is`), `crates/tiles-mcp/src/card/tests.rs` (`a_text_sessions_block_is_as_tall_as_the_cards_text`, `a_text_card_beside_the_window_names_the_window`, `a_card_out_of_a_text_session_holds_the_same_one_line`, `a_label_the_text_card_cannot_write_is_not_drawn_so_the_card_keeps_its_block`, `a_korean_title_takes_the_text_route`), `crates/tiles-term/tests/hostile.rs` (`the_placeholder_block_and_the_summary_are_plain`), `crates/tiles-term/tests/property.rs` (`random_text_through_every_path_comes_out_plain`) and `crates/tiles-cli/tests/pty.rs` (`a_picture_passes_a_multiplexer_to_the_terminal_its_variables_name`, `a_terminal_without_images_draws_each_card_as_its_text`, `a_card_drawn_as_text_takes_the_rows_of_its_text_and_no_more`).
