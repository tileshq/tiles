# Checking Tiles on a laptop

Some routes cannot be driven on the development Mac: Warp, a launcher build of OpenCode and a live Omni instance. Apple Terminal can, but the companion window is checked there by hand too, since it is what a user of plain Terminal sees. So are the composed screen's cards for Pi and Claude Code in kitty, Ghostty and iTerm2, and the card Pi draws itself where it was installed with `tiles install pi` and runs outside `tiles run`. The steps in `verify/cli/` prove everything else in a tmux pane; these checks run by hand on a laptop that has them, after each release that touches those routes.

## Installing over an earlier copy

On a laptop that still has `~/.local/bin/tiles` from an earlier `install.sh`, ahead of `/usr/local/bin` on `PATH`, open the package. The setup window lists that copy with its version, says it is older than this one and ahead of it on `PATH`, and asks `Move /Users/<you>/.local/bin/tiles aside, to /Users/<you>/.local/bin/tiles-<version>-old? [y/N]` after the harness question. Answer `y`, then in a new Warp tab `tiles --version` names the package's version and `tiles doctor` prints no `comes first on PATH` line ([ADR-035](adr/ADR-035-macos-package-and-tiles-setup.md)).

## Warp

Run these in a Warp tab, one harness at a time ([ADR-025](adr/ADR-025-warp-cell-size-rows-and-laptop-check.md)). `tiles check` prints one line per check, `pass` or `fail` first, and exits non-zero when any fails. Its `version:` line names the release this copy is, as in `version: tiles X.Y.Z, from release vX.Y.Z`, so check that it is the one you installed:

```sh
tiles check
```

It checks the version; the terminal and route; the graphics answer; the cell size `tiles run` would pass, with the terminal's cell-size reply and the window size beside it, failing on a `TILES_CELL_PX` cards ignore (not `WxH` device px within 2-200 by 2-400), which leaves them the default 16x32 cell; `TILES_ROWS` and the tallest card it allows; the entrance the route plays (`motion: entrance on the kitty-precut route, 7 frames at 50 ms`, or `reduce` or `off`); who draws for each harness on `PATH` (each reads "drawn by tiles run"); for Pi, Claude Code and Codex, the version on `PATH` against the ones Tiles is tested with, failing on a major and minor version that matches none of them ([ADR-032](adr/ADR-032-update-command-and-harness-versions.md)); the OpenCode version and how a `tiles run opencode` session loads Tiles; the theme in use; and, for the newest five cards, their theme, claim tone and rows. A card taller than its terminal allowed fails, whatever its theme. A card saved in another theme reads `saved in the <theme> theme, not <in use>`, or `no saved theme` when its meta names none, and is not failed for that; a line then names `tiles cache clear`, which removes every saved card. A red highlight is a bad claim tone ([card rule K2](card-rules.md)), not another theme. Piping the report into a file to send back (`tiles check | tee check.txt`) reports the same facts, since `tiles check` and `tiles doctor` ask `/dev/tty` when one of stdin and stdout is a terminal and the other is not ([ADR-054](adr/ADR-054-dev-tty-only-beside-a-terminal.md)).

Then for each of `claude`, `pi` and `opencode`, start the harness with a trace:

```sh
TILES_TRACE="$HOME/Downloads/tiles-trace.txt" tiles run claude
```

Record the Warp window (Cmd-Shift-5) for both prompts. Ask "Chart our weekly signups: W1 120, W2 180, W3 150, W4 240, W5 310. W3 dipped because of the outage." The card appears in the reply at about 58 columns, headline on screen, with no panel, `PNG` line, token text or line of backticks (```` ```tiles ````, ```` ``` ````) around it, and the reply keeps the block's rows apart rather than joining them into one line ([ADR-043](adr/ADR-043-block-as-plain-lines-and-fence-blanking.md)). The model puts the block inside a ```` ```tiles ```` fence, and in OpenCode the card stays after the reply ends, with no `tile:` line shown as a link in its place ([ADR-052](adr/ADR-052-block-inside-a-tiles-fence-again.md)). Then ask "Show me a mini dashboard of our business last 12 months: revenue, active users and churn as scorecards, and revenue by month as a line chart, using made-up example data."

