# Rows from a file

A chart may name a CSV, JSON or JSON lines file inside the working folder as `data.file {path}`, so a model that has rows on disk (a command's output it wrote to a file, an export) does not type them into the call (ADR-170). Tiles reads the file itself, under the limits inline rows have, and runs no command. The working folder is the folder Tiles was started in: the coding tool's project folder for `tiles mcp`, the shell's for `tiles render` and `tiles card`. A card drawn from a file keeps its values out of the chart result, as an Omni card does, unless `TILES_FILE_VALUES_TO_MODEL=1`.

## Sub-features

- `file-csv` reads a CSV with a header line: a plain decimal number is a number, an empty cell is null, any other cell is text; a quoted cell may hold commas and doubled quotes, and a line break inside a cell is refused like any control character; a UTF-8 byte order mark is dropped.
- `file-json` reads a `.json` file holding one array of row objects, and a `.jsonl` file with one row object a line.
- `file-limits` refuses a file over 2,097,152 bytes, over 10,000 rows or 16 columns, a text cell over 1,000 characters, and bytes that are not UTF-8.
- `file-refusals` refuses, in one line naming `data.file.path` and the fix and never the path or the folder: a path outside the working folder, a symlink that leads out of it, a part whose name starts with a dot, any path while the working folder is the home folder, a folder that holds it, or `/`, any path while `HOME` is unset, empty or names no folder, a symlink loop, a folder, a named pipe, a device, a socket, a missing file and any extension but `.csv`, `.json` and `.jsonl`, on the path named or on the file a symlink in the folder leads to.
- `file-hostile` refuses a control or escape character in a cell or a column name, drops a format character (a bidi override) from a cell as from any fetched row, and refuses one in a column name; no refusal carries a cell's value.
- `file-values` leaves a file card's values out of the chart result unless `TILES_FILE_VALUES_TO_MODEL=1`.
- `file-path-as-text` reads text under `data.file`, `"data": {"file": "out/latency.csv"}`, as `data.file.path`, with the note `Tiles read the text under data.file as data.file.path; send the path under data.file.path.` in the result; every refusal and limit above is the same for it, and any other value that is no object is refused by its kind, such as `data.file: is a list, but data.file is an object; ...` (ADR-207).

## How a user gets there

- The model writes rows to a file in the project (`out/latency.csv`) and calls the chart tool with `"data": {"file": {"path": "out/latency.csv"}}`.
- By hand: `tiles render chart.json -o card.png` or `tiles card chart.json`, run from the folder that holds the file.

## Steps

Preconditions:

- `scripts/doctor.sh` passes. Run each step from a scratch folder outside the repository, with the `tiles` binary on the path.

- **CSV draws.** Write 24 five-minute windows as `out/latency.csv` with the header `window,p50,p95,p99`, and a chart `{"v":1,"form":"multi-line","title":"p95 latency spiked at 10:40","claim":{"kind":"change","tone":"bad"},"fields":{"x":"window","y":["p50","p95","p99"]},"highlight":["p95"],"data":{"file":{"path":"out/latency.csv"}}}`. `tiles render chart.json -o card.png` exits 0 and the card draws three lines, p95 in the accent.
- **JSON lines draws.** Write `{"service":"api","requests":8231}` and four more services one a line as `requests.jsonl`, and a `bar` chart naming it. It exits 0 and the card draws five bars, `api` in the accent.
- **Values stay here.** `tiles card` on the bar chart prints a `text` holding `The rows came from a local file, so the values on the card stay on this machine` and no request count; with `TILES_FILE_VALUES_TO_MODEL=1` it lists the values.
- **Path as text.** Change the bar chart's `data` to `{"file": "requests.jsonl"}`. `tiles render` writes the same PNG, byte for byte, and `tiles card` prints the same `text` with the note for a path read from text; with `{"file": "../latency.csv"}` from a subfolder it prints the line of **Out of the folder**.
- **Out of the folder.** From a subfolder, name `../latency.csv`. Exit 1 and one line, `tiles: data.file.path: is outside the working folder, or a symlink leads out of it; name the file by its path relative to the working folder, or copy it into the working folder first`; no PNG is written. `../nope.csv`, which does not exist, gives the same line.
- **Symlink out.** `ln -s /etc/hosts hosts.csv` and name `hosts.csv`: the same line as out of the folder.
- **Dangling link out.** `ln -s <a folder outside> b`, then `ln -s 'b/../x.csv' a.csv`, and name `a.csv`: the same line as out of the folder, whether or not `x.csv` exists beside that outside folder.
- **Hidden.** Copy the CSV to `.cache/rows.csv` and name it: `data.file.path: has a part whose name starts with a dot`.
- **Home folder.** From your home folder, or the folder that holds it, name any file: `data.file.path: is not read while the working folder is the home folder, a folder that holds it, or the file system's root`.
- **No home.** In a project folder, run the CSV step's `tiles render` as `env -u HOME tiles render …`, then as `HOME= tiles render …`: each prints `tiles: data.file.path: is not read while the home folder is unknown: HOME is unset, empty or names no folder; set HOME to your home folder, then start the coding tool in the project's folder`, and no PNG is written.
- **Symlink loop.** `ln -s loop.csv loop.csv` and name `loop.csv`: `data.file.path: cannot be resolved to a file`, at once.
- **Named pipe.** `mkfifo rows.csv` and name it: the command returns at once with `data.file.path: is a named pipe (FIFO), not a regular file`.
- **Too big.** A CSV of 2,097,153 bytes: `data.file: is 2097153 bytes, over the 2097152 byte limit`.

## What can mislead you

- The working folder is where Tiles started, not where the chart file lies: `tiles render sub/chart.json` reads `data.file` paths from the shell's folder.
- `tiles open <id>` in another process shows a file card as it was drawn and cannot draw it in another theme, as for Omni rows: the rows were held only by the process that read them (ADR-027).
