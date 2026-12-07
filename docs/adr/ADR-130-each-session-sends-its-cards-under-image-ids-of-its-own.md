# ADR-130: Each session sends its cards to the terminal under image ids of its own

- Status: Accepted; amends [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md)'s "Kitty keeps its ids"
- Date: 2026-12-07
- Decision: The wrapper's painter sends and draws each card under the next of its session's card image ids (`kitty::CardImages`), a run that starts at a point drawn from the session's token, in place of an id folded from the card's own id

## Context

On the kitty route a card goes to the terminal once under an image id, and its placeholder cells name that id in their colour. The id came from the card's 24-bit id alone: `kitty::image_id` sets the low bit of each byte, so eight card ids share one image id (`5fab86` and `5fab87` are both `0x5fab87`), and the session plays no part in it. The painter never deletes a card's picture, since the window's scrollback still shows it, and its cells keep naming the id after the session ends. A picture sent under an id again repaints every cell that names it ([ADR-021](ADR-021-obsidian-default-and-theme-switch.md)). So a later session in the same window that drew a card whose id folds onto an earlier session's, or that the cache issued again after a prune, turned the earlier session's card in scrollback into its own. Within one session, two cards whose ids fold together showed one picture. [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md) moved the pre-cut route's own pictures to ids drawn from the session's token for the same repaint, and left card ids as they were. A security review on 2026-12-07 found the card ids' case; [SECURITY.md](../../SECURITY.md) counts a card from one session shown in another as a vulnerability.

## Decision

- **A run of ids per session.** `kitty::CardImages` hands out card image ids for one session. A card takes the next id the first time the painter sends or draws it, and keeps it for the session, so a card drawn again (a theme switch) still replaces its picture in place everywhere it shows, as [ADR-021](ADR-021-obsidian-default-and-theme-switch.md) has it. The run starts at a point drawn from the session's token with splitmix64's finaliser, as the pre-cut route's own ids do.
- **The same kind of id.** Every card image id is 24 bits with the low bit of each byte set, as `kitty::image_id`'s were: never 0, all three colour bytes used, and odd, so never one of the painter's own even ids. That leaves 2^21 ids; the `n`th has `n`'s 21 bits in the high seven bits of each byte, and a run wraps after the last.
- **Every route.** `Painter::with_session` sets the session's ids on every route; `tiles run` calls it for every session. A painter given no session starts at the first id.
- **Why a run.** No mapping from 2^24 card ids to 2^21 image ids is one to one, so an id computed from the card's id and the session would still let two cards of a session share a picture. A run never gives two cards of a session one id, and two sessions' runs meet only when they overlap: for two sessions of 300 cards each, the cache's limit, about 600 in 2^21, or 3 in 10,000. Image ids of 32 bits would need a third mark on every placeholder cell for the high byte, which has not been tried on every terminal this route serves.

## Consequences

- No two cards of a session share a picture, and no later session repaints an earlier one's card unless their runs of ids overlap. Cards an older Tiles left in scrollback keep their folded ids; a new session's run meets one of them by the same chance.
- The composed path (`TILES_COMPOSE`, in no release build yet) still takes card ids from `kitty::image_id`: there a card's id is also what its logs record and replay by, so it keeps the fold, and the ignored test `two_cards_never_share_a_picture` in `crates/tiles-term/tests/compose_hostile.rs` still stands for it.
- Tests: `card_images_are_every_id_image_id_can_make_and_only_those`, `a_session_names_each_card_apart_and_the_same_card_alike` and `neighbouring_sessions_runs_of_ids_never_meet` in `crates/tiles-term/src/kitty.rs`; `two_sessions_send_one_card_id_under_pictures_of_their_own`, `two_cards_whose_ids_differ_in_a_low_bit_get_pictures_of_their_own` and `no_painter_image_id_is_a_cards_image_id` in `crates/tiles-cli/src/wrap/paint/tests.rs`; the kitty tests in `crates/tiles-cli/tests/pty.rs` read the card's session from its file.
- Related: [ADR-017](ADR-017-early-card-and-entrance.md), [ADR-021](ADR-021-obsidian-default-and-theme-switch.md), [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md).
