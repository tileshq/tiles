# The invisible screen

`tiles run <harness>` gives the harness a screen in memory, and Tiles alone writes to your terminal, where the harness, terminal and operating system have been proved live. In a build with the `compose` feature, an unset `TILES_COMPOSE` composes Claude Code in kitty and in foot on Linux; releases are built with the feature but only for macOS, where no pair is proved yet, so there composing needs `TILES_COMPOSE=1` until one is. A card opens in one frame with its rows, and no marker text is shown while the model types it. `TILES_COMPOSE=1` turns it on for any harness wherever the terminal can show it, and `TILES_COMPOSE=0` turns it off. The decision and what it costs are in [ADR-100](adr/ADR-100-the-invisible-screen.md), and the default and how a pair joins it in [ADR-142](adr/ADR-142-the-composed-screen-is-on-by-default-for-each-proved-pair.md). A build without the feature never composes.

```sh
cargo build --release -p tiles-cli --features compose
TILES_COMPOSE=1 target/release/tiles run opencode
```

With `TILES_COMPOSE=0`, for a pair not yet proved, for a route forced to another picture protocol than the one its pair was proved with (`--route kitty-precut` in kitty), for a terminal named by `--terminal` or `TILES_TERMINAL` rather than found by Tiles, for one whose own XTVERSION answer names another terminal than the one its environment names (Konsole opened from a shell in kitty) or that gives none (urxvt or st opened from one), over SSH, and for every session the next section refuses, Tiles takes the older path of [surfaces.md](surfaces.md).

## Where it draws

| Terminal | What happens |
|---|---|
| kitty | Placeholder cells; the entrance's frames are one picture's, and each shows by the clock, at 60 fps |
| Ghostty | Placeholder cells, each frame of the entrance a picture of its own, sent ahead and named by the cells by the clock, at 60 fps |
| iTerm2 | As Ghostty, at main's 50 ms frames |
| Warp, WezTerm, VS Code, Rex | Cut pictures; the entrance's frames are sent ahead, each placed once by the clock, at main's 50 ms frames; a card shown from its block's second row has each band made on a thread of its own, ahead of its frame ([ADR-199](adr/ADR-199-on-the-cut-route-a-band-is-made-off-the-loop.md)) |
| foot | Sixel pictures at cells; each frame of the entrance a whole picture, drawn by the clock, at main's 50 ms frames |
| Windows Terminal | Refused: sixel pictures are not tried there yet |
| Terminal.app, Alacritty, GNOME Terminal, any terminal Tiles knows that shows no pictures | Refused |
| A terminal Tiles does not know, such as Konsole | By what it answers when the session starts: kitty graphics gives cut pictures (Konsole), sixel alone gives sixel pictures, and neither gives the cards as text, their summary and the saved file's path. One that has not answered within 3 s, or 10 s once its XTVERSION names it, is refused ([ADR-109](adr/ADR-109-a-slow-terminal-is-waited-for.md)). `TILES_ROUTE` or `--route` still chooses for it |
| tmux, screen, herdr in between | Refused |

Refused means the older path of [surfaces.md](surfaces.md), with no message. With `TILES_TRACE=<file>` the file says why, as `compose: refused, <reason>`.

In a composed session Tiles draws for every harness: Pi's own image and the Claude Code mod are not used.

## Tiles' own scroll

A harness on its main screen that asks for no mouse, as Claude Code does there, gets Tiles' scroll: the wheel moves the view over the newest 10,000 lines, the last row says how far up it is, and any key takes it back. While a block is typed the wheel moves over the held screen, the lines above it first, so no row of it is blank. When the block is whole its card comes as it does with no wheel, with its entrance, and the view stays as many lines up from the end.

## The harness's own scroll

