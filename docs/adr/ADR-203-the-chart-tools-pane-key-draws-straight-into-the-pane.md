# ADR-203: The chart tool's `pane` key draws a call straight into the pane, with no inline draw, and `tiles run` pre-approves the pane's tools with the chart tool

- Status: Accepted; amends [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md): a chart call may open the pane itself, and under `tiles run` the pane's tools are approved wherever the chart tool is
- Date: 2026-12-25
- Decision: In builds that have the pane, in a session `tiles run` started, a chart call with `pane: true` is read, checked and saved as any chart call, is drawn nowhere in the conversation, and opens in the pane beside the terminal; where no pane is up after the call, the same card is drawn inline, fitted to the screen where the terminal can show it so, with a note that says why, and never both unsaid; `tiles run` lists `pane_open` and `pane_state` as approved for Claude Code and OpenCode wherever it lists `chart`

## Context

ADR-073 gave the pane one way in: `pane_open {card}`, with the id of a card the chart tool had already drawn. So a dashboard meant for the pane was always drawn twice. The chart tool drew it in the conversation first, and only then could the pane open on it.

The inline draw is the slow half. On the block route the model copies one placeholder line per row of the picture into its reply, 74 lines for a dashboard of six cards 92 columns wide, and the wrapper sends the picture and its entrance frames to the terminal. The pane, which was asked for, opened quickly beside a conversation still filling with a picture nobody had asked to see there.

ADR-073 also left both pane tools out of every approved list, so Claude Code and OpenCode asked before each open. A dashboard that opens by itself when it is asked for cannot stop at a prompt each time.

## Decision

### The key

- **`pane` is a key of the chart call**, a boolean at the top level beside `row`, `rows` and `dashboard`. It is listed in the chart tool's schema only where the server has a pane (`Server::panes`) and `tiles run` started its session, which names the harness in the server's environment (`TILES_HARNESS`, ADR-084), so a build or a harness without a pane, and a server an install set up, never offers it. The chart tool stays a call's one way in (ADR-073): no second tool takes a chart call.
- **The server takes the key out before the call is read**, so the saved call, which the pane reads, never holds it, and a call sent as one `intent` key (ADR-045) may carry it at either level. `pane: false` and `pane: null` are the key left out. Any other value is refused as `pane: must be true or false`, with nothing drawn.

### A call with `pane: true`, where the server has a pane and `tiles run` started the session

1. **Read, checked and saved as now.** The call goes through the same reader, fetch, layout and painter as an inline call, at the conversation's width, and is refused in the same words. Its picture, call and geometry are saved under a new card id, so `tiles open <id>`, `pane_open {card}` and `pane_state {card}` work on it as on any card this session drew. It is checked as an inline card on purpose: a call that passes can always be drawn inline, which the fallback below depends on.
2. **Saved for no session, with no entrance.** The card's geometry names no `tiles run` session and it has no entrance frames. The wrapper sends ahead and draws only its own session's cards, and the companion window shows only those, so nothing of this card reaches the terminal.
3. **The pane is opened on it** as `pane_open` opens it: in the pane this session already has, or in a new split. The server then asks whether a pane of this session is up beside the terminal on that card, showing it or loading it (`Panes::shows`). A pane whose command the user has yet to run, or whose split has not started, is not up.
4. **The result holds no way to draw the card inline**: no placeholder block, no `PNG:` line and no `(id …, CxR cells)` clause, which are what the wrapper and the Claude Code mod draw from. So the model has no picture rows to copy into its reply. It says what opened and where, lists the values as an inline result does (ADR-005, ADR-013), says that `pane_state` reads the picks, asks for a one-line reply with none of its numbers, and ends with two lines for the person (ADR-121). It carries the notes that are true of the call and not the one that says the picture lost its heading, since the pane lays the call out itself.

### What else a model is told

