# ADR-152: Lints that find faults past pedantic are on for every crate, and the pane checks its picks in every build with debug assertions

- Status: Accepted; amends [ADR-007](ADR-007-stack-and-delivery.md)'s lint row
- Date: 2026-12-14
- Decision: The workspace turns on, past clippy's `all` and `pedantic`, the restriction and nursery lints and the rustc lints that each point at a fault rather than a style, run over the whole workspace before they were chosen and fixed with no change in behaviour; the pane's interaction state asserts what it holds by design with `debug_assert!`, so debug builds, the tests and the `pane` profile catch a broken state where it is made

## Context

Clippy's `all` and `pedantic` groups were on with warnings as errors ([ADR-007](ADR-007-stack-and-delivery.md)). Past them, clippy's restriction and nursery groups and rustc's allow-by-default lints hold checks that find real faults, mixed with many that only enforce a style. Turning a whole group on would bury the first kind under the second: a survey of 80 candidate lints over every target found about 8,700 hits, nearly all from `unwrap_used`, `indexing_slicing`, `let_underscore_*`, `str_to_string` and `unreachable_pub`.

The pane ([ADR-063](ADR-063-interactive-pane-in-the-skia-engine.md), [ADR-065](ADR-065-pane-ships-with-fetched-rows-and-one-interaction-state.md), [ADR-070](ADR-070-pane-polish-and-focus-on-click.md)) keeps one `State` of what the user picked (focus, hidden series, sorts, drill levels) and changes it on every click and key. Its rules hold by design but were written down nowhere the code checks them.

## Decision

### Lints

Each lint below is on at `warn` in `[workspace.lints]`, so CI's `-D warnings` makes it an error, in both of its clippy runs: the default build and the one with the invisible screen's `compose` feature. (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the feature is gone, and the one clippy run builds the invisible screen.) `Cargo.toml` names the fault each one finds.

| Lint | Group | Fault it finds | Hits fixed |
|---|---|---|---|
| `dbg_macro`, `todo`, `unimplemented` | restriction | debug output or a panic left where code belongs | 0 |
| `mem_forget` | restriction | a lock or file handle never released | 0 |
| `lossy_float_literal`, `float_cmp_const` | restriction | a literal that is not the number written; an exact compare with a named float | 0 |
| `mixed_read_write_in_expression` | restriction | a value that depends on evaluation order | 0 |
| `rc_mutex` | restriction | a lock only one thread can take | 0 |
| `fn_to_numeric_cast_any` | restriction | a function's address cast to a number | 0 |
| `same_name_method` | restriction | a call that reaches the trait's method, or the type's | 1 |
| `suspicious_xor_used_as_pow`, `precedence_bits` | restriction | `^` read as a power; bit operator precedence in image ids and flags | 4 |
| `unused_result_ok` | restriction | an error dropped by `.ok();` | 0 |
| `infinite_loop` | restriction | a loop that never ends without saying so in its type | 1 |
| `clone_on_ref_ptr` | restriction | a shared pointer copy that reads like a deep copy | 6 |
| `significant_drop_in_scrutinee` | nursery | a lock held through every arm of a `match` | 3 |
| `debug_assert_with_mut_call` | nursery | a side effect inside `debug_assert!`, gone in a release build | 0 |
| `redundant_clone` | nursery | a copy never needed | 24 |
| `collection_is_never_read`, `unused_peekable` | nursery | code that does nothing | 0 |
| `path_buf_push_overwrite` | nursery | an absolute path pushed onto a path replaces it | 0 |
| `read_zero_byte_vec` | nursery | a read into an empty buffer | 0 |
| `imprecise_flops` | nursery | a float formula less precise than its library call | 0 |
| `fallible_impl_from` | nursery | a `From` that can panic | 0 |
| `literal_string_with_formatting_args` | nursery | `{name}` in a string not passed to `format!` | 0 |
| `needless_pass_by_ref_mut` | nursery | a `&mut` where nothing changes | 1 |
| `large_stack_frames` | nursery | a frame big enough to overflow a thread's stack | 0 |
| `unused_lifetimes`, `unused_macro_rules`, `redundant_lifetimes` | rustc | code nothing uses | 0 |
| `trivial_numeric_casts` | rustc | a number cast to its own type | 0 |
| `meta_variable_misuse` | rustc | a macro variable at the wrong depth | 0 |
| `unit_bindings` | rustc | a `let` that binds `()` | 0 |

