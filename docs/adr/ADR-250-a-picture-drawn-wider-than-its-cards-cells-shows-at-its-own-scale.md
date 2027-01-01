# ADR-250: A picture drawn wider than its card's cells shows at its own scale

- Status: Accepted; amends [ADR-245](ADR-245-on-rex-wezterm-and-vs-code-a-cut-card-is-its-whole-picture-placed-with-a-source-rectangle.md)'s source rectangle for a card laid out narrower than its picture was drawn
- Date: 2027-01-01
- Decision: On Rex, WezTerm and VS Code, a card laid out narrower than its picture was drawn, as after a window narrows and before the card drawn for the new width comes, shows that picture at its own scale, its left part cut to the card's cells by the source rectangle, never scaled into the narrower cells; Warp, which ignores source rectangles, keeps its placement

## Context

After a window narrows, the scene lays a card out at once no wider than the room it has (`frame.rs`, `Frame::bands`: "a window too narrow for the card shows it whole and smaller"), and `tiles run` asks for the card drawn for that width. That drawing comes later: `tiles run` waits for the size to stand still, then draws it beside the loop. Until it comes, the only picture of the card is the one drawn for the old, wider width.

The cut-picture sink (`crates/tiles-term/src/compose/sink/precut.rs`) placed that picture over the band's cells sized in cells (`c`, `r`), with a source rectangle as wide as the whole picture, so the terminal scaled the old picture into the narrower cells. A Mac frame audit on 1 January 2027 showed the old wide picture squeezed for about 83 ms after a narrowing, on main. A card narrowed while its entrance plays did the same with each frame sent ahead.

The kitty graphics protocol displays a placement's source rectangle scaled to its `c` and `r` cells, and truncates an image wider than the room on the right edge. Rex, WezTerm and VS Code honour the source rectangle ([ADR-245](ADR-245-on-rex-wezterm-and-vs-code-a-cut-card-is-its-whole-picture-placed-with-a-source-rectangle.md)); Warp ignores it ([ADR-004](ADR-004-surfaces.md), [ADR-011](ADR-011-surfaces-v0-1.md)).

## Decision

- **The picture's own columns.** The columns a card's picture was drawn for are `Art::size`'s: the card's own, or those it was last drawn again for. Where they are more than the columns the band's card is laid out over (`Band::card_cols`), the picture is placed at its own scale on a terminal that honours the source rectangle, in every path that places one: a band's picture, a picture kept from a band on screen, and an entrance frame or the settled card sent ahead.
- **Rex, WezTerm and VS Code.** The placement keeps the band's cells and its source rectangle takes the band's columns at the picture's own scale: its width is the picture's width times the band's columns over the picture's own columns. The card shows its left part, as wide as its cells, cut by the terminal.
- **Warp is unchanged.** Warp ignores the source rectangle, so the placement keeps the band's cells and Warp still scales the old picture into them until the card drawn for the new width comes. Placing it over its own columns instead would show it at its own scale only where the screen's right edge cuts it, which no Warp window has shown, and where text stands right of the card it would stand over that text ([ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md)); cutting the picture's columns would need a picture made for each narrowing.
- **Then.** Once the card is drawn for the new width, its picture goes up whole over the band's cells and the old copy goes a tick after it has been in the terminal, as any replaced copy ([ADR-122](ADR-122-a-replaced-cut-picture-goes-once-what-covers-it-is-in.md)). No picture is sent, held back or owed for this, so the card is never blank longer than before.

## Consequences

- Until the card drawn for the new width comes, the card shows its left part at its own size rather than the whole of it squeezed. Its right part is not in sight for that time.
- The placeholder route (kitty, Ghostty, iTerm2) and sixel are unchanged: their cells scale a picture to the card's cells by design while a window is dragged.
- A picture drawn narrower than its card's cells, as on a widening after a narrowing, is still scaled up until the card is drawn again; on Warp a narrowed card is still squeezed until then.
- That Rex shows these placements so has not been seen in a window; the kitty protocol says so, and the model in the test follows it.
- Tests: `a_narrowed_window_never_shows_a_card_squeezed_where_a_source_rect_cuts_it` in `crates/tiles-term/tests/compose_narrow.rs` replays the recordings with a narrowing under a chart through the pipe and the pre-cut sink into a model of a terminal that scales a placement's source rectangle to its cells, with a 100 ms decode, the card drawn for its new width 83 ms after the window's last change of size: on main `konsole/opencode.txt` showed a 63-column picture in 54 columns, and a 54-column one in 44, for 18 to 46 ms a narrowing (83 ms where nothing else moved the card). On the Warp model it checks only that no placement shows past the card's cells, and on both that no card is blank longer than on main. The sink tests in the same file check each placement on each route, an entrance frame sent ahead included.
