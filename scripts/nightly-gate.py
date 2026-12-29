#!/usr/bin/env python3
"""Decide what a run of release.yml builds: a nightly of main, a release, or nothing.

release.yml's `gate` job runs this with the run's own read-only token and
no secret, before any job that holds one. It reads GitHub through `gh api`
and writes `channel`, `tag`, `sha` and `previous` to $GITHUB_OUTPUT.

    nightly-gate.py nightly   a scheduled or dispatched run: a nightly of
                              main's head, or nothing (channel empty)
    nightly-gate.py stable    a pushed v* tag: a release, once the tag
                              promotes a published nightly of its commit,
                              or at once while install.sh on main pins no
                              nightly key
    nightly-gate.py prune     prints the nightly tags past the newest KEEP
                              that no release names, oldest last

A nightly is made only when all of these hold, else the run makes nothing
and says why:
  - scripts/install.sh on main pins a nightly key, so an install can check
    one;
  - main's head is the commit this run started at, so the workflow file
    that runs and the source it builds are one commit;
  - main's head has a CI run on push that finished green;
  - main's head is ahead of the newest nightly's commit;
  - the newest nightly and the newest failed nightly run are at least
    GAP_HOURS old, unless the run was dispatched by hand.
Its tag is v<X.Y.Z+1>-nightly.<YYYYMMDD>.<run number>, X.Y.Z being the
latest release, and it must sort above every nightly already published.

A release tag must be vX.Y.Z, annotated, with a message that starts
`Promotes v<nightly tag>`; that nightly must be a published prerelease at
the tag's commit and older than the release (scripts/promote-nightly.sh
writes such a tag). While install.sh on main pins no nightly key there is
no nightly to promote, so any vX.Y.Z tag, plain or annotated, is a release,
and the gate reads nothing of the tag. The pin is always main's, read
through the API, never the tagged commit's, so a tag on a commit whose
install.sh empties the pin still needs a promotion. A pushed tag runs the
release.yml and this script of the commit it tags, so all of this holds
only for tags on commits that carry this gate; a tag on a commit from
before it, or one whose workflow or gate script was changed, runs its own
workflow and is not held by it.
"""

import base64
import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone

GAP_HOURS = 6
KEEP = 20
RELEASE = re.compile(r"v(\d{1,9})\.(\d{1,9})\.(\d{1,9})")
NIGHTLY = re.compile(r"v(\d{1,9})\.(\d{1,9})\.(\d{1,9})-nightly\.(\d{8})\.(\d{1,9})")
PROMOTES = re.compile(r"Promotes (v[^\s;]+)")
NIGHTLY_EVENTS = {"schedule", "workflow_dispatch"}
PIN = re.compile(r"^nightly_signing_key='(.*)'$", re.M)


def version(tag: str) -> tuple[int, ...] | None:
    """A tag's place in the order: a nightly of X.Y.Z sorts below X.Y.Z, and
    nightlies of one X.Y.Z by date, then run; None for any other tag."""
    if m := RELEASE.fullmatch(tag):
        return (int(m[1]), int(m[2]), int(m[3]), 1, 0, 0)
    if m := NIGHTLY.fullmatch(tag):
        return (int(m[1]), int(m[2]), int(m[3]), 0, int(m[4]), int(m[5]))
    return None


def is_nightly(tag: str) -> bool:
    return NIGHTLY.fullmatch(tag) is not None


def when(stamp: str) -> datetime:
    return datetime.fromisoformat(stamp.replace("Z", "+00:00"))


@dataclass
class Facts:
    """What GitHub says, as the decision reads it."""

    event: str
    run_sha: str
    run_number: int
    now: datetime
    head: str
    head_ci: str | None  # the newest push CI run's conclusion for the head, None if none finished
    releases: list[dict]  # tag_name, draft, prerelease, published_at
    ahead_of_newest: str | None  # compare status of the newest nightly against the head
    last_failure: datetime | None  # the newest failed nightly run's start


def published(releases: list[dict]) -> list[dict]:
    return [r for r in releases if not r.get("draft")]


def newest_nightly(releases: list[dict]) -> dict | None:
    nightlies = [r for r in published(releases) if r.get("prerelease") and is_nightly(r["tag_name"])]
    return max(nightlies, key=lambda r: version(r["tag_name"]), default=None)


def latest_release(releases: list[dict]) -> str | None:
    stable = [r["tag_name"] for r in published(releases) if not r.get("prerelease") and RELEASE.fullmatch(r["tag_name"])]
    return max(stable, key=version, default=None)


