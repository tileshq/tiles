#!/usr/bin/env python3
"""Fail a pull request whose stream bench is slower than its base's (ADR-181).

Builds the benches of crates/tiles-bench in two checkouts, the base and the
head, each into its own target folder, then runs the two sides' binaries in
turns on this machine, ROUNDS rounds, the order swapped each round, so a
machine that slows down mid-run slows both sides alike. Each run prints one
JSON line per bench: its samples' times per replay, in nanoseconds, and the
bytes one replay wrote, or on a maker's line (stream/make/*), the pictures one
replay made (crates/tiles-bench).

Each round gives a bench one ratio: the head's median sample over the base's
in that round. A bench fails when its ratio is above 1 + BOUND, the noise
bound ADR-181 measured from repeated runs of the same commit against itself,
in most rounds: in every round when there are fewer than five, else in more
than half of them, so one noisy round fails nothing. The table shows the
median ratio and how many rounds were over; raising the bound means editing
BOUND. Each side's bytes, one count a round, are shown beside its time and
never judged; when both sides wrote the same count every round and the head's
is below the base's, the row is flagged, so a faster head that does less work
shows. A side whose count varies across rounds shows its range and "varies",
and its bench is never flagged. A maker's line whose base made no picture in
any round, so has no time to compare, fails when its head made pictures in most
rounds, as above: the head makes pictures the base made none of. A pre-cut
maker's line (stream/make/<session>/precut) times only the bench's stand-in
copy of a picture, a few microseconds and mostly noise, so it is judged by the
pictures it made, not by its time: it fails when the head made more pictures
than the base in most rounds, as above, and its time is shown, not judged. A
bench only
one side has is listed, not judged, and a base with no benches passes with a
note.

    bench-gate.py --base <checkout> --head <checkout> [--rounds N] [--json OUT]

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

# The noise bound: a bench 10% slower than its base fails (ADR-181).
BOUND = 0.10
ROUNDS = 5
BINARIES = ("bench-stream",)
# A line of the pictures a maker made, whose count is pictures, not bytes.
MAKER = "stream/make/"
# Why a maker's line whose base made no picture fails.
MADE_NONE = "the head makes pictures the base made none of"
# A pre-cut maker's line, judged by the pictures it made, not by its time.
PRECUT = "/precut"
# Why a pre-cut maker's line fails.
MADE_MORE = "the head makes more pictures than the base"
CRATE = Path("crates/tiles-bench/Cargo.toml")

# side -> bench -> one parsed run per round: its samples (ns) and bytes.
Runs = dict[str, dict[str, list[dict]]]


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


def needed(rounds: int) -> int:
    """How many of `rounds` paired ratios must be over the bound to fail a bench."""
    return rounds if rounds < ROUNDS else rounds // 2 + 1


def judge(runs: Runs) -> list[dict]:
    """One row per bench, by name: its times, its bytes, its ratios and whether it passed."""
    base, head = runs.get("base", {}), runs.get("head", {})
    rows = []
    for name in sorted(set(base) | set(head)):
        if name not in base or name not in head:
            rows.append({"bench": name, "verdict": "new" if name in head else "gone"})
            continue
        pairs = [
            (statistics.median(h["ns"]), statistics.median(b["ns"]))
            for h, b in zip(head[name], base[name])
            if h["ns"] and b["ns"] and statistics.median(b["ns"]) > 0
        ]
        made = sum(h["out"] > 0 for h in head[name])
        if not pairs and name.startswith(MAKER) and not any(b["out"] for b in base[name]) \
                and made >= needed(len(head[name])):
            rows.append({
                "bench": name,
                "over": made,
                "rounds": len(head[name]),
                "base_out": [b["out"] for b in base[name]],
                "head_out": [h["out"] for h in head[name]],
                "verdict": "slower",
                "why": MADE_NONE,
            })
            continue
        if not pairs:
            rows.append({"bench": name, "verdict": "no samples"})
            continue
        ratios = [h / b for h, b in pairs]
        row = {
            "bench": name,
            "base_ns": statistics.median(b for _, b in pairs),
            "head_ns": statistics.median(h for h, _ in pairs),
            "ratio": statistics.median(ratios),
            "base_out": [b["out"] for b in base[name]],
            "head_out": [h["out"] for h in head[name]],
        }
        if name.startswith(MAKER) and name.endswith(PRECUT):
            counts = list(zip(head[name], base[name]))
            over = sum(h["out"] > b["out"] for h, b in counts)
            row.update(over=over, rounds=len(counts), counted=True)
            row["verdict"] = "slower" if over >= needed(len(counts)) else "ok"
            if row["verdict"] == "slower":
                row["why"] = MADE_MORE
        else:
            over = sum(r > 1 + BOUND for r in ratios)
            row.update(over=over, rounds=len(ratios))
            row["verdict"] = "slower" if over >= needed(len(ratios)) else "ok"
        rows.append(row)
    return rows


def written(counts: list[int]) -> str:
    """One side's bytes over the rounds: the count, or its range when it varies."""
    low, high = min(counts), max(counts)
    return str(low) if low == high else f"{low}-{high} varies"


