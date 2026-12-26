# ADR-102: Pi's chart tool schema refuses nothing the server takes

- Status: Accepted; amends [ADR-045](ADR-045-chart-call-keys-at-the-top-level.md) and [ADR-020](ADR-020-dashboards.md) for Pi; extended 25 Dec 2026 by [ADR-207](ADR-207-a-refusal-names-the-key-what-was-sent-and-the-shape-that-passes.md): the schema lets `data.file` and `dashboard` be text, which the server reads as the path and the title; amended by [ADR-202](ADR-202-a-dashboard-of-several-cards-always-has-a-title.md): several cards with no dashboard title pass this schema and are refused by the server
- Date: 2026-12-02
- Decision: The `tiles_chart` schema in Pi's `tool.json` is the MCP schema loosened to what the server takes (no key required at the top or in a card under `row` or `rows`, `v`, `claim` and `unit` free, cut texts without `maxLength`, `highlight` any count, unknown keys let through, an empty `row`, `rows` or `dashboard` allowed), the limits said in words; the MCP clients keep the schema that asks for every key

## Context

In a live run on kitty 0.32.2 with Pi 1.7.0 and the scripted loopback model (2 December), the before and after board never reached Tiles. Pi answered the call itself:

```
Validation failed for tool "tiles_chart":
  - claim: missing
  - row.0.claim: missing
```

Pi 1.7.0 checks every call against the tool's `parameters` before it runs the tool (`validateToolArguments` in `@earendil-works/pi-ai`'s `dist/utils/validation.js`, compiled by `@earendil-works/pi-schema` with `coerce: true`), and the extension gives it `tool.json`'s `inputSchema`, which was the MCP server's schema. That schema lists `v`, `title` and `claim` as required so a model sends them, while the server fills them: any version reads as 1, a missing title takes the measure's name, a missing or unknown claim kind reads as compare and tone as neutral (ADR-020, ADR-045). Claude Code, OpenCode and Codex do not check the schema, so the same board drew there ("Tiles read claim.kind as compare" in a Claude run). The schema also refused, for Pi alone, other calls the server takes: a claim in capitals or with an unknown kind, a key Tiles leaves out, a title, subtitle, note or axis title past its limit (the server cuts it), more highlight values than it keeps, a unit spelled as a sign or a word, an empty `row`, `rows` or `dashboard`, and a call or a row's card nested under one `intent` key.

Pi's coercion already drops a `null` in an optional property whose schema refuses it, and wraps a lone value in a list where the schema asks for an array, so those need no change for Pi.

## Decision

- **Pi's schema is the server's leniency, generated.** `tiles_intent::schema::taken_schema` loosens `intent_schema` to what `parse_request` takes, and `tiles_mcp::server::checked_chart_tool` adds the board keys with what `tiles card` takes of them. `tiles run pi` and `tiles install pi` write that tool into `tool.json`; the description, instruction and form list are the MCP tool's own.
- **What the server refuses stays in the schema**: `form`'s list, `fields`, `data` and its sources, the most cards in a row and rows in a dashboard, the dashboard's own keys and limits, and the types of the keys the parser reads strictly.
- **The words still ask.** Every limit a schema keyword stated is said in the key's description ("At most 90 characters; Tiles cuts a longer one", "one of change, compare, …"), and the tool description still asks for v, form, title, claim, fields and data.
- **The MCP clients are unchanged.** `tools/list` keeps `chart_tool`'s schema, which asks for every key.

## Consequences

- A Pi model that leaves out the claim, or writes `"kind": "Trend"`, gets its card on the first call, with the server's note saying how it read the call, as in the other harnesses.
- Pi's model no longer reads `claim`, `v` and `title` as required; the description asks for them, and a card without a claim is drawn with the default claim's accent.
- The loosened schema also takes a `null` optional text, highlight or unit and a lone highlight value without Pi's coercion, so it holds for a harness that checks without coercing; no other harness Tiles supports checks today.
- Pi's model may write the highlight list it means as text, `"[\"W3\"]"`. A lone highlight text that names a category in a column the card draws is that category, read as any lone value is, so a closed bin labelled `[10, 20]` stays that bin; only a text that names none and holds a JSON list of names and numbers is read as that list, with the note "Tiles read the highlight text as the list it holds." Tests: `a_highlight_text_that_names_a_category_is_that_category` and `a_highlight_text_that_names_no_category_is_read_as_its_list` in `crates/tiles-intent/src/tests.rs`.
- Tests: `pi_takes_every_call_the_server_takes` (the run's board verbatim and each lenient case, read by `Call::read` and by a schema check that gives Pi's words) and `the_mcp_clients_keep_the_schema_that_asks_for_every_key` in `crates/tiles-cli/src/addons.rs`; `the_taken_schema_requires_exactly_what_the_parser_requires` and `the_taken_schema_leaves_free_what_the_parser_reads_leniently` in `crates/tiles-intent/src/schema.rs`.
