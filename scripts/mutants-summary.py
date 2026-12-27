#!/usr/bin/env python3
"""Count a cargo-mutants run by file and name each mutant the tests missed (ADR-154).

    python3 scripts/mutants-summary.py <mutants.out> [--summary FILE]

Reads caught.txt, missed.txt, timeout.txt and unviable.txt from the run's
output directory and prints a Markdown table of the four counts for each
file, then the missed and timed-out mutants. With --summary the Markdown is
appended to FILE (the job summary) and each missed mutant is printed as a
GitHub warning on its line instead. A missing file counts as empty, so a run
that stopped early or found no mutants still prints its table. It always
exits 0: the mutation runs never block a merge.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

KINDS = ("caught", "missed", "unviable", "timeout")
NAME = re.compile(r"^(?P<file>[^:]+):(?P<line>\d+):(?P<col>\d+): (?P<what>.+)$")


def read(out: Path) -> dict[str, list[str]]:
    """Each outcome's mutant names, in the order the run wrote them."""
    found = {}
    for kind in KINDS:
        path = out / f"{kind}.txt"
        text = path.read_text(encoding="utf-8") if path.is_file() else ""
        found[kind] = [line for line in text.splitlines() if line.strip()]
    return found


def markdown(found: dict[str, list[str]]) -> str:
    """The counts by file, a total row, then the missed and timed-out mutants."""
    counts: dict[str, dict[str, int]] = {}
    for kind, names in found.items():
        for name in names:
            match = NAME.match(name)
            file = match["file"] if match else "?"
            counts.setdefault(file, dict.fromkeys(KINDS, 0))[kind] += 1
    lines = ["| file | " + " | ".join(KINDS) + " |", "|---|" + "---:|" * len(KINDS)]
    for file in sorted(counts):
        lines.append(f"| `{file}` | " + " | ".join(str(counts[file][k]) for k in KINDS) + " |")
    lines.append("| **all** | " + " | ".join(f"**{len(found[k])}**" for k in KINDS) + " |")
    for kind in ("missed", "timeout"):
        if found[kind]:
            lines += ["", f"{kind.capitalize()} ({len(found[kind])}):", "", "```"]
            lines += found[kind]
            lines.append("```")
    return "\n".join(lines) + "\n"


def warnings(found: dict[str, list[str]]) -> list[str]:
    """A GitHub warning on the line of each missed mutant."""
    out = []
    for name in found["missed"]:
        match = NAME.match(name)
        if match:
            out.append(f"::warning file={match['file']},line={match['line']},title=missed mutant::{match['what']}")
    return out


def main(argv: list[str]) -> int:
    if len(argv) not in (1, 3) or (len(argv) == 3 and argv[1] != "--summary"):
        print(__doc__.strip().split("\n\n")[1], file=sys.stderr)
        return 0
    found = read(Path(argv[0]))
    if len(argv) == 3:
        with open(argv[2], "a", encoding="utf-8") as summary:
            summary.write(markdown(found))
        for line in warnings(found):
            print(line)
    else:
        sys.stdout.write(markdown(found))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
