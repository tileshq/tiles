# Checking Tiles on a laptop

Some routes cannot be driven on the development Mac: Warp, a launcher build of OpenCode and a live Omni instance. Apple Terminal can, but the companion window is checked there by hand too, since it is what a user of plain Terminal sees. So is the card Pi draws itself in kitty, Ghostty and iTerm2. The steps in `verify/cli/` prove everything else in a tmux pane; these checks run by hand on a laptop that has them, after each release that touches those routes.

## Installing over an earlier copy

On a laptop that still has `~/.local/bin/tiles` from an earlier `install.sh`, ahead of `/usr/local/bin` on `PATH`, open the package. The setup window lists that copy with its version, says it is older than this one and ahead of it on `PATH`, and asks `Move /Users/<you>/.local/bin/tiles aside, to /Users/<you>/.local/bin/tiles-<version>-old? [y/N]` after the harness question. Answer `y`, then in a new Warp tab `tiles --version` names the package's version and `tiles doctor` prints no `comes first on PATH` line ([ADR-035](adr/ADR-035-macos-package-and-tiles-setup.md)).

## Warp

Run these in a Warp tab, one harness at a time ([ADR-025](adr/ADR-025-warp-cell-size-rows-and-laptop-check.md)). `tiles check` prints one line per check, `pass` or `fail` first, and exits non-zero when any fails. Give it the tag you installed:

```sh
tiles check --tag v0.1.1
```

It checks the version against the tag; the terminal and route; the graphics answer; the cell size `tiles run` would pass, with the terminal's cell-size reply and the window size beside it; `TILES_ROWS` and the tallest card it allows; the entrance the route plays (`motion: entrance on the kitty-precut route, 10 frames at 50 ms`, or `reduce` or `off`); who draws for each harness on `PATH` (Pi in Warp reads "drawn by tiles run"); for Pi, Claude Code and Codex, the version on `PATH` against the ones Tiles is tested with, failing on a major and minor version that matches none of them ([ADR-032](adr/ADR-032-update-command-and-harness-versions.md)); the OpenCode version and how a `tiles run opencode` session loads Tiles; the theme in use; and, for the newest five cards, their theme, claim tone and rows. A card taller than its terminal allowed fails, whatever its theme. A card saved in another theme reads `saved in the <theme> theme, not <in use>`, or `no saved theme` when its meta names none, and is not failed for that; a line then names `tiles cache clear`, which removes every saved card. A red highlight is a bad claim tone ([card rule K2](card-rules.md)), not another theme. Piping the report into a file to send back (`tiles check --tag v0.1.1 | tee check.txt`) reports the same facts, since `tiles check` and `tiles doctor` ask `/dev/tty` when one of stdin and stdout is a terminal and the other is not ([ADR-054](adr/ADR-054-dev-tty-only-beside-a-terminal.md)).

Then for each of `claude`, `pi` and `opencode`, start the harness with a trace:

```sh
TILES_TRACE="$HOME/Downloads/tiles-trace.txt" tiles run claude
```

Record the Warp window (Cmd-Shift-5) for both prompts. Ask "Chart our weekly signups: W1 120, W2 180, W3 150, W4 240, W5 310. W3 dipped because of the outage." The card appears in the reply at about 58 columns, headline on screen, with no panel, `PNG` line, token text or line of backticks (```` ```tiles ````, ```` ``` ````) around it, and the reply keeps the block's rows apart rather than joining them into one line ([ADR-043](adr/ADR-043-block-as-plain-lines-and-fence-blanking.md)). The model puts the block inside a ```` ```tiles ```` fence, and in OpenCode the card stays after the reply ends, with no `tile:` line shown as a link in its place ([ADR-052](adr/ADR-052-block-inside-a-tiles-fence-again.md)). Then ask "Show me a mini dashboard of our business last 12 months: revenue, active users and churn as scorecards, and revenue by month as a line chart, using made-up example data."

What the recording shows ([ADR-044](adr/ADR-044-precut-card-whole-from-its-first-row.md)):

