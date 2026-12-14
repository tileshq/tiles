#!/usr/bin/env python3
"""Fail a pull request whose paint or stream bench is slower than its base's (ADR-151).

Builds the benches of crates/tiles-bench in two checkouts, the base and the
head, into one target folder, then runs the two sides' binaries in turns on
this machine, ROUNDS rounds, the order swapped each round, so a machine that
slows down mid-run slows both sides alike. Each run prints one JSON line per
bench: its samples' times per replay, in nanoseconds (crates/tiles-bench).

A bench's ratio is the median, over the rounds, of the head's median sample
over the base's in the same round. The run fails when any bench's ratio is
above 1 + BOUND, the noise bound ADR-151 measured from repeated runs of the
same commit against itself. A bench only one side has is listed, not judged,
and a base with no benches passes with a note.

    bench-gate.py --base <checkout> --head <checkout> [--rounds N] [--bound F] [--json OUT]
    bench-gate.py --judge OUT [--bound F]      judge a saved run again

Writes a table to GITHUB_STEP_SUMMARY when it is set. Exits 1 on a regression,
2 on a build or run that failed, else 0.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
from pathlib import Path

# The noise bound: a bench 10% slower than its base fails (ADR-151).
BOUND = 0.10
ROUNDS = 5
BINARIES = ("bench-paint", "bench-stream")
CRATE = Path("crates/tiles-bench/Cargo.toml")

# side -> bench -> one list of samples (ns) per round.
Runs = dict[str, dict[str, list[list[int]]]]


def parse(text: str) -> dict[str, dict]:
    """The benches in a binary's output, by name: their samples and bytes."""
    found = {}
    for line in text.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        try:
            row = json.loads(line)
        except json.JSONDecodeError:
            continue
        if isinstance(row, dict) and isinstance(row.get("bench"), str) and row.get("ns"):
            found[row["bench"]] = {"ns": [int(n) for n in row["ns"]], "out": int(row.get("out", 0))}
    return found


def judge(runs: Runs, bound: float) -> list[dict]:
    """One row per bench, by name: its times, its ratio and whether it passed."""
    base, head = runs.get("base", {}), runs.get("head", {})
    rows = []
    for name in sorted(set(base) | set(head)):
        if name not in base or name not in head:
            rows.append({"bench": name, "verdict": "new" if name in head else "gone"})
            continue
        pairs = [
            (statistics.median(h), statistics.median(b))
            for h, b in zip(head[name], base[name])
            if h and b and statistics.median(b) > 0
        ]
        if not pairs:
            rows.append({"bench": name, "verdict": "no samples"})
            continue
        ratio = statistics.median(h / b for h, b in pairs)
        rows.append({
            "bench": name,
            "base_ns": statistics.median(b for _, b in pairs),
            "head_ns": statistics.median(h for h, _ in pairs),
            "ratio": ratio,
            "verdict": "slower" if ratio > 1 + bound else "ok",
        })
    return rows


def table(rows: list[dict], bound: float) -> list[str]:
    """The rows as a Markdown table, the regressions named first."""
    failed = [r["bench"] for r in rows if r["verdict"] == "slower"]
    judged = [r for r in rows if "ratio" in r]
    worst = max((r["ratio"] for r in judged), default=None)
    head = (
        f"{len(failed)} of {len(judged)} benches slower than the base by more than {bound:.0%}"
        + (f"; the slowest at {worst:.3f} times the base." if worst is not None else ".")
    )
    lines = [head, "", "| Bench | Base | Head | Head / base | Verdict |", "|---|---:|---:|---:|---|"]
    for r in sorted(rows, key=lambda r: (r["verdict"] != "slower", r["bench"])):
        if "ratio" in r:
            lines.append(
                f"| {r['bench']} | {r['base_ns'] / 1e6:.3f} ms | {r['head_ns'] / 1e6:.3f} ms "
                f"| {r['ratio']:.3f} | {r['verdict']} |"
            )
        else:
            lines.append(f"| {r['bench']} | | | | {r['verdict']} |")
    return lines