A harness that asks for the mouse, as OpenCode does, moves its own view with the wheel. While a block is typed and held, a wheel that leaves fewer of its rows in view shows the harness's view from then on, the block's rows blank where it has them: never a piece of its card. The rows that go within 500 ms of a wheel report Tiles gave the harness are that wheel's, and its view shows in the same frame; fewer rows with no wheel report before them show after 100 ms, so a frame caught half drawn is no scroll. A block whose hold begins within 500 ms of a wheel that moved the view under it, so that only its fence came into view, shows the harness's view the same way. The card comes whole with the block's last row, with its entrance, as with no wheel; a hold that runs its length first leaves the card's place blank until then. Pi keeps its view where the wheel left it after its reply, so the block's last row may not come into view until Ctrl+End: when Pi's turn ends (its spinner and "Working" gone for 200 ms, so a frame caught mid-redraw is no end) with rows of the block in its view, the block is whole there, and its card enters at once, as far as it is in view.

OpenCode opens a block's place, blank rows that move its view up, before the block's first row comes. Tiles shows the screen as it was for 250 ms at most, so a first row that comes within them opens no space; past them the view is OpenCode's, the space shown, and the block's rows are held in it as they come. When OpenCode takes rows of that space back as the first row comes, the held screen keeps the space as it was shown: the line under it and the conversation over it stay where they were. When that line goes in the same frame, as OpenCode's working status ends with the first row, the line shows gone and the conversation over the space shows as far down as OpenCode moved it, so no line of it shows twice. This holds only while a block is held on the alternate screen, where a full-screen harness such as OpenCode draws its view: blank rows opened beside the block that go are matched as a move, and only blank rows, so a line that really went shows gone. On the main screen, where Claude Code draws, blank rows under a held block are matched as before, and so are they on either screen while a stopped block's room is kept: that room over the agent's box is not a space taken back.

## Ctrl-Z

When the harness stops itself on Ctrl-Z, the terminal is the shell's again: its screen as it was before `tiles run`, and under it what the harness wrote on its main screen after its last frame. For Claude Code that is a blank row and its notice, ``Claude Code is suspended. Run `fg` to bring it back · ctrl+_ to undo typing``, above the shell's `[1]+ Stopped`, as on the older path; the conversation is not printed again, and the exit does not print the notice a second time. OpenCode, Codex and Pi write nothing there, so only the shell's line shows. `fg` draws the session again whole, its cards with it ([ADR-200](adr/ADR-200-on-ctrl-z-the-composed-screen-prints-what-the-harness-wrote-after-its-last-frame.md)).

## Switches

Each is read when the session starts, in a build with the feature.

| Variable | Read by | Values |
|---|---|---|
| `TILES_COMPOSE` | `tiles run` | `1` turns it on wherever the terminal can show it. `0`, and any other value, turns it off. Unset, it is on for the harness, terminal and operating system proved live with a real model, on the route it was proved on (`route::PROVED`: Claude Code in kitty and in foot, on Linux), in a terminal Tiles found rather than one named by `--terminal` or `TILES_TERMINAL`, whose own XTVERSION answer names that terminal once its first answers are complete (urxvt or st opened from a shell in kitty, which give none, is not composed), and not over SSH; off for the rest, every macOS terminal included |
| `TILES_COMPOSE_EARLY` | `tiles run` | Unset, Claude Code's, Codex's and Pi's cards show in the block's own place from its second row ([ADR-137](adr/ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md)), and OpenCode's blocks are held to their last row until its early card is proved for Escape and a drag. `1` tells every agent's screen ahead where it can be told, and shows the rest in the block's own place; `0` holds every block to its last row |
| `TILES_COMPOSE_SHORT` | `tiles run` | `1` asks the chart server for the short block: a whole token on every eighth row and `[t02]` on the others, so the model types less. Anything else, and unset, is off |
| `TILES_COMPOSE_RECORD` | `tiles run` | A file to record the session to. The file must not exist. It holds everything shown and typed, passwords included, and only you can read it. `tiles replay <file>` plays it |
| `TILES_TRACE` | `tiles run` | A file that gets what was refused, dropped, lost and held, added to its end. It holds the session's token, so do not pass it on |
| `TILES_MOTION` | `tiles run` | `on`, `reduce` or `off`, as on the older path |