- The whole card appears at once and fades and floats in over about half a second, where its block starts. Where the block has room, no row of it appears a band at a time while the reply is typed under it. A card typed near the bottom of a full screen shows from its block's first row and grows with its typed rows while the reply scrolls it up, with no empty hole for more than 0.3 s, and Claude Code's input rule pinned at the foot of the full screen is never cut ([ADR-145](adr/ADR-145-inline-card-shows-from-the-foot-without-a-blank-hole.md)).
- Press Esc while a card's rows are being typed: within 1.5 s the card is cut to the rows typed and the Interrupted line and input box show under it.
- Under a card with room above a floating footer (such as Pi's editor or Claude Code's input box near the top of a short session's screen, or OpenCode's status lines above its input box), while its block is typed, the harness's own lines are hidden, and they come back below the card once the block is done; a footer pinned at the foot of a full screen (at most two blank rows below it) stays visible under the card.
- No frame shows the card's place empty, save for about a tick (50 ms) before a card growing at the foot, typed before its rows are cut, goes up ([ADR-162](adr/ADR-162-a-precut-cards-parts-are-cut-on-a-thread-of-their-own.md), [ADR-161](adr/ADR-161-a-precut-card-goes-up-a-picture-a-row.md)), and no frame shows another card's picture there, in either theme. Step the recording (`ffmpeg -ss <t> -frames:v 1`) across the card's arrival and across a scroll.
- With a card settled, make the window three rows shorter and back: the card never blinks out, and it stays where its block stands once the harness draws again ([ADR-057](adr/ADR-057-precut-fence-resize-and-waiting-rows.md)).
- Run Claude Code, then Pi, then OpenCode in the same tab: when the later sessions' cards arrive, scroll up and check the earlier sessions' cards in the tab are unchanged.
- In the light theme (`TILES_THEME=light`), no line crosses the card.

Quit the harness and run the check again with the same trace:

```sh
TILES_TRACE="$HOME/Downloads/tiles-trace.txt" tiles check --tag v0.1.1
```

Its `trace:` line says whether the wrapper saw every card of that session whole; a card it never saw whole is one that stayed blank, and a card whose last placement, loss or scroll was `copy lost at screen row N` is one whose tokens left the screen while its block was still there ([ADR-053](adr/ADR-053-precut-entrance-waits-for-a-still-card.md)). The trace itself says why an entrance was dropped. A session that made no card but saw others whole was answered by another session's tiles server, and the line names those cards. If a card looks stretched or too tall, the `cell size` line shows both candidates, and `TILES_CELL_PX=16x32 tiles run claude` tries a measured size for one session.

## Apple Terminal

Terminal.app shows no pictures, so cards come in a companion window beside it ([ADR-046](adr/ADR-046-companion-window-on-the-text-route.md)). In a Terminal.app window, `tiles setup --dry-run --verbose` and `tiles doctor` each print a `pictures:` line saying cards will not draw inline in this terminal, naming Warp, Ghostty, kitty, iTerm2, WezTerm and Rex, and saying `tiles run` shows each session's cards in one window beside the terminal. `tiles check` passes there: its terminal line ends `cards show in a window beside the terminal`, and each harness on `PATH` reads `shown in the window beside the terminal`.

Then for each of `claude`, `pi` and `opencode`, with Terminal.app taking the left two thirds of the screen:

```sh
TILES_TRACE="$HOME/Downloads/tiles-trace.txt" tiles run claude
```

Ask for the signups chart above. When the card lands, a window titled with the card's title opens right of the Terminal window, at the card's size, dark for Obsidian. Terminal stays the active app: its title bar stays lit and the next keystroke lands in the harness. The reply says in a line that the chart is in the window beside the terminal, may give the PNG path for reference (Claude Code; OpenCode, Codex and Pi are given none, [ADR-084](adr/ADR-084-a-chart-result-names-its-file-only-to-a-reader-that-needs-it.md)), and does not tell you to run `tiles open <id>`. Ask for the mini dashboard: the dashboard replaces the chart in the same window, which keeps its top-left corner unless the wider card would run past the screen's edge, and then shifts back so the whole window stays on the screen. Close the window with its close button, ask for one more chart: it opens again. Quit the harness: the window closes. The trace has `window: opened with <id>`, `window: swapped in <id>`, `window: closed by the user` and `window: closed as tiles run ended` lines. With `TILES_WINDOW=off tiles run claude` no window opens and the reply states the chart's claim and its key numbers, and the dashboard's reply each card's label and number ([ADR-155](adr/ADR-155-on-the-text-route-the-reply-gives-the-cards-numbers.md)), with the PNG path and `tiles open <id>`.