A lint with no hits today stays on so the fault cannot come in later. Left off, after the same survey:

| Lint | Why not |
|---|---|
| `needless_collect` | three of its six hits were wrong: dropping the collect would join a test's sessions one at a time, or hold a borrow across a call that needs it |
| `or_fun_call` | most hits are `Path::new("")`, which costs nothing; one suggested fix does not compile |
| `trivial_casts` | the casts to `&dyn` it flags are needed for the coercion inside `then_some` and `vec!` |
| `iter_over_hash_type` | its hits in the wrapper's paint pass need a fix of their own, which then turns it on (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the paint pass is removed with the painter, and its hits with it; the lint stays off until a run over the workspace shows what is left) |
| `while_float` | the dashed guide loops are bounded; counting dashes instead would move their coordinates and every golden |
| `filetype_is_file`, `create_dir` | the cache wants a plain file and an exclusive directory on purpose |
| `unwrap_used`, `expect_used`, `indexing_slicing`, `panic_in_result_fn`, `unwrap_in_result`, `string_slice` | thousands of hits, nearly all in tests or on values checked a line above; untrusted input is covered by the fuzz targets and property tests instead |
| `let_underscore_drop`, `let_underscore_untyped`, `let_underscore_must_use` | hundreds of deliberate `let _ =` on writes whose failure has nowhere to go |
| `unreachable_pub`, `unused_qualifications`, `str_to_string`, `tests_outside_test_module`, `assertions_on_result_states`, `allow_attributes_without_reason`, `print_stderr`, `exit` | style, or how a command-line tool works |

`cargo check` with every warning on finds no dead code. One public method nothing ever called, `Fonts::vertical_metrics`, is removed.

### Pane state invariants

The pane checks, with `debug_assert!`, each rule its state holds by design. A message names each rule in plain words:

- `State::check`, run before the cards are drawn from a state and again once the pane keeps it: no card keeps an empty set of hidden series or an empty list of drill levels; every card hidden, sorted or drilled is a card of the call; the focused value was clicked on a card of the call.
- A drill fetches the finer field once and no more fields than Omni takes.

A check that the line before it already guarantees is left out: it could never fail. Where a focus survives a drill and how a sort orders its rows are pinned by tests instead.

Each check reads a few small maps or one short list of fields. The `pane` profile keeps debug assertions on, so the build the pane is measured in runs them too.

## Consequences

- A new hit of any lint above fails CI. A deliberate exception takes `#[allow]` on the narrowest item, with the reason, as before.
- The lints' fixes change no behaviour: a lock released at the end of its statement instead of its `match`, `Arc::clone` spelled out, copies dropped, bit shifts parenthesised, a thread's never-ending closure typed `-> !`, one method that changed nothing takes `&self`, and the precut sink's private `ahead` is renamed `sent_ahead` so it no longer shadows `BandSink::ahead`.
- A broken pane state now panics in a debug build or a test at the transition that made it, not later as a wrong picture. A release build compiles the checks out.
- The survey found one real fault, in the wrapper's paint pass: a card shown twice can be drawn at either copy, picked by hash order. That fault gets a fix of its own. (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the paint pass is removed with the painter, and the fault with it; the composed screen draws each copy of a card as a band of its own, as `the_same_card_twice_gives_two_bands` in `crates/tiles-term/src/compose/frame_tests.rs` holds.)
