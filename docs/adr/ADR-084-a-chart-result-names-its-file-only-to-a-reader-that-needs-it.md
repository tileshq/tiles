# ADR-084: A chart result names its file only to a reader that needs it

- Status: Accepted; amends [ADR-013](ADR-013-data-stays-local.md), under which every chart result held the PNG path, and [ADR-046](ADR-046-companion-window-on-the-text-route.md), whose companion window's result gave it for reference
- Date: 2026-11-30
- Decision: Where the card shows, a chart result names the saved PNG's path to no OpenCode, Codex or Pi session; Claude Code, a client Tiles does not know and the plain text route keep the path, and the id is in every result

## Context

Everything in a tool result reaches the model provider, and the last line of every chart result was the saved card's full path, which holds the account's name. On the plain text route a person is given the card by that line. Claude Code's mod finds its picture by it, in a resumed session too: a card drawn on the block route or beside the companion window is the mod's to draw when the session is resumed in kitty or Ghostty. The wrapper and the companion window find the card by its id, and Pi's extension by the `png` key of `tiles card`'s JSON, which travels in `details` and not in the text.

## Decision

| | Block | Companion window | Image | Plain text |
|---|---|---|---|---|
| Claude Code | path | path | path | path |
| A client with no name or an unknown one | path | path | path | path |
| OpenCode, Codex | none | none | not used | path |
| Pi | none | none | none | path |

- **The path stays for Claude Code on every route.** A picture that is gone after a resume costs more there than the path does. It goes when the mod finds a card by its id, the follow-up.
- **The server knows its harness from `TILES_HARNESS`.** `tiles run` sets it in the MCP server's own environment, beside `TILES_DRAW`, and in nothing the harness process holds, so a session of another harness started inside one cannot inherit it. Only `opencode` and `codex`, spelt so, lose the path. A server with none (a session started outside `tiles run`, or another client) or with any other value keeps it, and so does every installed server, on the plain text route. Pi's results come from `tiles card`, whose one reader is Pi's extension.
- **A result with no path says what answers where the file is**: if the user asks, `tiles open <id>` prints the path. It asks the model for nothing else and adds no path.
- Beside the companion window the result and the session instruction say that the path is for reference to Claude Code and an unknown client only.
- `tiles open <id>` is unchanged, inside `tiles run` too: it is a person's command, and its output keeps the path.
- The mod's parse and guards are unchanged. It takes the last `PNG: /` line for Tiles' own, so in a result with none a value line that starts with `PNG: /` is written after a dash and cannot pass for it.

## Consequences

- In the cells that say none the model cannot name the file. The person runs `tiles open <id>`, which prints the path and on macOS shows the card.
- A path already sent stays in a session's history.
- Pi has no path either where its own image does not show: installed without `tiles run` in a terminal that shows no pictures, in a window too short for the card, or in iTerm2 where Pi 1.7.0 draws one text line for it.
- Claude Code still sends the path, and the account's name in it, to its provider.
