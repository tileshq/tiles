# ADR-116: The MCP server `tiles` offers a tool named `chart`, each tool has a title of its own, and the chart call leaves out `v` and sends its title first

- Status: Accepted (the maintainer, 3 December 2026: "keep it clean"; the first wish, that every agent show only `tiles` as the call, cannot be met, as below, so option 1); amends [ADR-011](ADR-011-surfaces-v0-1.md)'s tool names and [ADR-045](ADR-045-chart-call-keys-at-the-top-level.md)'s list of keys
- Date: 2026-12-03
- Decision: The server `tiles` offers `chart`, `theme`, `omni_topics` and `omni_fields`, still answers a call to the old `tiles_` name, and `tiles setup` moves the user's OpenCode permission keys to the new names; the chart tool's schema leaves out `v` and lists `title` first

## Context

The maintainer, on 2 December, OpenCode in iTerm2: above every card OpenCode prints the call as `⚙ tiles_tiles_chart [v=1, form=column, title=Signups rose to 310 in W5]`, which the maintainer called weird. Two faults are in that line, and both are Tiles':

- **The doubled name.** An agent names an MCP tool by its server and the tool together, and Tiles' server is `tiles` and its tool `tiles_chart`. Each agent's rule, read in its own code on the test host, and its line as its own bytes showed it (kitty 0.32.2 under Xvfb, `tiles run <agent>`, the scripted loopback model; `fixtures/agents/call-lines.json`):
  - OpenCode 1.19.6 names the tool `sanitize(server) + "_" + sanitize(tool)`, so `tiles_tiles_chart`. Its TUI draws an MCP call as a generic tool: `⚙ <name> [<key>=<value>, …]`. It reads neither the MCP `title` nor the `annotations`.
  - Codex 0.172.0 shows `• Calling tiles.tiles_chart`, then `• Called tiles.tiles_chart`, with the arguments behind `+ Show details`.
  - Claude Code 2.1.333 shows `Calling tiles…` while the call runs and `Called tiles` once it is done. Its full transcript (Ctrl+O) names the tool `<server> - <annotations.title, else the tool's name> (MCP)`. All of Tiles' tools shared the chart's annotations, so every one showed as `tiles - Tiles chart (MCP)`.
  - Pi 1.7.0 takes Tiles' own extension, which draws its own line: `tiles column Signups dipped in W3`.
- **The arguments.** OpenCode lists every argument whose value is a string, a number or a boolean, in the order the model sent them, and leaves out objects and lists. For a chart that is `v`, `form`, `title` and `subtitle`. `v` is the schema version, always 1, and means nothing to a person. Tiles' JSON was written with sorted keys, so every model was shown the schema as `claim, dashboard, data, fields, form, highlight, row, rows, subtitle, title, v`, with the title near the end.

