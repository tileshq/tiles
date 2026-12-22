# Developer data: a log scale, times and sizes, ISO periods and long series

The intents in `crates/tiles-engine/tests/intents/developer/` carry the data a developer charts: training loss, latency, bundle sizes and log stamps. They drive the intent's optional `scale` key and the units `ms`, `s` and `bytes`, ISO dates and times under the plot, and a series longer than the plot is wide (ADR-164).

## Sub-features

- `dev-log-loss` draws 200 epochs of training and validation loss on a log scale.
- `dev-log-refused` refuses a log scale over a zero, and on a form that draws none.
- `dev-ms` writes a bar's milliseconds as seconds from 1,000 up.
- `dev-bytes` writes a column's bytes as MB.
- `dev-iso-times` writes a day of five-minute ISO stamps as clock times at round hours.
- `dev-iso-dates` writes six weeks of ISO dates as day and month on Mondays.
- `dev-long` draws 10,000 points in under 200 ms.

## How a user gets there

- Add `"scale": "log"` to a line, multi-line or scatter intent whose values are all above zero.
- Add `"unit": "ms"` (or `s`, `bytes`) to have every value and tick carry it, on the step that reads best.
- Give the x column as ISO dates (`2026-12-21`) or times (`2026-12-21T09:30:00Z`); Tiles writes them short.
- Run `tiles render <intent.json> -o <out.png>` as for any form.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Loss on a log scale.** Run `verify/cli/scripts/drive.sh <run> dev-log-loss render crates/tiles-engine/tests/intents/developer/multi-line-log-loss.json -o '$OUT/card.png'`. Exit 0. Open `card.png`: ticks 10, 1, 0.1 and 0.01 evenly apart on the left; x labels 1, 50, 100, 150, 200; `Epoch · loss on a log scale` under the x axis; `val` in the bad-claim red, lowest near epoch 120 and rising to about 0.19 at 200, a whole power of ten above `train`, which is muted and keeps falling; `lowest at epoch 120: 0.075` sits muted over the turn.
- **Refused log scale.** Copy the loss intent with its eighth row's `loss` set to 0 to `target/verify/<run>/zero.json`: `python3 -c 'import json,sys; v=json.load(open(sys.argv[1])); v["data"]["rows"][7]["loss"]=0; json.dump(v, open(sys.argv[2],"w"))' crates/tiles-engine/tests/intents/developer/multi-line-log-loss.json target/verify/<run>/zero.json`, then run drive.sh with name `dev-log-refused` and `render target/verify/<run>/zero.json -o '$OUT/card.png'`. Exit non-zero; one line reads `scale: a log scale has no place for zero or below, which column "loss" holds in row 7; drop scale to draw an even axis, or leave out the rows at zero or below`, with no row value; no `card.png`. The bar intent `bar-ms.json` with `"scale": "log"` added is refused with `scale: form bar draws no log scale; drop scale, or use line, multi-line or scatter`.
- **Milliseconds.** Run drive.sh with name `dev-ms` and `render crates/tiles-engine/tests/intents/developer/bar-ms.json -o '$OUT/card.png'`. Exit 0 and the transcript holds no note. Bars read 2.38 s, 0.64 s, 0.41 s, 0.22 s and 95 ms; checkout is red.
- **Bytes.** Run the same with name `dev-bytes` and `column-bytes.json`. Columns read 0.61 MB, 0.75 MB, 1.10 MB, 1.12 MB and 1.84 MB; v0.4 is red.
- **ISO times.** Run the same with name `dev-iso-times` and `line-iso-times.json`. The x axis reads 00:00, 06:00, 12:00, 18:00 and the last stamp 23:55, never a raw stamp; ticks read 100 ms to 500 ms; the peak at 14:05 carries a red point.
- **ISO dates.** Run the same with name `dev-iso-dates` and `line-iso-dates.json`. The x axis reads 16 Nov, 23 Nov, 30 Nov, 7 Dec, 14 Dec and 21 Dec, each a Monday.
- **A long series.** Write 10,000 rows: `python3 -c 'import json,math,sys; rows=[{"step":i,"ms":round(100+20*math.sin(i/300)+i%7,1)} for i in range(1,10001)]; json.dump({"v":1,"form":"line","title":"Latency held near 100 ms over 10,000 steps","claim":{"kind":"trend","tone":"neutral"},"fields":{"x":"step","y":"ms"},"unit":"ms","data":{"rows":rows}}, open(sys.argv[1],"w"))' target/verify/<run>/long.json`, then run drive.sh with name `dev-long`, `--timings` and `render target/verify/<run>/long.json -o '$OUT/card.png'`. Exit 0, the render step under 200 ms; the line keeps its waves and the x axis reads a few round numbers (2000, 4000 and so on).

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/developer/` are the plain theme at scale 1; compare against the description above.
- A value of zero is refused on a log scale even where it is a real reading: the fix is to drop `scale` or the row, never to nudge the value.
- `MB`, `KB`, `min` and `B` are not units: the values draw with no unit and a note lists the units Tiles writes.
- A changed fixture intent changes the expected end state; update this file in the same change.
