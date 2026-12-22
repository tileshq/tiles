# ADR-170: A chart may read its rows from a CSV or JSON file in the working folder, whose values stay local as Omni's do

- Status: Accepted (the owner's plan for v0.4.0, 22 December 2026); adds a fourth source to [ADR-003](ADR-003-chart-intent.md)'s `data` beside [ADR-008](ADR-008-data-sources.md)'s Omni and [ADR-031](ADR-031-warehouse-sources.md)'s warehouse, and extends [ADR-013](ADR-013-data-stays-local.md)'s rule on fetched values to it
- Date: 2026-12-22
- Decision: `data.file {path}` names a `.csv`, `.json` or `.jsonl` file inside the folder Tiles was started in; Tiles reads it itself, refusing a path out of the folder, a symlink out of it, anything but a regular file and a file over 2 MB, holds its rows to the limits inline rows have, keeps its values out of the chart result unless `TILES_FILE_VALUES_TO_MODEL=1`, and runs no command

## Context

A developer's chart often starts as a command's output: 288 five-minute windows of p50, p95 and p99 latency is 864 rows. Today the model types every one into the chart call, which is slow, costs tokens, and sends every value to the model provider twice, once in the call and once in the result. The plan for 1 January (item 12) and the owner's call on 22 December: let a chart name a CSV or JSON file inside the working folder, with values kept local as Omni rows are, and never run a command.

A file path is a new input from the model, and a model can be steered by text it read. The risks are a path that reads outside the project (`../../.ssh`, an absolute path, a symlink planted in the project), a special file that blocks or has side effects when opened (a FIFO, a device), a file large enough to hold the server up, text that drives the terminal, and values that reach the provider.

## Decision

- **The source.** `data` takes `{"file": {"path": "out/latency.csv"}}` beside `rows`, `omni` and `warehouse`, exactly one of them. The extension says the format, case ignored: `.csv` (RFC 4180 with a header line), `.json` (one array of row objects) or `.jsonl` (one row object a line). Any other extension is refused, on the path named and on the file it resolves to, so a `.env`, a key or a log is never read as rows, even through a symlink named `rows.csv`.
- **The working folder.** It is the current directory of the `tiles` process: the coding tool's project folder for `tiles mcp`, the shell's for `tiles render` and `tiles card`. A path is relative to it, or absolute within it.
- **Inside the folder.** Tiles resolves the folder and the path with every symlink followed, and refuses a path that resolves outside the folder: `..`, an absolute path elsewhere, a symlink or a symlinked folder that leads out. A symlink that stays inside is followed.
- **No race.** Tiles then opens the resolved path from the folder one component at a time (`openat` with `O_NOFOLLOW`), so a component swapped for a symlink after the check is refused ("changed while Tiles opened it"), never followed. It looks at the last component with `fstatat(AT_SYMLINK_NOFOLLOW)`, which opens nothing, and refuses a folder, a FIFO, a device, a socket or a symlink there before any open; it opens a regular file `O_NONBLOCK | O_NOCTTY` and checks with `fstat` that the file it opened is the regular file it looked at (same device and inode).
- **Size and limits.** A file over 2,097,152 bytes (the call's own payload limit, `MAX_PAYLOAD_BYTES`) is refused by its size before it is read, and the read stops one byte past the limit if the file grew. The rows are held to inline rows' limits: 10,000 rows, 16 columns, 1,000 characters a text cell, 200 a column name, finite numbers within 1e15.
- **Encoding.** The bytes must be UTF-8; a byte order mark is dropped. A CSV cell is a number when it is a plain decimal (sign, digits, fraction, exponent; not `007`, `1,000`, `NaN` or `0x1F`), null when empty, else text. Text is checked as fetched rows are ([ADR-009](ADR-009-security-baseline.md)): a control or escape character is refused, a format character such as a bidi override is dropped from a cell, and a column name holding either is refused.
- **What reaches the model.** A file's rows are fetched rows: the chart result says "The rows came from a local file, so the values on the card stay on this machine", lists them only with `TILES_FILE_VALUES_TO_MODEL=1`, and the call saved in the cache holds the path, not the rows ([ADR-027](ADR-027-omni-rows-stay-in-memory.md)). Refusals name the key (`data.file.path`, `data.file line 12`, `data.file[3].p95`) and the fix, never the path, the folder or a value; column names reach the model in refusals and notes, as Omni field names do.
- **No command.** Tiles never runs a command for a file source. The schema says so: a model that wants a command's output writes it to a file first.
- `tiles_chart` keeps its read-only hint without Omni: it reads files only inside the project folder, which the coding tools' own file readers reach without asking.

## Consequences

- A latency chart of 864 rows is one short call; its values reach the provider only if the user opts in.
- A file card drawn again in another theme by another process shows as drawn, as an Omni card does; `tiles pane <id>` reads the file again from its own working folder.
- A hard link inside the folder to a file outside it is read, since a hard link is the file itself; making one takes a shell, which can read the file anyway.
- Tiles reads the file once, at the call; a file that changes after it is drawn changes nothing on the card.
- Tests: `crates/tiles-intent/src/source/file/tests.rs` (the readers, every limit, the hostile corpus as a cell, a header, a JSON value and a JSON key), `crates/tiles-cli/src/file_rows/tests.rs` (every refusal of the path, the swapped-component race) and `crates/tiles-cli/tests/file_rows.rs` (a CSV and a JSON lines chart draw, the values opt-in, a FIFO returns at once). The fuzz target `file_rows` runs the reader over arbitrary bytes in each format. [verify/cli/features/file-rows.md](../../verify/cli/features/file-rows.md) is the page to check by hand.
