# Copy or save a card

`tiles copy <id>` puts a saved card's PNG on the system clipboard and `tiles save <id>` writes it to the Downloads folder as `<title>-<id>.png`, never over a file already there (ADR-179). Both refuse inside a `tiles run` session.

## Sub-features

- `copy-pasteboard` on macOS puts the cached PNG on the general pasteboard as `public.png`, so it pastes as a picture.
- `copy-linux` hands the PNG to `wl-copy --type image/png` on Wayland or `xclip -t image/png` on X11, and with neither names what to install.
- `save-downloads` writes `~/Downloads/<title>-<id>.png`, then `-2`, `-3`, and prints the full path.
- `copy-save-session` refuses both inside `tiles run` (`TILES_RUN` or `TILES_DRAW` set), changing nothing.
- `copy-save-result-line` names both commands with the card's id in the chart result's line on where else to see the card.

## How a user gets there

- Ask for a chart in a harness, then in a terminal tab of your own type `tiles copy <id>` or `tiles save <id>` with the id from the result.

## Steps

Preconditions:

- A card in the cache: run `tiles card crates/tiles-engine/tests/intents/column.json` with `TILES_CACHE_DIR='$OUT/cache'` and take its `card` id.

- **Save.** Run `TILES_CACHE_DIR='$OUT/cache' tiles save <id>`. It prints `Saved card <id> to <path>` with `<path>` in `~/Downloads`; the file's bytes are the cache's `<id>.png`. Run it again: the path ends in `-2.png` and the first file is unchanged.
- **Copy, macOS.** Run `TILES_CACHE_DIR='$OUT/cache' tiles copy <id>`. It prints `Copied card <id>'s picture to the clipboard.` `osascript -l JavaScript -e "ObjC.import('AppKit'); \$.NSPasteboard.generalPasteboard.dataForType('public.png').length"` prints the PNG's size in bytes. Paste into Notes, Slack and Preview (File > New from Clipboard): each shows the card.
- **Copy, Linux.** On Wayland with `wl-clipboard`, `tiles copy <id>`, then `wl-paste --type image/png | cmp - '$OUT/cache/cards/<id>.png'` prints nothing. Without either tool the command exits 1 with one line naming `wl-copy` or `xclip` and `tiles save`.
- **Session.** `TILES_RUN=1 tiles copy <id>` exits 1 with `tiles copy does nothing inside a tiles run session`, and the clipboard keeps what it held.
- **Unit tests.** `cargo test -p tiles-cli picture` runs every check above but the paste itself, with a stand-in clipboard and temporary folders.

## Gotchas

- The tests never touch the real clipboard or Downloads; on macOS the pasteboard test uses a pasteboard of its own.
- Over ssh the clipboard and the file are the remote computer's; the command says so.
