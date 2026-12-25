# ADR-201: Every session in a terminal is composed

- Status: Proposed; supersedes [ADR-142](ADR-142-the-composed-screen-is-on-by-default-for-each-proved-pair.md) and [ADR-196](ADR-196-main-s-path-draws-a-terminal-tiles-does-not-know-as-text.md); amends [ADR-100](ADR-100-the-invisible-screen.md): its per-pair list, its switch and its older path are gone, and every pair composes; its gate's live runs and the frame model's full-bounds verdict remain release tests
- Date: 2026-12-25
- Decision: Every build has the composed screen and every `tiles run` session in a terminal is composed, for every harness, terminal and operating system, with no switch and no older path; a terminal that shows no picture, and one behind tmux, GNU screen or herdr, gets each card drawn as text in its block's place

## Context

[ADR-100](ADR-100-the-invisible-screen.md) built the composed screen behind the `compose` feature and `TILES_COMPOSE=1`, kept the older path where no picture can be drawn and behind a multiplexer, and set a gate for each harness and terminal before it composed with the variable unset. [ADR-142](ADR-142-the-composed-screen-is-on-by-default-for-each-proved-pair.md) turned it on for the pairs that passed that gate, Claude Code in kitty and in foot on Linux, and kept the older path everywhere else and wherever `TILES_COMPOSE=0`.

Two ways to draw meant two sets of faults to find and two to fix, and a session's drawing depended on a list of pairs the person cannot see. The decision now is that the composed screen is the one way Tiles draws in a terminal: no default to fall back from, and no switch to turn it off.

## Decision

- **Every build.** The `compose` cargo feature is gone: a release, a debug build and every test build have the composed screen.
- **Every session in a terminal.** Where `tiles run`'s input and output are a terminal, the session is composed, whatever the harness, the terminal, its operating system, or a terminal or route named by `--terminal`, `--route`, `TILES_TERMINAL` or `TILES_ROUTE`; these pick how a card is drawn, never whether the screen is composed. `TILES_COMPOSE`, the list of proved pairs and the guess at a session's pair before the terminal answers are gone.
- **Every harness writes blocks.** In a terminal, Pi, Claude Code, Codex and OpenCode write each card's block and the composed screen draws it. `tiles run` no longer loads the Claude Code mod in kitty and Ghostty, nor has Pi draw its own image, and `--wrapper` is gone. The add-ons `tiles install` sets up outside `tiles run` are unchanged.
- **A card as text.** Where the terminal answered neither kitty graphics nor sixel, did not answer in time, or is reached through tmux, GNU screen or herdr, the text sink draws each card in the cells its picture would take, with the same hold and entrance timing: the title, the values, and where the picture was saved, a line a row. Where the lines do not all fit, the last row is the picture's path. Only characters every terminal draws one column wide are written: a sign Unicode lists as East Asian Ambiguous, which some terminals draw two wide, is written as the ASCII it stands for (the title's bar `|`, a dash or minus `-`, curly quotes straight, the bullet `*`, the ellipsis `...`), and any other character is `?`. Values of rows Tiles fetched are not written to the cache, so such a card shows its title and path ([ADR-027](ADR-027-omni-rows-stay-in-memory.md)).
- **A terminal's own answer.** A terminal whose first round, answered to its end, names it in XTVERSION as another terminal than its variables name, such as Konsole opened from a shell in kitty and keeping `KITTY_WINDOW_ID`, is known by its answers: the terminal that answer names, else one Tiles does not know, composed by the pictures it answered. A terminal or route the person named, and one behind a multiplexer, keep theirs.
- **What is reported.** `tiles check`, `tiles doctor` and `tiles run --dry-run` report the route `tiles run` draws with: a terminal Tiles does not know by its answers, and the text route wherever the composed screen draws each card as text, as behind herdr.
- **No terminal.** Where `tiles run`'s input or output is not a terminal, the harness runs with its bytes passed through unchanged, and is told to write each card as text.
- **Giving up.** Where the composed screen cannot go on, as when its screen model keeps failing, Tiles gives the terminal back, prints one line saying so, and passes the harness's bytes and the person's keys through untouched for the rest of the session: no card is drawn and the session is not ended. Each such way out has a name, is written to `TILES_TRACE` as `compose: gave up, <name>`, and is reached by a test.
- **Removed.** The older painter, its cutter thread, its relay, its fuzz target, its TLA+ model and its bench.