def decide(f: Facts) -> tuple[dict[str, str] | None, str]:
    """The nightly to make, as outputs, or None, and why in one line."""
    if f.event not in NIGHTLY_EVENTS:
        return None, f"a nightly comes from a schedule or a dispatch, not a {f.event} event"
    if f.head != f.run_sha:
        return None, f"main moved to {f.head[:12]} after this run started at {f.run_sha[:12]}; the next run builds it"
    if f.head_ci != "success":
        state = "has no finished CI run on push" if f.head_ci is None else f"has CI {f.head_ci}"
        return None, f"main's head {f.head[:12]} {state}; a nightly waits for a green one"
    newest = newest_nightly(f.releases)
    if newest is not None and f.ahead_of_newest != "ahead":
        return None, f"main's head is {f.ahead_of_newest or 'not comparable'} against {newest['tag_name']}, so there is nothing new to build"
    if f.event == "schedule":
        gap = timedelta(hours=GAP_HOURS)
        if newest is not None and f.now - when(newest["published_at"]) < gap:
            return None, f"{newest['tag_name']} is under {GAP_HOURS} h old"
        if f.last_failure is not None and f.now - f.last_failure < gap:
            return None, f"a nightly run failed under {GAP_HOURS} h ago; dispatch one by hand once main is fixed"
    base = version(latest_release(f.releases) or "v0.0.0")
    tag = f"v{base[0]}.{base[1]}.{base[2] + 1}-nightly.{f.now:%Y%m%d}.{f.run_number}"
    if newest is not None and version(tag) <= version(newest["tag_name"]):
        return None, f"{tag} would not sort above {newest['tag_name']}, which is already published"
    out = {"channel": "nightly", "tag": tag, "sha": f.head, "previous": newest["tag_name"] if newest else ""}
    return out, f"building {tag} from main's head {f.head[:12]}"


@dataclass
class Promotion:
    """What GitHub says of a pushed release tag."""

    event: str
    tag: str
    run_sha: str
    annotated: bool
    message: str
    tagged: str  # the commit the tag names
    nightly: dict | None  # the named nightly's release: draft, prerelease
    nightly_sha: str | None  # the commit the nightly's tag names


def promoted(p: Promotion, pinned: bool) -> tuple[dict[str, str] | None, str]:
    """The release to make, as outputs, or None, and why it is refused.
    `pinned` is whether install.sh on main pins a nightly key; until it does no
    nightly can ship, so a release promotes none."""
    if p.event != "push":
        return None, f"a release comes only from a pushed tag, not a {p.event} event"
    if not RELEASE.fullmatch(p.tag):
        return None, f"{p.tag} is not vX.Y.Z; a nightly's or any other tag with a dash makes no release"
    if not pinned:
        return {"channel": "stable", "tag": p.tag, "sha": p.run_sha, "previous": ""}, f"releasing {p.tag}; install.sh on main pins no nightly key, so it promotes no nightly"
    if not p.annotated:
        return None, f"{p.tag} is not an annotated tag; scripts/promote-nightly.sh makes one that names the nightly it promotes"
    m = PROMOTES.match(p.message.strip())
    if not m or not is_nightly(m[1]):
        return None, f"{p.tag}'s message does not start Promotes v<nightly tag>; a release promotes a nightly that was run"
    nightly = m[1]
    if p.nightly is None or p.nightly.get("draft") or not p.nightly.get("prerelease"):
        return None, f"{nightly} is not a published nightly prerelease, so it cannot be promoted"
    if p.tagged != p.run_sha or p.nightly_sha != p.tagged:
        return None, f"{p.tag} is at {p.tagged[:12]} but {nightly} is at {(p.nightly_sha or 'none')[:12]}; a release is the nightly's own commit"
    if version(p.tag) <= version(nightly):
        return None, f"{p.tag} is not newer than {nightly}"
    return {"channel": "stable", "tag": p.tag, "sha": p.tagged, "previous": ""}, f"releasing {p.tag}, which promotes {nightly}"


def prune(releases: list[dict], named: set[str], keep: int = KEEP) -> list[str]:
    """The nightly tags past the newest `keep`, less those a release names."""
    nightlies = sorted(
        (r["tag_name"] for r in releases if r.get("prerelease") and is_nightly(r["tag_name"])),
        key=version,
        reverse=True,
    )
    return [t for t in nightlies[keep:] if t not in named]


def api(path: str):
    """`gh api` of `path`, as JSON."""
    out = subprocess.run(["gh", "api", "-H", "Accept: application/vnd.github+json", path], capture_output=True, text=True)
    if out.returncode != 0:
        raise LookupError(out.stderr.strip() or f"gh api {path} failed")
    return json.loads(out.stdout)


def tag_target(repo: str, tag: str) -> tuple[bool, str, str]:
    """Whether `tag` is annotated, its message, and the commit it names."""
    ref = api(f"repos/{repo}/git/ref/tags/{tag}")["object"]
    if ref["type"] != "tag":
        return False, "", ref["sha"]
    obj = api(f"repos/{repo}/git/tags/{ref['sha']}")
    return True, obj.get("message", ""), obj["object"]["sha"]


