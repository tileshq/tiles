# ADR-197: The pane ships first in nightly builds, the agent splits only terminals seen splitting live, and `?` shows the pane's keys

- Status: Accepted; amends [ADR-070](ADR-070-pane-polish-and-focus-on-click.md)'s "Release builds", whose hold now stands for stable builds only; [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md)'s table of openers, whose row for WezTerm now gets the command; and [ADR-205](ADR-205-the-panes-last-row-says-in-plain-words-what-a-click-does-and-what-is-below.md)'s status line, which gains `? keys`; amended 2026-12-29 (below): Rex is split too, seen splitting live at `5524a364`; amended by [ADR-198](ADR-198-a-dashboard-is-saved-as-a-strict-file-of-intents-and-queries.md): over a dashboard a line too narrow gives up `w save` before `? keys`, and the keys `?` shows gain `w`, after `r`
- Date: 2026-12-28
- Decision: A build with the cargo feature `nightly` carries `tiles pane`, its help, `pane_open` and `pane_state`, as a build with debug assertions does; a stable release build carries none of them until a later record turns them on. `pane_open` splits only herdr, kitty, Ghostty (1.3 and newer, on macOS), iTerm2 and Rex, whose splits were seen live, and gives WezTerm and every other terminal the command to run. `?` shows every key and gesture of the pane in place of the cards until any key closes it. `scripts/check-release-binary.py` fails a stable binary that holds the pane and, with `--nightly`, a binary that lacks it

## Context

[ADR-070](ADR-070-pane-polish-and-focus-on-click.md) kept `tiles pane` out of release builds until the pane launched, and said a later record turns it on. [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md) kept the agent's two tools and the split openers out with it. Every gate was `cfg(debug_assertions)`, so the only optimized build with the pane was the `pane` profile, which nothing ships.

The pane is to reach testers before it reaches everyone: nightly builds carry it first, and stable releases follow once it has run there. Version 0.4.0 does not carry it in any build, so this change merges only after 0.4.0 is released.

ADR-073 lists which openers were seen live. Ghostty on macOS, kitty 0.32.2 and herdr 0.9.5 each opened the pane, took a click, read it back, replaced the card and closed it. Since then iTerm2 was seen splitting to the right of the session three times by 27 December 2026, first with iTerm2 3.7.10 at `f36fdce8`. WezTerm's command is tested as built and was run by no test and in no live session. Rex was seen to split and draw at `21dc5764`, but `rex split` leaves the keyboard in the pane, which ADR-073 keeps as a fault.

The pane had no list of its keys. The status line names only the keys that act now ([ADR-205](ADR-205-the-panes-last-row-says-in-plain-words-what-a-click-does-and-what-is-below.md)), and the pointer's gestures, Page Up and Down, Home and End were written down only in `verify/cli/features/pane.md`.

## Decision

### Nightly builds carry the pane

`tiles-cli` has a cargo feature `nightly`, which turns on the feature of the same name in `tiles-mcp`. Every gate that kept the pane to builds with debug assertions is now `any(debug_assertions, feature = "nightly")`: the `pane` module, its command, its help and its dispatch in `crates/tiles-cli/src/lib.rs` and `help.rs`; the pane's Omni login and the agent's half of the server in `serve.rs`; the openers' variables that `tiles run` hands the server in `run.rs`; the add-ons' lists of tools in `addons.rs`; and in `tiles-mcp`, the `pane` module, `PANE_TOOLS`, the session instruction's words for the pane and the server's listing and calling of the two tools. In a build with the pane, `tiles --help` names `tiles pane` under "Cards", as `show a card as an interactive dashboard`, and its own help says `?` lists the keys.

A stable release build is as before: no `tiles pane`, no word of it in the help, and neither tool. Turning the pane on there is a later record.

What stays in builds with debug assertions only is what was only ever there for tests: the stress grid (`"stress": "table"`), the panic after the first frame (`TILES_PANE_TEST_PANIC`), the settle window a test sets (`TILES_TEST_QUIET`), and the pane state's checks ([ADR-152](ADR-152-lints-past-pedantic-and-pane-state-checked-in-debug-builds.md)).

### The release check knows both kinds of build

`scripts/check-release-binary.py` keeps its list of what a stable release leaves out: the first words of `tiles pane`'s usage line, the names `pane_open` and `pane_state`, and the name in the ported scripts' notice. Without a flag it fails a binary that holds any of them, as before. With `--nightly` it fails a binary that lacks any of them, so a nightly build made without the feature cannot pass as one. Its checks for source paths, readable assets, the build's own home and the design pack apply to both. CI's release build job builds a second binary with `--features nightly` and runs the check on it with `--nightly`. `the_usage_text_names_the_pane` in `crates/tiles-cli/src/pane/mod.rs` runs the script on bytes that hold the usage text and fails unless the script names the pane there as an unreleased command, and only there.

