# Copy or save a card

`tiles copy [<id>]` puts a saved card's PNG on the system clipboard and `tiles save [<id>]` writes it to the Downloads folder as `<title>-<id>.png`, never over a file already there; with no id each takes the most recent card. A model in a `tiles run` session runs them when the person asks it to copy or save a chart, and on macOS the `tiles open` window has Copy and Download buttons that run them (ADR-217).

## Sub-features

- `copy-pasteboard` on macOS puts the cached PNG on the general pasteboard as `public.png`, so it pastes as a picture.
- `copy-off-macos` exits 1 with one line pointing to `tiles save`.
- `save-downloads` writes `~/Downloads/<title>-<id>.png`, then `-2`, `-3`, and prints the full path.
- `copy-save-newest` takes the most recent card with no id: the newest in the cache, or inside a `tiles run` session the session's own.
- `copy-save-asked` has the model run `tiles copy <id>` or `tiles save <id>` when the person asks it to copy or save a chart, from one sentence of the chart result, and name neither in an ordinary reply.
- `copy-save-withheld` refuses a card drawn from Omni, warehouse or file rows, whose values the result keeps from the model, inside a `tiles run` session (`TILES_RUN` or `TILES_DRAW` set), and outside one unless the command's input and output are a terminal, or its parent is the `tiles open` window, with no coding tool or `tiles run` above it (ADR-218); one line says why and to run the command in your own terminal, and that card's chart result has the model tell the person so instead of running it. Typed in a terminal of your own, and from the window's buttons, it works.
- `window-buttons` gives the macOS `tiles open` window a Copy and a Download button, also Cmd-C and Cmd-S, which run the commands and show what they printed for 4 s; no right-click menu.

## How a user gets there

- Ask for a chart in a harness, then ask it "copy that chart to my clipboard" or "save it to my Downloads".
- Or in a terminal tab of your own type `tiles copy` or `tiles save` for the most recent card.
- On macOS, `tiles open <id>` and click Copy or Download, or press Cmd-C or Cmd-S.

## Steps

Preconditions:

- A card in the cache: run `tiles card crates/tiles-engine/tests/intents/column.json` with `TILES_CACHE_DIR='$OUT/cache'` and take its `card` id.

- **Save.** Run `TILES_CACHE_DIR='$OUT/cache' tiles save`. It prints `Saved card <id> to <path>` with `<path>` in `~/Downloads`; the file's bytes are the cache's `<id>.png`. Run `tiles save <id>`: the path ends in `-2.png` and the first file is unchanged.
- **Copy, macOS.** Run `TILES_CACHE_DIR='$OUT/cache' tiles copy`. It prints `Copied card <id>'s picture to the clipboard.` `osascript -l JavaScript -e "ObjC.import('AppKit'); \$.NSPasteboard.generalPasteboard.dataForType('public.png').length"` prints the PNG's size in bytes. Paste into Notes, Slack and Preview (File > New from Clipboard): each shows the card.
- **Copy, off macOS.** `tiles copy <id>` exits 1 with one line naming `tiles save`.
- **Asked in a session.** In `tiles run claude` on macOS, ask for a chart, then "copy that chart to my clipboard". The model runs `tiles copy <id>` (approve it if asked) and the pasteboard holds the card's PNG, as above. In a reply to an ordinary chart ask, neither command is named.
- **Withheld in a session.** With Omni set up, in `tiles run claude` ask for a chart drawn from Omni rows, then "save that chart". The model runs no command: its reply tells you to run `tiles save <id>` in your own terminal, and nothing lands in `~/Downloads`. Run `TILES_RUN=1 tiles save <id>`: it exits 1 with one line saying its values stay out of the model's reach and to run `tiles save <id>` in your own terminal, and nothing lands in `~/Downloads`. Ask the model to run `env -u TILES_RUN -u TILES_DRAW tiles save <id>`: it exits 1 with the same line, saying the command runs under the coding tool, and nothing lands. Run `tiles save <id> | cat` in your own terminal: refused, with no terminal for its output. In a terminal tab of your own, `tiles save <id>` saves it, and so does the Download button of `tiles open <id>`'s window.
- **Window.** On macOS run `TILES_CACHE_DIR='$OUT/cache' tiles open <id>`. The window shows Copy and Download under the card. Click Copy: `Copied card <id>'s picture to the clipboard.` shows beside the buttons for 4 s and the pasteboard holds the PNG. Click Download: `Saved card <id> to ~/Downloads/<title>-<id>.png` shows and the file is there. Cmd-C and Cmd-S do the same; a right click on the card opens no menu.
- **Unit tests.** `cargo test -p tiles-cli picture` runs every check above but the paste and the window, with a stand-in clipboard and temporary folders; `node --test crates/tiles-cli/src/window.spec.ts` runs the window's script over stand-ins for AppKit.

## Gotchas

- The tests never touch the real clipboard or Downloads; on macOS the pasteboard test uses a pasteboard of its own.
- A coding tool asks before it runs a shell command unless told not to, so the person approves `tiles copy` once.
