# What to check, per feature

Each page says what the feature does, how a user reaches it, the steps with their exact commands and results, and what can mislead you. Build first as [the guide](../README.md) says: with design pack 3 for every page but [the plain theme](./plain-theme.md), which needs a build without it. Run the commands from the repository root. If you cannot run a step, say which one and why; another step does not stand in for it.

## Features

Surfaces:

- [Render and its errors](./cli-render.md): file and stdin input, options, refusals, hostile text.
- [List the forms](./cli-forms.md): the form list and roles.
- [The plain theme](./plain-theme.md): a build from source carries plain dark and light, dark the default, and draws every form in both.
- [Themes and /theme](./cli-theme.md): the default, `tiles theme`, the `theme` tool and prompt, earlier cards switching in kitty, `tiles open`.
- [Open in a window](./cli-open-window.md): `tiles open <id>` showing a card or dashboard in a macOS window, and the result line naming it.
- [Copy or save a card](./cli-copy-save.md): `tiles copy` and `tiles save`, the most recent card with no id, the macOS pasteboard, the Downloads file never written over, the model running them when asked, and the `tiles open` window's Copy and Download buttons.
- [The MCP server](./mcp-server.md): initialize, the tool list, text-only results with the block or without, refusals.
- [Rows from a file](./file-rows.md): `data.file` naming a CSV, JSON or JSON lines file in the working folder, its limits, every refusal, hostile text, and its values kept out of the result (ADR-170).
- [tiles run, per harness](./run-harnesses.md): Claude Code, Codex, OpenCode and Pi launched with Tiles loaded, and the line naming a harness version Tiles was not proved on.
- [Terminal routes](./terminal-routes.md): kitty placeholders, pre-cut, sixel, text, and detection.
- [Install and doctor](./install-doctor.md): permanent installs, setup with no question on install and update, `tiles shell off` and `on`, the report, `tiles check`, `tiles cache clear`, the installer, `tiles update`, the update check, `tiles --licence` and a build that takes a design pack.
- [The pane](./pane.md): `tiles pane` with a call file or a card id and its fetched rows, hover, click to highlight a value, legend toggle, sort, Omni drill, resize, the table stress scene, every way out, the trace behind the gate table, its absence from stable release builds until launch and its presence in nightly ones, the keys `?` shows, the agent's `pane_open` and `pane_state` with the split openers, and a dashboard saved with `--save` or `w` and opened again by its file or name, asking first before another's queries run (ADR-063, ADR-065, ADR-070, ADR-073, ADR-197, ADR-198).

Chart forms, one per file:

- [column](./column.md): "Signups dipped in W3".
- [bar](./bar.md): "Northwind leads new revenue by a wide margin".
- [line](./line.md): "Weekly active teams climbed all year".
- [area](./area.md): "Storage use doubled after the June launch".
- [big-number](./big-number.md): "Annual recurring revenue reached $4.82M".
- [multi-line](./multi-line.md): "Self-serve win rate rose while sales-led held flat".
- [grouped-bar](./grouped-bar.md): "Every region but South closed more deals in 2026".
- [stacked-bar](./stacked-bar.md): "Enterprise accounts nearly doubled over the year".
- [stacked-100-bar](./stacked-100-bar.md): "Chat carries the most support in the Nordics and Benelux".
- [lollipop](./lollipop.md): "Billing sync fails most often on retries".
- [dot-plot](./dot-plot.md): "Support replies within 4 hours in every region but APAC".
- [slope](./slope.md): "Search overtook paid social as the top source".
- [dumbbell](./dumbbell.md): "Routing got faster in every queue, most in Billing".
- [bullet](./bullet.md): "Three of four teams are on track for quota".
- [waterfall](./waterfall.md): "Expansion more than covered churn this quarter".
- [scatter](./scatter.md): "Larger accounts adopt more features, Globex is the outlier".
- [histogram](./histogram.md): "Three in ten demo requests wait longer than the 15-minute SLA".
- [box-plot](./box-plot.md): "Enterprise deals take six times longer to close than SMB deals".
- [range-bands](./range-bands.md): "Card and wallet payouts land within a day; transfers and BNPL take up to five".
- [funnel](./funnel.md): "Four in ten shoppers give up at the payment-details step".
- [diverging-bar](./diverging-bar.md): "Three markets are above the 2.0% refund target".
- [bump](./bump.md): "Wallets climbed from 4th to 1st in payment volume this year".
- [small-multiples](./small-multiples.md): "Win rate held steady in every segment except mid-market".
- [calendar-heatmap](./calendar-heatmap.md): "Monday 9 to 11am is the worst two hours of the support week".
- [bar-line](./bar-line.md): "Trial rate passed 10% in June as trials grew faster than visits".
- [donut](./donut.md): "EC2 is two thirds of the December AWS bill".
- [matrix](./matrix.md): "The Oct cohort keeps 58% at month 2, the best this half".
- [timeline](./timeline.md): "Pane tests take 9m 40s, more than half of a 16-minute CI run".
- [table](./table.md): "test_pane_resize fails most, and it is getting worse".
- [band-line](./band-line.md): "p95 latency broke the 300 ms SLO for an hour after the 12:30 deploy".
- [flow](./flow.md): "212 of 310 failed CI runs passed on retry, so they are flaky and not broken".

Across forms:

- [Developer data](./developer-data.md): a log scale, times and sizes as units, ISO dates and times written short, and a 10,000-point line (ADR-164).

