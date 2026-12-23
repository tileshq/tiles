# The pane

`tiles pane <chart.json|card id> [--trace <file>]` takes the whole terminal and shows a chart call's cards, or a drawn card's, as separate kitty pictures, with rows the call holds or rows fetched from Omni or a warehouse and kept in memory. Hovering a mark draws its outline and tooltip over the card; clicking a mark focuses its value on every card that holds it; clicking a legend entry hides that series; `s` sorts the card under the pointer; `d` drills an Omni date card one timeframe finer and `u` goes back; `r` clears everything picked; a resize lays everything out again, and `q` gives the screen back. It is in debug builds and the `pane` profile, which keep debug assertions, and stays out of release builds until a later record turns it on at launch (ADR-063, ADR-065, ADR-070). `--trace` writes the timings `scripts/pane-trace.py` turns into the gate table.

## Sub-features

- `pane-first-frame` draws the page colour under everything, the dashboard's heading and eight cards, every line (the three scorecards too) spanning the window less two columns each side, and a coloured status line on the last row with the keys at the right.
- `pane-hover` draws two small pictures over the card under the pointer, the mark washed lighter in a one-pixel accent ring and, as a picture of its own, a raised tooltip clear of the card's title and value labels (its name, its values and what a click does), and sends no card again; moving off every mark removes it.
- `pane-click` focuses the clicked mark's region (or series) in the accent on every card that highlights by it, every card keeping all its rows, and sends only the cards that changed and the heading, which shows the value's chip; the status line names the selection and counts the cards; the tooltip stays on the mark under the pointer; clicking it again, or empty space, clears it. A click on no mark says `no mark there` on the status line. A card's note stays only while the mark the call put it on is focused or nothing is, and a focus draws no red.
- `pane-focus-line` says on the status line what a click does: `click a mark to focus it` at first (`click a mark` where it is narrow, and nothing rather than a cut line); a split narrower than a card draws no card, never a cut one, and its line says `too narrow` with the columns it needs; `the pane has the keyboard now · click a mark to focus it` once a focus report (mode 1004) came with no press; in Rex, `click the pane, then click a mark to focus it` and the tooltip `click the pane first` while the pane has no keyboard (ADR-073).
- `pane-size` draws the first frame once, at the size the split ends at: at once where the size is told, and in a split that starts at 24 rows of 80 columns once it changed and stayed 60 ms, 600 ms at most, blank in the page colour until then.
- `pane-resize` lays out and draws everything again when the window changes size.
- `pane-stress` draws `fixtures/pane/table-stress.json`, a grid of 40 rows by 8 columns of text, one row further down per wheel step or arrow.
- `pane-exit` gives the screen back on `q`, Control-C, Control-D, SIGINT, SIGTERM, SIGHUP, SIGQUIT and a panic: no mode left on, no picture left, the shell's screen as it was.
- `pane-legend` hides the series of a clicked legend entry on its card alone and sends only that card; the status line counts it; `r` brings it back. A card's last series stays.
- `pane-sort` steps the card under the pointer through largest first, smallest first and its own order with `s`, skipping a step that changes nothing; a bar chart, lollipop or time chart says it keeps its own order.
- `pane-drill` asks Omni, on `d` over a period of a card drawn from an Omni date field, for the next finer timeframe and draws only that period's rows; `u` goes back up; a card with rows of its own says what a drill needs.
- `pane-card` opens a card the chart tool drew, by its six-hex id; a missing id is refused in one line.
- `pane-release` stays out of a release build until the pane launches: its `tiles --help` does not name `tiles pane` and `tiles pane` is an unknown command there (ADR-070); a debug build and a `pane`-profile build have it.
- `pane-open` opens the pane beside the agent: `pane_open` with the id of a card this session drew splits herdr, kitty, WezTerm, Rex, iTerm2 or Ghostty to the right and keeps the agent's focus where the terminal lets it (the ADR's table; in Ghostty, only while it is the app in front: its `goto_split` action could give the focus back without raising it, as read in its source and not tried, and is not used), or its result holds the command to run in a split; in tmux it opens nothing and its result begins with the reason, then holds the linked command for a split outside tmux; a second card is drawn by the pane that is open, in one update, with no split, reflow or focus change; one that cannot be drawn leaves the first and says why; a pane that does not answer in a second, or has no login or rows for the card, stays until a new pane is up, then closes (ADR-073).
- `pane-state` answers `pane_state` with each pick's card, column and, for rows the model sent, their positions in `data.rows`; a label only from an origin the user opted in to; what was picked on the card before is told once, as that card's. `pane_state {card}` reads the card the pane shows, or showed just before, and ends with the same picks as JSON keyed by that id (`focus`, `hidden`, `sort`, `drill`); another card id is refused.
- `pane-trace` writes the trace, and `scripts/pane-trace.py` prints the table.

