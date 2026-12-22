# donut form

`tiles render` draws an intent with `"form": "donut"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/donut.json` ("EC2 is two thirds of the December AWS bill"), a month's cloud bill by service, with fields `x` = `service`, `y` = `spend`, unit `usd`, highlight `EC2` and a neutral tone.

## Sub-features

- `donut-light` draws the fixture in the light theme.
- `donut-dark` draws it in the dark theme with the same geometry.
- `donut-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `donut-frames` writes the entrance ending on the settled card.
- `donut-six` refuses a sixth part with the fix to group the rest as Other.
- `donut-one` refuses a single part.

## How a user gets there

- Run `tiles render <intent.json> -o <out.png>` with an intent whose `form` is `donut`.
- Cards are drawn in Obsidian unless `--theme light` or `--theme dark` (or a theme saved with `tiles theme`) picks another; add `--frames <dir>` for the entrance.
- Run `tiles forms` to read the roles this form takes.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Light card.** Run `verify/cli/scripts/drive.sh <run> donut-light render crates/tiles-engine/tests/intents/donut.json -o '$OUT/card.png' --theme light`. Exit 0; the transcript names `donut form, light theme, 1280x` and the PNG is 1280 px wide.
- **What the card shows.** Open `card.png`. A ring sits on the left with `$10,160` and `Total` in its hole. Its parts run clockwise from twelve o'clock, largest first, each split from the next by a thin seam of card colour: EC2, about two thirds of the ring, in the accent, then RDS, S3, CloudFront and Lambda in greys, each a different grey, loudest first. Beside the ring a list of five rows, in the same order, separated by hairlines: a square swatch in the part's colour, its name, its amount (`$6,900`, `$1,950`, `$800`, `$350`, `$160`) and its share (`68%`, `19%`, `8%`, `3%`, `2%`). The `EC2` row's name and share are in heavier ink; the rest are muted.
- **Dark card.** Run the same with name `donut-dark` and `--theme dark`. The card is near-black with light text, and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `donut-obsidian` and `--theme obsidian`. The transcript names `donut form, obsidian theme`; the card is graphite with light text, EC2's part is the accent and the PNG has the same pixel size as the light one.
- **Entrance.** Run the light command with name `donut-frames` and `--frames '$OUT/frames' --timings`. Frame 00 is fully transparent and the last frame matches `card.png`.
- **Six parts.** Render `crates/tiles-engine/tests/intents/worst-case/donut-six-parts.json` with name `donut-six`. Exit 1 and the refusal reads `data.rows: 6 parts is more than donut draws (5); keep the 4 largest and group the rest as Other`.
- **One part.** Render `crates/tiles-engine/tests/intents/worst-case/donut-one-row.json` with name `donut-one`. Exit 1 and the refusal says `donut needs at least two parts` and suggests `big-number` for one value.

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/` are scale 1; the CLI draws scale 2 by default, so compare against the description above, not against a golden by size.
- With no highlight the parts take the categorical colours in order instead of the accent and greys.
- A part under 1% still shows as a sliver and its share reads `<1%`; a part of zero has its row but no arc. The worst case `crates/tiles-engine/tests/intents/worst-case/donut-worst.json` shows both.
- A changed fixture intent changes the expected end state; update this file in the same change.
