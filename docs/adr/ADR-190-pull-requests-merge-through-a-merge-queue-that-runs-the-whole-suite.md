# ADR-190: Pull requests merge through a merge queue that runs the whole suite on what main will hold

- Status: Accepted; amends [ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md)'s main gate (it also skips on a tree a merge queue run passed on), [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md)'s plan, concurrency and branch checks, and [ADR-101](ADR-101-one-required-check-and-a-private-phase.md)'s required check, which must also pass on the queue
- Date: 2026-12-23
- Decision: `ci.yml` runs on `merge_group`, where every job a pull request runs runs too, macOS included, but the title check and bench; `checks passed` is required on the pull request and on the queue; queue runs are never cancelled; the main gate skips a push whose tree a queue run passed on; the owner turns the queue on in the `main` ruleset; the maintainers' merge path queues no outside author's pull request without the owner's word, and no pull request touching CI, secrets or write permissions without a maintainer read at its exact head

## Context

A pull request's CI tests GitHub's merge ref: its head merged into main as main stood when the run started. The `main` ruleset requires `checks passed` but not an up-to-date branch (`strict_required_status_checks_policy: false`), so a pull request can merge onto a main that moved after its run. Two merges that each passed can break main together, and a merge that git calls clean can still put a hunk in the wrong function.

It also means the [ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md) gate almost never skips. Its log on the 30 pushes to main before 23 December 2026 22:02Z shows every one ran every job because the squash commit's tree was not the pull request head's tree: each head was behind main. So every merge ran the whole suite twice, macOS included, and the second run tested a tree nothing had tested before it reached main.

GitHub's merge queue fixes both. A pull request whose required checks pass joins the queue; GitHub builds a temporary branch, `gh-readonly-queue/main/pr-<number>-<sha>`, holding main, the entries ahead of it and this pull request, and asks for the required checks on it through the `merge_group` event. Only when they pass does it put those commits on main. What main receives is what was tested.

The macOS job, `lint and test (macOS)` ([ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md)), runs about 20 to 25 minutes once it has a runner, and waited 36 minutes for one on the last full run on main (run 51448554893); `frame model` takes 21 to 41 minutes. A queue entry's run is therefore about 45 to 65 minutes. Main took 23 to 30 merges a day from 21 to 23 December.

## Decision

### The queue runs the whole suite

- `ci.yml` runs on `merge_group` (type `checks_requested`, the one GitHub sends). Every job a pull request runs, runs on a queue run with the same steps: the plan, both Linux rust jobs, `lint and test (macOS)` while `PUBLIC` is `true`, `recorded sessions`, the release build, `no network`, add-ons, policy, every fuzz target, `model tests` at the pull request's budget, both proofs, `frame model`, secrets, `checks passed` and `time budget`.
- Two jobs read a pull request itself and run on pull requests alone: `title and description`, which needs a pull request's text (a group has none of its own, and each pull request passed this job before it could join), and `bench`, advisory and compared with its base on the pull request ([ADR-181](ADR-181-a-pull-request-is-benched-against-its-base-on-one-runner.md)). Both show as skipped on a queue run, which `checks passed` and [ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)'s per-job read accept.
- `checks passed` reports on `merge_group` exactly as on `pull_request`: the same `needs`, the same `FAILED` test, and `scripts/ci-checks-passed.py` reading every job of the run attempt, leg by leg. A macOS job GitHub cancels for want of a runner fails it, so the queue drops that entry; re-queue the pull request.
- `CiWorkflow` fails when any `if:` in `ci.yml` that names `pull_request` does not also name `merge_group`, outside those two jobs.

### Concurrency

The workflow's group stays `ci-<event>-<ref>`. Every queue entry has a ref of its own, so no two queue runs share a group, and `cancel-in-progress` is `false` for `merge_group`: the queue, not a newer run, decides when an entry's run stops. Pushes and pull requests still cancel their older runs.

### The plan

`scripts/ci-plan.py` plans a queue run as a pull request's. It is never outside. Its diff is what the group's commit adds to `github.event.merge_group.base_sha`, fetched if the checkout lacks it; a missing or unreadable base runs every job. If GitHub builds an entry on main, that diff also holds the entries ahead of it and skips less; if on the entry ahead, that entry's own run tested the rest, and with "Only merge non-failing pull requests" on, no entry that failed merges.

### What a queue run trusts

A merge group is built only from pull requests already in the queue, and one joins only when its own `checks passed` has passed. An outside pull request fails that check until a maintainer adds `full-ci` ([ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md)), and adding the label runs its full suite, macOS included, on the pull request first. For a pull request that does not touch `.github/workflows`, a queue run therefore runs its code only on runners its own run already used, under the workflows already on main. `checks passed` counts a queue run as full, as it does a push. `CiPlan` and `CiWorkflow` pin each part: a queue run is never outside, the event type is `checks_requested` alone, and `FULL` still requires the label on an outside pull request.

A pull request that edits `.github/workflows` is different. A `merge_group` run uses the workflow files of the queued commit, so the pull request's own workflow edits run on a branch of this repository, with the repository's secrets and whatever token permissions those edits ask for, before the pull request lands and even if its queue entry fails. Its own pull request run, from a fork, had neither. `CiWorkflow` cannot see this: it reads only the workflows already on the branch under test, not those a queued pull request brings.

What `ci.yml` can reach today:

- the repository secret `PR_DENY_WORDS`;
- a `GITHUB_TOKEN` whose default is read, though a workflow can ask for write;
- not the release environment's `TAP_DEPLOY_KEY`, `TILES_DESIGN_DEPLOY_KEY` or `TILES_SIGNING_KEY`, which are restricted to `v*` tags. The `APPLE_*` secrets `release.yml` names are not repository or release environment secrets. Organization secrets, if any, are not listed here (no admin view).