## Pi in Ghostty and iTerm2

In kitty, Ghostty and iTerm2 Pi draws the card itself, no taller than the window's share ([ADR-083](adr/ADR-083-pi-card-fits-the-window.md)). Note `pi --version` with the result: the record read parts of Pi 1.0.0 and 1.7.0, and a run proves the version it was made on. Note the mode too: Pi 1.7.0 has fullscreen and regular (`tuiMode`), and only fullscreen crops; by the record's read its walk skips padded rows, so the card is cropped there with or without the panel. Prove the crop on Pi 1.0.0 in fullscreen, main beside the change: there main goes blank from the second hidden row. On 1.7.0 run both modes for regressions only.

- **A tall dashboard.** In a Ghostty window of 37 rows, run `tiles run pi` and ask for a dashboard of about 49 rows, such as the mini dashboard above with two more rows of charts. The whole card shows on at most 27 rows, its shape kept, while its first row is on screen. Then let a reply grow past it: the rows of the card still in view stay drawn, cut at the top one row at a time, until the last has left. Record it with the version: a blank there is the open fault of ADR-083.
- **A resize.** With it on screen, change only the window's height, to 60 rows and back to 37: the card grows to its own size and back, with no blank frame and no second copy. At 20 rows, if the card would come out under 30 columns, its title and "Window too short for this card." stand in its place, at the call row's padding, a long title ending in an ellipsis, and 37 rows draws it again.
- **A small card.** Ask for the signups chart: it has the size it has in a 60-row window, and is cut row by row as the reply grows.
- **The panel.** The call row has its coloured panel, while the call runs and after; the card under it has none. A refused chart (`form` set to `nope`) and a declined Omni call look as they do in a Pi with no Tiles change: one panel, red, the words inside it.
- **iTerm2.** Repeat the size, resize and panel checks in iTerm2, in regular mode on Pi 1.7.0: its fullscreen mode draws no picture there, and one text line stands for the card, which is Pi's own and so on main too. Which mode Pi starts in was not seen: record it. iTerm2 is not fixed by the record: scroll a card until half of it is above the view, then until its last row is below it, and record what shows. No row-by-row cut is expected; the picture may be drawn over the reply under it, or not at all. Either is a fault to report, not a pass. The dashboard's foot does not run into the line under it, and Pi's editor and the reply stay in place after it, also while the reply is typed and after a resize.
- **kitty.** Repeat all four in kitty.
- **Regular mode, Pi 1.7.0.** In kitty or Ghostty: a card drawn near the foot of the screen, a scroll back, a resize, a theme change, and a 49-row dashboard in 37 rows. The card is drawn once, is not sent again while a reply types under it, and no scrollback is lost.
- **The padding, in Pi 1.7.0.** With Pi's `outputPad` setting at 0, and again at 2: the panel around the call, while it runs and after, and around a refused chart looks as it does in a Pi with no Tiles change at the same setting. In a pane of 60 to 66 columns and in a wide one, the signups chart has the size it has there.
- **The rest.** With `TILES_ROWS` unset: a pane of 60 to 64 columns (a small card has the size it has in Pi's panel); two cards, the upper one part hidden; then a click on the row, a theme change, a resumed session holding an old card, `/export`, and scrolling back with the scrollbar always on, each with a card part hidden. An installed Pi in a terminal with no pictures shows one line under the call's panel.

## Claude Code in Ghostty

In kitty and Ghostty Claude Code draws the card through Tiles' mod, fitted to the viewport width Claude Code reports ([run-claude](../verify/cli/features/run-harnesses.md)). In a wide Ghostty window, run `tiles run claude` and ask for the signups chart. Then open a split to the right and narrow Claude Code's pane a step at a time, to under the card's width (39 columns or fewer): once each step settles, the whole card shows, every bar and label, smaller and with its shape kept, never cut at the pane's edge. Claude Code asks the mod again only once a resize settles and reuses its last answer until then, so while a step settles the card can still show at the width of the step before, cut at the pane's edge; note how long that lasts. Ask for the chart again in the narrow pane: the new card shows whole too. Widen the pane again: each card grows back to its own size and no wider.

## OpenCode's launcher

Some OpenCode builds start a launcher whose TUI attaches to a background service ([ADR-029](adr/ADR-029-opencode-launcher-standalone.md)). Where `opencode --help` lists `--standalone`, run the signups chart and the mini dashboard above through `tiles run opencode`: both cards draw, fitted, and `tiles check --tag <tag>` passes its `opencode server:` line. A `tiles run opencode --server <url>` stops with one line, since that server never loads the session's tiles server. In a fresh `HOME` (`HOME=$(mktemp -d)`), `tiles setup --yes` reads `OpenCode (nothing to install: ...)` and writes no `~/.config/opencode/config.json`, and `tiles check` prints no `opencode install` line and no `fail opencode` line ([ADR-127](adr/ADR-127-setup-installs-nothing-for-the-opencode-launcher.md)). Over a `~/.config/opencode/config.json` written by v0.3.0's `tiles install opencode`, `tiles setup` reads `(<file> holds a tiles server from an earlier install; Tiles will move it aside)` before its question; on `y` the file is moved aside, named on the done line (`moved <file> aside, to <file>.aside...`), and `tiles check` prints no `opencode install` line.

## Codex

In `tiles run codex`, ask ten times, a new session each, five for the signups chart and five for the mini dashboard above. Note how many first calls were refused, how many of those drew on the next call, and how many asks ended without a chart: none may, and no call with a row sent as a list may draw. Every number on the signups card is the ask's, the dashboard draws four cards, no card holds the refusal's example (`name`, `group`, `value`, `A`, `B`), and no line of the tool's result but the card's own lines stands in the reply ([ADR-081](adr/ADR-081-a-row-that-is-no-object.md)).

## Cards that answer the pointer

kitty is proved on Linux by byte tests only, its live check still open ([terminal-routes.md](../verify/cli/features/terminal-routes.md)); Ghostty and iTerm2 only a Mac can show ([ADR-173](adr/ADR-173-the-wrapper-reads-pointer-reports-for-a-hover-readout-and-legend-toggle.md)). In Ghostty, run `TILES_TRACE="$HOME/Downloads/tiles-trace.txt" tiles run codex`, then again with `opencode`, and ask for a chart of weekly signups by channel, three channels over eight weeks:

- The trace says `<id> answers the pointer` once the card lands. Rest the pointer on a point: a ring on it and a tooltip of its values, inside the card, and nothing of the harness's text changes. Move along the line: the readout follows, and leaves with the pointer. Note the `hover ... ms after the report` lines.
- Click a series' name in the legend: that line goes, the card keeps its size and place, the name stays dimmed, and the harness does not react to the click. Click it again: the card is back as drawn. Hiding every series but one leaves the last; the trace says why.
- With the readout shown, let the harness print more lines and scroll the card: the readout goes as the card moves and, with the pointer still, names the mark under it now. Resize the window and switch the theme: the readout goes, and the card answers again in the new theme.
- Shift-drag over the conversation still selects text.
- `TILES_HOVER=off tiles run codex`: the card is a still picture and a legend click reaches Codex.

In iTerm2 the card stays still. To see whether it could answer, run `TILES_TERMINAL=ghostty tiles run codex` there and repeat the first two checks: note whether the ring and tooltip sit on the mark and above the card, and whether a legend click swaps the card in place.

## Omni

The development Mac never sees a real Omni instance or key ([ADR-008](adr/ADR-008-data-sources.md)). On a laptop with Omni set up ([omni.md](omni.md)), draw an Omni chart in a `tiles run` kitty session, then check that its call file holds no row ([ADR-027](adr/ADR-027-omni-rows-stay-in-memory.md)): `grep -c '"rows"' ~/Library/Caches/tiles/cards/<id>.call.json` prints 0.