### The agent splits only what was seen live

`open::open` splits:

| Where | Split |
|---|---|
| herdr | Yes, as ADR-073 has it |
| kitty | Yes, over its socket, as ADR-073 has it |
| Ghostty 1.3 and newer, on macOS | Yes, as ADR-073 has it; an older Ghostty and Ghostty elsewhere get the command, as before |
| iTerm2 | Yes, as ADR-073 has it |
| Rex | Yes, as ADR-073 has it (the amendment below) |
| WezTerm | No: the result says `Tiles could not split WezTerm: Tiles does not open a split in it by itself yet`, then the command. No program is run, `ps` included |
| tmux, Orca, VS Code, Warp, Terminal.app and the rest | No, as before, each with its own reason |

The opener for WezTerm stays in the code with its tests, run through `split`, the function `open` calls for the terminals it splits. Turning it on is one line in `open` once its split is seen live at the code that ships.

The openers that read this session's ancestors (WezTerm, Ghostty, iTerm2) now ask `ps` for each command whole, with `-ww`. Without it `ps` cuts a command at the terminal's width wherever one of its streams is a terminal or `COLUMNS` is set, and a cut command could hide the terminal's program or `tiles run` behind a long path, so that the split was refused.

### `?` shows the keys

`?` clears the screen of every picture, keeps the page colour, and shows the title `Keys` and one line a key or gesture, in the order a user meets them, each key as a key cap like the status line's: point, click, click a legend entry, `s`, `d`, `u`, `r`, the arrows and the wheel, Page Up, Page Down, Home and End, `q` and `?`. The keys stand in one column where every line fits beside it; on a narrower pane each line follows its key. Every line is cut to the pane's width, never wrapped, with as many lines as fit above the status line; a pane too short for the title and every key shows the keys alone, from its first row. The status line says `press any key to go back to the cards`, or `any key goes back` or `any key` where that is all that fits. Each line is built by `pane::status_spans`, so every text passes through the sanitizer, and the only control sequences are cursor moves, erases and colours.

While the keys show, the pointer draws nothing and picks nothing, pasted text is dropped as ever, and any key closes them and does nothing else, `q` included: the cards are then laid out and drawn again from nothing, as after a resize. Control-C and Control-D still end the pane. A resize draws the keys again at the new size, and another card the agent opens closes them and is drawn whole. What the pointer reports meanwhile is kept for the cards that come back: where it is, at a motion or a wheel step, and that the terminal said it left the window ([ADR-222](ADR-222-the-panes-tooltip-and-the-agents-read-say-highlight-and-a-tooltip-goes-when-its-pointer-may-have-left.md)). A pointer that left while the keys showed has no tooltip on those cards until it reports again, and one that came back has its tooltip at their next redraw.

The status line names `? keys` before `q close`. It is the first thing a line too narrow gives up, before the room between the keys, and the guide at the left takes its form as if there were no such key: a line too narrow for `? keys` reads exactly as ADR-205 has it. `?` opens the keys whatever the line shows.

### OpenCode installs made by a build without the pane

An OpenCode install made by a build without the pane lists neither pane tool, and OpenCode runs a tool its config does not list without asking. `tiles update` and `install.sh` run `tiles setup --auto` ([ADR-185](ADR-185-install-and-update-set-tiles-up-without-asking.md)), which writes Tiles' own OpenCode file again whenever it is not the file the running build writes; in a build with the pane, a file without the two entries is not, so it is written with both at `ask`. A source set up later (`tiles omni set-key`) adds any missing `ask` in place, the pane's two among them.

## Amendment, 2026-12-29: Rex is split

This record first gave Rex the command, with WezTerm. Rex had been seen to split and draw, and was held back for the keyboard `rex split` leaves in the pane.

Seen on a Mac on 2026-12-29, in Rex 1.0.1, with a build of `5524a364`, a commit without this record, whose `open` has no list: `pane_open` answered `The pane is open on card <id>, in a split to the right in Rex.` 0.7 seconds after it was called, and the pane stood drawn in a new split to the right of the session. Rex had set `REX_BLOCK`, and `REX_BIN_DIR` to a folder of its server's app bundle, whose path holds spaces; the `rex` there took `split`. Rex's opener is the same code at that commit and at this one.

So the list as first written took away a split that works in the builds that have the pane today, and put a command to copy in its place.

