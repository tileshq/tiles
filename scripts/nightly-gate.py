#!/usr/bin/env python3
"""Decide whether a release run publishes a nightly build of main, and which
old nightly builds go.

release.yml's gate job runs this on each scheduled tick and on a dispatch. It
publishes the run's commit (GITHUB_SHA) as a nightly build only when the GitHub
API shows all of:

  1. The run is on main, started by the schedule or a dispatch.
  2. The newest push run of ci.yml on that commit completed with success.
     Pushes to main cancel each other's CI, so a commit whose run was
     cancelled is passed over until a later commit's run finishes.
  3. The commit is ahead of the newest nightly build's tag, so a commit
     already built, or one behind it, is not built again.
  4. On a scheduled run only: the newest nightly build was published, and no
     nightly run on main failed, 6 hours ago or more. Counting failures keeps
     a broken commit from being retried at every tick. A dispatch skips this
     gap, for a hotfix.

The build's tag is v<X.Y.Z+1>-nightly.<YYYYMMDD>.<N>: the patch after the
newest release, the date in UTC and this workflow's run number. It sorts after
every release up to X.Y.Z and before X.Y.Z+1, and nightly builds sort by date,
then by run. The gate refuses a tag that would not sort above every nightly
build already published, or that a release already has.

The gate writes publish=true or publish=false to GITHUB_OUTPUT, and with
publish=true the tag, the commit and the tag the release notes start from
(the newest nightly build, else the newest release). A refusal, or a run off
main, exits 1 so the run fails where it can be seen. An API error or an
answer it cannot read writes publish=false and exits 0: an outage skips ticks
rather than failing each one, and a failed run would hold the next nightly
for 6 hours.

Given prune, it prints the tag of each published nightly build past the
newest 20, oldest last, except a nightly build a release's annotated tag
names: that is the build the release promoted. A missing field or an API
error fails it, and it prints nothing.

Reads GITHUB_API_URL, GITHUB_REPOSITORY, GITHUB_TOKEN, and for the decision
GITHUB_SHA, GITHUB_REF, GITHUB_EVENT_NAME, GITHUB_RUN_ID and
GITHUB_RUN_NUMBER.

    python3 scripts/nightly-gate.py          # decide
    python3 scripts/nightly-gate.py prune    # the nightly tags to delete
"""

from __future__ import annotations

import json
import os
import re
import sys
import urllib.request
from datetime import datetime, timedelta, timezone
from typing import Callable

GAP = timedelta(hours=6)
KEEP = 20
NIGHTLY_EVENTS = ("schedule", "workflow_dispatch")

SHA = re.compile(r"[0-9a-f]{40}")
RELEASE = re.compile(r"v(\d+)\.(\d+)\.(\d+)")
NIGHTLY = re.compile(r"v(\d+)\.(\d+)\.(\d+)-nightly\.(\d{8})\.(\d+)")
# A nightly tag inside a release tag's message, not part of a longer word.
NAMED = re.compile(r"(?<![\w.-])v\d+\.\d+\.\d+-nightly\.\d{8}\.\d+(?!\d)")

Api = Callable[[str], object]


class Skip(Exception):
    """A condition for publishing does not hold yet."""


class Refuse(Exception):
    """Publishing would be wrong; the run fails."""


def require(condition: bool, reason: str) -> None:
    if not condition:
        raise Skip(reason)


def refuse_unless(condition: bool, reason: str) -> None:
    if not condition:
        raise Refuse(reason)


def version(tag: str) -> tuple[int, ...] | None:
    """A release's or a nightly build's version, in the order install.sh and
    tiles update use: X.Y.Z-nightly.D.N after every X.Y.(Z-1) and before
    X.Y.Z; None for any other tag."""
    if match := RELEASE.fullmatch(tag):
        return (*map(int, match.groups()), 1, 0, 0)
    if match := NIGHTLY.fullmatch(tag):
        x, y, z, date, run = map(int, match.groups())
        return (x, y, z, 0, date, run)
    return None