- **The session instruction's block sentence gets an exception.** On the block route it tells the model that the tool returns a block and to put it in its reply. In a build with the pane it now adds that a call that opened in the pane returns no block and none goes in the reply, so a model does not look for one or make one up.
- **`pane_open` on an earlier chart says to leave its block out.** A chart drawn without the key and opened afterwards with `pane_open {card}` already returned a block. On the block route, where a pane is up on that card, `pane_open`'s result ends `Card <id> now shows in the pane: leave its [tile:] block out of your reply.` This helps only a model that has not yet written its reply, and not where the harness has already drawn the tool result's picture. The key is the way to no second copy; this sentence is for the chart that was not asked for the pane at first.

### The fallback

Never a silent double draw, and never nothing.

- **No pane is up after the call.** The open was refused (no terminal Tiles can split, tmux, a pane that closed as it opened), or it ended with a command for the user to run by hand, or the split did not start in time. The card saved in step 1 is then given to the session: its geometry is written again naming the session, the wrapper draws it as any card of its own, and the result is the inline result with one more paragraph. That paragraph says the pane could not be shown and why, in the pane's own words, the command included where there is one, on a line of its own. Only the entrance is missing. If the user runs the command, or a slow split comes up after all, the pane shows the card as well; the result has said so.
- **The fallback fits the screen where the terminal can show it so.** A dashboard is the tallest thing Tiles draws, and one drawn whole in a conversation it was not meant for pushes the reply and the reason off the screen. So a card made for the pane is fitted to the screen's rows as the pre-cut route fits every card ([ADR-025](ADR-025-warp-cell-size-rows-and-laptop-check.md)): on fewer cells, as if each were larger. The pre-cut route knows the rows already. On kitty's placeholder route, which scrolls a whole card and fits none, `tiles run` now passes them as `TILES_SCREEN_ROWS` and the wrapper keeps them current; only a card made for the pane reads them. Claude Code's own picture in kitty and Ghostty is fitted too: its server gets the rows as the wrapper's does, and the Claude Code mod sizes the picture by the result's `(id …, CxR cells)` clause. The sixel route cannot show a picture on fewer cells, so there the fallback is the card as an inline call draws it. The pane never uses this picture, so the fit costs it nothing.
- **The server has no pane, or `tiles run` did not start its session** (a release build until the pane launches, ADR-070; Pi, whose `tiles card` has none; a server an install set up, where opening the pane asks). The key is taken out, the call is drawn inline as if it had not been sent, and a note says Tiles has no pane to open there. `tiles card` does the same.
- **A refused call is refused once**, before anything is opened.

### Approvals

- **`tiles run` approves the pane's tools wherever it approves `chart`.** For Claude Code, `--allowedTools` names `mcp__tiles__pane_open` and `mcp__tiles__pane_state` beside `chart` and `theme`. For OpenCode, the session's config sets `tiles_pane_open` and `tiles_pane_state` to `allow`. Where a configured source keeps `chart` itself unapproved (no `--allow-<name>`), nothing is approved and every tool asks, as before.
- **Codex needs no change.** It has no list. It asks before every tool where a source keeps `chart` unapproved, and elsewhere goes by the tools' hints (ADR-073), under which `pane_open` from a server that holds no login runs unasked, as `chart` does.
- **A chart call with `pane: true` needs no approval of its own, and is honoured only under `tiles run`.** It is the chart tool, approved or asked as the chart tool is, and the tool's hints stay as they are. Opening the pane is pre-approved only in a session `tiles run` starts, so only there does the key open it. A server an install set up neither lists nor honours the key: a call that sends it is drawn inline with the note that there is no pane to open, and opening the pane there goes through `pane_open`, which asks.
- **An install keeps `ask`** for both pane tools in OpenCode. Only a session `tiles run` starts is changed.

Opening a pane starts `tiles pane <id>` in a split of the user's own terminal, on a card the session just checked and saved. It reads the same rows the chart call was allowed to read, and fetches again only from a source the session may already fetch from unasked.

### Alternatives