What the recording shows ([invisible-screen.md](invisible-screen.md)):

- The whole card appears at once and fades and floats in over about half a second, at its block's first row, once the words above the block are written and before those under it, and no line lands over it after it shows; the block, typed, takes the card's place ([invisible-screen.md](invisible-screen.md#a-card-made-ahead)). No row of it appears a band at a time, it never covers a line of text, and Claude Code's input rule pinned at the foot of the full screen is never cut.
- Press Esc while a card's rows are being typed: the card stays whole where it stood, and the Interrupted line and input box show under it.
- While a card's block is typed, the harness's own lines (Pi's editor, Claude Code's working lines and input box, OpenCode's status lines) stay visible under the card, never hidden or covered; they move down by the rows the card takes when it first shows.
- No frame shows the card's place empty, and no frame shows another card's picture there, in either theme. Step the recording (`ffmpeg -ss <t> -frames:v 1`) across the card's arrival and across a scroll.
- With a card settled and taller than a third of the window, wheel up a notch at a time until the window's foot cuts it, and back down to the end, so the window's edge cuts it at some notches: at each notch the card moves with its text, in the same frame as the text beside it, and never stands over a line of text. Where a notch cuts it anew, its place may show empty while Warp decodes the new picture (about 33 to 100 ms, [ADR-044](adr/ADR-044-precut-card-whole-from-its-first-row.md)); step the recording across the notch: an empty place for longer than that, or one that comes before the text moves, is a fail ([ADR-259](adr/ADR-259-on-warp-a-cut-card-whose-cut-changed-as-it-moved-is-made-in-the-frame-that-moves-it.md)).
- With a card settled, make the window three rows shorter and back: the card never blinks out, and it stays where its block stands once the harness draws again ([invisible-screen.md](invisible-screen.md)).
- Run Claude Code, then Pi, then OpenCode in the same tab: when the later sessions' cards arrive, scroll up and check the earlier sessions' cards in the tab are unchanged.
- In the light theme (`TILES_THEME=light`), no line crosses the card.

Quit the harness and run the check again with the same trace:

```sh
TILES_TRACE="$HOME/Downloads/tiles-trace.txt" tiles check
```

Its `trace:` line says whether the composed screen saw every card of that session whole, its block's last row in and its card known, which the trace records as `<id> whole:`; a card it never saw whole is one that stayed blank. A card that took the text route, such as one with a Korean title or an emoji, is drawn by no screen and is not counted; a session whose cards all took the text route says `sent its 1 card as text, not drawn: <id>` (or `sent all N cards as text, not drawn: ...`) and passes. A session that saved no card of its own says `made no card` and names none. A session that gave up says `gave up the invisible screen (<why>), so it showed no card from then on`, and fails the check. If a card looks stretched or too tall, the `cell size` line shows both candidates, and `TILES_CELL_PX=16x32 tiles run claude` tries a measured size for one session.

## Apple Terminal

Terminal.app shows no pictures, so cards come in a companion window beside it ([ADR-046](adr/ADR-046-companion-window-on-the-text-route.md)). In a Terminal.app window, `tiles setup --dry-run --verbose` and `tiles doctor` each print a `pictures:` line saying the terminal shows no pictures, so `tiles run` draws each card as text in its place, naming Warp, Ghostty, kitty, iTerm2, WezTerm and Rex, and saying `tiles run` also shows each session's cards in one window beside the terminal. `tiles check` passes there: its terminal line ends `cards show in a window beside the terminal`, and each harness on `PATH` reads `shown in the window beside the terminal`.

Then for each of `claude`, `pi` and `opencode`, with Terminal.app taking the left two thirds of the screen:

```sh
TILES_TRACE="$HOME/Downloads/tiles-trace.txt" tiles run claude
```

Ask for the signups chart above. When the card lands, a window titled with the card's title opens right of the Terminal window, at the card's size, dark for Obsidian. Terminal stays the active app: its title bar stays lit and the next keystroke lands in the harness. In the terminal the card is drawn as text in its block's place: one line with its title and where it is (the window beside the terminal, or `tiles open <id>`), with no token text or fence line around it. The tool's result says `It is drawn as text in this terminal.`, and neither the result nor the reply tells you to run `tiles open <id>`. Ask for the mini dashboard: the dashboard replaces the chart in the same window, which keeps its top-left corner unless the wider card would run past the screen's edge, and then shifts back so the whole window stays on the screen. Close the window with its close button, ask for one more chart: it opens again. Quit the harness: the window closes. The trace has `window: opened with <id>`, `window: swapped in <id>`, `window: closed by the user` and `window: closed as tiles run ended` lines. With `TILES_WINDOW=off tiles run claude` no window opens, each card is still drawn as text in its block's place, the tool's result says `tiles open <id>` prints its file's path, and the reply gives the card's key numbers, since nothing shows the chart ([ADR-244](adr/ADR-244-on-the-text-route-a-card-is-one-line-its-title-and-where-it-is.md)).

## OpenCode inside herdr in Rex

On the MacBook with Rex and herdr ([ADR-236](adr/ADR-236-pictures-pass-a-multiplexer-that-carries-kitty-graphics-to-a-terminal-its-variables-name.md)), in under two minutes:

1. Open a Rex window, start `herdr`, and in its pane run `tiles doctor | sed -n '/^terminal:/,/^[^ ]/p'`. PASS: the `terminal:` line reads `rex inside herdr, route kitty-precut (REX_* left in the herdr pane)` and the next line reads `herdr: pictures pass through to rex`. No `pictures:` line is in the block.
2. In the same pane run `TILES_TRACE="$HOME/Downloads/tiles-trace.txt" tiles run opencode` and ask for the signups chart above. PASS: the card enters inline in Rex, in its block's place in the reply, as in Rex alone; no window opens beside Rex; the trace has no `compose: as text` line and no `window: opened` line.
3. Quit OpenCode and run `TILES_TRACE="$HOME/Downloads/tiles-trace.txt" tiles check`. PASS: its `trace:` line passes, naming the card whole.

Then in Terminal.app, start `herdr` and run `tiles doctor | sed -n '/^terminal:/,/^[^ ]/p'` in its pane. PASS: the line under `terminal:` reads `herdr: charts open in the window beside the terminal, because the terminal herdr runs in shows no pictures`, and `tiles run opencode` there shows the chart in the window beside Terminal.app, as text in the pane.

## Pi in Ghostty and iTerm2

Under `tiles run` Pi writes blocks and the composed screen draws them, as for every harness: `tiles run` loads no Pi image ([ADR-201](adr/ADR-201-every-session-in-a-terminal-is-composed.md)). In kitty, Ghostty and iTerm2 in turn, run `tiles run pi` and ask for the signups chart and the mini dashboard above. Each card enters in its block's place, with no `[Image: ...]` line, no picture in Pi's panel and no token text or fence line beside it. Scroll the reply back with the wheel: Pi keeps its view where the wheel left it, so a block whose last row is not yet in view enters at once when Pi's turn ends, as far as it is in view, and Ctrl+End brings the rest. Make the window three rows shorter and back: the card stays in its block's place once Pi draws again ([invisible-screen.md](invisible-screen.md)).

Where Pi was installed with `tiles install pi` and runs as `pi`, outside `tiles run`, in kitty, Ghostty and iTerm2 Pi draws the card itself, no taller than the window's share ([ADR-083](adr/ADR-083-pi-card-fits-the-window.md)). Note `pi --version` with the result: the record read parts of Pi 1.0.0 and 1.7.0, and a run proves the version it was made on. Note the mode too: Pi 1.7.0 has fullscreen and regular (`tuiMode`), and only fullscreen crops; by the record's read its walk skips padded rows, so the card is cropped there with or without the panel. Prove the crop on Pi 1.0.0 in fullscreen, main beside the change: there main goes blank from the second hidden row. On 1.7.0 run both modes for regressions only.

- **A tall dashboard.** In a Ghostty window of 37 rows, run `pi` and ask for a dashboard of about 49 rows, such as the mini dashboard above with two more rows of charts. The whole card shows on at most 27 rows, its shape kept, while its first row is on screen. Then let a reply grow past it: the rows of the card still in view stay drawn, cut at the top one row at a time, until the last has left. Record it with the version: a blank there is the open fault of ADR-083.
- **A resize.** With it on screen, change only the window's height, to 60 rows and back to 37: the card grows to its own size and back, with no blank frame and no second copy. At 20 rows, if the card would come out under 30 columns, its title and "Window too short for this card." stand in its place, at the call row's padding, a long title ending in an ellipsis, and 37 rows draws it again.
- **A small card.** Ask for the signups chart: it has the size it has in a 60-row window, and is cut row by row as the reply grows.
- **The panel.** The call row has its coloured panel, while the call runs and after; the card under it has none. A refused chart (`form` set to `nope`) and a declined Omni call look as they do in a Pi with no Tiles change: one panel, red, the words inside it.
- **iTerm2.** Repeat the size, resize and panel checks in iTerm2, in regular mode on Pi 1.7.0: its fullscreen mode draws no picture there, and one text line stands for the card, which is Pi's own and so on main too. Which mode Pi starts in was not seen: record it. iTerm2 is not fixed by the record: scroll a card until half of it is above the view, then until its last row is below it, and record what shows. No row-by-row cut is expected; the picture may be drawn over the reply under it, or not at all. Either is a fault to report, not a pass. The dashboard's foot does not run into the line under it, and Pi's editor and the reply stay in place after it, also while the reply is typed and after a resize.
- **kitty.** Repeat all four in kitty.
- **Regular mode, Pi 1.7.0.** In kitty or Ghostty: a card drawn near the foot of the screen, a scroll back, a resize, a theme change, and a 49-row dashboard in 37 rows. The card is drawn once, is not sent again while a reply types under it, and no scrollback is lost.
- **The padding, in Pi 1.7.0.** With Pi's `outputPad` setting at 0, and again at 2: the panel around the call, while it runs and after, and around a refused chart looks as it does in a Pi with no Tiles change at the same setting. In a pane of 60 to 66 columns and in a wide one, the signups chart has the size it has there.
- **The rest.** With `TILES_ROWS` unset: a pane of 60 to 64 columns (a small card has the size it has in Pi's panel); two cards, the upper one part hidden; then a click on the row, a theme change, a resumed session holding an old card, `/export`, and scrolling back with the scrollbar always on, each with a card part hidden. An installed Pi in a terminal with no pictures shows one line under the call's panel.

## Cards that answer the pointer

These rows check the bubble over a card in the chat ([ADR-173](adr/ADR-173-a-card-in-the-chat-shows-the-value-under-a-resting-pointer-as-one-bubble-inside-its-own-cells.md)); [surfaces.md](surfaces.md#cards-that-answer-the-pointer) says what a user sees. Run each with `TILES_TRACE="$HOME/Downloads/tiles-trace.txt"` set, design pack 3, the window at its usual size, in a long chat (five or more exchanges, two or more earlier charts). Keep the trace and a recording of the window.

**RX-H2, Rex, first, with no agent.** Hover is off in Rex until this row passes: a passing RX-H2 is what turns it on, in a later change. Run it on a build of this branch with Rex added to hover's routes (`hover::off_because`). In Rex, run `tiles run claude`, ask for the signups chart, and rest the pointer on a bar. PASS: a ring sits on the bar and a tooltip of its values over the card, inside the card's own cells, the card unharmed under them; move off the bars and both go cleanly, leaving the card as drawn; rest again and they come back. The trace has `hover: on` and a `placed, … bytes … ms after the report` line. A bubble that shows beside the bar, under the card, or leaves a piece behind is a FAIL: hover stays off in Rex, and Rex gets the bubble drawn into the card instead before it is turned on.

Then, with the rows below, in each of HV-OC-GH (OpenCode in Ghostty), HV-OC-RX (OpenCode in Rex), HV-OC-HD (OpenCode in herdr in Rex), HV-CC-RX, HV-CC-GH, HV-CC-WP and HV-CC-IT (Claude Code's default layout in Rex, Ghostty, Warp and iTerm2):

1. Ask for a line chart of weekly signups over eight weeks without asking for its values: the card shows the axis only.
2. Rest the pointer on a point, then move along the line across five points.
3. Press a key.
4. Rest on a point again, then wheel up two and down two.
5. Rest again, then Cmd-Tab away and back.
6. Click on the card, and drag-select over the chat text near it.
7. Ask for a third chart with the pointer resting on the first.
8. In Claude Code, Shift-drag (Option-drag in iTerm2) selects text.

PASS, in every row and on every chart: a bubble shows about 150 ms after the pointer comes to rest on a mark, not while it passes over, and at once on the next mark while one shows ([ADR-254](adr/ADR-254-a-cards-first-hover-bubble-waits-for-a-150-ms-rest-and-the-next-swaps-in-at-once.md)), and the trace's `… ms after the report` lines (counted from the rest's end) are 16 ms or under at the 95th percentile; a pressed Copy or Download shows pressed until it shows done or failed ([ADR-253](adr/ADR-253-a-pressed-card-button-shows-pressed-until-its-action-answers.md)); no frame shows two bubbles, a bubble outside its own card's cells or over any text, or one on a card that moved since the frame before; no bubble stands more than a frame after a key, a wheel, a focus change, a new card or a resize; the bubble's text is the point's (the trace names it); OpenCode's click, drag-select and wheel work as before, and Claude Code's wheel scrolls as before; the arrival rules for the chart that stands whole at its tool's return still hold with the pointer moving.

Where hover is off for the terminal (Rex until RX-H2 passes, and Warp, iTerm2 and herdr until their own checks pass), the row passes when no bubble shows and `tiles doctor`'s `hover:` line and the trace's give the reason (`rex is not yet checked for it` in HV-OC-RX and HV-CC-RX until then); every other rule holds. HV-OC-RX and HV-OC-HD are the OpenCode rows with hover off.

HV-OC-GH is the one row where hover is on and the agent asked for the mouse itself, so every report of the pointer reaches OpenCode too. PASS there as well: the bubble shows over a mark of a chart card in the chat, and OpenCode's click, drag-select and wheel work exactly as they do with hover off.

**HV-OFF.** In Ghostty run `tiles hover off`, then `tiles run claude` and steps 1 to 4: no bubble, and the trace has `hover: off because the saved setting is off`. Run `tiles hover on`, then `TILES_HOVER=off tiles run claude`: the same, with `TILES_HOVER=off` as the reason.

## Copy and Download on a card

These rows check the buttons on a card in the chat ([ADR-247](adr/ADR-247-a-card-in-the-chat-shows-copy-and-download-buttons-in-its-top-right-cells-while-the-pointer-is-over-it-and-a-click-there-runs-tiles-copy-or-tiles-save-for-it.md)); [surfaces.md](surfaces.md#cards-that-answer-the-pointer) says what a user sees. Run them in Ghostty, with the same trace, design pack and chat as the rows above, in BT-CC-GH (Claude Code's default layout), BT-CX-GH (Codex), BT-OC-GH (OpenCode) and BT-PI-GH (Pi). Ask for the signups chart.

1. Move the pointer onto the card and rest it; move it off onto the chat text, then back within a moment, then away for a second.
2. Click Download. Then click it again.
3. Click Copy, then in Preview choose File > New from Clipboard; paste into Notes and Slack too.
4. Click and drag on the card away from the buttons and on the chat text; right-click a button; wheel over the card.
5. Shift-drag over the buttons and the chat text.
6. With the buttons shown, press a key that makes the agent write, and wheel until the card scrolls.
7. In Pi, with the card reaching the window's last column, drag Pi's scrollbar.

PASS, in every row: after the pointer rests on the card, one rounded pill shows inside the card's plate at its top right, its edges smooth at Retina, clear of the plate's edge and of the title (a long title wraps short of it), Copy then a thin separator then Download; it shows nowhere else, stays a moment after the pointer leaves, comes back at once when the pointer returns within that moment, and goes cleanly after; a card with no pointer over it looks as it did before. The button under the pointer lights, and lights further while pressed (its icon full white). Download writes `~/Downloads/<title>-<id>.png`, the same picture `tiles save <id>` writes, then `<title>-<id>-2.png`, never over the first; Copy puts the same picture on the clipboard. A green check shows in the button's place for about a second when done (a red cross for two when it failed), with no green or red block, then the icon again, and the trace has `hover: <id> saved: …` or `copied: …`. A press, drag or right click away from the buttons, and the wheel, do in the agent exactly what they do with `TILES_HOVER=off`; only a left press that starts on a button is kept from it. Shift-drag selects text. No frame shows a button off its card or over text, and none stands on a card that moved. In Pi the pill stops short of the last column, and its scrollbar still drags.

**BT-OFF.** In Ghostty, `TILES_HOVER=off tiles run claude` and steps 1 to 3: no button shows, and the trace gives `TILES_HOVER=off` as hover's reason. Then `tiles run claude` in Apple Terminal and steps 1 to 3: no button, and the card is as it was before.

## Claude Code in Ghostty

Under `tiles run` Claude Code writes blocks and the composed screen draws them: `tiles run` loads no mod ([ADR-201](adr/ADR-201-every-session-in-a-terminal-is-composed.md)). In a wide Ghostty window, run `tiles run claude` and ask for the signups chart. Then open a split to the right and narrow Claude Code's pane a step at a time, to under the card's width (39 columns or fewer): once each step has stood still for 100 ms the card is drawn again into the new width, its shape kept ([invisible-screen.md](invisible-screen.md)). Ask for the chart again in the narrow pane: the new card shows whole too. Widen the pane again: each card grows back to its own size and no wider.

Where the mod is loaded by hand, outside `tiles run` (`tiles install claude`, then `claude --plugin-dir adapters/claude` from a Tiles checkout), Claude Code draws the card through it, fitted to the viewport width Claude Code reports ([run-claude](../verify/cli/features/run-harnesses.md)). Repeat the steps above that way: once each step settles, the whole card shows, every bar and label, smaller and with its shape kept, never cut at the pane's edge. Claude Code asks the mod again only once a resize settles and reuses its last answer until then, so while a step settles the card can still show at the width of the step before, cut at the pane's edge; note how long that lasts.

## OpenCode's launcher

Some OpenCode builds start a launcher whose TUI attaches to a background service ([ADR-029](adr/ADR-029-opencode-launcher-standalone.md)). Where `opencode --help` lists `--standalone`, run the signups chart and the mini dashboard above through `tiles run opencode`: both cards draw, fitted, and `tiles check --tag <tag>` passes its `opencode server:` line. A `tiles run opencode --server <url>` stops with one line, since that server never loads the session's tiles server. In a fresh `HOME` (`HOME=$(mktemp -d)`), `tiles setup --yes` reads `OpenCode (nothing to install: ...)` and writes no `~/.config/opencode/config.json`, and `tiles check` prints no `opencode install` line and no `fail opencode` line ([ADR-127](adr/ADR-127-setup-installs-nothing-for-the-opencode-launcher.md)). Over a `~/.config/opencode/config.json` written by v0.3.0's `tiles install opencode`, `tiles setup` reads `(<file> holds a tiles server from an earlier install; Tiles will move it aside)` before its question; on `y` the file is moved aside, named on the done line (`moved <file> aside, to <file>.aside...`), and `tiles check` prints no `opencode install` line.

## Codex

In `tiles run codex`, ask ten times, a new session each, five for the signups chart and five for the mini dashboard above. Note how many first calls were refused, how many of those drew on the next call, and how many asks ended without a chart: none may, and no call with a row sent as a list may draw. Every number on the signups card is the ask's, the dashboard draws four cards, no card holds the refusal's example (`name`, `group`, `value`, `A`, `B`), and no line of the tool's result but the card's own lines stands in the reply ([ADR-081](adr/ADR-081-a-row-that-is-no-object.md)).

## Omni

The development Mac never sees a real Omni instance or key ([ADR-008](adr/ADR-008-data-sources.md)). On a laptop with Omni set up ([omni.md](omni.md)), draw an Omni chart in a `tiles run` kitty session, then check that its call file holds no row ([ADR-027](adr/ADR-027-omni-rows-stay-in-memory.md)): `grep -c '"rows"' ~/Library/Caches/tiles/cards/<id>.call.json` prints 0.

