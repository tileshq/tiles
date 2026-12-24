<h1 align="center">Tiles</h1>

<p align="center">Charts for AI coding tools, drawn sharp inside your terminal.</p>

<p align="center"><a href="#install">Install</a> · <a href="docs/gallery.md">Gallery</a> · <a href="docs/README.md">Docs</a> · <a href="https://github.com/tileshq/tiles/releases">Releases</a> · <a href="CONTRIBUTING.md">Contributing</a></p>

<p align="center"><img src="docs/readme/dashboard.png" alt="Four Tiles chart cards in the Obsidian theme: signups by week, new revenue by customer, weekly active teams by month and accounts by plan" width="880"></p>

Ask Claude Code, Codex, OpenCode or Pi for a chart in plain words. Tiles draws the card on your machine, and it appears in the conversation.

## Install

On a Mac, Apple Silicon or Intel:

```sh
curl -fsSL https://github.com/tileshq/tiles/releases/latest/download/install.sh | sh
```

The script then sets Tiles up for every coding tool on your `PATH` and for your shell, asks nothing, and says what it set up in one line. `tiles shell off` takes the shell lines out and keeps them out across installs and updates, until `tiles shell on`. Then open a new terminal tab, so `tiles` runs by name. There, `tiles check` tests how cards draw in your terminal.

