# Development

Tiles is one Rust workspace: a Skia chart engine, an MCP server, the `tiles` command and small add-ons for the coding tools.

## Build

```sh
cargo build --release -p tiles-cli
./target/release/tiles render crates/tiles-engine/tests/intents/column.json -o column.png
```

You need the Rust toolchain in `rust-toolchain.toml`. Linux also needs `libfontconfig1-dev` and `libfreetype-dev`. The build fetches a prebuilt Skia. The house design pack ships only in official releases, so a build from source draws the plain theme ([ADR-037](adr/ADR-037-plain-theme-for-builds-from-source.md)).

## Where things are

| Path | What it holds |
|---|---|
| `crates/tiles-intent` | The chart request a model sends: types, checks and schema |
| `crates/tiles-engine` | Layout and drawing. Forms are JSON files in `assets/forms/` |
| `crates/tiles-term` | Terminal detection, the kitty and sixel encoders, the sanitizer. Every byte Tiles writes to a terminal comes from here |
| `crates/tiles-mcp` | The MCP server |
| `crates/tiles-cli` | The `tiles` command, `tiles run` and the installers |
| `crates/tiles-net`, `crates/tiles-omni` | The only crates that reach the network |
| `crates/tiles-bench` | The stream bench on the recorded sessions in `fixtures/compose/` |
| `adapters/` | The Claude Code, Codex and Pi add-ons |
| `verify/cli/` | Steps to check each form and surface by hand |
| `verify/formal/` | The formal proofs |
| `fuzz/` | One fuzz target per parser of untrusted input |

## CI jobs and how to run them