## How a user gets there

- A user runs `tiles pane call.json`, or `tiles pane <id>` with an id a chart result named, in Ghostty or kitty, full window. No harness, no multiplexer.
- A developer measuring runs `./target/pane/tiles pane fixtures/pane/dashboard.json`.

## Steps

Preconditions:

- `drive.sh` cannot drive the pane: its tmux session shows no kitty pictures and sends no pixel mouse reports. Drive it by hand in Ghostty or kitty, or through the pseudo-terminal tests.
- Build the measured binary: `cargo build --profile pane -p tiles-cli --locked`. A debug build runs the same code too slowly to measure.

- **Pseudo-terminal.** `cargo test -p tiles-cli --test pane` drives `pane-first-frame`, `pane-hover`, `pane-click`, `pane-legend`, `pane-sort`, the refused drill of `pane-drill`, `pane-card`, `pane-resize`, `pane-stress`, `pane-exit` (SIGINT and a panic) and a run with no terminal, answering the probe as a terminal with pixel mouse reports does. Nothing draws the pictures there, so it proves bytes and timings, never the look. `cargo test -p tiles-cli --lib pane` drives a drill through the Omni replay server.
- **The agent, in a pseudo-terminal** (`pane-open`, `pane-state`). `cargo test -p tiles-cli --test pane` also runs `tiles mcp` in a terminal nothing can split, runs the command its result holds, clicks a bar and reads the pick. `cargo test -p tiles-cli --lib pane` builds every opener's command and runs none of them.
- **The agent, live** (`pane-open`, `pane-state`). In the terminal under test, start a harness with the debug or `pane`-profile `tiles` and ask for a column chart, then to open it in the pane. The split opens on the right with the chart in it and the keyboard still in the harness; click a column and ask what you clicked: the answer names the column and the row, and the tool result holds no label. Ask for another card in the pane: the same split shows it, with nothing empty or redrawn around it, and the answer tells what you had picked on the first. Press `q`: the split closes, and the next `pane_state` says the user closed it. In Ghostty, open several in a row, by `q` and by killing the pane: no split is left saying `Process exited`; and open one with another app in front: that app stays in front. The shell's history gains at most ` exec <tiles> pane <id> --linked`, with no token and no directory. Never drive a herdr session people are using: use a named one of its own, with `HERDR_BIN_PATH` set to a script that passes `--session`, and unset every `HERDR_*` variable before a test run from inside herdr. A tmux run uses its own socket (`tmux -S`): no split appears, the answer gives the reason before the command, and that command run in a split of the terminal outside tmux draws the card, whose pick `pane_state` reads. The same with `default-terminal` set to `xterm-ghostty`; with `xterm-kitty` the answer says that the pane would stay blank if the session is in tmux. An approval prompt names the tools "Open pane" and "Read pane".
- **The look by hand** (`pane-first-frame`, `pane-hover`, `pane-click`). In Ghostty or kitty, run `tiles pane fixtures/pane/dashboard.json`, full window and then half a screen wide. The page is one colour behind the cards, the three scorecards end on the same left and right edges as the charts under them, and the keys sit at the right of the status line. Point at France's bar: a thin accent ring, and below it a tooltip reading France, its revenue and "click to focus France". Click it: France turns to the accent on the bars, the columns, the lines and the lollipop, every card keeps its five regions, the heading shows `region France ×` and `r resets`, and the tooltip says "click again to clear".
- **Interaction by hand** (`pane-legend`, `pane-sort`, `pane-drill`). In Ghostty or kitty, run `tiles pane fixtures/pane/dashboard.json`. Click "Card" in the stacked bars' legend: Card's segments go and the status line says `1 hidden`. Point at the column chart and press `s` twice, then a third time: smallest first, then the order it came in. Press `r`. For a drill, with Omni configured, draw a column chart of a topic's `created_at[month]` and a count, then `tiles pane <its id>`, point at a month and press `d`: its weeks, subtitled `<month> by week`; `u` goes back.
- **Go or no-go in Ghostty** (`pane-trace`). In Ghostty, in a window half the width of a Retina screen, run:

  ```sh
  ./target/pane/tiles pane fixtures/pane/dashboard.json --trace /tmp/pane-dashboard.trace
  ```

  Move the pointer across every card for about 30 seconds, resting on bars, points and dots. Click Germany's bar, then a France point on the line chart, then empty space. Drag the window narrower and back. Leave the pointer still for 20 seconds, then press `q`. Then run:

  ```sh
  ./target/pane/tiles pane fixtures/pane/table-stress.json --trace /tmp/pane-stress.trace
  ```

  Turn the wheel one step at a time about 30 times, leave it still for 10 seconds, press `q`. Then:

  ```sh
  python3 scripts/pane-trace.py /tmp/pane-dashboard.trace /tmp/pane-stress.trace --machine work --label Ghostty
  ```

  Use `--machine intel` on the 2017 Intel Mac. Every row says go, miss or recorded. While moving the pointer, record the screen at 60 fps (QuickTime, a screen recording of the window) and step through it frame by frame: the tooltip follows the pointer within 2 frames and no card flickers. The shell's screen comes back after `q` with the prompt where it was.
