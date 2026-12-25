# Fuzz targets

One libFuzzer target per parser of untrusted input ([ADR-024](../docs/adr/ADR-024-security-baseline-in-ci.md)): `terminal_stream` (the wrapper's painter, compiled from `crates/tiles-cli/src/wrap/`), `compose_stream` (the same kind of input through the invisible screen's whole pipe, `tiles_term::compose`; its first byte picks the picture protocol), `terminal_replies`, `intent`, `dashboard_doc` (a saved dashboard's bytes through `tiles_intent::document::Document::read`, the strict reader behind `tiles pane <file>`, and the same bytes as a chart call through `Document::from_call`, the writer behind `--save`: what the reader takes writes back as itself, and what the writer makes the reader takes; [ADR-198](../docs/adr/ADR-198-a-dashboard-is-saved-as-a-strict-file-of-intents-and-queries.md)), `block` and `warehouse_source` (a warehouse source's SQL with its `{{ ref(...) }}` model references, through `crates/tiles-intent`'s reader and renderer; its first byte picks the target), `file_rows` (a file source's bytes through `tiles_intent::source::read_rows`, the CSV, JSON and JSON lines reader behind `data.file`; its first byte picks the format), `pane_input` (what the terminal sends `tiles pane`, through `tiles_term::input::Parser`; its first byte picks where the input is split in two, and the events must not change with the split), `warehouse_rows` (the rows an Omni or warehouse query sends back, through `Table::from_json_rows`, and the topic, field and dbt model names), `update_release` (what a release says of itself before `tiles update` trusts it: the latest-release metadata, a version, an archive's file name and `SHA256SUMS`, compiled from `crates/tiles-cli/src/update/release.rs`) and `wrap_input` (the person's keys and the terminal's late answers on their way to the agent, compiled from `crates/tiles-cli/src/wrap/compose/input.rs`; its first byte picks the modes the agent set and its second where the input is split in two) ([ADR-153](../docs/adr/ADR-153-fuzz-the-fetched-rows-the-release-text-and-the-wrappers-input.md)). CI's `fuzz` job runs each target in `fuzz_targets/` for 60 seconds from the seed corpus in `corpus/<target>/`.

To run one locally, from the repository root, on a copy of its corpus so the committed seeds stay small:

```sh
rustup toolchain install nightly-2026-10-01 --profile minimal
cargo install cargo-fuzz --version 0.13.2 --locked
cp -R fuzz/corpus/intent /tmp/intent-corpus
cargo +nightly-2026-10-01 fuzz run intent /tmp/intent-corpus -- -max_total_time=60
```

A crash leaves its input in `fuzz/artifacts/<target>/`. Fix the bug, then add that input to `corpus/<target>/` under a name that says what it holds, so CI replays it on every run.

`terminal_stream` runs far fewer inputs a second than the others: an input that narrows the screen past a wide character makes `vt100` panic, the painter contains it (`crates/tiles-cli/src/wrap/paint.rs`), and unwinding costs about 10 ms. Those inputs are the point of the target, so they stay.