#### The control: a guard before the queue

Decided by the owner, 24 Dec 2026. The control is the maintainers' merge path, not a GitHub setting. A guard in the maintainers' merge tooling, run before a pull request is queued or merged, refuses:

1. any pull request whose author is not on the known-author list (the owner and the project's bot identity), unless the owner says so in writing for that pull request;
2. any pull request, the maintainers' own included, that touches `.github/**` or adds a `secrets.*` reference or a write permission, unless a maintainer read naming that change at that exact head is on record.

In plain words: pull requests from outside authors are never queued without the owner's word; the maintainers' ordinary pull requests go through; any pull request touching CI, secrets or write permissions gets a maintainer read at its exact head before it is queued.

The risk that remains: a `merge_group` run executes the queued commit's workflow files with the repository's secrets, and the guard lives outside the repository, so a maintainer who queues a pull request by hand bypasses it. This record's pull request changes no ruleset, CODEOWNERS file or workflow for the control.

### The drawing label on the queue

`recorded sessions` compares the group's commit with its first parent: the queue as it stands before this pull request, since a squash merge makes one commit an entry. A queue run's event carries no labels, so the step right after the checkout, which keeps no credentials, runs `scripts/ci-queue-label.py`: before the toolchain is installed or anything is built, and the one step given the token. The script reads the pull request number from the entry's ref and accepts only when the API shows that pull request open into main with `draws-differently`. Any doubt accepts nothing, and a drawing change then fails the entry. The job may read pull requests (`pull-requests: read`) for this.

### The main gate

`scripts/ci-main-gate.py` first tries a second proof, then ADR-055's. A push skips the heavy jobs when:

1. The pushed commit's tree is the tree of the head commit of this workflow's newest `merge_group` run on that tree, among its newest 100 `merge_group` runs (looked up by `head_commit.tree_id`, so the commit itself need not match).
2. That run's branch starts `gh-readonly-queue/main/` and its head repository is this one.
3. It completed with success, its one `checks passed` job succeeded, and every other job succeeded, except `main gate`, `title and description` and `bench`, which may only skip.

A run whose macOS job skipped (while `PUBLIC` is not `true`), or whose build jobs skipped on docs alone, proves nothing, and main runs everything. An API error in either proof runs everything.

### Branch checks

`branch.yml` ignores `gh-readonly-queue/**`: the queue's branches run the whole of `ci.yml` instead.

### The owner's one change: the `main` ruleset

No setting changes in this record's pull request. The owner edits ruleset `main` (Settings, Rules, Rulesets, `main`), ticks **Require merge queue**, and sets:

| Setting | Value | Why |
|---|---|---|
| Merge method | Squash | The only method the repository allows today |
| Build concurrency | 3 | About 1.25 merges an hour on average at about an hour an entry needs 2; 3 covers bursts and leaves room within GitHub's limit of 5 macOS jobs at once for pull request runs |
| Only merge non-failing pull requests | On | Every entry must pass on its own; the plan's diff relies on it |
| Status check timeout | 120 minutes | A run is 45 to 65 minutes, macOS runner wait included; the macOS job's own limit is 60 |
| Minimum group size | 1 | A lone pull request starts at once |
| Maximum group size | 3 | Entries that passed merge together; more than the build concurrency could never be ready at once |
| Wait time to meet minimum group size | 0 minutes | With a minimum of 1 there is nothing to wait for |

**Require status checks to pass** keeps `checks passed` as its one check, unchanged.

## Consequences

- Main receives only trees that passed the whole suite, macOS included. A merge still costs two full runs, as today, but the second, the queue's, runs before the merge on what main will hold, and the push to main then skips its heavy jobs instead of testing that tree again. A merge waits about an hour longer than a direct one.
- A pull request is merged by adding it to the queue: "Merge when ready", or `gh pr merge`, which queues it once its checks pass. `--admin` still merges directly, past the queue.
- A pull request reaches the queue through the maintainers' guard (see The control: a guard before the queue); queueing one by hand bypasses it.
- A queue entry that fails, a cancelled macOS job included, leaves the queue, and the pull request has to be queued again.
- A push that bypasses the queue runs ADR-055's proof as before.
- Jobs that can see a secret or the run's token, before and after this record:

| Workflow, job | Holds | Triggers before | After |
|---|---|---|---|
| ci.yml `pull-request-text` | `PR_DENY_WORDS`, token | `if` pull_request only | same; never runs on merge_group |
| ci.yml `main-gate` | token | `if` push only | same |
| ci.yml `checks-passed`, `budget` | token (contents, actions read) | pull_request, push, schedule, dispatch | also merge_group, under the workflows on main; a queued pull request's own workflow edits run there with the repository's secrets (see What a queue run trusts) |
| ci.yml `differential` | none | pull_request | token (pull requests read) in one step, merge_group only |
| pull-request.yml, harness-watch.yml, release.yml | their secrets | pull_request edited; schedule, dispatch; tag push | unchanged, no merge_group |

  `CiWorkflow` fails when a job of ci.yml that can run on `merge_group` names a secret anywhere in its `env`, `with`, `run` or other values, or asks for `id-token`, when any job but `pull-request-text` names a secret, and when another workflow triggers on `merge_group`. It reads the workflows on the branch under test only.
- Tests: `CiMainGate` (the queue case in `fixtures/github/ci-main-gate/queue-skip.json` and edits of it), `CiPlan`, `CiQueueLabel` and `CiWorkflow` in `scripts/test_policy_scripts.py`.
