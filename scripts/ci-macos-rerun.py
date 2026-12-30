#!/usr/bin/env python3
"""Re-run CI's macOS jobs that GitHub cancelled for want of a runner (ADR-239).

GitHub's free macOS runners turn jobs away: the job waits at least 15
minutes, is cancelled with "The job was not acquired by Runner of type hosted
even after multiple attempts", and its record shows no runner (runner_id 0)
and no step. This script finds such refusals among CI's recently finished
runs and re-runs them, which a person did by hand before.

A run is re-run only when all of these hold; anything else, an API error
included, leaves it alone:

  1. It is a run of CI (WORKFLOW) from a branch of this repository, never a
     fork's, and has finished with the conclusion `failure`. A person's
     cancel, or a newer push's through the concurrency group, cancels the
     whole run, which then concludes `cancelled`; a refusal leaves the run
     concluding `failure` through `checks passed`.
  2. It has been re-run fewer than MAX_RERUNS times (its attempt number is at
     most MAX_RERUNS).
  3. A macOS job of its newest attempt was refused: cancelled, with no runner,
     no step, and at least REFUSED_AFTER after it was queued. A cancel with a
     runner is a timeout, and a sooner one a newer push's or a person's.
  4. No other job failed or was cancelled, but the jobs that only judge the
     others (JUDGES, such as `checks passed`) and the advisory ones that never
     block a merge (ADVISORY, such as `bench`): a real failure is not re-run.
  5. It is still its branch's head: its commit is the branch's tip (for a
     pull request, the head of an open pull request) and no newer run of CI
     exists for that branch and event.
  6. When it was re-run before, its newest attempt started at least SPACING
     ago, so re-runs are that far apart. A run too young is left for the next
     sweep.

The re-run is GitHub's "re-run failed jobs", which by 4 re-runs the refused
macOS jobs, the judges that wait for them and a failed advisory job, nothing
else.

It exits 0 whatever it finds, and prints one line per run it looked at; an
API error on one run is printed and the others are still read.

It reads CI's runs created in the last WINDOW.

Reads GITHUB_API_URL, GITHUB_REPOSITORY, GITHUB_TOKEN, WORKFLOW (CI's file
name, default ci.yml), and JUDGES and ADVISORY (job names, one a line).
"""

from __future__ import annotations

import datetime
import json
import os
import sys
import urllib.parse
import urllib.request
from typing import Callable

Api = Callable[[str, str], object]

MAX_RERUNS = 3
REFUSED_AFTER = datetime.timedelta(minutes=14)
SPACING = datetime.timedelta(minutes=20)
WINDOW = datetime.timedelta(hours=24)
PASSED = {"success", "skipped", "neutral"}


def when(stamp: str | None) -> datetime.datetime | None:
    if not stamp:
        return None
    return datetime.datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def is_macos(job: dict) -> bool:
    return any(str(label).lower().startswith("macos") for label in job.get("labels") or [])


def is_refused(job: dict) -> bool:
    """A job GitHub cancelled because no runner took it."""
    if job.get("status") != "completed" or job.get("conclusion") != "cancelled":
        return False
    if job.get("runner_id") not in (0, None) or job.get("steps"):
        return False
    queued, ended = when(job.get("created_at")), when(job.get("completed_at"))
    return queued is not None and ended is not None and ended - queued >= REFUSED_AFTER


def unqualified(run: dict, repo: str) -> str | None:
    """None when the run itself may be re-run, else why not (conditions 1 and 2).

    They need the run alone, so a run they leave alone costs no call for its jobs.
    """
    if run.get("status") != "completed":
        return "it has not finished"
    if run.get("conclusion") != "failure":
        return f"it concluded {run.get('conclusion')}, as a person's or a newer push's cancel leaves it"
    if (run.get("head_repository") or {}).get("full_name") != repo:
        return "it is not from a branch of this repository"
    if int(run.get("run_attempt") or 1) > MAX_RERUNS:
        return f"it was re-run {MAX_RERUNS} times already"
    return None


def refusals(jobs: list[dict], ignored: set[str]) -> tuple[list[dict], str | None]:
    """The refused macOS jobs of a run's newest attempt, or the reason it is left alone (conditions 3 and 4)."""
    refused = [job for job in jobs if is_macos(job) and is_refused(job)]
    if not refused:
        return [], "no macOS job was refused a runner"
    for job in jobs:
        if job in refused or job.get("name") in ignored:
            continue
        if job.get("status") != "completed":
            return [], f"{job.get('name')} is {job.get('status')}"
        if job.get("conclusion") not in PASSED:
            return [], f"{job.get('name')} concluded {job.get('conclusion')}, which is not a want of a runner"
    return refused, None


def spaced(run: dict, now: datetime.datetime) -> str | None:
    """None when a re-run may happen now, else why not (condition 6)."""
    if int(run.get("run_attempt") or 1) == 1:
        return None
    started = when(run.get("run_started_at"))
    if started is None:
        return "its newest attempt has no start time"
    if now - started < SPACING:
        return f"its newest attempt started {int((now - started).total_seconds() // 60)} min ago, under {int(SPACING.total_seconds() // 60)}"
    return None


