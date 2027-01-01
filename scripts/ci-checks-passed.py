#!/usr/bin/env python3
"""Fail the required check when any job of this run attempt did not pass (ADR-180).

`needs.<job>.result` gives one result for a matrix job, and GitHub does not
document how its legs make that result. On one run a `lint (macOS)` leg that
GitHub cancelled before any runner took it left `needs.rust-lint.result`
reading success, and `checks passed` went green without macOS lint. So the
`checks passed` job also reads every job of its own run attempt from the
GitHub API, matrix legs one by one, and fails unless each finished with
success or skipped. It leaves out itself and the advisory jobs named in
ADVISORY, which may still be running beside it.

One cancelled job may pass (ADR-239, amended 2026-12-30): a pull request's
macOS job that GitHub refused a runner, as scripts/ci-macos-rerun.py tells a
refusal, when the run is still its open pull request's newest run at that
pull request's head (as scripts/ci-macos-rerun.py tells a run at its head),
and the newest commit status with the context `mac-verdict` on the run's own
head commit is `success`, was set by a person's account (not a workflow's
token or any other app), was set no earlier than
the run was created, and its description reads `<machine> arm64 batch <id>`.
A macOS job that ran and failed, or was cancelled any other way, never
passes this way, and a run of any other event never reads the status.

Anything it cannot read, an API error or a list that lacks this job, fails
the check: a required check that cannot see the jobs does not pass them.

A skipped job passes, but the macOS job, named in MACOS, must have run and
passed on a pull request, or been refused a runner with a `mac-verdict`
standing in as above (ADR-191). It may skip only when the pull request is
a draft now, which cannot merge, or when the plan skipped it (SKIP_MACOS
`true`: docs text alone, ADR-064, or no file macOS can see differently,
ADR-239). The check reads the draft state live from the API, not from the
event: a re-run of a draft's run replays the draft event after the pull
request is ready. Only the JSON boolean true is a draft, and a pull request
it cannot read fails the check.

The frame model, named in FRAME_MODEL, may skip on a pull request only when
the plan skipped it (SKIP_FRAME_MODEL `true`: docs text or add-ons alone,
ADR-064, or no input of the model changed, ADR-026 amended 2026-12-31). A
skip the plan did not make fails the check.

Reads GITHUB_API_URL, GITHUB_REPOSITORY, GITHUB_RUN_ID, GITHUB_RUN_ATTEMPT,
GITHUB_TOKEN, SELF (this job's name), ADVISORY (one job name a line), EVENT
(github.event_name), PR_NUMBER (github.event.pull_request.number), SKIP_MACOS
(the plan's skip-macos output), MACOS (the macOS job's name), SKIP_FRAME_MODEL
(the plan's skip-frame-model output) and FRAME_MODEL (the frame model job's
name).
"""

from __future__ import annotations

import importlib.util
import json
import os
import re
import sys
import urllib.request
from pathlib import Path
from typing import Callable

Api = Callable[[str], object]

PASSED = {"success", "skipped"}
MACOS = "lint and test (macOS)"
FRAME_MODEL = "frame model"

VERDICT = "mac-verdict"
# A status set with a workflow's token: no run of CI may pass itself.
WORKFLOW_BOT = "github-actions[bot]"
FULL_SHA = re.compile(r"[0-9a-f]{40}")
DESCRIBED = re.compile(r"\S+ arm64 batch \S+")
NOT_ARM = re.compile(r"x86_64|x86-64|amd64|intel|rosetta", re.IGNORECASE)