`TILES_PRECUT_SEND` is not read in a composed session.

`tiles run` sets these for the chart server it starts. You do not set them yourself:

| Variable | Meaning |
|---|---|
| `TILES_BARE_BLOCK` | `1` in a composed session: the block holds tokens and no title |
| `TILES_SHORT_ROWS` | `1` in a composed session with `TILES_COMPOSE_SHORT=1`: the short block |
| `TILES_FRAMES` | One card's entrance frames, on every route that draws pictures, with `TILES_MOTION=reduce` under reduce motion: the server draws main's entrance ([ADR-030](adr/ADR-030-entrance-by-the-clock-on-every-route.md)), a dashboard's longer, and every route plays each of its frames 50 ms apart, as main does |
| `TILES_FPS` | `60` where the terminal keeps up (kitty, Ghostty): the server draws three frames to each of main's, and the screen plays them 50/3 ms apart; a card whose frames are not all in the terminal by its reveal plays main's ([ADR-104](adr/ADR-104-the-composed-entrance-at-60-fps-where-the-terminal-keeps-up.md)) |

A session that is not composed, started inside one that is, sets an inherited `TILES_BARE_BLOCK` or `TILES_SHORT_ROWS` back to `0`, since no other route reads such a block.

## A demo

The two paths side by side, in two windows of one size:

```sh
target/release/tiles run opencode                    # the older path
TILES_COMPOSE=1 target/release/tiles run opencode    # the invisible screen
```

