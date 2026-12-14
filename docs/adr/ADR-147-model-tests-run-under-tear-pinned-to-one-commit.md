# ADR-147: Model tests run under tear, pinned to one commit, and a bug they find is fixed with its replay token

- Status: Accepted
- Date: 2026-12-14
- Decision: model tests of state that lives across steps run under tear, whose `tear-host` crate is a dev-dependency of tiles-term pinned to commit `d1cb093381c114b1cdd38c99385efd85478fdabc` in Cargo.lock and allowed alone as a git source in deny.toml; CI replays every pinned token and runs the tests on each pull request at a fixed budget and daily at a larger one, and a bug they find is fixed in a pull request of its own that pins the token that found it

## Context

The code that reads an agent's output keeps state from one read to the next: a sequence or a character cut by the pty waits for its rest, the pen remembers the character a `REP` repeats and which line-drawing set is chosen, a row with autowrap off keeps the start of a cut character, and a theme switch is held while Tiles asks the terminal for its new colours and waits for the answers or its limit. Its unit tests pin examples, and the fuzz targets ([ADR-009](ADR-009-security-baseline.md), [ADR-024](ADR-024-security-baseline-in-ci.md)) judge each input alone: no panic, nothing outside the closed set. Neither asks whether a sequence of reads, replies and clock moves leaves the router where the same bytes read another way would, and neither cuts a failure down to the fewest steps.

