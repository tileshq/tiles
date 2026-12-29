#!/usr/bin/env python3
"""Open an issue when a coding tool Tiles is proved on publishes a newer release (ADR-131).

Reads the PROVED table in crates/tiles-cli/src/proved.rs, with OpenCode's
constants from crates/tiles-cli/src/opencode.rs, and asks the npm registry
for each watched package's abbreviated metadata: one GET of JSON per
package, never a tarball or an install. The newest release is the highest
version that is neither a pre-release nor deprecated. When it is newer than
the newest version in its row, the script opens one issue for that package
and version, unless an issue of any state already carries the version's
marker. The issue names the package, both versions, the release notes and
the steps that prove Tiles on the new release. Once a release is proved,
the script comments on and closes each open issue whose marker names that
package at that release or an older one: the proved release's own issue as
completed, an older release's as not planned, since a later release is
proved. It closes nothing else.

Usage: python3 scripts/harness-watch.py [--dry-run]

--dry-run prints the issues it would open and close, and changes none.
The workflow .github/workflows/harness-watch.yml runs it with
GITHUB_REPOSITORY and GITHUB_TOKEN set. NPM_REGISTRY and GITHUB_API_URL
override the two hosts.
"""

from __future__ import annotations

import json
import os
import re
import sys
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REGISTRY = "https://registry.npmjs.org"
API = "https://api.github.com"
# The abbreviated document npm itself installs from: every version with its
# `deprecated` note and the dist-tags, without readmes or file lists.
ABBREVIATED = "application/vnd.npm.install-v1+json"
LABEL = "area: tools"

# Each watched row of PROVED, keyed as `rows` keys it: the name the issue
# uses, the npm package, how many leading parts `matches` in proved.rs
# compares, and the release notes for a version.
WATCHED = {
    "Pi": (
        "Pi",
        "@earendil-works/pi-coding-agent",
        2,
        lambda v: "https://github.com/earendil-works/pi/blob/main/packages/coding-agent/CHANGELOG.md",
    ),
    "Claude": (
        "Claude Code",
        "@anthropic-ai/claude-code",
        2,
        lambda v: "https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md",
    ),
    "Codex": ("Codex", "@openai/codex", 2, lambda v: f"https://github.com/openai/codex/releases/tag/rust-v{v}"),
    "OpenCode/Public": ("OpenCode", "opencode-ai", 1, lambda v: f"https://github.com/sst/opencode/releases/tag/v{v}"),
}
# Rows with no npm package to watch, and why.
UNWATCHED = {
    "OpenCode/Launcher": "the OpenCode launcher (ADR-029) publishes no npm package",
}

ROW = re.compile(
    r"Row\s*\{\s*harness:\s*Harness::(\w+),\s*cli:\s*(?:None|Some\(Cli::(\w+)\)),\s*versions:\s*&\[(.*?)\]",
    re.S,
)
CONST = re.compile(r'pub const (PROVED_\w+): &str = "([^"]+)";')
VERSION = re.compile(r"(\d+)\.(\d+)\.(\d+)(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?")


def rows(proved_rs: str, opencode_rs: str) -> dict[str, list[str]]:
    """PROVED's rows as {"Claude": [...], "OpenCode/Public": [...]}, oldest first.

    A version is a string literal or one of opencode.rs's `PROVED_` constants.
    """
    consts = dict(CONST.findall(opencode_rs))
    out: dict[str, list[str]] = {}
    for harness, cli, items in ROW.findall(proved_rs):
        key = f"{harness}/{cli}" if cli else harness
        versions = []
        for item in (i.strip() for i in items.split(",")):
            if not item:
                continue
            if item.startswith('"'):
                versions.append(item.strip('"'))
            elif item.startswith("opencode::") and item.removeprefix("opencode::") in consts:
                versions.append(consts[item.removeprefix("opencode::")])
            else:
                raise ValueError(f"proved.rs: cannot read the version {item} in {key}'s row")
        if key in out or not versions:
            raise ValueError(f"proved.rs: {key}'s row is repeated or empty")
        out[key] = versions
    if not out:
        raise ValueError("proved.rs: no row could be read")
    return out


def release(version: str) -> tuple[int, int, int] | None:
    """(major, minor, patch) of a release; None for a pre-release or anything else."""
    match = VERSION.fullmatch(version)
    if not match or match[4]:
        return None
    return int(match[1]), int(match[2]), int(match[3])


def newest(metadata: dict) -> str | None:
    """The highest version in npm metadata that is not a pre-release and not deprecated."""
    found = [
        (key, v)
        for v, manifest in metadata.get("versions", {}).items()
        if (key := release(v)) and not (isinstance(manifest, dict) and manifest.get("deprecated"))
    ]
    return max(found)[1] if found else None


