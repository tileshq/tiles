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
AUTHOR_ASSOCIATION (github.event.pull_request.author_association) and
CHANGED_FILES (github.event.pull_request.changed_files).

A maintainer (OWNER, MEMBER or COLLABORATOR) passes whatever it changes. For
anyone else the check fails when an added, changed, renamed (either name) or
removed path matches STEERING, or when the list holds fewer files than
CHANGED_FILES says the pull request changes: a list that cannot show every
file does not pass them. Input it cannot read crashes, which fails too.

.github/workflows/steering-files.yml runs main's copy of this script, never
the pull request's.
"""

from __future__ import annotations

import fnmatch
import json
import os
import sys

MAINTAINERS = frozenset({"OWNER", "MEMBER", "COLLABORATOR"})

# Files that steer a coding agent, run as a hook or control CI, matched
# case-blind; a leading **/ also matches at the top, and a trailing /** matches any depth.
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
    "**/.github/copilot-instructions.md",
    "**/.github/instructions/**",
    ".github/hooks/**",
    ".github/workflows/**",
    ".github/actions/**",
    "**/.husky/**",
    "**/.githooks/**",
    "**/.pre-commit-config.yaml",
    "**/lefthook*.yml",
    "**/lefthook*.yaml",
    "**/lefthook*.toml",
    "**/lefthook*.json",
    "**/lefthook*.jsonc",
    "**/.lefthook*.yml",
    "**/.lefthook*.yaml",
    "**/.lefthook*.toml",
    "**/.lefthook*.json",
    "**/.lefthook*.jsonc",
)


def matches(folded: str, pattern: str) -> bool:
    # fnmatch's * also matches "/", so */x.md is x.md in any folder. A folder
    # pattern also matches the folder's own name: a link put in its place.
    glob = pattern.replace("**", "*")
    return fnmatch.fnmatchcase(folded, glob) or (pattern.endswith("/**") and fnmatch.fnmatchcase(folded, glob[:-2]))


def is_steering(path: str) -> bool:
    folded = path.casefold()
    return any(matches(folded, pattern) or (pattern.startswith("**/") and matches(folded, pattern[3:])) for pattern in STEERING)


def paths_of(entry: dict) -> list[str]:
    """Every name a changed file has on either side: both for a rename."""
    names = [entry["filename"]]
    if entry.get("previous_filename"):
        names.append(entry["previous_filename"])
    return names


def shown(path: str) -> str:
    """A path safe to print: no character in it can end a line or start a workflow command."""
    return "".join(c if c.isprintable() else f"\\u{ord(c):04x}" for c in path)


def decide(association: str, files: list[dict], expected: int | None) -> tuple[bool, list[str]]:
    """Return whether the pull request passes, and the lines that say why."""
    touched = sorted({path for entry in files for path in paths_of(entry) if is_steering(path)})
    if association in MAINTAINERS:
        if touched:
            return True, [f"A maintainer ({association}) may change files that steer an agent, run as a hook or control CI: " + ", ".join(map(shown, touched)) + "."]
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
    if expected is not None and len(files) < expected:
        return False, [
            f"::error::The API listed {len(files)} of the {expected} files this pull request changes, "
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
    passed, lines = decide(os.environ.get("AUTHOR_ASSOCIATION", ""), files, int(count) if count else None)
    for line in lines:
        print(line)
    if "GITHUB_STEP_SUMMARY" in os.environ:
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
            for line in lines:
                summary.write(line.removeprefix("::error::") + "\n")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
