#!/usr/bin/env python3
"""Decide which of CI's jobs a run may skip (ADR-064, ADR-239, ADR-026).

Writes five outputs to GITHUB_OUTPUT, each `true` or `false`, and a sixth,
fuzz-targets, below:

  outside     A pull request from a fork whose author has no write access and
              which lacks the full-ci label. Only policy and secrets run, and
              the `checks passed` check fails until a maintainer adds the label.
  skip-build  rust, differential, release-binary, no-network, tear, formal
              and frame-model skip: every changed file is docs text that no
              build, test, fuzz target, proof or release check reads, or the
              pull request is outside.
  skip-deep   tear, formal and frame-model skip: every changed file is docs
              text or under adapters/, which no fuzz target, model test or
              proof reads, or the pull request is outside.
  skip-macos  the macOS leg, `lint and test (macOS)`, skips on a pull request
              (ADR-239): no changed file is one a macOS build or test can
              read differently from Linux's (see reaches_macos). A push, the
              daily run and a run by hand write `false` unless skip-build is
              `true`, so main keeps its Apple-silicon verdict. Whenever
              skip-build is `true`, this is too.
  skip-frame-model
              the frame model, TLC on the composed screen's TLA+ model,
              skips on a pull request (ADR-026, amended 2026-12-31): no
              changed file is one of its inputs (see reaches_frame_model).
              A push, the daily run and a run by hand write `false` unless
              skip-deep is `true`, so main keeps its verdict on every tree.
              Whenever skip-deep is `true`, this is too.
  fuzz-targets
              the fuzz targets the fuzz job runs, one space between
              (ADR-064, amended 2026-12-31): on a pull request the security
              readers in FUZZ_ALWAYS, whatever it changes, and each target a
              changed file reaches (see FUZZ_TARGETS); every target on a push,
              the daily run, a run by hand or a diff git cannot list. Only an
              outside pull request skips the job. The job reads an empty
              value, as a crash leaves, as every target.

A job skips only on the literal `true`. Any doubt writes `false`: an event
other than a pull request or a push, a diff git cannot produce, an empty diff.
A crash leaves no output, which the workflow reads as run every job.

Reads EVENT (github.event_name), REPO, HEAD_REPO, AUTHOR_ASSOCIATION, LABELS
(a JSON list of label names), BEFORE (the commit a push replaced) and the
checkout in the working directory: the merge commit a pull request's CI
tests, or the pushed commit.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from typing import Callable

# Text no CI job but policy reads. docs/install.md is not one: the rust job's
# scripts/test_install.sh checks that it prints install.sh's key and SHA-256.
DOCS_TEXT_FILES = frozenset(
    {"README.md", "CHANGELOG.md", "CODE_OF_CONDUCT.md", "CONTRIBUTING.md", "SECURITY.md", "TRADEMARKS.md"}
)
DOCS_TEXT_DIR = "docs/"
READ_BY_A_BUILD_JOB = frozenset({"docs/install.md"})

# The add-ons: tiles-cli embeds them (crates/tiles-cli/src/addons.rs), so the
# rust, release-binary and no-network jobs still run; no fuzz target, model
# test or proof reads them.
ADAPTERS_DIR = "adapters/"

# What the macOS leg can see that Linux's jobs cannot (ADR-239): a file here,
# or one whose path or text names macOS, runs the leg on a pull request.
# tiles-cli and tiles-omni hold the macOS code (Keychain, windows, update,
# displays); the installer and package tests run on macOS alone; a dependency,
# toolchain or workflow change can build or run differently there; and every
# script and fixture the macOS job could read is counted rather than sorted.
MACOS_DIRS = (
    "crates/tiles-cli/",
    "crates/tiles-omni/",
    "adapters/",
    "fixtures/",
    "scripts/",
    ".github/",
    ".cargo/",
)
MACOS_FILES = frozenset({"docs/install.md", "rust-toolchain.toml", "rust-toolchain", "deny.toml"})
# A dependency file anywhere in the tree: each crate's manifest, the lock
# files, a build script.
MACOS_NAMES = frozenset({"Cargo.toml", "Cargo.lock", "build.rs"})
# Words in a path or in a file's text that mark code or data that differs by
# platform: a cfg on the operating system or vendor, the OS name read at run
# time, and the names macOS goes by. Matched without case, so `MacOS`,
# `target_os = "macos"` and `worst-case-macos/` all count.
MACOS_WORDS = (b"macos", b"darwin", b"apple", b"target_os", b"target_vendor", b"consts::os")

# The frame model's inputs (ADR-026, amended 2026-12-31): the job runs
# verify/formal/pipe/check.sh, which runs TLC on Pipe.tla with the folder's
# configs and fetches the pinned tla2tools.jar through scripts/fetch-tla2tools.sh.
# ci.yml defines the job and pins its runner, and this script decides whether
# it runs, so a change to either runs it too. TLC compiles and reads no Rust,
# so the code the model describes is not an input: a change there cannot
# change the verdict.
FRAME_MODEL_DIRS = ("verify/formal/pipe/",)
FRAME_MODEL_FILES = frozenset(
    {
        "scripts/fetch-tla2tools.sh",
        ".github/workflows/ci.yml",
        "scripts/ci-plan.py",
    }
)
# The fuzz job's targets (ADR-064, amended 2026-12-31): what each one
# compiles, read from its source in fuzz/fuzz_targets/. Every target links
# tiles-intent, directly or through tiles-term, which reads it; the ones that
# name tiles_term also read tiles-term; three compile a file of tiles-cli
# itself through #[path]. A folder ends in "/". A target also reads its own
# source and its seed corpus, fuzz/corpus/<target>/.
INTENT, TERM = "crates/tiles-intent/", "crates/tiles-term/"
FUZZ_TARGETS = {
    "block": (INTENT, TERM),
    "compose_stream": (INTENT, TERM),
    "dashboard_doc": (INTENT,),
    "file_rows": (INTENT,),
    "intent": (INTENT,),
    "pane_input": (INTENT, TERM),
    "pane_line": (INTENT, TERM, "crates/tiles-cli/src/pane/wire.rs"),
    "terminal_replies": (INTENT, TERM),
    "update_release": (INTENT, "crates/tiles-cli/src/update/release.rs"),
    "warehouse_rows": (INTENT,),
    "warehouse_source": (INTENT,),
    "wrap_input": (INTENT, TERM, "crates/tiles-cli/src/wrap/compose/input.rs"),
}
# The readers fuzzed on every pull request, whatever it changes: bytes that
# come from outside this machine or from a file anyone could have written.
# update_release reads what a release says of itself before `tiles update`
# trusts it; terminal_replies, what answers Tiles' queries on the terminal;
# warehouse_rows, the rows and names a warehouse or Omni sends back; file_rows,
# a CSV or JSON file the person points Tiles at. warehouse_source is not one:
# it reads the SQL the model writes, as intent reads the intent it writes.
FUZZ_ALWAYS = ("file_rows", "terminal_replies", "update_release", "warehouse_rows")
# What every target reads: the fuzz workspace (its manifest, lock and any file
# not one target's own), the root manifest the two crates inherit their
# package, dependency and lint settings from, cargo's config, the toolchain
# pins, the job in ci.yml and this plan.
FUZZ_SHARED_DIRS = ("fuzz/", ".cargo/")
FUZZ_SHARED_FILES = frozenset(
    {"Cargo.toml", "rust-toolchain.toml", "rust-toolchain", ".github/workflows/ci.yml", "scripts/ci-plan.py"}
)

WRITE_ACCESS = frozenset({"OWNER", "MEMBER", "COLLABORATOR"})
FULL_CI_LABEL = "full-ci"
NULL_SHA = "0" * 40


def is_docs_text(path: str) -> bool:
    if path in READ_BY_A_BUILD_JOB:
        return False
    return path in DOCS_TEXT_FILES or path.startswith(DOCS_TEXT_DIR)


def is_adapter(path: str) -> bool:
    return path.startswith(ADAPTERS_DIR)


def reaches_macos(path: str, text: bytes | None) -> bool:
    """Whether a changed file can make the macOS leg's result differ from Linux's.

    `text` is the file's content before and after the pull request, both as
    one, so code a pull request takes out counts as much as code it puts in;
    None when git can show neither, which counts as reaching macOS.
    """
    if is_docs_text(path):
        return False
    if path.startswith(MACOS_DIRS) or path in MACOS_FILES or path.rsplit("/", 1)[-1] in MACOS_NAMES:
        return True
    if text is None:
        return True
    lowered = path.encode().lower(), text.lower()
    return any(word in part for word in MACOS_WORDS for part in lowered)


def macos_plan(event: str, changed: list[str] | None, read: Callable[[str], bytes | None]) -> tuple[bool, str]:
    """Return skip-macos and the log line saying why (ADR-239).

    Only a pull request's macOS leg skips, and only on a diff that lists
    files, none of which reaches macOS. `read` gives a changed file's text.
    """
    if event != "pull_request":
        return False, "The macOS leg runs: only a pull request's leg may skip."
    if not changed:
        return False, "The macOS leg runs: this run has no diff to read."
    for path in changed:
        if reaches_macos(path, read(path)):
            return False, f"The macOS leg runs: {path} can build or test differently on macOS."
    return True, f"The macOS leg skips: none of the {len(changed)} changed files can build or test differently on macOS."


def reaches_frame_model(path: str) -> bool:
    """Whether a changed file is one the frame model job reads."""
    return path.startswith(FRAME_MODEL_DIRS) or path in FRAME_MODEL_FILES


def frame_model_plan(event: str, changed: list[str] | None) -> tuple[bool, str]:
    """Return skip-frame-model and the log line saying why (ADR-026, amended 2026-12-31).

    Only a pull request's frame model skips, and only on a diff that lists
    files, none of which is one of its inputs.
    """
    if event != "pull_request":
        return False, "The frame model runs: only a pull request's may skip."
    if not changed:
        return False, "The frame model runs: this run has no diff to read."
    for path in changed:
        if reaches_frame_model(path):
            return False, f"The frame model runs: {path} is one of its inputs."
    return True, f"The frame model skips: none of the {len(changed)} changed files is one of its inputs."


def fuzz_reach(path: str) -> frozenset[str] | None:
    """The fuzz targets a changed file reaches; None when it reaches every one."""
    own = re.fullmatch(r"fuzz/(?:fuzz_targets/([^/]+)\.rs|corpus/([^/]+)/.+)", path)
    if own:
        target = own[1] or own[2]
        # A target the plan does not know, new or renamed, runs them all.
        return frozenset({target}) if target in FUZZ_TARGETS else None
    if path in FUZZ_SHARED_FILES or path.startswith(FUZZ_SHARED_DIRS):
        return None
    return frozenset(
        target
        for target, inputs in FUZZ_TARGETS.items()
        if any(path == read or (read.endswith("/") and path.startswith(read)) for read in inputs)
    )


def fuzz_plan(event: str, changed: list[str] | None) -> tuple[list[str], str]:
    """Return the fuzz targets to run, sorted, and the log line saying why.

    A pull request runs the security readers in FUZZ_ALWAYS and every target
    a changed file reaches; a push, the daily run and a run by hand run every
    target, as does a pull request whose files cannot be listed.
    """
    everything = sorted(FUZZ_TARGETS)
    if event != "pull_request":
        return everything, f"Fuzz runs all {len(everything)} targets: a push, the daily run and a run by hand fuzz every one."
    if not changed:
        return everything, f"Fuzz runs all {len(everything)} targets: this run has no diff to read."
    chosen = set(FUZZ_ALWAYS)
    reached: dict[str, list[str]] = {}
    for path in changed:
        reach = fuzz_reach(path)
        if reach is None:
            return everything, f"Fuzz runs all {len(everything)} targets: every one reads {path}."
        new = sorted(reach - chosen)
        if new:
            reached[path] = new
            chosen.update(new)
    line = f"Fuzz runs {_listed(sorted(FUZZ_ALWAYS))} on every pull request"
    for path, targets in reached.items():
        line += f", {_listed(targets)} for {path}"
    skipped = len(everything) - len(chosen)
    line += f"; {skipped} targets skip." if skipped else "; no target skips."
    return sorted(chosen), line


def _listed(names: list[str]) -> str:
    return names[0] if len(names) == 1 else f"{', '.join(names[:-1])} and {names[-1]}"


def is_outside(event: str, repo: str, head_repo: str, association: str, labels: list[str]) -> bool:
    """A pull request that waits for the full-ci label before its full suite."""
    if event != "pull_request":
        return False
    if head_repo == repo or association in WRITE_ACCESS:
        return False
    return FULL_CI_LABEL not in labels


def plan(outside: bool, changed: list[str] | None) -> tuple[dict[str, bool], str]:
    """Return the outputs and the log line saying why.

    `changed` is None when the run cannot list its changed files.
    """
    if outside:
        return (
            {"outside": True, "skip-build": True, "skip-deep": True},
            "An outside pull request without the full-ci label: only policy and secrets run, "
            "and `checks passed` fails until a maintainer adds the label.",
        )
    if changed is None:
        return _everything("this run has no diff to read")
    if not changed:
        return _everything("the diff lists no file")
    code = [path for path in changed if not is_docs_text(path)]
    if not code:
        return (
            {"outside": False, "skip-build": True, "skip-deep": True},
            f"All {len(changed)} changed files are docs text: rust, differential, release-binary, no-network, tear, formal and frame-model skip.",
        )
    deep = [path for path in code if not is_adapter(path)]
    if not deep:
        return (
            {"outside": False, "skip-build": False, "skip-deep": True},
            f"All {len(changed)} changed files are docs text or add-ons: tear, formal and frame-model skip.",
        )
    return _everything(f"{deep[0]} is code or a file a check reads, so every job runs")


def _everything(reason: str) -> tuple[dict[str, bool], str]:
    return {"outside": False, "skip-build": False, "skip-deep": False}, f"Running every job: {reason}."


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True, timeout=60).stdout


def file_text(path: str) -> bytes | None:
    """A changed file's text in the merge commit and in main, its first
    parent, one after the other; None when git has it in neither."""
    found = []
    for rev in ("HEAD", "HEAD^1"):
        try:
            found.append(
                subprocess.run(["git", "show", f"{rev}:{path}"], check=True, capture_output=True, timeout=60).stdout
            )
        except (subprocess.SubprocessError, OSError):
            continue
    return b"\n".join(found) if found else None


def changed_files(event: str, before: str) -> list[str] | None:
    """The paths a pull request's merge or a push changes, or None."""
    try:
        if event == "pull_request":
            # A pull request's CI checks out GitHub's merge commit: its first
            # parent is main, so this is what the pull request adds to main.
            base = "HEAD^1"
        elif event == "push" and len(before) == 40 and before != NULL_SHA:
            git("fetch", "--no-tags", "--depth=1", "origin", before)
            base = before
        else:
            return None
        listed = git("diff", "--no-renames", "--name-only", "-z", base, "HEAD")
    except (subprocess.SubprocessError, OSError):
        return None
    return [path for path in listed.split("\0") if path]


