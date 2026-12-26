# The invisible screen

`tiles run <harness>` gives the harness a screen in memory, and Tiles alone writes to your terminal: every session in a terminal, for every harness and every terminal, with no switch. A card opens in one frame with its rows, and no marker text is shown while the model types it. Where the terminal shows no picture, each card is drawn as text in its place. The decision and what it costs are in [ADR-100](adr/ADR-100-the-invisible-screen.md) and [ADR-201](adr/ADR-201-every-session-in-a-terminal-is-composed.md).

```sh
cargo build --release -p tiles-cli
target/release/tiles run opencode
```

Where `tiles run`'s input or output is not a terminal, as in a pipe, there is no screen to draw: the harness's bytes pass through unchanged and it writes each card as text.

## Where it draws

| Terminal | What happens |
|---|---|
| kitty | Placeholder cells; the entrance's frames are one picture's, and each shows by the clock, at 60 fps |
| Ghostty | Placeholder cells, each frame of the entrance a picture of its own, sent ahead and named by the cells by the clock, at 60 fps |
| iTerm2 | As Ghostty, at main's 50 ms frames |
| Warp, WezTerm, VS Code, Rex | Cut pictures; the entrance's frames are sent ahead, each placed once by the clock, at main's 50 ms frames; a card shown from its block's second row has each band made on a thread of its own, ahead of its frame ([ADR-199](adr/ADR-199-on-the-cut-route-a-band-is-made-off-the-loop.md)) |
| foot | Sixel pictures at cells; each frame of the entrance a whole picture, drawn by the clock, at main's 50 ms frames |
| Windows Terminal | Sixel pictures, as foot |
| Terminal.app, Alacritty, GNOME Terminal, any terminal Tiles knows that shows no pictures | Each card as text in its block's place: its title, its values and where its picture was saved, a line a row |
| A terminal Tiles does not know, such as Konsole | By what it answers when the session starts: kitty graphics gives cut pictures (Konsole), sixel alone gives sixel pictures, and neither gives each card as text. One that has not answered within 3 s, or 10 s once its XTVERSION names it, gets each card as text ([ADR-109](adr/ADR-109-a-slow-terminal-is-waited-for.md)). `TILES_ROUTE` or `--route` still chooses for it. So is a terminal whose own XTVERSION answer names another terminal than its variables do, such as Konsole opened from a shell in kitty |
| tmux, screen, herdr in between | Each card as text; pictures through herdr are to come |

With `TILES_TRACE=<file>` the file says why a session draws its cards as text, as `compose: as text, <reason>`. A card drawn as text takes as many rows as its text has lines, not the rows of its picture, and a line longer than the room the terminal leaves goes on on the next row. Each character is one column: ASCII, the Latin, Greek and Cyrillic letters and the common signs are written as they are, anything wide, combining or without width is `?`, and the values of rows Tiles fetched are left out.

Tiles draws for every harness: `tiles run` loads neither Pi's own image nor the Claude Code mod.

## Tiles' own scroll

A harness on its main screen that asks for no mouse, as Claude Code does there, gets Tiles' scroll: the wheel moves the view over the newest 10,000 lines, the last row says how far up it is, and any key takes it back. While a block is typed the wheel moves over the held screen, the lines above it first, so no row of it is blank. When the block is whole its card comes as it does with no wheel, with its entrance, and the view stays as many lines up from the end.

## The harness's own scroll

A harness that asks for the mouse, as OpenCode does, moves its own view with the wheel. While a block is typed and held, a wheel that leaves fewer of its rows in view shows the harness's view from then on, the block's rows blank where it has them: never a piece of its card. The rows that go within 500 ms of a wheel report Tiles gave the harness are that wheel's, and its view shows in the same frame; fewer rows with no wheel report before them show after 100 ms, so a frame caught half drawn is no scroll. A block whose hold begins within 500 ms of a wheel that moved the view under it, so that only its fence came into view, shows the harness's view the same way. The card comes whole with the block's last row, with its entrance, as with no wheel; a hold that runs its length first leaves the card's place blank until then. Pi keeps its view where the wheel left it after its reply, so the block's last row may not come into view until Ctrl+End: when Pi's turn ends (its spinner and "Working" gone for 200 ms, so a frame caught mid-redraw is no end) with rows of the block in its view, the block is whole there, and its card enters at once, as far as it is in view.

