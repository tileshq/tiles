# ADR-179: A card is copied or saved as its PNG, by `tiles copy` and `tiles save` or by its own two buttons

- Status: Accepted (the owner's request of 22 December 2026)
- Date: 2026-12-22
- Decision: `tiles copy <id>` puts a card's cached PNG on the system clipboard and `tiles save <id>` writes it to Downloads as `<title>-<id>.png`; both refuse inside a `tiles run` session, where a card that takes the pointer carries a copy and a save button that run the same code; no right-click menu

## Context

The owner asked for a way to take a card out of the terminal: "a small download button which downloads the tile as a .png or a copy to clipboard button that puts the image on their clipboard". His update chose both and ruled out a right click: "no right click, the best option is just a copy to clipboard button and download button. lets have both and test it out", after which he keeps one, from how each feels on his work MacBook.

A card's PNG already sits in the cache as the terminal drew it ([ADR-021](ADR-021-obsidian-default-and-theme-switch.md)): RGBA on a transparent canvas, at the card's drawn scale and in its theme, beside its entrance frames. Only [ADR-173](ADR-173-the-wrapper-reads-pointer-reports-for-a-hover-readout-and-legend-toggle.md)'s pointer route takes a click on a card: Codex and OpenCode in kitty or Ghostty, with no multiplexer. Everywhere else a card is a still picture.

Inside `tiles run` the person and the model share the harness's shell: every shell in the session has `TILES_RUN`, the model's included, so no command can tell who ran it. `tiles run` keeps the model's own tools out of the card cache ([ADR-028](ADR-028-keep-the-model-out-of-the-cache.md)), and [ADR-027](ADR-027-omni-rows-stay-in-memory.md) keeps a model's `tiles open` from showing anything on the person's desktop.

## Decision

- **Two commands.** `tiles copy <id>` and `tiles save <id>` take one card id, as `tiles open` does, and find the card with `card::shown` in the theme it was drawn in, so the picture is the cached PNG itself, byte for byte, never an entrance frame and never drawn again in another theme.
- **Copy puts a PNG on the system clipboard.** On macOS the system's `osascript` puts it on the general pasteboard as `public.png` through `NSPasteboard`; the path goes as an argument, never into the script. Elsewhere `wl-copy --type image/png` takes it where a Wayland display is set, else `xclip -selection clipboard -t image/png` where an X display is; with neither tool, or no display, copy prints one line naming what to install and `tiles save`. Never OSC 52, which carries text only. A tool still running after 5 s is stopped by its own pid. Tiles builds only for Unix, so there is no Windows clipboard.
- **Save never writes over a file.** The file goes to `~/Downloads` (off macOS the folder `XDG_DOWNLOAD_DIR` names, in the environment or `user-dirs.dirs`, else `~/Downloads`), made when missing, named for the title lower-cased with every run of other characters one `-`, at most 60 characters, then `-<id>.png`; a name already taken gets `-2`, then `-3`. The command prints the full path.
- **Over ssh** each says so in a second line: the clipboard, or the file, is on the computer Tiles runs on.
- **Both refuse inside a `tiles run` session.** With `TILES_RUN` or `TILES_DRAW` set they change nothing and say to run them in a terminal tab of one's own, so a model can neither replace the person's clipboard nor put a card's picture outside the cache it is kept out of. The card's buttons are the way inside a session.
- **Where they are named.** `tiles --help` lists both under Cards, and each has its own help. The line of a chart result that says where else to see the card (opening and closing, [ADR-121](ADR-121-a-chart-result-opens-and-ends-with-lines-for-the-person.md)) goes on: "in a terminal tab of your own, `tiles copy <id>` copies it and `tiles save <id>` saves it to Downloads."
- **No right-click menu**, on a card or anywhere else, and nothing to configure.

## Consequences

- Inside a session where cards take no click, the person copies or saves a card from another terminal tab, which the result's line says.
- A saved file is the person's: readable as any file in Downloads, and outside `tiles cache clear`.
- Whether Slack, Notes and Preview paste the pasteboard's PNG is shown only on a Mac; the macOS test puts it on a pasteboard of the test's own and reads it back as `public.png`.
- Tests: `crates/tiles-cli/src/picture/tests.rs` (the id, the cached PNG in its own theme, file names, never writing over a file, the Downloads folder, the clipboard through a stand-in, the tool chosen off macOS, a tool that fails or hangs, the session refusal, and on macOS the pasteboard); `crates/tiles-cli/tests/picture.rs` (the commands end to end, with a stand-in `wl-copy` off macOS); `theme_and_open_parse` and `the_list_of_commands_reads_as_pinned` in `crates/tiles-cli/src/tests.rs`; the result's line in `crates/tiles-mcp/src/card/tests.rs` and `fixtures/claude/results.json`.
- Related: [ADR-023](ADR-023-open-in-a-window.md), [ADR-027](ADR-027-omni-rows-stay-in-memory.md), [ADR-028](ADR-028-keep-the-model-out-of-the-cache.md), [ADR-121](ADR-121-a-chart-result-opens-and-ends-with-lines-for-the-person.md), [ADR-173](ADR-173-the-wrapper-reads-pointer-reports-for-a-hover-readout-and-legend-toggle.md).