def newer(candidate: str, proved: list[str]) -> bool:
    """Whether `candidate` is above every proved version."""
    key = release(candidate)
    known = [k for k in map(release, proved) if k]
    return bool(key and known and key > max(known))


def marker(package: str, version: str) -> str:
    return f"<!-- harness-watch: {package}@{version} -->"


def issue(key: str, version: str, proved: list[str]) -> dict:
    """The title, body and label of the issue for `version` of `key`'s package."""
    name, package, parts, notes = WATCHED[key]
    newest_proved = proved[-1]
    head = lambda v: v.split(".")[:parts]
    compared = "major and minor version" if parts == 2 else "major version"
    if any(head(version) == head(p) for p in proved):
        users = (
            f"It shares its {compared} with a proved release, so `tiles run`, `tiles check` and "
            f"`tiles doctor` treat it as proved until this check says otherwise."
        )
    else:
        users = (
            f"Its {compared} matches no proved release, so `tiles run` names {newest_proved} before "
            f"{name} starts, `tiles check` fails its version line and `tiles doctor` prints "
            f"`{version} (tested with {newest_proved})`."
        )
    steps = [
        f"Install `{package}@{version}` under a scratch npm prefix, put its `bin` first on `PATH` and use a scratch `HOME` with no sign-in.",
        f"Compare `--help` of {name} and of each subcommand Tiles runs or steps aside for with {newest_proved}'s; a new subcommand goes in its list in `shell`.",
        f"Read the release notes from {newest_proved} to {version} for MCP servers, hooks, plug-ins and extensions, settings, the options Tiles passes, permissions, trust, startup and terminal output.",
        f"In the scratch `HOME`, with the scripted model on the loopback: the `tiles run --dry-run` plans, `tiles install --dry-run`, the MCP add, get, list and remove commands, `tiles check`, `tiles doctor`, and a `tiles run` that calls the chart tool on each route.",
        "Run the `verify/cli` drives with the new release first on `PATH`.",
        f"When every step passes, add {version} to {name}'s row in `crates/tiles-cli/src/proved.rs` and its tests and record it under \"Versions proved since\" in ADR-032; a failing step is a bug, filed with the step and its output.",
    ]
    body = "\n".join(
        [
            f"`{package}` published {version}. Tiles was proved on {name} {newest_proved}.",
            "",
            f"- Package: [`{package}`](https://www.npmjs.com/package/{package}/v/{version})",
            f"- New release: {version}",
            f"- Proved: {', '.join(proved)} (`crates/tiles-cli/src/proved.rs`)",
            f"- Release notes: {notes(version)}",
            "",
            users,
            "",
            "## Prove Tiles on it (ADR-032)",
            "",
            *[f"{n}. {step}" for n, step in enumerate(steps, 1)],
            "",
            "Opened by `.github/workflows/harness-watch.yml` (ADR-131).",
            "",
            marker(package, version),
        ]
    )
    return {"title": f"{name} {version} is out; Tiles was proved on {newest_proved}", "body": body, "labels": [LABEL]}


def settled(proved: dict[str, list[str]], issues: list[dict]) -> tuple[list[dict], list[str]]:
    """The open issues to close, as proved or superseded, and one line for each.

    An issue is closed when it is open, is not a pull request, and every
    marker in its body names a watched package at a release no newer than
    the newest one proved in that package's row.
    """
    keys = {package: key for key, (_, package, _, _) in WATCHED.items()}
    found = re.compile(
        r"<!-- harness-watch: (" + "|".join(map(re.escape, keys)) + r")@(\S+) -->"
    )
    closing, lines = [], []
    for item in issues:
        if item.get("state") != "open" or "pull_request" in item:
            continue
        marks = found.findall(item.get("body") or "")
        if not marks:
            continue
        top = {package: max(filter(None, map(release, proved[keys[package]]))) for package, _ in marks}
        if not all((key := release(v)) and key <= top[package] for package, v in marks):
            continue
        package, version = marks[0]
        name = WATCHED[keys[package]][0]
        newest_proved = max(proved[keys[package]], key=release)
        number = item["number"]
        if version in proved[keys[package]]:
            comment = f"Tiles is proved on {name} {version} now"
            reason = "completed"
            lines.append(f"{name}: closing #{number}, {version} is proved")
        else:
            comment = f"Tiles is proved on {name} {newest_proved}, a later release than {version}"
            reason = "not_planned"
            lines.append(f"{name}: closing #{number}, {version} is below the proved {newest_proved}")
        comment += (
            f" (`crates/tiles-cli/src/proved.rs`), so this issue is closed.\n\n"
            "Closed by `.github/workflows/harness-watch.yml` (ADR-131)."
        )
        closing.append({"number": number, "title": item.get("title") or "", "comment": comment, "state_reason": reason})
    return closing, lines


