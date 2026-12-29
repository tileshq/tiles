#!/usr/bin/env python3
"""Hand-made mutants of the scripts macOS's osascript runs, which cargo-mutants
cannot mutate: window.js (the card window's placement and its buttons) and
the pasteboard and display-scale scripts held in Rust strings. Each mutant
replaces one exact piece of text, which must occur exactly once; the tests are
run, and a mutant they pass on is missed. A baseline run with no mutant must
pass first. Writes caught.txt, missed.txt and a log per mutant to OUT.

Usage: js_mutants.py OUT   (from the repository root, on macOS)
"""

import os
import subprocess
import sys
import time
from pathlib import Path

WINDOW = "crates/tiles-cli/src/window.js"
PICTURE = "crates/tiles-cli/src/picture.rs"
DISPLAYS = "crates/tiles-cli/src/displays.rs"

MUTANTS = [
    ("W1", WINDOW, "const fit = Math.min(1, room.w * 0.9 / w, room.h * 0.9 / h);",
     "const fit = Math.min(1, room.h * 0.9 / h);"),
    ("W2", WINDOW, "let w = px.w / screen.scale, h = px.h / screen.scale;",
     "let w = px.w, h = px.h;"),
    ("W3", WINDOW, "x: Math.max(v.x, Math.min(at.x, v.x + v.w - w)),",
     "x: Math.min(at.x, v.x + v.w - w),"),
    ("W4", WINDOW, "top: Math.min(v.y + v.h, Math.max(at.top, v.y + h)),",
     "top: Math.max(at.top, v.y + h),"),
    ("W5", WINDOW, "inside(topLeft, w, h + titleBar, screen.visible)",
     "inside(topLeft, w, h, screen.visible)"),
    ("W6", WINDOW, "if (right - tRight >= w + gap) {", "if (false) {"),
    ("W7", WINDOW, "x = tRight + gap;", "x = tRight;"),
    ("W8", WINDOW, "} else if (tLeft - left >= w + gap) {", "} else if (false) {"),
    ("W9", WINDOW, "x = right - w;\n", "x = right - w - gap;\n"),
    ("W10", WINDOW, "if (held >= 0) {", "if (false) {"),
    ("W11", WINDOW, "at = { x: right - w - margin, top: top - margin };",
     "at = { x: right - w, top: top };"),
    ("W12", WINDOW, "cy = primaryTop - (t.y + t.h / 2);", "cy = t.y + t.h / 2;"),
    ("W13", WINDOW, "task.arguments = $([command, id]);", "task.arguments = $([command]);"),
    ("W14", WINDOW, "return ACTIONS.some(a => a.command === command) ? command : null;",
     "return null;"),
    ("W15", WINDOW, "return said.split('\\n')[0].split(home + '/').join('~/');",
     "return said;"),
    ("P1", PICTURE, "  board.clearContents;\n", ""),
    ("P2", PICTURE, "if (!board.setDataForType(data, 'public.png')) {",
     "if (!board.setDataForType(data, 'public.tiff')) {"),
    ("P3", PICTURE, "  if (data.isNil()) { throw new Error('cannot read ' + argv[0]); }\n", ""),
    ("D1", DISPLAYS, "out.push(screens.objectAtIndex(i).backingScaleFactor);", "out.push(1);"),
]

TEST = [
    "cargo", "test", "--locked", "-p", "tiles-cli", "--lib",
    "--test", "open", "--test", "picture",
    "--", "--include-ignored", "--skip", "wrap::", "--skip", "pane::",
]
LIMIT = 900


def run_tests(log: Path) -> tuple[int, float]:
    start = time.monotonic()
    with log.open("w") as f:
        try:
            code = subprocess.run(TEST, stdout=f, stderr=subprocess.STDOUT, timeout=LIMIT).returncode
        except subprocess.TimeoutExpired:
            code = -1
    return code, time.monotonic() - start


def write(out: Path, caught: list[str], missed: list[str]) -> None:
    (out / "caught.txt").write_text("".join(f"{c}\n" for c in caught))
    (out / "missed.txt").write_text("".join(f"{m}\n" for m in missed))


def main() -> int:
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    code, took = run_tests(out / "baseline.log")
    print(f"baseline: exit {code} in {took:.0f} s", flush=True)
    if code != 0:
        print("the baseline fails; no mutant was run", flush=True)
        return 1
    caught, missed = [], []
    for name, path, old, new in MUTANTS:
        text = Path(path).read_text()
        n = text.count(old)
        if n != 1:
            print(f"{name}: the text occurs {n} times in {path}; skipped", flush=True)
            missed.append(f"{name} SKIPPED ({n} matches) {path}")
            write(out, caught, missed)
            continue
        Path(path).write_text(text.replace(old, new, 1))
        try:
            code, took = run_tests(out / f"{name}.log")
        finally:
            Path(path).write_text(text)
        line = f"{name} {path}: {old.strip()!r} -> {new.strip()!r}"
        outcome = "TIMEOUT" if code == -1 else ("caught" if code != 0 else "MISSED")
        print(f"{name}: {outcome} (exit {code}, {took:.0f} s)", flush=True)
        (caught if code != 0 else missed).append(f"{outcome} {line}")
        write(out, caught, missed)
    write(out, caught, missed)
    print(f"{len(caught)} caught, {len(missed)} missed", flush=True)
    return 0


if __name__ == "__main__":
    os.environ.setdefault("TILES_WINDOW_TEST", "on-a-throwaway-runner")
    sys.exit(main())
