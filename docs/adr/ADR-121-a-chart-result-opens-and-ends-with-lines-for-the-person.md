# ADR-121: A chart result opens with three lines for the person and ends with two, and its notes to the model sit between them

- Status: Accepted (the maintainer's task of 2 December, the choice of 3 December); amends [ADR-081](ADR-081-a-row-that-is-no-object.md)'s last line; its reply note amended 14 Dec 2026 by [ADR-155](ADR-155-on-the-text-route-the-reply-gives-the-cards-numbers.md): on the plain text route, where the person sees no chart, it asks for the title's claim and its key numbers, or each card's label with its key number
- Date: 2026-12-03
- Decision: A chart result opens with what was drawn, where else to see it and its values, ends with two lines saying what was drawn and where to see it, and holds its notes to the model, the reply note last among them, in between

## Context

Some agents show part of a tool's result text to the person. Each agent's rule comes from its own bytes, recorded under kitty 0.32.2 with the scripted loopback model:

- **Codex 0.172.0** shows a result's last two lines that hold any text under its `• Called tiles.<tool>` row. Tiles' result ended with two notes to the model, so the person read `If the user asks where its file is, tell them to run `tiles open a987b5`, which prints the path.` and `Reply after the chart: 1-2 own lines, none of its numbers` (`fixtures/agents/call-lines.json`).
- **Claude Code 2.1.333** shows no line of a finished call's result in its view: the row reads `Called tiles`, with Tiles' own server in xterm (no picture) as with a stand-in server's short and long results. Its full transcript (Ctrl+O) shows the call, then the whole result, first line first, so a person who opens it reads the result's first lines before the rest. Tiles' first line ran on into a note to the model (`The user sees the chart below this result.`, or the block's copy instruction).
- `OpenCode` hides a tool's output unless the person turns it on, and Pi draws Tiles' own result row; both were read in code, not probed.

MCP lets a server mark a content block for the assistant alone (`annotations.audience: ["assistant"]`). A stand-in server tried it, with the person's line in one block and the model's text in a second block marked for the assistant, and with both in one block. Codex 0.172.0 and Claude Code 2.1.333 each showed the marked block to the person, in both layouts, and each gave the model every block. The mark hides nothing in either agent.

ADR-081 made the reply note the result's last line, so a harness that shows the result shows something plain, and it weighed leaving the note to the session instruction. A server started without `tiles run` may never deliver that instruction, so the note stays in the result.

## Decision

The result reads, in order:

1. **For the person, first.** The opening (`Tiles drew "<title>" as a <form> card (id <id>, <cols>x<rows> cells).`, which the Claude mod reads), then where else to see the card in one line, then the values on the card (or where the rows stay) and, for a reader given one, the `PNG:` line. The line on where to see the card is:
   - `` `tiles open <id>` shows it in a window of its own. `` on macOS;
   - `` `tiles open <id>` prints its file's path. `` elsewhere;
   - `It is in the Tiles window beside this terminal.` beside the companion window. (Amended by ADR-201: every session in a terminal writes blocks, and beside the window the line is `It is drawn as text in this terminal.`, except for a card that takes the text route, which keeps the line above.)

   It sits under the opening so that even a card whose values stay on this machine has three lines for the person before any note.
2. **The notes to the model.** The card's notes, the route's instruction (the block to copy and its fence, the picture below, the path to give, the companion window), the `tiles open` note on macOS, the file question, and the reply note last among them.
3. **For the person, last.** `Tiles drew "<title>" as a <form> card.` (or `Tiles drew the dashboard "<heading>", <n> cards.`, or `Tiles drew <n> cards as one picture.`), then the same line on where to see it.

The model reads every note where it read them before, the reply note just before the two closing lines. The wording of every note is unchanged, but for `The PNG path above is for reference.`, since the path now comes first. (Amended 14 Dec 2026 by [ADR-155](ADR-155-on-the-text-route-the-reply-gives-the-cards-numbers.md): the reply note on the plain text route asks for the title's claim and its key numbers, or for a dashboard or row of cards each card's label with its key number, since the person saw no chart.)

## Consequences

- What each agent shows (recorded with the scripted loopback model):
  - Codex: `• Called tiles.chart`, then `Tiles drew "Signups dipped in W3" as a column card.` and `` `tiles open <id>` prints its file's path. `` (on a Mac, `` … shows it in a window of its own. ``).
  - Claude Code: `Called tiles`, and under Ctrl+O `tiles - Chart (MCP)(title: "Signups dipped in W3", form: "column", …)`, then the opening, the line on where to see it and the values, before any note.
- Claude Code 2.1.333 shows a result only whole, in its full transcript. The three opening lines are what a person reads first there, and what any view that shows a result's head would show, so the test holds those three to the person.
- Whether a real model still writes its reply after the chart, now that the reply note is no longer the very last line, is shown only by a real model: the Mac check with a real model is the proof, as in ADR-045 and ADR-081.
- The person reads the same two lines at the start and at the end of an expanded result.
- Tests: `codex_shows_only_lines_for_the_person_under_a_result`, `claude_shows_only_lines_for_the_person_at_a_results_head` and `the_claude_code_mod_reads_the_results_the_server_writes` in `crates/tiles-mcp/src/card/tests.rs`; `the_reply_note_comes_just_before_the_two_lines_for_the_person` in `crates/tiles-mcp/src/server/tests.rs`; `fixtures/claude/results.json` and `adapters/claude/card.spec.ts`.
