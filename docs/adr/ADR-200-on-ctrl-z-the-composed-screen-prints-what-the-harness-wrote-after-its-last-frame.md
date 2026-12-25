# ADR-200: On Ctrl-Z the composed screen prints what the harness wrote after its last frame

- Status: Proposed, behind the `compose` feature and `TILES_COMPOSE=1` with [ADR-100](ADR-100-the-invisible-screen.md); adds to its way out
- Date: 2026-12-25
- Decision: When the harness stops itself, Tiles gives the terminal back and prints the rows the harness wrote on its main screen below its last frame, and nothing else; the exit does not print them again

## Context

On Ctrl-Z a harness undoes its modes and stops itself, and Tiles gives the terminal back to the shell until `fg`. The composed screen gave it back with no rows: the person saw the shell's own screen as it was before `tiles run`, then the shell's `[1]+ Stopped`. On the older path the terminal keeps the conversation, and Claude Code's own notice, ``Claude Code is suspended. Run `fg` to bring it back.`` and `To undo typing, press ctrl+_.`, stands above the shell's line. So the terminal's text after Ctrl-Z was not the older path's, item 5 of ADR-100's gate, whenever Claude Code ran.

Claude Code draws each frame in a synchronized update. On Ctrl-Z it undoes its modes and writes its notice outside any update, then stops: drawn inline (2.1.337), it moves its cursor under its status line, and its notice is two lines under a blank row; drawn on its alternate screen (2.1.358), it leaves that screen, and its notice is one line under a blank row. Either way the shell then writes its own blank row and `[1]+ Stopped`. OpenCode, Codex and Pi draw on the alternate screen and write no text on the main screen when they stop.

The exit prints the harness's main screen down to its cursor. Live runs of 2.1.358 in kitty show that screen holding the notice after `fg` and `/quit`, so the exit printed it a second time, above `Resume this session with:`, where the older path shows it once.

Printing the harness's whole main screen, as at the exit, would show the conversation again, and each Ctrl-Z would add a copy of it to the shell's scrollback.

## Decision

- **The line under the last frame.** Each time the harness ends a synchronized update, Tiles notes the main-screen line under its lowest row with text, whichever screen the harness drew on. A resize clears the note until the next update.
- **On Ctrl-Z** Tiles gives the terminal back as before, then prints the main screen's rows from that line down to the harness's cursor, as plain lines with marker text blank, blank rows included as the harness wrote them. For Claude Code these are the blank row and its notice, so the rows above the shell's `[1]+ Stopped` are the older path's. A stop with no text in those rows, or with no update noted, writes the same bytes as before.
- **Once.** A second stop with no frame between prints only what was written after the first. At the exit, a line a stop printed is left out of the print while it stands as it was printed; a line the harness wrote again since is printed, and a blank line is left out only above a printed line with text that still stands.
- **Unchanged:** the exit's print ([ADR-100](ADR-100-the-invisible-screen.md)) of a session never stopped, `fg`, and every full-screen harness: OpenCode, Codex and Pi write nothing there, so their stop writes the bytes it wrote before.

## Consequences

- After Ctrl-Z the person reads Claude Code's own notice of how to go back, and the shell's screen otherwise stays as it was; the conversation is not printed again. After `fg` and `/quit`, the notice is not repeated. With 2.1.358 the terminal's rows at the stop and at the exit are then the older path's.
- Rows the harness writes after its last frame that are more than a screen are printed as far as the screen holds them.
- A harness that never draws in a synchronized update prints nothing on Ctrl-Z, as before.
- Tests in `crates/tiles-term/src/compose/pipe_tests.rs`: `ctrl_z_prints_claude_codes_notice_and_nothing_of_its_frame` (Claude Code's bytes from a live run, on a screen the notice fits under and one it scrolls), `ctrl_z_prints_what_was_written_below_the_last_frame_only_once`, `claude_codes_notice_from_its_alternate_screen_is_printed_at_the_stop_and_not_at_the_exit` (2.1.358's bytes from a live run), `the_exit_after_a_stop_prints_the_conversation_but_not_the_notice_again`, `the_exit_after_a_stop_keeps_a_blank_row_drawn_again_where_the_stop_printed_one`, `a_stop_with_nothing_written_after_the_last_frame_prints_nothing`, `an_agent_on_its_alternate_screen_prints_only_what_it_writes_on_its_main_one_after`, and `a_full_screen_agents_stop_is_given_back_as_before`, which replays the recorded OpenCode, Codex, Pi and full-screen Claude Code runs and compares the stop's bytes with the earlier ones.
- Not run: a live Claude Code run stopped through the composed path with this change.
