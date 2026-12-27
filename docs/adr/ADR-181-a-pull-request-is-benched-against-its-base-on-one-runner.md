# ADR-181: A pull request is benched against its base on one runner, and fails beyond a measured noise bound

- Status: Accepted; amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter and its `bench-paint` are removed, so `bench-stream` is the one binary the gate runs
- Date: 2026-12-14
- Decision: The painter and the invisible screen's stream path are timed on the repository's recorded sessions by a std-only harness in `crates/tiles-bench`, and CI's `bench` job builds a pull request and its base on one runner, runs them in turns, and fails a bench whose paired ratio to the base is above 1.10 in most rounds; the job is advisory until its noise on a hosted runner is measured

## Context

The paths every byte of a coding tool's output takes, the wrapper's painter (`crates/tiles-cli/src/wrap/paint.rs`) and the invisible screen's pipe (`tiles_term::compose`), are tested for what they write but not for how long they take. A change that made either slower reached `main` unseen. The repository had no benchmark of any kind: no criterion, no `[[bench]]` target, no timing beyond `tiles render --timings`, which times the chart engine.

Absolute numbers from CI cannot be kept as a baseline: hosted runners differ from run to run by more than the changes worth catching. Only the same runner, timing both sides close together, compares like with like.

## Decision

**The benches.** `crates/tiles-bench` holds one harness (`src/lib.rs`, std only, so nothing new is downloaded) and two binaries:

- `bench-paint`: the painter, compiled from `crates/tiles-cli/src/wrap/` itself as the `terminal_stream` fuzz target compiles it, on the kitty placeholder, pre-cut and sixel routes, with motion on as `tiles run` sets it. On the pre-cut route the painter cuts parts on its own thread, as it ships ([ADR-162](ADR-162-a-precut-cards-parts-are-cut-on-a-thread-of-their-own.md)), so the clock runs while that thread cuts beside the replay. Each recorded read is fed as it came, a tick runs every 50 ms, each resize is followed, and two seconds of ticks after the last read let the entrances end.
- `bench-stream`: `sniff::Splitter`, the first parser every byte of the agent's output meets, alone (`stream/split/*`), and the whole pipe on the kitty placeholder, pre-cut and sixel sinks (`stream/pipe/*`), replayed as `crates/tiles-term/tests/replay` replays a session.

Both replay five sessions from `fixtures/compose/`: Codex, Claude Code inline (three resizes), OpenCode in Konsole (eight resizes), OpenCode in kitty scrolled by the wheel, and Pi in WezTerm with four cards moved about, the largest recording. The cards are stand-ins of each card's real size, so the timed work is the painter's and the pipe's, not the chart engine's. That gives 35 benches. Each bench's sample is as many whole replays as fill 40 ms, and ten samples are taken. A binary run without `--bench` replays each bench once, which `tests/replay.rs` does, so a bench that panics fails the tests, not only the bench job.

They are binaries rather than `[[bench]]` targets because `cargo check --all-targets`, which clippy runs, compiles a bench target with `--cfg test`, and that pulls the painter's own test module, written for `tiles-cli`, into this crate.

**The gate.** `scripts/bench-gate.py` builds each side's binaries into a target folder of its own (`cargo build --release`, the release profile) and runs them in turns: five rounds, each binary of each side once a round, the order swapped every round. Each round gives a bench one ratio, the head's median sample divided by the base's in the same round, so a runner that slows down for a while slows both sides alike. A bench fails the job when its ratio is above 1.10 in most rounds: in at least 3 of CI's 5, in more than half when there are more than 5, and in every round when there are fewer than 5. One noisy round, which a shared runner gives a different bench each time, fails nothing; a real slowdown is over the bound in every round. The table shows each bench's median ratio, for reading, and how many rounds were over the bound, such as "2/5 over". Beside each side's time the table shows the bytes one replay wrote, one count a round, never judged. It flags a head that wrote fewer than its base only when both sides wrote the same count in every round, so a head that is faster because it does less work shows; a side whose count varies across rounds, such as the pre-cut route, whose cutter thread takes jobs by scheduling, shows its range and "varies" instead, and is not flagged. A bench only one side has is listed and not judged, and a base without benches, such as the one this record lands on, passes with a note. The job runs on pull requests only, on the merge commit and its first parent, and keeps every sample as an artifact.

