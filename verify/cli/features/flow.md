# flow form

`tiles render` draws an intent with `"form": "flow"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/flow.json` ("212 of 310 failed CI runs passed on retry, so they are flaky and not broken"), with fields `x` = `from`, `to` = `to`, `y` = `runs`, `label` = `path`, highlight `passed on retry` and a good tone.

## Sub-features

- `flow-light` draws the fixture in the light theme.
- `flow-dark` draws it in the dark theme with the same geometry.
- `flow-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `flow-frames` writes the entrance ending on the settled card.
- `flow-small-nodes` draws the worst case, eight nodes in one stage, each label beside its own node.
- `flow-loop` refuses flows that loop back.
- `flow-skip` refuses a flow that skips a stage.

## How a user gets there

- Run `tiles render <intent.json> -o <out.png>` with an intent whose `form` is `flow`.
- Cards are drawn in Obsidian unless `--theme light` or `--theme dark` (or a theme saved with `tiles theme`) picks another; add `--frames <dir>` for the entrance.
- Run `tiles forms` to read the roles this form takes.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Light card.** Run `verify/cli/scripts/drive.sh <run> flow-light render crates/tiles-engine/tests/intents/flow.json -o '$OUT/card.png' --theme light`. Exit 0; the transcript names `flow form, light theme, 1280x` and the PNG is 1280 px wide.
- **What the card shows.** Open `card.png`. Three stages left to right: CI runs; Passed first try over Failed first try; Merged green over Stayed red. Each node is a grey bar written with its name over `1,240 · 100%`, `930 · 75%`, `310 · 25%`, `1,142 · 92%` and `98 · 8%`. The ribbons are a light grey, each as thick as its count; the ribbon from Failed first try to Merged green alone is in the accent and reads `212 passed on retry`. No label touches another.
- **Dark card.** Run the same with name `flow-dark` and `--theme dark`. The card is near-black with light text, the named ribbon carries the (lighter) accent, and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `flow-obsidian` and `--theme obsidian`. The transcript names `flow form, obsidian theme`; the card is graphite with light text and the PNG has the same pixel size as the light one.
- **Entrance.** Run the light command with name `flow-frames` and `--frames '$OUT/frames' --timings`. Frame 00 is fully transparent, the ribbons are revealed left to right, and the last frame matches `card.png`.
- **Small nodes.** Run the light command with name `flow-small-nodes` on `crates/tiles-engine/tests/intents/worst-case/flow-worst.json`. Exit 0. The middle stage holds eight nodes, one large and seven a sliver or nothing; each sliver's name and count sit level with it, in the order sent, and no two labels touch. 🦊 Fox's bar and count are red.
- **Loop.** Add a row `{"from": "Merged green", "to": "CI runs", "runs": 5, "path": "loop"}` to the fixture, name `flow-loop`. Exit 1 and `tiles: data.rows: the flows run in a loop through "Passed first try"; send flows that only run forward, from one stage to the next`.
- **Skipped stage.** Add a row `{"from": "CI runs", "to": "Merged green", "runs": 5, "path": "skip"}` to the fixture instead, name `flow-skip`. Exit 1 and `tiles: data.rows: the flow from "CI runs" to "Merged green" skips a stage; send each flow from one stage to the next, through a node between them`.

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/` are scale 1; the CLI draws scale 2 by default, so compare against the description above, not against a golden by size.
- A changed fixture intent changes the expected end state; update this file in the same change.
