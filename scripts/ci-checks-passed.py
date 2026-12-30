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

Anything it cannot read, an API error or a list that lacks this job, fails
the check: a required check that cannot see the jobs does not pass them.

A skipped job passes, but the macOS job, named in MACOS, must have run and
passed on a pull request (ADR-191). It may skip only when the pull request is
a draft now, which cannot merge, or when the plan skipped it (SKIP_MACOS
`true`: docs text alone, ADR-064, or no file macOS can see differently,
ADR-239). The check reads the draft state live from the API, not from the
event: a re-run of a draft's run replays the draft event after the pull
request is ready. Only the JSON boolean true is a draft, and a pull request
it cannot read fails the check.

Reads GITHUB_API_URL, GITHUB_REPOSITORY, GITHUB_RUN_ID, GITHUB_RUN_ATTEMPT,
GITHUB_TOKEN, SELF (this job's name), ADVISORY (one job name a line), EVENT
(github.event_name), PR_NUMBER (github.event.pull_request.number), SKIP_MACOS
(the plan's skip-macos output) and MACOS (the macOS job's name).
"""

from __future__ import annotations

import json
import os
import sys
import urllib.request
from typing import Callable

Api = Callable[[str], object]

PASSED = {"success", "skipped"}
MACOS = "lint and test (macOS)"


def jobs_of(api: Api, repo: str, run_id: str, attempt: str) -> list[dict]:
    jobs: list[dict] = []
    page = 1
    while True:
        listed = api(f"/repos/{repo}/actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100&page={page}")
        jobs.extend(listed["jobs"])
        if len(jobs) >= listed["total_count"] or not listed["jobs"]:
            return jobs
        page += 1


def problems(jobs: list[dict], own: str, advisory: set[str]) -> list[str]:
    """One line per job that keeps the check from passing; none means pass."""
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
            found.append(f"{name} concluded {job['conclusion']}")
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
    repo = env.get("GITHUB_REPOSITORY", "")
    event = env.get("EVENT", "")
    try:
        jobs = jobs_of(api, repo, env.get("GITHUB_RUN_ID", ""), env.get("GITHUB_RUN_ATTEMPT", "1"))
        found = problems(jobs, own, advisory)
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
    for line in found:
        print(f"::error::{line}.")
    if found:
        return 1
    if event == "pull_request" and draft is True:
        print(f"A draft pull request: {env.get('MACOS', MACOS)} may skip until it is marked ready.")
    checked = sum(1 for job in jobs if job["name"] != own and job["name"] not in advisory)
    print(f"All {checked} jobs of this run attempt but this one and the advisory ones passed or were skipped.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