**Advisory first.** The job runs and reports on every pull request, but `checks passed` neither waits for it nor counts it: it is left out of that job's `needs` and named in its `ADVISORY` list ([ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)), so a failing bench does not block a merge yet. The 10% bound comes from a quiet 4-core machine; the noise on a hosted runner (GitHub's `ubuntu-24.04`) has not been measured. On a shared machine under heavy load (load average about 20 on 8 cores), one commit run against itself failed the gate twice in three runs before the majority rule, a different bench over 1.10 each time. The `bench.json` artifacts of the first pull requests are the hosted-runner measurement; making the job required, by adding `bench` back to the `needs` of `checks passed`, is a follow-up once they show the bound holds there.

Both choices can be undone alone: the majority-of-rounds rule is `needed()` in `scripts/bench-gate.py`, and the advisory status is `bench`'s absence from the `needs` of `checks passed` and its line in that job's `ADVISORY` list.

**The bound, 10%,** comes from the gate run on one commit against itself, not from a guess. On a quiet 4-core Linux machine (AMD EPYC, 16 GB, load about 1 from the runs themselves), on `main` before the painter cut on a thread of its own, the gate's whole run was repeated 10 times, each 5 rounds of 10 samples. Cargo built the second checkout of the same tree as the same binary, so this is the noise of running, not of a different build. Of the 350 ratios (35 benches a run), the median was 0.35% from 1, the 95th percentile 1.4% and the largest 4.8%, `stream/split/opencode-wheel` running faster in one run; the largest a slowdown reached was 3.1%, on `paint/pi-moved/sixel`. The bound is about twice that largest deviation, since a hosted runner shares its machine and is noisier than the quiet one measured.

A run with a busy wait of 20 microseconds planted at the top of `Splitter::feed`, in the head only, failed the job as it should: the five `stream/split` benches at 18 to 43 times the base, and `stream/pipe/codex/kitty` at 1.11. The other pipe benches, where the splitter is a small part of the work, came in at 1.03 to 1.10 and passed, and every `paint` bench, which never calls it, stayed within 1.2% of the base. So a slowdown of a tenth on a whole path fails, and a smaller one passes.

The base numbers on that machine, the median time of one whole replay in milliseconds:

| Session | paint kitty | paint pre-cut | paint sixel | pipe kitty | pipe pre-cut | pipe sixel | split |
|---|---:|---:|---:|---:|---:|---:|---:|
| codex | 34.1 | 34.5 | 54.3 | 34.0 | 41.7 | 54.7 | 0.10 |
| claude | 22.8 | 24.6 | 64.6 | 19.3 | 26.7 | 60.8 | 0.05 |
| opencode | 64.7 | 68.1 | 141.4 | 61.3 | 84.1 | 127.6 | 0.24 |
| opencode-wheel | 130.3 | 134.9 | 211.8 | 121.6 | 142.6 | 179.6 | 0.30 |
| pi-moved | 265.7 | 263.4 | 393.8 | 178.1 | 174.4 | 279.7 | 0.47 |

## Consequences

- A pull request that slows the painter or the stream path by more than 10% in most rounds on any of the 35 benches fails the `bench` job, which `checks passed` does not wait for until the job is made required. A slowdown it means to make, such as more work for a correct screen, needs `BOUND` in `scripts/bench-gate.py` raised in that pull request or the bench changed, and says why in its description.
- A smaller slowdown passes, as the planted run's pipe benches did. The bound is about twice what one commit measured against itself, so the gate catches regressions, not drift; the job summary and the `bench` artifact show every ratio, so a trend is visible across pull requests.
- The job adds two release builds of `tiles-term` and the bench binaries, without Skia (about 20 seconds each on the machine measured), and about seven minutes of runs there, more on a slower runner. Each side builds into a target folder of its own, dependencies included: cargo's build hash does not depend on the checkout's folder and it judges a package fresh by its sources' times, so in a shared folder a head checked out before the base was built got the base's binaries. It runs beside the other jobs, so the wall time of CI grows only if it is the slowest.
- The `bench` job is over the 180-second time budget of [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md) on every pull request it runs on, at about seven and a half minutes on the machine measured, and the budget job warns about it each time, as it does about `fuzz`. That warning is accepted, not a prompt to cut the job: a speed gate has to run real rounds to measure anything, and fewer rounds or samples would widen the noise until a 10% slowdown passed.
- A change to a bench, its sessions or its stand-in cards changes what both sides of later pull requests run, and is compared like any other change: the base runs its own benches, the head its own, by name.
- Frame time and memory bounds under a deterministic simulation are a later decision; this record times whole replays only.
- Related: [ADR-024](ADR-024-security-baseline-in-ci.md), [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md), [ADR-101](ADR-101-one-required-check-and-a-private-phase.md).