[tear](https://github.com/anomalyco/tear) does this. A test lists the actions possible now; tear picks one from a seeded tape, sends it to a host that runs the real code, and checks named assertions after every step. A failure shrinks to the shortest sequence that still fails and prints a `tpbt1_` token that replays it exactly, on any machine. A Rust test is a host binary built on the `tear-host` crate, which the `tear` command drives over an inherited channel; there is no in-process Rust path.

tear is young: its first release, v0.3.1, was tagged on 2026-12-10, and its `dev` branch has fixed the host protocol since (a strict order for the step scheduler's task ids, a per-run token for hosts that dial in, the compacted body fallback). Neither the crate nor the command is on crates.io.

A property test checks a function of one generated input and shrinks it, and runs a case some hundred times faster than tear runs a trial. Run side by side on the same planted bugs, the two caught the same faults where both had a model; where the code under test is a function of its input, tear repeated the property and found nothing more.

## Decision

**What tear is for.** A tear model is written for state that carries from one step to the next and for steps whose order matters: a stream read in pieces with replies and a clock between reads, and next a person's clicks on the pane's one interaction state, the relay between the agent and the terminal, the MCP session and the one writer to the terminal. A fact about a function of its input, however the input is generated (a parser fed one cut input, the painter's output for one frame, a round trip), is a property test, not a tear model.

**The dependency.** `crates/tiles-term/Cargo.toml` takes `tear-host` from `https://github.com/anomalyco/tear` at `rev = "d1cb093381c114b1cdd38c99385efd85478fdabc"`, the `dev` head on 2026-12-14, chosen over the v0.3.1 tag for the protocol fixes above. It is a dev-dependency: no release build links it, and `cargo tree -e normal,build -p tiles-cli --features compose` names no tear crate. Cargo.lock gains `tear-host` and `tear-protocol` alone; what they use (serde, serde_json, libc) was locked already. deny.toml's `allow-git` lists that one repository, and its MIT licence is on the allowed list.

**The host.** One binary serves every model test of tiles-term: the `tear-models` example (`crates/tiles-term/tear/main.rs`), which needs the `compose` feature. An example may use dev-dependencies, and `cargo test` and clippy's `--all-targets` compile it but never run it. Each model is a module beside `main.rs` whose `Test` joins the list `main` serves. Later models build on this one, on the same pinned tear: a crate's first model adds its host the same way, with its own `replays.txt`.

**The first model, `terminal-stream`** (`crates/tiles-term/tear/stream.rs`), drives `compose::table::Router`. The agent writes whole pieces from a fixed list (text, wide characters, the questions Tiles answers, theme reports on and off, a bell, a title, an update, autowrap off and on, `REP`, line drawing, a mouse mode, a hyperlink); tear decides how many of the bytes written and not yet read each read takes, so a read may end inside a sequence or a character; between reads the terminal sends theme reports, colours and the status answer that ends them, and the clock moves. The same bytes reach two routers, each drawing on a real memory terminal: one reads them as tear cut them, the other each piece whole. Whenever every written byte has been read, the two must agree on the screen, the cursor, the answers, what reached the terminal, the updates, what was dropped or lost and what is left set (`split-*`). After every step: a bell rings once in a read that has one (`bell-once-a-read`); every question gets at most one answer, and those Tiles always knows get theirs (`answered-once`); a theme report is Tiles' exactly while the agent asked for reports (`report-taken-while-asked`); a switch is told as the terminal last reported it (`told-as-reported`) and at most once a report (`told-once-a-report`); a background told the agent is one the terminal gave (`told-a-given-background`); and no switch waits past its limit (`waits-no-longer-than-its-limit`).

**CI.** The `model tests` job (`tear`) builds the `tear` command from the same commit (`cargo install --locked --git … --rev`, cached by the commit), fails if Cargo.lock names it nowhere or names another, builds the host, replays every token in `crates/tiles-term/tear/replays.txt`, which must all pass, and then runs the tests: `--runs 300 --seed 1` on a pull request or a push, so a change always meets the same trials, and `--time 20m` from the run's own seed on the daily run and on a run by hand, to look further. It skips when the fuzz job does ([ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md)). The tests talk to tear over the descriptors it hands the host and reach no other host.

**A bug a model finds** is not fixed in the pull request that found it. Its fix is a pull request of its own whose regression test is the token: the line `<test id> <token> <what it guards>` in `replays.txt`, which fails before the fix and passes after it.

**Moving the pin** is one pull request that changes the commit in `crates/tiles-term/Cargo.toml`, Cargo.lock (`cargo update -p tear-host`) and `TEAR_REV` in `.github/workflows/ci.yml` together, says why, and shows every pinned token still passing.

### Running the model tests and their tokens

1. Install the command at the pinned commit: `cargo install --locked --git https://github.com/anomalyco/tear --rev d1cb093381c114b1cdd38c99385efd85478fdabc tear-cli`.
2. Build the host: `cargo build -p tiles-term --features compose --example tear-models`.
3. Run them: `tear test --host target/debug/examples/tear-models --runs 300`. `--test terminal-stream` picks one, `--seed N` another tape, `--max-steps N` longer trials, `--time 5m` a budget in time.
4. A failure names the assertion, lists the shrunk steps with each reply, and ends with `replay: tear test --host … --test terminal-stream --replay tpbt1_…`. That line reproduces it; `--twice` checks that it replays the same twice; `--record DIR` then `tear view DIR` steps through it.
5. A real bug goes in an issue or a pull request of its own, with its token, and the fix adds the token's line to `replays.txt`. `sh crates/tiles-term/tear/replay.sh target/debug/examples/tear-models` replays every pinned token, as CI does.
6. A new model, or a new assertion, is shown to fail before it is trusted: break one line of the code it covers by hand, run it, see the shrunk failure and its token, replay the token, then restore the line and see the test pass. The pull request names the line broken and the token.
7. A token is bound to its test and to the actions it offers: a change to a model's actions or their order makes its old tokens replay other steps, so that change finds each pinned failure again on the commit before its fix and replaces the token.

## Consequences

- A pull request runs one more job. It builds the `tear` command once per pinned commit, and the host and 300 trials of up to 40 steps each time.
- The daily run waits for the repository variable `PUBLIC`, as every scheduled run does ([ADR-101](ADR-101-one-required-check-and-a-private-phase.md)); until then the longer run is started by hand.
- tear's crates come from one git commit, never a range, and the `tear` command from the same commit with its own lockfile, so a change upstream reaches Tiles only through a pull request that moves the pin.
- 300 trials take about 20 seconds on one core. Before it was added, the model ran over 43,000 trials of up to 60 steps (some 2.4 million steps) on the router as it is and found no fault.
- It was shown to fail twice. With the start of a character cut between two reads not kept while autowrap is off (`Router::unwrapped`), it failed `split-screen` in 12 trials and shrank to 5 steps: autowrap off, `界` cut after its first byte, one side drawing `��é` and the other `界é`. That token is the first line of `replays.txt`, and passes on the code as it is. With every theme report taken as dark, it failed `told-as-reported` and shrank to 4 steps.
- Related: [ADR-007](ADR-007-stack-and-delivery.md), [ADR-009](ADR-009-security-baseline.md), [ADR-024](ADR-024-security-baseline-in-ci.md), [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md), [ADR-101](ADR-101-one-required-check-and-a-private-phase.md).