def main() -> int:
    env = os.environ
    event = env.get("EVENT", "")
    try:
        labels = [str(label) for label in json.loads(env.get("LABELS") or "[]")]
    except (ValueError, TypeError):
        labels = []
    outside = is_outside(event, env.get("REPO", ""), env.get("HEAD_REPO", ""), env.get("AUTHOR_ASSOCIATION", ""), labels)
    changed = None if outside else changed_files(event, env.get("BEFORE", ""))
    outputs, line = plan(outside, changed)
    if outputs["skip-build"]:
        outputs["skip-macos"] = True
    else:
        outputs["skip-macos"], macos_line = macos_plan(event, changed, file_text)
        line = f"{line} {macos_line}"
    if outputs["skip-deep"]:
        outputs["skip-frame-model"] = True
    else:
        outputs["skip-frame-model"], frame_model_line = frame_model_plan(event, changed)
        line = f"{line} {frame_model_line}"
    targets, fuzz_line = fuzz_plan(event, changed)
    if not outputs["outside"]:
        line = f"{line} {fuzz_line}"
    print(line)
    if "GITHUB_OUTPUT" in env:
        with open(env["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            for name, value in outputs.items():
                out.write(f"{name}={'true' if value else 'false'}\n")
            out.write(f"fuzz-targets={' '.join(targets)}\n")
    if "GITHUB_STEP_SUMMARY" in env:
        with open(env["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as summary:
            summary.write(line + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