def build(tree: Path, target: Path, into: Path) -> dict[str, Path] | None:
    """Builds `tree`'s bench binaries and copies them into `into`; None when it has none."""
    if not (tree / CRATE).is_file():
        return None
    command = [
        "cargo", "build", "--release", "--locked", "-p", "tiles-bench", "--features", "compose",
        "--bins", "--message-format=json-render-diagnostics",
    ]
    done = subprocess.run(
        command, cwd=tree, env={**os.environ, "CARGO_TARGET_DIR": str(target)},
        stdout=subprocess.PIPE, text=True, check=False,
    )
    if done.returncode != 0:
        raise RuntimeError(f"cargo build in {tree} exited {done.returncode}")
    into.mkdir(parents=True, exist_ok=True)
    found = {}
    for line in done.stdout.splitlines():
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        name = message.get("target", {}).get("name")
        if message.get("reason") == "compiler-artifact" and name in BINARIES and message.get("executable"):
            # One target folder serves both sides, so each side keeps a copy
            # of its own binary before the other is built over it.
            found[name] = Path(shutil.copy2(message["executable"], into / name))
    missing = set(BINARIES) - set(found)
    if missing:
        raise RuntimeError(f"cargo built no {', '.join(sorted(missing))} in {tree}")
    return found


def run(binaries: dict[str, dict[str, Path]], rounds: int) -> Runs:
    """Every side's binaries in turns, `rounds` rounds, the order swapped each round."""
    runs: Runs = {side: {} for side in binaries}
    sides = sorted(binaries)
    for n in range(rounds):
        for side in sides if n % 2 == 0 else sides[::-1]:
            for binary in BINARIES:
                done = subprocess.run(
                    [str(binaries[side][binary]), "--bench"],
                    stdout=subprocess.PIPE, text=True, check=False,
                )
                if done.returncode != 0:
                    raise RuntimeError(f"{side} {binary} exited {done.returncode}")
                for name, row in parse(done.stdout).items():
                    runs[side].setdefault(name, []).append(row["ns"])
        print(f"round {n + 1} of {rounds} done", file=sys.stderr, flush=True)
    return runs


def report(rows: list[dict], bound: float) -> int:
    """Prints the table, writes it to the job summary, and returns the exit status."""
    lines = table(rows, bound)
    print("\n".join(lines))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write("## Paint and stream benches against the base\n\n" + "\n".join(lines) + "\n")
    slower = [r["bench"] for r in rows if r["verdict"] == "slower"]
    for name in slower:
        print(f"::error::{name} is slower than on the base by more than {bound:.0%} (ADR-151)")
    return 1 if slower else 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--base", type=Path)
    parser.add_argument("--head", type=Path)
    parser.add_argument("--rounds", type=int, default=ROUNDS)
    parser.add_argument("--bound", type=float, default=BOUND)
    parser.add_argument("--json", type=Path, help="write every sample here")
    parser.add_argument("--judge", type=Path, help="judge a run --json saved, without building")
    parser.add_argument("--target-dir", type=Path, help="cargo's target folder for both sides")
    args = parser.parse_args(argv)
    if args.judge:
        runs = json.loads(args.judge.read_text())["runs"]
        return report(judge(runs, args.bound), args.bound)
    if not args.base or not args.head or args.rounds < 1:
        parser.error("--base and --head are needed, and --rounds of 1 or more")
    work = Path(tempfile.mkdtemp(prefix="bench-gate-"))
    target = args.target_dir or work / "target"
    try:
        binaries = {}
        for side, tree in (("base", args.base), ("head", args.head)):
            built = build(tree.resolve(), target.resolve(), work / side)
            if built is None:
                print(f"The {side} has no benches ({CRATE}); there is nothing to compare.")
                return 0
            binaries[side] = built
        runs = run(binaries, args.rounds)
    except RuntimeError as failed:
        print(f"::error::{failed}")
        return 2
    finally:
        shutil.rmtree(work, ignore_errors=True)
    rows = judge(runs, args.bound)
    if args.json:
        args.json.write_text(json.dumps({"bound": args.bound, "rounds": args.rounds, "runs": runs, "rows": rows}))
    return report(rows, args.bound)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