## Consequences

- Every harness, terminal and operating system is composed, including those no live run has covered yet. ADR-100's gate is no longer what turns a pair on, but its live runs, its cost and the frame model's full-bounds verdict are release tests, open until run; any that fails is a bug of the composed screen to fix before a release, with no other path to fall back to. Open:
  - Codex, OpenCode and Pi with a real model, in any terminal
  - Claude Code in Ghostty, iTerm2, Warp, VS Code, Rex and Windows Terminal, Windows Terminal's sixel sink included
  - Rex on the work laptop, through the laptop rows ([laptop-check.md](../laptop-check.md))
  - macOS with every action: the entrance as seen, a Ghostty window resize and Tiles' own scroll
  - Konsole again since its picture ids were kept under 2^31-1, and its start, slower than the older painter's (92.6 ms against 68.0)
  - WezTerm's cost, and foot with a harness other than Claude Code
  - the text sink in Terminal.app, under tmux, GNU screen and herdr
  - the pipe's frame model at its full bounds (`Pipe.cfg`, `Two.cfg` and `Early.cfg`)
- A card behind herdr is text. Pictures through herdr, by cut pictures, need a herdr lab first; tmux and GNU screen are the same.
- On macOS a terminal with no pictures still has the window beside it ([ADR-046](ADR-046-companion-window-on-the-text-route.md)); the terminal now shows each card as text too, and the harness is no longer told the window shows it.
- The recorded-session comparison ([ADR-150](ADR-150-recorded-sessions-draw-the-same-two-ways-and-on-main.md)) compares the text sink with each picture sink only. Against main, every picture sink draws each recorded session frame for frame as before, and the text sink's drawings differ, since main's text sink drew nothing in a card's place.
- Tests: `crates/tiles-term/src/compose/route_tests.rs` (`each_terminal_draws_a_card_as_the_documentation_says`), `crates/tiles-term/src/detect.rs` (`a_terminal_opened_from_another_s_shell_is_known_by_its_own_answers`), `crates/tiles-term/src/compose/sink/text.rs` (`an_ambiguous_sign_is_written_as_the_ascii_it_stands_for`, `a_line_that_fills_the_card_spills_no_column`), `crates/tiles-cli/src/check.rs` (`check_reports_the_route_tiles_run_draws_with`), `crates/tiles-cli/src/doctor.rs` (`doctor_reports_the_route_tiles_run_draws_with`), `crates/tiles-cli/tests/pty.rs` (`a_dry_run_reports_the_route_tiles_run_draws_with`), `crates/tiles-cli/src/wrap/compose/mod.rs` (`every_harness_is_composed_wherever_it_runs`), `crates/tiles-cli/src/harness.rs` (`every_harness_writes_blocks_in_a_terminal_and_text_without_one`), `crates/tiles-term/tests/compose_text.rs` (`a_card_on_the_text_sink_is_drawn_as_its_text_in_its_blocks_place`), `crates/tiles-cli/tests/pty.rs` (`a_terminal_without_images_draws_each_card_as_its_text`) and `crates/tiles-cli/tests/compose_pty.rs` (`a_screen_that_gives_up_passes_the_session_through_and_says_so`).
- Tests of the older painter's own bytes are removed. Those of a behaviour the composed screen has too (another session's card, the start row, a narrowing resize, a theme switched in place) are kept and judge its bytes.
