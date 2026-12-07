# ADR-128: Pi's extension reads a call's cards as the server lifts them, so a call or card nested under `intent` asks before it fetches

- Status: Accepted; amends [ADR-028](ADR-028-keep-the-model-out-of-the-cache.md) and [ADR-034](ADR-034-warehouse-surface.md) for Pi
- Date: 2026-12-07
- Decision: Before a `tiles_chart` call, Pi's extension finds the Omni topics and warehouse builds in each card as the server reads it, lifting a call or a card under `row` or `rows` sent as one `intent` key, by the rule `tiles_intent::unnest` applies; `fixtures/intent/unnest.json` holds the two to one list

## Context

Pi has no tool approvals, so the extension asks (Allow, Allow for this session, Decline) before a call whose cards fetch rows from Omni (ADR-028) or run a warehouse query (ADR-034). It found those cards by reading `data.omni` and `data.warehouse` on the call and on each card under `row` and `rows`, as sent.

The server reads more. A call, or a card under `row` or `rows`, sent as exactly one `intent` key holding an object is read as that object (ADR-045), and Pi's checked schema takes that shape on purpose (ADR-102). So `{"intent": {"form": "bar", "data": {"omni": {"topic": "orders", ...}}}}`, or a row's card wrapped the same way, asked nothing: the extension saw no source, ran `tiles card -` with the call as sent, and the server lifted it and fetched Omni with the user's login. A security audit found it; calling `approveOmni` and `approveWarehouse` on each nested shape with a recording `ui.select` confirmed no question was put, while the same card unwrapped asked. Models nest under `intent` unprompted (ADR-045), so ordinary use skipped the question too.

## Decision

- **One rule, read where the question is asked.** `unnest` in `adapters/pi/index.ts` is `tiles_intent::unnest`: an object with exactly one key, `intent`, holding an object (not null, not a list) is that object, lifted once; anything else is read as sent. The extension applies it to the call and to each card under the lifted call's `row` and `rows` before it looks for sources, as `requests` and `card_request` do in `crates/tiles-mcp/src/card/request.rs`.
- **The call goes to `tiles` as sent.** The extension lifts only to decide whether to ask, so the server still lifts the call and the model still reads its note to send the keys at the top level.
- **A shared list holds the two together.** `fixtures/intent/unnest.json` lists calls and what each lifts to; the Rust tests and the extension's tests both walk it, so a change to one rule that the other does not share fails a test.

## Consequences

- Every call shape the server fetches from asks first in Pi, unless the user chose Allow for this session or `tiles run --allow-omni` or `--allow-warehouse` set the matching `TILES_ALLOW_*`.
- A call with `intent` beside another key is not lifted by the server and fetches nothing, so it asks nothing.
- Tests: `the_pi_extensions_unnest_cases_lift_here` in `crates/tiles-intent/src/tests.rs`; "unnest lifts a call as the server's tiles_intent::unnest does" and "a call or a card nested under intent asks before it fetches, as one sent unwrapped does" in `adapters/pi/index.test.ts`.
- Related: [ADR-045](ADR-045-chart-call-keys-at-the-top-level.md), [ADR-102](ADR-102-pi-s-schema-refuses-nothing-the-server-takes.md).
