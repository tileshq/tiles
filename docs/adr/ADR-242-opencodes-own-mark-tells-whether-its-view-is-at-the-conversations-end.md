# ADR-242: OpenCode's own mark tells whether its view is at the conversation's end

- Status: Accepted; amends [ADR-238](ADR-238-a-card-stands-whole-at-the-conversations-end-when-its-chart-tool-returns.md)'s wheeled view
- Date: 2026-12-30
- Decision: Where OpenCode marks its view off the conversation's end ("Jump to latest ↓", from 2.0 on), a card due waits off the view for exactly as long as the mark shows and stands at the end on the frame it goes; with no such mark, a view's end that moves with the input box or after a resize is not taken for the agent writing there

## Context

[ADR-238](ADR-238-a-card-stands-whole-at-the-conversations-end-when-its-chart-tool-returns.md) places a card at the conversation's end when its chart tool returns. OpenCode scrolls its own view on the wheel and its scroll keys, so Tiles guessed whether that view was back at the end: the line the conversation ended with on the view again, or the view's last line changing more than 500 ms after the last wheel. ADR-238 named two faults of that guess:

- (a) more than a screen written while the person read above, and back down with nothing new written: the card waited for the agent's next line, seconds later;
- (b) the person's text wrapping in the input box, or a resize, while they read above: the view's last line changed, the guess took it for new text, and the card went under an old message.

Both were driven live on main 5d36d7cb7 with OpenCode 2.6.6 in kitty: (a) back at the end at 11.85 s, the card first shown at 15.12 s, when the model wrote again; (b) the card under "Line 60 of 60" of the earlier reply after typing, under "Line 56 of 60" after a resize, while OpenCode's view was still up.

OpenCode marks its view itself. From 2.0.0 to 2.7.0 its session screen keeps a row over its input box (`session-jump-to-latest`) and writes "Jump to latest ↓" at its right whenever the view is away from the bottom, "Loading session history…" while it loads older messages, and blanks it at the bottom. It works the state out again after every wheel, scroll key, resize and change of the conversation's height, so the mark stays through typing and resizes and goes on the very frame the view is at the end: 80 lines written while up, then 31 notches down, the mark went on the 31st, whose frame showed the last line. Clicking the mark, or Enter, takes it off at once and moves the view 50 ms later. Its list (`/`, `@`) is drawn over that row. sst/opencode 1.19.6 keeps no such row and shows no mark (its scrollbar is off by default).

## Decision

- **The mark.** The row right over OpenCode's input box (over its first row, its side `┃` alone) holds "Jump to latest ↓" or "Loading session history…" at its right: the view is off the conversation's end. That row blank, on the screen's background: the view is at the end. Anything else there (its list, its queued prompts, a dialog's rows) tells nothing (`ahead::view_mark`).
- **Once seen, the mark alone decides.** From the first frame of a session with the mark, a card due is off the view while the mark shows, whatever the person types and whatever the window's size: the view's last line is never taken for the conversation's end, and a mark shown with no wheel (a scroll key of the person's own) takes the card off the view too. On the first frame the mark's row is blank after it showed, the view is at the end and the card stands there, with no wait for the agent.
- **Moments the row cannot tell.** For [`FOLLOWS`](ADR-238-a-card-stands-whole-at-the-conversations-end-when-its-chart-tool-returns.md) (500 ms) after a wheel for which no mark came yet, the agent may not have drawn it: the view stays off the end, and is at the end once that is past with no mark. For 500 ms after a key or click, the mark gone is not the view at the end (OpenCode moves its view 50 ms after taking the mark off); the view is told again when that is past, with no frame of the agent's needed. A frame while the agent may still be drawing for a new size (`REDRAW`) tells only a mark shown.
- **The rows over a block are not learned from the screen's top row.** The blank rows between a block and the line over it, which a card ahead keeps, are learned from a block the agent typed, but no longer where that line would be the screen's top row: OpenCode's title stands there, as when its view is wheeled up to an earlier block. A card that stands at the end on the frame the view is back would otherwise stand with no blank row over it, and the text over it would move a row when the block lands (seen replaying a live session of 30 Dec 2026).
- **No mark seen.** As ADR-238 has it, but the view's end changes as the agent's writing only on a frame whose input box stands on the row it stood on, at the same size, with no resize since the last wheel: typing that wraps the box, and a resize, keep the view off the end.

## Consequences

- On OpenCode 2, back at the bottom by the wheel or the scroll keys, the card due is whole on the frame the view is back; by a click on the mark or Enter, 500 ms after the click. Typing, a wrapping box and a resize while up never put a card under an old message. Scripted OpenCode 2 sessions of each (`tests/compose_arrives_whole.rs`: long output while up, typed and resized while up, clicked back) fail on the rule before this and pass every ADR-238 judge.
- On OpenCode 1 (sst/opencode, which shows no mark) a wrapping box and a resize no longer put a card under an old message either (scripted sessions of both). Fault (a) stays there: back at the end with more than a screen written while up and nothing new written, a due card waits for the agent's next line, as before. A scroll by a key the person bound, other than the defaults, is still not marked there.
- A dialog or list over the mark's row holds the state as it was: a card off the view stays off until the row shows again.
- The row is read only on frames that follow the conversation's end already (a card due, or a wheel), so a session with no chart costs nothing more per frame.
- A later OpenCode that moves or renames the mark falls back to the guess of ADR-238 with these two corrections, and its scripted sessions name the words.