def _rerun_rules():
    """scripts/ci-macos-rerun.py, whose test of a refusal this check shares."""
    path = Path(__file__).resolve().with_name("ci-macos-rerun.py")
    spec = importlib.util.spec_from_file_location("ci_macos_rerun", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


rules = _rerun_rules()


def jobs_of(api: Api, repo: str, run_id: str, attempt: str) -> list[dict]:
    jobs: list[dict] = []
    page = 1
    while True:
        listed = api(f"/repos/{repo}/actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100&page={page}")
        jobs.extend(listed["jobs"])
        if len(jobs) >= listed["total_count"] or not listed["jobs"]:
            return jobs
        page += 1


def concluded(job: dict) -> str | None:
    """The line a job that did not pass gives, as no stand-in can change it."""
    return f"{job['name']} concluded {job['conclusion']}"


def problems(jobs: list[dict], own: str, advisory: set[str], judge: Callable[[dict], str | None] = concluded) -> list[str]:
    """One line per job that keeps the check from passing; none means pass.

    `judge` reads a finished job that did not pass: its line, or None when
    something stands in for it.
    """
    if not any(job["name"] == own for job in jobs):
        return [f"The job list does not hold this job, {own}, so it is not this run attempt's list"]
    found = []
    for job in jobs:
        name = job["name"]
        if name == own or name in advisory:
            continue
        if job["status"] != "completed":
            found.append(f"{name} is {job['status']}, not finished")
        elif job["conclusion"] not in PASSED:
            line = judge(job)
            if line is not None:
                found.append(line)
    return found


def draft_now(api: Api, repo: str, number: str) -> object:
    """The pull request's draft field as the API holds it now."""
    return api(f"/repos/{repo}/pulls/{number}")["draft"]


def unrun_macos(jobs: list[dict], event: str, draft: object, skip_macos: str, macos: str) -> list[str]:
    """The line that keeps the check from passing when macOS did not run but had to; none means pass.

    `draft` is the pull request's draft field read live; only True lets macOS skip.
    A macOS job that ran and did not pass is `problems`' to report.
    """
    if event != "pull_request" or draft is True or skip_macos == "true":
        return []
    must = "and it must run on a pull request that is not a draft unless the plan skips it"
    found = [job for job in jobs if job["name"] == macos]
    if not found:
        return [f"{macos} is not in this run attempt's job list, {must}"]
    return [f"{macos} concluded skipped, {must}" for job in found if job["conclusion"] == "skipped"]


def unrun_frame_model(jobs: list[dict], event: str, skip_frame_model: str, frame_model: str) -> list[str]:
    """The line that keeps the check from passing when the frame model skipped but the plan did not skip it; none means pass.

    A frame model that ran and did not pass is `problems`' to report.
    """
    if event != "pull_request" or skip_frame_model == "true":
        return []
    must = "and it must run on a pull request unless the plan skips it"
    return [f"{job['name']} concluded skipped, {must}" for job in jobs if job["name"] == frame_model and job["conclusion"] == "skipped"]


class MacVerdict:
    """Judges a finished job that did not pass, letting a `mac-verdict` status stand in for a refused macOS job.

    `notes` gathers a line for each job a status stood in for.
    """

    def __init__(self, api: Api, repo: str, run_id: str, attempt: str):
        self.api, self.repo, self.run_id, self.attempt = api, repo, run_id, attempt
        self.notes: list[str] = []
        self._status: tuple[bool, str] | None = None

    def original(self, job: dict) -> dict:
        """The record of the attempt a job last ran in.

        A re-run of some jobs lists each job it did not re-run again, under
        the new attempt, with the new attempt's created_at but the old
        completed_at; that record no longer shows how long the job waited,
        so the attempt it came from is read for the record it repeats.
        """
        created, ended = rules.when(job.get("created_at")), rules.when(job.get("completed_at"))
        if created is None or ended is None or ended >= created:
            return job
        for earlier in range(int(self.attempt) - 1, 0, -1):
            for other in jobs_of(self.api, self.repo, self.run_id, str(earlier)):
                if other.get("name") != job.get("name") or other.get("completed_at") != job.get("completed_at"):
                    continue
                queued = rules.when(other.get("created_at"))
                if queued is not None and queued <= ended:
                    return other
        return job

    def status(self) -> tuple[bool, str]:
        """Whether the newest `mac-verdict` status on this run's head commit passes it, and what it says."""
        if self._status is None:
            self._status = self._read()
        return self._status

    def _get(self, method: str, path: str) -> object:
        if method != "GET":
            raise ValueError(f"the gate only reads, and was asked to {method} {path}")
        return self.api(path)

    def _read(self) -> tuple[bool, str]:
        run = self.api(f"/repos/{self.repo}/actions/runs/{self.run_id}")
        event, sha = run.get("event"), run.get("head_sha") or ""
        if event != "pull_request":
            return False, f"a {VERDICT} status stands in only on a pull request's run, and this is a run of {event}"
        if not FULL_SHA.fullmatch(sha):
            return False, f"this run names no head commit ({sha!r})"
        created = rules.when(run.get("created_at"))
        if created is None:
            return False, f"this run names no time it was created ({run.get('created_at')!r})"
        moved = rules.head(self._get, self.repo, run)
        if moved:
            return False, f"this run is not its open pull request's newest run at its head ({moved}), so no {VERDICT} status is read"
        # Newest first, as GitHub lists a commit's statuses.
        statuses = self.api(f"/repos/{self.repo}/commits/{sha}/statuses?per_page=100")
        status = next((one for one in statuses if one.get("context") == VERDICT), None)
        if status is None:
            return False, f"no {VERDICT} status is set on this run's head, {sha}"
        state, text = status.get("state"), status.get("description") or ""
        if state != "success":
            return False, f"the {VERDICT} status on {sha} is {state} ({text})"
        creator = status.get("creator") or {}
        if creator.get("login") == WORKFLOW_BOT:
            return False, f"the {VERDICT} status on {sha} was set by a workflow, which may not pass a run"
        # A person sets the verdict: no GitHub App that can write statuses may.
        if creator.get("type") != "User":
            return False, f"the {VERDICT} status on {sha} was not set by a person ({creator.get('login')!r}, {creator.get('type')!r})"
        set_at = rules.when(status.get("created_at"))
        if set_at is None:
            return False, f"the {VERDICT} status on {sha} names no time it was set ({status.get('created_at')!r})"
        if set_at < created:
            return False, f"the {VERDICT} status on {sha} was set at {status['created_at']}, before this run was created at {run['created_at']}"
        if not DESCRIBED.fullmatch(text) or NOT_ARM.search(text):
            return False, f"the {VERDICT} status on {sha} does not read <machine> arm64 batch <id> ({text!r})"
        return True, f"the {VERDICT} status on {sha} stands in for it: {text}"

    def __call__(self, job: dict) -> str | None:
        if job["conclusion"] != "cancelled" or not rules.is_macos(job) or not rules.is_refused(self.original(job)):
            return concluded(job)
        passes, says = self.status()
        if not passes:
            return f"{job['name']} was refused a runner, and {says}"
        self.notes.append(f"{job['name']} was refused a runner; {says}")
        return None


def github(base: str, token: str) -> Api:
    def get(path: str) -> object:
        request = urllib.request.Request(
            base + path,
            headers={
                "Accept": "application/vnd.github+json",
                "Authorization": f"Bearer {token}",
                "X-GitHub-Api-Version": "2022-11-28",
            },
        )
        with urllib.request.urlopen(request, timeout=20) as response:
            return json.load(response)

    return get


def main() -> int:
    env = os.environ
    own = env.get("SELF", "checks passed")
    advisory = {line.strip() for line in env.get("ADVISORY", "").splitlines() if line.strip()}
    api = github(env.get("GITHUB_API_URL", "https://api.github.com"), env.get("GITHUB_TOKEN", ""))
    repo, run_id, attempt = env.get("GITHUB_REPOSITORY", ""), env.get("GITHUB_RUN_ID", ""), env.get("GITHUB_RUN_ATTEMPT", "1")
    event = env.get("EVENT", "")
    judge = MacVerdict(api, repo, run_id, attempt)
    try:
        jobs = jobs_of(api, repo, run_id, attempt)
        found = problems(jobs, own, advisory, judge)
    except Exception as error:
        print(f"::error::The jobs of this run attempt could not be read ({type(error).__name__}: {error}).")
        return 1
    draft = None
    if event == "pull_request":
        try:
            draft = draft_now(api, repo, env.get("PR_NUMBER", ""))
        except Exception as error:
            print(f"::error::The pull request's draft state could not be read ({type(error).__name__}: {error}).")
            return 1
    found += unrun_macos(jobs, event, draft, env.get("SKIP_MACOS", ""), env.get("MACOS", MACOS))
    found += unrun_frame_model(jobs, event, env.get("SKIP_FRAME_MODEL", ""), env.get("FRAME_MODEL", FRAME_MODEL))
    for line in found:
        print(f"::error::{line}.")
    if found:
        return 1
    if event == "pull_request" and draft is True:
        print(f"A draft pull request: {env.get('MACOS', MACOS)} may skip until it is marked ready.")
    for line in judge.notes:
        print(f"::notice::{line}.")
    checked = sum(1 for job in jobs if job["name"] != own and job["name"] not in advisory)
    if judge.notes:
        print(f"All {checked} jobs of this run attempt but this one and the advisory ones passed or were skipped, or a {VERDICT} status stood in.")
    else:
        print(f"All {checked} jobs of this run attempt but this one and the advisory ones passed or were skipped.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