| Another way | How |
|---|---|
| Homebrew | `brew install tileshq/tap/tiles`, then `tiles setup` |
| Installer package | `tiles-<version>-macos.pkg` on the [Releases page](https://github.com/tileshq/tiles/releases). Apple has not signed it, so macOS asks you to allow it once. |
| Source | [docs/development.md](docs/development.md). A build from source draws the plain theme. |

Releases are for macOS only. On Linux, build Tiles from source ([docs/development.md](docs/development.md)).

[docs/install.md](docs/install.md) has each route in detail, and how to check a download by hand.

## Try it

Open a new terminal tab, start your coding tool as usual, and ask:

```text
chart our weekly signups: W1 412, W2 431, W3 298, W4 447, W5 463, W6 489; W3 dipped because of the outage
```

<p align="center"><img src="docs/readme/card.png" alt="A column chart card titled Signups dipped in W3, with the W3 column in red, in the Obsidian theme" width="440"></p>

Ask for several charts at once and Tiles lays them out as a dashboard.

Charts of your own project's numbers work the same way, and their rows can stay in a file:

```text
chart p95 latency per 5-minute window from out/latency.csv against our 300 ms SLO
```

Tiles reads a CSV, JSON or JSON lines file inside the project folder itself, so its rows are not typed into the conversation, and it runs no command.

To explore a card, ask for it in the pane:

```text
open that chart in the pane
```

In herdr, kitty and Ghostty 1.3 or newer on macOS the pane opens in a split beside your coding tool. Point at a mark for its values, click one to focus it on every card, and press `?` for the keys. Your coding tool can ask what you picked, by card and column; it gets no value from rows Tiles fetched unless you opt in. In any other terminal the reply gives the command to run in a split of your own, and `tiles pane <card id>` opens any card by the id its reply named.

## Gallery

<table>
<tr>
<td width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/tiles-engine/tests/golden-plain/column-dark.png"><img src="crates/tiles-engine/tests/golden-plain/column-light.png" alt="Signups dipped in W3: a column chart card in the plain theme"></picture><br>column</td>
<td width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/tiles-engine/tests/golden-plain/waterfall-dark.png"><img src="crates/tiles-engine/tests/golden-plain/waterfall-light.png" alt="Expansion more than covered churn this quarter: a waterfall chart card in the plain theme"></picture><br>waterfall</td>
<td width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/tiles-engine/tests/golden-plain/calendar-heatmap-dark.png"><img src="crates/tiles-engine/tests/golden-plain/calendar-heatmap-light.png" alt="Monday 9 to 11am is the worst two hours of the support week: a calendar heatmap chart card in the plain theme"></picture><br>calendar heatmap</td>
</tr>
<tr>
<td width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/tiles-engine/tests/golden-plain/multi-line-dark.png"><img src="crates/tiles-engine/tests/golden-plain/multi-line-light.png" alt="Self-serve win rate rose while sales-led held flat: a multi line chart card in the plain theme"></picture><br>multi line</td>
<td width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/tiles-engine/tests/golden-plain/funnel-dark.png"><img src="crates/tiles-engine/tests/golden-plain/funnel-light.png" alt="Four in ten shoppers give up at the payment-details step: a funnel chart card in the plain theme"></picture><br>funnel</td>
<td width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/tiles-engine/tests/golden-plain/small-multiples-dark.png"><img src="crates/tiles-engine/tests/golden-plain/small-multiples-light.png" alt="Win rate held steady in every segment except mid-market: a small multiples chart card in the plain theme"></picture><br>small multiples</td>
</tr>
<tr>
<td width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/tiles-engine/tests/golden-plain/dumbbell-dark.png"><img src="crates/tiles-engine/tests/golden-plain/dumbbell-light.png" alt="Routing got faster in every queue, most in Billing: a dumbbell chart card in the plain theme"></picture><br>dumbbell</td>
<td width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/tiles-engine/tests/golden-plain/scatter-dark.png"><img src="crates/tiles-engine/tests/golden-plain/scatter-light.png" alt="Larger accounts adopt more features, Globex is the outlier: a scatter chart card in the plain theme"></picture><br>scatter</td>
<td width="33%"><picture><source media="(prefers-color-scheme: dark)" srcset="crates/tiles-engine/tests/golden-plain/stacked-bar-dark.png"><img src="crates/tiles-engine/tests/golden-plain/stacked-bar-light.png" alt="Enterprise accounts nearly doubled over the year: a stacked bar chart card in the plain theme"></picture><br>stacked bar</td>
</tr>
</table>

These are the cards a build from source draws. [docs/gallery.md](docs/gallery.md) shows all 32 forms and the options developer data takes, and `tiles forms` says when to use each.

## What you get

- **32 chart forms.** Columns and bars, lines and areas, shares of a whole, distributions, flows, rankings, heatmaps, timelines, a table and a big number.
- **Developer data.** Milliseconds, seconds and bytes as units, a log scale, ISO dates and times written short, a target rule such as an SLO, step lines, long series thinned to what the card can show, and rows read from a CSV or JSON file in your project.
- **Craft built in.** The model says what the chart claims and which value to highlight. Tiles picks the sort order, colours, labels and axes.
- **Wrong charts refused.** A slip in the request is corrected and named. One that cannot be drawn right is refused with a one-line fix the model can act on.
- **Three themes** in the official build: Obsidian, light and dark. `tiles theme light` switches.
- **Dashboards.** Several cards in one reply, laid out to fit the width of your terminal.
- **An interactive pane.** Hover, focus a value on every card, hide a series, sort, drill an Omni date card, and scroll a tall dashboard, beside your coding tool.
- **Your terminal as you left it.** Tiles cleans every character it prints, so text in a chart cannot scramble your terminal or take it over.

## Terminals

| Terminal | How the card appears |
|---|---|
| kitty, Ghostty, iTerm2 | Inline, placed over the reply |
| Warp, WezTerm, VS Code, Rex | Inline, placed as the reply arrives |
| foot, Windows Terminal | Inline, as sixel graphics |
| Terminal.app, Alacritty, GNOME Terminal, tmux | In a window beside the terminal on macOS, otherwise as the card's file path |

`tiles doctor` prints the terminal it found, the route it picked and why. [docs/surfaces.md](docs/surfaces.md) has the routes and the overrides.

## Coding tools

Installing or updating sets Tiles up for each coding tool on your `PATH`, asking nothing; `tiles setup` does the same for one installed later, after one question.

| Coding tool | What Tiles adds |
|---|---|
| Claude Code | An MCP server; `tiles run` draws the card, through a Claude Code plugin in kitty and Ghostty |
| Codex, OpenCode | An MCP server; `tiles run` draws the card |
| Pi | An extension |

## Privacy

Rows you type stay in your conversation, which your coding tool sends to its model provider. With your company's [Omni](docs/omni.md) analytics connected, Tiles fetches the rows itself with your key, and the model sees the chart's title and id but not the values, unless you opt in; the same holds for rows Tiles reads from a CSV or JSON file in your project. Tiles sends no telemetry; its one request of its own is a daily update check that `TILES_UPDATE_CHECK=off` stops ([docs/privacy.md](docs/privacy.md), [SECURITY.md](SECURITY.md)).

## Docs

[Install](docs/install.md) · [Where charts appear](docs/surfaces.md) · [Connect Omni](docs/omni.md) · [Gallery](docs/gallery.md) · [Privacy](docs/privacy.md) · [Development](docs/development.md) · [all docs](docs/README.md)

## Contributing

Fixes for bugs you can show, chart requests and corrections to the docs are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull request. Ask by opening an issue.

## Licence

Tiles is source-available under the Functional Source License, [FSL-1.1-ALv2](LICENSE). You can read, run, change and use it, inside your company included; you cannot sell or host a competing product made from it. Each version becomes Apache-2.0 two years after its release. The design pack in official releases has [its own licence](LICENSE-design), Inter is under the SIL Open Font License, and [TRADEMARKS.md](TRADEMARKS.md) covers the name.