def when(stamp: str) -> datetime:
    return datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def ago(delta: timedelta) -> str:
    minutes = int(delta.total_seconds() // 60)
    return f"{minutes // 60} h {minutes % 60:02d} min"


def releases(api: Api, repo: str) -> list[dict]:
    out: list[dict] = []
    for page in range(1, 11):
        batch = api(f"/repos/{repo}/releases?per_page=100&page={page}")
        if not isinstance(batch, list):
            raise TypeError(f"page {page} of the releases did not come as a list")
        out += batch
        if len(batch) < 100:
            return out
    raise ValueError("the releases run past 10 pages")


def decide(
    api: Api, repo: str, sha: str, ref: str, event: str, run_id: str, run_number: str, now: datetime
) -> tuple[str, str, dict[str, str]]:
    """Return ("publish" | "skip" | "refuse", the log line saying why, the outputs)."""
    try:
        outputs, line = proven(api, repo, sha, ref, event, run_id, run_number, now)
        return "publish", line, outputs
    except Skip as why:
        return "skip", f"No nightly build: {why}.", {}
    except Refuse as why:
        return "refuse", f"Refusing a nightly build: {why}.", {}
    except Exception as error:
        return "skip", f"No nightly build: the GitHub API answer could not be read ({type(error).__name__}: {error}).", {}


def proven(
    api: Api, repo: str, sha: str, ref: str, event: str, run_id: str, run_number: str, now: datetime
) -> tuple[dict[str, str], str]:
    refuse_unless(event in NIGHTLY_EVENTS, f"a nightly build starts from the schedule or a dispatch, not {event or 'no event'}")
    refuse_unless(ref == "refs/heads/main", f"a nightly build is made from main, and this run is on {ref or 'no ref'}")
    refuse_unless(SHA.fullmatch(sha) is not None, f"the run's commit {sha!r} is not a commit SHA")
    refuse_unless(run_number.isdigit() and int(run_number) > 0, f"the run number {run_number!r} is not a positive number")

    listed = api(f"/repos/{repo}/actions/workflows/ci.yml/runs?event=push&branch=main&head_sha={sha}&per_page=100")
    runs = [
        run
        for run in listed["workflow_runs"]
        if run["head_sha"] == sha and run["event"] == "push" and run["head_branch"] == "main"
    ]
    require(bool(runs), f"CI has no push run on main for {sha} yet")
    run = max(runs, key=lambda r: r["id"])
    require(
        run["status"] == "completed" and run["conclusion"] == "success",
        f"CI's newest push run on {sha}, {run['html_url']}, is {run['status']} with conclusion {run['conclusion']}",
    )

    every = releases(api, repo)
    published = [r for r in every if not r["draft"]]
    stable = [(version(r["tag_name"]), r["tag_name"]) for r in published if not r["prerelease"] and RELEASE.fullmatch(r["tag_name"])]
    refuse_unless(bool(stable), "no release vX.Y.Z is published, so a nightly build has no version to follow")
    _, latest = max(stable)
    nightly = [r for r in published if NIGHTLY.fullmatch(r["tag_name"])]
    newest = max(nightly, key=lambda r: version(r["tag_name"]))["tag_name"] if nightly else None

    if event == "schedule":
        if nightly:
            last = max(nightly, key=lambda r: when(r["published_at"]))
            since = now - when(last["published_at"])
            require(since >= GAP, f"the newest nightly build, {last['tag_name']}, was published {ago(since)} ago, under the 6 h gap")
        workflow = api(f"/repos/{repo}/actions/runs/{run_id}")["workflow_id"]
        failed = api(f"/repos/{repo}/actions/workflows/{workflow}/runs?branch=main&status=failure&per_page=100")
        for attempt in failed["workflow_runs"]:
            if attempt["event"] in NIGHTLY_EVENTS and attempt["head_branch"] == "main" and attempt["conclusion"] == "failure":
                since = now - when(attempt["created_at"])
                require(since >= GAP, f"the nightly run {attempt['html_url']} failed, and started {ago(since)} ago, under the 6 h gap")

    if newest:
        status = api(f"/repos/{repo}/compare/{newest}...{sha}")["status"]
        require(status == "ahead", f"{sha} is not ahead of the newest nightly build, {newest} (compare says {status})")

    x, y, z = map(int, RELEASE.fullmatch(latest).groups())
    tag = f"v{x}.{y}.{z + 1}-nightly.{now.astimezone(timezone.utc):%Y%m%d}.{int(run_number)}"
    refuse_unless(
        newest is None or version(tag) > version(newest),
        f"{tag} would not sort above the newest nightly build, {newest}",
    )
    refuse_unless(all(r["tag_name"] != tag for r in every), f"a release already has the tag {tag}")

    previous = newest or latest
    line = (
        f"Publishing {tag}: CI run {run['html_url']} passed on {sha}, "
        + (f"which is ahead of {newest}" if newest else "the first nightly build")
        + f", after the release {latest}."
    )
    return {"publish": "true", "tag": tag, "sha": sha, "previous": previous}, line


def prune(api: Api, repo: str, keep: int = KEEP) -> list[str]:
    """The tags of the published nightly builds to delete, newest first."""
    nightly = [r["tag_name"] for r in releases(api, repo) if not r["draft"] and NIGHTLY.fullmatch(r["tag_name"])]
    refs = api(f"/repos/{repo}/git/matching-refs/tags/v")
    if not isinstance(refs, list):
        raise TypeError("the tags did not come as a list")
    named: set[str] = set()
    for item in refs:
        name = item["ref"].removeprefix("refs/tags/")
        if RELEASE.fullmatch(name) and item["object"]["type"] == "tag":
            named.update(NAMED.findall(api(f"/repos/{repo}/git/tags/{item['object']['sha']}")["message"]))
    ordered = sorted(nightly, key=version, reverse=True)
    return [tag for tag in ordered[keep:] if tag not in named]


def github(base: str, token: str) -> Api:
    def get(path: str) -> object:
        headers = {"Accept": "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28"}
        if token:
            headers["Authorization"] = f"Bearer {token}"
        with urllib.request.urlopen(urllib.request.Request(base + path, headers=headers), timeout=20) as response:
            return json.load(response)

    return get


def main(argv: list[str]) -> int:
    env = os.environ
    api = github(env.get("GITHUB_API_URL", "https://api.github.com"), env.get("GITHUB_TOKEN", ""))
    repo = env.get("GITHUB_REPOSITORY", "")
    if argv == ["prune"]:
        for tag in prune(api, repo):
            print(tag)
        return 0
    if argv:
        print("usage: nightly-gate.py [prune]", file=sys.stderr)
        return 2
    outcome, line, outputs = decide(
        api,
        repo,
        env.get("GITHUB_SHA", ""),
        env.get("GITHUB_REF", ""),
        env.get("GITHUB_EVENT_NAME", ""),
        env.get("GITHUB_RUN_ID", ""),
        env.get("GITHUB_RUN_NUMBER", ""),
        datetime.now(timezone.utc),
    )
    print(f"::error::{line}" if outcome == "refuse" else line)
    if "GITHUB_OUTPUT" in env:
        with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            out.write(f"publish={'true' if outcome == 'publish' else 'false'}\n")
            for key in ("tag", "sha", "previous"):
                if key in outputs:
                    out.write(f"{key}={outputs[key]}\n")
    if "GITHUB_STEP_SUMMARY" in env:
        with open(env["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
            summary.write(line + "\n")
    return 1 if outcome == "refuse" else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