The server already read a call with no `v` as version 1 (`tiles_intent`'s parser).

## Only `tiles`, the maintainer's first wish

No agent but Pi can show just `tiles` for an MCP call, whatever Tiles names its tool. OpenCode always joins the server and the tool with `_`, and Codex always joins them with `.`. A single tool named `tiles`, with the form as an argument, would show as `tiles_tiles` and `tiles.tiles`. It would also fold the theme and data tools, which have schemas of their own, into one call, and that harms the model's choice of tool. Claude Code already shows only `Calling tiles…` while a call runs and `Called tiles` once it is done; only its full transcript adds the tool's title and `(MCP)`. Pi draws its own line and starts it with `tiles`.

## Decision

- **Names.** `tiles-mcp`'s constants become `chart`, `theme`, `omni_topics` and `omni_fields`. A source names its own tools (the warehouse source, outside this repository, as `warehouse_models` and `warehouse_columns`). Each tool's `annotations.title` is its own: `Chart`, `Theme`, `Omni topics`, `Omni topic fields`, and a source tool's `title`. The server's name, `tiles`, stays. Pi keeps registering `tiles_chart`: Pi lists every extension's tools in one space with no server before them, and Pi draws the line itself, so the person never reads that name.
- **The old names still work.** A `tools/call` to `tiles_<tool>` runs `<tool>` when `<tool>` is listed and `tiles_<tool>` is not (`tiles_mcp::current_name`). `tools/list` names only the new tools. A resumed session whose history calls the old name, or a client that cached the old list, still draws.
- **Installs made by an older `tiles setup`.** The MCP entry (`tiles`, `tiles mcp`) is unchanged and needs nothing. OpenCode's permission keys do need a change: `tiles_tiles_chart: ask` no longer guards `tiles_chart`. `tiles setup` and `tiles install opencode` move each `tiles_tiles_<tool>` key to `tiles_<tool>`, keeping the user's value. Where both keys are set, the new key's value stays. `tiles doctor` names an old key still in place, and says to run an install or, for a file of the user's own, to rename the key by hand. `tiles run` gives Claude `--allowedTools` under the new names. The Claude mod reads a card under both names, so a card drawn by an older server still shows.
- **The call line.** The chart tool's schema leaves out `v`. The server writes every reply through `server::wire`, which puts `title` then `form` first in any object that has them and is serde_json's compact output otherwise, so the schema reaches an agent as `title, form`, then its other keys in sorted order. serde_json's own `preserve_order` was not taken: it needs `foldhash`, a crate the build does not have. The session instruction and the tool's description ask for the title first. Pi's checked schema still takes `v`, since Pi refuses any call its schema does not take (ADR-102). Pi's own line puts the title first: `tiles Signups dipped in W3 · column`.
- **Refusals** read `Tiles' chart refused: …`, since Codex shows a result's text to the person.

## Consequences

- What each agent shows under this decision, recorded live on this decision's build with the scripted loopback model (kitty 0.32.2; Claude Code also in xterm):
  - OpenCode: `⚙ tiles_chart [title=Signups dipped in W3, form=column]`.
  - Codex: `• Called tiles.chart`.
  - Claude Code: `Calling tiles…` while the call runs, then `Called tiles`; its full transcript shows `tiles - Chart (MCP)`.
  - Pi: `tiles Signups dipped in W3 · column`.
- What no Tiles change can remove: OpenCode prints the server and the tool joined by `_`, and every plain argument in the model's order, so a model that sends `form` first is shown so. Codex shows `server.tool`. Claude's full transcript adds `tiles - ` and ` (MCP)`, and every argument in the model's order.
- The order a real model sends is its own. Tiles sets the order it asks for, and the scripted model sends the schema's order, which is what the tests prove.
- ADR-045's list of keys loses `v`; the server still takes it. A model that still sends `v` is refused by none of the four agents: OpenCode, Codex and Claude Code each drew the card from a call sent in the old intent file's order, `v` included, and OpenCode then shows `tiles_chart [v=1, form=column, title=…]`.
- **The result's text** (the maintainer's task of 2 December): Codex shows a result's last lines, Claude Code shows a result only in its full transcript, and marking a block for the assistant hides nothing in either; [ADR-121](ADR-121-a-chart-result-opens-and-ends-with-lines-for-the-person.md) decides what those lines hold.
- Tests: `crates/tiles-mcp/src/server/call_line_tests.rs` (each agent's rule against its recorded line; one clean name; a title per tool; no `v`, title first, read from the written bytes; `wire` is serde_json's output but for the order); `server/tests.rs` `the_list_names_the_new_tools_and_an_old_name_still_runs_its_tool`; `crates/tiles-cli/src/install.rs` `an_install_over_an_older_tiles_config_keys_the_tools_by_their_new_names` and `asking_over_an_older_tiles_config_moves_each_value_to_the_new_name`; `adapters/pi/index.test.ts` "the call line reads title first, the form after it (ADR-116)"; `adapters/claude/card.spec.ts` "the card of the chart tool is read under its name and an older server's (ADR-116)".