- **`pane_open` taking a whole chart call.** ADR-073 turned it down: a second way in, and the chart schema twice in the tool list.
- **Keeping the prompt, with the open as its one approval point.** The chart call would save the card and ask the model to call `pane_open` next: two calls and a prompt for each dashboard. Turned down on 25 December 2026 in favour of opening with no prompt.
- **Skipping the picture for a pane card.** The pane lays the call out itself and needs no PNG. But the fallback, `tiles open` and every reader of the cache expect a card to have one, and the checks a call must pass are the layout's. Painting once without an entrance costs far less than the inline route it replaces (Consequences).
- **Drawing the fallback as a new card with its entrance.** A second card id for one dashboard, and a second read of rows already fetched.

## Consequences

- A dashboard asked for the pane costs one tool call and no reply lines for a picture. Live in OpenCode 2.6.6 in kitty 0.32.2, with a scripted model that writes a reply line every 45 ms and a seven-card dashboard in a window of 150 columns by 40 rows: the call with `pane: true` came back in about 1 second with no `[tile:` line, the split opened and drew, nothing asked for approval, the wrapper sent no picture, and the turn ended 1.5 seconds after it began. The same call without the key returned a block of 88 lines to copy, the wrapper sent 174,601 bytes of picture, and the turn took 5.1 seconds at that pace; a model that writes a line every 0.22 seconds, as measured in the session that prompted this, needs about 19 seconds for those lines.
- A fallback fitted to the screen can be small. The seven-card dashboard above, 99 columns by 88 rows as an inline call draws it, is 31 columns by 28 rows when fitted to 40 rows: whole, with the reason and the command under it on one screen, and too small to read closely. A dashboard laid out short for the conversation is a layout change and not part of this record.
- A call too tall to draw inline (over 99 rows after any fit to the screen) is refused with `pane: true` as without it, though the pane scrolls and could show it. Lifting that needs a fallback that is not the inline draw.
- The tools' descriptions still tell a model to draw first and call `pane_open`, and the session instruction does not yet name the key. The wording that makes a model send `pane: true` for a dashboard is a separate change with its own record; until it lands the key works for a model that sends it and changes nothing for one that does not. The key's own description in the schema says when to send it.
- Under `tiles run`, a model steered by text it read can open a split on a card it just drew without a prompt. It gains no reach: the pane shows what the chart call was allowed to draw, reads no file, and runs no command but `tiles pane <id>`.
- An inline card that came from the fallback has no entrance, and a theme change draws it again with the session's other cards.
- Pi has no pane, so its sessions fall back with the note. Its schema does not list the key.
- Tests: `a_call_for_the_pane_opens_there_and_returns_nothing_to_draw`, `a_call_for_the_pane_falls_back_inline_with_the_reason_when_no_pane_is_up`, `a_server_without_a_pane_draws_a_pane_call_inline_and_says_so`, `the_pane_key_is_listed_only_with_a_pane_and_must_be_true_or_false`, `only_a_session_tiles_run_started_lists_and_honours_the_pane_key` and `the_pane_opens_only_a_card_by_its_id` in `crates/tiles-mcp/src/server/tests.rs`; `a_dashboard_asked_for_the_pane_opens_there_with_nothing_drawn_inline` and `a_dashboard_asked_for_the_pane_where_nothing_splits_is_drawn_inline_with_the_command` in `crates/tiles-cli/tests/pane.rs`; `tiles_run_approves_the_panes_tools_wherever_it_approves_chart` in `crates/tiles-cli/src/harness.rs`; `pane_open_says_to_leave_the_block_out_only_where_a_block_and_a_pane_are` and `the_hostile_corpus_never_reaches_a_pane_calls_result_raw` in the server's tests; `the_block_sentence_excepts_a_call_that_opened_in_the_pane` in `crates/tiles-mcp/src/instructions.rs`; `a_pane_shows_a_card_only_once_it_is_up_beside_the_terminal` in `crates/tiles-cli/src/pane/agent/tests.rs`; `only_the_placeholder_route_gets_the_screens_rows_for_a_fallen_back_pane_card` in `crates/tiles-cli/src/run.rs`.
