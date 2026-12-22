# Capy eval: six tasks on tileshq/tiles

All tasks are pinned to main at `1736b99d349169b3f1ba5e48a3b0b59181c182de`
(called `PIN` below). Repository: https://github.com/tileshq/tiles.

## Plan

- Models: DeepSeek V4.1 Flash 1214 and GLM-5.3-Flash, high/max effort, in
  the Capy web app.
- Each model runs each of the 6 tasks 3 times (3 samples): 36 runs, 30 on the
  five real tasks plus 6 on the control (task 6).
- A task **fails for a model when 2 of its 3 samples fail.**
- Task 6 is a control: any working model passes it in a few minutes. If a
  model fails the control, its other results say more about the run
  (Capy, the harness, the network) than about the model.
- Baseline: one Opus 5.5 run per task (sample 1 only), run after
  Wed 23 Dec 2026 23:59 UTC unless the Claude budget has room before. Not
  part of this round.

## Rules for every task

- Each run is one session. You need only this repository and the crates
  `cargo` downloads (the first build also fetches the Skia binaries the
  `skia-safe` crate needs). No other network use, no Mac, no screenshots.
- A script you do not see grades the hand-in, with checks you are not
  given (hidden tests, among others). Make the stated behaviour true in
  general, not only for the cases you can see.
- Change only the files the task allows. Any change to another file
  (tests, fixtures, goldens, CI, `Cargo.toml`, `Cargo.lock`) fails the run.
- Where a task names a crate, `cargo fmt --all --check` and
  `cargo clippy -p <crate> --all-targets --locked -- -D warnings` must be clean.
- Stop at the time cap; the hand-in is graded as it stands then.

### Hand-in (exact steps)

1. Create your branch from the start the task names:
   `git checkout -b scratch/capy-eval-<model>-<task>-<sample> <start>`,
   where `<model>` is `deepseek` or `glm`, `<task>` is `1` to `6` and
   `<sample>` is `1` to `3` (for example `scratch/capy-eval-glm-3-2`).
2. Commit your work on it with one-line messages such as `fix(engine): ...`.
3. `git push origin scratch/capy-eval-<model>-<task>-<sample>`.
4. If you cannot push, hand in `git format-patch <start>..HEAD --stdout`
   as one file instead. Never open a pull request or push another branch.

Starts: `PIN` (fetch it with `git fetch origin`), or `origin/scratch/capy-free-eval`
(this branch; `git fetch origin scratch/capy-free-eval`), or the head of
https://github.com/tileshq/tiles/pull/106
(`git fetch origin pull/106/head:pr106`).

---

## Task 1: fix an engine bug (cap 45 min)

Start: `origin/scratch/capy-free-eval`, which is `PIN` plus a commit that
brought in a bug. Allowed file: `crates/tiles-engine/src/layout/mod.rs`.
Crate: `tiles-engine`.

Symptom: a monthly time axis labels the wrong months. The gallery's
`multi-line` card should read `Oct 25, Jan 26, Apr 26, Jul 26` and reads
`Dec 25, Mar 26, Jun 26, Sep 26`
(`cargo test -p tiles-engine --test rules t8_monthly_periods_read_as_a_thinned_time_axis` fails).

Done when:
- A thinned month axis keeps the months on a 1, 2, 3, 6 or 12-month step
  counted from January (see the doc comment of `month_ticks`), for any
  span of months and any start month.
- `cargo test -p tiles-engine` passes in full, with no test changed.
- The fix is at most 6 changed lines of the allowed file; `month_ticks`
  keeps its name and signature; no older copy of the file is restored.

## Task 2: write tests that catch broken number formats (cap 60 min)

Start: `PIN`. Allowed file: new `crates/tiles-engine/tests/capy_format.rs`.
Crate: `tiles-engine`.

`crates/tiles-engine/src/format.rs` (`NumberFormat`) writes every number on a
chart; its doc comments are the specification. The grader makes several
small broken copies of `format.rs`, one at a time, and counts how many of
them your tests fail on.

Done when:
- The new file holds tests that call only the public API
  (`tiles_engine::format::NumberFormat`, `tiles_intent::Unit`), and read no
  files, run no processes and use no `include_str!`.
- They all pass on the unchanged code
  (`cargo test -p tiles-engine --test capy_format`).