| Job | What to run |
|---|---|
| title and description | `python3 scripts/check_pr.py --title "..." --body body.md`, then `python3 scripts/check_pr.py --text message.txt` for each commit's message, `--name PATH` for each file it adds or renames and `--doc FILE` for each document it adds |
| comment text | `python3 scripts/check_pr.py --text comment.md`, for a maintainer's comment, review or review reply on a pull request (`.github/workflows/comment.yml`) |
| lint | `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` |
| test | `cargo test --workspace --locked`; on a Mac also `sh scripts/test_install.sh` and `sh scripts/test_package.sh` |
| add-ons | `node --test adapters/pi/index.test.ts adapters/claude/card.spec.ts` and `claude plugin test adapters/claude` |
| recorded sessions | `TILES_DIFF_OUT=<dir> cargo test -p tiles-cli --lib wrap::differential::tests::recorded_sessions -- --ignored`, on main and on the branch, then `python3 scripts/differential.py <main dir> <branch dir>`. To see a difference, `TILES_DIFF_SHOW='<log>|<path name>|<from ms>|<to ms>' cargo test -p tiles-cli --lib wrap::differential::tests::show -- --ignored --nocapture` prints that path's frames in the span, row by row, with their cursor and pictures, and the card rows at each quiet point |
| bench | `python3 scripts/bench-gate.py --base <a checkout of main> --head .`; one side alone: `cargo run --release -p tiles-bench --bin bench-stream -- --bench` |
| release build | `TILES_VERSION=0.0.1 RUSTFLAGS="$(sh scripts/release-rustflags.sh)" cargo build --release --locked -p tiles-cli`, then `python3 scripts/check-release-binary.py target/release/tiles`. A nightly build adds `--features nightly` to the build and `--nightly` to the check, which then fails a binary that lacks the commands not yet in stable releases (`tiles pane` and its two tools, ADR-197) |
| no network | `scripts/no-network.py`, on Linux with strace |
| licences and advisories | `cargo deny check`, `cargo audit`, `cargo machete`, `python3 scripts/check-docs.py`, `python3 scripts/check-network-owners.py`, `python3 scripts/check-words.py`, `python3 -m unittest scripts/test_policy_scripts.py` |
| secrets | gitleaks, from `scripts/fetch-gitleaks.sh`, over the tree and every commit |
| fuzz | `cargo +nightly-2026-10-01 fuzz build`, then the targets in [fuzz/README.md](../fuzz/README.md) one after another, 60 seconds each: on a pull request the security readers and the targets its changes reach, as `scripts/ci-plan.py` names them, and every target on main |
| model tests | `cargo build -p tiles-term --example tear-models` and `cargo build -p tiles-cli --example tear-mcp`; for each host, its pinned tokens through `sh crates/tiles-term/tear/replay.sh <host> [its list]` (for `tear-mcp`, `TEAR_CALL_TIMEOUT_MS=60000 sh crates/tiles-term/tear/replay.sh target/debug/examples/tear-mcp crates/tiles-cli/tear/mcp-replays.txt`), then `tear test --host target/debug/examples/tear-models --runs 300 --seed 1`, with the tear command at the pinned commit ([ADR-147](adr/ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md)); for `tear-mcp`, as CI runs it, `tear test --host target/debug/examples/tear-mcp --test mcp-wire --test card-relay --runs 300 --seed 1`, then `pane-frames`, which draws real cards, for 60 trials with a minute a step (`TEAR_CALL_TIMEOUT_MS=60000 tear test --host target/debug/examples/tear-mcp --test pane-frames --runs 60 --seed 1`) ([ADR-209](adr/ADR-209-frame-bounds-are-model-tested-in-bytes-pictures-cards-and-memory-held.md)) |
| proofs | `sh verify/formal/kitty/check.sh` |
| frame model | `sh verify/formal/pipe/check.sh`. On a pull request it runs only when a file it reads changes, as `scripts/ci-plan.py` lists them, and `checks passed` fails if it skipped otherwise; a push to main runs it whatever the main gate finds ([ADR-026](adr/ADR-026-formal-verification.md#amendment-2026-12-31-the-frame-model-runs-on-a-pull-request-only-when-its-inputs-change)) |
| steering files | `AUTHOR_ASSOCIATION=NONE CHANGED_FILES=<n> python3 scripts/steering-files.py <changed files>`, the files as the API lists them, one JSON object a line, and `<n>` the number of lines in that list. It fails a pull request from anyone but a maintainer (OWNER, MEMBER or COLLABORATOR, or a branch of this repository: set `REPO` and `HEAD_REPO` the same) that touches a file agents read as instructions or run as hooks, or a workflow or action file under `.github/workflows/` or `.github/actions/`. Its own workflow, `.github/workflows/steering-files.yml`, runs the base branch's copy of the script but is itself read from the pull request, and `checks passed` does not wait for it |
| dispatch a nightly | on a push to `main` only, once the Linux jobs passed: `gh workflow run release.yml --ref main -f channel=nightly` ([docs/release.md](release.md#nightly)) |
| mark a failed nightly | on a push to `main` only, when the macOS job failed or was cancelled; the script tells a timeout, a job that ran its full time limit, from a cancel for want of a runner or by a newer push: `python3 scripts/nightly-gate.py bad <sha>`, then `gh release edit <tag> --draft=true --notes <notes>` for each tag it prints, with its notes |
| checks passed | the one required check; it waits for the rest and fails when any job of the run, each matrix leg on its own, did not pass or skip (`scripts/ci-checks-passed.py`, [ADR-180](adr/ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)), except the advisory jobs it names: time budget, and bench until its noise on a hosted runner is measured ([ADR-181](adr/ADR-181-a-pull-request-is-benched-against-its-base-on-one-runner.md)). On a pull request's newest run, a macOS job GitHub refused a runner passes when a maintainer's `mac-verdict` commit status on the head stands in for it ([ADR-239](adr/ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md#amendment-2026-12-30-a-mac-verdict-stands-in-for-a-refused-macos-job)). On a pull request that is not a draft it also fails unless lint and test (macOS) ran and passed, the plan skipped it, or a `mac-verdict` stands in for its refusal ([ADR-191](adr/ADR-191-a-draft-pull-request-runs-linux-alone-and-a-ready-one-needs-macos.md)). |
| mutants (not required) | `cargo mutants --in-diff <diff>` on a pull request that changes a file `.cargo/mutants.toml` names; every Sunday at 07:17 UTC `cargo mutants --shard <k>/32` for k from 0 to 31, six shards at a time ([ADR-154](adr/ADR-154-mutation-testing-names-the-changes-the-tests-miss.md)) |

A change to docs text alone skips the jobs it cannot reach. A pull request from a fork runs the short checks until a maintainer adds `full-ci` ([ADR-064](adr/ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md)). The macOS jobs, the scheduled runs and the release run only when the repository variable `PUBLIC` is `true` ([ADR-101](adr/ADR-101-one-required-check-and-a-private-phase.md)). A pull request that changes a file the release's macOS jobs run also gets the release dry run, `.github/workflows/release-dry-run.yml`: the release's build, bottle-tag, sign and package steps with no secret and nothing published ([ADR-183](adr/ADR-183-release-builds-arm64-on-free-intel-runners.md)).

`lint and test (macOS)` runs on Apple silicon (`macos-15`) for every event ([ADR-243](adr/ADR-243-every-macos-job-but-the-intel-build-runs-on-apple-silicon-and-a-refused-one-is-re-run.md)), and on a pull request skips when no changed file can build or test differently on macOS. When GitHub cancels a CI macOS job because no runner took it, `.github/workflows/macos-rerun.yml`, every 10 minutes, re-runs it, at most three times a run and 20 minutes apart, while the run is still its branch's head and no other job but an advisory one failed ([ADR-239](adr/ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md)). One by hand: `GITHUB_TOKEN=<token> GITHUB_REPOSITORY=tileshq/tiles JUDGES='checks passed' ADVISORY=$'time budget\nbench' python3 scripts/ci-macos-rerun.py`.

A draft pull request runs every job but lint and test (macOS); marking it ready starts a run with every job, and a pull request opened as ready runs macOS on every push, as the plan above allows ([ADR-191](adr/ADR-191-a-draft-pull-request-runs-linux-alone-and-a-ready-one-needs-macos.md)).

## Rules that are easy to miss

- A new output path to the terminal joins the hostile-text tests over `fixtures/hostile/text.json`.
- `TILES_BLESS=1 cargo test` rewrites the golden images. Use it only for a visual change you meant, and show the before, after and difference pictures. Never use it to make a failing comparison pass ([ADR-006](adr/ADR-006-quality.md)).
- The same variable rewrites the golden texts in `crates/tiles-cli/tests/words/`, which hold what Tiles says of an Omni login it cannot use and the files `tiles setup --dry-run --verbose` lists. Use it only for a change of words you meant; the diff is what a user will read. `scripts/check-words.py` refuses a command a user is told to run without the argument it needs, and an internal name, in those texts and in every string the shipped code holds.
- A new chart form is a file in `crates/tiles-engine/assets/forms/` listed in `forms::EMBEDDED`, a fixture in `tests/intents/`, its golden images, a `<form>-worst` case ([ADR-049](adr/ADR-049-worst-case-cards.md)) and a page in `verify/cli/features/`. `TILES_DEV_ASSETS=<dir>` makes a debug build read forms from disk.
- A change to skia-safe's version or features must match a prebuilt archive for macOS arm64, macOS x86_64 and Linux x86_64 ([ADR-002](adr/ADR-002-native-engine.md)) and updates `scripts/skia-binaries.sha256` ([ADR-014](adr/ADR-014-release-integrity.md)).
- Read a coding tool's own documentation for the installed version before you build on its extension API ([ADR-011](adr/ADR-011-surfaces-v0-1.md)). Try real sessions from a scratch folder outside any repository.
- Everything in a tool result reaches the model provider. A chart result carries no picture, and a card drawn from Omni rows carries no values unless the user opted in ([ADR-013](adr/ADR-013-data-stays-local.md)).
- Omni code is tested only against the recordings in `fixtures/omni/`, through the replay server in `crates/tiles-omni/src/replay.rs`, which refuses a call it has no recording for ([ADR-008](adr/ADR-008-data-sources.md)). Real company data and credentials never go into a test.
- Each decision has a [record](adr/README.md). A change that contradicts one adds a new record that supersedes it.