OpenCode opens a block's place, blank rows that move its view up, before the block's first row comes. Tiles shows the screen as it was for 250 ms at most, so a first row that comes within them opens no space; past them the view is OpenCode's, the space shown, and the block's rows are held in it as they come. When OpenCode takes rows of that space back as the first row comes, the held screen keeps the space as it was shown: the line under it and the conversation over it stay where they were. When that line goes in the same frame, as OpenCode's working status ends with the first row, the line shows gone and the conversation over the space shows as far down as OpenCode moved it, so no line of it shows twice. This holds only while a block is held on the alternate screen, where a full-screen harness such as OpenCode draws its view: blank rows opened beside the block that go are matched as a move, and only blank rows, so a line that really went shows gone. On the main screen, where Claude Code draws, blank rows under a held block are matched as before, and so are they on either screen while a stopped block's room is kept: that room over the agent's box is not a space taken back.

## Quitting

When a harness on its main screen quits, as Claude Code does on `/quit`, the terminal is the shell's again, and under its lines the harness's last screen is printed once: its conversation's end and its input box, card rows blank. That print goes in one synchronized update, so a terminal that reads it in pieces shows the last frame until the print is whole, never a print half done with a lone rule of the input box.

## Ctrl-Z

When the harness stops itself on Ctrl-Z, the terminal is the shell's again: its screen as it was before `tiles run`, and under it what the harness wrote on its main screen after its last frame. For Claude Code that is a blank row and its notice, ``Claude Code is suspended. Run `fg` to bring it back · ctrl+_ to undo typing``, above the shell's `[1]+ Stopped`; the conversation is not printed again, and the exit does not print the notice a second time. OpenCode, Codex and Pi write nothing there, so only the shell's line shows. `fg` draws the session again whole, its cards with it ([ADR-200](adr/ADR-200-on-ctrl-z-the-composed-screen-prints-what-the-harness-wrote-after-its-last-frame.md)).

## Switches

Each is read when the session starts.

| Variable | Read by | Values |
|---|---|---|
| `TILES_COMPOSE_EARLY` | `tiles run` | Unset, Claude Code's, Codex's and Pi's cards show in the block's own place from its second row ([ADR-137](adr/ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md)), and OpenCode's blocks are held to their last row until its early card is proved for Escape and a drag. `1` tells every agent's screen ahead where it can be told, and shows the rest in the block's own place; `0` holds every block to its last row |
| `TILES_COMPOSE_SHORT` | `tiles run` | `1` asks the chart server for the short block: a whole token on every eighth row and `[t02]` on the others, so the model types less. Anything else, and unset, is off |
| `TILES_COMPOSE_RECORD` | `tiles run` | A file to record the session to. The file must not exist. It holds everything shown and typed, passwords included, and only you can read it. `tiles replay <file>` plays it |
| `TILES_TRACE` | `tiles run` | A file that gets what was drawn as text, dropped, lost and held, each card whose block was seen whole (`<id> whole:`, which `tiles check` reads), and any way the composed screen gave up, added to its end. It holds the session's token, so a file made here is readable by its owner alone, a link at its name is not followed, and only a regular file is written to; do not pass it on |
| `TILES_MOTION` | `tiles run` | `on`, `reduce` or `off` |

`TILES_PRECUT_SEND` is not read in a composed session.

`tiles run` sets these for the chart server it starts. You do not set them yourself:

| Variable | Meaning |
|---|---|
| `TILES_BARE_BLOCK` | `1` in a composed session: the block holds tokens and no title |
| `TILES_SHORT_ROWS` | `1` in a composed session with `TILES_COMPOSE_SHORT=1`: the short block |
| `TILES_TEXT_BLOCK` | `1` in a composed session that draws each card as text: the block is as many rows as the card's text has lines, not its picture's ([ADR-201](adr/ADR-201-every-session-in-a-terminal-is-composed.md)) |
| `TILES_FRAMES` | One card's entrance frames, on every route that draws pictures, with `TILES_MOTION=reduce` under reduce motion: the server draws main's entrance ([ADR-030](adr/ADR-030-entrance-by-the-clock-on-every-route.md)), a dashboard's longer, and every route plays each of its frames 50 ms apart, as main does |
| `TILES_FPS` | `60` where the terminal keeps up (kitty, Ghostty): the server draws three frames to each of main's, and the screen plays them 50/3 ms apart; a card whose frames are not all in the terminal by its reveal plays main's ([ADR-104](adr/ADR-104-the-composed-entrance-at-60-fps-where-the-terminal-keeps-up.md)) |

