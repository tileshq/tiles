# ADR-100: Tiles is the only writer: the harness draws on a screen held in memory and Tiles writes every byte the terminal receives

- Status: Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): every build has it and every session in a terminal is composed: the per-pair list and the switch are gone, and every pair composes. The gate below is no longer what turns a pair on; its live runs (the laptop rows, Rex among them, and macOS), its cost and the frame model's full-bounds verdict remain release tests, and any of them that fails is a bug to fix before a release. Was: Proposed, behind the `compose` feature and `TILES_COMPOSE=1`. Once its gate is met and it is accepted, it supersedes the wrapper's rules in [ADR-004](ADR-004-surfaces.md) (the harness's bytes pass through and cards are painted over them) where a session is composed, and the part of [ADR-024](ADR-024-security-baseline-in-ci.md) that tests the wrapper as a pass-through; amended by [ADR-103](ADR-103-an-unknown-terminal-is-composed-by-its-answers.md): a terminal Tiles does not know is composed by what it answered, and foot draws cards as sixel; amended by [ADR-120](ADR-120-a-block-as-tall-as-the-view-is-held-to-its-last-row.md): a block as tall as the conversation's view is held until its last row or a stall; amended by [ADR-142](ADR-142-the-composed-screen-is-on-by-default-for-each-proved-pair.md): releases are built with the feature, `TILES_COMPOSE=0` turns it off, and with the variable unset it is on for each harness, terminal and operating system proved live by the gate below, today Claude Code in kitty and foot on Linux
- Date: 2026-12-01
- Decision: `tiles run` feeds the harness's output to a terminal held in memory and draws every frame of the real terminal from it, cards included, so no byte of the harness's reaches the terminal as it was written; where no picture can be drawn, and behind tmux, screen and herdr, the older path stays

## Context

Until now two programs wrote one screen: the harness, whose bytes passed through, and the painter, which drew cards over the rows the harness had laid out. The painter must guess what the harness will write next. Each wrong guess showed: marker text for a frame, a card left behind a scroll, rows that grew while the model typed. Each fix was another guess ([ADR-017](ADR-017-early-card-and-entrance.md), [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md), [ADR-053](ADR-053-precut-entrance-waits-for-a-still-card.md), [ADR-057](ADR-057-precut-fence-resize-and-waiting-rows.md)).

A prototype with one writer was measured beside the painter: 0 frames with marker text in every log, a third of the painter's CPU time, and no text difference on 101,024 cells.

## Decision

One pipe, pure, in `crates/tiles-term/src/compose/`:

1. The router sorts each sequence by a named table (`table.rs`): drawn in memory, answered by Tiles, set on the terminal from parsed numbers and undone at the end, written cleaned and cut, or dropped. A sequence in no row is dropped and counted in the trace.
2. A memory terminal takes the drawing. It is `vt100` behind a trait, its panics caught.
3. `compose` turns its screen into a frame in which the whole blocks of cards made by this session are bands.
4. The encoder writes the difference of two frames in one synchronized update.
5. A sink per picture protocol draws the bands: placeholder cells, or cut pictures placed at cells.

`crates/tiles-cli/src/wrap/compose/` holds the pseudo-terminal, the threads, the clock and the way out.

- **Hold and reveal.** While a block is typed the conversation stands still until the card's first frame: four seconds, and past them for as long as its rows keep coming (the last less than a second ago), sixteen seconds at most. When its last row lands one frame opens the rows with the card in them, and the entrance plays inside the card. Where no layout can be told ahead and the block stands whole in view, the card stands in the block's own place from its second row instead ([ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md)). A question the harness draws meanwhile is shown. A key, a paste or a click of the person's after text the harness drew under the block in its hold ends the hold: the block shows as far as it is typed, its bullet and the harness's label over it with it, in a frame written to the terminal before the first byte of the key reaches the harness, and no block open on that screen, nor a first token half typed, is held after it; a block the harness begins later is held as any other. A key with no such text under the block ends no hold, a spinner that turns or a number that counts under it is no such text, nor is the harness's box echoing the keys the person typed forward, or a line a Backspace or an Enter of theirs has not taken off it yet, or its bare prompt once the line is emptied (within the box's border and after its prompt, a run of the keys Tiles passed on), and the person's wheel, which answers nothing, ends none; nor does the pointer moved with no button held, whose reports go to a harness that asked for every motion (`OpenCode` and the other full-screen harnesses ask for 1003) while it only rests over the window: only a click, a drag, the wheel, a key or a paste is a touch of the person's (amended 2026-12-29). The trace names the way each hold ends: `hold: a key`, `hold: stopped` for Esc or Ctrl-C, `hold: text under` for the harness's new line under the block, `hold: stalled`, `hold: 4 s`, `hold: scrolled`, `hold: turn over`, `hold: text over it`, `hold: resized, as typed`. Other edits of the line (a word deleted, the cursor moved, history recalled, a completion, a paste) are not followed: they can end a hold early, which only shows the block sooner. A block whose rows stop is given up: its place shows blank until it is whole, or, when it fills the conversation's view, it shows as far as it is typed, so the screen is never blank. (Amended by [ADR-120](ADR-120-a-block-as-tall-as-the-view-is-held-to-its-last-row.md): a block as tall as the view or taller is held until its last row, or until its rows stall for 6 s, and a hold stands on a screen read inside the harness's own synchronized update.) After a resize the rows over the harness's new screen are not known: a hold whose place would open blank over half of the view or more gives the block up the same way.
- **A key ends the settle.** After a block's last row the lines the harness adds under it are held with it, until they have not changed for 130 ms and for 200 ms at most, so that they come in the reveal's own frame. While the harness shows that its turn goes on (`OpenCode`'s "esc interrupt", Claude Code's and Codex's "esc to interrupt", Pi's "escape interrupt" under the conversation), the wait lasts until that turn ends, 1 s at most from the block's last row, and then until the lines under it are quiet for 130 ms: the end of the reply comes in the card's own frame and the card does not move after it shows. A key, a paste or a click of the person's ends that wait at once, and the pointer moved with no button held does not: the frame that shows every held line is written to the terminal before the first byte of it reaches the harness, so that no answer is given to text that is not on screen.
- **Nothing beside a token is covered.** Only a token's own text is blanked: its 19 cells whatever its numbers say, so one numbered 00 or past its block's count is blanked too and joins no block; and, from `[tile:` and a card id's six digits, the cells that still fit a token's shape, at most 19 and never a character outside it, each cell read by the letter a terminal draws it with. Text that begins like a token and is none (`[tile:a1b2c3 01/3]`, `[tile:a1b2c3 0/03]`, two run together, a combining mark drawn over one of its letters) is never shown, and a command beside it keeps every other character. A composed session's server writes a block of tokens with no title, because the title is the model's own words and could be half of a command the person is asked to allow.
- **Drawing pictures is the condition.** The text route, unknown terminals, tmux, screen, herdr and, for now, sixel keep the older path. A refusal goes to the trace only. (Amended by [ADR-103](ADR-103-an-unknown-terminal-is-composed-by-its-answers.md): an unknown terminal is composed by what it answered, and foot on sixel.)
- **Tiles draws for every harness** in a composed session: Pi's own picture and the Claude Code mod are not used.
- **The way out.** What was set on the terminal is kept in a ledger and undone on every exit. After three rebuilds of the memory terminal the session is handed to the painter with one line saying so. A guard process restores the terminal after `kill -9`. (Amended by [ADR-110](ADR-110-the-kernels-pendin-is-not-a-line-setting.md): the `PENDIN` macOS's kernel adds on the switch back is not counted as a setting.) (Amended by [ADR-200](ADR-200-on-ctrl-z-the-composed-screen-prints-what-the-harness-wrote-after-its-last-frame.md): on Ctrl-Z the rows the harness wrote on its main screen after its last frame are printed.) (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter is gone; a session the composed screen gives up on is passed through, with one line saying so.)

## What is dropped and lost

Dropped on purpose, and counted: the harness's own pictures (kitty graphics, sixel), colour palette changes, shell marks, clipboard reads, title reports and resize requests.

Lost, where a person may miss it:

- The terminal's own scrollback and find, for the session. A full-screen harness scrolls itself; a harness on the main screen gets Tiles' scroll over the newest 10,000 lines, which are not wrapped again on a resize.
- Plain drag to select, where mouse reports are on: hold Shift, or Option in iTerm2. A selection across a card copies placeholder characters, or blanks.
- Links whose address is hidden behind other text (OSC 8). An address in the text is still the terminal's to find.
- Strikethrough, and the styles and colours of underlines, which `vt100` does not hold.
- The conversation in the terminal's own scrollback after the session: the harness's last main-screen rows are printed, not the whole of it.

[invisible-screen.md](../invisible-screen.md#what-does-not-work-yet) lists the faults known today.

## What stays as it was

- A build without the `compose` feature. No release is built with it, and the code it guards is absent. (Amended by [ADR-142](ADR-142-the-composed-screen-is-on-by-default-for-each-proved-pair.md): releases are built with it.) (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the feature is gone, and every build has the composed screen.)
- The older path in a build that has the feature, unless `TILES_COMPOSE=1` is set. (Amended by [ADR-142](ADR-142-the-composed-screen-is-on-by-default-for-each-proved-pair.md): unset, a pair in `route::PROVED` is composed too, in a terminal Tiles found itself.) (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): there is no older path, no variable and no list of pairs; every session in a terminal is composed.)
- The painter: the older path's, and the one a failed session is handed to. Its frame model ([ADR-026](ADR-026-formal-verification.md)) stays its proof. (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter and its frame model are removed; a give-up passes the session through, and the pipe's frame model's full-bounds verdict remains a release test.)
- The chart call, its result and what reaches the model provider ([ADR-013](ADR-013-data-stays-local.md)); the cache and who may read it ([ADR-028](ADR-028-keep-the-model-out-of-the-cache.md)); the engine's pixels.
- Detection, the encoder of pictures and the sanitizer. They are the same code in `crates/tiles-term`.

## The gate for turning it on by default

It is turned on for one harness in one terminal at a time. Each needs all of these, on the head that is turned on:

1. The suites and Clippy pass in CI with and without the feature, on Linux and macOS, and `compose_stream` runs coverage-guided in CI's fuzz job without a finding.
2. A frame model of the pipe stands beside the painter's (ADR-026).
3. Every recorded session of that harness replays with no marker text, no text lost and no card moved once it is shown.
4. A live run of that harness in that terminal, with a real model: the hold, the reveal, the entrance, a resize, a scroll, quitting, Ctrl-C, Ctrl-Z, SIGTERM and `kill -9`, and the terminal left as it was found.
5. The terminal's own text equals the older path's on those sessions, outside the cards' rows.
6. Key echo, start and idle cost are no worse than the older path's, measured on a quiet machine.
7. Every fault in [invisible-screen.md](../invisible-screen.md#what-does-not-work-yet) marked **before default** is mended.
8. `TILES_COMPOSE=0` turns it off again. Today an unset variable means off; the switch must be read before the default changes. (Read since [ADR-142](ADR-142-the-composed-screen-is-on-by-default-for-each-proved-pair.md), where unset is on only for the pairs proved.) (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): there is no off switch; every session in a terminal is composed.)

Item 2 is not met yet. The pipe's frame model (`verify/formal/pipe/`) is checked in CI at narrowed bounds only: its full bounds have no verdict on the corrected model, and each, cut to finish by leaving out the wheel, and in Two and Early a resize (Two also Esc), passes. Its liveness properties hold in five small configs, outside CI, `HoldEnds` for a view back at the screen's end (ADR-026, F4), and each of their broken variants breaks. The switch stays off until the full bounds have a verdict. (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): there is no switch, and the full bounds' verdict is a release test.)

The card that shows at a block's first row (`TILES_COMPOSE_EARLY`) has a gate of its own: 0 predictions that differ at the last row over that harness's recordings, and a live run.

## Consequences

- A fault of Tiles' is a display fault for the whole session. It is answered by the caught panics, the hand-over and the guard.
- The person's keys go through the same loop as the frames. A large write goes out 8 KB at a time with the keys taken between two pieces, so a terminal that takes 2 MB a second holds a key for a few milliseconds; a terminal that takes no bytes holds the keys for as long as it does. While a settle holds lines, or a hold stands over text the harness drew under its block, and in the frame that shows them, a key waits for the end of the write in progress, a card's picture included, and for the frame that shows them: while that frame is kept back for the pictures it replaces, a tick at most, and while the harness's update holds a screen of another size, which no frame draws, a second at most.
- The hand-over lets the harness's bytes through again. 8,000 random sessions found none that forces it, which is not a proof.
- A harness can no longer send an escape sequence, load a file through the terminal, or delete or replace a picture. It can still write the clipboard, up to 100,000 bytes.
- `vt100` holds no link, strikethrough or underline style, so each of those waits for another memory terminal behind the same trait.
- A person's own text that begins with `[tile:` and six of a card id's digits loses the cells of it that fit a token's shape, as a token's text would.
- A recording of a session (`TILES_COMPOSE_RECORD`) holds everything shown and typed, passwords included. It is written only when asked for, to a new file only its owner can read.