def plan(proved: dict[str, list[str]], metadata: dict[str, dict], issues: list[dict]) -> tuple[list[dict], list[str]]:
    """The issues to open and one line per watched row.

    `metadata` maps a package to its npm document; `issues` are the
    repository's issues of any state, each with a `body`.
    """
    unknown = sorted(set(proved) - set(WATCHED) - set(UNWATCHED))
    if unknown:
        raise ValueError(f"proved.rs has rows neither watched nor named as unwatched: {', '.join(unknown)}")
    missing = sorted(set(WATCHED) - set(proved))
    if missing:
        raise ValueError(f"proved.rs has no row for {', '.join(missing)}")
    bodies = [i.get("body") or "" for i in issues]
    opened, lines = [], []
    for key, (name, package, _, _) in WATCHED.items():
        found = newest(metadata[package])
        if found is None:
            raise ValueError(f"{package}: the registry lists no release")
        if not newer(found, proved[key]):
            lines.append(f"{name}: {package} {found}, proved on {proved[key][-1]}")
            continue
        if any(marker(package, found) in body for body in bodies):
            lines.append(f"{name}: {package} {found} already has an issue")
            continue
        new = issue(key, found, proved[key])
        opened.append(new)
        bodies.append(new["body"])
        lines.append(f"{name}: {package} {found} is newer than {proved[key][-1]}; opening an issue")
    for key, why in UNWATCHED.items():
        lines.append(f"{key}: not watched, {why}")
    return opened, lines


def get(url: str, accept: str, token: str | None = None) -> tuple[object, dict]:
    headers = {"Accept": accept, "User-Agent": "tiles-harness-watch"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=60) as response:
        return json.load(response), dict(response.headers)


def all_issues(api: str, repo: str, token: str | None) -> list[dict]:
    """Every issue of the repository, open and closed, following each next page."""
    url = f"{api}/repos/{repo}/issues?state=all&per_page=100"
    issues: list[dict] = []
    while url:
        page, headers = get(url, "application/vnd.github+json", token)
        issues.extend(page)
        link = headers.get("Link") or headers.get("link") or ""
        url = next((m[1] for m in re.finditer(r'<([^>]+)>;\s*rel="next"', link)), None)
    return issues


def send(url: str, method: str, token: str, payload: dict) -> dict:
    request = urllib.request.Request(
        url,
        data=json.dumps(payload).encode(),
        method=method,
        headers={
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
            "User-Agent": "tiles-harness-watch",
        },
    )
    with urllib.request.urlopen(request, timeout=60) as response:
        return json.load(response)


def open_issue(api: str, repo: str, token: str, new: dict) -> str:
    return send(f"{api}/repos/{repo}/issues", "POST", token, new)["html_url"]


def close_issue(api: str, repo: str, token: str, close: dict) -> str:
    """Comment on the issue, then close it with its reason; its URL."""
    url = f"{api}/repos/{repo}/issues/{close['number']}"
    send(f"{url}/comments", "POST", token, {"body": close["comment"]})
    return send(url, "PATCH", token, {"state": "closed", "state_reason": close["state_reason"]})["html_url"]


def main(argv: list[str]) -> int:
    dry = argv == ["--dry-run"]
    if argv and not dry:
        print(__doc__.split("\n\n")[2], file=sys.stderr)
        return 2
    registry = os.environ.get("NPM_REGISTRY", REGISTRY).rstrip("/")
    api = os.environ.get("GITHUB_API_URL", API).rstrip("/")
    repo = os.environ.get("GITHUB_REPOSITORY", "tileshq/tiles")
    token = os.environ.get("GITHUB_TOKEN") or None
    if not dry and not token:
        print("GITHUB_TOKEN is not set; run with --dry-run to open nothing", file=sys.stderr)
        return 2
    proved = rows(
        (ROOT / "crates/tiles-cli/src/proved.rs").read_text(),
        (ROOT / "crates/tiles-cli/src/opencode.rs").read_text(),
    )
    metadata = {
        package: get(f"{registry}/{urllib.parse.quote(package, safe='@')}", ABBREVIATED)[0]
        for _, package, _, _ in WATCHED.values()
    }
    issues = all_issues(api, repo, token)
    opened, lines = plan(proved, metadata, issues)
    closing, closed_lines = settled(proved, issues)
    for line in lines + closed_lines:
        print(line)
    for new in opened:
        if dry:
            print(f"\nWould open: {new['title']}\n\n{new['body']}")
        else:
            print(f"Opened {open_issue(api, repo, token, new)}: {new['title']}")
    for close in closing:
        if dry:
            print(f"\nWould close #{close['number']}: {close['title']}\n\n{close['comment']}")
        else:
            print(f"Closed {close_issue(api, repo, token, close)}: {close['title']}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
