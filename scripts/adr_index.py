#!/usr/bin/env python3
"""Print the table of architecture decision records, one row per record.

Each docs/adr/ADR-NNN-short-title.md carries its row's words on one line of the
list under its title, directly under the Date line:

    - Decision: The decision in one sentence

The table is printed and never committed: as a file, every branch that adds a
record would add its row at the same place and conflict with every other.
scripts/check-docs.py fails CI on a record this script cannot read.

Usage: python3 scripts/adr_index.py. Paths are relative to the repo.
"""

from __future__ import annotations

import re
import sys
import unicodedata
from pathlib import Path

NAME = re.compile(r"(ADR-[0-9]{3})-[a-z0-9]+(?:-[a-z0-9]+)*\.md")
ROW = re.compile(r"[\s|*+.\d-]*\[?ADR-[0-9]{3}\b")
FIELD = re.compile(r"- [A-Z][a-z]+: \s*\S")
UNSAFE = ("Cc", "Cf", "Zl", "Zp")  # control, format, line and paragraph separator
LONGEST = 1000
README = "README.md"


def header(path: Path) -> list[str]:
    """The lines above the first section, which hold the title and the list under it."""
    lines = path.read_text(encoding="utf-8").split("\n")
    end = next((index for index, line in enumerate(lines) if line.startswith("## ")), len(lines))
    return lines[:end]


def field(lines: list[str], name: str) -> list[int]:
    """The indexes of the `- name: ` lines that say something."""
    return [index for index, line in enumerate(lines) if re.match(rf"- {name}: \s*\S", line)]


def records(root: Path) -> list[Path]:
    """Every page of docs/adr but the README, and every file named as if it were a record."""
    paths = (path for path in (root / "docs/adr").glob("*") if path.name != README)
    return sorted(path for path in paths if re.match(r"adr-|.*\.md$", path.name, re.I | re.S))


def check_record(where: str, number: str, lines: list[str], problems: list[str]) -> None:
    if not lines:
        problems.append(f'{where}: starts with a section; put "# {number}: " and the title, and the list, above it')
        return
    if not re.match(rf"# {number}: \s*\S", lines[0]):
        problems.append(f'{where}: the first line is not "# {number}: " and a title; make the two numbers agree')
    for index, line in enumerate(lines[1:], 2):
        if line.strip() and not FIELD.match(line):
            problems.append(
                f'{where}:{index}: above the first section only whole "- Name: text" lines follow the title; '
                "join this line to the one it goes on from, or move it below"
            )
    if not field(lines, "Status"):
        problems.append(f'{where}: no "- Status: " line above the first section; add one above the Date line')
    decisions = field(lines, "Decision")
    if len(decisions) != 1:
        problems.append(
            f'{where}: {len(decisions)} "- Decision: " lines above the first section; '
            "it needs one, directly under the Date line, with the decision in one sentence"
        )
        return
    if not lines[decisions[0] - 1].startswith("- Date: "):
        problems.append(f'{where}: the "- Decision: " line is not directly under the "- Date: " line; move it there')
    decision = lines[decisions[0]].removeprefix("- Decision: ")
    if len(decision) > LONGEST:
        problems.append(f"{where}: the decision has {len(decision)} characters; say it in {LONGEST} or fewer")
    unsafe = next((char for char in decision if unicodedata.category(char) in UNSAFE), None)
    if unsafe:
        problems.append(
            f"{where}: the decision holds U+{ord(unsafe):04X}, a control, format or separator character; take it out"
        )


def check(root: Path) -> list[str]:
    problems: list[str] = []
    numbers: dict[str, list[str]] = {}
    paths = records(root)
    if not paths:
        problems.append("docs/adr: no records; has the format changed?")
    for path in paths:
        where = f"docs/adr/{ascii(path.name)[1:-1]}"
        name = NAME.fullmatch(path.name)
        if not name:
            problems.append(f"{where}: not named ADR-NNN-short-title.md, in lower case after the number; rename it")
            continue
        numbers.setdefault(name[1], []).append(where)
        try:
            lines = header(path)
        except (OSError, UnicodeDecodeError):
            problems.append(f"{where}: cannot be read as a file of UTF-8 text; make it one")
            continue
        check_record(where, name[1], lines, problems)
    for same in numbers.values():
        if len(same) > 1:
            problems.append(
                f"{' and '.join(same)}: the same number; "
                "give the newer one the next free number, in its file name, its title and every link to it"
            )
    readme = root / "docs/adr" / README
    try:
        lines = readme.read_text(encoding="utf-8").split("\n")
    except (OSError, UnicodeDecodeError):
        problems.append(f"docs/adr/{README}: cannot be read as a file of UTF-8 text; make it one")
        lines = []
    for number, line in enumerate(lines, 1):
        if ROW.match(line):
            problems.append(
                f"docs/adr/{README}:{number}: an index row; drop it and put its sentence in the "
                '"- Decision: " line of the record, which scripts/adr_index.py prints'
            )
    return problems


def table(root: Path) -> str:
    """The table of a tree `check` found no problem in."""
    rows = ["| Record | Decision |", "|---|---|"]
    for path in records(root):
        lines = header(path)
        decision = lines[field(lines, "Decision")[0]].removeprefix("- Decision:").strip()
        cell = re.sub(r"(?<!\\)\|", r"\\|", decision)
        rows.append(f"| [{NAME.fullmatch(path.name)[1]}]({path.name}) | {cell} |")
    return "\n".join(rows) + "\n"


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    problems = check(root)
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stdout.write(table(root))
    return 0


if __name__ == "__main__":
    sys.exit(main())
