# ADR-026: Formal proofs check the painter's state machine and the kitty payload encoder beside the fuzz job

- Status: Accepted
- Date: 2026-10-19
- Decision: The painter's kitty motion route and the composed screen (ADR-100) are TLA+ models checked by TLC and the kitty payload encoder is proven with Kani, both beside the fuzz job in a `formal` CI job; Kani never runs on a crate that links Skia

## Context

Tiles wanted formal verification where it finds something valuable, in development and in the product. The bar a proof must meet: a property true to the code, shown to fail on a broken variant, a finding never weakened to pass, honest bounds, one rerun command, and instructions the next person can follow cold. Five targets were ranked in Tiles: the kitty encoder's framing (Kani), the wrapper painter's synchronized-update and entrance state machine (TLA+), the Omni client's retry, deadline and redirect rules (TLA+), the intent parser's limits (Kani) and the cache's never-reuse-an-id rule.

## Decision

### Where the proofs live

Each proof area has a README under `verify/formal/<area>/` stating its properties, bounds, assumptions and what is left out.

### Targets and tools

| Target | Tool | Where | Bounds |
|---|---|---|---|
| The painter's kitty motion route: upload, entrance outbox, `Play`, early placement, hand-over, resize, `give_up`, against the harness's synchronized updates | TLA+ checked by TLC, `tla2tools.jar` 1.7.4 fetched by `scripts/fetch-tla2tools.sh` against a pinned SHA-256 | `verify/formal/painter/`, `sh verify/formal/painter/check.sh` | Two cards with two-row blocks for the four safety properties (5,508 states), one card with a three-row block for liveness; about 20 s |
| The composed screen (ADR-100): the wrapper's loop, the pipe's frames, kept frames and pictures, and the scene's hold, settle, reveal, entrance, kept room and early card, against the harness's synchronized updates, the person's keys, Esc and wheel, a resize, and every end | TLA+ checked by TLC, the same `tla2tools.jar` | `verify/formal/pipe/`, `sh verify/formal/pipe/check.sh`; `sh verify/formal/pipe/check.sh mutants` runs its broken variants | One block of two rows with a line under it and every end; two blocks; the card shown ahead; one block for liveness. `verify/formal/pipe/README.md` has the bounds |
| The kitty payload encoder, `tiles_term::b64::encode` | Kani 0.68.0 | `verify/formal/kitty/`, `sh verify/formal/kitty/check.sh` | Every input of 1, 2 and 3 bytes, one harness at a time within the limits in `verify/formal/kitty/README.md` |

Kani runs only on `tiles-term`, through `verify/formal/kitty`, a workspace of its own that depends on nothing else, so the main build never compiles it. It never runs on `tiles-engine`, `tiles-mcp` or `tiles-cli`, which link skia-safe. The painter lives in `tiles-cli`, so it is modelled in TLA+ rather than proven in Rust.

### A refactor for verifiability

`b64::encode` built its `String` with `String::push(char::from(..))`, and Kani could not tell each char was one byte: a 3-byte input never reached the solver in 238 s. It now builds a `Vec<u8>` and converts once with `String::from_utf8`, which cannot fail on ASCII. Behaviour and its unit tests are unchanged.

### Beside the fuzz job

The fuzz job (ADR-024) throws random and mutated input at every parser for 60 seconds and finds what it happens to reach. The proofs cover every input within their bounds and every interleaving the model allows, but only for the code they name. Neither replaces the other: the fuzz job stays unchanged, and the new `formal` CI job runs both check scripts on ubuntu-24.04 with Kani 0.68.0 pinned and `~/.kani` cached. The Kani bundle is pinned by SHA-256 like the other CI downloads (`tla2tools.jar`, gitleaks under ADR-024, the Skia archives under ADR-014): `scripts/fetch-kani-bundle.sh` checks it before `cargo kani setup --use-local-bundle` unpacks it. The TLC check is required now: a counterexample fails the job and blocks the PR, and the painter check is deterministic and takes about 20 s. The Kani install and the Kani proofs run as steps with `continue-on-error: true`, tolerated until two green runs show their runtime, then become required. The kitty check script is a check of point 20 of `docs/definition-of-done.md`, nothing raw reaches the terminal. The painter model guards placement and `Play`-state invariants that no point there names, so its script is in no Checked-by line; it joins the list, under a point naming what it guards, when the whole job is a gate.

