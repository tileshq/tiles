# ADR-153: Fuzz targets cover the rows a source sends back, what a release says of itself, and the person's input to the wrapper

- Status: Accepted; amends [ADR-024](ADR-024-security-baseline-in-ci.md), whose fuzz targets it extends and whose rule for files a target compiles through `#[path]` it applies to two more files; amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter, `wrap/paint.rs`, `wrap/escape.rs` and the `terminal_stream` target were removed with the older path in pull request 271, and `compose_stream` fuzzes the harness's output through the composed screen
- Date: 2026-12-14
- Decision: Three fuzz targets join CI's `fuzz` job: `warehouse_rows` (fetched rows and the topic, field, column and dbt model names), `update_release` (latest-release metadata, version text, an archive's file name and `SHA256SUMS`, from `crates/tiles-cli/src/update/release.rs`) and `wrap_input` (the person's keys and the terminal's answers through `crates/tiles-cli/src/wrap/compose/input.rs`), each compiled from the shipped source

## Context

ADR-024 promised a fuzz target for every parser of untrusted input. Listing the targets against the inputs that reach Tiles from outside left three without one:

| Input | Where it is read | Target before |
|---|---|---|
| The harness's output, escape sequences and all | `wrap/paint.rs`, `wrap/escape.rs`, `tiles_term::compose` | `terminal_stream`, `compose_stream` |
| The terminal's answers to Tiles' probe | `tiles_term::detect::Replies` | `terminal_replies` |
| What the terminal sends `tiles pane` | `tiles_term::input::Parser` | `pane_input` |
| Chart intents, inline rows among them | `tiles_intent::parse_request` | `intent` |
| Placeholder blocks on a screen row | `tiles_term::block` | `block` |
| A warehouse query's SQL and its `{{ ref(...) }}` | `WarehouseSource::validate`, `render` | `warehouse_source` |
| A file source's bytes, CSV, JSON or JSON lines | `tiles_intent::source::read_rows` | `file_rows` |
| Rows an Omni or warehouse query sends back, with the columns asked for; topic and field names | `Table::from_json_rows`, `check_topic_name`, `check_field_name`, `OmniSource::validate` | none (the `intent` target reaches inline rows only, keyed by their first row) |
| The latest-release metadata from the network, a version as typed, the name of an archive downloaded by hand, `SHA256SUMS` | `tiles update` and its daily check | none |
| Keys and late answers the terminal sends the wrapper on the invisible screen, and what was typed while Tiles waited for its answers | `wrap/compose/input.rs` (`Input::take`, `typed`) | none |

An update archive's bytes reach no parser of Tiles': `tiles update` hashes them, and only an archive whose sum matches a `SHA256SUMS` signed by the release key goes to `tar`. The text read before that check is what an attacker controls, so that is what is fuzzed.

## Decision

- `warehouse_rows` reads a JSON object: `rows` (with `columns` when present) through `Table::from_json_rows`, `names` through the topic and field checks, `omni` through `OmniSource::validate`, `sql` through `WarehouseSource::references`. A table holds at most `MAX_ROWS` rows and `MAX_COLUMNS` columns, every row has every column, each column one kind, numbers are finite, and no name or text holds a character a terminal acts on (a joiner between two emoji is kept, as `first_refused` allows); a name that passes its check is ASCII within `MAX_NAME_CHARS`; a dbt model name is letters, digits, `_`, `-` and `.`; a refusal's text is safe to print.
- `update_release` compiles `crates/tiles-cli/src/update/release.rs`, which now holds `Version`, `latest_from_metadata`, `archive_name`, `archive_version` and `expected_sum`, moved out of `update.rs` unchanged. A version read from any text prints back as itself; an archive name read as a version is the name that version gives; a sum found is on a line naming the archive, and a second, different sum for that archive is refused; a refusal's text is safe to print.
- `wrap_input` compiles `crates/tiles-cli/src/wrap/compose/input.rs` with a stand-in for the one function it reaches in the binary crate, `crate::wrap::winsize_cell_px`. `typed` only ever drops whole sequences, keeps text with no Esc as it is, and gives back exactly the keys typed between whole answers. `Input::take` gives the agent the same bytes from one read as from the same bytes in two, when the first read is at most 64 bytes (the most a cut key or report is held; a cut answer string is held to 256), does not end in Esc, `Esc [` or Alt with `]`, `P`, `_` or `^` (the key itself at a read's end), has no such Alt followed by a byte no answer has and no BEL or ST (Alt with its letter, where one read may run on to a later BEL or ST), and changes nothing the input reads of the screen. A string answer the first read cuts in its text is held, as a cut CSI is.
- ADR-024's rule for `wrap/paint.rs` and `escape.rs` holds for both new files: `update/release.rs` may reach only `std` and `serde_json`, and `wrap/compose/input.rs` only `std`, `tiles_term` and `crate::wrap::winsize_cell_px`. A build of the fuzz workspace (`cd fuzz && cargo build --release --bins`) is what catches a reach past them.

## Consequences

- CI's `fuzz` matrix runs eleven targets, each its own job for 60 seconds, as ADR-064 set; `scripts/test_policy_scripts.py` already fails when a target has no job.
- Moving the release parsers into `update/release.rs` changes no behaviour; `update.rs` re-exports `Version` and `latest_from_metadata`, so no caller changed.
- A crash any of the three finds fails the pull request that exposes it, as ADR-024 says, and its input joins `fuzz/corpus/<target>/` with the fix.
