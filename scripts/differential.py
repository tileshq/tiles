#!/usr/bin/env python3
"""Compares the frames two builds drew from the same recorded sessions (ADR-150).

    python3 scripts/differential.py <base dir> <head dir> [--summary <file>]

Each directory holds one `<session>.<path>.frames` file per recorded session
and drawing path, as the `differential::tests::frames_are_written` test
writes them under `TILES_DIFF_OUT`. For every file the two sides share, it
reports the first frame that differs: its number, its time on the log's
clock, the cursor, the rows that differ and the pictures. A file only one
side has is reported too. The exit status is 1 when anything differs, 0
when every frame is the same, 2 on a usage error or a file it cannot read.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

# Rows shown for one differing frame.
MOST_ROWS = 12


class Frame:
    """One frame: the terminal after one write."""

    def __init__(self, number: int, micros: int, cursor: str, rows: list[str]):
        self.number = number
        self.micros = micros
        self.cursor = cursor
        self.rows = rows
        self.pictures: list[str] = []

    def key(self) -> tuple:
        return (self.cursor, tuple(self.rows), tuple(self.pictures))


def read(path: Path) -> list[Frame]:
    """The frames of one file, each row resolved to its text."""
    table: dict[str, str] = {}
    frames: list[Frame] = []
    for line in path.read_text(encoding="utf-8").split("\n"):
        kind, _, rest = line.partition(" ")
        if kind == "row":
            number, _, text = rest.partition(" ")
            table[number] = text
        elif kind == "frame":
            # frame <n> <micros> cursor <y,x>[ hidden] rows <id,id,...>
            head, _, ids = rest.partition(" rows ")
            parts = head.split(" ")
            number, micros = int(parts[0]), int(parts[1])
            cursor = " ".join(parts[3:])
            rows = [table[i] for i in ids.split(",")] if ids else []
            frames.append(Frame(number, micros, cursor, rows))
        elif kind == "picture":
            if not frames:
                raise ValueError(f"{path}: a picture before any frame")
            frames[-1].pictures.append(rest)
        elif line:
            raise ValueError(f"{path}: cannot read {line[:60]!r}")
    return frames


def first_difference(base: list[Frame], head: list[Frame]) -> str | None:
    """A report of the first frame where `base` and `head` differ."""
    for b, h in zip(base, head):
        if b.key() != h.key():
            return describe(b, h)
    if len(base) != len(head):
        n = min(len(base), len(head))
        longer, which = (base, "main") if len(base) > len(head) else (head, "head")
        at = longer[n].micros / 1e6
        return (
            f"  the first {n} frames are the same; {which} draws "
            f"{len(longer) - n} more, from frame {n} at {at:.3f} s\n"
        )
    return None


def describe(b: Frame, h: Frame) -> str:
    out = [f"  frame {b.number}: main at {b.micros / 1e6:.3f} s, head at {h.micros / 1e6:.3f} s\n"]
    if b.cursor != h.cursor:
        out.append(f"    cursor  main {b.cursor}  head {h.cursor}\n")
    if len(b.rows) != len(h.rows):
        out.append(f"    rows    main {len(b.rows)}  head {len(h.rows)}\n")
    differ = [y for y in range(min(len(b.rows), len(h.rows))) if b.rows[y] != h.rows[y]]
    for y in differ[:MOST_ROWS]:
        out.append(f"    row {y:3}  main {b.rows[y]}\n")
        out.append(f"    row {y:3}  head {h.rows[y]}\n")
    if len(differ) > MOST_ROWS:
        out.append(f"    and {len(differ) - MOST_ROWS} rows more\n")
    if b.pictures != h.pictures:
        for p in b.pictures:
            out.append(f"    picture main {p}\n")
        for p in h.pictures:
            out.append(f"    picture head {p}\n")
    return "".join(out)


def compare(base_dir: Path, head_dir: Path) -> tuple[str, int, int]:
    """The report, how many files differ and how many were compared."""
    base = {p.name: p for p in base_dir.glob("*.frames")}
    head = {p.name: p for p in head_dir.glob("*.frames")}
    report: list[str] = []
    differ = 0
    for name in sorted(base.keys() | head.keys()):
        if name not in head:
            report.append(f"{name}: drawn on main only\n")
            differ += 1
            continue
        if name not in base:
            report.append(f"{name}: drawn on the head only\n")
            differ += 1
            continue
        found = first_difference(read(base[name]), read(head[name]))
        if found:
            report.append(f"{name}:\n{found}")
            differ += 1
    return "".join(report), differ, len(base.keys() | head.keys())


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("base", type=Path)
    parser.add_argument("head", type=Path)
    parser.add_argument("--summary", type=Path, help="also append the report here, as Markdown")
    args = parser.parse_args(argv)
    for d in (args.base, args.head):
        if not d.is_dir():
            print(f"differential: {d} is not a directory", file=sys.stderr)
            return 2
    try:
        report, differ, total = compare(args.base, args.head)
    except (OSError, LookupError, ValueError) as e:
        print(f"differential: {e}", file=sys.stderr)
        return 2
    if total == 0:
        print("differential: no frames to compare", file=sys.stderr)
        return 2
    if differ:
        head = f"{differ} of {total} recorded drawings differ from main's\n\n"
    else:
        head = f"All {total} recorded drawings are the same as main's, frame for frame.\n"
    print(head + report, end="")
    if args.summary:
        with args.summary.open("a", encoding="utf-8") as f:
            f.write("## Recorded sessions, main against this head\n\n")
            f.write(head)
            if report:
                f.write("\n```text\n" + report + "```\n")
    return 1 if differ else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