def main_pins_nightly_key(repo: str) -> bool:
    """Whether scripts/install.sh on main pins a nightly key, by its
    nightly_signing_key line."""
    try:
        file = api(f"repos/{repo}/contents/scripts/install.sh?ref=main")
    except LookupError as e:
        raise LookupError(f"cannot read scripts/install.sh on main to see whether it pins a nightly key: {e}") from e
    m = PIN.search(base64.b64decode(file["content"]).decode("utf-8"))
    return bool(m and m[1])


def nightly_facts(env: dict[str, str]) -> Facts:
    repo = env["GITHUB_REPOSITORY"]
    head = api(f"repos/{repo}/commits/main")["sha"]
    runs = api(f"repos/{repo}/actions/workflows/ci.yml/runs?branch=main&event=push&head_sha={head}&per_page=20")["workflow_runs"]
    runs = sorted(runs, key=lambda r: r["run_number"], reverse=True)
    head_ci = next((r["conclusion"] for r in runs if r["status"] == "completed"), None)
    releases = api(f"repos/{repo}/releases?per_page=100")
    newest = newest_nightly(releases)
    ahead = api(f"repos/{repo}/compare/{newest['tag_name']}...{head}")["status"] if newest else None
    failed = api(f"repos/{repo}/actions/workflows/release.yml/runs?status=failure&per_page=30")["workflow_runs"]
    starts = [when(r["run_started_at"] or r["created_at"]) for r in failed if r["event"] in NIGHTLY_EVENTS]
    return Facts(
        event=env["GITHUB_EVENT_NAME"],
        run_sha=env["GITHUB_SHA"],
        run_number=int(env["GITHUB_RUN_NUMBER"]),
        now=datetime.now(timezone.utc),
        head=head,
        head_ci=head_ci,
        releases=releases,
        ahead_of_newest=ahead,
        last_failure=max(starts, default=None),
    )


def promotion_facts(env: dict[str, str], pinned: bool) -> Promotion:
    """What GitHub says of the pushed tag; only the event's own facts when
    there is nothing to check, no key pinned or no vX.Y.Z tag."""
    repo, tag = env["GITHUB_REPOSITORY"], env["GITHUB_REF_NAME"]
    if not pinned or not RELEASE.fullmatch(tag):
        return Promotion(env["GITHUB_EVENT_NAME"], tag, env["GITHUB_SHA"], False, "", "", None, None)
    annotated, message, tagged = tag_target(repo, tag)
    m = PROMOTES.match(message.strip())
    nightly, nightly_sha = None, None
    if m and is_nightly(m[1]):
        try:
            nightly = api(f"repos/{repo}/releases/tags/{m[1]}")
            nightly_sha = tag_target(repo, m[1])[2]
        except LookupError:
            nightly = None
    return Promotion(env["GITHUB_EVENT_NAME"], tag, env["GITHUB_SHA"], annotated, message, tagged, nightly, nightly_sha)


def names_of_releases(repo: str, releases: list[dict]) -> set[str]:
    """The nightly tags the releases' annotated tags promote."""
    named = set()
    for r in published(releases):
        if not r.get("prerelease") and RELEASE.fullmatch(r["tag_name"]):
            annotated, message, _ = tag_target(repo, r["tag_name"])
            m = PROMOTES.match(message.strip()) if annotated else None
            if m:
                named.add(m[1])
    return named


def write_outputs(out: dict[str, str] | None, env: dict[str, str]) -> None:
    out = out or {"channel": "", "tag": "", "sha": "", "previous": ""}
    with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as f:
        for key, value in out.items():
            f.write(f"{key}={value}\n")


def main(argv: list[str]) -> int:
    env = dict(os.environ)
    command = argv[1] if len(argv) == 2 else ""
    if command in ("nightly", "stable"):
        try:
            pinned = main_pins_nightly_key(env["GITHUB_REPOSITORY"])
        except LookupError as e:
            print(f"::error::{e}")
            return 1
    if command == "nightly":
        if pinned:
            out, why = decide(nightly_facts(env))
            print(why)
        else:
            out = None
            print("::notice::install.sh on main pins no nightly key, so no nightly is published")
        write_outputs(out, env)
        return 0
    if command == "stable":
        out, why = promoted(promotion_facts(env, pinned), pinned)
        if out is None:
            print(f"::error::{why}")
            return 1
        print(why)
        write_outputs(out, env)
        return 0
    if command == "prune":
        repo = env["GITHUB_REPOSITORY"]
        releases = api(f"repos/{repo}/releases?per_page=100")
        for tag in prune(releases, names_of_releases(repo, releases)):
            print(tag)
        return 0
    print(__doc__.split("\n\n", 2)[1], file=sys.stderr)
    return 64


if __name__ == "__main__":
    sys.exit(main(sys.argv))