Ask both for the same chart ("chart our weekly signups: W1 120, W2 180, W3 150"). In the second, look for these: the conversation stands still while the block is typed, the card and its rows come in one frame, the line under the block does not jump, and after quitting the shell's lines are back. Use made-up numbers; with `TILES_COMPOSE_RECORD` set, the recording keeps them.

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
| Not told ahead, so shown in the block's own place from its second row: every Claude Code block recorded, and Codex and Pi by default (about half of Codex's with `1`). Nothing goes up before the agent takes it there: a card taller than the blank room under it stops at the agent's last typed row, over the agent's own lines, and rises with the agent's scroll | `tiles-term/src/compose/predict.rs`, `region.rs`, `scene.rs` (`Scene::first_loose`) |
| A block that stops short in its own place, by the person's Escape or the agent's stall (4 s after its last row typed), where the room for its rows to come put the agent's box lower than the agent has it, as Claude Code's on its main screen: the card is cut at its typed rows, and the box and the status line stay on the rows they stood on. After an Escape, a line the agent writes right under the block cuts the card at once, so that line shows where the agent has it from its first frame. The lines the agent adds show where it has them and take the room, and the box moves with the agent's only once they have taken it all. Another block, held while it is typed and then shown, keeps the box on that row as well. A window resized, the box grown down into its blank rows (a list, a dialog), or the room gone shows the agent's own screen: the box moves once, to where the agent has it | `tiles-term/src/compose/scene.rs` (`Scene::keep_room`, `Scene::keep_box`) |
| A full-screen agent's notice over a line under the block that the room for the rows to come would move, at the block's second row, once its card shows, or once a plan shown ahead has failed: the card grows with its typed rows alone from then on, row by row, so the notice stays where the agent drew it and no row of the block is blank past its first ([ADR-141](adr/ADR-141-a-notice-the-room-would-move-makes-the-card-grow-with-its-typed-rows.md)) | `tiles-term/src/compose/scene.rs` (`Scene::first_loose`, `Scene::show_ahead`, `moves_notice`) |
| OpenCode by default: every block is held blank to its last row, as before ADR-137, until its early card is proved for Escape and a drag. Over the 0.3 s limit | `tiles-cli/src/wrap/compose/mod.rs` (`early_of`) |
| OpenCode with its side panel (over 120 columns), with `1`: the block is still held blank to its last row, as before ADR-137. Over the 0.3 s limit; follow-up work | `tiles-term/src/compose/predict.rs` (`Refuse::in_place`) |
| A person who wheels the conversation while the block is typed: the early card is cut or moves with their view, and stands right at the last row. Once the agent's own view of a block whose card is shown ahead is scrolled (the block lower over the same input box than its rows typed since put it, or out of view over it), no layout of ours is made of that block again: its card stays cut in the agent's view until the block ends, so no row moves when the view comes back | `tiles-term/src/compose/scene.rs` (`Scene::show_ahead`, `Scene::ahead_away`) |
| A window resized while the block is typed: the early card and the screen around it stand as they were until the harness has drawn its screen for the new size (OpenCode: about 110 ms), and then the card moves once, to where the block ends. While the harness's screen is its old one, its box cut off at the foot or blank rows under it, nothing it writes there moves the card: the rows it types and scrolls there are laid out for the old size, and the card would move again at its redraw. While it draws nothing the card stays up to the stall: 4 s after the block's last row typed (`MOST`; a resize that cuts its rows off, or brings them back where they stood, types none, nor does what changes in view up to `REDRAW` after the first look at it, while the harness draws for the new size, and a width alone changes no text in a row narrower than the window, so dragging the window does not put the stall off; past that, or with no resize, any other last row in view is growth, so the harness's own wheel moving it puts the stall off; a row past the most there were, half a row more under them, or other text in the last of them, is growth in any look, so what the harness typed while the person read above counts when they come back); there the block is given up as any that stops. With its box at the foot and no plan made, the block moved, the box drawn on another row than the card's kept layout shows it, or with the layout showing none (even in the first look at the new size, as after a wheel back down), or a row typed 500 ms or more after the resize, lays the card out from the screen as it stands, on that frame. The 500 ms passing alone never moves the card. A harness silent past the stall that then draws for the new size moves it twice: given up at the stall where its old screen has the block, then at its redraw. A block whose card is shown ahead and that ends within `REDRAW` (500 ms) of the first look after the resize, with a line typed under it that the settle holds, shows the harness's own screen from its drawing for the new size when that drawing puts its box on another row: the box stands where the harness has it from that frame, and the settle's end moves nothing. A card in its own place settles as with no resize, as over Claude Code's box, which moves with each line under the block. A block shown ahead that ends later on the harness's old screen is the known bug in the row after next | `tiles-term/src/compose/scene.rs` (`REDRAW`, `MOST`, `Scene::keep_place`, `Scene::hold_tail`) |
| **Before default.** After a resize, with the agent's screen drawn for fewer rows than the window (blank rows under it), the box can move up at the card's stall, on that frame alone: the rest of the stall-after-a-resize fault, which fails the same on main. The tear model's known bug `box-moves-at-the-stall-after-a-resize-on-a-loose-screen` covers only that family (its two pinned tokens; every sweep hit so far has that shape), and a separate change removes it before release | `tiles-term/src/compose/scene.rs` |
| **Before default.** Known bug, fault F (settle-keeps-the-old-size-box) still open in this shape: the window resized more than `REDRAW` (500 ms) before the block ends, the harness still on its old screen at the block's end, a line typed under the block, then the harness's redraw for the new size. The settle is not marked, so it shows the box on the old size's row until it ends, then moves it with the clock alone on. No tear model mask covers this shape any more, so a tear run that reaches it fails | `tiles-term/src/compose/scene.rs` (`Scene::ahead_over`, `Scene::hold_tail`) |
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

| What | Where | The older path |
|---|---|---|
| The harness can plant a card file that names its session, and so choose a card's picture; the picture's bytes go to the terminal unread, up to 16 MB | `tiles-cli/src/wrap/pictures.rs` | the same |
| `TILES_TRACE` is made with the usual file mode (often readable by others on the machine), follows a symlink, and holds the session's token | `tiles-cli/src/wrap/mod.rs` | the same |
| After `kill -9` the terminal is restored, but its memory keeps the pictures until it drops them | `tiles-cli/src/wrap/compose/guard.rs` | |
| 25,000 different tokens on one screen cost 189 ms a frame, and 10,000 cards at once about a second with stand-in pictures | `tiles-term/src/compose/frame.rs` | not measured |

### Not run

ADR-100's gate asks for these before a harness in a terminal goes to the default. Run: Claude Code with a real model, live in kitty and in foot on Linux: the hold, the reveal, the entrance, a resize, a scroll, quitting, Ctrl-C, Ctrl-Z and `fg`, SIGTERM and `kill -9`. Key echo, start and idle cost against the older path, release build with the feature: kitty on a dedicated quiet machine, one scripted session 20 times a path, start 53.5 ms against 68.3 (medians), key echo 2.12 ms on both, idle CPU 0.0 s against 0.002 s; foot the same way, start 31.4 ms against 33.5, key echo 2.07 ms on both, idle CPU 0.0 s on both. Quitting, which the gate does not time, takes 11.4 ms against 7.8 in kitty and 5.6 against 4.2 in foot. The whole suite on macOS in CI without the feature, and with it every package but `tiles-term`, whose suite with the feature runs in CI on Linux, as it has no code of its own for macOS. CI's fuzz job runs `compose_stream` coverage-guided (cargo fuzz, libFuzzer) on every pull request without a finding, for example [this change's](https://github.com/tileshq/tiles/actions/runs/48191834039/job/147921469131). Not run:

- a real model with OpenCode, Codex or Pi, in any terminal, beyond two recorded sessions that were wider than the early card takes; and with Claude Code in any terminal but kitty, foot, Konsole and WezTerm on Linux
- macOS with every action: Claude Code with a real model on macOS 13 in kitty 0.51.1 and Ghostty 1.4.0, `TILES_COMPOSE=1`, a release build with the feature, passed Ctrl-C, Ctrl-Z and `fg`, SIGTERM, `kill -9` and the terminal left as found in both; the hold, the reveal and a resize passed judged from the terminal's own screen text and bytes, without pixels (the windows were not drawn); the entrance as seen, a Ghostty window resize and Tiles' own scroll (Claude Code's full screen takes the wheel) were not run. So no macOS pair is on the list
- Konsole and WezTerm on the default: Claude Code 2.1.339 with a real model, live on Linux at 42x140 on the composed path (debug builds with the feature), in Konsole 23.08.5 (pre-cut pictures, chosen by its answers) and WezTerm 20240203, passed the hold, the reveal, the entrance, a resize, Tiles' own scroll, quitting, Ctrl-C, Ctrl-Z and `fg`, SIGTERM and `kill -9`, with the terminal left as found. Not met in Konsole: its composed start is slower than its older path's on the dedicated machine (92.6 ms against 68.0, medians). In those live runs about half of sessions showed no card, because Konsole never draws a picture whose id is above 2^31-1; pre-cut picture ids have since been kept under it on both paths ([ADR-044](adr/ADR-044-precut-card-whole-from-its-first-row.md)), not yet run live again. Not run: WezTerm's cost, and any harness but Claude Code in either. On the older path both show marker text over the shell, Ctrl-Z never gives the shell back, and SIGTERM and `kill -9` garble the prompt
- iTerm2, Warp, VS Code, Rex and Windows Terminal
- foot with the composed path and a harness other than Claude Code; and a terminal that answers sixel and no kitty graphics other than foot
- the pipe's frame model at its full bounds (`Pipe.cfg`, `Two.cfg` and `Early.cfg`), each cut at two hours with no verdict: CI checks it at narrowed bounds only, and its liveness properties in small configs outside CI ([verify/formal/pipe/README.md](../verify/formal/pipe/README.md#what-tlc-gave))
