#!/usr/bin/env python3
"""Whether the pull request a merge queue entry tests carries a label (ADR-190).

A merge queue's run (merge_group) names no pull request in its event, so it
cannot read a pull request's labels as a pull_request run does. Its head ref,
refs/heads/gh-readonly-queue/main/pr-<number>-<base sha>, names the pull
request the entry was made for. This script writes `accepted=true` to
GITHUB_OUTPUT only when the GitHub API shows that pull request open, into
main and carrying the label LABEL. Anything else, a ref of another shape or an
API error included, writes `accepted=false`; a crash leaves no output, which
the workflow reads as not accepted. It always exits 0.

Reads GITHUB_API_URL, GITHUB_REPOSITORY, GITHUB_TOKEN, QUEUE_REF
(github.event.merge_group.head_ref) and LABEL.
"""

from __future__ import annotations

import json
import os
import re
import sys
import urllib.request
from typing import Callable

Api = Callable[[str], object]

QUEUE_REF = re.compile(r"(?:refs/heads/)?gh-readonly-queue/main/pr-([1-9][0-9]*)-(?:[0-9a-f]{40}|[0-9a-f]{64})")


def queued_pull(ref: str) -> int | None:
    """The number of the pull request a queue entry's ref names, or None."""
    match = QUEUE_REF.fullmatch(ref)
    return int(match[1]) if match else None


def has_label(api: Api, repo: str, ref: str, label: str) -> tuple[bool, str]:
    """Return (accepted, the log line saying why)."""
    number = queued_pull(ref)
    if number is None:
        return False, f"Not accepted: {ref!r} is not a merge queue entry's ref into main."
    try:
        pull = api(f"/repos/{repo}/pulls/{number}")
        names = [item["name"] for item in pull["labels"]]
        if pull["number"] != number or pull["state"] != "open" or pull["base"]["ref"] != "main":
            return False, f"Not accepted: PR #{number} is {pull['state']} into {pull['base']['ref']}, not open into main."
    except Exception as error:
        return False, f"Not accepted: PR #{number} could not be read ({type(error).__name__}: {error})."
    if label not in names:
        return False, f"Not accepted: PR #{number} does not carry the {label} label."
    return True, f"Accepted: PR #{number}, which this queue entry tests, carries the {label} label."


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
    accepted, line = has_label(
        github(env.get("GITHUB_API_URL", "https://api.github.com"), env.get("GITHUB_TOKEN", "")),
        env.get("GITHUB_REPOSITORY", ""),
        env.get("QUEUE_REF", ""),
        env.get("LABEL", ""),
    )
    print(line)
    if "GITHUB_OUTPUT" in env:
        with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            out.write(f"accepted={'true' if accepted else 'false'}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
