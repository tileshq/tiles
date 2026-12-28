# ADR-225: While it is a Ghostty split without the keyboard, the pane sends colours that Ghostty's dim shows as the design's

- Status: Accepted (asked for by the pane's review of 25 December 2026, decided on 28 December); amends [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md), whose focus reports only chose a hint on the status line, and [ADR-070](ADR-070-pane-polish-and-focus-on-click.md), whose page, cards and status line were sent in the theme's own colours at all times
- Date: 2026-12-28
- Decision: A pane Tiles opened as a split of Ghostty, once Ghostty reports that it lost the keyboard, sends for every pixel and every text colour the colour that Ghostty's dim of an unfocused split shows as the design's, or the nearest that keeps its contrast with the card, and the design's own again when it gets the keyboard; every other pane, and every card saved, copied or drawn outside the pane, keeps the design's colours; `tiles check` names the setting that turns the dim off in Ghostty and `WezTerm`; no token, rule or golden changes

## Context

Ghostty and `WezTerm` dim a split while another one has the keyboard. Ghostty lays a rectangle of its `unfocused-split-fill` colour, by default its background, over the whole split at one minus `unfocused-split-opacity`, by default 0.7, and at least 0.15 (`macos/Sources/Ghostty/Surface View/SurfaceView.swift`, `macos/Sources/Ghostty/Ghostty.Config.swift` and `src/config/Config.zig` at `v1.4.0`, read 2026-12-28). Pictures sent with the kitty protocol are under it like the text. No escape sequence turns it off.

The pane opens beside the agent and the keyboard goes back to the agent ([ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md)), so the pane is that split for most of its life. A sent colour `s` is then shown as `0.7 × s + 0.3 × fill` in each channel's encoded value. On the plain dark theme with its page as the fill, muted text designed at 6.51:1 on its card is shown at 3.89:1, the red of a bad change at 2.90:1 for 4.69:1, a context line at 2.68:1 for 4.10:1. No theme keeps there the contrast floors it is tested against, 4.5:1 for text and 3:1 for marks.

Raising the theme's colours until they hold under the dim would move every card on every surface, and no colour is right both dimmed and not. What is wrong is only what one terminal shows of one surface in one state, and the pane can know that state.

## Decision

### When

The pane draws against the dim only while all of this holds:

- **Tiles opened it as a split of Ghostty.** Only Ghostty's opener passes `--linked`, so a pane with `--linked` whose terminal is Ghostty is one. A pane the user started may fill a window, which is never dimmed.
- **Ghostty said that the pane is without the keyboard.** The pane has asked for focus reports since [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md) (mode 1004). Ghostty answers the request itself with the split's state at that moment (`src/termio/stream_handler.zig`, `.focus_event`, the same at `v1.2.0`, `v1.3.0`, `v1.3.1` and `v1.4.0`, read 2026-12-28; not yet seen live), so a pane that opens without the keyboard knows it from its first frame, and nothing is added to the opener. Until a report comes the pane sends the design's colours.
- **The card can be shown near its design.** Under a fill far from the card's own lightness, as Ghostty's default dark background over a light theme's card, no byte is shown as the card's colour. Where the card would be shown more than 1.1:1 from its design, the pane draws against nothing and sends the design's colours, as before this record.

When the report changes, the pane sends everything again in one synchronised update, as after a resize but with no new layout: the page, each card, a dashboard's kept title, the hover on the mark it was on, and the status line. With the keyboard it sends the bytes it sent before this record.

### What is sent

`tiles_term::dim` holds the arithmetic and writes nothing. For a colour `c` it sends `(c − 0.3 × fill) / 0.7`, which the dim shows as `c`. Where a channel of that is outside a byte, it is cut to the byte's range and the colour is then moved towards white, or black, until it is shown as light as the design's is, by contrast's own measure of lightness. It gives up some hue and keeps its contrast with the card and with everything else on it. Cutting alone would not: on the plain dark theme the red designed at 4.69:1 would be shown at 3.10:1. A colour whose lightness even white or black cannot reach is sent as white or black: ink designed at 12.95:1 is shown at 8.20:1, and nothing designed under 7.5:1 loses more than 0.1.

Where the card itself is cut, every colour is sent for the lightness that keeps its contrast with the card as the card is shown, not as designed. This near path is there for a light theme: a white card under its own, slightly darker page needs a channel above 255 to come back, so the card cannot be shown exactly, and without the path such a theme would be left dimmed in a Ghostty with a light background. It holds only where the card is shown within 1.1:1 of its design; past that the pane sends the design's colours.

The same function serves the pictures, pixel by pixel on the engine's unpremultiplied frame with the alpha left alone, the page's fill, and the status line's text and key-cap colours.

- **The fill** is the background colour Ghostty answers to `OSC 11 ; ?`, which the pane asks with its start-up probe only where it may draw against a dim. Where Ghostty gives none, it is the theme's page colour. A config that sets `unfocused-split-fill` to another colour is not seen.
- **The opacity** is 0.7. `TILES_SPLIT_OPACITY` names another, as Ghostty's config has it, and `off` or 1 says that the terminal dims no split, so the pane draws against none. A user who turns the dim off in Ghostty's config sets it to `off`, as `tiles check` says, and `tiles run` hands the value the session has to the agent's server, as it does the theme, whatever the harness, and the server to a split Tiles opens; without it the pane without the keyboard is drawn lighter than the design, at more contrast, never less.

### What stays the design's

The engine, the painter, the look and the cache are untouched: the colours change in the bytes to the terminal and nowhere else. `tiles copy` and `tiles save` ([ADR-217](ADR-217-a-card-is-copied-or-saved-as-its-png-by-a-command-the-model-runs-when-asked-or-a-button-in-its-window.md)) give the design's PNG, and so does a card drawn again by the pane's own painter while the pane is dimmed. Cards a harness shows inline are not the pane's and are sent as before.

### The line in `tiles check`

In Ghostty and `WezTerm`, `tiles check` prints one passing line: that the terminal dims a split while another one has the keyboard, the cards in it too, and the line of its config that keeps them at full contrast (`unfocused-split-opacity = 1`; `inactive_pane_hsb = { saturation = 1.0, brightness = 1.0 }`). In Ghostty the line goes on to say to set `TILES_SPLIT_OPACITY=off` after it, so that the pane stops drawing against a dim that is no longer there. It is the only help for cards a harness shows inline in such a split, and for `WezTerm`.

### Alternatives

- **Raise the theme's colours.** Refused above: it moves every surface for one terminal's state.
- **Draw against the dim at all times in a Ghostty split** (no focus reports). The pane with the keyboard would be drawn too light. Kept as the fallback should Ghostty's reports prove wrong live.
- **Cut each channel and stop.** Simpler, and under the floors for the colours that need it most.
- **Read Ghostty's config for the opacity and the fill.** It would need no variable; left for later.

## Consequences

- With the fill and the opacity as assumed, text and lines in the pane keep the design's contrast while the split is dimmed: in every theme the muted text, the accent as text and a lone line are shown within 0.1 of it, under the page colour and, on a dark card, under Ghostty's default background.
- The brightest text is shown dimmer than designed, since nothing is brighter than white under the dim; it stays over 7.5:1.
- A colour that was cut is shown paler, or darker, than its hue.
- Each time the keyboard moves between the split and another, every picture is sent again, once.
- Not known from inside, so drawn against the dim wrongly: a pane that had the keyboard when another app came to the front, which Ghostty leaves undimmed and most likely reports as without the keyboard; a Ghostty set to another opacity or fill with no variable. In both the pane is lighter than designed, at more contrast.
- Between Ghostty's change and the pane's next frame one frame is shown in the other state's colours.
- `WezTerm` dims by hue, saturation and brightness, not by a fill, and its opener passes no `--linked`: the pane there is sent the design's colours, as in every other terminal.
- Owed on a Mac: a Ghostty split with no config, the pane without the keyboard, a note and a change figure sampled from a screenshot at the design's contrast; the same after a click on the pane; and with another app in front.
- Tests: `crates/tiles-term/src/dim.rs` (a colour a byte holds is shown as designed; one no byte holds keeps its contrast; one out of reach is white or black; a card shown near its design; a card that cannot be; every pixel of a picture; the variable); `crates/tiles-cli/src/pane/tests/dim.rs` (every theme's muted text, accent and lone line within 0.1 and every other colour up to 7.5:1; the keyboard lost, kept and regained byte for byte; the hover; panes that are sent the design whatever is reported; a card copied or saved while its pane is dimmed); `the_background_reply_is_read_and_no_other_string` in `crates/tiles-term/src/input.rs`; `check_names_the_setting_that_keeps_a_split_at_full_contrast` in `crates/tiles-cli/src/check.rs`.