def head(api: Api, repo: str, run: dict) -> str | None:
    """None when the run is its branch's head, else why not (condition 5)."""
    branch, sha, event = run.get("head_branch") or "", run.get("head_sha") or "", run.get("event") or ""
    if not branch or not sha:
        return "it names no branch or commit"
    if event == "pull_request":
        owner = repo.split("/", 1)[0]
        query = urllib.parse.urlencode({"head": f"{owner}:{branch}", "state": "open", "per_page": "10"})
        pulls = api("GET", f"/repos/{repo}/pulls?{query}")
        if not any((pull.get("head") or {}).get("sha") == sha for pull in pulls):
            return f"no open pull request has {sha[:9]} at its head"
    else:
        ref = api("GET", f"/repos/{repo}/git/ref/heads/{urllib.parse.quote(branch)}")
        if (ref.get("object") or {}).get("sha") != sha:
            return f"{branch} has moved past {sha[:9]}"
    query = urllib.parse.urlencode({"branch": branch, "event": event, "per_page": "1"})
    newest = api("GET", f"/repos/{repo}/actions/workflows/{run.get('workflow_id')}/runs?{query}")["workflow_runs"]
    if not newest or newest[0].get("id") != run.get("id"):
        return "a newer run of this branch exists"
    return None


def jobs_of(api: Api, repo: str, run: dict) -> list[dict]:
    jobs: list[dict] = []
    page = 1
    while True:
        listed = api("GET", f"/repos/{repo}/actions/runs/{run['id']}/attempts/{run.get('run_attempt') or 1}/jobs?per_page=100&page={page}")
        jobs.extend(listed["jobs"])
        if len(jobs) >= listed["total_count"] or not listed["jobs"]:
            return jobs
        page += 1


def finished_runs(api: Api, repo: str, workflow: str, since: datetime.datetime) -> list[dict]:
    """CI's runs created since `since` that finished and did not pass."""
    runs: list[dict] = []
    stamp = since.strftime("%Y-%m-%dT%H:%M:%SZ")
    for page in range(1, 11):
        query = urllib.parse.urlencode({"status": "completed", "created": f">={stamp}", "per_page": "100", "page": str(page)})
        listed = api("GET", f"/repos/{repo}/actions/workflows/{workflow}/runs?{query}")["workflow_runs"]
        runs.extend(run for run in listed if run.get("conclusion") not in PASSED)
        if len(listed) < 100:
            break
    return runs


def sweep(api: Api, repo: str, workflow: str, ignored: set[str], now: datetime.datetime) -> list[str]:
    """Re-run every refused run that qualifies; one line per run looked at."""
    lines = []
    for run in finished_runs(api, repo, workflow, now - WINDOW):
        name = f"run {run.get('id')} ({run.get('event')}, {run.get('head_branch')}, attempt {run.get('run_attempt')})"
        try:
            why = unqualified(run, repo) or spaced(run, now)
            refused: list[dict] = []
            if not why:
                refused, why = refusals(jobs_of(api, repo, run), ignored)
            why = why or head(api, repo, run)
            if why:
                lines.append(f"{name}: left alone, {why}.")
                continue
            api("POST", f"/repos/{repo}/actions/runs/{run['id']}/rerun-failed-jobs")
            names = ", ".join(sorted({job.get("name", "") for job in refused}))
            lines.append(f"{name}: re-ran {names}, refused a runner.")
        except Exception as error:
            lines.append(f"{name}: left alone, the API answer could not be read ({type(error).__name__}: {error}).")
    return lines


def github(base: str, token: str) -> Api:
    def call(method: str, path: str) -> object:
        request = urllib.request.Request(
            base + path,
            method=method,
            headers={
                "Accept": "application/vnd.github+json",
                "Authorization": f"Bearer {token}",
                "X-GitHub-Api-Version": "2022-11-28",
            },
        )
        with urllib.request.urlopen(request, timeout=20) as response:
            body = response.read()
            return json.loads(body) if body else {}

    return call


def main() -> int:
    env = os.environ
    ignored = {line.strip() for name in ("JUDGES", "ADVISORY") for line in env.get(name, "").splitlines() if line.strip()}
    api = github(env.get("GITHUB_API_URL", "https://api.github.com"), env.get("GITHUB_TOKEN", ""))
    try:
        lines = sweep(api, env.get("GITHUB_REPOSITORY", ""), env.get("WORKFLOW") or "ci.yml", ignored, datetime.datetime.now(datetime.timezone.utc))
    except Exception as error:
        print(f"::warning::CI's finished runs could not be read ({type(error).__name__}: {error}); nothing was re-run.")
        return 0
    for line in lines:
        print(line)
    if not lines:
        print("No finished run of CI failed or was cancelled in the window.")
    if "GITHUB_STEP_SUMMARY" in env:
        with open(env["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
            summary.write("".join(f"- {line}\n" for line in lines if ": re-ran " in line) or "Nothing was re-run.\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
