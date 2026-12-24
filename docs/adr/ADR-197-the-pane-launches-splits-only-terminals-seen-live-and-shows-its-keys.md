# ADR-197: The pane launches in release builds, the agent splits only herdr, kitty and Ghostty and gives every other terminal the command, and `?` shows the pane's keys

- Status: Accepted; supersedes the hold in [ADR-070](ADR-070-pane-polish-and-focus-on-click.md)'s "Release builds", and [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md)'s rows for WezTerm, Rex and iTerm2 in its table of openers, which now get the command
- Date: 2026-12-24
- Decision: Release builds carry `tiles pane`, its help, `pane_open` and `pane_state`; `pane_open` splits only herdr, kitty and Ghostty (1.3 and newer, on macOS), whose splits were seen live, and gives WezTerm, iTerm2, Rex, Orca, VS Code and every other terminal the command to run; `?` shows every key and gesture of the pane in place of the cards until any key closes it; `scripts/check-release-binary.py` fails a release build that lacks the pane

## Context

[ADR-070](ADR-070-pane-polish-and-focus-on-click.md) kept `tiles pane` out of release builds until the pane launched, and said a later record turns it on. [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md) kept the agent's two tools and the split openers out with it, and said the launch record turns them on and gives an OpenCode install made before it the two `ask` entries. This is that record.

The owner, 22 December 2026: no pane launch on 1 January; the pane ships in the second week of January. Version 0.4.0, due on 31 December, does not carry it, so this change is merged only after 0.4.0 is released: once it is on `main`, the next release carries the pane.

Of the owner's choices for the launch (scope, section 8), choice 2 was which terminals the agent splits. 2A would make live splits in iTerm2, WezTerm, Rex and Orca launch blockers. 2B splits only where a split was seen working and prints the command elsewhere. The plan of 22 December took 2B. ADR-073 lists what was seen live: Ghostty on macOS at `7155a730`, where Claude Code, Codex and OpenCode each opened the pane, read the pick back, showed a second card and closed it; kitty 0.32.2 under Xvfb and herdr 0.9.5, each opening, clicking, reading, replacing and closing. iTerm2 and WezTerm were never seen live: their commands are tested as built and run by no test. Rex was seen to split and draw at `21dc5764`, but `rex split` leaves the keyboard in the pane, and ADR-073 keeps that as a fault until Rex's help names what gives it back. The run of 23 December on the agent's port (P1a) found the same, and the backlog asks that WezTerm and iTerm2 get the printed command unless they are seen live before the release.

The pane had no list of its keys. The status line shows `q r s d u` at the right of a wide pane and drops them on a narrow one, and the pointer's gestures (a legend click, the wheel, Page Up and Down, Home and End) were written down only in `verify/cli/features/pane.md`.

## Decision

### Release builds carry the pane

Every `cfg(debug_assertions)` that kept the pane out goes: the `pane` module, its command, its help and its dispatch in `crates/tiles-cli/src/lib.rs` and `help.rs`; the pane's Omni login and the agent's half of the server in `serve.rs`; the openers' variables that `tiles run` hands the server in `run.rs`; and in `tiles-mcp`, the `pane` module, `PANE_TOOLS` and the server's listing and calling of the two tools. `tiles --help` names `tiles pane` under "Cards", as `show a card as an interactive dashboard`, and its own help says `?` lists the keys. A release `tiles mcp` lists `pane_open` and `pane_state` wherever a debug one does.

What stays in builds with debug assertions is what was only ever there for tests: the stress grid (`"stress": "table"`), the panic after the first frame (`TILES_PANE_TEST_PANIC`), the settle window a test sets (`TILES_TEST_QUIET`), and the pane state's checks ([ADR-152](ADR-152-lints-past-pedantic-and-pane-state-checked-in-debug-builds.md)).

`scripts/check-release-binary.py` keeps its list of what a release leaves out until it launches, now empty. Beside it, `LAUNCHED` lists what a release build must carry: the usage line of `tiles pane`, which only its help holds, and the names `pane_open` and `pane_state`. A release binary that lacks one fails the check, on every pull request and every release, as one made before this record would. The ported scripts' MIT notice (Zenbu Labs), which the unreleased list also looked for, ships with them, as ADR-073 says.

### The agent splits only what was seen live (choice 2B)

`open::open` splits:

| Where | Split |
|---|---|
| herdr | Yes, as ADR-073 has it |
| kitty | Yes, over its socket, as ADR-073 has it |
| Ghostty 1.3 and newer, on macOS | Yes, as ADR-073 has it; an older Ghostty and Ghostty elsewhere get the command, as before |
| WezTerm, iTerm2, Rex | No: the result says `Tiles could not split <terminal>: Tiles does not open a split in it by itself yet`, then the command. No program is run, `ps` included |
| tmux, Orca, VS Code, Warp, Terminal.app and the rest | No, as before, each with its own reason |

The openers for WezTerm, iTerm2 and Rex stay in the code with their tests, run through `split`, the function `open` calls for the terminals it splits. Turning one on is one line in `open` once its split is seen live at the code that ships, with the agent's focus where ADR-073's table says; for Rex that needs the focus fault mended first.

### `?` shows the keys

`?` clears the screen of every picture, keeps the page colour, and shows one line a key or gesture, in the order a user meets them, each key as a key cap like the status line's: point, click, click a legend entry, `s`, `d`, `u`, `r`, the wheel and arrows, Page Up, Page Down, Home and End, `q` and `?`. The keys stand in one column where every line fits beside it; on a narrower pane each line follows its key, and every line is cut to the pane's width, never wrapped, with as many lines as fit above the status line. The status line says `tiles pane · keys   any key closes this`. Each line is built by `pane::status_spans`, so every text passes through the sanitizer, and the only control sequences are cursor moves, erases and colours. While the keys show, the pointer does nothing and draws nothing; any key closes them and does nothing else, `q` included, and the cards are drawn again from nothing, as after a resize. Control-C and Control-D still end the pane. A resize draws the keys again at the new size, and another card the agent opens closes them. `? keys` shows at the right of the status line when the wide key list fits; the narrow list keeps `q`, `r`, `s` and `d`; the keys open on `?` whatever the status line shows.

### OpenCode installs made before the launch

An OpenCode install made by a release before this record lists neither pane tool, and OpenCode runs a tool its config does not list without asking. `tiles update` and `install.sh` run `tiles setup --auto` ([ADR-185](ADR-185-install-and-update-set-tiles-up-without-asking.md)), which writes Tiles' own OpenCode file again whenever it is not the file an install writes now; one without the two entries is not, so it is written with both at `ask`. A source set up later (`tiles omni set-key`) adds any missing `ask` in place, the pane's two among them.

### Docs

The README and `docs/omni.md` describe the pane again: how to open a card in it, by `tiles pane <card id>` or by asking the agent, which terminals the agent splits, and that `?` lists the keys. `verify/cli/features/pane.md` turns `pane-release` around and adds `pane-keys`.

## Consequences

- This must not merge before 0.4.0 is released on 31 December: it turns the pane on in every release build that follows.
- A user in WezTerm, iTerm2 or Rex runs the printed command in a split of their own; the pane it starts is read as if Tiles had opened it.
- The binary carries the iTerm2 and WezTerm openers it does not run.
- A Homebrew upgrade by `brew upgrade` alone runs no setup: such a user's OpenCode runs the pane's tools unasked until the next `tiles update` or `tiles install opencode`.
- Not seen live at this code: a release build's pane in Ghostty 1.4 on macOS (the help, hover, click, `?` and `q`), a Ghostty split from a release build, kitty from a release build, and the printed command in Rex, iTerm2 and WezTerm run by hand in a split. They are the Mac rows of the launch.
- Tests: `only_herdr_kitty_and_ghostty_are_split_once_the_pane_ships` in `crates/tiles-cli/src/pane/open/tests.rs` opens every place under one environment in which every opener splits; `the_keys_show_every_key_through_the_sanitizer_and_any_key_closes_them` and `the_keys_are_cut_to_a_small_pane_and_drawn_again_on_a_resize` in `crates/tiles-cli/src/pane/mod.rs`; `the_list_of_commands_reads_as_pinned` and `every_command_answers_help_and_dash_h` in `crates/tiles-cli/src/tests.rs`, now with the pane in every build; `test_passes_the_launched_pane_and_fails_a_binary_without_it` in `scripts/test_policy_scripts.py`, and `the_usage_text_names_the_pane` in `crates/tiles-cli/src/pane/mod.rs`, whose usage line starts with the needle that script requires; `an_opencode_install_made_before_the_pane_shipped_is_made_to_ask_before_it` in `crates/tiles-cli/src/install.rs`. The agent's tests that played iTerm2 and Rex for a terminal that does not answer in time now play kitty.
- Related: [ADR-063](ADR-063-interactive-pane-in-the-skia-engine.md), [ADR-065](ADR-065-pane-ships-with-fetched-rows-and-one-interaction-state.md), [ADR-078](ADR-078-a-focus-moves-nothing.md).