A session with no terminal, started inside a composed one, sets an inherited `TILES_BARE_BLOCK`, `TILES_SHORT_ROWS` or `TILES_TEXT_BLOCK` back to `0`, since its harness writes each card as text; a session that draws pictures does the same for an inherited `TILES_TEXT_BLOCK`.

## A demo

```sh
target/release/tiles run opencode
```

Ask for a chart ("chart our weekly signups: W1 120, W2 180, W3 150"). Look for these: the conversation stands still while the block is typed, the card and its rows come in one frame, the line under the block does not jump, and after quitting the shell's lines are back. Use made-up numbers; with `TILES_COMPOSE_RECORD` set, the recording keeps them.

## What does not work yet

Places are in `crates/`. **Before default** marks what the gate of ADR-100 waits for. A line goes when its mend is merged.

### What you may see

| What | Where | |
|---|---|---|
| Spaces a harness sends by OSC 66 (text sizing) are not drawn and take no column; other text it sends so is drawn at one size | `tiles-term/src/compose/table.rs` | |
| While a window is dragged a card is scaled into the new width; it is drawn again once the size has stood still for 100 ms, or every 250 ms while the drag goes on. A card drawn from Omni rows keeps the scaled picture | `tiles-cli/src/wrap/compose/refit.rs` | |
| On the cut route each width of a drag sends the card's whole picture again: 135 pictures, 5 MB, in a drag through every width from 120 to 20 columns and back (a pseudo-terminal, one run) | `tiles-term/src/compose/sink/precut.rs` | |
| A resize while a block is typed drops the held screen: it is made again from the harness's new screen, where the block's rows show the page until it is whole; when they would be half of the conversation's view or more, the card shows as far as the block is typed, settled, with no entrance. On the main screen with a blank last row, as Claude Code's (its cursor's row, whether its conversation scrolls or not), the hold tells how many rows the block's rows scrolled the view: as many as in its last held frame, and once the view scrolled there, each row of the block's that came since too: the conversation stays that many rows under the agent's, at most the block's rows, with the page over it where the old size kept rows above the agent's new screen, and the rest of the block's rows on the page at the foot. None when the conversation is shorter than the view and the block takes blank rows under it; all of them once it fills the view. With more blank rows right under the block than its rows, as under a box the harness pins to the foot over a blank row, the box stays where the harness has it. With no resize, a block revealed while the next is typed: the conversation stays where that block's hold had it only when nothing since that hold's last frame can have scrolled the view (the hold scrolled none, and every line over the revealed block stands where its last frame had it); otherwise it is placed as before | `tiles-term/src/compose/scene.rs` | |
| On a loaded machine some steps of an entrance are skipped | `tiles-term/src/compose/scene.rs` | |
| The reveal comes 115 to 251 ms after the block's last row (OpenCode, a loaded machine), because the harness's lines under it are waited for, and up to 1 s after it while the harness shows its turn going on (over the recorded sessions: median 135 ms, nine in ten by 308 ms); a key, a paste or a click ends the wait, and the held lines are drawn before it reaches the harness | `tiles-term/src/compose/scene.rs` (`SETTLE`, `Scene::touched`), `tiles-cli/src/wrap/compose/mod.rs` (`pass`) | |
| The card may move once after the reveal when the harness's reply goes on more than 1 s after the block, or when a harness shows nothing while its turn goes on and writes the end of its reply after the settle: the reply's text moves it, as it moves any line above it | `tiles-term/src/compose/scene.rs` (`TURN`, `WORKING`) | |
| A block whose rows stop for a second after its first four seconds, or that is still typed after sixteen, is no longer held: its place shows blank until it is whole, or, when its place is the conversation's whole view, its card shows as far as the block is typed, settled, with no entrance. A block as tall as the conversation's view or taller, by its tokens, is held until its last row however long it is typed; only when its rows stop for 6 s does it show so (ADR-120). A key, a paste or a click after text the harness draws under a held block, a question as like as not, ends the hold at once: the block shows as far as it is typed, in a frame drawn before the key reaches the harness, and nothing open on that screen is held after it | `tiles-term/src/compose/scene.rs` (`MOST`, `STEADY`, `LONGEST`, `STALL`, `Still::ask`, `Scene::hold`) | |
| Emoji of several characters may push a row's end by a column in a terminal whose widths were not measured | `tiles-term/src/compose/widths.rs` | |
| Lines kept for Tiles' scroll are not wrapped again after a resize | `tiles-term/src/compose/memory.rs` | |
| Links behind other text, strikethrough and underline styles are lost, and counted in the trace | `tiles-term/src/compose/table.rs`, `memory.rs` | |
| The harness's own pictures are off | `tiles-term/src/compose/table.rs` | |
| With sixel, a card is never drawn on the screen's last row, where a sixel would scroll the screen: a card standing on that row shows it blank | `tiles-term/src/compose/sink/sixel.rs` | |
| With sixel, a picture is a whole number of sixel rows (6 pixels) inside its cells: where a cell is not (foot's 18 pixels are), up to 5 pixels at the foot of a card cut off by the screen's edge, or parted by a question, are not drawn | `tiles-term/src/compose/sink/sixel.rs` | |
| With sixel in a terminal that did not say its background colour, the card comes whole, with no entrance | `tiles-term/src/compose/sink/sixel.rs` | |
| After a drag, kitty prints the exit text and the prompt over older rows. Plain OpenCode does it there too; it is the terminal's rewrap | not Tiles' | |

### A card at its first row

| What | Where |
|---|---|
| Not told ahead, so shown in the block's own place from its second row: every Claude Code block recorded, and Codex and Pi with `TILES_COMPOSE_EARLY` unset (about half of Codex's with `1`). Nothing goes up before the agent takes it there: a card taller than the blank room under it stops at the agent's last typed row, over the agent's own lines, and rises with the agent's scroll | `tiles-term/src/compose/predict.rs`, `region.rs`, `scene.rs` (`Scene::first_loose`) |
| A block that stops short in its own place, by the person's Escape or the agent's stall (4 s after its last row typed), where the room for its rows to come put the agent's box lower than the agent has it, as Claude Code's on its main screen: the card is cut at its typed rows, and the box and the status line stay on the rows they stood on. After an Escape, a line the agent writes right under the block cuts the card at once, so that line shows where the agent has it from its first frame. The lines the agent adds show where it has them and take the room, and the box moves with the agent's only once they have taken it all. Another block, held while it is typed and then shown, keeps the box on that row as well. A window resized, the box grown down into its blank rows (a list, a dialog), or the room gone shows the agent's own screen: the box moves once, to where the agent has it | `tiles-term/src/compose/scene.rs` (`Scene::keep_room`, `Scene::keep_box`) |
| A full-screen agent's notice over a line under the block that the room for the rows to come would move, at the block's second row, once its card shows, or once a plan shown ahead has failed: the card grows with its typed rows alone from then on, row by row, so the notice stays where the agent drew it and no row of the block is blank past its first ([ADR-141](adr/ADR-141-a-notice-the-room-would-move-makes-the-card-grow-with-its-typed-rows.md)) | `tiles-term/src/compose/scene.rs` (`Scene::first_loose`, `Scene::show_ahead`, `moves_notice`) |
| OpenCode with `TILES_COMPOSE_EARLY` unset: every block is held blank to its last row, as before ADR-137, until its early card is proved for Escape and a drag. Over the 0.3 s limit | `tiles-cli/src/wrap/compose/mod.rs` (`early_of`) |
| OpenCode with its side panel (over 120 columns), with `1`: the block is still held blank to its last row, as before ADR-137. Over the 0.3 s limit; follow-up work | `tiles-term/src/compose/predict.rs` (`Refuse::in_place`) |
| A person who wheels the conversation while the block is typed: the early card is cut or moves with their view, and stands right at the last row. Once the agent's own view of a block whose card is shown ahead is scrolled (the block lower over the same input box than its rows typed since put it, or out of view over it), no layout of ours is made of that block again: its card stays cut in the agent's view until the block ends, so no row moves when the view comes back | `tiles-term/src/compose/scene.rs` (`Scene::show_ahead`, `Scene::ahead_away`) |
| A window resized while the block is typed: the early card and the screen around it stand as they were until the harness has drawn its screen for the new size (OpenCode: about 110 ms), and then the card moves once, to where the block ends. While the harness's screen is its old one, its box cut off at the foot or blank rows under it, nothing it writes there moves the card: the rows it types and scrolls there are laid out for the old size, and the card would move again at its redraw. While it draws nothing the card stays up to the stall: 4 s after the block's last row typed (`MOST`; a resize that cuts its rows off, or brings them back where they stood, types none, nor does what changes in view up to `REDRAW` after the first look at it, while the harness draws for the new size, and a width alone changes no text in a row narrower than the window, so dragging the window does not put the stall off; past that, or with no resize, any other last row in view is growth, so the harness's own wheel moving it puts the stall off; a row past the most there were, half a row more under them, or other text in the last of them, is growth in any look, so what the harness typed while the person read above counts when they come back); there the block is given up as any that stops, and the agent's box stays where the card's kept layout showed it, under the room for the rows to come: on a screen the harness drew for fewer rows than the window (blank rows under it), a width the layout cut its rows to, a resize seen by a look alone, and, while the harness's screen is the one it had at the stall (its box on the same row, the same blank rows under it), a box a shrink cut off at the foot. With its box at the foot and no plan made, the block moved, the box drawn on another row than the card's kept layout shows it, or with the layout showing none (even in the first look at the new size, as after a wheel back down), or a row typed 500 ms or more after the resize, lays the card out from the screen as it stands, on that frame. The 500 ms passing alone never moves the card. A harness silent past the stall that then draws for the new size moves it twice: given up at the stall where its old screen has the block, then at its redraw. A block whose card is shown ahead and under which the window was resized, however long before the block ends, the harness still on its old screen at the block's end (its box cut off at the foot, or still on the row it stood on at the resize, blank rows under it or not), with a line typed under it that the settle holds, shows the harness's own screen from its drawing for the new size when that drawing puts its box on another row: the box stands where the harness has it from that frame, and the settle's end moves nothing. A harness that drew its screen for the new size before the block ended, its box on another row than at the resize, blank rows under it or not, is not marked: a box pinned to the foot stays on its row in the settle, and a box that follows the text, as Codex's on a screen that is not full, moves once, at the settle's end, where the card was laid out anew before the block ended. With more blank rows under Codex's box than stand under one at the foot, the card stays in its layout from before the resize to the block's end, and the lines under it show as Codex has them, as before this mark. A card in its own place settles as with no resize, as over Claude Code's box, which moves with each line under the block | `tiles-term/src/compose/scene.rs` (`REDRAW`, `MOST`, `Scene::keep_place`, `Scene::ahead_over`, `Scene::hold_tail`) |
| **Before default.** Known bug, fault F still open for a card in its own place over a box the harness pins to the foot (Pi by default): the window resized while the block is typed, a line typed under it, then the harness's redraw for the new size. The settle is not marked, so it shows the box on the old size's row until it ends, then moves it with the clock alone on | `tiles-term/src/compose/scene.rs` (`Scene::ahead_over`, `Scene::hold_tail`) |
| Proved on recordings of scripted models, and live with a real model for Claude Code in kitty, foot, Konsole and WezTerm on Linux; no other harness has had a run with a real model, nor has Claude Code on another operating system with every action | |

### Dashboards

| What | Where |
|---|---|
| Five and six charts are refused in kitty at 80 columns and under, since they stack over 99 rows | `tiles-mcp/src/board.rs` |
| How many charts share a row is the model's where it names the rows, and a lone last chart is stretched to the whole width | `tiles-mcp/src/board.rs` |
| A before and an after beside each other have a scale each | `tiles-mcp/src/card/painter.rs` |
| In a window of 24 or 42 rows a stacked dashboard is taller than the window | `tiles-mcp/src/board.rs` |
| Where cards are fitted to the window's rows (Warp, WezTerm), a dashboard in a small window is shrunk until it cannot be read | `tiles-mcp/src/board.rs` |

### Safety

| What | Where |
|---|---|
| The harness can plant a card file that names its session, and so choose a card's picture; the picture's bytes go to the terminal unread, up to 16 MB | `tiles-cli/src/wrap/pictures.rs` |
| After `kill -9` the terminal is restored, but its memory keeps the pictures until it drops them | `tiles-cli/src/wrap/compose/guard.rs` |
| 25,000 different tokens on one screen cost 189 ms a frame, and 10,000 cards at once about a second with stand-in pictures | `tiles-term/src/compose/frame.rs` |

### Not run

Live runs so far: Claude Code with a real model, live in kitty and in foot on Linux: the hold, the reveal, the entrance, a resize, a scroll, quitting, Ctrl-C, Ctrl-Z and `fg`, SIGTERM and `kill -9`. Codex 0.180 with a scripted model, live on Linux with every session composed ([ADR-201](adr/ADR-201-every-session-in-a-terminal-is-composed.md)), a release build: in kitty, in kitty under tmux, where the cards are text, and in foot, each showed two cards, took a resize, Ctrl-Z and `fg`, and quit with the shell given back. What a start costs against the harness alone is in [ADR-212](adr/ADR-212-the-job-leader-starts-while-the-terminal-is-asked.md). Key echo and idle cost with every session composed, on a loaded shared machine with scripted terminals and a stand-in harness, 12 sessions and 480 keys a build taken in turn: a key's echo took a median of 2.29 ms where the terminal answers as kitty does, 2.82 ms as foot, 2.25 ms as Warp and 2.21 ms drawn as text, against 2.12, 2.45, 2.14 and 2.12 ms on the older painter and 4.18, 3.23, 4.21 and 2.12 ms on the composed screen before; idle CPU read 0.0 in every composed session. Key echo, start and idle cost against the older painter, release build: kitty on a dedicated quiet machine, one scripted session 20 times a path, start 53.5 ms against 68.3 (medians), key echo 2.12 ms on both, idle CPU 0.0 s against 0.002 s; foot the same way, start 31.4 ms against 33.5, key echo 2.07 ms on both, idle CPU 0.0 s on both. Quitting takes 11.4 ms against 7.8 in kitty and 5.6 against 4.2 in foot. The whole workspace's suite on macOS in CI, `tiles-term` and its compose integration tests included. CI's fuzz job runs `compose_stream` coverage-guided (cargo fuzz, libFuzzer) on every pull request without a finding, for example [this change's](https://github.com/tileshq/tiles/actions/runs/48191834039/job/147921469131). Not run:

- a real model with OpenCode, Codex or Pi, in any terminal, beyond two recorded sessions that were wider than the early card takes; and with Claude Code in any terminal but kitty, foot, Konsole and WezTerm on Linux
- macOS with every action: Claude Code with a real model on macOS 13 in kitty 0.51.1 and Ghostty 1.4.0, a release build, passed Ctrl-C, Ctrl-Z and `fg`, SIGTERM, `kill -9` and the terminal left as found in both; the hold, the reveal and a resize passed judged from the terminal's own screen text and bytes, without pixels (the windows were not drawn); the entrance as seen, a Ghostty window resize and Tiles' own scroll (Claude Code's full screen takes the wheel) were not run
- Konsole and WezTerm: Claude Code 2.1.339 with a real model, live on Linux at 42x140 on the composed path (debug builds), in Konsole 23.08.5 (pre-cut pictures, chosen by its answers) and WezTerm 20240203, passed the hold, the reveal, the entrance, a resize, Tiles' own scroll, quitting, Ctrl-C, Ctrl-Z and `fg`, SIGTERM and `kill -9`, with the terminal left as found. Not met in Konsole: its composed start is slower than the older painter's on the dedicated machine (92.6 ms against 68.0, medians). In those live runs about half of sessions showed no card, because Konsole never draws a picture whose id is above 2^31-1; pre-cut picture ids have since been kept under it on both paths ([ADR-044](adr/ADR-044-precut-card-whole-from-its-first-row.md)), not yet run live again. Not run: WezTerm's cost, and any harness but Claude Code in either. On the older path both show marker text over the shell, Ctrl-Z never gives the shell back, and SIGTERM and `kill -9` garble the prompt
- iTerm2, Warp, VS Code, Rex and Windows Terminal
- foot with the composed path and a harness other than Claude Code; and a terminal that answers sixel and no kitty graphics other than foot
- the pipe's frame model at its full bounds (`Pipe.cfg`, `Two.cfg` and `Early.cfg`), each cut at two hours with no verdict, though each passes cut to finish by leaving out the wheel, and in Two and Early a resize (Two also Esc): CI checks it at narrowed bounds only, and its liveness properties in small configs outside CI ([verify/formal/pipe/README.md](../verify/formal/pipe/README.md#what-tlc-gave))