- **`open` splits Rex.** Rex goes to its opener as the four terminals split before it do: `rex split --block <own> --split right -- ...`, with the `rex` in `REX_BIN_DIR` where that is set, as one word of an argument list, so a folder whose name holds a space is no fault. Where Rex set no `REX_BLOCK` the result is `REX_BLOCK is not set` and the command, as [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md) has it.
- **The keyboard is still left in the pane.** Nothing here mends that, and ADR-073 keeps it as a fault. This record first made the split wait for it, and it no longer does: the pane opens with the keyboard, and the user clicks the session to type there again. That is one click, where the command is a split made by hand and a line pasted into it.
- **WezTerm still gets the command.** No live session has run its opener, so it alone is answered `Tiles does not open a split in it by itself yet`, and nothing is run for it.
- **The text above is changed to match.** The decision, the table and the consequences name Rex among the terminals that are split and WezTerm alone as the one that is not.

Not seen live at this code: a split in Rex from a build of the commit this amendment is in. What was seen is the same opener at `5524a364`.

Tests: `rex_is_split_by_itself_and_wezterm_still_gets_the_command` and `only_the_terminals_seen_splitting_live_are_split` in `crates/tiles-cli/src/pane/open/tests.rs`.

## Consequences

- This must not merge before 0.4.0 is released: from then on a build with `--features nightly` carries the pane.
- Nothing here builds or publishes a nightly release, and no workflow in this repository does yet. The nightly channel's workflow, once there is one, builds with `--features nightly` and runs the release check with `--nightly`; a nightly binary built without the feature fails that check.
- The README says nothing of the pane yet, and `docs/omni.md` names `tiles pane` only among the commands that read the Omni CLI's login: stable users, who read them, do not have it. They describe it when stable builds carry it.
- Turning the pane on in stable builds changes each gate again, or gives the `nightly` feature's pane half a name of its own that stable builds turn on; the release check's list then empties and its `--nightly` requirement becomes every build's.
- A user in WezTerm runs the printed command in a split of their own; the pane it starts is read as if Tiles had opened it. The binary carries the WezTerm opener it does not run.
- In Rex the keyboard is in the pane after the first open, as ADR-073 has it.
- A person who goes from a nightly build back to a stable one keeps an OpenCode file with two `ask` entries for tools the stable build does not list; the next `tiles setup --auto` writes the stable file.
- Not seen live at this code: a nightly release build's pane in Ghostty and iTerm2 on macOS (the help, hover, click, `?` and `q`), a split from a nightly release build in each of the five terminals it splits, and the printed command in WezTerm run by hand in a split.
- Tests: `only_the_terminals_seen_splitting_live_are_split`, `rex_is_split_by_itself_and_wezterm_still_gets_the_command` and `ps_is_asked_for_every_command_whole` in `crates/tiles-cli/src/pane/open/tests.rs`, the first of which opens every place under one environment in which every opener splits; `the_keys_show_every_key_through_the_sanitizer_and_any_key_closes_them`, `the_keys_are_cut_to_a_small_pane_and_drawn_again_on_a_resize`, `a_card_shown_over_the_keys_closes_them_and_is_drawn_whole`, `a_pointer_that_left_while_the_keys_were_up_has_no_tooltip_on_the_cards_again`, `a_pointer_back_while_the_keys_were_up_has_its_tooltip_on_the_cards_again`, `a_pointer_moved_while_the_keys_show_is_kept_for_the_cards`, `the_keys_take_every_picture_off`, `the_status_line_names_the_keys_key_only_where_nothing_gives_way_to_it` and `the_usage_text_names_the_pane` in `crates/tiles-cli/src/pane/mod.rs`; `the_list_of_commands_reads_as_pinned` in `crates/tiles-cli/src/tests.rs`; `an_opencode_install_made_by_a_build_without_the_pane_is_made_to_ask_before_it` in `crates/tiles-cli/src/install.rs`; and in `scripts/test_policy_scripts.py`, `test_a_nightly_build_must_carry_what_a_stable_one_leaves_out`, `test_nightly_flag_of_the_command_line_requires_the_pane_and_no_flag_forbids_it` and `test_nightly_flag_names_a_feature_of_tiles_cli_that_turns_on_tiles_mcps`. The pseudo-terminal tests that played Rex for a terminal that splits now play kitty.
- Related: [ADR-022](ADR-022-sealed-assets-and-releases-only-channel.md), [ADR-063](ADR-063-interactive-pane-in-the-skia-engine.md), [ADR-065](ADR-065-pane-ships-with-fetched-rows-and-one-interaction-state.md), [ADR-203](ADR-203-the-chart-tools-pane-key-draws-straight-into-the-pane.md), [ADR-213](ADR-213-pi-opens-and-reads-the-pane-through-one-command-its-extension-keeps-while-pi-runs.md).
