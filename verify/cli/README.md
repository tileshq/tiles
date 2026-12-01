# Checking the tiles command by hand

The tests cover the engine and the bytes. These pages cover what a person sees: one page per chart form and per surface in [features](features/README.md), each with the commands to run and what must be on screen. Run the pages of the features a change touches.

## Build

```sh
cargo build --release -p tiles-cli
verify/cli/scripts/doctor.sh
```

`doctor.sh` only reads. It fails when the binary is missing or older than its sources, or when tmux is not installed, and it prints which design the binary carries. The form, render and theme pages describe the official release. A build from source draws the plain theme, and [that page](features/plain-theme.md) covers it ([ADR-037](../../docs/adr/ADR-037-plain-theme-for-builds-from-source.md)).

## Run a command

```sh
verify/cli/scripts/drive.sh <run> <name> <tiles args...>
verify/cli/scripts/drive.sh r1 column-dark render crates/tiles-engine/tests/intents/column.json -o '$OUT/card.png' --theme dark --frames '$OUT/frames' --timings
```

Pick a run name you have not used, such as `$(date +%H%M%S)`. The script types the command into its own tmux session, `tiles-verify-<run>-<name>`, saves what happened to `target/verify/<run>/<name>/` and closes that session. `$OUT`, in single quotes, stands for that folder. `--env NAME=value` before the arguments sets a variable for that command.

The folder holds `command.txt`, `transcript.txt`, `exit-code.txt`, `files.txt` and any card and frames. Open the card and compare it with the page. An exit code of 0 says nothing about the picture. For an error, the proof is the one-line message, a non-zero exit code and no output file.

## Other scripts

- `drive-mcp.sh <run> <name> <intent.json> [VAR=value ...]` sends a coding tool's first three requests to `tiles mcp` and keeps the replies and the cards.
- `drive-kitty.sh <run> <name> <kitty|warp>` and `drive-kitty-stream.sh` need macOS and `TILES_KITTY` set to a kitty binary. They open a kitty window of their own, keep its picture, and close only that window.
- `cargo test -p tiles-cli --test pty` drives every route byte for byte through a pseudo-terminal.

## What tmux does not prove

tmux stands in for Warp, Terminal.app, herdr and the coding tools. It proves the bytes Tiles writes and the files it makes. It does not prove how a terminal shows them. Pixels are checked in kitty with `drive-kitty.sh`, and Warp by hand on a laptop ([laptop-check.md](../../docs/laptop-check.md)).

If a run was interrupted, close its session by its exact name: `tmux kill-session -t tiles-verify-<run>-<name>`.
