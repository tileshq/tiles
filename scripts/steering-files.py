#!/usr/bin/env python3
"""Fail an outside pull request that touches a file a coding agent obeys.

Coding agents working in this repository read their instructions, settings
and hooks from files in it (CLAUDE.md, AGENTS.md, .claude/, ...), a hook
runs on a contributor's machine, and .github/workflows/ and .github/actions/
say what CI runs, this check included. A change to one of them steers every
agent, maintainer or CI run that checks the branch out, so only a maintainer
makes it.

Reads the pull request's changed files as JSON Lines, one object of GitHub's
"list pull request files" API a line (`filename`, `status` and, for a rename,
`previous_filename`), from the file named by its one argument. Reads
AUTHOR_ASSOCIATION (github.event.pull_request.author_association), REPO
(github.repository), HEAD_REPO (github.event.pull_request.head.repo.full_name)
and CHANGED_FILES (github.event.pull_request.changed_files).

A maintainer passes whatever it changes: its author_association is OWNER,
MEMBER or COLLABORATOR, or its branch is in this repository, which only
someone with write access can push to (the event's author_association does
not show private organization membership). For anyone else the check fails
when an added, changed, renamed (either name) or removed path matches
STEERING, or when the list does not hold exactly as many files as
CHANGED_FILES says the pull request changes, or CHANGED_FILES is missing or
not a whole number: a list that may not show every file does not pass them.
Input it cannot read crashes, which fails too.

It is meant to be run by .github/workflows/steering-files.yml, which reads
the base branch's copy of this script, never the pull request's.
"""

from __future__ import annotations

import json
import os
import re
import sys

MAINTAINERS = frozenset({"OWNER", "MEMBER", "COLLABORATOR"})

# Files that steer a coding agent, run as a hook or control CI, matched
# case-blind; **/ is any folders or none, /** the folder or anything in it, and * stays in one name.
STEERING = (
    "**/claude.md",
    "**/claude.local.md",
    "**/agents.md",
    "**/agents.override.md",
    "**/gemini.md",
    "**/.mcp.json",
    "**/opencode.json",
    "**/opencode.jsonc",
    "**/.cursorrules",
    "**/.claude/**",
    "**/.codex/**",
    "**/.cursor/**",
    "**/.opencode/**",
    "**/.gemini/**",
    "**/.agents/**",
    "**/.pi/**",
    "**/.windsurfrules",
    "**/.windsurf/**",
    "**/.clinerules/**",
    "**/.vscode/tasks.json",
    "**/.github/copilot-instructions.md",
    "**/.github/instructions/**",
    "**/.github/agents/**",
    "**/.github/prompts/**",
    ".github/hooks/**",
    ".github/workflows/**",
    ".github/actions/**",
    "**/.husky/**",
    "**/.githooks/**",
    "**/.pre-commit-config.yaml",
    "**/lefthook.*",
    "**/lefthook-local.*",
    "**/.lefthook.*",
    "**/.lefthook-local.*",
    "**/.lefthook/**",
    "**/.lefthook-local/**",
)


def matches(folded: str, pattern: str) -> bool:
    # A folder pattern also matches the folder's own name: a link put in its place.
    regex = re.escape(pattern).replace(r"\*\*/", "(?:.*/)?").replace(r"/\*\*", "(?:/.*)?").replace(r"\*", "[^/]*")
    return re.fullmatch(regex, folded, re.DOTALL) is not None


def is_steering(path: str) -> bool:
    folded = path.casefold()
    return any(matches(folded, pattern) for pattern in STEERING)


def paths_of(entry: dict) -> list[str]:
    """Every name a changed file has on either side: both for a rename."""
    names = [entry["filename"]]
    if entry.get("previous_filename"):
        names.append(entry["previous_filename"])
    return names


def shown(path: str) -> str:
    """A path safe to print: no character in it can end a line, start a workflow command or form a ##[command]."""
    return "".join(c if c.isprintable() and c != "#" else f"\\u{ord(c):04x}" for c in path)


def decide(association: str, same_repo: bool, files: list[dict], expected: int | None) -> tuple[bool, list[str]]:
    """Return whether the pull request passes, and the lines that say why."""
    touched = sorted({path for entry in files for path in paths_of(entry) if is_steering(path)})
    if association in MAINTAINERS or same_repo:
        if touched:
            who = association if association in MAINTAINERS else "a branch of this repository"
            return True, [f"A maintainer ({who}) may change files that steer an agent, run as a hook or control CI: " + ", ".join(map(shown, touched)) + "."]
        return True, ["No file that steers an agent, runs as a hook or controls CI changed."]
    if touched:
        # In a workflow command, % starts an escape (%0A is a new line).
        names = ", ".join(shown(path).replace("%", "%25") for path in touched)
        return False, [
            f"::error::This pull request changes files that coding agents read as instructions, that run as hooks or that control CI: {names}. "
            "Only a maintainer changes these files, because agents, hooks and CI working in this repository act on them. "
            "Take them out of the pull request; if the change is wanted, say so and a maintainer will port it (CONTRIBUTING.md).",
            "The files:",
            *(f"  - {shown(path)}" for path in touched),
        ]
    if expected is None:
        return False, [
            "::error::CHANGED_FILES, the number of files this pull request changes, is missing or not a whole number, "
            "so the listed files cannot be shown to be all of them. The workflow must set it from the pull request event."
        ]
    if len(files) != expected:
        return False, [
            f"::error::The API's file list has {len(files)} {'entry' if len(files) == 1 else 'entries'}, but the pull request event counts {expected} changed, "
            "so the files it did not list cannot be checked for agent instructions, hooks or CI files. Split the pull request."
        ]
    return True, ["No file that steers an agent, runs as a hook or controls CI changed."]


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print("usage: steering-files.py <changed files, JSON Lines>", file=sys.stderr)
        return 2
    with open(argv[1], encoding="utf-8") as listed:
        files = [json.loads(line) for line in listed if line.strip()]
    count = os.environ.get("CHANGED_FILES", "").strip()
    repo = os.environ.get("REPO", "")
    same_repo = bool(repo) and os.environ.get("HEAD_REPO", "") == repo
    # Only ASCII digits: int() also takes "-1", "+2" and other scripts' digits.
    expected = int(count) if count.isascii() and count.isdigit() else None
    passed, lines = decide(os.environ.get("AUTHOR_ASSOCIATION", ""), same_repo, files, expected)
    for line in lines:
        print(line)
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