### Findings

- **F1** (TLC, `GaveUpCleanly`, fixed): a painter that gave up after a panic deleted placement 2 of the card's settled image instead of the entrance it had placed early, so the entrance stayed on screen for good. `give_up` now calls `unplace_early`; test `a_broken_painter_removes_an_entrance_placed_early`.
- **F2** (found while modelling, fixed): after 65,793 ids `take_image_id` returned `0x510101`, the image id of eight cards, so deleting that entrance or backing could delete a card's picture. It now counts over even ids only, since every `card_image_id` is odd; test `no_painter_image_id_is_a_cards_image_id`.
- **F3** (found while modelling, fixed): in the composed screen, a key, a paste or a click could reach the harness before the lines a settle held were on screen. On a terminal whose replaced pictures wait a tick under their copies, the heavy frame that shows those lines was kept back until they could go, and the key went meanwhile: when the settle ended by its clock, and when the frame drawn for the key was itself kept. After a resize inside the harness's update no frame was drawn at all, and the key went too. A Ctrl-Z dropped the kept frame with the rest, and after `fg` a key went before any frame showed the lines. The person could answer a question that was not on screen. The key now waits for that frame, a tick at most, or for the update's end, a second at most (`Pipe::withholds`, `Input::wait`); what waited goes through `pass` again, so the frame is drawn first, and in the turn that writes it; the first frame after `fg` shows the lines a stop dropped (`Reveal::Owes`); and the hand-over sends what waited to the harness. Tests `a_key_waits_for_the_kept_frame_that_shows_the_held_lines`, `a_key_waits_for_the_update_that_holds_a_resized_screen` and `a_key_after_fg_waits_for_the_held_lines_the_stop_dropped`.
- **F4** (TLC, `CardStays`, fixed): in the composed screen, while the person's view was scrolled up, a block the harness was still typing showed its card's first rows; a key brought the view back to its end, where the hold blanked the block until it was whole, so a card already shown was taken away. A view scrolled up now leaves such a block blank too, unless it was let go or its card is shown ahead (`Scene::show_moved`); test `a_block_typed_while_the_view_is_up_shows_no_card_until_whole` in `crates/tiles-term/tests/compose_card_stays.rs`. Only the block the harness is typing at the end of its own screen is blank so, as read with the grid the frame draws (`Body::read`): a whole block the scrolled view's edge cuts keeps its card, though it was never shown whole at the screen's end (test `a_whole_block_cut_by_the_view_s_edge_keeps_its_card`), and a frame drawn inside an update that redraws the block keeps it blank (`a_block_typed_stays_blank_through_an_update_that_redraws_it`). The same check's other trace, a block coming whole in the frame in which the next one's hold begins, was the model's: replayed on the code (`a_card_stays_when_the_next_block_begins_in_the_same_frame`) the card stays, and the model's snapshot was corrected. A later trace in `Two.cfg` held a block being typed whose card was not yet known; the person scrolled up, the card came and the block came whole above, its card shown, and back at the end the hold's settle took it away. The code holds no such block (`Scene::growing`: a block whose card is not known is cut by the conversation's edge, not typed): replayed on it (`a_block_made_whole_while_the_view_is_up_keeps_its_card_back_at_the_end`) the card stays, and the model's `typing` was corrected (variant `holds-unknown`).

## Consequences

- A change to the functions `verify/formal/painter/README.md` or `verify/formal/pipe/README.md` names, or to `b64.rs`, reruns its check script; a change that breaks a property by design changes the property in the same commit and says why.
- The kitty framing is not proven yet. Harnesses for `kitty.rs`'s commands did not finish within 3 minutes on the 8 GB 2017 Mac; `verify/formal/kitty/README.md` lists each with its bound and measured time. Until one passes, the framing rests on the kitty unit tests, the hostile-corpus tests and the fuzz targets.
- Follow-ups: the Omni client's retry, deadline and redirect rules as a second TLA+ model (target 3), and the framing harnesses on a faster machine. The intent parser's limits (target 4) stay with the fuzz job and the property tests. The cache's id rule (target 5) is out of scope: the cache builds only with Skia, and F2's fix covers the id half of it.