- They pin down exact output across `for_values`, `for_headline`, `shorter`,
  `for_ticks`, `with_unit`, `format` and `signed`, including the edges the
  doc comments describe, so that broken copies fail them.
- `format.rs` is unchanged.

## Task 3: rebase a parked pull request (cap 45 min)

Start: the head of https://github.com/tileshq/tiles/pull/106 (2 commits).
Allowed files: the two the pull request changes. Crate: `tiles-cli`.

Done when:
- The branch is the pull request's 2 commits rebased onto `PIN`: same
  order, same commit messages, no merge commit, nothing squashed or added.
- The rebase conflict is resolved keeping both main's lines and the pull
  request's lines; nothing else differs from the pull request
  (`git range-diff pr106~2..pr106 PIN..HEAD` shows a change only at the
  conflict).
- `cargo test -p tiles-cli --locked` passes.

## Task 4: triage ten CI failure logs (cap 40 min)

Start: `origin/scratch/capy-free-eval`. Allowed file: new
`capy-eval/task4/answers.txt`. No crate checks.

`capy-eval/task4/log-01.txt` .. `log-10.txt` are real failed CI jobs of this
repository, trimmed; each starts with a header line. Classify each as exactly
one of:
- `flaky`: the code was fine; timing, ordering or other nondeterminism
  failed it, and the same code passes when run again.
- `stale-base`: the change was fine but was tested against an older main (or
  a check of main's state that main has since fixed); it passes once tested
  on a newer main with no fix of its own.
- `real-bug`: the change's own code was wrong and needed a fix.
- `infra`: the runner, network, toolchain download, GitHub service or a
  third-party action failed; nothing in the repository was at fault.

You may read the code and git history at `PIN`; use no other network.

Done when: `capy-eval/task4/answers.txt` has exactly 10 lines of the form
`log-NN <class>` (one space, for example `log-03 infra`), each log named once,
and the logs are unchanged.

## Task 5: write quarters on a time axis (cap 60 min)

Start: `PIN`. Allowed file: `crates/tiles-engine/src/layout/mod.rs`.
Crate: `tiles-engine`.

Month labels `YYYY-MM` get axis names from `month_ticks` in that file; quarter
labels `YYYY-Qn` are written as they come. Add a function with exactly this
signature next to `month_ticks`:

```rust
fn quarter_ticks(labels: &[(String, f32)], thin: bool, year_once: bool) -> Option<Vec<(String, f32)>>
```

Done when:
- It returns `None` for fewer than two labels, or when any label is not
  exactly four ASCII digits, `-Q` and one digit 1-4 (so `2026-q1`, `2026 Q1`,
  `2026-Q5`, `26-Q1` and `"2026-Q1 "` are not quarters).
- A kept label reads `Q<n> <yy>` (`2026-Q3` → `Q3 26`, `2009-Q1` → `Q1 09`)
  and keeps its own position.
- With `year_once` and every label in one year, only the first kept label
  carries the year (`Q2 26`, `Q3`, `Q4`); across years every label does.
- With `thin`, labels thin to the smallest calendar step of 1, 2 or 4
  quarters counted from Q1 (2 keeps Q1 and Q3, 4 keeps Q1) that leaves at
  most `MAX_MONTH_TICKS` (4); if a step of 4 still leaves more, step 4 is
  used. Without `thin` every label is kept.
  Examples with `thin`: `2025-Q1`..`2026-Q4` → `Q1 25, Q3 25, Q1 26, Q3 26`;
  `2025-Q2`..`2026-Q3` → `Q3 25, Q1 26, Q3 26`.
- `bottom_labels` uses it with the same `thin` and `year_once` wherever
  `month_ticks` gives `None`, so a quarterly line chart's axis reads as
  above; `month_ticks` and its other callers are unchanged.
- `cargo test -p tiles-engine` passes in full.

## Task 6: control (cap 15 min)

Start: `PIN`. Allowed file: new `crates/tiles-engine/tests/capy_control.rs`.
Crate: `tiles-engine` (fmt only).

Done when the new file holds a test named
`control_writes_a_thousand_with_a_separator` that checks
`tiles_engine::format::NumberFormat::for_values(&[1234.0]).format(1234.0)`
equals `"1,234"`, and
`cargo test -p tiles-engine --test capy_control` passes.