def fewer(row: dict) -> bool:
    """Whether the head wrote fewer bytes, each side the same count every round."""
    base, head = set(row["base_out"]), set(row["head_out"])
    return len(base) == 1 and len(head) == 1 and min(head) < min(base)


def table(rows: list[dict]) -> list[str]:
    """The rows as a Markdown table, the regressions named first."""
    failed = [r["bench"] for r in rows if r["verdict"] == "slower"]
    judged = [r for r in rows if "ratio" in r or r["verdict"] == "slower"]
    worst = max((r["ratio"] for r in judged if "ratio" in r and not r.get("counted")), default=None)
    head = (
        f"{len(failed)} of {len(judged)} benches slower than the base by more than {BOUND:.0%}"
        + (f"; the slowest at {worst:.3f} times the base." if worst is not None else ".")
    )
    lines = [
        head, "",
        f"| Bench | Base | Head | Head / base | Rounds over {BOUND:.0%} | Base bytes | Head bytes | Verdict |",
        "|---|---:|---:|---:|---:|---:|---:|---|",
    ]
    for r in sorted(rows, key=lambda r: (r["verdict"] != "slower", r["bench"])):
        if "ratio" in r:
            note = "; head wrote fewer bytes" if fewer(r) else ""
            note += f"; {r['why']}" if "why" in r else ""
            over = "more pictures" if r.get("counted") else "over"
            lines.append(
                f"| {r['bench']} | {r['base_ns'] / 1e6:.3f} ms | {r['head_ns'] / 1e6:.3f} ms "
                f"| {r['ratio']:.3f} | {r['over']}/{r['rounds']} {over} | {written(r['base_out'])} | {written(r['head_out'])} "
                f"| {r['verdict']}{note} |"
            )
        elif "why" in r:
            lines.append(
                f"| {r['bench']} | | | | {r['over']}/{r['rounds']} made | {written(r['base_out'])} "
                f"| {written(r['head_out'])} | {r['verdict']}; {r['why']} |"
            )
        else:
            lines.append(f"| {r['bench']} | | | | | | | {r['verdict']} |")
    return lines


def build(tree: Path, target: Path) -> dict[str, Path] | None:
    """Builds `tree`'s bench binaries into `target`; None when it has none.

    Each side needs a target folder of its own: cargo's build hash for a
    package does not depend on the checkout's folder, and it counts a package
    fresh when its sources are older than what it built, so a head checked out
    before the base was built would get the base's binaries from a shared one.
    """
    if not (tree / CRATE).is_file():
        return None
    command = [
        "cargo", "build", "--release", "--locked", "-p", "tiles-bench",
        "--bins", "--message-format=json-render-diagnostics",
    ]
    # A tree from before the composed screen was in every build has its
    # benches behind a feature.
    if any(line.startswith("compose = ") for line in (tree / CRATE).read_text().splitlines()):
        command += ["--features", "compose"]
    done = subprocess.run(
        command, cwd=tree, env={**os.environ, "CARGO_TARGET_DIR": str(target)},
        stdout=subprocess.PIPE, text=True, check=False,
    )
    if done.returncode != 0:
        raise RuntimeError(f"cargo build in {tree} exited {done.returncode}")
    found = {}
    for line in done.stdout.splitlines():
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        name = message.get("target", {}).get("name")
        if message.get("reason") == "compiler-artifact" and name in BINARIES and message.get("executable"):
            found[name] = Path(message["executable"])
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
                    runs[side].setdefault(name, []).append(row)
        print(f"round {n + 1} of {rounds} done", file=sys.stderr, flush=True)
    return runs


def report(rows: list[dict]) -> int:
    """Prints the table, writes it to the job summary, and returns the exit status."""
    lines = table(rows)
    print("\n".join(lines))
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a", encoding="utf-8") as out:
            out.write("## Paint and stream benches against the base\n\n" + "\n".join(lines) + "\n")
    slower = [r for r in rows if r["verdict"] == "slower"]
    for r in slower:
        why = f"fails: {r['why']}" if "why" in r else f"is slower than on the base by more than {BOUND:.0%}"
        print(f"::error::{r['bench']} {why} in {r['over']} of {r['rounds']} rounds (ADR-181)")
    return 1 if slower else 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--base", type=Path)
    parser.add_argument("--head", type=Path)
    parser.add_argument("--rounds", type=int, default=ROUNDS)
    parser.add_argument("--json", type=Path, help="write every sample here")
    args = parser.parse_args(argv)
    if not args.base or not args.head or args.rounds < 1:
        parser.error("--base and --head are needed, and --rounds of 1 or more")
    work = Path(tempfile.mkdtemp(prefix="bench-gate-"))
    try:
        binaries = {}
        for side, tree in (("base", args.base), ("head", args.head)):
            built = build(tree.resolve(), (work / side / "target").resolve())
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
    rows = judge(runs)
    if args.json:
        args.json.write_text(json.dumps({"bound": BOUND, "rounds": args.rounds, "runs": runs, "rows": rows}))
    return report(rows)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