- **Warp.** In Warp, open a split by hand (Cmd-D), run the dashboard command with `--trace /tmp/pane-warp.trace`, hover and click as above, and run the script with `--label Warp`. Record whether hover draws, whether a click replaces cards cleanly, and the hover row.
- **Orca's terminal.** On an Orca release whose terminal draws inline images (v1.4.197 does not; the current tags do), run `orca terminal split` and then `orca terminal create --command "$PWD/target/pane/tiles pane $PWD/fixtures/pane/dashboard.json --trace /tmp/pane-orca.trace"`, and check the same things with `--label Orca`.
- **Release** (`pane-release`). `cargo build --release -p tiles-cli && ./target/release/tiles --help` does not name `tiles pane`, `./target/release/tiles pane x` exits 2 as an unknown command, as any unknown command does, `tools/list` from `./target/release/tiles mcp` names no `pane_open` or `pane_state` tool, and `python3 scripts/check-release-binary.py target/release/tiles` passes. `cargo build --profile pane -p tiles-cli` gives a binary whose help names it and whose `target/pane/tiles pane x` exits 1 with `tiles pane: cannot open x: ...`.
- **Fuzz.** `cargo +nightly-2026-10-01 fuzz run pane_input <copy of fuzz/corpus/pane_input> -- -max_total_time=60`, and the same for `pane_line`, ends with `Done` and no crash ([fuzz/README.md](../../../fuzz/README.md)).

## Gotchas

- A terminal that does not answer the 1016 probe gets cell mouse reports; hover then lands on the middle of each cell.
- The pictures are sent at their own pixel size; a terminal that reports no cell size in pixels (`CSI 16 t`, or the window size) falls back to 16 by 32, and cards then sit at the wrong size.
- A pane `pane_open` started reads the server's card cache and settings: its command carries `TILES_CACHE_DIR` and `TILES_CONFIG_DIR` as the server resolved them, and a Ghostty split has them in its environment, where a shell start-up file that sets them wins.
- Its command works once, and only while it is the session's latest: run again, or after another command took its place, the pane opens without its line and says `this pane's line to the agent is gone`; on an Omni card it ends by saying so, since only the line says which Omni URL and model limit the session uses.
- It finds the Omni login in the split's own environment. A split without one, or with one for another Omni URL or model limit (`TILES_OMNI_MODEL_ID`) than the session's, opens no pane on an Omni card, and the tool's result says which it was.
- A terminal is split only when `TERM` or `TERM_PROGRAM` names it: a kitty whose `term` is not `xterm-kitty` gets the command to run by hand unless `TILES_TERMINAL=kitty` says otherwise.
- WezTerm is split only when the pane in `WEZTERM_PANE` is on the harness's tty or the one outside `tiles run`; a session started through `script` or another pty wrapper gets the command. Nothing is split inside tmux, GNU screen or Zellij. herdr and Rex are not split where `TERMINAL_EMULATOR`, `INSIDE_EMACS` or `XTERM_VERSION` is set. Orca is never split: its result is the command.
- A Codex server started by `tiles install`, not `tiles run`, gets none of the terminal's variables, so its result is the command to run by hand.
- kitty without a remote-control socket (`listen_on`) is not split; the result says the two lines to add.
- Ghostty is given no command: it types ` exec <tiles> pane <id> --linked` into the split's own shell, whose environment holds the line's address (`TILES_PANE_LINE`), so a shell that reads the line otherwise starts no pane and the result holds the command. A pane with `--linked` and no line of its own ends and says `this pane's line to the agent is gone`. A path of `tiles` that is not ASCII (a home directory with an accent) is typed only in Ghostty 1.4.0 or newer; elsewhere the result holds the command. With `wait-after-command` on in Ghostty's config the split stays until a key is pressed.
- tmux shows nothing: the pane writes kitty pictures straight to the terminal, with no passthrough. So `pane_open` opens nothing there, and the user runs its command in a split outside tmux.
- `--trace` samples memory and CPU once a second with `/bin/ps` on macOS, which costs a little CPU of its own; the idle row includes it.
