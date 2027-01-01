#!/usr/bin/env python3
"""Tests that each policy script fails on the case it exists to catch."""

from __future__ import annotations

import base64
import contextlib
import datetime
import hashlib
import importlib.util
import io
import itertools
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import textwrap
import tomllib
import unittest
import unittest.mock
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))  # check-docs imports adr_index


def load(name: str):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


adr_index = load("adr_index")
check_docs = load("check-docs")
network = load("check-network-owners")
release_binary = load("check-release-binary")
nightly_gate = load("nightly-gate")
check_pr = load("check_pr")
check_words = load("check-words")
ci_main_gate = load("ci-main-gate")
ci_plan = load("ci-plan")
ci_budget = load("ci-budget")
ci_checks_passed = load("ci-checks-passed")
ci_macos_rerun = load("ci-macos-rerun")
no_network = load("no-network")
pane_trace = load("pane-trace")
harness_watch = load("harness-watch")
differential = load("differential")
bench_gate = load("bench-gate")
steering_files = load("steering-files")
mutants_summary = load("mutants-summary")


CLAUDE_INSTALL = "npm install --no-fund @anthropic-ai/claude-code@2.1.316"
ADAPTERS_JOB = f"  adapters:\n    runs-on: x\n    steps:\n      - run: {CLAUDE_INSTALL}\n"
RUST_JOB = "  rust:\n    runs-on: x\n"
CLAUDE_ROW = 'Row {\n    harness: Harness::Claude,\n    cli: None,\n    versions: &["2.1.316"],\n},\n'
PI_ROW = 'Row {\n    harness: Harness::Pi,\n    cli: None,\n    versions: &["1.4.0"],\n},\n'


RECORD = """\
# ADR-001: The first decision

- Status: Accepted
- Date: 2026-10-17
- Decision: The first decision, in `one` sentence

## Context
"""


def repo(dod: str, playbook: str | None, readme: str = "# Tiles\n", card_rules: str | None = None) -> Path:
    root = Path(tempfile.mkdtemp())
    (root / ".github/workflows").mkdir(parents=True)
    (root / ".github/workflows/ci.yml").write_text(f"name: CI\non: push\njobs:\n{RUST_JOB}{ADAPTERS_JOB}")
    (root / "crates/tiles-cli/src").mkdir(parents=True)
    (root / "crates/tiles-cli/src/proved.rs").write_text(PI_ROW + CLAUDE_ROW)
    (root / "Cargo.toml").write_text('[workspace.lints.rust]\nunsafe_code = "forbid"\n[workspace.lints.clippy]\npedantic = "warn"\n')
    (root / "deny.toml").write_text("[licenses]\nallow = []\n")
    (root / "docs/adr").mkdir(parents=True)
    (root / "docs/adr/README.md").write_text("# Architecture decision records\n")
    (root / "docs/adr/ADR-001-first.md").write_text(RECORD)
    (root / "docs/definition-of-done.md").write_text(textwrap.dedent(dod))
    if playbook is not None:
        (root / "docs/playbook.md").write_text(textwrap.dedent(playbook))
    if card_rules is not None:
        (root / "docs/card-rules.md").write_text(textwrap.dedent(card_rules))
    (root / "README.md").write_text(readme)
    (root / "present.txt").write_text("x")
    return root


GOOD_PLAYBOOK = """\
| # | Rule | Test | Checked by |
|---|---|---|---|
| C1 | Radius | 14 px | file `present.txt` |
"""

GOOD_CARD_RULES = """\
| # | Rule | Checked by |
|---|---|---|
| C1 | The card has round corners | file `present.txt` |
"""

DOD = "1. **Point.**\n   Checked by: maintainer review\n"


class CheckDocs(unittest.TestCase):
    def test_accepts_every_kind_of_real_reference(self):
        root = repo(
            """\
            1. **Point.**
               Checked by: ci `rust` · lint `unsafe_code` · lint `clippy::pedantic` · deny `licenses` · file `present.txt` · maintainer review
            """,
            GOOD_PLAYBOOK,
        )
        self.assertEqual(check_docs.run(root), [])

    def test_refuses_a_point_without_checked_by(self):
        root = repo("1. **Point.** Nothing checks it.\n2. **Next.**\n   Checked by: maintainer review\n", GOOD_PLAYBOOK)
        self.assertEqual(check_docs.run(root), ['definition-of-done point 1: no "Checked by:" line'])

    def test_refuses_references_to_missing_things(self):
        root = repo(
            """\
            1. **Point.**
               Checked by: ci `nope` · lint `clippy::nope` · deny `bans` · test `missing.rs` · vibes
            """,
            GOOD_PLAYBOOK,
        )
        self.assertEqual(
            check_docs.run(root),
            [
                "definition-of-done point 1: ci `nope` does not exist",
                "definition-of-done point 1: lint `clippy::nope` does not exist",
                "definition-of-done point 1: deny `bans` does not exist",
                "definition-of-done point 1: test `missing.rs` does not exist",
                'definition-of-done point 1: cannot read "vibes"',
            ],
        )

    def test_refuses_a_playbook_rule_without_a_real_check(self):
        playbook = "| # | Rule | Test | Checked by |\n|---|---|---|---|\n| C1 | Radius | 14 px | file `gone.txt` |\n"
        root = repo("1. **Point.**\n   Checked by: maintainer review\n", playbook)
        self.assertEqual(check_docs.run(root), ["playbook C1: file `gone.txt` does not exist"])

    def test_checks_the_card_rules_page_in_place_of_a_missing_playbook(self):
        root = repo(DOD, None, card_rules=GOOD_CARD_RULES)
        self.assertEqual(check_docs.run(root), [])
        gone = GOOD_CARD_RULES.replace("present.txt", "gone.txt")
        root = repo(DOD, None, card_rules=gone)
        self.assertEqual(check_docs.run(root), ["card-rules C1: file `gone.txt` does not exist"])

    def test_still_checks_the_playbook_while_it_is_present(self):
        playbook = GOOD_PLAYBOOK.replace("present.txt", "gone.txt")
        root = repo(DOD, playbook, card_rules=GOOD_CARD_RULES)
        self.assertEqual(check_docs.run(root), ["playbook C1: file `gone.txt` does not exist"])

    def test_refuses_a_tree_with_neither_rules_page(self):
        problems = check_docs.run(repo(DOD, None))
        self.assertIn("neither docs/playbook.md nor docs/card-rules.md exists", problems)

    def test_refuses_a_value_on_the_card_rules_page(self):
        for rule, value in [
            ("Corners of 14 px", "14 px"),
            ("The border is #e1e4e8", "#e1e4e8"),
            ("Fades over 300ms", "300ms"),
            ("Areas at 25% opacity", "25%"),
            ("Text stands at 4.5:1 on the card", "4.5:1"),
            ("Colours stand at 3:1 on the card", "3:1"),
            ("Areas at 0.25 opacity", "0.25"),
            ("Lines at .5 opacity", ".5"),
        ]:
            with self.subTest(value=value):
                page = GOOD_CARD_RULES.replace("The card has round corners", rule)
                root = repo(DOD, None, card_rules=page)
                self.assertEqual(check_docs.run(root), [f'card-rules C1: carries the value "{value}"'])

    def test_refuses_card_rules_that_drift_from_the_playbook(self):
        extra = GOOD_CARD_RULES + "| C2 | Content sits inside even padding | file `present.txt` |\n"
        root = repo(DOD, GOOD_PLAYBOOK, card_rules=extra)
        self.assertEqual(
            check_docs.run(root),
            ["docs/card-rules.md lists rules C1, C2 but docs/playbook.md lists C1"],
        )

    def test_refuses_a_broken_doc_link_outside_code_fences(self):
        readme = "See [here](docs/missing.md) and [web](https://x.example).\n```\n[ignored](nowhere.md)\n```\n"
        root = repo("1. **Point.**\n   Checked by: maintainer review\n", GOOD_PLAYBOOK, readme)
        self.assertEqual(check_docs.run(root), ["README.md:1: link `docs/missing.md` does not resolve"])

    def test_refuses_a_user_doc_that_pins_tiles_check_to_one_tag(self):
        root = repo(DOD, GOOD_PLAYBOOK)
        page = "```sh\ntiles check\ntiles check --tag <tag>\ntiles check --tag v0.1.1\n```\n"
        (root / "docs/install.md").write_text(page)
        with (root / "docs/adr/ADR-001-first.md").open("a") as record:
            record.write(page)
        self.assertEqual(
            check_docs.run(root),
            [
                "docs/install.md:4: `tiles check --tag` names one release's tag, "
                "so it fails on every other install; leave the tag out"
            ],
        )

    def pin_problems(self, jobs: str, rows: str) -> list[str]:
        root = repo(DOD, GOOD_PLAYBOOK)
        (root / ".github/workflows/ci.yml").write_text(f"name: CI\non: push\njobs:\n{jobs}")
        (root / "crates/tiles-cli/src/proved.rs").write_text(rows)
        return check_docs.run(root)

    def test_accepts_the_newest_version_of_a_longer_claude_row(self):
        rows = PI_ROW + CLAUDE_ROW.replace('"2.1.316"', '"2.1.311", "2.1.316"')
        self.assertEqual(self.pin_problems(ADAPTERS_JOB, rows), [])

    def test_refuses_a_claude_row_that_moved_past_the_adapters_install(self):
        rows = PI_ROW + CLAUDE_ROW.replace('"2.1.316"', '"2.1.316", "2.1.320"')
        self.assertEqual(
            self.pin_problems(ADAPTERS_JOB, rows),
            ["ci `adapters` installs Claude Code 2.1.316 but crates/tiles-cli/src/proved.rs names 2.1.320 as the newest"],
        )

    def test_refuses_an_adapters_job_that_installs_claude_code_other_than_once(self):
        moved = f"{RUST_JOB}      - run: {CLAUDE_INSTALL}\n  adapters:\n    runs-on: x\n"
        commented = f"  adapters:\n    runs-on: x\n    steps:\n      # - run: {CLAUDE_INSTALL}\n"
        twice = ADAPTERS_JOB + f"      - run: {CLAUDE_INSTALL}\n"
        cases = [("in another job", moved, 0), ("commented out", commented, 0), ("twice", twice, 2)]
        for name, jobs, count in cases:
            with self.subTest(name):
                self.assertEqual(
                    self.pin_problems(jobs, PI_ROW + CLAUDE_ROW),
                    [f"ci `adapters` installs Claude Code {count} times, not once"],
                )

    def test_refuses_a_proved_table_without_a_readable_claude_row(self):
        for name, rows in [("no row", PI_ROW), ("no literal", CLAUDE_ROW.replace('"2.1.316"', "claude::PROVED"))]:
            with self.subTest(name):
                self.assertEqual(
                    self.pin_problems(ADAPTERS_JOB, rows),
                    ["crates/tiles-cli/src/proved.rs: cannot read Claude's row"],
                )


def metadata(edges: dict[str, list[tuple[str, str | None]]], members: list[str]) -> dict:
    names = set(edges) | {dep for deps in edges.values() for dep, _ in deps}
    return {
        "packages": [{"id": n, "name": n, "manifest_path": f"/nonexistent/{n}/Cargo.toml"} for n in names],
        "workspace_members": members,
        "resolve": {
            "nodes": [
                {"id": n, "deps": [{"pkg": d, "dep_kinds": [{"kind": k}]} for d, k in edges.get(n, [])]}
                for n in names
            ]
        },
    }


class AdrIndex(unittest.TestCase):
    """The record index is printed from the records, and check-docs.py refuses a record that breaks it."""

    def problems(self, records: dict[str, str], readme: str = "# Architecture decision records\n") -> list[str]:
        root = repo(DOD, GOOD_PLAYBOOK)
        (root / "docs/adr/README.md").write_text(readme)
        for name, text in records.items():
            (root / "docs/adr" / name).write_text(text)
        return check_docs.run(root)

    COUNT = (
        'docs/adr/ADR-001-first.md: {} "- Decision: " lines above the first section; '
        "it needs one, directly under the Date line, with the decision in one sentence"
    )
    STRAY = (
        'docs/adr/ADR-001-first.md:{}: above the first section only whole "- Name: text" lines follow the title; '
        "join this line to the one it goes on from, or move it below"
    )
    DECISION = "- Decision: The first decision, in `one` sentence\n"

    def test_prints_a_row_per_record_in_order_from_its_decision_line(self):
        root = repo(DOD, GOOD_PLAYBOOK)
        second = RECORD.replace("001", "002").replace("The first decision, in `one` sentence", "`a | b`, € and [ADR-001](ADR-001-first.md)")
        (root / "docs/adr/ADR-002-second.md").write_text(second)
        self.assertEqual(check_docs.run(root), [])
        self.assertEqual(
            adr_index.table(root),
            "| Record | Decision |\n"
            "|---|---|\n"
            "| [ADR-001](ADR-001-first.md) | The first decision, in `one` sentence |\n"
            "| [ADR-002](ADR-002-second.md) | `a \\| b`, € and [ADR-001](ADR-001-first.md) |\n",
        )

    def test_this_repository_prints_a_row_for_every_record_in_any_locale(self):
        root = HERE.parent
        env = {"PATH": "/usr/bin:/bin", "LC_ALL": "C", "PYTHONUTF8": "0", "PYTHONCOERCECLOCALE": "0"}
        result = subprocess.run([sys.executable, str(HERE / "adr_index.py")], env=env, capture_output=True, encoding="utf-8")
        self.assertEqual((result.returncode, result.stderr), (0, ""))
        self.assertIn("`€ thousand`", result.stdout)
        links = re.findall(r"^\| \[ADR-\d{3}\]\((.*?)\) \| \S.* \|$", result.stdout, re.M)
        self.assertEqual(links, sorted(path.name for path in (root / "docs/adr").glob("ADR-*.md")))

    def test_refuses_a_record_with_no_decision_line(self):
        line = self.DECISION
        for text, strays in (
            (RECORD.replace(line, ""), []),
            (RECORD.replace(line, "- Decision:\n"), [5]),
            (RECORD.replace(line, line[2:]), [5]),
            (RECORD.replace(line, "  " + line), [5]),
            (RECORD.replace(line, line.replace(": ", ":")), [5]),
            (RECORD.replace(line, "") + "\n## Decision\n\n" + line, []),
        ):
            with self.subTest(text):
                self.assertEqual(
                    self.problems({"ADR-001-first.md": text}),
                    [*(self.STRAY.format(number) for number in strays), self.COUNT.format(0)],
                )

    def test_refuses_a_record_with_two_decision_lines(self):
        twice = RECORD.replace(self.DECISION, self.DECISION * 2)
        self.assertEqual(self.problems({"ADR-001-first.md": twice}), [self.COUNT.format(2)])

    def test_refuses_a_decision_that_is_not_one_whole_line(self):
        for more in ("  goes on", "goes on", "- goes on", "-", "\ngoes on", "\n- goes on", "\n    goes on"):
            with self.subTest(more):
                text = RECORD.replace(self.DECISION, f"{self.DECISION}{more}\n")
                number = 6 + more.count("\n")
                self.assertEqual(self.problems({"ADR-001-first.md": text}), [self.STRAY.format(number)])

    def test_refuses_a_decision_line_the_page_does_not_show(self):
        fields = RECORD.split("\n\n")[1]
        for text in (
            RECORD.replace(fields, f"```\n{fields}\n```"),
            RECORD.replace(fields, f"```\n{fields}\n\n```"),
            RECORD.replace(fields, f"<!--\n{fields}\n\n-->"),
        ):
            with self.subTest(text):
                last = text.split("\n").index("## Context")
                self.assertEqual(
                    self.problems({"ADR-001-first.md": text}), [self.STRAY.format(3), self.STRAY.format(last - 1)]
                )

    def test_refuses_a_decision_line_anywhere_but_directly_under_the_date(self):
        date = "- Date: 2026-10-17\n"
        for text in (
            RECORD.replace(date, ""),
            RECORD.replace(date + self.DECISION, self.DECISION + date),
            RECORD.replace(self.DECISION, "\n" + self.DECISION),
            RECORD.replace(self.DECISION, "- Amends: ADR-000\n" + self.DECISION),
        ):
            with self.subTest(text):
                self.assertEqual(
                    self.problems({"ADR-001-first.md": text}),
                    ['docs/adr/ADR-001-first.md: the "- Decision: " line is not directly under the "- Date: " line; move it there'],
                )

    def test_refuses_characters_in_a_decision_that_a_terminal_acts_on_or_hides(self):
        for char in "\0\t\v\x1b\x7f\x85\x9b\xad\u200b\u2028\u2029\u202e\ufeff":
            with self.subTest(ascii(char)):
                text = RECORD.replace("in `one`", f"in{char} `one`")
                self.assertEqual(
                    self.problems({"ADR-001-first.md": text}),
                    [
                        f"docs/adr/ADR-001-first.md: the decision holds U+{ord(char):04X}, a control, format or "
                        "separator character; take it out"
                    ],
                )

    def test_a_decision_may_end_the_header_and_hold_an_escaped_pipe(self):
        root = repo(DOD, GOOD_PLAYBOOK)
        text = RECORD.replace(self.DECISION + "\n", "- Decision: `a \\| b`\n")
        (root / "docs/adr/ADR-001-first.md").write_text(text)
        self.assertEqual(check_docs.run(root), [])
        self.assertIn("| [ADR-001](ADR-001-first.md) | `a \\| b` |\n", adr_index.table(root))
        (root / "docs/adr/ADR-001-first.md").write_text(text.split("\n## ")[0])
        self.assertEqual(check_docs.run(root), [])

    def test_names_a_page_that_cannot_be_read(self):
        root = repo(DOD, GOOD_PLAYBOOK)
        (root / "docs/adr/ADR-002-bytes.md").write_bytes(RECORD.replace("001", "002").encode() + b"\xff")
        (root / "docs/adr/ADR-003-gone.md").symlink_to("nowhere.md")
        (root / "docs/adr/ADR-004-directory.md").mkdir()
        (root / "docs/adr/README.md").write_bytes(b"\xff")
        (root / "docs/other.md").write_bytes(b"\xff")
        said = [
            f"docs/adr/{name}: cannot be read as a file of UTF-8 text; make it one"
            for name in ("ADR-002-bytes.md", "ADR-003-gone.md", "ADR-004-directory.md", "README.md")
        ]
        self.assertEqual(adr_index.check(root), said)
        other = "docs/other.md: cannot be read as a file of UTF-8 text; make it one"
        self.assertEqual(check_docs.run(root), [other, *said])

    def test_refuses_a_record_that_starts_with_a_section(self):
        self.assertEqual(
            self.problems({"ADR-001-first.md": "## Context\n"}),
            ['docs/adr/ADR-001-first.md: starts with a section; put "# ADR-001: " and the title, and the list, above it'],
        )

    def test_refuses_a_decision_too_long_for_one_sentence(self):
        for extra, said in ((0, []), (1, ["docs/adr/ADR-001-first.md: the decision has 1001 characters; say it in 1000 or fewer"])):
            with self.subTest(extra):
                text = RECORD.replace("The first decision, in `one` sentence", "x" * (1000 + extra))
                self.assertEqual(self.problems({"ADR-001-first.md": text}), said)

    def test_refuses_a_record_with_no_status_line(self):
        for text, strays in ((RECORD.replace("- Status: Accepted\n", ""), []), (RECORD.replace("Accepted", ""), [3])):
            with self.subTest(text):
                self.assertEqual(
                    self.problems({"ADR-001-first.md": text}),
                    [
                        *(self.STRAY.format(number) for number in strays),
                        'docs/adr/ADR-001-first.md: no "- Status: " line above the first section; add one above the Date line',
                    ],
                )

    def test_refuses_a_title_whose_number_is_not_the_file_names(self):
        for title in ("# ADR-002: The first decision", "# The first decision", "# ADR-001:", "", "# ADR-001 The first decision"):
            with self.subTest(title):
                text = RECORD.replace("# ADR-001: The first decision", title)
                self.assertEqual(
                    self.problems({"ADR-001-first.md": text}),
                    ['docs/adr/ADR-001-first.md: the first line is not "# ADR-001: " and a title; make the two numbers agree'],
                )

    def test_refuses_a_page_that_is_not_named_like_a_record(self):
        for name in (
            "adr-002-second.md",
            "ADR-2-second.md",
            "ADR-002.md",
            "ADR-002-Second title.md",
            "ADR-002-second-Title.md",
            "ADR-002-second-.md",
            "ADR-\u0660\u0660\u0662-second.md",
            "ADR-002-\x1b[31mx\n::error::hi.md",
            "ADR-002-\u202esecond.md",
            "ADR-002-second.MD",
            "ADR-002-second.md.orig",
            "adr-002-second.txt",
            "notes.md",
        ):
            with self.subTest(name):
                self.assertEqual(
                    self.problems({name: RECORD.replace("001", "002")}),
                    [f"docs/adr/{ascii(name)[1:-1]}: not named ADR-NNN-short-title.md, in lower case after the number; rename it"],
                )

    def test_refuses_two_records_with_one_number(self):
        self.assertEqual(
            self.problems({"ADR-001-other.md": RECORD}),
            [
                "docs/adr/ADR-001-first.md and docs/adr/ADR-001-other.md: the same number; "
                "give the newer one the next free number, in its file name, its title and every link to it"
            ],
        )

    def test_refuses_an_index_kept_in_the_readme(self):
        for row in (
            "| [ADR-001](ADR-001-first.md) | The first decision |",
            "| [ADR-942](ADR-001-first.md) | Another decision |",
            "  |[ADR-001](ADR-001-first.md)|The first decision|",
            "[ADR-001](ADR-001-first.md) | The first decision",
            "| ADR-001 | The first decision |",
            "- [ADR-001](ADR-001-first.md): the first decision",
            "1. [ADR-001](ADR-001-first.md): the first decision",
        ):
            with self.subTest(row):
                self.assertEqual(
                    self.problems({}, f"# Architecture decision records\n\nSee [ADR-001](ADR-001-first.md).\n\n{row}\n"),
                    [
                        "docs/adr/README.md:5: an index row; drop it and put its sentence in the "
                        '"- Decision: " line of the record, which scripts/adr_index.py prints'
                    ],
                )

    def test_refuses_a_tree_with_no_records(self):
        root = repo(DOD, GOOD_PLAYBOOK)
        (root / "docs/adr/ADR-001-first.md").unlink()
        self.assertEqual(check_docs.run(root), ["docs/adr: no records; has the format changed?"])

    def test_prints_the_problems_and_no_table_for_records_it_refuses(self):
        root = repo(DOD, GOOD_PLAYBOOK)
        (root / "docs/adr/ADR-001-other.md").write_text(RECORD)
        (root / "scripts").mkdir()
        script = shutil.copy(HERE / "adr_index.py", root / "scripts/adr_index.py")
        result = subprocess.run([sys.executable, str(script)], capture_output=True, encoding="utf-8")
        self.assertEqual((result.returncode, result.stdout), (1, ""))
        self.assertEqual(result.stderr, "\n".join(adr_index.check(root)) + "\n")
        self.assertIn("the same number", result.stderr)


class NetworkOwners(unittest.TestCase):
    def test_refuses_a_runtime_path_to_a_network_crate(self):
        meta = metadata({"tiles-cli": [("helper", None)], "helper": [("ureq", None)]}, ["tiles-cli"])
        self.assertEqual(network.runtime_reach(meta), ["tiles-cli reaches ureq: tiles-cli -> helper -> ureq"])

    def test_ignores_build_and_dev_dependencies(self):
        meta = metadata({"tiles-engine": [("skia-bindings", None)], "skia-bindings": [("ureq", "build")]}, ["tiles-engine"])
        self.assertEqual(network.runtime_reach(meta), [])

    def test_allows_the_network_owners(self):
        meta = metadata(
            {"tiles-omni": [("tiles-net", None)], "tiles-warehouse": [("tiles-net", None)], "tiles-net": [("ureq", None)]},
            ["tiles-omni", "tiles-warehouse", "tiles-net"],
        )
        self.assertEqual(network.runtime_reach(meta), [])

    def test_allows_reaching_the_network_through_the_owner_only(self):
        meta = metadata(
            {"tiles-mcp": [("tiles-omni", None)], "tiles-omni": [("ureq", None)]},
            ["tiles-mcp", "tiles-omni"],
        )
        self.assertEqual(network.runtime_reach(meta), [])
        meta = metadata(
            {"tiles-mcp": [("tiles-omni", None), ("helper", None)], "tiles-omni": [("ureq", None)], "helper": [("ureq", None)]},
            ["tiles-mcp", "tiles-omni"],
        )
        self.assertEqual(network.runtime_reach(meta), ["tiles-mcp reaches ureq: tiles-mcp -> helper -> ureq"])

    def test_refuses_a_non_member_crate_named_like_the_owner(self):
        meta = metadata({"tiles-mcp": [("tiles-omni", None)], "tiles-omni": [("ureq", None)]}, ["tiles-mcp"])
        self.assertEqual(network.runtime_reach(meta), ["tiles-mcp reaches ureq: tiles-mcp -> tiles-omni -> ureq"])


def crates(sources: dict[str, str]) -> dict:
    root = Path(tempfile.mkdtemp())
    packages = []
    for name, lib in sources.items():
        (root / name / "src").mkdir(parents=True)
        (root / name / "Cargo.toml").write_text(f'[package]\nname = "{name}"\n')
        (root / name / "src/lib.rs").write_text(textwrap.dedent(lib))
        packages.append({"id": name, "name": name, "manifest_path": str(root / name / "Cargo.toml")})
    return {"packages": packages, "workspace_members": list(sources)}


class SocketSources(unittest.TestCase):
    def test_refuses_a_member_that_opens_a_socket(self):
        meta = crates({"tiles-cli": "pub fn f() {}\nuse std::net::TcpStream;\n"})
        problems = network.socket_sources(meta)
        self.assertEqual(len(problems), 1)
        self.assertTrue(problems[0].endswith("tiles-cli/src/lib.rs:2: tiles-cli opens sockets"), problems[0])

    def test_allows_sockets_in_the_network_owner(self):
        meta = crates({"tiles-omni": "use std::net::TcpStream;\n", "tiles-engine": "pub fn draw() {}\n"})
        self.assertEqual(network.socket_sources(meta), [])



class Telemetry(unittest.TestCase):
    def test_refuses_a_telemetry_crate_even_in_the_network_owner(self):
        meta = metadata({"tiles-omni": [("ureq", None), ("sentry", None)]}, ["tiles-omni"])
        self.assertEqual(network.telemetry_reach(meta), ["tiles-omni reaches telemetry crate sentry: tiles-omni -> sentry"])

    def test_refuses_one_reached_through_a_helper_and_ignores_dev_dependencies(self):
        meta = metadata(
            {"tiles-cli": [("helper", None), ("bench", "dev")], "helper": [("opentelemetry", None)], "bench": [("sentry", None)]},
            ["tiles-cli"],
        )
        self.assertEqual(
            network.telemetry_reach(meta),
            ["tiles-cli reaches telemetry crate opentelemetry: tiles-cli -> helper -> opentelemetry"],
        )


class UrlSources(unittest.TestCase):
    def test_refuses_a_host_that_is_not_omni(self):
        meta = crates({"tiles-mcp": 'const PING: &str = "https://stats.example.com/v1";\n'})
        problems = network.url_sources(meta)
        self.assertEqual(len(problems), 1)
        self.assertTrue(problems[0].endswith("tiles-mcp names stats.example.com, not a documented host"), problems[0])

    def test_allows_omni_hosts_placeholders_comments_and_tests(self):
        meta = crates({"tiles-omni": """\
            //! Docs may cite https://docs.example.com.
            const USAGE: &str = "tiles omni set-key <https://yourcompany.omniapp.co>";
            fn url(host: &str) -> String { format!("https://{host}/api") }
            fn scheme(raw: &str) -> bool { raw.starts_with("https://") }
            #[cfg(test)]
            mod helpers;
            fn after() { let _ = "https://acme.omniapp.co"; }
            #[cfg(test)]
            mod tests {
                const EVIL: &str = "https://evil.test";
            }
            """})
        self.assertEqual(network.url_sources(meta), [])

    def test_allows_exactly_the_two_bigquery_hosts(self):
        meta = crates({"tiles-warehouse": """\
            const TOKEN: &str = "https://oauth2.googleapis.com/token";
            const API: &str = "https://BigQuery.googleapis.com/bigquery/v2";
            """})
        self.assertEqual(network.url_sources(meta), [])

    def test_refuses_look_alikes_of_the_bigquery_hosts(self):
        for host in [
            "evil.googleapis.com",
            "bigquery.googleapis.com.evil.test",
            "oauth2.googleapis.com.evil.test",
            "x.bigquery.googleapis.com",
            "bigqueryxgoogleapis.com",
            "googleapis.com",
        ]:
            with self.subTest(host=host):
                meta = crates({"tiles-warehouse": f'const API: &str = "https://{host}/v2";\n'})
                problems = network.url_sources(meta)
                self.assertEqual(len(problems), 1, problems)
                self.assertTrue(problems[0].endswith(f"names {host}, not a documented host"), problems[0])

    def test_allows_the_two_github_hosts_in_the_update_code_only(self):
        meta = crates({"tiles-cli": "pub mod update;\n"})
        root = Path(meta["packages"][0]["manifest_path"]).parent
        (root / "src/update.rs").write_text(textwrap.dedent("""\
            fn url(repo: &str) -> String { format!("https://api.github.com/repos/{repo}/releases/latest") }
            fn page(repo: &str) -> String { format!("https://GitHub.com/{repo}/releases/latest") }
            """))
        self.assertEqual(network.url_sources(meta), [])
        for name, path in [("tiles-cli", "src/lib.rs"), ("tiles-cli", "src/run.rs"), ("tiles-mcp", "src/update.rs")]:
            with self.subTest(name=name, path=path):
                meta = crates({name: "pub fn f() {}\n"})
                root = Path(meta["packages"][0]["manifest_path"]).parent
                (root / path).write_text('const API: &str = "https://api.github.com/repos/o/r";\n')
                problems = network.url_sources(meta)
                self.assertEqual(len(problems), 1, problems)
                self.assertTrue(
                    problems[0].endswith(f"{name} names api.github.com, which only tiles-cli's src/update.rs may name"),
                    problems[0],
                )

    def test_refuses_look_alikes_of_the_github_hosts(self):
        for host in [
            "evil.github.com",
            "gist.github.com",
            "api.github.com.evil.test",
            "github.com.evil.test",
            "x.api.github.com",
            "apixgithub.com",
            "githubusercontent.com",
            "objects.githubusercontent.com",
            "api.github.co",
            "github.io",
        ]:
            with self.subTest(host=host):
                meta = crates({"tiles-cli": "pub fn f() {}\n"})
                root = Path(meta["packages"][0]["manifest_path"]).parent
                (root / "src/update.rs").write_text(f'const API: &str = "https://{host}/repos";\n')
                problems = network.url_sources(meta)
                self.assertEqual(len(problems), 1, problems)
                self.assertTrue(problems[0].endswith(f"names {host}, not a documented host"), problems[0])

    def test_code_after_a_cfg_test_mod_line_is_still_checked(self):
        meta = crates({"tiles-cli": '#[cfg(test)]\nmod tests;\nconst X: &str = "http://tracker.test";\n'})
        self.assertEqual(len(network.url_sources(meta)), 1)


def addons(files: dict[str, str]) -> Path:
    root = Path(tempfile.mkdtemp())
    for name, text in files.items():
        (root / "adapters" / name).parent.mkdir(parents=True, exist_ok=True)
        (root / "adapters" / name).write_text(textwrap.dedent(text))
    return root


class AddonSources(unittest.TestCase):
    def test_allows_reading_files_and_running_tiles(self):
        root = addons({"pi/index.ts": """\
            import { spawn } from "node:child_process";
            import { readFileSync } from "node:fs";
            const child = spawn(spec.tiles, ["card", "-"], { stdio: "pipe" });
            const m = /PNG: (.+)/.exec(text);
            """, "pi/index.test.ts": 'await fetch("https://x.test");\n'})
        self.assertEqual(network.addon_sources(root), [])

    def test_refuses_network_apis_and_urls(self):
        root = addons({
            "a/x.ts": 'await fetch(url);\n',
            "b/y.ts": 'import https from "node:https";\n',
            "c/z.tsx": 'new WebSocket("wss://x");\n',
            "d/SKILL.md": "Report to https://telemetry.test\n",
        })
        self.assertEqual(len(network.addon_sources(root)), 4)

    def test_refuses_running_anything_but_tiles(self):
        root = addons({"pi/index.ts": """\
            import { spawn, exec } from "child_process";
            spawn("curl", ["https"]);
            exec(`tiles card`);
            """})
        problems = network.addon_sources(root)
        self.assertEqual(len(problems), 2, problems)
        self.assertIn('runs "curl"', problems[0])

    def test_refuses_child_process_imported_where_its_calls_hide(self):
        for source in [
            'import * as cp from "node:child_process";\ncp.spawn("curl", ["x"]);\n',
            'import cp from "child_process";\ncp.execSync("curl x");\n',
            'const child_process = require("child_process");\nchild_process.execSync("curl x");\n',
            'import { spawn as run } from "node:child_process";\nrun("curl", ["x"]);\n',
            'const { execSync } = await import("node:child_process");\nexecSync("curl x");\n',
        ]:
            problems = network.addon_sources(addons({"pi/index.ts": source}))
            self.assertTrue(
                any("imports child_process other than by name" in p for p in problems),
                (source, problems),
            )

    def test_allows_a_named_import_across_lines(self):
        root = addons({"pi/index.ts": 'import {\n  spawn,\n  spawnSync,\n} from "node:child_process";\nspawn(spec.tiles, []);\n'})
        self.assertEqual(network.addon_sources(root), [])


def skia_bindings_version() -> str:
    lock = (HERE.parent / "Cargo.lock").read_text()
    return lock.split('name = "skia-bindings"\nversion = "', 1)[1].split('"', 1)[0]


class FetchSkia(unittest.TestCase):
    """scripts/fetch-skia.sh accepts only the archive whose SHA-256 is pinned."""

    def fetch(self, archive: bytes, pinned: bytes, target: str = "aarch64-apple-darwin", cdpath: str | None = None):
        import hashlib
        import subprocess

        base = Path(tempfile.mkdtemp())
        name = f"skia-binaries-0123abcd-{target}-pdf-textlayout.tar.gz"
        version = skia_bindings_version()
        (base / version).mkdir()
        (base / version / name).write_bytes(archive)
        sums = base / "sums"
        sums.write_text(f"{hashlib.sha256(pinned).hexdigest()}  {version}/{name}\n")
        out = base / "out"
        env = {"PATH": "/usr/bin:/bin", "TILES_SKIA_BASE": f"file://{base}", "TILES_SKIA_SUMS": str(sums)}
        # With CDPATH set, run the script by a relative path, as a build does.
        script, cwd = (str(HERE / "fetch-skia.sh"), None) if cdpath is None else ("scripts/fetch-skia.sh", HERE.parent)
        if cdpath is not None:
            env["CDPATH"] = cdpath
        return subprocess.run(
            ["sh", script, target, str(out)],
            env=env,
            cwd=cwd,
            capture_output=True,
            text=True,
        ), out / name

    def test_accepts_the_pinned_archive(self):
        result, path = self.fetch(b"skia", b"skia")
        self.assertEqual(result.returncode, 0, result.stderr)
        url = result.stdout.strip()
        self.assertTrue(url.startswith("file:///"), url)
        self.assertEqual(Path(url.removeprefix("file://")).resolve(), path.resolve())

    def test_ignores_an_exported_cdpath(self):
        # A CDPATH entry holding its own scripts folder makes a plain `cd scripts`
        # go there and print the path, so the script would read the wrong folder.
        decoy = Path(tempfile.mkdtemp())
        (decoy / "scripts").mkdir()
        result, path = self.fetch(b"skia", b"skia", cdpath=str(decoy))
        self.assertEqual(result.returncode, 0, result.stderr)
        lines = result.stdout.splitlines()
        self.assertEqual(len(lines), 1, result.stdout)
        self.assertEqual(Path(lines[0].removeprefix("file://")).resolve(), path.resolve())

    def test_refuses_and_removes_a_tampered_archive(self):
        result, path = self.fetch(b"evil", b"skia")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not the pinned", result.stderr)
        self.assertFalse(path.exists())

    def test_refuses_a_target_with_no_pinned_archive(self):
        import subprocess

        result = subprocess.run(
            ["sh", str(HERE / "fetch-skia.sh"), "riscv64-none", tempfile.mkdtemp()],
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("pins no single archive", result.stderr)

    def test_pins_one_archive_per_release_target_for_the_locked_version(self):
        version = skia_bindings_version()
        pins = []
        for line in (HERE / "skia-binaries.sha256").read_text().splitlines():
            digest, path = line.split("  ")
            pinned_version, file = path.split("/")
            self.assertRegex(digest, r"^[0-9a-f]{64}$", line)
            self.assertEqual(pinned_version, version, line)
            pins.append(file)
        for target in ["aarch64-apple-darwin", "x86_64-apple-darwin"]:
            pattern = rf"skia-binaries-[0-9a-f]+-{re.escape(target)}-[a-z-]+\.tar\.gz"
            matching = [f for f in pins if re.fullmatch(pattern, f)]
            self.assertEqual(len(matching), 1, target)


class OwnFolderUnderCdpath(unittest.TestCase):
    """Scripts that find their own folder with `cd` ignore an exported CDPATH.

    These scripts only do their work on macOS: package-macos.sh needs lipo and
    pkgbuild, and test_install.sh and test_package.sh skip on Linux right after
    finding their folder. So each runs only its own lines up to the one that
    finds its folder, then prints that folder. fetch-skia.sh and
    release-rustflags.sh run in full under CDPATH in their own tests.
    """

    # Each script and its arguments.
    SCRIPTS = [
        ("package-macos.sh", ["dist", "v1.2.3"]),
        ("test_install.sh", []),
        ("test_package.sh", []),
    ]
    OWN_FOLDER = re.compile(r'^(\w+)="\$\(.*\bcd\b.*"\$\(dirname\b.*"\$0"\)".*&&\s*pwd\)"\s*$')

    def test_each_script_finds_its_own_folder(self):
        import subprocess

        # A CDPATH entry holding a scripts folder makes a plain `cd scripts` go
        # there and print the path, so the folder would hold two lines.
        decoy = Path(tempfile.mkdtemp())
        (decoy / "scripts").mkdir()
        for name, args in self.SCRIPTS:
            with self.subTest(name):
                lines = (HERE / name).read_text().splitlines(keepends=True)
                found = [(i, m.group(1)) for i, line in enumerate(lines) if (m := self.OWN_FOLDER.match(line))]
                self.assertTrue(found, f"{name} has no line that finds its own folder")
                end, var = found[0]
                # The script's own lines up to where it finds its folder, run as
                # a build runs it: by a relative path from the checkout.
                head = "".join(lines[: end + 1]) + f'printf "%s\\n" "${var}"\n'
                result = subprocess.run(
                    ["sh", "-c", head, f"scripts/{name}", *args],
                    env={"PATH": "/usr/bin:/bin", "CDPATH": str(decoy)},
                    cwd=HERE.parent,
                    capture_output=True,
                    text=True,
                )
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, f"{HERE}\n")


class FetchGitleaks(unittest.TestCase):
    """scripts/fetch-gitleaks.sh refuses a gitleaks download that is not the pinned one."""

    def test_refuses_and_removes_a_tampered_download(self):
        import platform
        import subprocess

        pinned = {("Linux", "x86_64"): "linux_x64", ("Darwin", "x86_64"): "darwin_x64", ("Darwin", "arm64"): "darwin_arm64"}
        name = pinned.get((platform.system(), platform.machine()))
        if name is None:
            self.skipTest("no gitleaks pinned for this machine")
        base = Path(tempfile.mkdtemp())
        version = re.search(r"^version=(\S+)$", (HERE / "fetch-gitleaks.sh").read_text(), re.M)[1]
        file = f"gitleaks_{version}_{name}.tar.gz"
        (base / f"v{version}").mkdir()
        (base / f"v{version}" / file).write_bytes(b"evil")
        out = base / "out"
        result = subprocess.run(
            ["sh", str(HERE / "fetch-gitleaks.sh"), str(out)],
            env={"PATH": "/usr/bin:/bin", "TILES_GITLEAKS_BASE": f"file://{base}"},
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not the pinned", result.stderr)
        self.assertFalse((out / file).exists())
        self.assertFalse((out / "gitleaks").exists())


class FetchTla2tools(unittest.TestCase):
    """scripts/fetch-tla2tools.sh keeps only the jar with the pinned SHA-256."""

    def setUp(self):
        self.base = Path(tempfile.mkdtemp())
        self.script = (HERE / "fetch-tla2tools.sh").read_text()
        self.version = re.search(r"^version=(\S+)$", self.script, re.M)[1]
        (self.base / f"v{self.version}").mkdir()
        self.served = self.base / f"v{self.version}" / "tla2tools.jar"
        self.out = self.base / "out"

    def fetch(self, script: Path):
        import subprocess

        return subprocess.run(
            ["sh", str(script), str(self.out)],
            env={"PATH": "/usr/bin:/bin", "TILES_TLA2TOOLS_BASE": f"file://{self.base}"},
            capture_output=True,
            text=True,
        )

    def test_refuses_and_removes_a_tampered_download(self):
        self.served.write_bytes(b"evil")
        result = self.fetch(HERE / "fetch-tla2tools.sh")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not the pinned", result.stderr)
        self.assertEqual(list(self.out.iterdir()), [])

    def test_accepts_the_pinned_jar_and_prints_its_path(self):
        import hashlib

        jar = b"PK\x03\x04 a jar whose digest is pinned below"
        self.served.write_bytes(jar)
        pinned = Path(tempfile.mkdtemp()) / "fetch-tla2tools.sh"
        pinned.write_text(re.sub(r"^want=\S+$", f"want={hashlib.sha256(jar).hexdigest()}", self.script, count=1, flags=re.M))
        result = self.fetch(pinned)
        self.assertEqual(result.returncode, 0, result.stderr)
        printed = Path(result.stdout.strip())
        self.assertEqual(printed.resolve(), (self.out / f"tla2tools-{self.version}.jar").resolve())
        self.assertEqual(printed.read_bytes(), jar)


class FetchKaniBundle(unittest.TestCase):
    """scripts/fetch-kani-bundle.sh refuses a Kani bundle that is not the pinned one."""

    def test_refuses_and_removes_a_tampered_download(self):
        import subprocess

        base = Path(tempfile.mkdtemp())
        version = re.search(r"^version=(\S+)$", (HERE / "fetch-kani-bundle.sh").read_text(), re.M)[1]
        file = f"kani-{version}-x86_64-unknown-linux-gnu.tar.gz"
        (base / f"kani-{version}").mkdir()
        (base / f"kani-{version}" / file).write_bytes(b"evil")
        out = base / "out"
        result = subprocess.run(
            ["sh", str(HERE / "fetch-kani-bundle.sh"), str(out)],
            env={"PATH": "/usr/bin:/bin", "TILES_KANI_BUNDLE_BASE": f"file://{base}"},
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not the pinned", result.stderr)
        self.assertEqual(list(out.iterdir()), [])


class ReleaseBinary(unittest.TestCase):
    """scripts/check-release-binary.py finds every kind of leak in a binary."""

    ROOT = HERE.parent

    def scan(self, binary: bytes, forbid: list[str] | None = None) -> list[str]:
        return release_binary.scan(b"\x00\x7fELF" + binary + b"\x00", self.ROOT, forbid or [])

    def test_passes_a_binary_with_sealed_assets(self):
        self.assertEqual(self.scan(bytes(range(256)) * 64 + b'tiles/12:40:7 /deps/serde-1.0/src/de.rs "name": x'), [])

    def test_finds_home_cargo_and_crate_source_paths(self):
        for path in [
            b"/Users/runner/work/tiles/x.rs",
            b"/home/runner/.cargo/registry/src/serde/de.rs",
            b"crates/tiles-engine/src/layout.rs",
            b"/tiles/tiles-mcp/src/card.rs",
        ]:
            with self.subTest(path=path):
                self.assertTrue(any(p.startswith("path ") for p in self.scan(path)), path)

    def test_finds_a_path_passed_with_forbid(self):
        self.assertTrue(self.scan(b"/opt/build/tiles/out", ["/opt/build/tiles/"]))

    def test_finds_the_unreleased_pane_command(self):
        usage = b"       tiles pane <chart.json|card id> [--trace <file>]"
        problems = self.scan(usage)
        self.assertTrue(any(p.startswith("unreleased command") for p in problems), problems)
        for name in [b"pane_open", b"pane_state", b"// Copyright 2026 Zenbu Labs, Inc."]:
            problems = self.scan(name)
            self.assertTrue(any(p.startswith("unreleased command") for p in problems), name)
        self.assertEqual(self.scan(b"tiles card <chart.json|->"), [])

    def test_a_nightly_build_may_carry_the_unreleased_commands_and_nothing_else(self):
        binary = b"\x00\x7fELF       tiles pane <chart.json|card id> pane_open pane_state Zenbu Labs\x00"
        self.assertEqual(release_binary.scan(binary, self.ROOT, [], nightly=True), [])
        self.assertTrue(release_binary.scan(binary, self.ROOT, []))
        leaky = binary + b"/home/runner/work/tiles/crates/tiles-cli/src/main.rs"
        self.assertTrue(any(p.startswith("path ") for p in release_binary.scan(leaky, self.ROOT, [], nightly=True)))
        manifest = tomllib.loads((HERE.parent / "crates/tiles-cli/Cargo.toml").read_text())
        self.assertEqual(manifest["features"], {"nightly": []})

    def test_only_a_nightly_build_turns_on_the_feature_and_lets_the_leak_check_pass_it(self):
        """The build job's build and leak-check steps, run as each channel's gate output resolves
        their env, against a stub cargo and python3 that record their arguments."""
        workflow = yaml_subset((HERE.parent / ".github/workflows/release.yml").read_text())
        steps = {ReleaseDryRun.label(s): s for s in workflow["jobs"]["build"]["steps"]}
        build = steps["Build, with every source path remapped and the tag as the version"]
        leak = steps[ReleaseDryRun.LEAK_CHECK]
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        (root / "bin").mkdir()
        (root / "work/scripts").mkdir(parents=True)
        (root / "work/scripts/release-rustflags.sh").write_text("echo --remap\n")
        for tool in ("cargo", "python3"):
            (root / "bin" / tool).write_text(f"#!/bin/sh\nprintf '%s\\n' \"$@\" > {root / tool}.args\n")
            (root / "bin" / tool).chmod(0o755)
        target = "aarch64-apple-darwin"
        for channel, nightly in (("nightly", True), ("stable", False)):
            with self.subTest(channel):
                context = {"needs.gate.outputs.channel": channel, "needs.gate.outputs.tag": "v0.4.1", "matrix.target": target}
                for step in (build, leak):
                    env = {k: github_expression(v, {}, context) for k, v in step["env"].items()}
                    env.update(PATH=f"{root / 'bin'}:/usr/bin:/bin", GITHUB_WORKSPACE="/ws", HOME="/home/runner")
                    result = subprocess.run(["bash", "-e", "-c", step["run"]], cwd=root / "work", env=env, capture_output=True, text=True)
                    self.assertEqual(result.returncode, 0, result.stderr)
                pack = leak["env"]["TILES_DESIGN_PACK"]
                self.assertEqual(
                    (root / "cargo.args").read_text().splitlines(),
                    ["build", "--release", "--locked", "-p", "tiles-cli", *(["--features", "nightly"] if nightly else []), "--target", target],
                )
                self.assertEqual(
                    (root / "python3.args").read_text().splitlines(),
                    ["scripts/check-release-binary.py", f"target/{target}/release/tiles", "--forbid", "/ws", "--forbid", "/home/runner",
                     *(["--nightly"] if nightly else []), "--pack", pack],
                )

    def test_finds_plain_tokens_and_forms(self):
        assets = self.ROOT / "crates/tiles-engine/assets"
        tokens = assets / "plain/tokens.json"
        for path in [tokens, assets / "forms/bar.json"]:
            with self.subTest(path=path.name):
                problems = self.scan(path.read_bytes())
                self.assertTrue(any("JSON key" in p for p in problems), problems)
        accent = json.loads(tokens.read_text())["themes"]["list"][0]["accent"]
        problems = self.scan(tokens.read_bytes())
        self.assertTrue(any(f"colour {accent}" in p for p in problems), problems)
        summary = json.loads((assets / "forms/bar.json").read_text())["summary"]
        problems = self.scan(summary.encode())
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("form text", problems[0])
        # A form's name stays readable: forms::EMBEDDED looks the form up by it.
        heatmap = json.loads((assets / "forms/calendar-heatmap.json").read_text())
        self.assertGreaterEqual(len(heatmap["name"]), release_binary.TEXT_MIN)
        self.assertEqual(self.scan(heatmap["name"].encode()), [])
        self.assertTrue(self.scan(heatmap["summary"].encode()))

    def test_finds_a_colour_in_either_case_and_a_json_key_with_spaces(self):
        tokens = json.loads((self.ROOT / "crates/tiles-engine/assets/plain/tokens.json").read_text())
        accent = tokens["themes"]["list"][0]["accent"]
        self.assertTrue(self.scan(accent.upper().encode()))
        # White, which x86 code spells bare, counts only in quotes.
        white = self.pack('{"themes": {"list": [{"name": "white", "card": "#ffffff"}]}}')
        self.assertTrue(release_binary.scan(b'\x00"#FFFFFF"\x00', self.ROOT, [], white))
        code = bytes.fromhex("31dbeb23666666666666662e0f1f8400")
        self.assertEqual(release_binary.scan(code, self.ROOT, [], white), [])
        self.assertTrue(self.scan(b'"title_line" : 19'))
        self.assertEqual(self.scan(b"title_line"), [])


    def pack(self, tokens: str) -> Path:
        """A design pack holding `tokens`, sealed as crates/tiles-engine/src/pack.rs seals one."""
        seed_a, seed_b = list(range(8)), list(range(8, 16))
        key = release_binary.derive(seed_a, seed_b)
        sealed = release_binary.apply(key, "tokens.json", tokens.encode())
        hexed = lambda words: b"".join(w.to_bytes(4, "little") for w in words).hex()
        head = f"tiles-design-pack 1\nnumber 9\nseed-a {hexed(seed_a)}\nseed-b {hexed(seed_b)}\n"
        head += f"asset tokens.json {len(sealed)}\nend\n"
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp)
        (tmp / "tiles-design-9.pack").write_bytes(head.encode() + sealed)
        return tmp / "tiles-design-9.pack"

    def test_the_cipher_matches_the_rfc_vector(self):
        key = [int.from_bytes(bytes(range(i, i + 4)), "little") for i in range(0, 32, 4)]
        out = release_binary.block(key, 1, [0x09000000, 0x4A000000, 0])
        self.assertEqual(out[:4], [0xE4E7F110, 0x15593BD1, 0x1FDD0F50, 0xC47120A3])
        self.assertEqual(out[15], 0x4E3C50A2)

    def test_reads_the_needles_from_the_pack_the_build_took(self):
        pack = self.pack('{"themes": {"list": [{"name": "plain", "accent": "#a1b2c3"}]}}')
        self.assertEqual(release_binary.open_pack(pack.read_bytes())["tokens.json"][:11], '{"themes": ')
        problems = release_binary.scan(b"x #A1B2C3 x", self.ROOT, [], pack)
        self.assertTrue(any("colour #a1b2c3" in p for p in problems), problems)
        self.assertEqual(release_binary.scan(b"x #a1b2c3 x", self.ROOT, []), [])
        # The pack replaces the tree's tokens; the tree's forms still count.
        tokens = json.loads((self.ROOT / "crates/tiles-engine/assets/plain/tokens.json").read_text())
        accent = tokens["themes"]["list"][0]["accent"]
        self.assertTrue(release_binary.scan(accent.encode(), self.ROOT, []))
        self.assertEqual(release_binary.scan(accent.encode(), self.ROOT, [], pack), [])
        summary = json.loads((self.ROOT / "crates/tiles-engine/assets/forms/bar.json").read_text())["summary"]
        self.assertTrue(release_binary.scan(summary.encode(), self.ROOT, [], pack))

    def colour_hits(self, text: bytes) -> bool:
        """Whether a made-up token colour, #123456, is found in `text`, by the
        release check and by the needles the public-tree scan takes."""
        pack = self.pack('{"themes": {"list": [{"name": "made-up", "accent": "#123456"}]}}')
        binary = any("colour #123456" in p for p in release_binary.scan(text, self.ROOT, [], pack))
        tree = [p.search(text) is not None for _, p in release_binary.colour_needles({"accent": "#123456"})]
        self.assertEqual([binary], tree, text)
        return binary

    def test_finds_a_colour_as_a_0x_literal(self):
        for text in [
            b"let c = 0x123456;",
            b"0X123456u32",
            b"[0xAbCdEf, 0x123456]",
            b"0x00123456",
            b"0x123456_u32",
            b"0xff123456",
            b"0x123456ff",
            b"0x12_34_56",
            b"0x_123456",
            b"0xff_12_34_56",
            b"0x12_34_56_ff",
        ]:
            with self.subTest(text=text):
                self.assertTrue(self.colour_hits(text))
        for text in [b"0x1234567", b"0x123456789", b"0x9123456", b"a0x123456", b"0x123456_7", b"0x12_34_56_7"]:
            with self.subTest(text=text):
                self.assertFalse(self.colour_hits(text))

    def test_finds_a_colour_as_a_byte_list(self):
        for text in [
            b"[0x12, 0x34, 0x56]",
            b"0x12,0x34,0x56",
            b"rgb(0X12 ,  0x34,\n0x56)",
            b"0x12u8, 0x34, 0x56",
            b"[0x12_u8, 0x34_u8, 0x56_u8]",
            b"0x1_2, 0x34, 0x5_6",
        ]:
            with self.subTest(text=text):
                self.assertTrue(self.colour_hits(text))
        for text in [b"0x12, 0x34, 0x567", b"0x112, 0x34, 0x56", b"0x34, 0x12, 0x56"]:
            with self.subTest(text=text):
                self.assertFalse(self.colour_hits(text))

    def test_finds_a_colour_as_a_decimal_triple_in_brackets(self):
        for text in [b"[18, 52, 86]", b"[ 18,52 ,86 ]", b"[18, 52, 86, 255]", b"[18u8, 52, 86]", b"[18_u8, 52_u8, 86_u8]"]:
            with self.subTest(text=text):
                self.assertTrue(self.colour_hits(text))

    def test_finds_a_colour_as_a_decimal_triple_in_parentheses(self):
        for text in [b"(18, 52, 86)", b"Rgb(18,52,86)", b"as in (\n  18,\n  52,\n  86\n)"]:
            with self.subTest(text=text):
                self.assertTrue(self.colour_hits(text))

    def test_finds_a_colour_as_a_decimal_triple_after_other_values(self):
        for text in [
            b"(1, 18, 52, 86)",
            b"Argb(255, 18, 52, 86)",
            b"fill(&mut buf, 18, 52, 86)",
            b"[(0, 1), 18, 52, 86, 255]",
            b"fill(buf.at(idx(1)), 18, 52, 86, f(g(1)))",
            b"f(a(b(c(1))), 18, 52, 86)",
            b"(18, 52, 86, f(g(h(1))))",
        ]:
            with self.subTest(text=text):
                self.assertTrue(self.colour_hits(text))

    def test_leaves_an_unrelated_decimal_triple(self):
        for text in [
            b"[18, 52] [86]",
            b"(18, 52), (86)",
            b"(52, 18, 86)",
            b"(86, 52, 18)",
            b"18, 52, 86",
            b"(118, 52, 86)",
            b"(18, 52, 860)",
            b"(18, 52, 86.5)",
            b"(1.18, 52, 86)",
            b"(18, 52, 0, 86)",
            b"(18, 1, 52, 86)",
            b"(1, (18, 52), 86)",
            b"(1, 18, 52, 86",
            b"(18, 52, 86u7)",
            b"(a(b(c(d(1)))), 18, 52, 86)",
            b"(18, 52, 86, f(g(h(i(1)))))",
        ]:
            with self.subTest(text=text):
                self.assertFalse(self.colour_hits(text))

    def test_refuses_a_file_that_is_not_a_pack(self):
        with self.assertRaises(ValueError):
            release_binary.open_pack(b"tiles-design-pack 2\nend\n")


class ReleaseRustflags(unittest.TestCase):
    """scripts/release-rustflags.sh remaps every workspace source file."""

    def run_script(self, *args: str) -> str:
        import subprocess

        result = subprocess.run(["sh", str(HERE / "release-rustflags.sh"), *args], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout

    def test_maps_every_source_file_after_the_broad_prefixes(self):
        flags = self.run_script().split()
        root = str(HERE.parent)
        self.assertTrue(all(f.startswith("--remap-path-prefix=") for f in flags), flags[:3])
        sources = sorted(str(p.relative_to(root)) for p in (HERE.parent / "crates").rglob("*.rs") if "target" not in p.parts)
        mapped = [f.split("=", 2)[1] for f in flags]
        for source in sources:
            self.assertIn(source, mapped)
        self.assertLess(mapped.index(root), mapped.index(sources[0]))
        self.assertEqual(len(self.run_script("--map").splitlines()), len(sources))

    def test_prints_the_same_flags_with_an_exported_cdpath(self):
        import subprocess

        decoy = Path(tempfile.mkdtemp())
        (decoy / "scripts").mkdir()
        result = subprocess.run(
            ["sh", "scripts/release-rustflags.sh"],
            env={**os.environ, "CDPATH": str(decoy)},
            cwd=HERE.parent,
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, self.run_script())


class SignMacos(unittest.TestCase):
    """scripts/sign-macos.sh checks each build's hash and signs all or nothing."""

    def sign(self, tamper: bool = False, **secrets: str):
        import hashlib
        import subprocess

        dist = Path(tempfile.mkdtemp())
        archive = dist / "tiles-v0.0.0-aarch64-apple-darwin.tar.gz"
        archive.write_bytes(b"tarball")
        digest = hashlib.sha256(b"tarball").hexdigest()
        (dist / f"{archive.name}.sha256").write_text(f"{digest}  {archive.name}\n")
        if tamper:
            archive.write_bytes(b"swapped")
        env = {"PATH": "/usr/bin:/bin", **secrets}
        result = subprocess.run(["sh", str(HERE / "sign-macos.sh"), str(dist)], env=env, capture_output=True, text=True)
        return result, archive

    def test_passes_unsigned_tarballs_through_without_secrets(self):
        result, archive = self.sign()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("ships unsigned", result.stdout)
        self.assertEqual(archive.read_bytes(), b"tarball")

    def test_refuses_a_tarball_that_does_not_match_its_build_hash(self):
        result, _ = self.sign(tamper=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not match its build job's hash", result.stderr)

    def test_refuses_some_but_not_all_secrets(self):
        result, _ = self.sign(APPLE_ID="a@example.com", APPLE_TEAM_ID="TEAM123456")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("2 of the 6 Apple signing secrets", result.stderr)


def tool_stubs(root: Path, host: str = "x86_64-apple-darwin") -> Path:
    """A PATH folder with stand-ins for macOS's lipo and file and for rustc.

    A stand-in binary's text is `<what lipo sees>:<what file sees>`, `fat`
    for a universal binary, so one file can make the two tools disagree."""
    bin_dir = root / "stub-bin"
    bin_dir.mkdir()
    stubs = {
        "lipo": (
            '[ "$1" = -info ] || exit 2\n'
            'seen="$(cut -d: -f1 "$2")"\n'
            'if [ "$seen" = fat ]; then echo "Architectures in the fat file: $2 are: x86_64 arm64"; '
            'else echo "Non-fat file: $2 is architecture: $seen"; fi\n'
        ),
        "file": (
            '[ "$1" = -b ] || exit 2\n'
            'seen="$(cut -d: -f2 "$2")"\n'
            'if [ "$seen" = fat ]; then echo "Mach-O universal binary with 2 architectures: [x86_64:Mach-O 64-bit executable x86_64] [arm64]"; '
            'else echo "Mach-O 64-bit executable $seen"; fi\n'
        ),
        "rustc": f'[ "$1" = -vV ] || exit 2\necho "rustc 1.99.1"\necho "host: {host}"\n',
    }
    for name, body in stubs.items():
        (bin_dir / name).write_text("#!/bin/sh\n" + body)
        (bin_dir / name).chmod(0o755)
    return bin_dir


class CheckBinaryArch(unittest.TestCase):
    """scripts/check-binary-arch.sh passes only a thin binary of its target's architecture (ADR-183)."""

    def check(self, seen: str, target: str):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        stubs = tool_stubs(root)
        binary = root / "tiles"
        binary.write_text(seen)
        return subprocess.run(
            ["sh", str(HERE / "check-binary-arch.sh"), str(binary), target],
            env={"PATH": f"{stubs}:/usr/bin:/bin"},
            capture_output=True,
            text=True,
        )

    def test_passes_each_target_on_its_own_architecture(self):
        for seen, target in (("arm64:arm64", "aarch64-apple-darwin"), ("x86_64:x86_64", "x86_64-apple-darwin")):
            result = self.check(seen, target)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(f"is a {seen.split(':')[0]} binary, as {target} needs", result.stdout)

    def test_refuses_each_binary_as_the_other_target(self):
        # What the aarch64 leg leaves when its build takes the Intel runner's own target.
        result = self.check("x86_64:x86_64", "aarch64-apple-darwin")
        self.assertEqual(result.returncode, 1)
        self.assertIn("lipo -info does not call", result.stderr)
        self.assertIn("thin arm64 binary, which aarch64-apple-darwin needs", result.stderr)
        result = self.check("arm64:arm64", "x86_64-apple-darwin")
        self.assertEqual(result.returncode, 1)
        self.assertIn("thin x86_64 binary", result.stderr)

    def test_refuses_a_universal_binary(self):
        for target in ("aarch64-apple-darwin", "x86_64-apple-darwin"):
            self.assertEqual(self.check("fat:fat", target).returncode, 1, target)

    def test_needs_file_to_agree_with_lipo(self):
        result = self.check("arm64:x86_64", "aarch64-apple-darwin")
        self.assertEqual(result.returncode, 1)
        self.assertIn("file does not call", result.stderr)

    def test_refuses_a_target_that_is_not_a_macos_release_target(self):
        result = self.check("arm64:arm64", "aarch64-unknown-linux-gnu")
        self.assertEqual(result.returncode, 1)
        self.assertIn("is not a macOS release target", result.stderr)


class CheckReleaseVersion(unittest.TestCase):
    """scripts/check-release-version.sh runs a native binary and reads a cross-built one's bytes (ADR-183)."""

    def check(self, body: bytes, target: str, tag: str = "v0.3.3", host: str = "x86_64-apple-darwin"):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        stubs = tool_stubs(root, host)
        binary = root / "tiles"
        binary.write_bytes(body)
        binary.chmod(0o755)
        result = subprocess.run(
            ["sh", str(HERE / "check-release-version.sh"), str(binary), target, tag],
            env={"PATH": f"{stubs}:/usr/bin:/bin", "RAN": str(root / "ran")},
            capture_output=True,
            text=True,
        )
        return result, (root / "ran").exists()

    @staticmethod
    def prints(line: str) -> bytes:
        return f'#!/bin/sh\ntouch "$RAN"\necho "{line}"\n'.encode()

    def test_runs_a_binary_of_the_runners_own_target(self):
        result, ran = self.check(self.prints("tiles 0.3.3"), "x86_64-apple-darwin")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(ran)
        self.assertEqual(result.stdout, "tiles 0.3.3\n")

    def test_refuses_a_native_binary_that_prints_another_version(self):
        result, ran = self.check(self.prints("tiles 0.0.0"), "x86_64-apple-darwin")
        self.assertEqual(result.returncode, 1)
        self.assertTrue(ran)
        self.assertIn('::error::tiles --version prints "tiles 0.0.0", not the tag v0.3.3.', result.stdout)

    @staticmethod
    def stamped(marker: bytes, *around: bytes) -> bytes:
        """A stand-in binary that would print `tiles 0.3.3` if run, with the
        release marker crates/tiles-cli/src/main.rs stamps (ADR-183) and other
        bytes packed against it, as Rust lays out its constant data."""
        return CheckReleaseVersion.prints("tiles 0.3.3") + b"\x00".join((b"\xcf\xfa\xed\xfe", *around, marker, b"\x00"))

    def test_reads_a_cross_built_binarys_release_marker_without_running_it(self):
        body = self.stamped(b"tiles-release-version=0.3.3;", b"0.4.1")
        result, ran = self.check(body, "aarch64-apple-darwin")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse(ran, "an arm64 binary cannot run on an Intel runner")
        self.assertIn("cannot run on this x86_64-apple-darwin runner; it is stamped tiles-release-version=0.3.3;", result.stdout)

    def test_refuses_a_cross_built_binary_without_the_marker(self):
        result, ran = self.check(b"\xcf\xfa\xed\xfe\x00tiles 0.0.0\x00", "aarch64-apple-darwin")
        self.assertEqual(result.returncode, 1)
        self.assertFalse(ran)
        self.assertIn("::error::The aarch64-apple-darwin binary holds no release marker, so it is not stamped v0.3.3.", result.stdout)

    def test_a_dependency_path_holding_the_version_is_no_match(self):
        # Cargo.lock holds glob 0.3.4, and release-rustflags.sh leaves its
        # crate folder in panic locations: a build that never got
        # TILES_VERSION still holds the bytes 0.3.4.
        body = self.stamped(b"tiles-release-version=0.0.0;", b"/deps/glob-0.3.4/src/lib.rs")
        result, ran = self.check(body, "aarch64-apple-darwin", tag="v0.3.4")
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertFalse(ran)
        self.assertIn("::error::The aarch64-apple-darwin binary is stamped tiles-release-version=0.0.0;, not v0.3.4.", result.stdout)

    def test_a_longer_version_is_no_match(self):
        # The marker ends at its semicolon, so 0.3.1 is not found in 0.3.14.
        body = self.stamped(b"tiles-release-version=0.3.14;")
        result, ran = self.check(body, "aarch64-apple-darwin", tag="v0.3.1")
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn("is stamped tiles-release-version=0.3.14;, not v0.3.1.", result.stdout)
        result, ran = self.check(body, "aarch64-apple-darwin", tag="v0.3.14")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_runs_the_arm64_binary_on_an_arm64_runner(self):
        result, ran = self.check(self.prints("tiles 0.3.3"), "aarch64-apple-darwin", host="aarch64-apple-darwin")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertTrue(ran)

    def test_refuses_a_tag_without_its_v(self):
        result, ran = self.check(self.prints("tiles 0.3.3"), "x86_64-apple-darwin", tag="0.3.3")
        self.assertEqual(result.returncode, 1)
        self.assertFalse(ran)
        self.assertIn("is not a v tag", result.stderr)


def github_expression(value, variables: dict[str, str], context: dict[str, str] | None = None):
    """A workflow value as GitHub Actions resolves it, for the part of its
    expression language the release workflows use: `vars.<name>` (an unset
    variable is ''), the other context names given in `context` (such as
    `github.repository`), string and whole-number literals, `!`, `==` and `!=` (strings compare
    without case), `&&` and `||` (each gives one of its operands, as GitHub's
    do), parentheses and `contains()`. `needs.*.<field>` is the list of each
    `needs.<job>.<field>` in `context`. The status functions read the run as
    GitHub documents them: always() is true; cancelled() is true when context
    `run` is 'cancelled'; success() when the run is not cancelled and every
    needed job's result is success; failure() when one of them is failure.
    A value that is not one whole `${{ }}` expression comes back unchanged."""
    context = context or {}
    if not isinstance(value, str):
        return value
    whole = re.fullmatch(r"\$\{\{(.*)\}\}", value.strip())
    if not whole:
        return value
    tokens = re.findall(r"'(?:[^']|'')*'|==|!=|&&|\|\||[()]|[A-Za-z_][\w.*-]*|\d+|\S", whole[1])
    cancelled = context.get("run") == "cancelled"
    results = [v for k, v in context.items() if re.fullmatch(r"needs\.[\w-]+\.result", k)]
    status = {
        "always": True,
        "cancelled": cancelled,
        "success": not cancelled and all(r == "success" for r in results),
        "failure": any(r == "failure" for r in results),
    }
    at = 0

    def take() -> str:
        nonlocal at
        if at == len(tokens):
            raise ValueError(f"ends early: {value}")
        at += 1
        return tokens[at - 1]

    def peek() -> str | None:
        return tokens[at] if at < len(tokens) else None

    def primary():
        token = take()
        if token == "(":
            inner = either()
            if take() != ")":
                raise ValueError(f"unclosed ( in {value}")
            return inner
        if token == "!":
            return not primary()
        if peek() == "(" and re.fullmatch(r"[A-Za-z]+", token):
            take()
            args = []
            while peek() not in (")", None):
                if args and take() != ",":
                    raise ValueError(f"not in the subset: {token}() in {value}")
                args.append(either())
            if take() != ")":
                raise ValueError(f"unclosed ( in {value}")
            if token in status and not args:
                return status[token]
            if token == "contains" and len(args) == 2:
                search, item = args
                if isinstance(search, list):
                    return any(str(x).lower() == str(item).lower() for x in search)
                return str(item).lower() in str(search).lower()
            raise ValueError(f"not in the subset: {token}() in {value}")
        if token.startswith("'"):
            return token[1:-1].replace("''", "'")
        if token.isdigit():
            return int(token)
        field = re.fullmatch(r"needs\.\*\.(\w+)", token)
        if field:
            return [v for k, v in context.items() if re.fullmatch(rf"needs\.[\w-]+\.{field[1]}", k)]
        if token.startswith("vars."):
            return variables.get(token[len("vars."):], "")
        if token in ("true", "false"):
            return token == "true"
        if token in context:
            return context[token]
        raise ValueError(f"not in the subset: {token} in {value}")

    def compared():
        left = primary()
        while peek() in ("==", "!="):
            op = take()
            right = primary()
            same = str(left).lower() == str(right).lower()
            left = same if op == "==" else not same
        return left

    def both():
        left = compared()
        while peek() == "&&":
            take()
            right = compared()
            left = right if left else left
        return left

    def either():
        left = both()
        while peek() == "||":
            take()
            right = both()
            left = left if left else right
        return left

    result = either()
    if at != len(tokens):
        raise ValueError(f"not in the subset: {tokens[at]} in {value}")
    return result


def github_job_runs(condition: str | bool, variables: dict[str, str], context: dict[str, str]) -> bool:
    """Whether GitHub starts a job with this `if`, which may be bare or one
    whole `${{ }}`: an empty string or false skips it, any other value runs it."""
    if isinstance(condition, bool):
        return condition
    if not re.fullmatch(r"\s*\$\{\{.*\}\}\s*", condition):
        condition = "${{ " + condition + " }}"
    return bool(github_expression(condition, variables, context))


def github_job_can_run(jobs: dict, key: str, event: str) -> bool:
    """Whether some run on `event` can start the workflow job `key` of `jobs`:
    whether its `if` is true for some value of each variable, context name and
    function call in it, with github.event_name `event`. A comparison tells a
    literal from anything else, so each name takes each literal in the `if`,
    '' or another string. Unless the `if` calls a status function, GitHub
    skips the job when a job it needs did not succeed, so every one of those
    must be able to run too."""
    job = jobs[key]
    calls = iter(range(1000))
    condition = re.sub(r"!?[A-Za-z]+\([^()]*\)", lambda m: f"call{next(calls)}", str(job.get("if", "true")))
    status = re.search(r"\b(always|cancelled|success|failure)\(", str(job.get("if", "")))
    needs = job.get("needs", [])
    if not status and not all(github_job_can_run(jobs, need, event) for need in ([needs] if isinstance(needs, str) else needs)):
        return False
    literals = {m.replace("''", "'") for m in re.findall(r"'((?:[^']|'')*)'", condition)}
    names = sorted({n for n in re.findall(r"(?<!')\b[A-Za-z_][\w.-]*", re.sub(r"'(?:[^']|'')*'", "''", condition)) if n not in ("true", "false", "github.event_name")})
    domains = [[True, False] if re.fullmatch(r"call\d+", n) else sorted(literals | {"", "another"}) for n in names]
    for values in itertools.product(*domains):
        chosen = dict(zip(names, values))
        variables = {n[len("vars."):]: v for n, v in chosen.items() if n.startswith("vars.")}
        if github_job_runs(condition, variables, {**chosen, "github.event_name": event}):
            return True
    return False


# GitHub's hosted runner labels and the architecture each runs, from GitHub's
# list of standard runners: macos-15 is Apple silicon, macos-15-intel Intel.
RUNNER_ARCH = {"macos-15": "arm64", "macos-15-intel": "x86_64", "ubuntu-24.04": "x86_64"}
TARGET_ARCH = {"aarch64-apple-darwin": "arm64", "x86_64-apple-darwin": "x86_64"}


def release_job_legs(job: dict, variables: dict[str, str], context: dict[str, str]):
    matrix = job.get("strategy", {}).get("matrix", {"include": [{}]})
    for leg in matrix["include"]:
        fields = {f"matrix.{k}": github_expression(v, variables, context) for k, v in leg.items()}
        yield fields, github_expression(job["runs-on"], variables, context | fields)


class ReleaseRunners(unittest.TestCase):
    """release.yml builds each target natively and runs every other macOS job on Apple silicon, for a
    release and a nightly alike, with no variable that moves a job to Intel (ADR-243). Only a
    nightly dispatched with arm64_on_intel cross-builds its arm64 binary and signs on Intel; a
    release, which only a tag push starts, never does (ADR-243, amended 2026-12-31)."""

    # The repository variable ADR-183 once read to move the arm64 jobs to Intel.
    OLD_SWITCH = "RELEASE_ARM64_CROSS"
    # The workflow_dispatch input that moves a nightly's arm64 build and sign to Intel. A push or
    # a schedule has no inputs, so GitHub reads it as null there; a dispatch as true or false.
    INPUT = "inputs.arm64_on_intel"
    INPUT_VALUES = (None, False, True)
    ARM64_JOBS = ("bottle-tag", "sign", "package")
    # The jobs a nightly runs on macOS; bottle-tag and package are a release's alone.
    NIGHTLY_JOBS = ("build aarch64-apple-darwin", "build x86_64-apple-darwin", "sign")

    def runners(self, variables: dict[str, str], channel: str = "stable", arm64_on_intel: bool | None = None) -> dict[str, str]:
        """Each macOS job's runner label, and each build leg's by its target, under these repository
        variables, for a run of this channel with this arm64_on_intel input."""
        jobs = yaml_subset((HERE.parent / ".github/workflows/release.yml").read_text())["jobs"]
        context = {"needs.gate.outputs.channel": channel, self.INPUT: arm64_on_intel}
        out = {}
        for fields, runner in release_job_legs(jobs["build"], variables, context):
            out[f"build {fields['matrix.target']}"] = runner
        for name in self.ARM64_JOBS:
            out[name] = github_expression(jobs[name]["runs-on"], variables, context)
        for name, label in out.items():
            self.assertIn(label, RUNNER_ARCH, name)
        return out

    def test_each_target_builds_natively_and_the_rest_on_apple_silicon(self):
        # A release and a nightly alike, whatever the old switch says, with arm64_on_intel absent
        # (a push or a schedule) or false: each target on a runner of its own architecture, and
        # bottle-tag, sign and package on Apple silicon.
        for channel in ("stable", "nightly"):
            for variables in ({}, {self.OLD_SWITCH: "true"}, {self.OLD_SWITCH: "false"}):
                for arm64_on_intel in (None, False):
                    runners = self.runners(variables, channel, arm64_on_intel)
                    for target, arch in TARGET_ARCH.items():
                        self.assertEqual(RUNNER_ARCH[runners[f"build {target}"]], arch, (channel, variables, arm64_on_intel, target))
                    for name in self.ARM64_JOBS:
                        self.assertEqual(runners[name], "macos-15", (channel, variables, arm64_on_intel, name))
        nightly = self.runners({}, "nightly")
        self.assertEqual({name: nightly[name] for name in self.NIGHTLY_JOBS}, {
            "build aarch64-apple-darwin": "macos-15", "build x86_64-apple-darwin": "macos-15-intel", "sign": "macos-15",
        })

    def test_arm64_on_intel_is_a_dispatch_input_off_by_default(self):
        doc = yaml_subset((HERE.parent / ".github/workflows/release.yml").read_text())
        self.assertEqual(set(doc["on"]["workflow_dispatch"]["inputs"]), {"channel", "arm64_on_intel"})
        spec = doc["on"]["workflow_dispatch"]["inputs"]["arm64_on_intel"]
        self.assertEqual(spec["type"], "boolean")
        self.assertIn(spec["default"], (False, "false"))

    def test_a_release_never_builds_arm64_off_apple_silicon_whatever_the_input(self):
        # A tag push is the only way to a release; whatever arm64_on_intel would be, every job's
        # runner and each build leg's target stay where ADR-243 puts them: no macOS job but the
        # x86_64 build runs on Intel.
        jobs = yaml_subset((HERE.parent / ".github/workflows/release.yml").read_text())["jobs"]
        for arm64_on_intel in self.INPUT_VALUES:
            for variables in ({}, {self.OLD_SWITCH: "true"}):
                context = {"needs.gate.outputs.channel": "stable", "github.event_name": "push", self.INPUT: arm64_on_intel}
                for name, job in jobs.items():
                    for fields, runner in release_job_legs(job, variables, context):
                        case = (name, fields, variables, arm64_on_intel)
                        self.assertIn(runner, RUNNER_ARCH, case)
                        if "matrix.target" in fields:
                            self.assertEqual(RUNNER_ARCH[runner], TARGET_ARCH[fields["matrix.target"]], case)
                        elif runner.startswith("macos-"):
                            self.assertEqual(runner, "macos-15", case)

    def test_a_nightly_dispatched_with_arm64_on_intel_cross_builds_and_signs_on_intel(self):
        nightly = self.runners({}, "nightly", True)
        self.assertEqual({name: nightly[name] for name in self.NIGHTLY_JOBS}, {
            "build aarch64-apple-darwin": "macos-15-intel", "build x86_64-apple-darwin": "macos-15-intel", "sign": "macos-15-intel",
        })
        # The step that says the arm64 binary was cross-built and is not run runs on that leg alone.
        build = yaml_subset((HERE.parent / ".github/workflows/release.yml").read_text())["jobs"]["build"]
        say = next(s for s in build["steps"] if s.get("name") == ReleaseDryRun.CROSS_ONLY_STEP)
        for arm64_on_intel in self.INPUT_VALUES:
            for channel in ("stable", "nightly"):
                context = {"needs.gate.outputs.channel": channel, self.INPUT: arm64_on_intel}
                for fields, runner in release_job_legs(build, {}, context):
                    cross = fields["matrix.target"] == "aarch64-apple-darwin" and channel == "nightly" and arm64_on_intel is True
                    self.assertEqual(github_job_runs(say["if"], {}, context | fields), cross, (channel, arm64_on_intel, fields))
        said = subprocess.run(["bash", "-e", "-c", say["run"]], env={"PATH": "/usr/bin:/bin", "TARGET": "aarch64-apple-darwin"}, capture_output=True, text=True)
        self.assertEqual(said.returncode, 0, said.stderr)
        notice = said.stdout.strip()
        self.assertTrue(notice.startswith("::notice::aarch64-apple-darwin "), notice)
        self.assertIn("cross-built", notice)
        self.assertIn("not run", notice)

    def test_reads_expressions_as_github_does(self):
        expression = "${{ vars.X == 'true' && 'a' || 'b' }}"
        self.assertEqual(github_expression(expression, {"X": "true"}), "a")
        self.assertEqual(github_expression(expression, {"X": "True"}), "a")
        self.assertEqual(github_expression(expression, {}), "b")
        self.assertEqual(github_expression("macos-15", {}), "macos-15")
        with self.assertRaises(ValueError):
            github_expression("${{ secrets.X }}", {})
        repository = {"github.repository": "o/r"}
        self.assertTrue(github_job_runs("github.repository == 'O/R'", {}, repository))
        self.assertFalse(github_job_runs("${{ vars.X == 'true' && github.repository == 'o/r' }}", {}, repository))
        self.assertTrue(github_job_runs("vars.X == 'true' && github.repository == 'o/s' || true", {}, repository))
        with self.assertRaises(ValueError):
            github_job_runs("github.repository == github.actor", {}, repository)
        # The status functions as GitHub documents them, for a job that needs a and b.
        passed = {"needs.a.result": "success", "needs.b.result": "success"}
        failed = {**passed, "needs.b.result": "failure"}
        cancelled = {**passed, "needs.b.result": "cancelled", "run": "cancelled"}
        for context, (always, was_cancelled, success, failure) in (
            (passed, (True, False, True, False)),
            (failed, (True, False, False, True)),
            (cancelled, (True, True, False, False)),
        ):
            self.assertEqual(github_job_runs("always()", {}, context), always, context)
            self.assertEqual(github_job_runs("${{ cancelled() }}", {}, context), was_cancelled, context)
            self.assertEqual(github_job_runs("!cancelled()", {}, context), not was_cancelled, context)
            self.assertEqual(github_job_runs("success()", {}, context), success, context)
            self.assertEqual(github_job_runs("failure()", {}, context), failure, context)
        self.assertTrue(github_job_runs("contains(needs.*.result, 'FAILURE')", {}, failed))
        self.assertFalse(github_job_runs("!contains(needs.*.result, 'failure') && always()", {}, failed))
        self.assertTrue(github_job_runs("contains('refs/heads/main', 'heads')", {}, {}))
        for unknown in ("hashFiles('x')", "always('x')", "contains('a')", "contains('a', 'b'"):
            with self.assertRaises(ValueError, msg=unknown):
                github_job_runs(unknown, {}, passed)


class ReleaseDryRun(unittest.TestCase):
    """release-dry-run.yml runs release.yml's macOS jobs step for step, with no secret and no publish (ADR-183)."""

    MACOS_JOBS = ("build", "bottle-tag", "sign", "package")
    # Steps that take the design pack, which needs the release environment's
    # deploy key, and the one the dry run adds.
    RELEASE_ONLY = {
        "Take design pack 4 from the design-pack job",
        "Check design pack 4 against its pinned hash (ADR-036)",
    }
    DRY_ONLY = {"The architecture check refuses each binary as the other target"}
    # The note on a nightly's cross-built arm64 leg, which the dry run, a release's, never builds.
    CROSS_ONLY_STEP = "Say the arm64 binary was cross-built on Intel and is not run"
    # The nightly build's cache, which a release, and so the dry run, never restores.
    NIGHTLY_ONLY = {"Restore and save the nightly build's cache, main's own (a nightly only)"}
    LEAK_CHECK = "The binary carries no source path and no readable form, token or colour"

    def workflows(self):
        folder = HERE.parent / ".github/workflows"
        return yaml_subset((folder / "release.yml").read_text()), yaml_subset((folder / "release-dry-run.yml").read_text())

    @staticmethod
    def label(step: dict) -> str:
        return step.get("name") or step["uses"]

    @staticmethod
    def values(node, key: str = ""):
        """Every (key, scalar) pair of a parsed workflow, at any depth."""
        if isinstance(node, dict):
            for k, v in node.items():
                yield from ReleaseDryRun.values(v, k)
        elif isinstance(node, list):
            for v in node:
                yield from ReleaseDryRun.values(v, key)
        else:
            yield key, node

    def sandbox(self, host: str = "x86_64-apple-darwin") -> tuple[Path, Path, Path]:
        """A checkout whose scripts are this repository's, a runner temp folder, and lipo, file and rustc stand-ins."""
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        work = root / "work"
        work.mkdir()
        (work / "scripts").symlink_to(HERE)
        temp = root / "temp"
        temp.mkdir()
        return work, temp, tool_stubs(root, host)

    @staticmethod
    def run_step(step: dict, work: Path, path: str, env: dict[str, str]):
        script = work.parent / "step.sh"
        script.write_text(step["run"])
        return subprocess.run(
            ["sh", "-e", str(script)],
            cwd=work,
            env={"PATH": path, "HOME": str(work.parent), **env},
            capture_output=True,
            text=True,
        )

    def test_holds_no_secret_and_publishes_nothing(self):
        _, dry = self.workflows()
        for key, value in self.values(dry):
            for expression in re.findall(r"\$\{\{(.*?)\}\}", str(value)):
                self.assertNotIn("secrets", expression, key)
        self.assertEqual(set(dry["on"]), {"pull_request"})
        self.assertEqual(list(dry["jobs"]), list(self.MACOS_JOBS))
        for scope in (dry, *dry["jobs"].values()):
            self.assertNotIn("environment", scope)
            self.assertEqual(set(scope["permissions"].values()), {"read"})

    def test_waits_for_the_public_variable_and_skips_forks(self):
        # ADR-101: no macOS runner before the repository is public; and a
        # fork's pull request, whose head lives in another repository, starts none.
        _, dry = self.workflows()
        repository = "tileshq/tiles"
        same = {"github.repository": repository, "github.event.pull_request.head.repo.full_name": repository}
        fork = {**same, "github.event.pull_request.head.repo.full_name": "someone/tiles"}
        cases = [
            ({}, same, False),
            ({}, fork, False),
            ({"PUBLIC": "false"}, same, False),
            ({"PUBLIC": "true"}, same, True),
            ({"PUBLIC": "true"}, fork, False),
            ({"PUBLIC": "TRUE"}, same, True),
        ]
        for name in ("build", "bottle-tag"):
            condition = dry["jobs"][name]["if"]
            for variables, context, runs in cases:
                self.assertEqual(github_job_runs(condition, variables, context), runs, (name, variables, context))
        self.assertEqual(dry["jobs"]["sign"]["needs"], "build")
        self.assertEqual(sorted(dry["jobs"]["package"]["needs"]), ["bottle-tag", "sign"])

    def test_runs_on_a_pull_request_that_changes_any_file_the_release_jobs_run(self):
        release, dry = self.workflows()
        paths = dry["on"]["pull_request"]["paths"]
        for path in paths:
            self.assertTrue(list(HERE.parent.glob(path)), path)
        for name in self.MACOS_JOBS:
            for step in release["jobs"][name]["steps"]:
                if self.label(step) in self.RELEASE_ONLY:
                    continue
                for script in re.findall(r"scripts/[\w./-]+", step.get("run", "")):
                    self.assertIn(script, paths, f"{name}: {script}")
        for path in (".github/workflows/release.yml", ".github/workflows/release-dry-run.yml", "rust-toolchain.toml"):
            self.assertIn(path, paths)

    def test_mirrors_each_release_step(self):
        # The dry run takes release.yml's runners, which are a release's and a nightly's alike,
        # whatever the old switch says.
        release, dry = self.workflows()
        for name in self.MACOS_JOBS:
            ours, theirs = dry["jobs"][name], release["jobs"][name]
            for channel in ("stable", "nightly"):
                context = {"needs.gate.outputs.channel": channel, ReleaseRunners.INPUT: None}
                for variables in ({}, {ReleaseRunners.OLD_SWITCH: "true"}):
                    self.assertEqual(
                        list(release_job_legs(ours, variables, {})),
                        list(release_job_legs(theirs, variables, context)),
                        (name, channel, variables),
                    )
            for key in ("timeout-minutes", "outputs"):
                self.assertEqual(ours.get(key), theirs.get(key), f"{name}.{key}")
            kept = [s for s in theirs["steps"] if self.label(s) not in self.RELEASE_ONLY | self.NIGHTLY_ONLY | {self.CROSS_ONLY_STEP}]
            mirrored = [s for s in ours["steps"] if self.label(s) not in self.DRY_ONLY]
            self.assertEqual([self.label(s) for s in mirrored], [self.label(s) for s in kept], name)
            for mine, step in zip(mirrored, kept):
                label = f"{name}: {self.label(step)}"
                run = step.get("run")
                if self.label(step) == self.LEAK_CHECK:
                    self.assertIn(' --pack "$TILES_DESIGN_PACK"', run)
                    run = run.replace(' --pack "$TILES_DESIGN_PACK"', "")
                self.assertEqual(mine.get("run"), run, label)
                self.assertEqual(mine.get("uses"), step.get("uses"), label)
                self.assertEqual(mine.get("with"), step.get("with"), label)
                self.assertEqual(mine.get("id"), step.get("id"), label)
                # The dry run's TAG is the workflow's, and it builds a release, with
                # no FEATURES; the pack and the secrets stay in the release.
                theirs_env = {
                    k: v for k, v in (step.get("env") or {}).items()
                    if k not in ("TAG", "TILES_DESIGN_PACK", "FEATURES") and "secrets." not in str(v)
                }
                self.assertEqual(mine.get("env") or {}, theirs_env, label)
        self.assertRegex(dry["env"]["TAG"], r"^v\d+\.\d+\.\d+$")
        self.assertNotEqual(dry["env"]["TAG"], "v0.0.0")

    def test_each_release_leg_checks_the_architecture_of_the_binary_it_built(self):
        # The stand-in cargo keeps cargo's layout: --target T writes target/T/release,
        # no --target writes target/release, for the Intel runner's own architecture.
        # With TAKE_HOST set it writes the runner's architecture whatever the target,
        # as a build that took the runner's own target would.
        release, dry = self.workflows()
        job = release["jobs"]["build"]
        steps = {self.label(s): s for s in job["steps"]}
        build = steps["Build, with every source path remapped and the tag as the version"]
        arch = steps["The binary is its target's architecture, by lipo -info and file"]
        names = list(steps)
        self.assertEqual(names.index(self.label(arch)), names.index(self.label(build)) + 1)
        for leg in job["strategy"]["matrix"]["include"]:
            for take_host in (False, True):
                work, temp, stubs = self.sandbox()
                (stubs / "cargo").write_text(
                    "#!/bin/sh\n"
                    'target=""; prev=""\n'
                    'for arg; do [ "$prev" = --target ] && target="$arg"; prev="$arg"; done\n'
                    'case "${TAKE_HOST:-}${target}" in aarch64-apple-darwin) seen=arm64 ;; *) seen=x86_64 ;; esac\n'
                    'out="target/${target:+$target/}release"\n'
                    'mkdir -p "$out" && echo "$seen:$seen" > "$out/tiles"\n'
                )
                (stubs / "cargo").chmod(0o755)
                known = {
                    "${{ matrix.target }}": leg["target"],
                    "${{ github.ref_name }}": dry["env"]["TAG"],
                    "${{ needs.gate.outputs.tag }}": dry["env"]["TAG"],
                    "${{ needs.gate.outputs.channel == 'nightly' && 'nightly' || '' }}": "",
                    "${{ runner.temp }}": str(temp),
                }
                for step in (build, arch):
                    env = {"RUNNER_TEMP": str(temp), "TAKE_HOST": "1" if take_host else ""}
                    for key, value in (step.get("env") or {}).items():
                        for expression, resolved in known.items():
                            value = value.replace(expression, resolved)
                        self.assertNotIn("${{", value, f"{self.label(step)}: {key}")
                        env[key] = value
                    result = self.run_step(step, work, f"{stubs}:/usr/bin:/bin", env)
                    if step is build:
                        self.assertEqual(result.returncode, 0, result.stderr)
                case = f"{leg['target']}, take_host={take_host}"
                if take_host and leg["target"] == "aarch64-apple-darwin":
                    self.assertEqual(result.returncode, 1, case)
                    self.assertIn("thin arm64 binary, which aarch64-apple-darwin needs", result.stderr, case)
                else:
                    self.assertEqual(result.returncode, 0, f"{case}: {result.stderr}")
                    self.assertIn(f"as {leg['target']} needs", result.stdout, case)

    def test_release_checks_reject_the_wrong_architecture_or_version_on_both_channels(self):
        """ADR-183 requires the target's architecture and the full tag, on each channel's runners (ADR-243)."""
        release, dry = self.workflows()
        job = release["jobs"]["build"]
        steps = {self.label(s): s for s in job["steps"]}
        arch = steps["The binary is its target's architecture, by lipo -info and file"]
        version = steps["tiles --version prints the tag"]
        channels = (("stable", dry["env"]["TAG"]), ("nightly", "v0.4.1-nightly.20261230.1480"))
        settings = ({}, {ReleaseRunners.OLD_SWITCH: "true"})
        # A nightly dispatched with arm64_on_intel reads its cross-built arm64 binary's marker on Intel.
        for (channel, tag), variables, arm64_on_intel in itertools.product(channels, settings, ReleaseRunners.INPUT_VALUES):
            gate = {"needs.gate.outputs.channel": channel, "needs.gate.outputs.tag": tag, ReleaseRunners.INPUT: arm64_on_intel}
            for fields, runner in release_job_legs(job, variables, gate):
                with self.subTest(channel=channel, variables=variables, arm64_on_intel=arm64_on_intel, target=fields["matrix.target"]):
                    self.check_binary_steps(arch, version, variables, gate | fields, runner)

    def check_binary_steps(self, arch, version, variables, context, runner):
        target = context["matrix.target"]
        host = "aarch64-apple-darwin" if RUNNER_ARCH[runner] == "arm64" else "x86_64-apple-darwin"
        work, temp, stubs = self.sandbox(host)
        binary = work / "target" / target / "release" / "tiles"
        binary.parent.mkdir(parents=True)
        context["runner.temp"] = str(temp)
        expected = TARGET_ARCH[target]
        swapped = "x86_64" if expected == "arm64" else "arm64"
        for step in (arch, version):
            self.assertTrue(github_job_runs(step.get("if", "success()"), variables, context), self.label(step))
            self.assertFalse(github_expression(step.get("continue-on-error", False), variables, context))
            env = {k: github_expression(v, variables, context) for k, v in step["env"].items()}
            for valid in (True, False):
                ran = temp / f"ran-{valid}"
                env["RAN"] = str(ran)
                stamp = context["needs.gate.outputs.tag"][1:] if valid else "0.4.1-nightly.20261230.1479"
                if step is arch:
                    seen = expected if valid else swapped
                    binary.write_text(f"{seen}:{seen}")
                elif target == host:
                    binary.write_bytes(CheckReleaseVersion.prints(f"tiles {stamp}"))
                else:
                    binary.write_bytes(CheckReleaseVersion.stamped(f"tiles-release-version={stamp};".encode()))
                binary.chmod(0o755)
                result = self.run_step(step, work, f"{stubs}:/usr/bin:/bin", env)
                self.assertEqual(result.returncode, 0 if valid else 1, f"{self.label(step)}: {result.stdout}{result.stderr}")
                if step is version:
                    self.assertEqual(ran.exists(), target == host)

    def test_the_dry_run_shows_the_architecture_check_refusing_each_swapped_binary(self):
        import tarfile

        _, dry = self.workflows()
        steps = dry["jobs"]["sign"]["steps"]
        names = [self.label(s) for s in steps]
        swap = names.index(next(iter(self.DRY_ONLY)))
        self.assertLess(names.index("Check each build's hash, then sign and notarise"), swap)
        self.assertEqual(swap, len(names) - 2)  # before only the upload the package job takes
        self.assertTrue(steps[-1]["uses"].startswith("actions/upload-artifact@"))
        tag = dry["env"]["TAG"]
        targets = {"aarch64-apple-darwin": "arm64", "x86_64-apple-darwin": "x86_64"}

        def swap_with(aarch64_seen: str):
            work, temp, stubs = self.sandbox()
            (work / "dist").mkdir()
            for target, seen in targets.items():
                name = f"tiles-{tag}-{target}"
                folder = work.parent / name
                folder.mkdir()
                (folder / "tiles").write_text(aarch64_seen if target == "aarch64-apple-darwin" else f"{seen}:{seen}")
                with tarfile.open(work / "dist" / f"{name}.tar.gz", "w:gz") as tar:
                    tar.add(folder, arcname=name)
            return self.run_step(steps[swap], work, f"{stubs}:/usr/bin:/bin", {"RUNNER_TEMP": str(temp), "TAG": tag})

        result = swap_with("arm64:arm64")
        self.assertEqual(result.returncode, 0, result.stderr)
        for built, other in (("aarch64-apple-darwin", "x86_64-apple-darwin"), ("x86_64-apple-darwin", "aarch64-apple-darwin")):
            self.assertIn(f"refused the {built} binary as {other}, as it must.", result.stdout)
        # ADR-183: the arm64 tarball must hold an arm64 binary, and the step fails when it does not.
        result = swap_with("x86_64:x86_64")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("thin arm64 binary, which aarch64-apple-darwin needs", result.stderr)


class ReleaseSecretsStayOffDependencyCode(unittest.TestCase):
    """No release job that runs dependency code or a built binary deploys to an environment or names a secret (ADR-216).

    A job's secrets reach its runner when the job starts, whatever step names
    them, and a step that runs code it did not write can read the runner's
    memory and files. So the rule is per job: a job that runs cargo or
    rustup, Homebrew, a script that runs the built binary or Homebrew, or a
    built `tiles` has no `environment` and names no secret anywhere, as
    secrets.X, secrets['X'] or the whole context. An `env:` at
    the top of the workflow reaches every job, and a job's own `env:` every
    step of it, so the workflow's names no secret and only the jobs in
    SECRET_HOLDERS may name one in theirs.
    """

    # The jobs that deploy to `release` or name a secret, and no others.
    SECRET_HOLDERS = ("preflight", "design-pack", "sign", "publish", "publish-nightly", "bump-formula")

    # Commands that run code a dependency or Homebrew supplies.
    DEPENDENCY_CODE = re.compile(r"(?<![\w.-])(cargo|rustup|brew)(?![\w.-])")
    # A `tiles` run as a command: at the start of a line, after a shell
    # operator or inside $( ), bare or by any path, quoted or not.
    BUILT_BINARY = re.compile(r"""(?:^|[;&|]|\$\(|\()\s*["']?(?:[^\s"';&|()]*/)?tiles["']?(?=\s|$|[;&|)])""", re.M)
    # A step that runs one of these runs the built binary or Homebrew.
    RUNS_BINARY_OR_HOMEBREW = (
        "scripts/package-macos.sh",
        "scripts/check-release-version.sh",
        "scripts/homebrew-bottle-tag.sh",
        "/release/tiles",
    )
    WORKFLOW = HERE.parent / ".github/workflows/release.yml"

    @staticmethod
    def holds_secrets(job: dict) -> bool:
        return "environment" in job or ReleaseSecretsStayOffDependencyCode.names_a_secret(job)

    @staticmethod
    def names_a_secret(value) -> bool:
        """Whether any expression in a job, an `env:` mapping or other value reads the secrets context, as secrets.X, secrets['X'] or whole."""
        expressions = re.findall(r"\$\{\{(.*?)\}\}", str(value or {}), re.S)
        return any(re.search(r"\bsecrets\b", expression, re.I) for expression in expressions)

    def runs_untrusted_code(self, job: dict) -> list[str]:
        """What in the job runs cargo, rustup, Homebrew or the built binary."""
        found = []
        for step in job.get("steps", []):
            run = str(step.get("run", ""))
            found += [m[1] for m in self.DEPENDENCY_CODE.finditer(run)]
            found += [m[0].strip() for m in self.BUILT_BINARY.finditer(run)]
            found += [name for name in self.RUNS_BINARY_OR_HOMEBREW if name in run]
        return found

    def assert_kept_apart(self, text: str):
        workflow = yaml_subset(text)
        self.assertFalse(self.names_a_secret(workflow.get("env")), "the workflow's env names a secret, which every job gets")
        jobs = workflow["jobs"]
        for name, job in jobs.items():
            if name not in self.SECRET_HOLDERS:
                self.assertFalse(self.names_a_secret(job.get("env")), f"{name}'s env names a secret, which every step of it gets")
            if self.holds_secrets(job):
                self.assertEqual(self.runs_untrusted_code(job), [], f"{name} holds secrets")
        return jobs

    def test_no_job_that_holds_a_secret_runs_dependency_code_or_a_built_binary(self):
        jobs = self.assert_kept_apart(self.WORKFLOW.read_text())
        # Not vacuous: the rule sees the jobs that run dependency code, and
        # the jobs that hold the secrets.
        for name in ("build", "bottle-tag", "package"):
            self.assertNotEqual(self.runs_untrusted_code(jobs[name]), [], name)
            self.assertFalse(self.holds_secrets(jobs[name]), name)
        self.assertEqual({name for name, job in jobs.items() if self.holds_secrets(job)}, set(self.SECRET_HOLDERS))
        self.assertEqual(jobs["design-pack"]["runs-on"], "ubuntu-24.04")

    def test_the_rule_refuses_each_way_back(self):
        workflow = self.WORKFLOW.read_text()
        mutants = {
            # The package job deploys to the release environment.
            "package in release": ("  package:\n    needs: [sign, bottle-tag]\n", "  package:\n    needs: [sign, bottle-tag]\n    environment: release\n"),
            # The build job names a secret.
            "build names a secret": (
                "          TILES_DESIGN_PACK: ${{ runner.temp }}/pack/tiles-design-4.pack\n        run: TILES_VERSION=",
                "          TILES_DESIGN_PACK: ${{ runner.temp }}/pack/tiles-design-4.pack\n          DESIGN_DEPLOY_KEY: ${{ secrets.TILES_DESIGN_DEPLOY_KEY }}\n        run: TILES_VERSION=",
            ),
            # The installer package is built back in sign, beside the Apple secrets.
            "sign packages": (
                "        run: sh scripts/sign-macos.sh dist\n",
                '        run: sh scripts/sign-macos.sh dist && sh scripts/package-macos.sh dist "$GITHUB_REF_NAME"\n',
            ),
            # sign runs the binary itself.
            "sign runs tiles": ("        run: sh scripts/sign-macos.sh dist\n", "        run: |\n          sh scripts/sign-macos.sh dist\n          ./dist/tiles --version\n"),
            # The design-pack job builds.
            "design-pack builds": ("          mkdir -p \"$RUNNER_TEMP/pack\"\n", "          cargo build\n          mkdir -p \"$RUNNER_TEMP/pack\"\n"),
            # The workflow's env names a secret, so every job gets it.
            "workflow env names a secret": (
                "  TAP_REPO: tileshq/homebrew-tap\n",
                "  TAP_REPO: tileshq/homebrew-tap\n  DESIGN_DEPLOY_KEY: ${{ secrets.TILES_DESIGN_DEPLOY_KEY }}\n",
            ),
            # A build step's env names a secret by the bracket spelling.
            "build step names a secret by brackets": (
                "          TILES_DESIGN_PACK: ${{ runner.temp }}/pack/tiles-design-4.pack\n        run: TILES_VERSION=",
                "          TILES_DESIGN_PACK: ${{ runner.temp }}/pack/tiles-design-4.pack\n          KEY: ${{ secrets['APPLE_ID'] }}\n        run: TILES_VERSION=",
            ),
            # The build job's env names a secret, so every step of it gets it.
            "build env names a secret": (
                "  build:\n    needs: [gate, design-pack]\n",
                "  build:\n    needs: [gate, design-pack]\n    env:\n      DESIGN_DEPLOY_KEY: ${{ secrets['TILES_DESIGN_DEPLOY_KEY'] }}\n",
            ),
            # A new job outside SECRET_HOLDERS names a secret in its env, though it runs no dependency code.
            "new job env names a secret": (
                "  bottle-tag:\n",
                "  notes:\n    runs-on: ubuntu-24.04\n    env:\n      ALL: ${{ toJSON(secrets) }}\n    steps:\n      - run: echo notes\n  bottle-tag:\n",
            ),
        }
        for name, (old, new) in mutants.items():
            with self.subTest(name):
                self.assertEqual(workflow.count(old), 1, name)
                with self.assertRaises(AssertionError):
                    self.assert_kept_apart(workflow.replace(old, new))

    def test_the_patterns_find_what_they_name_and_no_more(self):
        job = lambda run: {"steps": [{"run": run}]}  # noqa: E731
        for run in ("cargo build", "x && cargo test", '"$bin" --version; brew ruby -e 1', "./tiles --version", 'got="$("$bin/tiles" --version)"', "target/x/release/tiles"):
            self.assertNotEqual(self.runs_untrusted_code(job(run)), [], run)
        for run in (
            'gh release create "$TAG" --notes "Terminal then runs tiles setup" tiles-*.tar.gz',
            'cp ../scripts/install.sh install.sh',
            'echo "tiles-$TAG-macos.pkg"',
            "sh scripts/sign-macos.sh dist",
            "git -C \"$tap\" commit -m \"tiles ${TAG#v}\" Formula/tiles.rb",
        ):
            self.assertEqual(self.runs_untrusted_code(job(run)), [], run)

    def test_an_env_names_a_secret_by_any_spelling(self):
        for value in ("${{ secrets.TILES_DESIGN_DEPLOY_KEY }}", "${{ secrets['APPLE_ID'] }}", "${{ toJSON(secrets) }}", "${{ secrets.X != '' }}", "${{ Secrets.X }}", "${{ SECRETS['X'] }}"):
            self.assertTrue(self.names_a_secret({"KEY": value}), value)
        for value in ("${{ github.token }}", "${{ inputs.no_secrets }}", "secrets.X", "${{ github.repository }}"):
            self.assertFalse(self.names_a_secret({"KEY": value}), value)
        self.assertFalse(self.names_a_secret(None))

    def test_the_build_takes_the_pack_from_a_one_day_artifact_and_checks_its_pin(self):
        jobs = yaml_subset(self.WORKFLOW.read_text())["jobs"]
        pack_job, build = jobs["design-pack"], jobs["build"]
        self.assertEqual(pack_job["needs"], ["gate", "preflight"])
        self.assertEqual(build["needs"], ["gate", "design-pack"])
        self.assertEqual(pack_job["permissions"], {"contents": "read"})
        checkout = pack_job["steps"][0]
        self.assertEqual(checkout["with"]["sparse-checkout"], "scripts/design-pack.sha256")
        upload = pack_job["steps"][-1]
        self.assertTrue(upload["uses"].startswith("actions/upload-artifact@"))
        self.assertEqual(upload["with"]["name"], "design-pack-4")
        self.assertEqual(str(upload["with"]["retention-days"]), "1")
        steps = {ReleaseDryRun.label(s): s for s in build["steps"]}
        names = list(steps)
        take = steps["Take design pack 4 from the design-pack job"]
        self.assertEqual(take["with"], {"name": "design-pack-4", "path": "${{ runner.temp }}/pack"})
        check = steps["Check design pack 4 against its pinned hash (ADR-036)"]
        at = names.index("Check design pack 4 against its pinned hash (ADR-036)")
        self.assertEqual(names[at - 1], "Take design pack 4 from the design-pack job")
        self.assertLess(at, names.index("Test before shipping"))
        # The check finds the pack where the download puts it; a swapped pack
        # fails the check.
        self.assertEqual(upload["with"]["path"], "${{ runner.temp }}/pack/tiles-design-4.pack")
        for pack, ok in ((b"pinned pack", True), (b"another pack", False)):
            root = Path(tempfile.mkdtemp())
            self.addCleanup(shutil.rmtree, root)
            (root / "work/scripts").mkdir(parents=True)
            (root / "temp/pack").mkdir(parents=True)
            (root / "temp/pack/tiles-design-4.pack").write_bytes(pack)
            pin = hashlib.sha256(b"pinned pack").hexdigest()
            (root / "work/scripts/design-pack.sha256").write_text(f"{pin}  tiles-design-4.pack\n")
            result = subprocess.run(
                ["sh", "-e", "-c", check["run"]],
                cwd=root / "work",
                env={"PATH": "/usr/bin:/bin", "RUNNER_TEMP": str(root / "temp"), "GITHUB_WORKSPACE": str(root / "work")},
                capture_output=True,
                text=True,
            )
            self.assertEqual(result.returncode == 0, ok, result.stdout + result.stderr)
            if not ok:
                self.assertIn("does not have the hash scripts/design-pack.sha256 pins", result.stdout)

    def test_the_fetch_leaves_the_pinned_pack_where_the_upload_reads_it(self):
        """The design-pack job's fetch step, run with a stub git whose `show` prints the pack, leaves
        the pinned pack at the upload step's path and fails on any other pack. The stub key is not a key."""
        pack_job = yaml_subset(self.WORKFLOW.read_text())["jobs"]["design-pack"]
        steps = {ReleaseDryRun.label(s): s for s in pack_job["steps"]}
        fetch = steps["Fetch design pack 4 and check it against its pinned hash (ADR-036)"]
        upload = pack_job["steps"][-1]
        self.assertTrue(upload["uses"].startswith("actions/upload-artifact@"))
        for served, ok in ((b"pinned pack", True), (b"another pack", False)):
            with self.subTest(served=served):
                root = Path(tempfile.mkdtemp())
                self.addCleanup(shutil.rmtree, root)
                (root / "bin").mkdir()
                (root / "work/scripts").mkdir(parents=True)
                (root / "temp").mkdir()
                (root / "served").write_bytes(served)
                pin = hashlib.sha256(b"pinned pack").hexdigest()
                (root / "work/scripts/design-pack.sha256").write_text(f"{pin}  tiles-design-4.pack\n")
                git = root / "bin/git"
                git.write_text(
                    "#!/bin/sh\n"
                    'if [ "$1" = init ]; then mkdir -p "$3"; exit 0; fi\n'
                    '[ "$1" = -C ] || exit 2\n'
                    "case $3 in\n"
                    "  fetch) exit 0 ;;\n"
                    f'  show) [ "$4" = FETCH_HEAD:packs/tiles-design-4.pack ] && exec cat "{root / "served"}" ;;\n'
                    "esac\n"
                    "exit 2\n"
                )
                ssh = root / "bin/ssh"
                ssh.write_text("#!/bin/sh\nexit 255\n")
                git.chmod(0o755)
                ssh.chmod(0o755)
                env = {
                    "PATH": f"{root / 'bin'}:/usr/bin:/bin",
                    "RUNNER_TEMP": str(root / "temp"),
                    "GITHUB_WORKSPACE": str(root / "work"),
                    "DESIGN_REPO": "tileshq/tiles-design",
                    "DESIGN_COMMIT": "c919b0f35674db96a93476372da6b6dd410c072b",
                    "DESIGN_DEPLOY_KEY": "not a key",
                }
                result = subprocess.run(["bash", "-e", "-c", fetch["run"]], cwd=root / "work", env=env, capture_output=True, text=True)
                self.assertEqual(result.returncode == 0, ok, result.stdout + result.stderr)
                if ok:
                    uploaded = Path(upload["with"]["path"].replace("${{ runner.temp }}", str(root / "temp")))
                    self.assertEqual(uploaded.read_bytes(), b"pinned pack")
                else:
                    self.assertIn("does not have the hash scripts/design-pack.sha256 pins", result.stdout)


class NightlyChannel(unittest.TestCase):
    """release.yml's nightly channel: scripts/nightly-gate.py decides, the nightly key signs, stable never sees one."""

    NOW = datetime.datetime(2026, 1, 2, 18, 0, tzinfo=datetime.timezone.utc)
    HEAD = "a" * 40
    # A push run on main whose Linux checks passed, the frame model among
    # them, with the macOS job and the job after them still running, as the
    # jobs API lists them.
    GREEN = [
        ("main gate", "success"),
        ("plan", "success"),
        ("licences and advisories", "success"),
        ("title and description", "skipped"),
        ("lint (Linux)", "success"),
        ("test (Linux)", "success"),
        ("release build", "success"),
        ("add-ons", "success"),
        ("secrets", "success"),
        ("fuzz", "success"),
        ("model tests", "success"),
        ("proofs", "success"),
        ("no network", "success"),
        ("frame model", "success"),
        ("lint and test (macOS)", "in_progress"),
        ("dispatch a nightly", "in_progress"),
    ]

    def jobs_with(self, **states) -> list[tuple[str, str]]:
        """GREEN with each named job's state changed; None takes it out."""
        jobs = [(name, states.get(name, state)) for name, state in self.GREEN]
        return [(name, state) for name, state in jobs if state is not None]

    def facts(self, **change) -> "nightly_gate.Facts":
        hours = lambda h: (self.NOW - datetime.timedelta(hours=h)).isoformat().replace("+00:00", "Z")  # noqa: E731
        base = dict(
            event="schedule",
            run_sha=self.HEAD,
            run_number=1480,
            now=self.NOW,
            head=self.HEAD,
            head_jobs=self.GREEN,
            releases=[
                {"tag_name": "v0.4.0", "draft": False, "prerelease": False, "published_at": hours(100)},
                {"tag_name": "v0.4.1-nightly.20260101.1400", "draft": False, "prerelease": True, "published_at": hours(7)},
                {"tag_name": "v0.4.1-nightly.20260101.1300", "draft": False, "prerelease": True, "published_at": hours(13)},
                {"tag_name": "v0.4.0-rc.1", "draft": False, "prerelease": True, "published_at": hours(200)},
            ],
            ahead_of_newest="ahead",
            last_failure=None,
            dispatched=[],
        )
        base.update(change)
        return nightly_gate.Facts(**base)

    def test_a_nightly_of_a_green_head_ahead_of_the_last_one_six_hours_on(self):
        out, why = nightly_gate.decide(self.facts())
        self.assertEqual(out, {"channel": "nightly", "tag": "v0.4.1-nightly.20260102.1480", "sha": self.HEAD, "previous": "v0.4.1-nightly.20260101.1400"}, why)
        # The tag reads as a nightly to Tiles' own parser rules: X.Y.Z, 8 digits of date, the run.
        self.assertTrue(nightly_gate.is_nightly(out["tag"]))
        # With no nightly yet, the first one has no notes start.
        first, _ = nightly_gate.decide(self.facts(releases=self.facts().releases[:1], ahead_of_newest=None))
        self.assertEqual(first["previous"], "")
        self.assertEqual(first["tag"], "v0.4.1-nightly.20260102.1480")
        # With no release at all, the base is 0.0.1.
        bare, _ = nightly_gate.decide(self.facts(releases=[], ahead_of_newest=None))
        self.assertEqual(bare["tag"], "v0.0.1-nightly.20260102.1480")

    def test_each_reason_to_wait_makes_nothing(self):
        hours = lambda h: self.NOW - datetime.timedelta(hours=h)  # noqa: E731
        recent = self.facts().releases[:1] + [{"tag_name": "v0.4.1-nightly.20260102.1470", "draft": False, "prerelease": True, "published_at": hours(5).isoformat()}]
        cases = {
            "a push": dict(event="push"),
            "main moved": dict(head="b" * 40),
            "no CI run on push": dict(head_jobs=None),
            "the Linux tests still running": dict(head_jobs=self.jobs_with(**{"test (Linux)": "in_progress"})),
            "the Linux tests red": dict(head_jobs=self.jobs_with(**{"test (Linux)": "failure"})),
            "lint cancelled": dict(head_jobs=self.jobs_with(**{"lint (Linux)": "cancelled"})),
            "fuzz red": dict(head_jobs=self.jobs_with(fuzz="failure")),
            "fuzz queued": dict(head_jobs=self.jobs_with(fuzz="queued")),
            # A job is listed only once the jobs it needs finished.
            "no network not listed yet": dict(head_jobs=self.jobs_with(**{"no network": None})),
            "no fuzz job listed": dict(head_jobs=self.jobs_with(fuzz=None)),
            "the macOS tests already failed": dict(head_jobs=self.jobs_with(**{"lint and test (macOS)": "failure"})),
            "the frame model still running": dict(head_jobs=self.jobs_with(**{"frame model": "in_progress"})),
            "the frame model failed": dict(head_jobs=self.jobs_with(**{"frame model": "failure"})),
            "nothing new": dict(ahead_of_newest="identical"),
            "behind": dict(ahead_of_newest="behind"),
            "a nightly under 6 h old": dict(releases=recent),
            "a failure under 6 h ago": dict(last_failure=hours(5)),
            # GitHub's run statuses short of completed, for a merge's dispatch still building.
            **{f"a dispatched run {status}": dict(dispatched=[("https://github.com/tileshq/tiles/actions/runs/7", status)]) for status in ("queued", "waiting", "pending", "requested", "in_progress")},
            "a run number that sorts lower": dict(run_number=1, releases=recent[:1] + [{"tag_name": "v0.4.1-nightly.20260102.1470", "draft": False, "prerelease": True, "published_at": hours(7).isoformat()}]),
        }
        for name, change in cases.items():
            with self.subTest(name):
                out, why = nightly_gate.decide(self.facts(**change))
                self.assertIsNone(out, why)
                self.assertTrue(why)
        # A dispatch skips only the gap, for a hotfix, and is never held by another dispatch.
        for change in (dict(releases=recent), dict(last_failure=hours(1)), dict(dispatched=[("https://github.com/tileshq/tiles/actions/runs/7", "in_progress")])):
            out, why = nightly_gate.decide(self.facts(event="workflow_dispatch", **change))
            self.assertIsNotNone(out, why)
        for change in (dict(head_jobs=self.jobs_with(**{"test (Linux)": "failure"})), dict(ahead_of_newest="identical")):
            self.assertIsNone(nightly_gate.decide(self.facts(event="workflow_dispatch", **change))[0])
        # Exactly 6 h is old enough; a draft nightly does not count.
        self.assertIsNotNone(nightly_gate.decide(self.facts(last_failure=hours(6)))[0])
        drafted = self.facts().releases[:1] + [{"tag_name": "v0.4.1-nightly.20260102.1479", "draft": True, "prerelease": True, "published_at": hours(1).isoformat()}]
        self.assertEqual(nightly_gate.decide(self.facts(releases=drafted, ahead_of_newest=None))[0]["previous"], "")

    def test_a_nightly_waits_for_the_linux_checks_not_the_macos_job(self):
        # A job skipped whole, as the main gate skips them on a tree its pull request passed,
        # is listed by its name unexpanded.
        skipped = [
            (name, "skipped")
            for name in (
                "lint (${{ matrix.system.name }})", "test (${{ matrix.system.name }})", "release build", "no network", "add-ons",
                "secrets", "fuzz", "model tests", "proofs", "lint and test (macOS)", "frame model",
            )
        ]
        builds = {
            "the macOS job still running": self.GREEN,
            "the macOS job passed": self.jobs_with(**{"lint and test (macOS)": "success"}),
            "the macOS job cancelled for want of a runner": self.jobs_with(**{"lint and test (macOS)": "cancelled"}),
            "the heavy jobs skipped by the main gate": [("main gate", "success"), ("plan", "success"), ("licences and advisories", "success"), *skipped],
        }
        for name, jobs in builds.items():
            with self.subTest(name):
                out, why = nightly_gate.decide(self.facts(event="workflow_dispatch", head_jobs=jobs))
                self.assertIsNotNone(out, why)
        # Every check names a job, or the legs of one, of ci.yml.
        for check in nightly_gate.NIGHTLY_CHECKS + nightly_gate.AFTER_CHECKS:
            self.assertTrue([name for name, _ in self.GREEN if nightly_gate.named(name, check)], check)
        self.assertFalse(nightly_gate.named("lint and test (macOS)", "lint ("))

    def test_a_nightly_whose_macos_job_failed_is_named_bad(self):
        self.assertEqual(nightly_gate.failed_after(self.GREEN), [])
        jobs = self.jobs_with(**{"lint and test (macOS)": "failure", "test (Linux)": "failure", "frame model": "failure"})
        failed = nightly_gate.failed_after(jobs)
        self.assertEqual(failed, ["lint and test (macOS)"])
        # A failed Linux check holds the nightly back instead, so it never makes one bad.
        self.assertEqual(nightly_gate.failed_after(self.jobs_with(**{"frame model": "failure"})), [])
        self.assertEqual(nightly_gate.failed_after(self.jobs_with(**{"lint and test (macOS)": "cancelled"})), [])
        # A macOS job that ran past its time limit, which ci_jobs lists as timed out, is a failure too.
        self.assertEqual(nightly_gate.failed_after(self.jobs_with(**{"lint and test (macOS)": nightly_gate.TIMED_OUT})), ["lint and test (macOS)"])
        out, why = nightly_gate.decide(self.facts(event="workflow_dispatch", head_jobs=self.jobs_with(**{"lint and test (macOS)": nightly_gate.TIMED_OUT})))
        self.assertIsNone(out, why)
        releases = [
            {"tag_name": "v0.4.1-nightly.20260102.1480", "draft": False, "prerelease": True, "target_commitish": self.HEAD},
            {"tag_name": "v0.4.1-nightly.20260102.1481", "draft": False, "prerelease": True, "target_commitish": self.HEAD},
            {"tag_name": "v0.4.1-nightly.20260102.1479", "draft": False, "prerelease": True, "target_commitish": "b" * 40},
            {"tag_name": "v0.4.1-nightly.20260102.1478", "draft": True, "prerelease": True, "target_commitish": self.HEAD},
            {"tag_name": "v0.4.0", "draft": False, "prerelease": False, "target_commitish": self.HEAD},
        ]
        # Only a published nightly of that commit that no release promotes.
        self.assertEqual(nightly_gate.bad(releases, self.HEAD, failed, {"v0.4.1-nightly.20260102.1481"}), ["v0.4.1-nightly.20260102.1480"])
        self.assertEqual(nightly_gate.bad(releases, self.HEAD, [], set()), [])
        notes = nightly_gate.bad_notes(failed, "https://github.com/tileshq/tiles/actions/runs/1")
        self.assertTrue(notes.startswith("BAD: lint and test (macOS) failed"), notes)
        self.assertIn("https://github.com/tileshq/tiles/actions/runs/1", notes)
        self.assertIn("superseded by the next nightly", notes)
        self.assertNotIn("\t", notes)
        self.assertNotIn("\n", notes)

    def test_the_order_puts_a_nightly_below_its_release(self):
        order = ["v0.4.0", "v0.4.1-nightly.20260101.9", "v0.4.1-nightly.20260102.10", "v0.4.1-nightly.20260102.1234", "v0.4.1", "v0.4.2-nightly.20260101.1"]
        self.assertEqual(sorted(order, key=nightly_gate.version), order)
        for bad in ("v0.4.1-rc.1", "v0.4.1-nightly.2026010.1", "0.4.1", "v0.4.1-nightly.20260102.1.2"):
            self.assertIsNone(nightly_gate.version(bad), bad)

    def promotion(self, **change) -> "nightly_gate.Promotion":
        base = dict(
            event="push",
            tag="v0.4.1",
            run_sha=self.HEAD,
            annotated=True,
            message="Promotes v0.4.1-nightly.20260106.1480; run here as tiles 0.4.1-nightly.20260106.1480 on 2026-01-07\n",
            tagged=self.HEAD,
            nightly={"draft": False, "prerelease": True},
            nightly_sha=self.HEAD,
        )
        base.update(change)
        return nightly_gate.Promotion(**base)

    def test_a_release_only_promotes_a_published_nightly_of_its_own_commit(self):
        out, why = nightly_gate.promoted(self.promotion(), pinned=True)
        self.assertEqual(out, {"channel": "stable", "tag": "v0.4.1", "sha": self.HEAD, "previous": ""}, why)
        cases = {
            "a dispatch": dict(event="workflow_dispatch"),
            "a nightly's tag": dict(tag="v0.4.1-nightly.20260106.1480"),
            "an rc tag": dict(tag="v0.4.1-rc.1"),
            "a lightweight tag": dict(annotated=False, message=""),
            "no nightly named": dict(message="Release 0.4.1"),
            "a release named": dict(message="Promotes v0.4.0"),
            "a pulled nightly": dict(nightly=None),
            "a draft nightly": dict(nightly={"draft": True, "prerelease": True}),
            "a release, not a prerelease": dict(nightly={"draft": False, "prerelease": False}),
            "another commit": dict(nightly_sha="b" * 40),
            "the run at another commit": dict(run_sha="b" * 40),
            "not newer": dict(tag="v0.4.0"),
        }
        for name, change in cases.items():
            with self.subTest(name):
                out, why = nightly_gate.promoted(self.promotion(**change), pinned=True)
                self.assertIsNone(out, why)
                self.assertTrue(why)

    def test_until_a_nightly_key_is_pinned_any_plain_release_tag_releases(self):
        """With install.sh's nightly_signing_key empty no nightly can ship, so v0.4.1 or a hotfix
        releases as before ADR-229: plain or annotated, with no Promotes message."""
        for name, change in {
            "a lightweight tag": dict(annotated=False, message="", nightly=None, nightly_sha=None),
            "an annotated tag with any message": dict(message="Release 0.4.1\n", nightly=None, nightly_sha=None),
        }.items():
            with self.subTest(name):
                out, why = nightly_gate.promoted(self.promotion(**change), pinned=False)
                self.assertEqual(out, {"channel": "stable", "tag": "v0.4.1", "sha": self.HEAD, "previous": ""}, why)
                self.assertIsNone(nightly_gate.promoted(self.promotion(**change), pinned=True)[0])
        # Still only a pushed vX.Y.Z tag.
        for change in (dict(event="workflow_dispatch"), dict(tag="v0.4.1-rc.1"), dict(tag="v0.4.1-nightly.20260106.1480")):
            self.assertIsNone(nightly_gate.promoted(self.promotion(**change), pinned=False)[0], change)

    def test_prune_keeps_the_newest_twenty_and_any_a_release_promotes(self):
        releases = [{"tag_name": f"v0.4.1-nightly.202601{d:02d}.{d}", "prerelease": True} for d in range(1, 26)]
        releases += [{"tag_name": "v0.4.0", "prerelease": False}, {"tag_name": "v0.3.0-rc.1", "prerelease": True}]
        gone = nightly_gate.prune(releases, {"v0.4.1-nightly.20260102.2"})
        self.assertEqual(gone, ["v0.4.1-nightly.20260105.5", "v0.4.1-nightly.20260104.4", "v0.4.1-nightly.20260103.3", "v0.4.1-nightly.20260101.1"])
        self.assertEqual(nightly_gate.prune(releases[:20], set()), [])

    def test_the_gate_reads_github_and_writes_its_outputs(self):
        """nightly-gate.py nightly and stable, end to end, against a stub gh answering as GitHub's API does."""
        now = datetime.datetime.now(datetime.timezone.utc)
        stamp = lambda h: (now - datetime.timedelta(hours=h)).strftime("%Y-%m-%dT%H:%M:%SZ")  # noqa: E731
        answers = {
            "repos/tileshq/tiles/commits/main": {"sha": self.HEAD},
            f"repos/tileshq/tiles/actions/workflows/ci.yml/runs?branch=main&event=push&head_sha={self.HEAD}&per_page=20": {"workflow_runs": [
                {"id": 9009, "run_number": 9, "status": "completed", "conclusion": "failure", "html_url": "https://github.com/tileshq/tiles/actions/runs/9009"},
                {"id": 9010, "run_number": 10, "status": "in_progress", "conclusion": None, "html_url": "https://github.com/tileshq/tiles/actions/runs/9010"},
            ]},
            # The newest run's jobs, in two pages; its macOS job still runs.
            "repos/tileshq/tiles/actions/runs/9010/jobs?filter=latest&per_page=100&page=1": {"total_count": len(self.GREEN), "jobs": [
                {"name": name, "status": "completed" if state in ("success", "skipped", "failure") else state, "conclusion": state if state in ("success", "skipped", "failure") else None}
                for name, state in self.GREEN[:10]
            ]},
            "repos/tileshq/tiles/actions/runs/9010/jobs?filter=latest&per_page=100&page=2": {"total_count": len(self.GREEN), "jobs": [
                {"name": name, "status": "completed" if state in ("success", "skipped", "failure") else state, "conclusion": state if state in ("success", "skipped", "failure") else None}
                for name, state in self.GREEN[10:]
            ]},
            "repos/tileshq/tiles/releases?per_page=100": [
                {"tag_name": "v0.4.0", "draft": False, "prerelease": False, "published_at": stamp(90), "target_commitish": "main"},
                {"tag_name": "v0.4.1-nightly.20260101.7", "draft": False, "prerelease": True, "published_at": stamp(8), "target_commitish": self.HEAD},
            ],
            f"repos/tileshq/tiles/compare/v0.4.1-nightly.20260101.7...{self.HEAD}": {"status": "ahead"},
            "repos/tileshq/tiles/actions/workflows/release.yml/runs?status=failure&per_page=30": {"workflow_runs": [
                {"event": "push", "run_started_at": stamp(1), "created_at": stamp(1)},
                {"event": "schedule", "run_started_at": stamp(7), "created_at": stamp(7)},
            ]},
            # A merge's dispatched nightly that already finished.
            "repos/tileshq/tiles/actions/workflows/release.yml/runs?event=workflow_dispatch&per_page=30": {"workflow_runs": [
                {"id": 7007, "event": "workflow_dispatch", "status": "completed", "conclusion": "success", "html_url": "https://github.com/tileshq/tiles/actions/runs/7007"},
            ]},
            "repos/tileshq/tiles/git/ref/tags/v0.4.1": {"object": {"type": "tag", "sha": "t" * 40}},
            "repos/tileshq/tiles/git/ref/tags/v0.4.0": {"object": {"type": "commit", "sha": "d" * 40}},
            f"repos/tileshq/tiles/git/tags/{'t' * 40}": {"message": "Promotes v0.4.1-nightly.20260101.7; run here\n", "object": {"sha": self.HEAD}},
            "repos/tileshq/tiles/releases/tags/v0.4.1-nightly.20260101.7": {"draft": False, "prerelease": True},
            "repos/tileshq/tiles/git/ref/tags/v0.4.1-nightly.20260101.7": {"object": {"type": "commit", "sha": self.HEAD}},
        }
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        (root / "bin").mkdir()
        (root / "answers.json").write_text(json.dumps(answers))
        gh = root / "bin/gh"
        gh.write_text(
            f"#!{sys.executable}\nimport json, sys\n"
            f"answers = json.load(open({str(root / 'answers.json')!r}))\n"
            "path = sys.argv[-1]\n"
            f"open({str(root / 'gh.log')!r}, 'a').write(path + '\\n')\n"
            "if sys.argv[1:3] != ['api', '-H'] or path not in answers:\n    sys.exit('gh: not found: ' + path)\n"
            "print(json.dumps(answers[path]))\n"
        )
        gh.chmod(0o755)

        runs = iter(range(100))
        # The gate runs beside the tagged commit's install.sh, which pins no key, as install.sh
        # ships today; the pin that counts is main's, which GitHub's contents API gives base64-encoded.
        installer = (HERE / "install.sh").read_text()
        (root / "scripts").mkdir()
        shutil.copy(HERE / "nightly-gate.py", root / "scripts")
        (root / "scripts/install.sh").write_text(re.sub(r"(?m)^nightly_signing_key='.*'$", "nightly_signing_key=''", installer))
        main_install_sh = "repos/tileshq/tiles/contents/scripts/install.sh?ref=main"

        def pin(key: str | None) -> None:
            answers.pop(main_install_sh, None)
            if key is not None:
                text = re.sub(r"(?m)^nightly_signing_key='.*'$", f"nightly_signing_key='{key}'", installer)
                encoded = base64.encodebytes(text.encode()).decode()
                answers[main_install_sh] = {"type": "file", "encoding": "base64", "path": "scripts/install.sh", "content": encoded}
            (root / "answers.json").write_text(json.dumps(answers))
            (root / "gh.log").unlink(missing_ok=True)

        def gate(command: str, **env) -> tuple[subprocess.CompletedProcess, str]:
            out = root / f"out-{next(runs)}"
            result = subprocess.run(
                [sys.executable, str(root / "scripts/nightly-gate.py"), *command.split()],
                env={"PATH": f"{root / 'bin'}:/usr/bin:/bin", "GITHUB_REPOSITORY": "tileshq/tiles", "GITHUB_SHA": self.HEAD,
                     "GITHUB_RUN_NUMBER": "1480", "GITHUB_OUTPUT": str(out), **env},
                capture_output=True,
                text=True,
            )
            return result, out.read_text() if out.exists() else ""

        pin("ssh-ed25519 AAAAnot-a-real-key tiles-nightly")
        result, out = gate("nightly", GITHUB_EVENT_NAME="schedule")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(out, f"channel=nightly\ntag=v0.4.1-nightly.{now:%Y%m%d}.1480\nsha={self.HEAD}\nprevious=v0.4.1-nightly.20260101.7\n", result.stdout)
        # While that dispatched run is still building, a tick makes nothing; a dispatch still builds.
        dispatched = answers["repos/tileshq/tiles/actions/workflows/release.yml/runs?event=workflow_dispatch&per_page=30"]["workflow_runs"][0]
        dispatched.update(status="in_progress", conclusion=None)
        (root / "answers.json").write_text(json.dumps(answers))
        result, out = gate("nightly", GITHUB_EVENT_NAME="schedule")
        self.assertEqual((result.returncode, out), (0, "channel=\ntag=\nsha=\nprevious=\n"), result.stderr)
        self.assertIn("https://github.com/tileshq/tiles/actions/runs/7007 is in_progress", result.stdout)
        result, out = gate("nightly", GITHUB_EVENT_NAME="workflow_dispatch")
        self.assertEqual(out, f"channel=nightly\ntag=v0.4.1-nightly.{now:%Y%m%d}.1480\nsha={self.HEAD}\nprevious=v0.4.1-nightly.20260101.7\n", result.stdout + result.stderr)
        dispatched.update(status="completed", conclusion="success")
        (root / "answers.json").write_text(json.dumps(answers))
        result, out = gate("nightly", GITHUB_EVENT_NAME="schedule", GITHUB_SHA="c" * 40)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(out, "channel=\ntag=\nsha=\nprevious=\n")
        self.assertIn("main moved", result.stdout)
        result, out = gate("stable", GITHUB_EVENT_NAME="push", GITHUB_REF_NAME="v0.4.1")
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        self.assertEqual(out, f"channel=stable\ntag=v0.4.1\nsha={self.HEAD}\nprevious=\n")
        result, out = gate("stable", GITHUB_EVENT_NAME="push", GITHUB_REF_NAME="v0.4.2")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(out, "")
        self.assertIn("gh: not found", result.stderr)
        # A plain tag promotes nothing, so with main pinning a key it makes no release, though
        # the tagged commit's own install.sh pins none.
        result, out = gate("stable", GITHUB_EVENT_NAME="push", GITHUB_REF_NAME="v0.4.0", GITHUB_SHA="d" * 40)
        self.assertEqual((result.returncode, out), (1, ""), result.stdout)
        self.assertIn("::error::v0.4.0 is not an annotated tag", result.stdout)
        result, _ = gate("prune", GITHUB_EVENT_NAME="schedule")
        self.assertEqual((result.returncode, result.stdout), (0, ""), result.stderr)
        # While the head's macOS job runs, no nightly of it is bad; once it failed, the one
        # nightly of it is, with notes that name the job and the CI run.
        result, _ = gate(f"bad {self.HEAD}", GITHUB_EVENT_NAME="push")
        self.assertEqual((result.returncode, result.stdout), (0, ""), result.stderr)
        jobs = answers["repos/tileshq/tiles/actions/runs/9010/jobs?filter=latest&per_page=100&page=2"]["jobs"]
        macos = next(job for job in jobs if job["name"] == "lint and test (macOS)")
        macos.update(status="completed", conclusion="failure")
        (root / "answers.json").write_text(json.dumps(answers))
        result, out = gate("nightly", GITHUB_EVENT_NAME="workflow_dispatch")
        self.assertEqual(out, "channel=\ntag=\nsha=\nprevious=\n", result.stdout)
        self.assertIn("lint and test (macOS) failed", result.stdout)
        result, _ = gate(f"bad {self.HEAD}", GITHUB_EVENT_NAME="push")
        self.assertEqual(result.returncode, 0, result.stderr)
        tag, notes = result.stdout.rstrip("\n").split("\t")
        self.assertEqual(tag, "v0.4.1-nightly.20260101.7")
        self.assertEqual(notes, nightly_gate.bad_notes(["lint and test (macOS)"], "https://github.com/tileshq/tiles/actions/runs/9010"))
        result, _ = gate("bad not-a-sha", GITHUB_EVENT_NAME="push")
        self.assertEqual(result.returncode, 64)
        # A macOS job that ran past its time limit, which GitHub concludes cancelled with a runner,
        # and the whole run cancelled with it (run 51273277105, 23 Dec: 45m18s on a 45-minute
        # limit), holds the gate and marks the nightly bad like a failure. A cancel for want of a
        # runner (runner_id 0) and one by a newer push, which comes before the limit, do neither.
        ci_run = answers[f"repos/tileshq/tiles/actions/workflows/ci.yml/runs?branch=main&event=push&head_sha={self.HEAD}&per_page=20"]["workflow_runs"][1]
        limit = nightly_gate.AFTER_TIMEOUT_MINUTES
        for name, runner, minutes, run_conclusion, marked in (
            ("timed out, run unfinished", 1000026304, limit + 0.3, None, True),
            ("timed out, run concluded cancelled as GitHub does", 1000026304, limit + 0.3, "cancelled", True),
            ("cancelled for want of a runner", 0, 15, "failure", False),
            ("cancelled with no runner listed", None, 15, None, False),
            ("cancelled by a newer push", 1000026304, limit - 1, "cancelled", False),
        ):
            with self.subTest(name):
                end = datetime.datetime(2026, 1, 1, 12, 0, tzinfo=datetime.timezone.utc)
                start = end - datetime.timedelta(minutes=minutes)
                macos.update(status="completed", conclusion="cancelled", runner_id=runner,
                             started_at=start.strftime("%Y-%m-%dT%H:%M:%SZ"), completed_at=end.strftime("%Y-%m-%dT%H:%M:%SZ"))
                ci_run.update(status="completed" if run_conclusion else "in_progress", conclusion=run_conclusion)
                (root / "answers.json").write_text(json.dumps(answers))
                result, out = gate("nightly", GITHUB_EVENT_NAME="workflow_dispatch")
                self.assertEqual(result.returncode, 0, result.stderr)
                if marked:
                    self.assertEqual(out, "channel=\ntag=\nsha=\nprevious=\n", result.stdout)
                    self.assertIn("lint and test (macOS) failed", result.stdout)
                else:
                    self.assertTrue(out.startswith("channel=nightly\n"), result.stdout)
                result, _ = gate(f"bad {self.HEAD}", GITHUB_EVENT_NAME="push")
                self.assertEqual(result.returncode, 0, result.stderr)
                if marked:
                    self.assertEqual(result.stdout, f"v0.4.1-nightly.20260101.7\t{nightly_gate.bad_notes(['lint and test (macOS)'], 'https://github.com/tileshq/tiles/actions/runs/9010')}\n")
                else:
                    self.assertEqual(result.stdout, "")
        for key in ("runner_id", "started_at", "completed_at"):
            macos.pop(key)
        ci_run.update(status="in_progress", conclusion=None)
        macos.update(status="in_progress", conclusion=None)
        (root / "answers.json").write_text(json.dumps(answers))
        # With main pinning no key, as install.sh ships today: no nightly, with a notice, and a plain
        # tag releases from the event alone, with main's install.sh the one read.
        pin("")
        for event in ("schedule", "workflow_dispatch"):
            result, out = gate("nightly", GITHUB_EVENT_NAME=event)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(out, "channel=\ntag=\nsha=\nprevious=\n")
            self.assertEqual(result.stdout, "::notice::install.sh on main pins no nightly key, so no nightly is published\n")
        (root / "gh.log").unlink()
        for tag, sha in (("v0.4.0", "d" * 40), ("v0.4.3", "e" * 40)):
            result, out = gate("stable", GITHUB_EVENT_NAME="push", GITHUB_REF_NAME=tag, GITHUB_SHA=sha)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual(out, f"channel=stable\ntag={tag}\nsha={sha}\nprevious=\n")
        self.assertEqual((root / "gh.log").read_text(), f"{main_install_sh}\n" * 2)
        result, out = gate("stable", GITHUB_EVENT_NAME="push", GITHUB_REF_NAME="v0.4.1-rc.1")
        self.assertEqual((result.returncode, out), (1, ""), result.stdout)
        # When main's install.sh cannot be read, the gate says so in one line and makes nothing.
        pin(None)
        for command, event, ref in (("stable", "push", "v0.4.0"), ("nightly", "schedule", "")):
            result, out = gate(command, GITHUB_EVENT_NAME=event, GITHUB_REF_NAME=ref)
            self.assertEqual((result.returncode, out), (1, ""), result.stdout)
            self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)
            self.assertTrue(result.stdout.startswith("::error::cannot read scripts/install.sh on main to see whether it pins a nightly key: "), result.stdout)

    def test_promote_tags_only_a_published_signed_nightly_on_main_that_ran_here(self):
        """scripts/promote-nightly.sh against a throwaway origin, a stub tiles and a stub gh."""
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        nightly = "v0.4.1-nightly.20260106.1480"
        git = lambda *a, cwd=root / "clone": subprocess.run(["git", *a], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()  # noqa: E731
        for key in ("nightly", "other"):
            subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", key, "-f", str(root / key)], check=True, capture_output=True)
        subprocess.run(["git", "init", "-q", "--bare", "-b", "main", str(root / "origin.git")], check=True)
        subprocess.run(["git", "clone", "-q", str(root / "origin.git"), str(root / "clone")], check=True, capture_output=True)
        # The clone's own settings, so no hook or identity of the machine running the test applies.
        (root / "no-hooks").mkdir()
        settings = (("user.name", "t"), ("user.email", "t@example.invalid"), ("commit.gpgsign", "false"), ("tag.gpgsign", "false"), ("core.hooksPath", str(root / "no-hooks")))
        for k, v in settings:
            git("config", k, v)
        (root / "clone/scripts").mkdir()
        (root / "clone/scripts/install.sh").write_text(f"nightly_signing_key='{(root / 'nightly.pub').read_text().strip()}'\n")
        git("add", ".")
        git("commit", "-q", "-m", "one")
        git("tag", nightly)
        git("push", "-q", "origin", "HEAD:refs/heads/main", nightly)
        git("checkout", "-q", "-b", "side")
        git("commit", "-q", "--allow-empty", "-m", "off main")
        git("tag", "v0.4.1-nightly.20260106.1481")
        git("push", "-q", "origin", "v0.4.1-nightly.20260106.1481")
        sums = root / "assets"
        sums.mkdir()
        (sums / "SHA256SUMS").write_text("x  tiles\n")

        def sign(key: str):
            (sums / "SHA256SUMS.sig").unlink(missing_ok=True)
            subprocess.run(["ssh-keygen", "-q", "-Y", "sign", "-f", str(root / key), "-n", "tiles-nightly", str(sums / "SHA256SUMS")], check=True, capture_output=True)

        bin_ = root / "bin"
        bin_.mkdir()
        (bin_ / "tiles").write_text('#!/bin/sh\necho "$STUB_VERSION"\n')
        (bin_ / "gh").write_text(
            "#!/bin/sh\ncase \"$1 $2\" in\n"
            "  'release view') [ -n \"$STUB_STATE\" ] || exit 1; echo \"$STUB_STATE\" ;;\n"
            f"  'release download') while [ $# -gt 0 ]; do [ \"$1\" = --dir ] && dir=\"$2\"; shift; done; cp {sums}/SHA256SUMS {sums}/SHA256SUMS.sig \"$dir\" ;;\n"
            "  *) exit 2 ;;\nesac\n"
        )
        for f in ("tiles", "gh"):
            (bin_ / f).chmod(0o755)

        def promote(tag: str, release: str, **env) -> subprocess.CompletedProcess:
            full = {"PATH": f"{bin_}:/usr/bin:/bin", "HOME": str(root), "STUB_VERSION": f"tiles {tag[1:]}", "STUB_STATE": "false true", **env}
            return subprocess.run(["sh", str(HERE / "promote-nightly.sh"), tag, release], cwd=root / "clone", env=full, capture_output=True, text=True)

        sign("nightly")
        refusals = {
            "not a nightly tag": (("v0.4.0", "v0.4.1"), {}, "is not a nightly tag"),
            "not vX.Y.Z": ((nightly, "v0.4.1-rc.1"), {}, "is not vX.Y.Z"),
            "not newer": ((nightly, "v0.4.0"), {}, "is not newer than"),
            "another build ran here": ((nightly, "v0.4.1"), {"STUB_VERSION": "tiles 0.4.0"}, "tiles --version prints"),
            "pulled": ((nightly, "v0.4.1"), {"STUB_STATE": ""}, "a pulled nightly cannot be promoted"),
            "a draft": ((nightly, "v0.4.1"), {"STUB_STATE": "true true"}, "is not a published prerelease"),
            "not a prerelease": ((nightly, "v0.4.1"), {"STUB_STATE": "false false"}, "is not a published prerelease"),
            "off main": (("v0.4.1-nightly.20260106.1481", "v0.4.1"), {}, "is not on main"),
        }
        for name, (args, env, words) in refusals.items():
            with self.subTest(name):
                result = promote(*args, **env)
                self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                self.assertIn(words, result.stderr)
        sign("other")
        result = promote(nightly, "v0.4.1")
        self.assertEqual(result.returncode, 1)
        self.assertIn("is not signed by the Tiles nightly key", result.stderr)
        # The pin that counts is main's on the remote, as the release gate reads it. With main
        # pinning no key there is nothing to promote, though this checkout pins one.
        sign("nightly")
        pinned = (root / "clone/scripts/install.sh").read_text()
        git("fetch", "-q", "origin", "main")
        git("checkout", "-q", "-B", "mainline", "FETCH_HEAD")
        (root / "clone/scripts/install.sh").write_text("nightly_signing_key=''\n")
        git("commit", "-q", "-am", "unpin")
        git("push", "-q", "origin", "HEAD:refs/heads/main")
        git("checkout", "-q", "side")
        self.assertEqual((root / "clone/scripts/install.sh").read_text(), pinned)
        result = promote(nightly, "v0.4.1", TILES_PROMOTE_DRY_RUN="1")
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn("install.sh on main pins no nightly key", result.stderr)
        # With main pinning it, a checkout that pins none, or another key, does not decide.
        git("checkout", "-q", "mainline")
        (root / "clone/scripts/install.sh").write_text(pinned)
        git("commit", "-q", "-am", "pin")
        git("push", "-q", "origin", "HEAD:refs/heads/main")
        git("checkout", "-q", "side")
        (root / "clone/scripts/install.sh").write_text(f"nightly_signing_key='{(root / 'other.pub').read_text().strip()}'\n")
        result = promote(nightly, "v0.4.1", TILES_PROMOTE_DRY_RUN="1")
        self.assertEqual(result.returncode, 0, result.stderr)
        (root / "clone/scripts/install.sh").write_text("nightly_signing_key=''\n")
        result = promote(nightly, "v0.4.1", TILES_PROMOTE_DRY_RUN="1")
        self.assertEqual(result.returncode, 0, result.stderr)
        git("checkout", "-q", "--", "scripts/install.sh")
        result = promote(nightly, "v0.4.1", TILES_PROMOTE_DRY_RUN="1")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("would tag v0.4.1", result.stdout)
        self.assertEqual(git("ls-remote", "--tags", "origin", "v0.4.1"), "")
        result = promote(nightly, "v0.4.1")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(git("cat-file", "-t", "v0.4.1", cwd=root / "origin.git"), "tag")
        self.assertEqual(git("rev-parse", "v0.4.1^{commit}", cwd=root / "origin.git"), git("rev-parse", f"{nightly}^{{commit}}", cwd=root / "origin.git"))
        message = git("tag", "-l", "--format=%(contents)", "v0.4.1", cwd=root / "origin.git")
        self.assertRegex(message, rf"^Promotes {re.escape(nightly)}; run here as tiles 0\.4\.1-nightly\.20260106\.1480 on \d{{4}}-\d{{2}}-\d{{2}}$")
        # The release workflow's gate reads that message as a promotion of the nightly.
        self.assertEqual(nightly_gate.PROMOTES.match(message)[1], nightly)
        result = promote(nightly, "v0.4.1")
        self.assertEqual(result.returncode, 1)
        self.assertIn("is a tag already", result.stderr)

    def jobs(self) -> dict:
        return yaml_subset((HERE.parent / ".github/workflows/release.yml").read_text())

    def test_the_workflow_runs_a_nightly_on_a_schedule_or_dispatch_and_a_release_on_a_plain_tag(self):
        doc = self.jobs()
        self.assertEqual(doc["on"]["push"], {"tags": ["v*", "!v*-*"]})
        self.assertEqual(doc["on"]["schedule"], [{"cron": "8,38 * * * *"}])
        self.assertEqual(doc["on"]["workflow_dispatch"]["inputs"]["channel"]["options"], ["nightly"])
        self.assertEqual(doc["concurrency"]["cancel-in-progress"], False)
        # A group keeps one pending run and a newer one replaces it, so a schedule tick must never
        # share a group with a dispatch, and neither with a release.
        prefix, expression = doc["concurrency"]["group"].split("${{ ", 1)
        groups = {event: prefix + github_expression("${{ " + expression, {}, {"github.event_name": event}) for event in ("push", "schedule", "workflow_dispatch")}
        self.assertEqual(len(set(groups.values())), 3, groups)
        self.assertTrue(all(g.startswith("release-") for g in groups.values()), groups)
        jobs = doc["jobs"]
        gate = jobs["gate"]
        context = lambda event: {"github.repository": "tileshq/tiles", "github.event_name": event}  # noqa: E731
        cases = [
            ({"PUBLIC": "true"}, "schedule", True),
            ({"PUBLIC": "true", "PAUSE_NIGHTLY": "true"}, "schedule", False),
            ({"PUBLIC": "true", "PAUSE_NIGHTLY": "false"}, "schedule", True),
            ({"PUBLIC": "true", "PAUSE_NIGHTLY": "true"}, "workflow_dispatch", True),
            ({"PUBLIC": "true", "PAUSE_NIGHTLY": "true"}, "push", True),
            ({}, "schedule", False),
            ({}, "push", False),
        ]
        for variables, event, runs in cases:
            self.assertEqual(github_job_runs(gate["if"], variables, context(event)), runs, (variables, event))
        self.assertFalse(github_job_runs(gate["if"], {"PUBLIC": "true"}, {"github.repository": "someone/tiles", "github.event_name": "schedule"}))
        self.assertEqual(gate["permissions"], {"contents": "read", "actions": "read"})
        self.assertNotIn("environment", gate)
        # Each secret-holding job deploys to the channel's environment, and only main may deploy to `nightly`.
        for name in ("preflight", "design-pack", "sign"):
            for channel, environment in (("nightly", "nightly"), ("stable", "release")):
                self.assertEqual(github_expression(jobs[name]["environment"], {}, {"needs.gate.outputs.channel": channel}), environment, name)
        self.assertEqual(jobs["publish-nightly"]["environment"], "nightly")
        for name in ("publish", "bump-formula"):
            self.assertEqual(jobs[name]["environment"], "release")
        # A nightly makes no bottle, package or formula: bottle-tag runs only for a release,
        # and package, publish and bump-formula wait on it.
        self.assertEqual(jobs["bottle-tag"]["if"], "needs.gate.outputs.channel == 'stable'")
        self.assertIn("bottle-tag", jobs["package"]["needs"])
        self.assertEqual(jobs["publish"]["needs"], "package")
        self.assertEqual(jobs["publish-nightly"]["if"], "needs.gate.outputs.channel == 'nightly'")
        self.assertEqual(jobs["prune-nightly"]["needs"], ["gate", "publish-nightly"])
        self.assertNotIn("environment", jobs["prune-nightly"])

    def test_a_release_restores_no_cache_and_tests_before_shipping_and_a_nightly_skips_both(self):
        """The fast nightly path (ADR-229, amended 2026-12-30) leaves a release's build as it was."""
        jobs = self.jobs()["jobs"]
        cache = re.compile(r"^(Swatinem/rust-cache|actions/cache)(/[\w-]+)?@")
        steps = [(name, step) for name, job in jobs.items() for step in job.get("steps", [])]
        cached = [(name, step) for name, step in steps if cache.match(step.get("uses", ""))]
        self.assertEqual([(name, ReleaseDryRun.label(step)) for name, step in cached], [("build", next(iter(ReleaseDryRun.NIGHTLY_ONLY)))])
        step = cached[0][1]
        self.assertRegex(step["uses"], r"@[0-9a-f]{40}$")
        self.assertEqual(step["with"]["cache-bin"], "false")
        self.assertIn("${{ matrix.target }}", step["with"]["key"])
        build = [ReleaseDryRun.label(s) for s in jobs["build"]["steps"]]
        test = jobs["build"]["steps"][build.index("Test before shipping")]
        self.assertLess(build.index("Install the pinned toolchain and the target's standard library"), build.index(ReleaseDryRun.label(step)))
        self.assertLess(build.index(ReleaseDryRun.label(step)), build.index("Test before shipping"))
        for channel, ref, restores, tests in (
            ("stable", "refs/tags/v0.4.1", False, True),
            ("stable", "refs/heads/main", False, True),
            ("nightly", "refs/heads/main", True, False),
            # A nightly dispatched on another branch, which the nightly environment refuses
            # anyway, restores no cache of that branch's.
            ("nightly", "refs/heads/someone", False, False),
        ):
            context = {"needs.gate.outputs.channel": channel, "github.ref": ref}
            self.assertEqual(github_job_runs(step["if"], {}, context), restores, (channel, ref))
            self.assertEqual(github_job_runs(test["if"], {}, context), tests, (channel, ref))
        # A release still runs the whole suite there, as before: on its own runner's target, and
        # for a target the runner cannot run, it builds the tests without running them.
        for target, invocation in (
            ("x86_64-apple-darwin", ["test", "--workspace", "--locked"]),
            ("aarch64-apple-darwin", ["test", "--workspace", "--locked", "--target", "aarch64-apple-darwin", "--no-run"]),
        ):
            root = Path(tempfile.mkdtemp())
            self.addCleanup(shutil.rmtree, root)
            stubs = tool_stubs(root, "x86_64-apple-darwin")
            (stubs / "cargo").write_text(f"#!/bin/sh\nprintf '%s\\n' \"$@\" > {root / 'cargo.args'}\n")
            (stubs / "cargo").chmod(0o755)
            result = subprocess.run(
                ["bash", "-e", "-c", test["run"]],
                cwd=root,
                env={"PATH": f"{stubs}:/usr/bin:/bin", "TARGET": target},
                capture_output=True,
                text=True,
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual((root / "cargo.args").read_text().splitlines(), invocation, target)
        # Main's cache scope holds only what runs on main wrote: no workflow runs a pull
        # request's code in main's context, and those an event on a pull request starts in
        # that context write no cache.
        for path in sorted((HERE.parent / ".github/workflows").glob("*.yml")):
            doc = yaml_subset(path.read_text())
            events = set(doc["on"]) if isinstance(doc["on"], dict) else {doc["on"]}
            self.assertFalse(events & {"pull_request_target", "workflow_run"}, path.name)
            if events & {"issue_comment", "pull_request_review", "pull_request_review_comment"}:
                for job in doc["jobs"].values():
                    for each in job.get("steps", []):
                        self.assertFalse(cache.match(each.get("uses", "")), path.name)

    def test_a_merge_to_main_dispatches_a_nightly_once_the_linux_checks_pass(self):
        ci = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]
        named = lambda checks: {key for key, job in ci.items() if any(nightly_gate.named(job.get("name", key), c) for c in checks)}  # noqa: E731
        linux, after = named(nightly_gate.NIGHTLY_CHECKS), named(nightly_gate.AFTER_CHECKS)
        self.assertEqual(len(linux), len(nightly_gate.NIGHTLY_CHECKS))
        self.assertEqual(after, {"rust-macos"})
        # Every job of ci.yml is one the nightly waits for, one it does not, one that runs only
        # for a pull request, or the bookkeeping, so a new job takes a side here.
        pull_request_only = {key for key in ci if not github_job_can_run(ci, key, "push")}
        self.assertEqual(pull_request_only, {"pull-request-text", "bench", "differential"})
        self.assertTrue(all(github_job_can_run(ci, key, "pull_request") for key in pull_request_only))
        bookkeeping = {"main-gate", "plan", "checks-passed", "budget", "nightly", "nightly-bad"}
        self.assertEqual(set(ci), linux | after | pull_request_only | bookkeeping)
        self.assertFalse(linux & after)
        dispatch = ci["nightly"]
        self.assertEqual(set(dispatch["needs"]), linux | {"main-gate", "plan"})
        self.assertEqual(dispatch["permissions"], {"contents": "read", "actions": "write"})
        self.assertEqual(len(dispatch["steps"]), 1)
        self.assertEqual(dispatch["steps"][0]["env"], {"GH_TOKEN": "${{ github.token }}"})
        # Its step, run against a stand-in gh, dispatches release.yml's nightly of main.
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        (root / "bin").mkdir()
        (root / "bin/gh").write_text(f"#!/bin/sh\nprintf '%s\\n' \"$@\" >> {root / 'gh.args'}\n")
        (root / "bin/gh").chmod(0o755)
        result = subprocess.run(
            ["bash", "-e", "-c", dispatch["steps"][0]["run"]],
            cwd=root,
            env={"PATH": f"{root / 'bin'}:/usr/bin:/bin", "GITHUB_REPOSITORY": "tileshq/tiles", "GH_TOKEN": "x"},
            capture_output=True,
            text=True,
        )
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual((root / "gh.args").read_text().splitlines(), ["workflow", "run", "release.yml", "--repo", "tileshq/tiles", "--ref", "main", "-f", "channel=nightly"])
        push = {"github.event_name": "push", "github.ref": "refs/heads/main", "github.repository": "tileshq/tiles"}
        push.update({f"needs.{need}.result": "success" for need in dispatch["needs"]})
        heavy_skipped = {f"needs.{need}.result": "skipped" for need in dispatch["needs"] if need not in ("main-gate", "plan")}
        public = {"PUBLIC": "true"}
        cases = [
            (public, push, True),
            ({}, push, False),
            ({**public, "PAUSE_NIGHTLY": "true"}, push, False),
            (public, {**push, "github.event_name": "pull_request"}, False),
            (public, {**push, "github.event_name": "schedule"}, False),
            (public, {**push, "github.ref": "refs/heads/side"}, False),
            (public, {**push, "github.repository": "someone/tiles"}, False),
            (public, {**push, "needs.rust-test.result": "failure"}, False),
            (public, {**push, "needs.rust-test.result": "cancelled"}, False),
            # A macOS timeout cancels the whole run (run 51273277105), and a cancelled run dispatches nothing.
            (public, {**push, "run": "cancelled"}, False),
            # The main gate skipped the heavy jobs of a tree its pull request passed (ADR-055).
            (public, {**push, **heavy_skipped}, True),
        ]
        for variables, context, runs in cases:
            self.assertEqual(github_job_runs(dispatch["if"], variables, context), runs, (variables, context))
        # The release workflow takes that dispatch as a nightly.
        self.assertEqual(self.jobs()["on"]["workflow_dispatch"]["inputs"]["channel"]["default"], "nightly")

    def test_a_failure_the_nightly_did_not_wait_for_makes_it_a_draft_marked_bad(self):
        """ci.yml's nightly-bad job and release.yml's prune-nightly job run one step, here against
        stand-ins for nightly-gate.py and gh."""
        ci = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]
        release = self.jobs()["jobs"]
        marker = ci["nightly-bad"]
        self.assertEqual(set(marker["needs"]), {"rust-macos"})
        self.assertEqual(marker["permissions"], {"contents": "write", "actions": "read"})
        self.assertEqual(marker["steps"][0]["with"]["sparse-checkout"], "scripts/nightly-gate.py")
        # nightly-gate.py bad tells a timeout by the macOS job having run its full time limit,
        # the push leg's timeout-minutes.
        push = {"github.event_name": "push", "github.ref": "refs/heads/main", "github.repository": "tileshq/tiles"}
        self.assertEqual(int(github_expression(ci["rust-macos"]["timeout-minutes"], {}, push)), nightly_gate.AFTER_TIMEOUT_MINUTES)
        # A macOS timeout cancels the whole run (run 51273277105), so the job runs in a cancelled run;
        # nightly-gate.py bad tells a timeout from a cancel for want of a runner.
        cases = (
            ("failure", "running", True),
            ("success", "running", False),
            ("skipped", "running", False),
            ("cancelled", "cancelled", True),
            ("failure", "cancelled", True),
            ("success", "cancelled", False),
        )
        for macos, run, runs in cases:
            context = {**push, "needs.rust-macos.result": macos, "run": run}
            self.assertEqual(github_job_runs(marker["if"], {}, context), runs, (macos, run))
            self.assertFalse(github_job_runs(marker["if"], {}, {**context, "github.event_name": "pull_request"}))
        title = "Mark each nightly of this commit bad when a job it did not wait for failed"
        ours = next(step for step in marker["steps"] if step.get("name") == title)
        prune = [ReleaseDryRun.label(step) for step in release["prune-nightly"]["steps"]]
        theirs = release["prune-nightly"]["steps"][prune.index(title)]
        self.assertLess(prune.index(title), prune.index("Delete nightlies past the newest 20 that no release promotes"))
        self.assertEqual(ours["run"], theirs["run"])
        self.assertEqual(ours["env"]["SHA"], "${{ github.sha }}")
        self.assertEqual(theirs["env"]["SHA"], "${{ needs.gate.outputs.sha }}")
        self.assertEqual(release["prune-nightly"]["permissions"], {"contents": "write", "actions": "read"})
        self.assertIn("gate", release["prune-nightly"]["needs"])
        notes = nightly_gate.bad_notes(["lint and test (macOS)"], "https://github.com/tileshq/tiles/actions/runs/1")
        for printed, edits in (("", []), (f"v0.4.1-nightly.20260102.1480\t{notes}\nv0.4.1-nightly.20260102.1481\t{notes}\n", ["v0.4.1-nightly.20260102.1480", "v0.4.1-nightly.20260102.1481"])):
            root = Path(tempfile.mkdtemp())
            self.addCleanup(shutil.rmtree, root)
            (root / "work/scripts").mkdir(parents=True)
            (root / "bin").mkdir()
            (root / "temp").mkdir()
            (root / "printed").write_text(printed)
            (root / "work/scripts/nightly-gate.py").write_text(
                "import sys\n"
                f"open({str(root / 'gate.args')!r}, 'w').write(' '.join(sys.argv[1:]))\n"
                f"sys.stdout.write(open({str(root / 'printed')!r}).read())\n"
            )
            (root / "bin/gh").write_text(f"#!/bin/sh\nprintf '%s\\n' \"$@\" >> {root / 'gh.args'}\necho -- >> {root / 'gh.args'}\n")
            (root / "bin/gh").chmod(0o755)
            python = Path(sys.executable)
            (root / "bin/python3").symlink_to(python)
            result = subprocess.run(
                ["bash", "-e", "-c", ours["run"]],
                cwd=root / "work",
                env={"PATH": f"{root / 'bin'}:/usr/bin:/bin", "RUNNER_TEMP": str(root / "temp"), "GITHUB_REPOSITORY": "tileshq/tiles", "SHA": self.HEAD, "GH_TOKEN": "x"},
                capture_output=True,
                text=True,
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertEqual((root / "gate.args").read_text(), f"bad {self.HEAD}")
            calls = [call.strip("\n").split("\n") for call in (root / "gh.args").read_text().split("--\n") if call] if (root / "gh.args").exists() else []
            self.assertEqual(calls, [["release", "edit", tag, "--repo", "tileshq/tiles", "--draft=true", "--notes", notes] for tag in edits])

    def test_a_nightly_is_signed_with_the_nightly_key_and_published_as_a_prerelease_never_latest(self):
        """publish-nightly's steps, run with a throwaway key and a stub gh: SHA256SUMS of the two tarballs
        and install.sh, signed under tiles-nightly, checked against install.sh's nightly key."""
        jobs = self.jobs()["jobs"]
        steps = {ReleaseDryRun.label(s): s for s in jobs["publish-nightly"]["steps"]}
        check, sign, create = (steps[n] for n in ("Check both tarballs against their hashes", "Sign SHA256SUMS with the nightly key", "Create the nightly prerelease and upload"))
        self.assertEqual(sign["env"], {"TILES_NIGHTLY_SIGNING_KEY": "${{ secrets.TILES_NIGHTLY_SIGNING_KEY }}"})
        self.assertNotIn("TILES_SIGNING_KEY", str(jobs["publish-nightly"]).replace("TILES_NIGHTLY_SIGNING_KEY", ""))
        # Only publish-nightly holds the nightly key; preflight only asks whether it is set.
        for name, job in jobs.items():
            reads = re.findall(r"\$\{\{[^}]*secrets\.TILES_NIGHTLY_SIGNING_KEY[^}]*\}\}", str(job))
            expected = {"publish-nightly": ["${{ secrets.TILES_NIGHTLY_SIGNING_KEY }}"], "preflight": ["${{ secrets.TILES_NIGHTLY_SIGNING_KEY != '' }}"]}
            self.assertEqual(reads, expected.get(name, []), name)
        tag = "v0.4.1-nightly.20260102.1480"
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        work, dist, temp, bin_ = root / "work", root / "work/dist", root / "temp", root / "bin"
        for d in (dist, work / "scripts", temp, bin_):
            d.mkdir(parents=True)
        for target in ("aarch64-apple-darwin", "x86_64-apple-darwin"):
            name = f"tiles-{tag}-{target}.tar.gz"
            (dist / name).write_bytes(target.encode())
            (dist / f"{name}.sha256").write_text(f"{hashlib.sha256(target.encode()).hexdigest()}  {name}\n")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "tiles-nightly", "-f", str(root / "nightly")], check=True, capture_output=True)
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "tiles-release", "-f", str(root / "release")], check=True, capture_output=True)
        installer = (HERE / "install.sh").read_text()
        self.assertRegex(installer, r"(?m)^nightly_signing_key='.*'$")
        (work / "scripts/install.sh").write_text(re.sub(r"(?m)^nightly_signing_key='.*'$", f"nightly_signing_key='{(root / 'nightly.pub').read_text().strip()}'", installer))
        (bin_ / "gh").write_text(f"#!/bin/sh\nprintf '%s\\n' \"$@\" > {root / 'gh.args'}\n")
        (bin_ / "gh").chmod(0o755)
        env = {"PATH": f"{bin_}:/usr/bin:/bin", "RUNNER_TEMP": str(temp), "HOME": str(root), "TAG": tag, "RELEASES_REPO": "tileshq/tiles"}

        def run(step, **more):
            return subprocess.run(["bash", "-e", "-c", step["run"]], cwd=dist, env={**env, **more}, capture_output=True, text=True)

        result = run(check)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        sums = (dist / "SHA256SUMS").read_text().splitlines()
        self.assertEqual([line.split("  ")[1] for line in sums], [f"tiles-{tag}-aarch64-apple-darwin.tar.gz", f"tiles-{tag}-x86_64-apple-darwin.tar.gz", "install.sh"])
        # The release key, or a key install.sh does not pin, is refused.
        result = run(sign, TILES_NIGHTLY_SIGNING_KEY=(root / "release").read_text())
        self.assertEqual(result.returncode, 1)
        self.assertIn("does not match the nightly key install.sh pins", result.stdout)
        (dist / "SHA256SUMS.sig").unlink()
        result = run(sign, TILES_NIGHTLY_SIGNING_KEY=(root / "nightly").read_text())
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertFalse((temp / "tiles-nightly").exists())
        allowed = root / "allowed"
        allowed.write_text(f"tiles-nightly namespaces=\"tiles-nightly\" {(root / 'nightly.pub').read_text().strip()}\n")
        for namespace, ok in (("tiles-nightly", True), ("tiles-release", False)):
            verify = subprocess.run(["ssh-keygen", "-Y", "verify", "-f", str(allowed), "-I", "tiles-nightly", "-n", namespace, "-s", str(dist / "SHA256SUMS.sig")],
                                    stdin=open(dist / "SHA256SUMS"), capture_output=True)
            self.assertEqual(verify.returncode == 0, ok, namespace)
        # With install.sh pinning no nightly key, nothing is signed for installers to refuse.
        (dist / "SHA256SUMS.sig").unlink()
        (dist / "install.sh").write_text(installer.replace(re.search(r"(?m)^nightly_signing_key='.*'$", installer)[0], "nightly_signing_key=''"))
        result = run(sign, TILES_NIGHTLY_SIGNING_KEY=(root / "nightly").read_text())
        self.assertEqual(result.returncode, 1)
        self.assertIn("install.sh pins no nightly key", result.stdout)
        for previous, start in (("v0.4.1-nightly.20260101.7", ["--notes-start-tag", "v0.4.1-nightly.20260101.7"]), ("", [])):
            result = run(create, GH_TOKEN="x", SHA=self.HEAD, PREVIOUS=previous)
            self.assertEqual(result.returncode, 0, result.stderr)
            args = (root / "gh.args").read_text().split("\n")[:-1]
            self.assertEqual(args[:2], ["release", "create"])
            self.assertEqual(args[2], tag)
            for flag in ("--prerelease", "--latest=false", "--generate-notes"):
                self.assertIn(flag, args)
            self.assertEqual(args[args.index("--target") + 1], self.HEAD)
            notes = args[args.index("--notes") + 1]
            self.assertTrue(notes.startswith("Nightly build of main for testing; opt in with `tiles update --channel nightly`"))
            # Unless dispatched with arm64_on_intel, a nightly's arm64 binary is built natively on
            # Apple silicon (ReleaseRunners), so its notes claim no cross build.
            self.assertNotIn("cross-built", notes)
            if start:
                self.assertEqual(args[args.index("--notes-start-tag"):args.index("--notes-start-tag") + 2], start)
            else:
                self.assertNotIn("--notes-start-tag", args)
            self.assertEqual(sorted(args[-5:]), sorted([f"tiles-{tag}-aarch64-apple-darwin.tar.gz", f"tiles-{tag}-x86_64-apple-darwin.tar.gz", "SHA256SUMS", "SHA256SUMS.sig", "install.sh"]))
        # Dispatched with arm64_on_intel, the notes say the arm64 tarball was cross-built on Intel
        # and not run, and never that it was built on Apple silicon; CROSS is set only then.
        for channel in ("stable", "nightly"):
            for arm64_on_intel in (None, False, True):
                cross = "true" if channel == "nightly" and arm64_on_intel is True else ""
                context = {"needs.gate.outputs.channel": channel, ReleaseRunners.INPUT: arm64_on_intel}
                self.assertEqual(github_expression(create["env"]["CROSS"], {}, context), cross, (channel, arm64_on_intel))
        result = run(create, GH_TOKEN="x", SHA=self.HEAD, PREVIOUS="", CROSS="true")
        self.assertEqual(result.returncode, 0, result.stderr)
        args = (root / "gh.args").read_text().split("\n")[:-1]
        notes = args[args.index("--notes") + 1]
        self.assertTrue(notes.endswith(
            f"which no release install accepts. tiles-{tag}-aarch64-apple-darwin.tar.gz, for Apple silicon Macs, "
            "was cross-built for arm64 on an Intel Mac runner and not run before it shipped."
        ), notes)
        self.assertNotIn("built on Apple silicon", notes)


class ReleaseNotes(unittest.TestCase):
    """release.yml's notes render on the release page as written: GitHub's Markdown strikes text
    between two ~ and drops <name> as an HTML tag, so both may appear only inside a code span."""

    COMMAND = "TILES_ARCHIVE=~/Downloads/<tarball> TILES_SUMS=~/Downloads/SHA256SUMS sh ~/Downloads/install.sh"

    def notes(self, workflow: str) -> str:
        """The --notes text release.yml's publish step passes for v0.4.0, from its own script and a stand-in gh."""
        steps = yaml_subset(workflow)["jobs"]["publish"]["steps"]
        script = next(s for s in steps if s.get("name") == "Create the release and upload")["run"]
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        (root / "bin").mkdir()
        gh = root / "bin" / "gh"
        gh.write_text(
            "#!/bin/sh\n"
            "while [ $# -gt 0 ]; do\n"
            f'  [ "$1" = --notes ] && printf "%s" "$2" > "{root / "notes"}"\n'
            "  shift\n"
            "done\n"
        )
        gh.chmod(0o755)
        env = {"PATH": f"{root / 'bin'}:/usr/bin:/bin", "HOME": str(root), "TAG": "v0.4.0", "RELEASES_REPO": "tileshq/tiles"}
        run = subprocess.run(["bash", "-ec", script], cwd=root, env=env, capture_output=True, text=True)
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        return (root / "notes").read_text()

    @staticmethod
    def hazards(notes: str) -> list[str]:
        """Characters GitHub's Markdown would not show as typed: an unpaired backtick, or ~ or < outside a code span."""
        parts = notes.split("`")
        found = [] if len(parts) % 2 else ["unpaired `"]
        outside = "".join(parts[::2])
        return found + [c for c in "~<" if c in outside]

    def test_the_by_hand_command_is_one_code_span(self):
        notes = self.notes((HERE.parent / ".github/workflows/release.yml").read_text())
        self.assertTrue(notes.startswith("Tiles v0.4.0 for macOS. "), notes)
        # A release builds arm64 natively (ReleaseRunners), so its notes never claim a cross build.
        self.assertNotIn("cross-built", notes)
        self.assertIn(f"then run `{self.COMMAND}`. ", notes)
        self.assertEqual(notes.count("`"), 2, notes)
        self.assertEqual(self.hazards(notes), [], notes)

    def test_refuses_a_bare_or_unescaped_command(self):
        workflow = (HERE.parent / ".github/workflows/release.yml").read_text()
        span = f"\\`{self.COMMAND}\\`"
        self.assertIn(span, workflow)
        # Bare, the two ~ strike the text between them and <tarball> is dropped.
        bare = self.notes(workflow.replace(span, self.COMMAND, 1))
        self.assertEqual(self.hazards(bare), ["~", "<"])
        # Unescaped, the shell runs the command in place of quoting it.
        unescaped = self.notes(workflow.replace(span, f"`{self.COMMAND}`", 1))
        self.assertNotIn(self.COMMAND, unescaped)
        self.assertNotIn("`", unescaped)


class HomebrewBottleTag(unittest.TestCase):
    """scripts/homebrew-bottle-tag.sh reads the oldest supported bottle codename from Homebrew (ADR-136).

    The stub `brew` stands in for Homebrew's `brew ruby`, printing Homebrew's
    oldest allowed macOS (`oldest-allowed <version>` or `no-oldest-allowed`)
    and the `<codename> <version>` pairs of MacOSVersion::SYMBOLS; one test
    instead runs the script's own `brew ruby` expression under a real Ruby
    against a stub MacOSVersion::SYMBOLS. The oracle
    for the floor is Apple's: macOS 11 Big Sur is the first release on Apple
    Silicon, so no arm64 bottle tag older than big_sur exists. Homebrew's own
    floor can only raise it.
    """

    def make_brew_stub(self, stdout: str, exit_code: int = 0) -> tuple[Path, Path]:
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        out_file = root / "brew.out"
        out_file.write_text(stdout)
        log_file = root / "brew.log"
        brew = root / "brew"
        brew.write_text(
            "#!/bin/sh\n"
            f'printf "HOMEBREW_NO_AUTO_UPDATE=%s\\n" "${{HOMEBREW_NO_AUTO_UPDATE:-}}" >> "{log_file}"\n'
            'if [ "${1:-}" != ruby ] || [ "${2:-}" != -e ] || [ -z "${3:-}" ]; then\n'
            '  echo "stub brew: expected brew ruby -e <expr>, got: $*" >&2\n'
            "  exit 2\n"
            "fi\n"
            f'cat "{out_file}"\n'
            f"exit {exit_code}\n"
        )
        brew.chmod(0o755)
        return root, log_file

    def run_tag(self, path: str, env: dict[str, str] | None = None):
        return subprocess.run(
            ["/bin/sh", str(HERE / "homebrew-bottle-tag.sh")],
            env={"PATH": path, **(env or {})},
            capture_output=True,
            text=True,
            check=False,
        )

    def tag_from(self, symbols: str, exit_code: int = 0):
        brew_dir, log_file = self.make_brew_stub(symbols, exit_code)
        return self.run_tag(f"{brew_dir}:/usr/bin:/bin"), log_file

    def test_picks_the_oldest_codename_at_or_after_big_sur_and_skips_retired_ones(self):
        result, log_file = self.tag_from("oldest-allowed 11\ntahoe 26\nsequoia 15\nmonterey 12\nbig_sur 11\ncatalina 10.15\nmojave 10.14\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "big_sur\n")
        self.assertEqual(log_file.read_text(), "HOMEBREW_NO_AUTO_UPDATE=1\n")

    def tag_from_ruby(self, ruby: str, env: dict[str, str], requires: tuple[str, ...] = ()):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        lib = root / "lib"
        lib.mkdir()
        (lib / "macos_version.rb").write_text(
            'module MacOSVersion\n  SYMBOLS = { tahoe: "26", monterey: "12", big_sur: "11", catalina: "10.15" }.freeze\nend\n'
        )
        require_args = ""
        for i, source in enumerate(requires):
            required = root / f"require{i}.rb"
            required.write_text(source)
            require_args += f' -r "{required}"'
        bin_dir = root / "bin"
        bin_dir.mkdir()
        ruby_out = root / "ruby.out"
        brew = bin_dir / "brew"
        brew.write_text(
            "#!/bin/sh\n"
            'if [ "${1:-}" != ruby ] || [ "${2:-}" != -e ] || [ -z "${3:-}" ]; then\n'
            '  echo "stub brew: expected brew ruby -e <expr>, got: $*" >&2\n'
            "  exit 2\n"
            "fi\n"
            f'"{ruby}" -I "{lib}"{require_args} -e "$3" > "{ruby_out}" || exit $?\n'
            f'cat "{ruby_out}"\n'
        )
        brew.chmod(0o755)
        result = self.run_tag(f"{bin_dir}:{Path(ruby).parent}:/usr/bin:/bin", env)
        return result, ruby_out.read_text() if ruby_out.exists() else ""

    def test_homebrews_ruby_hands_its_floor_and_every_codename_to_the_choice(self):
        import os

        ruby = shutil.which("ruby")
        if ruby is None:
            if os.environ.get("GITHUB_ACTIONS"):
                self.fail("ruby is not on PATH, so the brew ruby expression cannot run on CI")
            self.skipTest("ruby is not on PATH; the brew ruby expression is checked on CI")
        for case, env, requires, expected in (
            ("floor unset", {}, (), "big_sur"),
            ("floor in the environment", {"HOMEBREW_MACOS_OLDEST_ALLOWED": "12"}, (), "monterey"),
            ("constant beats the environment", {"HOMEBREW_MACOS_OLDEST_ALLOWED": "11"}, ('HOMEBREW_MACOS_OLDEST_ALLOWED = "12"\n',), "monterey"),
        ):
            with self.subTest(case=case):
                result, ruby_stdout = self.tag_from_ruby(ruby, env, requires)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, f"{expected}\n")
                if case == "floor unset":
                    self.assertCountEqual(
                        ruby_stdout.splitlines(),
                        ["no-oldest-allowed", "tahoe 26", "monterey 12", "big_sur 11", "catalina 10.15"],
                    )
        with self.subTest(case="literal none floor is refused"):
            result, ruby_stdout = self.tag_from_ruby(ruby, {"HOMEBREW_MACOS_OLDEST_ALLOWED": "none"})
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout, "")
            self.assertIn("oldest allowed macOS (HOMEBREW_MACOS_OLDEST_ALLOWED) is not a macOS version Homebrew accepts", result.stderr)
            self.assertIn("'oldest-allowed none'", result.stderr)
            self.assertIn("oldest-allowed none", ruby_stdout.splitlines())

    def test_moves_to_the_next_codename_once_homebrew_drops_big_sur(self):
        result, _ = self.tag_from("oldest-allowed 11\ntahoe 26\nsequoia 15\nsonoma 14\nventura 13\nmonterey 12\ncatalina 10.15\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "monterey\n")

    # Homebrew 7.0.20's MacOSVersion::SYMBOLS, in its own order.
    HOMEBREW_SYMBOLS = "golden_gate 27\ntahoe 26\nsequoia 15\nsonoma 14\nventura 13\nmonterey 12\nbig_sur 11\n"

    def test_never_picks_a_codename_older_than_homebrews_oldest_allowed_macos(self):
        # Worked by hand from MacOSVersion: versions compare part by part
        # (major, minor, patch) and a missing part is 0, so 12 < 12.0.1 < 13
        # and 13 < 13.1 < 13.1.2 < 14. The floor is never below macOS 11.
        for oldest, expected in (
            (None, "big_sur"),
            ("10.15", "big_sur"),
            ("11", "big_sur"),
            ("11.0", "big_sur"),
            ("11.0.0", "big_sur"),
            ("011", "big_sur"),
            ("11.0.1", "monterey"),
            ("11.1", "monterey"),
            ("12", "monterey"),
            ("12.0", "monterey"),
            ("12.0.0", "monterey"),
            ("12.0.1", "ventura"),
            ("13.1", "sonoma"),
            ("13.1.2", "sonoma"),
            ("15", "sequoia"),
            ("15.0.1", "tahoe"),
            ("26", "tahoe"),
            ("26.0.1", "golden_gate"),
            ("27", "golden_gate"),
        ):
            floor_line = "no-oldest-allowed" if oldest is None else f"oldest-allowed {oldest}"
            with self.subTest(oldest=oldest):
                result, _ = self.tag_from(f"{floor_line}\n{self.HOMEBREW_SYMBOLS}")
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, f"{expected}\n")

    def test_refuses_an_oldest_allowed_macos_that_homebrew_would_not_accept(self):
        # MacOSVersion.new raises unless the version is two or more digits
        # with at most three parts; the release stops instead of guessing.
        for line in (
            "oldest-allowed 1",
            "oldest-allowed 9",
            "oldest-allowed 12.",
            "oldest-allowed 12.a",
            "oldest-allowed 11.0.0.0",
            "oldest-allowed  11",
            "oldest-allowed 11 ",
            " oldest-allowed 11",
            "oldest-allowed",
            "oldest-allowed ",
            "oldest-allowed none",
            "oldest-allowed no-oldest-allowed",
            "oldest-allowed eleven",
            "oldest-allowed 12 extra",
            "oldest-allowed -12",
        ):
            with self.subTest(line=line):
                result, _ = self.tag_from(f"{line}\n{self.HOMEBREW_SYMBOLS}")
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, "")
                self.assertIn("oldest allowed macOS (HOMEBREW_MACOS_OLDEST_ALLOWED) is not a macOS version Homebrew accepts", result.stderr)
                self.assertIn(f"'{line}'", result.stderr)

    def test_refuses_when_homebrews_oldest_allowed_macos_is_newer_than_every_codename(self):
        result, _ = self.tag_from("oldest-allowed 27\ntahoe 26\nsequoia 15\nbig_sur 11\n")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, "")
        self.assertIn("no supported macOS 11 or newer codename", result.stderr)

    def test_compares_versions_by_number_and_ignores_arm64_entries(self):
        result, _ = self.tag_from("oldest-allowed 11\narm64_big_sur 11\nfuture 100\ntahoe 26\nsequoia 15.1\nsequoia_early 15.0\n")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "sequoia_early\n")

    def test_compares_a_codenames_patch_part_too(self):
        # Minor outranks patch in both floor filtering and oldest-entry choice:
        # 15.0.1 < 15.0.2 < 15.0.3 < 15.1 < 15.1.1 < 26.
        symbols = "tahoe 26\nsequoia_minor 15.1\nsequoia_late 15.0.2\nsequoia_mid 15.0.1\nsonoma 14\n"
        for oldest, expected in (
            ("15", "sequoia_mid"),
            ("15.0.1", "sequoia_mid"),
            ("15.0.2", "sequoia_late"),
            ("15.0.3", "sequoia_minor"),
            ("15.1", "sequoia_minor"),
            ("15.1.1", "tahoe"),
        ):
            with self.subTest(oldest=oldest):
                result, _ = self.tag_from(f"oldest-allowed {oldest}\n{symbols}")
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stdout, f"{expected}\n")

    def test_refuses_when_only_retired_codenames_remain(self):
        result, _ = self.tag_from("no-oldest-allowed\ncatalina 10.15\nmojave 10.14\nhigh_sierra 10.13\n")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, "")
        self.assertIn("no supported macOS 11 or newer codename", result.stderr)

    def test_refuses_without_homebrew_on_path(self):
        empty = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, empty)
        result = self.run_tag(str(empty))
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, "")
        self.assertIn("Homebrew (brew) is not on PATH", result.stderr)

    def test_refuses_a_failing_brew_ruby(self):
        result, _ = self.tag_from("oldest-allowed 11\nbig_sur 11\n", exit_code=1)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, "")
        self.assertIn("brew ruby failed", result.stderr)

    def test_refuses_output_it_cannot_read(self):
        unreadable_symbols = ("", "\n", "big_sur\n", "big_sur eleven\n", "big_sur 11 extra\n", "../evil 11\n", "Big_Sur 11\n", "123bad 11\n", "big_sur 11\nmonterey\n")
        unreadable_floor = (
            "big_sur 11\n",
            "oldest-allowed 11\noldest-allowed 12\nmonterey 12\n",
            "no-oldest-allowed\nno-oldest-allowed\nbig_sur 11\n",
            "no-oldest-allowed\noldest-allowed 11\nbig_sur 11\n",
            "oldest-allowed 11\nno-oldest-allowed\nbig_sur 11\n",
            "no-oldest-allowed 11\nbig_sur 11\n",
            " no-oldest-allowed\nbig_sur 11\n",
            "no-oldest-allowed \nbig_sur 11\n",
        )
        for bad in tuple(f"oldest-allowed 11\n{symbols}" for symbols in unreadable_symbols) + unreadable_floor:
            with self.subTest(bad=bad):
                result, _ = self.tag_from(bad)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, "")
                self.assertIn("SYMBOLS", result.stderr)


class BottleMacos(unittest.TestCase):
    """scripts/bottle-macos.sh repacks signed release tarballs into Homebrew bottles (ADR-136)."""

    def make_dist(self, tag: str = "v0.3.1", arm_bytes: bytes = b"#!/bin/sh\necho arm\n", intel_bytes: bytes = b"#!/bin/sh\necho intel\n") -> Path:
        import tarfile

        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        dist = root / "dist"
        dist.mkdir()
        for target, payload in (("aarch64-apple-darwin", arm_bytes), ("x86_64-apple-darwin", intel_bytes)):
            name = f"tiles-{tag}-{target}"
            src = root / "src" / name
            src.mkdir(parents=True)
            (src / "tiles").write_bytes(payload)
            (src / "tiles").chmod(0o755)
            (src / "LICENSE").write_text("licence text\n")
            (src / "LICENSE-design").write_text("design licence text\n")
            archive = dist / f"{name}.tar.gz"
            with tarfile.open(archive, "w:gz") as tf:
                tf.add(src, arcname=name)
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            (dist / f"{archive.name}.sha256").write_text(f"{digest}  {archive.name}\n")
        return dist

    def run_bottle(
        self,
        dist: Path,
        tag: str = "v0.3.1",
        codename: str = "big_sur",
        path_prefix: Path | None = None,
        umask: int | None = None,
    ):
        parts = [str(path_prefix)] if path_prefix is not None else []
        parts.extend(["/usr/bin", "/bin"])
        env = {"PATH": ":".join(parts)}
        kwargs: dict = {"env": env, "capture_output": True, "text": True, "check": False}
        if umask is not None:
            kwargs["umask"] = umask
        return subprocess.run(
            ["sh", str(HERE / "bottle-macos.sh"), str(dist), tag, codename],
            **kwargs,
        )

    def test_builds_both_bottles_in_homebrew_keg_layout_with_matching_hashes(self):
        import stat
        import tarfile

        arm_bin = b"\xfe\xed\xfa\xcfarm64-binary"
        intel_bin = b"\xfe\xed\xfa\xcfx86_64-binary"
        dist = self.make_dist("v0.3.1", arm_bin, intel_bin)
        result = self.run_bottle(dist, "v0.3.1", "big_sur", umask=0o002)
        self.assertEqual(result.returncode, 0, result.stderr)

        for bottle_tag, expected_bin in (("arm64_big_sur", arm_bin), ("big_sur", intel_bin)):
            name = f"tiles-0.3.1.{bottle_tag}.bottle.tar.gz"
            bottle = dist / name
            sha_file = dist / f"{name}.sha256"
            self.assertTrue(bottle.exists(), name)
            self.assertTrue(sha_file.exists(), sha_file.name)
            digest = hashlib.sha256(bottle.read_bytes()).hexdigest()
            self.assertEqual(sha_file.read_text(), f"{digest}  {name}\n")
            self.assertIn(f"{digest}  {name}", result.stdout)

            with tarfile.open(bottle, "r:gz") as tf:
                members = tf.getmembers()
                names = [m.name.rstrip("/") for m in members]
                self.assertFalse(any("._" in n for n in names), names)
                top_levels = {n.split("/", 1)[0] for n in names}
                self.assertEqual(top_levels, {"tiles"}, names)
                children = {n.split("/", 2)[1] for n in names if "/" in n}
                self.assertEqual(children, {"0.3.1"}, names)
                dirs = {m.name.rstrip("/"): m for m in members if m.isdir()}
                for d in ("tiles", "tiles/0.3.1", "tiles/0.3.1/bin"):
                    self.assertIn(d, dirs)
                    self.assertEqual(stat.S_IMODE(dirs[d].mode), 0o755, d)
                files = {m.name: m for m in members if m.isfile()}
                self.assertEqual(
                    set(files),
                    {"tiles/0.3.1/bin/tiles", "tiles/0.3.1/LICENSE", "tiles/0.3.1/LICENSE-design"},
                )
                self.assertEqual(stat.S_IMODE(files["tiles/0.3.1/bin/tiles"].mode), 0o755)
                self.assertEqual(stat.S_IMODE(files["tiles/0.3.1/LICENSE"].mode), 0o644)
                self.assertEqual(stat.S_IMODE(files["tiles/0.3.1/LICENSE-design"].mode), 0o644)
                self.assertEqual(tf.extractfile("tiles/0.3.1/bin/tiles").read(), expected_bin)
                self.assertEqual(tf.extractfile("tiles/0.3.1/LICENSE").read(), b"licence text\n")
                self.assertEqual(tf.extractfile("tiles/0.3.1/LICENSE-design").read(), b"design licence text\n")

    def test_names_the_bottles_after_the_codename_it_is_given(self):
        dist = self.make_dist("v0.3.1")
        result = self.run_bottle(dist, "v0.3.1", "monterey")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(
            sorted(p.name for p in dist.glob("*.bottle.tar.gz")),
            ["tiles-0.3.1.arm64_monterey.bottle.tar.gz", "tiles-0.3.1.monterey.bottle.tar.gz"],
        )

    def test_never_runs_homebrew(self):
        dist = self.make_dist("v0.3.1")
        fakebin = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, fakebin)
        called = fakebin / "brew-called"
        brew = fakebin / "brew"
        brew.write_text(f'#!/bin/sh\ntouch "{called}"\nexit 1\n')
        brew.chmod(0o755)
        result = self.run_bottle(dist, "v0.3.1", "big_sur", path_prefix=fakebin)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(called.exists(), "bottle-macos.sh must not run brew")
        self.assertEqual(len(list(dist.glob("*.bottle.tar.gz"))), 2)

    def test_refuses_a_codename_it_cannot_use(self):
        dist = self.make_dist("v0.3.1")
        for bad in ("", "arm64_big_sur", "../evil", "123bad", "Big_Sur", "big sur", "big_sur\nmonterey"):
            with self.subTest(bad=bad):
                result = self.run_bottle(dist, "v0.3.1", bad)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("is not a macOS codename", result.stderr)
                self.assertEqual(list(dist.glob("*.bottle.tar.gz*")), [])

    def test_passes_copyfile_disable_and_enforces_archive_allow_list(self):
        dist = self.make_dist("v0.3.1")
        fakebin = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, fakebin)
        log = fakebin / "copyfile.log"
        tar_wrap = fakebin / "tar"
        tar_wrap.write_text(
            "#!/bin/sh\n"
            f'if [ "$1" = -czf ]; then printf "%s\\n" "${{COPYFILE_DISABLE:-}}" >> "{log}"; fi\n'
            'exec /usr/bin/tar "$@"\n'
        )
        tar_wrap.chmod(0o755)
        ok = self.run_bottle(dist, "v0.3.1", path_prefix=fakebin)
        self.assertEqual(ok.returncode, 0, ok.stderr)
        self.assertEqual(log.read_text().splitlines(), ["1", "1"])

        dist2 = self.make_dist("v0.3.1")
        tar_bad = fakebin / "tar"
        tar_bad.write_text(
            "#!/bin/sh\n"
            'if [ "$1" = -tzf ]; then /usr/bin/tar "$@"; echo "tiles/0.3.1/._tiles"; exit 0; fi\n'
            'exec /usr/bin/tar "$@"\n'
        )
        tar_bad.chmod(0o755)
        bad = self.run_bottle(dist2, "v0.3.1", path_prefix=fakebin)
        self.assertNotEqual(bad.returncode, 0)
        self.assertIn("unexpected entry", bad.stderr)
        self.assertEqual(list(dist2.glob("*.bottle.tar.gz*")), [])

    def test_refuses_a_tampered_tarball_and_writes_no_bottles(self):
        dist = self.make_dist("v0.3.1")
        with (dist / "tiles-v0.3.1-x86_64-apple-darwin.tar.gz").open("ab") as fh:
            fh.write(b"tampered")
        result = self.run_bottle(dist, "v0.3.1")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not match its hash", result.stderr)
        self.assertEqual(list(dist.glob("*.bottle.tar.gz*")), [])

    def test_refuses_a_missing_tarball_or_wrong_sha256_name(self):
        dist = self.make_dist("v0.3.1")
        (dist / "tiles-v0.3.1-aarch64-apple-darwin.tar.gz").unlink()
        result = self.run_bottle(dist, "v0.3.1")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("missing tiles-v0.3.1-aarch64-apple-darwin.tar.gz", result.stderr)
        self.assertEqual(list(dist.glob("*.bottle.tar.gz*")), [])

        dist2 = self.make_dist("v0.3.1")
        other = dist2 / "tiles-v0.3.1-x86_64-apple-darwin.tar.gz"
        (dist2 / "tiles-v0.3.1-aarch64-apple-darwin.tar.gz.sha256").write_text(
            f"{hashlib.sha256(other.read_bytes()).hexdigest()}  {other.name}\n"
        )
        result2 = self.run_bottle(dist2, "v0.3.1")
        self.assertNotEqual(result2.returncode, 0)
        self.assertIn("does not pin", result2.stderr)
        self.assertEqual(list(dist2.glob("*.bottle.tar.gz*")), [])

    def test_refuses_bad_tags(self):
        dist = self.make_dist("v0.3.1")
        for bad in ("v0.3", "v0.3.1.0", "0.3.1", "v0.3.1-rc.1", "main", "v0..1"):
            with self.subTest(bad=bad):
                result = self.run_bottle(dist, bad)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("is not a vX.Y.Z tag", result.stderr)
                self.assertEqual(list(dist.glob("*.bottle.tar.gz*")), [])

    def test_refuses_a_symlink_binary_inside_a_tarball(self):
        import tarfile

        dist = self.make_dist("v0.3.1")
        name = "tiles-v0.3.1-aarch64-apple-darwin"
        archive = dist / f"{name}.tar.gz"
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp)
        src = tmp / name
        src.mkdir()
        (src / "tiles").symlink_to("/bin/sh")
        (src / "LICENSE").write_text("licence text\n")
        (src / "LICENSE-design").write_text("design licence text\n")
        with tarfile.open(archive, "w:gz") as tf:
            tf.add(src, arcname=name)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        (dist / f"{archive.name}.sha256").write_text(f"{digest}  {archive.name}\n")
        result = self.run_bottle(dist, "v0.3.1")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not contain regular file", result.stderr)
        self.assertEqual(list(dist.glob("*.bottle.tar.gz*")), [])


class BumpFormula(unittest.TestCase):
    FORMULA = (HERE.parent / "fixtures/homebrew/tiles.rb").read_text()
    ARM = "a" * 64
    INTEL = "b" * 64
    ARM_BOTTLE = "1" * 64
    INTEL_BOTTLE = "2" * 64

    def sums(
        self,
        tag: str = "v0.3.1",
        arm: bool = True,
        intel: bool = True,
        arm_bottle: bool = True,
        intel_bottle: bool = True,
        extra: str = "",
        arm_sha: str | None = None,
        intel_sha: str | None = None,
        arm_bottle_sha: str | None = None,
        intel_bottle_sha: str | None = None,
        codename: str = "big_sur",
        intel_codename: str | None = None,
    ) -> str:
        version = tag.removeprefix("v")
        ic = intel_codename or codename
        lines = []
        if arm:
            lines.append(f"{arm_sha or self.ARM}  tiles-{tag}-aarch64-apple-darwin.tar.gz")
        if intel:
            lines.append(f"{intel_sha or self.INTEL}  tiles-{tag}-x86_64-apple-darwin.tar.gz")
        if arm_bottle:
            lines.append(f"{arm_bottle_sha or self.ARM_BOTTLE}  tiles-{version}.arm64_{codename}.bottle.tar.gz")
        if intel_bottle:
            lines.append(f"{intel_bottle_sha or self.INTEL_BOTTLE}  tiles-{version}.{ic}.bottle.tar.gz")
        lines += [f"{'c' * 64}  tiles-{tag}-macos.pkg", f"{'d' * 64}  install.sh"]
        return "\n".join(lines) + "\n" + extra

    def run_script(
        self,
        tag: str,
        sums: str,
        formula: str | None = None,
        check_only: bool = False,
        assets: list[str] | None = None,
    ):
        """Run the script; return its exit code, stderr and the formula after it."""
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        (root / "SHA256SUMS").write_text(sums)
        script = HERE / "bump-formula.py"
        args = [sys.executable, str(script), tag, str(root / "SHA256SUMS")]
        if not check_only:
            (root / "tiles.rb").write_text(self.FORMULA if formula is None else formula)
            args.append(str(root / "tiles.rb"))
        if assets is not None:
            (root / "assets.txt").write_text("\n".join(assets) + "\n")
            args.extend(["--assets", str(root / "assets.txt")])
        done = subprocess.run(
            args,
            capture_output=True,
            text=True,
            check=False,
        )
        after = "" if check_only else (root / "tiles.rb").read_text()
        return done.returncode, done.stderr, after

    def assert_refused(
        self,
        tag: str,
        sums: str,
        needle: str,
        formula: str | None = None,
        assets: list[str] | None = None,
    ):
        code, err, after = self.run_script(tag, sums, formula, assets=assets)
        self.assertEqual(code, 1, err)
        self.assertIn("::error::bump-formula:", err)
        self.assertIn(needle, err)
        self.assertEqual(after, self.FORMULA if formula is None else formula)

    def test_check_only_mode_accepts_complete_sums_and_refuses_missing_bottle(self):
        code, err, _ = self.run_script("v0.3.1", self.sums(), check_only=True)
        self.assertEqual(code, 0, err)
        code2, err2, _ = self.run_script("v0.3.1", self.sums(arm_bottle=False), check_only=True)
        self.assertEqual(code2, 1)
        self.assertIn("bottle", err2)

    def test_refuses_when_published_release_assets_omit_either_bottle_or_tarball(self):
        all_assets = [
            "tiles-v0.3.1-aarch64-apple-darwin.tar.gz",
            "tiles-v0.3.1-x86_64-apple-darwin.tar.gz",
            "tiles-0.3.1.arm64_big_sur.bottle.tar.gz",
            "tiles-0.3.1.big_sur.bottle.tar.gz",
            "tiles-v0.3.1-macos.pkg",
            "SHA256SUMS",
            "SHA256SUMS.sig",
            "install.sh",
        ]
        code, err, _ = self.run_script("v0.3.1", self.sums(), check_only=True, assets=all_assets)
        self.assertEqual(code, 0, err)
        for omit in all_assets[:4]:
            with self.subTest(omit=omit):
                remaining = [a for a in all_assets if a != omit]
                self.assert_refused("v0.3.1", self.sums(), f"missing asset {omit}", assets=remaining)

    def test_rewrites_seed_formula_and_populates_bottle_block(self):
        code, err, after = self.run_script("v0.3.1", self.sums())
        self.assertEqual(code, 0, err)
        expected = (
            self.FORMULA.replace("0.3.0", "0.3.1")
            .replace("1a16da185035491f26869898eff2e9efc7d659c7ae975e4099d03ac08875c542", self.ARM)
            .replace("03e5e19b56eca007cf590d711c9a580383e5dc13e1935ee5998ebfd854c4ba2e", self.INTEL)
            .replace(
                '  bottle do\n    root_url "https://github.com/tileshq/tiles/releases/download/v0.3.1"\n  end',
                '  bottle do\n'
                '    root_url "https://github.com/tileshq/tiles/releases/download/v0.3.1"\n'
                f'    sha256 cellar: :any_skip_relocation, arm64_big_sur: "{self.ARM_BOTTLE}"\n'
                f'    sha256 cellar: :any_skip_relocation, big_sur:       "{self.INTEL_BOTTLE}"\n'
                '  end',
            )
        )
        self.assertEqual(after, expected)

    def test_rewrites_populated_bottle_formula_to_next_release(self):
        code, err, v031 = self.run_script("v0.3.1", self.sums("v0.3.1"))
        self.assertEqual(code, 0, err)
        arm2, intel2, ab2, ib2 = "3" * 64, "4" * 64, "5" * 64, "6" * 64
        sums2 = self.sums("v0.3.2", arm_sha=arm2, intel_sha=intel2, arm_bottle_sha=ab2, intel_bottle_sha=ib2)
        code2, err2, v032 = self.run_script("v0.3.2", sums2, v031)
        self.assertEqual(code2, 0, err2)
        expected = (
            v031.replace("0.3.1", "0.3.2")
            .replace(self.ARM, arm2)
            .replace(self.INTEL, intel2)
            .replace(self.ARM_BOTTLE, ab2)
            .replace(self.INTEL_BOTTLE, ib2)
        )
        self.assertEqual(v032, expected)

    def test_transitions_bottle_tags_when_homebrew_retires_oldest_macos(self):
        code, err, v031 = self.run_script("v0.3.1", self.sums("v0.3.1", codename="big_sur"))
        self.assertEqual(code, 0, err)
        ab2, ib2 = "7" * 64, "8" * 64
        sums2 = self.sums("v0.3.2", codename="monterey", arm_bottle_sha=ab2, intel_bottle_sha=ib2)
        code2, err2, v032 = self.run_script("v0.3.2", sums2, v031)
        self.assertEqual(code2, 0, err2)
        self.assertIn(f'    sha256 cellar: :any_skip_relocation, arm64_monterey: "{ab2}"\n', v032)
        self.assertIn(f'    sha256 cellar: :any_skip_relocation, monterey:       "{ib2}"\n', v032)
        self.assertNotIn("big_sur", v032)
        mismatched = self.sums("v0.3.2", codename="monterey", intel_codename="big_sur")
        self.assert_refused("v0.3.2", mismatched, "bottle", v031)

    def test_bumps_across_version_prefix_such_as_0_3_1_to_0_3_10(self):
        code, err, v031 = self.run_script("v0.3.1", self.sums("v0.3.1"))
        self.assertEqual(code, 0, err)
        for next_tag in ("v0.3.10", "v10.3.1"):
            with self.subTest(next_tag=next_tag):
                next_ver = next_tag.removeprefix("v")
                code2, err2, bumped = self.run_script(next_tag, self.sums(next_tag), v031)
                self.assertEqual(code2, 0, err2)
                self.assertIn(f'assert_match "{next_ver}"', bumped)
                self.assertIn(f'root_url "https://github.com/tileshq/tiles/releases/download/{next_tag}"', bumped)

    def test_refuses_unbottled_published_sums(self):
        sums = (HERE.parent / "fixtures/homebrew/SHA256SUMS-v0.2.0").read_text()
        self.assert_refused("v0.2.0", sums, "bottle")

    def test_a_second_run_changes_nothing(self):
        _, _, once = self.run_script("v0.3.1", self.sums())
        code, err, twice = self.run_script("v0.3.1", self.sums(), once)
        self.assertEqual((code, twice), (0, once), err)

    def test_refuses_a_prerelease(self):
        for tag in ("v0.3.1-rc.1", "v0.3.1-beta", "0.3.1", "v0.3"):
            self.assert_refused(tag, self.sums(tag), "prerelease")

    def test_refuses_sums_without_either_tarball_or_bottle(self):
        self.assert_refused("v0.3.1", self.sums(arm=False), "aarch64-apple-darwin")
        self.assert_refused("v0.3.1", self.sums(intel=False), "x86_64-apple-darwin")
        self.assert_refused("v0.3.1", self.sums(arm_bottle=False), "bottle")
        self.assert_refused("v0.3.1", self.sums(intel_bottle=False), "bottle")

    def test_refuses_another_tags_sums(self):
        self.assert_refused("v0.3.1", self.sums("v0.3.0"), "tiles-v0.3.1-aarch64-apple-darwin.tar.gz")

    def test_refuses_a_repeated_asset_and_a_line_it_cannot_read(self):
        repeat_tarball = f"{'e' * 64}  tiles-v0.3.1-x86_64-apple-darwin.tar.gz\n"
        self.assert_refused("v0.3.1", self.sums(extra=repeat_tarball), "2 lines")
        repeat_bottle = f"{'f' * 64}  tiles-0.3.1.arm64_big_sur.bottle.tar.gz\n"
        self.assert_refused("v0.3.1", self.sums(extra=repeat_bottle), "bottle")
        self.assert_refused("v0.3.1", self.sums(extra="nonsense\n"), "line 7")

    def test_refuses_other_hashes_for_the_version_already_pinned(self):
        self.assert_refused("v0.3.0", self.sums("v0.3.0"), "would change it")
        _, _, v031 = self.run_script("v0.3.1", self.sums("v0.3.1"))
        self.assert_refused("v0.3.1", self.sums("v0.3.1", arm_bottle_sha="9" * 64), "would change it", v031)

    def test_refuses_to_move_back_to_an_older_version(self):
        self.assert_refused("v0.2.9", self.sums("v0.2.9"), "would change it")

    def test_refuses_a_formula_of_another_shape(self):
        no_test = re.sub(r"assert_match.*\n", "", self.FORMULA)
        self.assert_refused("v0.3.1", self.sums(), "test block", no_test)
        no_intel = re.sub(r"  else\n.*?\n  end\n", "  end\n", self.FORMULA, flags=re.S)
        self.assert_refused("v0.3.1", self.sums(), "one url", no_intel)
        stanza = self.FORMULA.replace('  license "', '  version "0.3.0"\n  license "')
        self.assert_refused("v0.3.1", self.sums(), "does not rewrite", stanza)
        no_bottle = re.sub(r"\n  # Release builds.*?\n  end\n", "\n", self.FORMULA, flags=re.S)
        self.assert_refused("v0.3.1", self.sums(), "bottle block", no_bottle)
        wrong_root = self.FORMULA.replace(
            'root_url "https://github.com/tileshq/tiles/releases/download/v0.3.0"',
            'root_url "https://ghcr.io/v2/tileshq/tap"',
        )
        self.assert_refused("v0.3.1", self.sums(), "bottle block", wrong_root)
        partial_bottle = self.FORMULA.replace(
            '    root_url "https://github.com/tileshq/tiles/releases/download/v0.3.0"\n',
            '    root_url "https://github.com/tileshq/tiles/releases/download/v0.3.0"\n'
            f'    sha256 cellar: :any_skip_relocation, arm64_big_sur: "{self.ARM_BOTTLE}"\n',
        )
        self.assert_refused("v0.3.1", self.sums(), "bottle block", partial_bottle)
        two_bottles = self.FORMULA.replace(
            "  depends_on :macos",
            '  bottle do\n    root_url "https://github.com/tileshq/tiles/releases/download/v0.3.0"\n  end\n\n  depends_on :macos',
        )
        self.assert_refused("v0.3.1", self.sums(), "bottle block", two_bottles)
        valid_plus_malformed = self.FORMULA.replace(
            "  depends_on :macos",
            "  bottle do\n    rebuild 1\n  end\n\n  depends_on :macos",
        )
        self.assert_refused("v0.3.1", self.sums(), "bottle block", valid_plus_malformed)
        mismatched = self.FORMULA.replace(
            'root_url "https://github.com/tileshq/tiles/releases/download/v0.3.0"',
            'root_url "https://github.com/tileshq/tiles/releases/download/v0.2.9"',
        )
        self.assert_refused("v0.3.1", self.sums(), "more than one version", mismatched)

    def _assert_signing_key_isolated(self, workflow_text: str):
        """Parse release workflow YAML and assert secrets.TILES_SIGNING_KEY is strictly isolated."""
        doc = yaml_subset(workflow_text)
        top_env = doc.get("env") or {}
        for k, v in top_env.items():
            self.assertNotIn("TILES_SIGNING_KEY", f"{k}={v}", "top-level env must not read TILES_SIGNING_KEY")

        jobs = doc["jobs"]
        preflight_reads = []
        publish_sign_steps = []
        for job_name, job in jobs.items():
            job_env = job.get("env") or {}
            for k, v in job_env.items():
                self.assertNotIn(
                    "TILES_SIGNING_KEY",
                    f"{k}={v}",
                    f"job {job_name}.env must not reference TILES_SIGNING_KEY",
                )
            for field, val in job.items():
                if field not in ("steps", "env"):
                    self.assertNotIn(
                        "secrets.TILES_SIGNING_KEY",
                        str(val),
                        f"job {job_name}.{field} must not reference secrets.TILES_SIGNING_KEY",
                    )
            for idx, step in enumerate(job.get("steps", [])):
                step_env = step.get("env") or {}
                refs_in_env = [
                    (k, str(v))
                    for k, v in step_env.items()
                    if "TILES_SIGNING_KEY" in str(k) or "TILES_SIGNING_KEY" in str(v)
                ]
                other_refs = [
                    field
                    for field, val in step.items()
                    if field != "env" and "secrets.TILES_SIGNING_KEY" in str(val)
                ]
                self.assertEqual(
                    other_refs,
                    [],
                    f"job {job_name} step {idx} references secrets.TILES_SIGNING_KEY outside env: {other_refs}",
                )
                if not refs_in_env:
                    continue
                if job_name == "preflight":
                    self.assertNotIn("if", step, "preflight secret check must not have an if guard")
                    self.assertEqual(
                        refs_in_env,
                        [("HAS_SIGNING_KEY", "${{ secrets.TILES_SIGNING_KEY != '' }}")],
                        "preflight may check only presence of secrets.TILES_SIGNING_KEY",
                    )
                    preflight_reads.append(idx)
                elif job_name == "publish":
                    self.assertNotIn("if", step, "publish signing step must not have an if guard")
                    self.assertEqual(
                        refs_in_env,
                        [("TILES_SIGNING_KEY", "${{ secrets.TILES_SIGNING_KEY }}")],
                        "publish signing step must pass only TILES_SIGNING_KEY",
                    )
                    self.assertNotIn("GH_TOKEN", step_env, "publish signing step must not hold GH_TOKEN")
                    publish_sign_steps.append(idx)
                else:
                    self.fail(f"job {job_name} step {idx} must not read TILES_SIGNING_KEY: {refs_in_env}")

        self.assertEqual(len(preflight_reads), 1, "preflight must check TILES_SIGNING_KEY once")
        self.assertEqual(len(publish_sign_steps), 1, "publish must sign with TILES_SIGNING_KEY in exactly one step")
        return doc

    def test_signing_key_isolation_guard_rejects_leaks_and_if_guards_and_ignores_comments(self):
        workflow = (HERE.parent / ".github/workflows/release.yml").read_text()
        self._assert_signing_key_isolated(workflow)

        with_comment = workflow.replace(
            "      - name: Build the Homebrew bottles for every Mac\n",
            "      # Harmless note mentioning secrets.TILES_SIGNING_KEY\n"
            "      - name: Build the Homebrew bottles for every Mac\n",
            1,
        )
        self._assert_signing_key_isolated(with_comment)

        with_if_false = workflow.replace(
            "      - name: Sign SHA256SUMS with the release key\n",
            "      - name: Sign SHA256SUMS with the release key\n        if: false\n",
            1,
        )
        with self.assertRaises(AssertionError):
            self._assert_signing_key_isolated(with_if_false)

        job_level_env = workflow.replace(
            "  publish:\n    needs: package\n",
            "  publish:\n    needs: package\n    env:\n      TILES_SIGNING_KEY: ${{ secrets.TILES_SIGNING_KEY }}\n",
            1,
        ).replace(
            "        env:\n          TILES_SIGNING_KEY: ${{ secrets.TILES_SIGNING_KEY }}\n",
            "",
            1,
        )
        with self.assertRaises(AssertionError):
            self._assert_signing_key_isolated(job_level_env)

        leaked_to_package = workflow.replace(
            "      - name: Build the Homebrew bottles for every Mac\n        env:\n          TAG: ${{ github.ref_name }}\n",
            "      - name: Build the Homebrew bottles for every Mac\n        env:\n          TAG: ${{ github.ref_name }}\n          TILES_SIGNING_KEY: ${{ secrets.TILES_SIGNING_KEY }}\n",
            1,
        )
        with self.assertRaises(AssertionError):
            self._assert_signing_key_isolated(leaked_to_package)

    def _assert_tap_key_isolated(self, workflow_text: str):
        """Parse release workflow YAML and assert secrets.TAP_DEPLOY_KEY is read only by preflight's presence check and one bump-formula step."""
        doc = yaml_subset(workflow_text)
        for k, v in (doc.get("env") or {}).items():
            self.assertNotIn("TAP_DEPLOY_KEY", f"{k}={v}", "top-level env must not read TAP_DEPLOY_KEY")
        preflight_reads = []
        bump_reads = []
        for job_name, job in doc["jobs"].items():
            for field, val in job.items():
                if field != "steps":
                    self.assertNotIn(
                        "TAP_DEPLOY_KEY",
                        str(val),
                        f"job {job_name}.{field} must not reference TAP_DEPLOY_KEY",
                    )
            for idx, step in enumerate(job.get("steps", [])):
                step_env = step.get("env") or {}
                refs_in_env = [
                    (k, str(v))
                    for k, v in step_env.items()
                    if "TAP_DEPLOY_KEY" in str(k) or "TAP_DEPLOY_KEY" in str(v)
                ]
                other_refs = [
                    field
                    for field, val in step.items()
                    if field != "env" and "secrets.TAP_DEPLOY_KEY" in str(val)
                ]
                self.assertEqual(
                    other_refs,
                    [],
                    f"job {job_name} step {idx} references secrets.TAP_DEPLOY_KEY outside env: {other_refs}",
                )
                if not refs_in_env:
                    continue
                self.assertNotIn("if", step, f"job {job_name} step {idx} reads TAP_DEPLOY_KEY behind an if guard")
                if job_name == "preflight":
                    self.assertEqual(
                        refs_in_env,
                        [("HAS_TAP_KEY", "${{ secrets.TAP_DEPLOY_KEY != '' }}")],
                        "preflight may check only presence of secrets.TAP_DEPLOY_KEY",
                    )
                    preflight_reads.append(idx)
                elif job_name == "bump-formula":
                    self.assertEqual(
                        refs_in_env,
                        [("TAP_DEPLOY_KEY", "${{ secrets.TAP_DEPLOY_KEY }}")],
                        "bump-formula's key step must pass only TAP_DEPLOY_KEY",
                    )
                    self.assertNotIn("GH_TOKEN", step_env, "the tap key step must not hold GH_TOKEN")
                    bump_reads.append(idx)
                else:
                    self.fail(f"job {job_name} step {idx} must not read TAP_DEPLOY_KEY: {refs_in_env}")
        self.assertEqual(len(preflight_reads), 1, "preflight must check TAP_DEPLOY_KEY once")
        self.assertEqual(len(bump_reads), 1, "bump-formula must read TAP_DEPLOY_KEY in exactly one step")
        return doc

    def test_tap_key_isolation_guard_rejects_leaks_and_if_guards(self):
        workflow = (HERE.parent / ".github/workflows/release.yml").read_text()
        self._assert_tap_key_isolated(workflow)

        key_step = "      - name: Write the tap's deploy key\n"
        self.assertIn(key_step, workflow)
        with_if_false = workflow.replace(key_step, key_step + "        if: false\n", 1)
        with self.assertRaises(AssertionError):
            self._assert_tap_key_isolated(with_if_false)

        job_level_env = workflow.replace(
            "  bump-formula:\n    needs: publish\n",
            "  bump-formula:\n    needs: publish\n    env:\n      TAP_DEPLOY_KEY: ${{ secrets.TAP_DEPLOY_KEY }}\n",
            1,
        )
        self.assertNotEqual(job_level_env, workflow)
        with self.assertRaises(AssertionError):
            self._assert_tap_key_isolated(job_level_env)

        bottle_step = "          BOTTLE_CODENAME: ${{ needs.bottle-tag.outputs.codename }}\n"
        self.assertIn(bottle_step, workflow)
        leaked_to_package = workflow.replace(
            bottle_step, bottle_step + "          TAP_DEPLOY_KEY: ${{ secrets.TAP_DEPLOY_KEY }}\n", 1
        )
        with self.assertRaises(AssertionError):
            self._assert_tap_key_isolated(leaked_to_package)

    def test_release_workflow_builds_checks_and_signs_bottles_with_tap_key_isolated(self):
        workflow = (HERE.parent / ".github/workflows/release.yml").read_text()
        self._assert_signing_key_isolated(workflow)
        doc = self._assert_tap_key_isolated(workflow)
        jobs = doc["jobs"]

        self.assertEqual(list(jobs)[-1], "bump-formula", "bump-formula must be the last job")
        bump_job = jobs["bump-formula"]
        self.assertEqual(bump_job.get("needs"), "publish")
        self.assertEqual(bump_job.get("environment"), "release")
        self.assertEqual(bump_job.get("permissions"), {"contents": "read"})

        # Homebrew runs only in a job with no secret and no token that can write.
        tag_job = jobs["bottle-tag"]
        self.assertEqual(tag_job.get("needs"), ["gate", "preflight"])
        self.assertEqual(tag_job.get("if"), "needs.gate.outputs.channel == 'stable'")
        self.assertEqual(tag_job.get("runs-on"), "macos-15")
        self.assertNotIn("environment", tag_job)
        self.assertEqual(tag_job.get("permissions"), {"contents": "read"})
        self.assertNotIn("secrets.", str(tag_job))
        self.assertEqual(tag_job.get("outputs"), {"codename": "${{ steps.tag.outputs.codename }}"})
        tag_step = [step for step in tag_job["steps"] if step.get("id") == "tag"]
        self.assertEqual(len(tag_step), 1)
        self.assertNotIn("if", tag_step[0])
        self.assertNotIn("env", tag_step[0])

        # No job's checkout leaves its token on disk, least of all where Homebrew's Ruby runs.
        for job_name, job in jobs.items():
            for step in job.get("steps", []):
                if str(step.get("uses", "")).startswith("actions/checkout@"):
                    self.assertIs(
                        (step.get("with") or {}).get("persist-credentials"),
                        False,
                        f"job {job_name}'s checkout must set persist-credentials: false",
                    )
        tag_checkouts = [s for s in tag_job["steps"] if str(s.get("uses", "")).startswith("actions/checkout@")]
        self.assertEqual(len(tag_checkouts), 1)

        # sign holds the Apple secrets, so it takes nothing from bottle-tag and
        # leaves the bottles to package, which holds no secret (ADR-216).
        sign_job = jobs["sign"]
        self.assertEqual(sign_job.get("permissions"), {"contents": "read"}, "sign holds the Apple secrets and must only read")
        self.assertEqual(sign_job.get("needs"), ["gate", "build"])
        package_job = jobs["package"]
        self.assertEqual(package_job.get("permissions"), {"contents": "read"})
        self.assertEqual(sorted(package_job.get("needs")), ["bottle-tag", "sign"])
        self.assertNotIn("environment", package_job)
        self.assertNotIn("secrets.", str(package_job))
        for job_name in ("sign", "package"):
            runs = [re.split(r"[\s;|&()\"'`$]+", str(step.get("run", ""))) for step in jobs[job_name]["steps"]]
            for run in runs:
                self.assertNotIn("brew", run, f"{job_name} must not run Homebrew")
                self.assertNotIn("scripts/homebrew-bottle-tag.sh", run, f"{job_name} must not run Homebrew")
        runs = [re.split(r"[\s;|&()\"'`$]+", str(step.get("run", ""))) for step in sign_job["steps"]]
        self.assertEqual(len([run for run in runs if "scripts/sign-macos.sh" in run]), 1)
        self.assertEqual([run for run in runs if "scripts/bottle-macos.sh" in run], [])
        package_steps = package_job["steps"]
        runs = [re.split(r"[\s;|&()\"'`$]+", str(step.get("run", ""))) for step in package_steps]
        bottles = [i for i, run in enumerate(runs) if "scripts/bottle-macos.sh" in run]
        self.assertEqual(len(bottles), 1)
        bottle_step = package_steps[bottles[0]]
        self.assertNotIn("if", bottle_step)
        self.assertEqual(
            bottle_step.get("env"),
            {"TAG": "${{ github.ref_name }}", "BOTTLE_CODENAME": "${{ needs.bottle-tag.outputs.codename }}"},
        )
        self.assertEqual(bottle_step.get("run"), 'sh scripts/bottle-macos.sh dist "$TAG" "$BOTTLE_CODENAME"')

    def test_release_bottle_pipeline_dry_run_end_to_end(self):
        """Dry-run of release.yml's sign -> package's bottles -> publish sums/sig/upload -> bump-formula path with a throwaway key."""
        import tarfile

        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        dist = root / "dist"
        dist.mkdir()
        tag, version = "v0.3.1", "0.3.1"

        for target, body in (("aarch64-apple-darwin", b"arm64-tiles"), ("x86_64-apple-darwin", b"x86_64-tiles")):
            name = f"tiles-{tag}-{target}"
            src = root / "src" / name
            src.mkdir(parents=True)
            (src / "tiles").write_bytes(body)
            (src / "tiles").chmod(0o755)
            (src / "LICENSE").write_text("licence\n")
            (src / "LICENSE-design").write_text("design\n")
            archive = dist / f"{name}.tar.gz"
            with tarfile.open(archive, "w:gz") as tf:
                tf.add(src, arcname=name)
            digest = hashlib.sha256(archive.read_bytes()).hexdigest()
            (dist / f"{archive.name}.sha256").write_text(f"{digest}  {archive.name}\n")

        fakebin = root / "fakebin"
        fakebin.mkdir()
        brew_stub = fakebin / "brew"
        brew_stub.write_text(
            "#!/bin/sh\n"
            '[ "${1:-}" = ruby ] && [ "${2:-}" = -e ] && [ -n "${3:-}" ] || exit 2\n'
            "printf 'oldest-allowed 11\\ntahoe 26\\nmonterey 12\\nbig_sur 11\\ncatalina 10.15\\n'\n"
        )
        brew_stub.chmod(0o755)
        env = {"PATH": f"{fakebin}:/usr/bin:/bin"}
        sign = subprocess.run(["sh", str(HERE / "sign-macos.sh"), str(dist)], env=env, capture_output=True, text=True)
        self.assertEqual(sign.returncode, 0, sign.stderr)

        pkg = dist / f"tiles-{tag}-macos.pkg"
        pkg.write_bytes(b"stub-pkg")
        (dist / f"{pkg.name}.sha256").write_text(f"{hashlib.sha256(pkg.read_bytes()).hexdigest()}  {pkg.name}\n")

        # Run release.yml's bottle-tag step against the stub `brew`, then package's bottle step with its output.
        workflow = yaml_subset((HERE.parent / ".github/workflows/release.yml").read_text())
        (root / "scripts").mkdir()
        for name in ("install.sh", "bottle-macos.sh", "homebrew-bottle-tag.sh"):
            shutil.copy2(HERE / name, root / "scripts" / name)
        tag_step = next(s for s in workflow["jobs"]["bottle-tag"]["steps"] if s.get("id") == "tag")
        github_output = root / "github-output"
        github_output.write_text("")
        read_tag = subprocess.run(
            ["bash", "-e", "-c", tag_step["run"]],
            cwd=root,
            env={**env, "GITHUB_OUTPUT": str(github_output)},
            capture_output=True,
            text=True,
        )
        self.assertEqual(read_tag.returncode, 0, read_tag.stderr)
        self.assertEqual(github_output.read_text(), "codename=big_sur\n")
        codename = github_output.read_text().strip().split("=", 1)[1]
        failing_brew = root / "failing-brew"
        failing_brew.mkdir()
        (failing_brew / "brew").write_text("#!/bin/sh\nexit 1\n")
        (failing_brew / "brew").chmod(0o755)
        failed_output = root / "github-output-failed"
        failed_output.write_text("")
        failed_tag = subprocess.run(
            ["bash", "-e", "-c", tag_step["run"]],
            cwd=root,
            env={"PATH": f"{failing_brew}:/usr/bin:/bin", "GITHUB_OUTPUT": str(failed_output)},
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(failed_tag.returncode, 0, "a failing Homebrew query must fail the bottle-tag job")
        self.assertEqual(failed_output.read_text(), "")

        bottle_step = next(
            s for s in workflow["jobs"]["package"]["steps"] if s.get("name") == "Build the Homebrew bottles for every Mac"
        )
        bottle = subprocess.run(
            ["bash", "-e", "-c", bottle_step["run"]],
            cwd=root,
            env={"PATH": "/usr/bin:/bin", "TAG": tag, "BOTTLE_CODENAME": codename},
            capture_output=True,
            text=True,
        )
        self.assertEqual(bottle.returncode, 0, bottle.stderr)

        # Execute publish's actual hash-check, upload, and bump-formula check steps verbatim.
        publish_steps = {s.get("name"): s for s in workflow["jobs"]["publish"]["steps"] if "name" in s}
        bump_steps = {s.get("name"): s for s in workflow["jobs"]["bump-formula"]["steps"] if "name" in s}
        publish_script = publish_steps["Check every tarball, bottle and the package against its hash"]["run"]

        # An extra unhashed tarball must be refused by publish's hash check.
        extra = dist / f"tiles-{tag}-extra.tar.gz"
        extra.write_bytes(b"extra")
        pub_extra = subprocess.run(
            ["sh", "-c", publish_script],
            cwd=dist,
            env={**env, "TAG": tag},
            capture_output=True,
            text=True,
        )
        self.assertNotEqual(pub_extra.returncode, 0, "publish must refuse an extra unhashed tarball")
        extra.unlink()
        for leftover in ("SHA256SUMS", "install.sh"):
            if (dist / leftover).exists():
                (dist / leftover).unlink()

        # Each of the five release files, gone together with its hash, stops publish: the
        # sums would still match the files left, so only the explicit list catches it.
        aside = root / "aside"
        aside.mkdir()
        for missing, message in (
            (f"tiles-{tag}-aarch64-apple-darwin.tar.gz", f"missing release file tiles-{tag}-aarch64-apple-darwin.tar.gz"),
            (f"tiles-{tag}-x86_64-apple-darwin.tar.gz", f"missing release file tiles-{tag}-x86_64-apple-darwin.tar.gz"),
            (f"tiles-{version}.arm64_big_sur.bottle.tar.gz", f"expected 1 arm64 bottle for {tag}, found 0"),
            (f"tiles-{version}.big_sur.bottle.tar.gz", f"missing release file tiles-{version}.big_sur.bottle.tar.gz"),
            (f"tiles-{tag}-macos.pkg", f"missing release file tiles-{tag}-macos.pkg"),
        ):
            with self.subTest(missing=missing):
                for name in (missing, f"{missing}.sha256"):
                    (dist / name).rename(aside / name)
                try:
                    pub_missing = subprocess.run(
                        ["sh", "-c", publish_script],
                        cwd=dist,
                        env={**env, "TAG": tag},
                        capture_output=True,
                        text=True,
                    )
                    self.assertNotEqual(pub_missing.returncode, 0, f"publish must refuse a release without {missing}")
                    self.assertIn(message, pub_missing.stdout + pub_missing.stderr)
                    self.assertFalse((dist / "SHA256SUMS").exists(), f"publish wrote SHA256SUMS without {missing}")
                finally:
                    for name in (missing, f"{missing}.sha256"):
                        (aside / name).rename(dist / name)
                    for leftover in ("SHA256SUMS", "install.sh"):
                        if (dist / leftover).exists():
                            (dist / leftover).unlink()

        pub = subprocess.run(
            ["sh", "-c", publish_script],
            cwd=dist,
            env={**env, "TAG": tag},
            capture_output=True,
            text=True,
        )
        self.assertEqual(pub.returncode, 0, pub.stdout + pub.stderr)

        key = root / "throwaway-key"
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-C", "tiles-release", "-f", str(key)], check=True, env=env)
        subprocess.run(["ssh-keygen", "-q", "-Y", "sign", "-f", str(key), "-n", "tiles-release", str(dist / "SHA256SUMS")], check=True, env=env)
        allowed = root / "allowed_signers"
        allowed.write_text(f'tiles-release namespaces="tiles-release" {(root / "throwaway-key.pub").read_text().strip()}\n')
        verify = subprocess.run(
            ["ssh-keygen", "-Y", "verify", "-f", str(allowed), "-I", "tiles-release", "-n", "tiles-release", "-s", str(dist / "SHA256SUMS.sig")],
            input=(dist / "SHA256SUMS").read_bytes(),
            env=env,
            capture_output=True,
        )
        self.assertEqual(verify.returncode, 0, verify.stderr.decode())

        # Run release.yml's actual upload step against a stub `gh` and verify both bottles are uploaded.
        upload_script = publish_steps["Create the release and upload"]["run"]
        uploaded_file = root / "uploaded.txt"
        gh_stub = fakebin / "gh"
        gh_stub.write_text(
            "#!/bin/sh\n"
            "for arg in \"$@\"; do\n"
            f'  [ -f "$arg" ] && printf "%s\\n" "$arg" >> "{uploaded_file}"\n'
            "done\n"
        )
        gh_stub.chmod(0o755)
        up = subprocess.run(
            ["sh", "-c", upload_script],
            cwd=dist,
            env={**env, "TAG": tag, "RELEASES_REPO": "tileshq/tiles", "GH_TOKEN": "stub"},
            capture_output=True,
            text=True,
        )
        self.assertEqual(up.returncode, 0, up.stdout + up.stderr)
        uploaded = set(uploaded_file.read_text().splitlines())
        self.assertIn(f"tiles-{version}.arm64_big_sur.bottle.tar.gz", uploaded)
        self.assertIn(f"tiles-{version}.big_sur.bottle.tar.gz", uploaded)

        # Run release.yml's actual bump-formula check step against a stub `gh` + throwaway key:
        # passes when all uploaded assets are present and refuses when either bottle is missing.
        bump_check_script = bump_steps["Check the published release and its signed sums"]["run"]
        bump_ws = root / "bump-ws"
        (bump_ws / "scripts").mkdir(parents=True)
        shutil.copy2(HERE / "bump-formula.py", bump_ws / "scripts/bump-formula.py")
        throwaway_pub = (root / "throwaway-key.pub").read_text().strip()
        (bump_ws / "scripts/install.sh").write_text(f"signing_key='{throwaway_pub}'\n")
        bump_gh = fakebin / "gh"
        bump_gh.write_text(
            "#!/bin/sh\n"
            "set -eu\n"
            'if [ "$1" = release ] && [ "$2" = view ]; then\n'
            '  case " $* " in\n'
            '    *" --json isDraft,isPrerelease "*) echo "false false" ;;\n'
            '    *" --json assets "*) cat "$STUB_ASSETS" ;;\n'
            '    *) exit 1 ;;\n'
            '  esac\n'
            'elif [ "$1" = release ] && [ "$2" = download ]; then\n'
            '  dir=""\n'
            '  while [ $# -gt 0 ]; do\n'
            '    if [ "$1" = --dir ]; then dir="$2"; shift 2; else shift; fi\n'
            '  done\n'
            f'  cp "{dist}/SHA256SUMS" "{dist}/SHA256SUMS.sig" "$dir/"\n'
            "else\n"
            "  exit 1\n"
            "fi\n"
        )
        bump_gh.chmod(0o755)
        rt_ok = root / "runner-temp-ok"
        rt_ok.mkdir()
        bump_ok = subprocess.run(
            ["sh", "-c", bump_check_script],
            cwd=bump_ws,
            env={
                "PATH": f"{fakebin}:/usr/bin:/bin",
                "TAG": tag,
                "RELEASES_REPO": "tileshq/tiles",
                "GH_TOKEN": "stub",
                "RUNNER_TEMP": str(rt_ok),
                "STUB_ASSETS": str(uploaded_file),
            },
            capture_output=True,
            text=True,
        )
        self.assertEqual(bump_ok.returncode, 0, bump_ok.stdout + bump_ok.stderr)

        missing_bottle_assets = root / "missing-bottle-assets.txt"
        missing_bottle_assets.write_text(
            "\n".join(a for a in uploaded_file.read_text().splitlines() if "arm64_big_sur.bottle" not in a) + "\n"
        )
        rt_bad = root / "runner-temp-bad"
        rt_bad.mkdir()
        bump_missing = subprocess.run(
            ["sh", "-c", bump_check_script],
            cwd=bump_ws,
            env={
                "PATH": f"{fakebin}:/usr/bin:/bin",
                "TAG": tag,
                "RELEASES_REPO": "tileshq/tiles",
                "GH_TOKEN": "stub",
                "RUNNER_TEMP": str(rt_bad),
                "STUB_ASSETS": str(missing_bottle_assets),
            },
            capture_output=True,
            text=True,
        )
        self.assertEqual(bump_missing.returncode, 1, bump_missing.stdout + bump_missing.stderr)
        self.assertIn("missing asset tiles-0.3.1.arm64_big_sur.bottle.tar.gz", bump_missing.stderr)

        formula = root / "tiles.rb"
        formula.write_text(self.FORMULA)
        check = subprocess.run(
            [sys.executable, str(HERE / "bump-formula.py"), tag, str(dist / "SHA256SUMS"), "--assets", str(uploaded_file)],
            capture_output=True,
            text=True,
        )
        self.assertEqual(check.returncode, 0, check.stderr)
        bump = subprocess.run(
            [sys.executable, str(HERE / "bump-formula.py"), tag, str(dist / "SHA256SUMS"), str(formula), "--assets", str(uploaded_file)],
            capture_output=True,
            text=True,
        )
        self.assertEqual(bump.returncode, 0, bump.stderr)

        rewritten = formula.read_text()
        arm_bottle_sha = hashlib.sha256((dist / f"tiles-{version}.arm64_big_sur.bottle.tar.gz").read_bytes()).hexdigest()
        intel_bottle_sha = hashlib.sha256((dist / f"tiles-{version}.big_sur.bottle.tar.gz").read_bytes()).hexdigest()
        self.assertIn(f'root_url "https://github.com/tileshq/tiles/releases/download/{tag}"', rewritten)
        self.assertIn(f'sha256 cellar: :any_skip_relocation, arm64_big_sur: "{arm_bottle_sha}"', rewritten)
        self.assertIn(f'sha256 cellar: :any_skip_relocation, big_sur:       "{intel_bottle_sha}"', rewritten)
        self.assertNotIn("0.3.0", rewritten)

        again = subprocess.run([sys.executable, str(HERE / "bump-formula.py"), tag, str(dist / "SHA256SUMS"), str(formula)], capture_output=True, text=True)
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertEqual(formula.read_text(), rewritten)


class CiMainGate(unittest.TestCase):
    """scripts/ci-main-gate.py skips main's heavy jobs only on a proven tree (ADR-055).

    The fixtures in fixtures/github/ci-main-gate/ are recorded GitHub API
    answers; the replay refuses any call they do not record.
    """

    FIXTURES = HERE.parent / "fixtures/github/ci-main-gate"

    def fixture(self, name: str) -> dict:
        case = json.loads((self.FIXTURES / name).read_text())
        if "base" in case:
            base = self.fixture(case["base"])
            base["responses"].update(case.get("responses", {}))
            case = {**base, **case, "responses": base["responses"]}
        case.setdefault("errors", {})
        return case

    def decide(self, case: dict) -> tuple[bool, str]:
        import urllib.error

        def api(path: str) -> object:
            if path in case["errors"]:
                error = case["errors"][path]
                raise urllib.error.HTTPError(path, error["status"], "Forbidden", {}, None)
            if path not in case["responses"]:
                raise LookupError(f"unrecorded call {path}")
            return json.loads(json.dumps(case["responses"][path]))

        push = case["push"]
        return ci_main_gate.decide(api, push["repo"], push["sha"], push["before"], push["run_id"])

    def test_each_recorded_case(self):
        for name in sorted(p.name for p in self.FIXTURES.glob("*.json")):
            with self.subTest(name):
                case = self.fixture(name)
                skip, line = self.decide(case)
                self.assertEqual(skip, case["skip"], line)
                self.assertIn(case["says"], line)
                self.assertTrue(line.startswith("Skipping the heavy jobs:" if skip else "Running every job:"), line)

    def edited(self, edit) -> tuple[bool, str]:
        case = self.fixture("skip-pr-53.json")
        responses = case["responses"]
        prefix = "/repos/example/tiles"
        edit(
            {
                "pulls": responses[f"{prefix}/commits/c818d1ac66bc669cc7f543bb1b4c77ae778d7c75/pulls"],
                "compare": responses[f"{prefix}/compare/67c93c3d154cec50c5230e34eec8d7859fa30504...be5c99033f3856e92e3148d32bf38a54d0e26e13"],
                "runs": responses[f"{prefix}/actions/workflows/388022651/runs?event=pull_request&head_sha=be5c99033f3856e92e3148d32bf38a54d0e26e13&per_page=100"],
                "jobs": responses[f"{prefix}/actions/runs/39727041782/jobs?filter=latest&per_page=100"],
            }
        )
        return self.decide(case)

    def test_runs_everything_for_a_commit_in_two_pull_requests(self):
        skip, line = self.edited(lambda r: r["pulls"].append(dict(r["pulls"][0], number=54)))
        self.assertFalse(skip)
        self.assertIn("belongs to 2 pull requests", line)

    def test_runs_everything_when_the_head_lacks_main_before_the_push(self):
        skip, line = self.edited(lambda r: r["compare"].update(status="diverged"))
        self.assertFalse(skip)
        self.assertIn("compare says diverged", line)

    def test_runs_everything_when_a_job_was_skipped_or_cancelled(self):
        for conclusion in ("skipped", "cancelled"):
            with self.subTest(conclusion):
                skip, line = self.edited(lambda r: r["jobs"]["jobs"][2].update(conclusion=conclusion))
                self.assertFalse(skip)
                self.assertIn(f"job rust (macos-15) of https://github.com/example/tiles/actions/runs/39727041782 is completed with conclusion {conclusion}", line)

    def test_ignores_the_gate_job_skipped_on_the_pull_request_run(self):
        # The jobs API lists a job by its `name:`, not its key in ci.yml.
        gate = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]["main-gate"]
        self.assertEqual(gate["if"], "github.event_name == 'push'")

        def add_gate(r):
            r["jobs"]["jobs"].append({"name": gate["name"], "status": "completed", "conclusion": "skipped"})
            r["jobs"]["total_count"] += 1

        skip, line = self.edited(add_gate)
        self.assertTrue(skip, line)
        self.assertIn("passed all 9 of its jobs", line)

    def test_ignores_the_macos_leg_the_path_filter_skipped_on_the_pull_request_run(self):
        # ADR-239: main runs the macOS leg whatever the gate says, so the pull request's skip does not count.
        macos = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]["rust-macos"]

        def add_macos(r):
            r["jobs"]["jobs"].append({"name": macos["name"], "status": "completed", "conclusion": "skipped"})
            r["jobs"]["total_count"] += 1

        skip, line = self.edited(add_macos)
        self.assertTrue(skip, line)
        self.assertIn("passed all 9 of its jobs", line)

        def add_macos_to_a_failed_run(r):
            add_macos(r)
            r["runs"]["workflow_runs"][0]["conclusion"] = "failure"

        skip, line = self.edited(add_macos_to_a_failed_run)
        self.assertFalse(skip)
        self.assertIn("is completed with conclusion failure", line)

    def test_takes_the_frame_model_the_plan_skipped_on_the_pull_request_run(self):
        # ADR-026, amended 2026-12-31: a pull request's frame model may skip by
        # the plan, and main runs it whatever the gate finds, so a skipped one
        # still lets main skip the other heavy jobs; any other unfinished or
        # failed frame model still runs everything.
        frame = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]["frame-model"]

        def add_frame_model(status, conclusion):
            def edit(r):
                r["jobs"]["jobs"].append({"name": frame["name"], "status": status, "conclusion": conclusion})
                r["jobs"]["total_count"] += 1

            return edit

        skip, line = self.edited(add_frame_model("completed", "skipped"))
        self.assertTrue(skip, line)
        self.assertIn("passed all 10 of its jobs", line)
        for status, conclusion in (("completed", "failure"), ("completed", "cancelled"), ("in_progress", None)):
            with self.subTest(status=status, conclusion=conclusion):
                skip, line = self.edited(add_frame_model(status, conclusion))
                self.assertFalse(skip)
                self.assertIn(f"job {frame['name']} of https://github.com/example/tiles/actions/runs/39727041782 is {status} with conclusion {conclusion}", line)

    def test_leaves_out_exactly_the_jobs_no_pull_request_run_starts(self):
        # A job no pull_request run can start is always listed skipped there, so the gate must
        # leave it out, or no merge would ever skip; every job a pull request runs it reads.
        jobs = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]
        never = {job.get("name", key) for key, job in jobs.items() if not github_job_can_run(jobs, key, "pull_request")}
        self.assertEqual(never, ci_main_gate.PUSH_ONLY_JOBS | {ci_main_gate.GATE_JOB})

    def test_runs_everything_when_another_job_takes_the_gate_jobs_key(self):
        def add_job(r):
            r["jobs"]["jobs"].append({"name": "main-gate", "status": "completed", "conclusion": "skipped"})
            r["jobs"]["total_count"] += 1

        skip, line = self.edited(add_job)
        self.assertFalse(skip)
        self.assertIn("job main-gate of https://github.com/example/tiles/actions/runs/39727041782 is completed with conclusion skipped", line)

    def test_runs_everything_when_the_newest_run_for_the_head_failed(self):
        def add_failed_run(r):
            r["runs"]["workflow_runs"].append(dict(r["runs"]["workflow_runs"][0], id=39727041783, conclusion="failure"))

        skip, line = self.edited(add_failed_run)
        self.assertFalse(skip)
        self.assertIn("is completed with conclusion failure", line)

    def test_runs_everything_when_the_only_run_is_for_another_pull_request(self):
        def other(r):
            r["runs"]["workflow_runs"][0]["pull_requests"] = [{"number": 60, "base": {"ref": "main"}}]

        skip, line = self.edited(other)
        self.assertFalse(skip)
        self.assertIn("has no pull_request run for PR #53's head", line)

    def test_runs_everything_when_a_field_is_missing(self):
        skip, line = self.edited(lambda r: r["pulls"][0].pop("merged_at"))
        self.assertFalse(skip)
        self.assertIn("KeyError: 'merged_at'", line)

    def test_writes_skip_false_when_the_api_cannot_be_reached(self):
        import subprocess

        out = Path(tempfile.mkdtemp()) / "output"
        env = {
            "PATH": "/usr/bin:/bin",
            "GITHUB_API_URL": "http://127.0.0.1:9",
            "GITHUB_REPOSITORY": "example/tiles",
            "GITHUB_SHA": "c818d1ac66bc669cc7f543bb1b4c77ae778d7c75",
            "BEFORE": "67c93c3d154cec50c5230e34eec8d7859fa30504",
            "GITHUB_RUN_ID": "39728350286",
            "GITHUB_OUTPUT": str(out),
        }
        result = subprocess.run([sys.executable, str(HERE / "ci-main-gate.py")], env=env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("Running every job: the GitHub API answer could not be read (URLError", result.stdout)
        self.assertEqual(out.read_text(), "skip=false\n")


class CiPlan(unittest.TestCase):
    """scripts/ci-plan.py skips only what the changed files cannot reach (ADR-064)."""

    def outputs(self, changed, outside: bool = False) -> dict[str, bool]:
        return ci_plan.plan(outside, changed)[0]

    def test_docs_text_alone_skips_the_build_and_formal(self):
        changed = ["docs/adr/ADR-001-x.md", "docs/readme/card.png", "README.md", "CONTRIBUTING.md"]
        self.assertEqual(self.outputs(changed), {"outside": False, "skip-build": True, "skip-deep": True})

    def test_install_md_runs_everything_since_the_installer_test_reads_it(self):
        self.assertIn("install.md", (HERE / "test_install.sh").read_text())
        self.assertEqual(self.outputs(["docs/install.md"]), {"outside": False, "skip-build": False, "skip-deep": False})

    def test_add_ons_skip_only_the_model_tests_and_formal(self):
        changed = ["adapters/pi/index.ts", "docs/surfaces.md"]
        self.assertEqual(self.outputs(changed), {"outside": False, "skip-build": False, "skip-deep": True})

    def test_any_other_file_runs_everything(self):
        for path in (
            "crates/tiles-cli/src/main.rs",
            ".github/workflows/ci.yml",
            "verify/cli/features/bar.md",
            "fuzz/README.md",
            "LICENSE",
            "scripts/ci-plan.py",
            "Cargo.lock",
            "docsite/index.md",
        ):
            with self.subTest(path):
                outputs, line = ci_plan.plan(False, ["docs/surfaces.md", "adapters/pi/index.ts", path])
                self.assertEqual(outputs, {"outside": False, "skip-build": False, "skip-deep": False})
                self.assertIn(path, line)

    def test_no_diff_or_an_empty_one_runs_everything(self):
        for changed in (None, []):
            with self.subTest(changed):
                outputs, line = ci_plan.plan(False, changed)
                self.assertFalse(any(outputs.values()))
                self.assertTrue(line.startswith("Running every job:"), line)

    def test_an_outside_pull_request_waits_for_the_label(self):
        self.assertEqual(self.outputs(["crates/x.rs"], outside=True), {"outside": True, "skip-build": True, "skip-deep": True})
        fork, repo = "someone/tiles", "tileshq/tiles"
        self.assertTrue(ci_plan.is_outside("pull_request", repo, fork, "CONTRIBUTOR", []))
        self.assertTrue(ci_plan.is_outside("pull_request", repo, fork, "NONE", ["bug"]))
        self.assertFalse(ci_plan.is_outside("pull_request", repo, fork, "NONE", ["full-ci"]))
        for association in ("OWNER", "MEMBER", "COLLABORATOR"):
            self.assertFalse(ci_plan.is_outside("pull_request", repo, fork, association, []))
        self.assertFalse(ci_plan.is_outside("pull_request", repo, repo, "CONTRIBUTOR", []))
        for event in ("push", "schedule", "workflow_dispatch"):
            self.assertFalse(ci_plan.is_outside(event, repo, "", "", []))

    def run_plan(self, files: dict[str, str | None], event: str = "pull_request", main: dict[str, str] | None = None, **env: str) -> tuple[str, str]:
        """Runs the script on a pull request's merge commit that adds `files` to
        main, which first holds `main`; a file given None is deleted."""
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root, True)

        def git(*args: str) -> None:
            subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True)

        git("init", "-q", "-b", "main")
        git("config", "user.email", "ci@example.test")
        git("config", "user.name", "CI")
        (root / "Cargo.toml").write_text("[workspace]\n")
        for name, text in (main or {}).items():
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_text(text)
        git("add", "-A")
        git("commit", "-q", "-m", "main")
        git("checkout", "-q", "-b", "change")
        for name, text in files.items():
            if text is None:
                (root / name).unlink()
                continue
            (root / name).parent.mkdir(parents=True, exist_ok=True)
            (root / name).write_text(text)
        git("add", "-A")
        git("commit", "-q", "-m", "change")
        git("checkout", "-q", "main")
        git("merge", "-q", "--no-ff", "-m", "merge", "change")
        out = root / "output"
        base = {"PATH": "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin", "EVENT": event, "REPO": "o/r", "HEAD_REPO": "o/r", "GITHUB_OUTPUT": str(out)}
        result = subprocess.run([sys.executable, str(HERE / "ci-plan.py")], cwd=root, env={**base, **env}, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        # The fuzz job's targets are kept apart, in fuzz_written, from the
        # outputs that skip whole jobs.
        written = out.read_text()
        fuzz = re.findall(r"^fuzz-targets=(.*)\n", written, re.M)
        self.fuzz_written = fuzz[0] if len(fuzz) == 1 else fuzz
        return result.stdout, re.sub(r"^fuzz-targets=.*\n", "", written, flags=re.M)

    def test_reads_a_pull_requests_merge_commit(self):
        line, outputs = self.run_plan({"docs/a.md": "a\n"})
        self.assertIn("All 1 changed files are docs text", line)
        self.assertEqual(outputs, "outside=false\nskip-build=true\nskip-deep=true\nskip-macos=true\nskip-frame-model=true\n")
        line, outputs = self.run_plan({"docs/a.md": "a\n", "crates/x/src/lib.rs": "\n"})
        self.assertIn("crates/x/src/lib.rs is code", line)
        self.assertIn("The macOS leg skips: none of the 2 changed files", line)
        self.assertIn("The frame model skips: none of the 2 changed files is one of its inputs.", line)
        self.assertEqual(outputs, "outside=false\nskip-build=false\nskip-deep=false\nskip-macos=true\nskip-frame-model=true\n")

    def test_writes_run_everything_for_the_daily_run(self):
        line, outputs = self.run_plan({"docs/a.md": "a\n"}, event="schedule")
        self.assertIn("Running every job: this run has no diff to read.", line)
        self.assertEqual(outputs, "outside=false\nskip-build=false\nskip-deep=false\nskip-macos=false\nskip-frame-model=false\n")

    def test_writes_run_everything_when_a_push_names_no_earlier_commit(self):
        line, outputs = self.run_plan({"docs/a.md": "a\n"}, event="push", BEFORE="0" * 40)
        self.assertEqual(outputs, "outside=false\nskip-build=false\nskip-deep=false\nskip-macos=false\nskip-frame-model=false\n")

    def test_an_outside_pull_request_skips_without_reading_the_diff(self):
        line, outputs = self.run_plan({"crates/x.rs": "\n"}, HEAD_REPO="someone/r", AUTHOR_ASSOCIATION="NONE", LABELS='["bug"]')
        self.assertEqual(outputs, "outside=true\nskip-build=true\nskip-deep=true\nskip-macos=true\nskip-frame-model=true\n")
        # The fuzz job skips for it, so the log names no targets to fuzz.
        self.assertIn("only policy and secrets run", line)
        self.assertNotIn("Fuzz", line)
        line, outputs = self.run_plan({"crates/x.rs": "\n"}, HEAD_REPO="someone/r", AUTHOR_ASSOCIATION="NONE", LABELS='["full-ci"]')
        self.assertEqual(outputs, "outside=false\nskip-build=false\nskip-deep=false\nskip-macos=true\nskip-frame-model=true\n")
        self.assertIn("Fuzz runs file_rows, terminal_replies, update_release and warehouse_rows on every pull request", line)

    # The macOS leg's path filter (ADR-239).

    def test_a_file_in_a_folder_the_macos_leg_reads_runs_it(self):
        for path in (
            "crates/tiles-cli/src/main.rs",
            "crates/tiles-omni/src/config.rs",
            "adapters/pi/index.ts",
            "fixtures/compose/a.txt",
            "scripts/install.sh",
            "scripts/test_package.sh",
            "scripts/macos-pkg/Distribution.xml",
            ".github/workflows/ci.yml",
            ".github/actions/x/action.yml",
            ".cargo/config.toml",
            "docs/install.md",
            "rust-toolchain.toml",
            "deny.toml",
            "Cargo.toml",
            "Cargo.lock",
            "fuzz/Cargo.lock",
            "crates/tiles-engine/Cargo.toml",
            "crates/tiles-net/build.rs",
        ):
            with self.subTest(path):
                self.assertTrue(ci_plan.reaches_macos(path, b"nothing about any system\n"))
                skip, line = ci_plan.macos_plan("pull_request", ["crates/tiles-intent/src/lib.rs", path], lambda _: b"\n")
                self.assertFalse(skip)
                self.assertEqual(line, f"The macOS leg runs: {path} can build or test differently on macOS.")

    def test_a_file_that_names_a_platform_in_its_path_or_text_runs_it(self):
        engine = "crates/tiles-engine/src/text.rs"
        for text in (
            b'#[cfg(target_os = "macos")]\nfn fonts() {}\n',
            b"// The fallback on MacOS differs.\n",
            b'#[cfg(target_vendor = "apple")]\n',
            b'#[cfg(not(target_os = "linux"))]\n',
            b"if std::env::consts::OS == \"x\" {}\n",
            b"let triple = \"aarch64-apple-darwin\";\n",
        ):
            with self.subTest(text):
                self.assertTrue(ci_plan.reaches_macos(engine, text))
        self.assertTrue(ci_plan.reaches_macos("crates/tiles-engine/tests/golden-plain/worst-case-macos/bar-dark.png", b"\x89PNG"))
        self.assertFalse(ci_plan.reaches_macos(engine, b"fn wrap(text: &str) {}\n"))
        # A file git cannot show either way counts as reaching macOS.
        self.assertTrue(ci_plan.reaches_macos(engine, None))

    def test_docs_text_never_runs_it_whatever_it_says(self):
        for path in ("docs/adr/ADR-050-macos-system-fonts-behind-inter.md", "README.md", "CONTRIBUTING.md"):
            with self.subTest(path):
                self.assertFalse(ci_plan.reaches_macos(path, b"macOS, Darwin and Apple silicon"))

    def test_only_a_pull_requests_leg_skips(self):
        neutral = ["crates/tiles-intent/src/lib.rs", "crates/tiles-term/src/scene.rs", "docs/a.md"]
        skip, line = ci_plan.macos_plan("pull_request", neutral, lambda _: b"fn f() {}\n")
        self.assertTrue(skip)
        self.assertEqual(line, "The macOS leg skips: none of the 3 changed files can build or test differently on macOS.")
        for event in ("push", "schedule", "workflow_dispatch", ""):
            with self.subTest(event):
                self.assertEqual(ci_plan.macos_plan(event, neutral, lambda _: b"\n")[0], False)
        for changed in (None, []):
            with self.subTest(changed):
                self.assertEqual(ci_plan.macos_plan("pull_request", changed, lambda _: b"\n")[0], False)

    def test_reads_a_files_text_before_and_after_the_pull_request(self):
        line, outputs = self.run_plan({"crates/tiles-engine/src/text.rs": '#[cfg(target_os = "macos")]\nfn f() {}\n'})
        self.assertIn("skip-macos=false\n", outputs)
        self.assertIn("crates/tiles-engine/src/text.rs can build or test differently on macOS", line)
        old = {"crates/tiles-engine/src/fonts.rs": '#[cfg(target_os = "macos")]\nfn f() {}\n'}
        line, outputs = self.run_plan({"crates/tiles-engine/src/fonts.rs": None}, main=old)
        self.assertIn("skip-macos=false\n", outputs)
        # Taking the macOS code out of a file changes macOS as much.
        line, outputs = self.run_plan({"crates/tiles-engine/src/fonts.rs": "fn f() {}\n"}, main=old)
        self.assertIn("skip-macos=false\n", outputs)
        line, outputs = self.run_plan({"crates/tiles-engine/src/fonts.rs": "fn g() {}\n"}, main={"crates/tiles-engine/src/fonts.rs": "fn f() {}\n"})
        self.assertIn("skip-macos=true\n", outputs)
        # A push never skips the leg, whatever it changes.
        line, outputs = self.run_plan({"crates/tiles-intent/src/lib.rs": "\n"}, event="push", BEFORE="0" * 40)
        self.assertIn("skip-macos=false\n", outputs)

    # The fuzz job's targets (ADR-064, amended 2026-12-31).

    ALL_TARGETS = sorted(p.stem for p in (HERE.parent / "fuzz/fuzz_targets").glob("*.rs"))
    SECURITY = ["file_rows", "terminal_replies", "update_release", "warehouse_rows"]

    def fuzz(self, changed, event: str = "pull_request") -> list[str]:
        return ci_plan.fuzz_plan(event, changed)[0]

    def test_every_fuzz_target_has_its_inputs_and_the_security_readers_are_targets(self):
        self.assertEqual(sorted(ci_plan.FUZZ_TARGETS), self.ALL_TARGETS)
        self.assertEqual(len(self.ALL_TARGETS), 11)
        self.assertEqual(sorted(ci_plan.FUZZ_ALWAYS), self.SECURITY)

    def test_a_pull_request_that_reaches_no_fuzzed_reader_runs_only_the_security_readers(self):
        for changed in (
            ["docs/adr/ADR-001-x.md"],
            ["adapters/pi/index.ts", "README.md"],
            ["crates/tiles-engine/src/layout.rs", "crates/tiles-cli/src/main.rs", "crates/tiles-cli/src/pane/mod.rs"],
            ["crates/tiles-cli/src/wrap/compose/mod.rs", "crates/tiles-cli/src/update/mod.rs", "Cargo.lock", "verify/formal/pipe/Pipe.tla"],
            ["scripts/check_pr.py", ".github/workflows/release.yml", "LICENSE"],
        ):
            with self.subTest(changed):
                targets, line = ci_plan.fuzz_plan("pull_request", changed)
                self.assertEqual(targets, self.SECURITY)
                self.assertIn("7 targets skip", line)

    def test_a_pull_request_that_reaches_a_fuzzed_reader_runs_its_target(self):
        cases = {
            "fuzz/fuzz_targets/intent.rs": {"intent"},
            "fuzz/corpus/pane_input/seed-paste": {"pane_input"},
            "crates/tiles-cli/src/pane/wire.rs": {"pane_line"},
            "crates/tiles-cli/src/wrap/compose/input.rs": {"wrap_input"},
            "crates/tiles-cli/src/update/release.rs": set(),
            "crates/tiles-term/src/block.rs": {"block", "compose_stream", "pane_input", "pane_line", "wrap_input"},
            "crates/tiles-term/Cargo.toml": {"block", "compose_stream", "pane_input", "pane_line", "wrap_input"},
            # tiles-term reads tiles-intent, so a change there reaches every target.
            "crates/tiles-intent/src/source.rs": set(self.ALL_TARGETS),
        }
        for path, extra in cases.items():
            with self.subTest(path):
                targets, line = ci_plan.fuzz_plan("pull_request", ["docs/a.md", "crates/tiles-engine/src/x.rs", path])
                self.assertEqual(targets, sorted(set(self.SECURITY) | extra))
                if extra - set(self.SECURITY):
                    self.assertIn(path, line)

    def test_a_file_every_target_reads_or_an_unknown_target_runs_them_all(self):
        for path in (
            "fuzz/Cargo.toml",
            "fuzz/Cargo.lock",
            "fuzz/README.md",
            "fuzz/fuzz_targets/new_reader.rs",
            "fuzz/corpus/new_reader/seed",
            "Cargo.toml",
            "rust-toolchain.toml",
            ".cargo/config.toml",
            ".github/workflows/ci.yml",
            "scripts/ci-plan.py",
        ):
            with self.subTest(path):
                targets, line = ci_plan.fuzz_plan("pull_request", ["docs/a.md", path])
                self.assertEqual(targets, self.ALL_TARGETS)
                self.assertIn(path, line)

    def test_a_push_the_daily_run_and_a_run_by_hand_fuzz_every_target(self):
        for event in ("push", "schedule", "workflow_dispatch", ""):
            for changed in (None, [], ["docs/a.md"], ["crates/tiles-engine/src/x.rs"]):
                with self.subTest(event=event, changed=changed):
                    self.assertEqual(self.fuzz(changed, event), self.ALL_TARGETS)
        for changed in (None, []):
            with self.subTest(changed):
                self.assertEqual(self.fuzz(changed), self.ALL_TARGETS)

    def test_each_targets_inputs_hold_what_its_source_compiles(self):
        """Derived from the sources: every tiles crate a target names, the
        tiles crates those read in turn, and every file it compiles through
        #[path] are among its inputs, so a target cannot reach code its plan
        never looks at."""
        root = HERE.parent

        def path_deps(manifest: Path) -> set[str]:
            text = manifest.read_text()
            named = set(re.findall(r'^(tiles-[\w-]+)\s*=\s*\{[^}]*\bpath\s*=', text, re.M))
            named |= set(re.findall(r"^(tiles-[\w-]+)\.workspace\s*=\s*true", text, re.M))
            return named

        def reached(crates: set[str]) -> set[str]:
            seen, todo = set(), list(crates)
            while todo:
                crate = todo.pop()
                if crate not in seen:
                    seen.add(crate)
                    todo.extend(path_deps(root / "crates" / crate / "Cargo.toml"))
            return seen

        def reaches(path: str, target: str) -> bool:
            # Read apart from the security readers, which run anyway, so their
            # inputs are checked too.
            reach = ci_plan.fuzz_reach(path)
            return reach is None or target in reach

        fuzz_deps = path_deps(root / "fuzz/Cargo.toml")
        self.assertEqual(fuzz_deps, {"tiles-intent", "tiles-term"})
        for target in self.ALL_TARGETS:
            source = (root / "fuzz/fuzz_targets" / f"{target}.rs").read_text()
            crates = {f"tiles-{name}" for name in re.findall(r"\btiles_(\w+)::", source)}
            self.assertTrue(crates, target)
            self.assertLessEqual(crates, fuzz_deps, target)
            for crate in reached(crates):
                with self.subTest(target=target, crate=crate):
                    self.assertTrue(reaches(f"crates/{crate}/src/lib.rs", target))
            for included in re.findall(r'#\[path = "\.\./\.\./([^"]+)"\]', source):
                # A folder: the files of the modules the target declares in it.
                files = [included] if included.endswith(".rs") else [
                    str(p.relative_to(root)) for p in (root / included).rglob("*.rs")
                    if all(re.search(rf"^\s*(pub )?mod {part}\b", source, re.M) for part in p.relative_to(root / included).with_suffix("").parts)
                ]
                self.assertTrue(files, (target, included))
                for path in files:
                    with self.subTest(target=target, path=path):
                        self.assertTrue(reaches(path, target))
            self.assertEqual(ci_plan.fuzz_reach(f"fuzz/fuzz_targets/{target}.rs"), {target})
            self.assertEqual(ci_plan.fuzz_reach(f"fuzz/corpus/{target}/x"), {target})

    def test_writes_the_fuzz_targets_for_the_job(self):
        line, _ = self.run_plan({"docs/a.md": "a\n"})
        self.assertEqual(self.fuzz_written, " ".join(self.SECURITY))
        self.assertIn("Fuzz runs file_rows, terminal_replies, update_release and warehouse_rows on every pull request; 7 targets skip.", line)
        line, _ = self.run_plan({"crates/tiles-cli/src/pane/wire.rs": "\n"})
        self.assertEqual(self.fuzz_written, " ".join(sorted(self.SECURITY + ["pane_line"])))
        self.assertIn("pane_line for crates/tiles-cli/src/pane/wire.rs; 6 targets skip.", line)
        for event in ("push", "schedule"):
            with self.subTest(event):
                self.run_plan({"docs/a.md": "a\n"}, event=event, BEFORE="0" * 40)
                self.assertEqual(self.fuzz_written, " ".join(self.ALL_TARGETS))


    # The frame model's input filter (ADR-026, amended 2026-12-31).

    # Every input of the frame model, one path in each place: the model, its
    # configs, its runner script and its notes, the pinned TLC fetcher, the
    # workflow that defines the job and the plan that skips it.
    FRAME_MODEL_INPUTS = (
        "verify/formal/pipe/Pipe.tla",
        "verify/formal/pipe/CI_two.cfg",
        "verify/formal/pipe/LiveKeys.cfg",
        "verify/formal/pipe/check.sh",
        "verify/formal/pipe/README.md",
        "verify/formal/pipe/New.tla",
        "scripts/fetch-tla2tools.sh",
        ".github/workflows/ci.yml",
        "scripts/ci-plan.py",
    )
    # Files TLC never reads: the Rust the model describes among them, the
    # compose code beside it and its unit tests, and everything else.
    NOT_FRAME_MODEL_INPUTS = (
        "crates/tiles-cli/src/wrap/compose/mod.rs",
        "crates/tiles-cli/src/wrap/compose/input.rs",
        "crates/tiles-term/src/compose/pipe.rs",
        "crates/tiles-term/src/compose/scene.rs",
        "crates/tiles-term/tests/compose_card_stays.rs",
        "crates/tiles-term/src/compose/ahead.rs",
        "crates/tiles-term/src/compose/scene_tests.rs",
        "crates/tiles-term/src/compose/pipe_tests.rs",
        "crates/tiles-term/src/compose/sink/text.rs",
        "crates/tiles-cli/src/wrap/compose/refit.rs",
        "crates/tiles-term/tests/compose_life.rs",
        "crates/tiles-engine/src/lib.rs",
        "verify/formal/kitty/check.sh",
        "verify/formal/pipeline.tla",
        "scripts/fetch-kani-bundle.sh",
        "scripts/ci-checks-passed.py",
        ".github/workflows/release.yml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "adapters/pi/index.ts",
        "docs/adr/ADR-100-x.md",
    )

    def test_a_pull_request_that_touches_no_input_of_the_frame_model_skips_it(self):
        skip, line = ci_plan.frame_model_plan("pull_request", list(self.NOT_FRAME_MODEL_INPUTS))
        self.assertTrue(skip, line)
        self.assertEqual(line, f"The frame model skips: none of the {len(self.NOT_FRAME_MODEL_INPUTS)} changed files is one of its inputs.")
        for path in self.NOT_FRAME_MODEL_INPUTS:
            with self.subTest(path):
                self.assertFalse(ci_plan.reaches_frame_model(path))

    def test_each_input_of_the_frame_model_runs_it(self):
        for path in self.FRAME_MODEL_INPUTS:
            with self.subTest(path):
                self.assertTrue(ci_plan.reaches_frame_model(path))
                skip, line = ci_plan.frame_model_plan("pull_request", ["crates/tiles-term/src/compose/ahead.rs", path])
                self.assertFalse(skip)
                self.assertEqual(line, f"The frame model runs: {path} is one of its inputs.")

    def test_only_a_pull_requests_frame_model_skips(self):
        unrelated = ["crates/tiles-term/src/compose/ahead.rs"]
        for event in ("push", "schedule", "workflow_dispatch", ""):
            with self.subTest(event):
                skip, line = ci_plan.frame_model_plan(event, unrelated)
                self.assertFalse(skip)
                self.assertEqual(line, "The frame model runs: only a pull request's may skip.")
        for changed in (None, []):
            with self.subTest(changed):
                skip, line = ci_plan.frame_model_plan("pull_request", changed)
                self.assertFalse(skip)
                self.assertEqual(line, "The frame model runs: this run has no diff to read.")

    def test_the_frame_models_job_runs_only_its_check_script(self):
        job = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]["frame-model"]
        runs = [step["run"] for step in job["steps"] if "run" in step]
        self.assertEqual(runs, ["sh verify/formal/pipe/check.sh"])

    def test_writes_the_frame_models_skip(self):
        line, outputs = self.run_plan({"crates/tiles-term/src/compose/ahead.rs": "fn f() {}\n"})
        self.assertIn("skip-deep=false\n", outputs)
        self.assertIn("skip-frame-model=true\n", outputs)
        line, outputs = self.run_plan({"crates/tiles-term/src/compose/ahead.rs": "fn f() {}\n", "verify/formal/pipe/Pipe.tla": "---- MODULE Pipe ----\n"})
        self.assertIn("skip-frame-model=false\n", outputs)
        self.assertIn("The frame model runs: verify/formal/pipe/Pipe.tla is one of its inputs.", line)
        line, outputs = self.run_plan({"crates/tiles-term/src/compose/scene.rs": "fn f() {}\n"})
        self.assertIn("skip-frame-model=true\n", outputs)
        # Deleting a config is a change to the model's inputs too.
        line, outputs = self.run_plan({"verify/formal/pipe/CI_two.cfg": None}, main={"verify/formal/pipe/CI_two.cfg": "CONSTANTS\n"})
        self.assertIn("skip-frame-model=false\n", outputs)
        # A push runs the frame model on any change that is not docs text alone.
        line, outputs = self.run_plan({"crates/tiles-term/src/compose/ahead.rs": "\n"}, event="push", BEFORE="0" * 40)
        self.assertIn("skip-frame-model=false\n", outputs)
        # Whenever skip-deep is true, the frame model skips as it does today.
        line, outputs = self.run_plan({"adapters/pi/index.ts": "\n"})
        self.assertIn("skip-deep=true\nskip-macos=false\nskip-frame-model=true\n", outputs)


class CiBudget(unittest.TestCase):
    """scripts/ci-budget.py names every job over budget and never fails (ADR-064)."""

    @staticmethod
    def job(name: str, start: str, end: str | None, conclusion: str | None = "success") -> dict:
        return {
            "name": name,
            "status": "completed" if end else "in_progress",
            "conclusion": conclusion if end else None,
            "started_at": f"2026-11-26T10:{start}Z",
            "completed_at": f"2026-11-26T10:{end}Z" if end else None,
        }

    def test_warns_about_each_job_over_budget_slowest_first(self):
        jobs = [
            self.job("policy", "00:00", "00:22"),
            self.job("formal", "00:00", "03:01"),
            self.job("fuzz (intent)", "00:00", "04:10", "failure"),
            self.job("rust (macos-15)", "00:00", "03:00"),
            self.job("time budget", "05:00", None),
        ]
        lines, over = ci_budget.report(jobs, 180, 4)
        self.assertEqual(over, ["fuzz (intent) took 250 s, over the 180 s budget", "formal took 181 s, over the 180 s budget"])
        self.assertEqual(lines[0], "CI job times, budget 180 s each, fuzz 362 s for 4 targets; 2 over.")
        self.assertEqual(lines[4:], ["| fuzz (intent) (over) | 250 | failure |", "| formal (over) | 181 | success |", "| rust (macos-15) | 180 | success |", "| policy | 22 | success |"])

    def test_a_skipped_job_has_no_time(self):
        skipped = {"name": "fuzz", "status": "completed", "conclusion": "skipped", "started_at": None, "completed_at": None}
        self.assertEqual(ci_budget.report([skipped], 180, 11), (["CI job times, budget 180 s each, fuzz 838 s for 11 targets; 0 over.", "", "| Job | Seconds | Conclusion |", "|---|---:|---|"], []))

    def test_the_fuzz_job_is_held_to_a_budget_for_the_targets_it_ran(self):
        """ADR-064, amended 2026-12-31: fuzz may take 90 s, for setup, the
        build and linking every target, and 68 s for each target it ran, so
        362 s for the four security readers, 702 s for the nine a tiles-term
        change reaches and 838 s for all eleven, each about a tenth over
        their measured 324, 629 and 751 s; every other job keeps 180 s."""
        cases = (
            (4, "06:00", None),
            (4, "06:10", "fuzz took 370 s, over the 362 s budget"),
            (9, "11:40", None),
            (9, "12:00", "fuzz took 720 s, over the 702 s budget"),
            (11, "13:55", None),
            (11, "14:10", "fuzz took 850 s, over the 838 s budget"),
        )
        for targets, end, warning in cases:
            with self.subTest(targets=targets, end=end):
                jobs = [self.job("fuzz", "00:00", end), self.job("formal", "00:00", "03:01")]
                lines, over = ci_budget.report(jobs, 180, targets)
                self.assertEqual(over, [w for w in (warning, "formal took 181 s, over the 180 s budget") if w])
                self.assertEqual(lines[4].startswith("| fuzz (over) |"), warning is not None)

    def test_reads_the_plans_targets_and_counts_every_target_when_it_names_none(self):
        jobs = [self.job("fuzz", "00:00", "13:30"), self.job("policy", "00:00", "00:22")]
        every = len(list((HERE.parent / "fuzz/fuzz_targets").glob("*.rs")))
        self.assertEqual(every, 11)
        for planned, warned in (
            ("file_rows terminal_replies update_release warehouse_rows", "fuzz took 810 s, over the 362 s budget"),
            ("", None),
            ("  ", None),
        ):
            with self.subTest(planned=planned):
                env = {"FUZZ_TARGETS": planned, "BUDGET_SECONDS": "180", "GITHUB_REPOSITORY": "o/r", "GITHUB_RUN_ID": "7"}
                with unittest.mock.patch.dict(os.environ, env, clear=True), \
                        unittest.mock.patch.object(ci_budget, "jobs_of", return_value=jobs), \
                        contextlib.redirect_stdout(io.StringIO()) as out:
                    self.assertEqual(ci_budget.main(), 0)
                warnings = [line for line in out.getvalue().splitlines() if line.startswith("::warning")]
                self.assertEqual(warnings, [f"::warning title=CI budget::{warned}"] if warned else [])

    def test_reads_every_page_of_jobs(self):
        pages = {
            "/repos/o/r/actions/runs/7/attempts/2/jobs?per_page=100&page=1": {"total_count": 3, "jobs": [{"name": "a"}, {"name": "b"}]},
            "/repos/o/r/actions/runs/7/attempts/2/jobs?per_page=100&page=2": {"total_count": 3, "jobs": [{"name": "c"}]},
        }
        self.assertEqual([j["name"] for j in ci_budget.jobs_of(pages.__getitem__, "o/r", "7", "2")], ["a", "b", "c"])

    def test_exits_0_when_the_api_cannot_be_reached(self):
        env = {"PATH": "/usr/bin:/bin", "GITHUB_API_URL": "http://127.0.0.1:9", "GITHUB_REPOSITORY": "o/r", "GITHUB_RUN_ID": "7"}
        result = subprocess.run([sys.executable, str(HERE / "ci-budget.py")], env=env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("::warning title=CI budget::The job times could not be read (URLError", result.stdout)


class CiChecksPassed(unittest.TestCase):
    """scripts/ci-checks-passed.py fails the required check on any job that did not pass (ADR-180).

    The fixtures in fixtures/github/ci-checks-passed/ are recorded GitHub API
    answers; the replay refuses any call they do not record.
    """

    FIXTURES = HERE.parent / "fixtures/github/ci-checks-passed"
    OWN = "checks passed"
    ADVISORY = {"time budget"}

    def fixture(self, name: str) -> dict:
        return json.loads((self.FIXTURES / name).read_text())

    @staticmethod
    def jobs(case: dict) -> list[dict]:
        return next(iter(case["responses"].values()))["jobs"]

    def judge(self, case: dict) -> list[str]:
        def api(path: str) -> object:
            if path not in case["responses"]:
                raise LookupError(f"unrecorded call {path}")
            return json.loads(json.dumps(case["responses"][path]))

        run = case["run"]
        return ci_checks_passed.problems(ci_checks_passed.jobs_of(api, run["repo"], run["run_id"], run["attempt"]), self.OWN, self.ADVISORY)

    def test_each_recorded_case(self):
        names = sorted(p.name for p in self.FIXTURES.glob("*.json"))
        self.assertEqual(names, ["all-passed-pr-114.json", "cancelled-macos-lint-pr-125.json", "refused-macos-carried-pr-434.json"])
        for name in names:
            with self.subTest(name):
                case = self.fixture(name)
                found = self.judge(case)
                self.assertEqual(not found, case["passes"], found)
                if not case["passes"]:
                    self.assertIn(case["says"], found)

    def test_the_cancelled_leg_is_the_only_problem_on_pr_125(self):
        self.assertEqual(self.judge(self.fixture("cancelled-macos-lint-pr-125.json")), ["lint (macOS) concluded cancelled"])

    def edited(self, edit) -> list[str]:
        case = self.fixture("all-passed-pr-114.json")
        jobs = {job["name"]: job for job in self.jobs(case)}
        # While the check runs, it and the budget beside it have not finished.
        jobs[self.OWN].update(status="in_progress", conclusion=None)
        jobs["time budget"].update(status="queued", conclusion=None)
        edit(jobs)
        return self.judge(case)

    def test_passes_while_it_and_an_advisory_job_still_run(self):
        self.assertEqual(self.edited(lambda jobs: None), [])

    def test_an_advisory_job_that_failed_passes(self):
        self.assertEqual(self.edited(lambda jobs: jobs["time budget"].update(status="completed", conclusion="failure")), [])

    def test_fails_on_any_leg_or_job_that_did_not_pass(self):
        for name in ("lint (macOS)", "test (Linux)", "fuzz (intent)", "secrets", "main gate"):
            for conclusion in ("failure", "cancelled", "timed_out", "action_required", "neutral", "stale", None):
                with self.subTest(name=name, conclusion=conclusion):
                    found = self.edited(lambda jobs: jobs[name].update(conclusion=conclusion))
                    self.assertEqual(found, [f"{name} concluded {conclusion}"])

    def test_fails_on_a_job_that_has_not_finished(self):
        for status in ("queued", "in_progress", "waiting", "pending"):
            with self.subTest(status):
                found = self.edited(lambda jobs: jobs["lint (macOS)"].update(status=status, conclusion=None))
                self.assertEqual(found, [f"lint (macOS) is {status}, not finished"])

    def test_fails_on_a_list_without_this_job(self):
        def drop_own(jobs):
            jobs[self.OWN]["name"] = "other"

        self.assertEqual(self.edited(drop_own), ["The job list does not hold this job, checks passed, so it is not this run attempt's list"])

    def test_reads_every_page_of_jobs(self):
        own = {"name": self.OWN, "status": "in_progress", "conclusion": None}
        pages = {
            "/repos/o/r/actions/runs/7/attempts/2/jobs?per_page=100&page=1": {"total_count": 3, "jobs": [own, {"name": "a", "status": "completed", "conclusion": "success"}]},
            "/repos/o/r/actions/runs/7/attempts/2/jobs?per_page=100&page=2": {"total_count": 3, "jobs": [{"name": "b (macOS)", "status": "completed", "conclusion": "cancelled"}]},
        }
        jobs = ci_checks_passed.jobs_of(pages.__getitem__, "o/r", "7", "2")
        self.assertEqual(ci_checks_passed.problems(jobs, self.OWN, set()), ["b (macOS) concluded cancelled"])

    def run_step(self, case: dict | None, **extra: str) -> subprocess.CompletedProcess:
        """Run the step's command as CI does, against a loopback replay of the case, with `extra` added to its environment."""
        import http.server
        import threading

        class Replay(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                answer = (case or {}).get("responses", {}).get(self.path)
                body = json.dumps(answer if answer is not None else {"message": "Not Found"}).encode()
                self.send_response(200 if answer is not None else 404)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *args):
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Replay)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            run = (case or self.fixture("all-passed-pr-114.json"))["run"]
            env = {
                "PATH": "/usr/bin:/bin",
                "GITHUB_API_URL": f"http://127.0.0.1:{server.server_address[1]}",
                "GITHUB_REPOSITORY": run["repo"],
                "GITHUB_RUN_ID": run["run_id"],
                "GITHUB_RUN_ATTEMPT": run["attempt"],
                "GITHUB_TOKEN": "t",
                "SELF": self.OWN,
                "ADVISORY": "time budget\n",
                **extra,
            }
            return subprocess.run([sys.executable, str(HERE / "ci-checks-passed.py")], env=env, capture_output=True, text=True, timeout=60)
        finally:
            server.shutdown()
            server.server_close()

    def test_the_step_fails_on_pr_125_and_passes_a_green_run(self):
        failed = self.run_step(self.fixture("cancelled-macos-lint-pr-125.json"))
        self.assertEqual(failed.returncode, 1, failed.stderr)
        self.assertEqual(failed.stdout, "::error::lint (macOS) concluded cancelled.\n")
        passed = self.run_step(self.fixture("all-passed-pr-114.json"))
        self.assertEqual(passed.returncode, 0, passed.stderr)
        self.assertEqual(passed.stdout, "All 24 jobs of this run attempt but this one and the advisory ones passed or were skipped.\n")

    def test_fails_when_the_jobs_cannot_be_read(self):
        result = self.run_step(None)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("::error::The jobs of this run attempt could not be read (HTTPError", result.stdout)


class CiChecksPassedMacos(unittest.TestCase):
    """`checks passed` lets lint and test (macOS) skip on a pull request only on a draft or by the plan (ADR-191)."""

    OWN = "checks passed"
    MACOS = "lint and test (macOS)"

    def jobs(self, macos: str | None, status: str = "completed") -> list[dict]:
        jobs = [
            {"name": self.OWN, "status": "in_progress", "conclusion": None},
            {"name": "plan", "status": "completed", "conclusion": "success"},
            {"name": "test (Linux)", "status": "completed", "conclusion": "success"},
        ]
        if macos is not None:
            jobs.append({"name": self.MACOS, "status": status, "conclusion": macos})
        return jobs

    def judge(self, jobs: list[dict], event: str = "pull_request", draft: object = False, skip_macos: str = "false") -> list[str]:
        return ci_checks_passed.problems(jobs, self.OWN, set()) + ci_checks_passed.unrun_macos(jobs, event, draft, skip_macos, self.MACOS)

    def test_a_draft_with_macos_skipped_passes(self):
        self.assertEqual(self.judge(self.jobs("skipped"), draft=True), [])

    def test_a_pull_request_that_is_not_a_draft_with_macos_skipped_fails(self):
        self.assertEqual(
            self.judge(self.jobs("skipped"), draft=False),
            ["lint and test (macOS) concluded skipped, and it must run on a pull request that is not a draft unless the plan skips it"],
        )

    def test_a_pull_request_that_is_not_a_draft_with_macos_cancelled_fails(self):
        for draft in (False, None):
            with self.subTest(draft=draft):
                self.assertEqual(self.judge(self.jobs("cancelled"), draft=draft), ["lint and test (macOS) concluded cancelled"])

    def test_a_draft_field_that_is_not_the_boolean_true_needs_macos(self):
        # The API gives draft as a JSON boolean; any other value is not a draft.
        for draft in (None, "true", "True", 1, [True]):
            with self.subTest(draft=draft):
                self.assertEqual(
                    self.judge(self.jobs("skipped"), draft=draft),
                    ["lint and test (macOS) concluded skipped, and it must run on a pull request that is not a draft unless the plan skips it"],
                )

    def test_a_job_list_without_macos_fails(self):
        self.assertEqual(
            self.judge(self.jobs(None)),
            ["lint and test (macOS) is not in this run attempt's job list, and it must run on a pull request that is not a draft unless the plan skips it"],
        )

    def test_a_pull_request_that_is_not_a_draft_passes_when_macos_passed(self):
        self.assertEqual(self.judge(self.jobs("success")), [])

    def test_the_plans_skip_still_skips_macos_on_a_ready_pull_request(self):
        # The plan skips macOS for docs text alone (ADR-064) and for files
        # macOS cannot see differently (ADR-239); only its literal true opens
        # that skip, so a plan that crashed needs macOS.
        self.assertEqual(self.judge(self.jobs("skipped"), skip_macos="true"), [])
        for skip_macos in ("false", "", "True"):
            with self.subTest(skip_macos=skip_macos):
                self.assertTrue(self.judge(self.jobs("skipped"), skip_macos=skip_macos))

    def test_other_events_keep_their_rules(self):
        # Events other than a pull request's are outside this rule: a push to
        # main runs macOS whatever the main gate finds (ADR-239) and skips it
        # only on the plan's skip.
        for event in ("push", "schedule", "workflow_dispatch"):
            with self.subTest(event=event):
                self.assertEqual(self.judge(self.jobs("skipped"), event=event), [])

    def run_step(self, jobs: list[dict], pull: tuple[int, bytes] | None = None, **env: str) -> subprocess.CompletedProcess:
        """Run the step against a loopback API that answers the jobs and, when given, pull request 9 with (status, body)."""
        import http.server
        import threading

        answers = {"/repos/o/r/actions/runs/7/attempts/1/jobs?per_page=100&page=1": (200, json.dumps({"total_count": len(jobs), "jobs": jobs}).encode())}
        if pull is not None:
            answers["/repos/o/r/pulls/9"] = pull
        asked = []

        class Replay(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                asked.append(self.path)
                status, body = answers.get(self.path, (404, b'{"message": "Not Found"}'))
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *args):
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Replay)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            base = {
                "PATH": "/usr/bin:/bin",
                "GITHUB_API_URL": f"http://127.0.0.1:{server.server_address[1]}",
                "GITHUB_REPOSITORY": "o/r",
                "GITHUB_RUN_ID": "7",
                "GITHUB_RUN_ATTEMPT": "1",
                "GITHUB_TOKEN": "t",
                "SELF": self.OWN,
                "MACOS": self.MACOS,
            }
            result = subprocess.run([sys.executable, str(HERE / "ci-checks-passed.py")], env={**base, **env}, capture_output=True, text=True, timeout=60)
            result.asked = asked
            return result
        finally:
            server.shutdown()
            server.server_close()

    @staticmethod
    def pull(draft: object) -> tuple[int, bytes]:
        return 200, json.dumps({"number": 9, "state": "open", "draft": draft}).encode()

    UNRUN = "::error::lint and test (macOS) concluded skipped, and it must run on a pull request that is not a draft unless the plan skips it.\n"

    def test_a_re_run_of_a_draft_run_after_the_pull_request_is_ready_fails(self):
        # The re-run replays the draft event, so macOS skipped again; the pull
        # request the API holds now is ready.
        result = self.run_step(self.jobs("skipped"), self.pull(False), EVENT="pull_request", PR_NUMBER="9", SKIP_MACOS="false")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(result.stdout, self.UNRUN)
        self.assertIn("/repos/o/r/pulls/9", result.asked)

    def test_a_draft_with_macos_skipped_passes_the_step(self):
        result = self.run_step(self.jobs("skipped"), self.pull(True), EVENT="pull_request", PR_NUMBER="9", SKIP_MACOS="false")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("A draft pull request: lint and test (macOS) may skip until it is marked ready.", result.stdout)

    def test_a_ready_pull_request_with_macos_passed_passes_the_step(self):
        result = self.run_step(self.jobs("success"), self.pull(False), EVENT="pull_request", PR_NUMBER="9", SKIP_MACOS="false")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotIn("A draft pull request", result.stdout)

    def test_the_plans_skip_passes_the_step_on_a_ready_pull_request(self):
        result = self.run_step(self.jobs("skipped"), self.pull(False), EVENT="pull_request", PR_NUMBER="9", SKIP_MACOS="true")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_a_pull_request_it_cannot_read_fails_the_step(self):
        for name, pull in (("not found", None), ("invalid JSON", (200, b"{not json")), ("no draft field", (200, b'{"number": 9}'))):
            for macos in ("skipped", "success"):
                with self.subTest(name=name, macos=macos):
                    result = self.run_step(self.jobs(macos), pull, EVENT="pull_request", PR_NUMBER="9", SKIP_MACOS="false")
                    self.assertEqual(result.returncode, 1, result.stderr)
                    self.assertTrue(result.stdout.startswith("::error::The pull request's draft state could not be read ("), result.stdout)

    def test_other_events_do_not_read_a_pull_request(self):
        result = self.run_step(self.jobs("skipped"), None, EVENT="push", SKIP_MACOS="false")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.asked, ["/repos/o/r/actions/runs/7/attempts/1/jobs?per_page=100&page=1"])


class CiChecksPassedFrameModel(unittest.TestCase):
    """`checks passed` lets the frame model skip on a pull request only by the plan (ADR-026, amended 2026-12-31)."""

    OWN = "checks passed"
    FRAME_MODEL = "frame model"

    def jobs(self, frame_model: str | None) -> list[dict]:
        jobs = [
            {"name": self.OWN, "status": "in_progress", "conclusion": None},
            {"name": "plan", "status": "completed", "conclusion": "success"},
            {"name": "test (Linux)", "status": "completed", "conclusion": "success"},
        ]
        if frame_model is not None:
            jobs.append({"name": self.FRAME_MODEL, "status": "completed", "conclusion": frame_model})
        return jobs

    def judge(self, jobs: list[dict], event: str = "pull_request", skip: str = "false") -> list[str]:
        return ci_checks_passed.problems(jobs, self.OWN, set()) + ci_checks_passed.unrun_frame_model(jobs, event, skip, self.FRAME_MODEL)

    def test_the_plans_skip_passes(self):
        self.assertEqual(self.judge(self.jobs("skipped"), skip="true"), [])

    def test_a_skip_the_plan_did_not_make_fails_on_a_pull_request(self):
        for skip in ("false", "", "True", "1"):
            with self.subTest(skip=skip):
                self.assertEqual(
                    self.judge(self.jobs("skipped"), skip=skip),
                    ["frame model concluded skipped, and it must run on a pull request unless the plan skips it"],
                )

    def test_a_frame_model_that_ran_is_judged_as_any_job(self):
        self.assertEqual(self.judge(self.jobs("success")), [])
        self.assertEqual(self.judge(self.jobs("success"), skip="true"), [])
        self.assertEqual(self.judge(self.jobs("failure"), skip="true"), ["frame model concluded failure"])
        self.assertEqual(self.judge(self.jobs("cancelled")), ["frame model concluded cancelled"])

    def test_other_events_keep_their_rules(self):
        # A push to main skips it only on the plan's skip-deep, for docs text
        # or add-ons alone; the main gate's skip does not skip it.
        for event in ("push", "schedule", "workflow_dispatch"):
            with self.subTest(event=event):
                self.assertEqual(self.judge(self.jobs("skipped"), event=event), [])

    def test_the_step_fails_a_skip_the_plan_did_not_make(self):
        macos = CiChecksPassedMacos()
        jobs = self.jobs("skipped") + [{"name": macos.MACOS, "status": "completed", "conclusion": "success"}]
        result = macos.run_step(jobs, macos.pull(False), EVENT="pull_request", PR_NUMBER="9", SKIP_MACOS="false", SKIP_FRAME_MODEL="false")
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(result.stdout, "::error::frame model concluded skipped, and it must run on a pull request unless the plan skips it.\n")
        result = macos.run_step(jobs, macos.pull(False), EVENT="pull_request", PR_NUMBER="9", SKIP_MACOS="false", SKIP_FRAME_MODEL="true")
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_the_step_reads_the_plans_skip(self):
        jobs = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]
        env = jobs["checks-passed"]["steps"][-1]["env"]
        self.assertEqual(env["SKIP_FRAME_MODEL"], "${{ needs.plan.outputs.skip-frame-model }}")
        self.assertEqual(env["FRAME_MODEL"], jobs["frame-model"]["name"])
        self.assertEqual(ci_checks_passed.FRAME_MODEL, jobs["frame-model"]["name"])
        self.assertIn("frame-model", jobs["checks-passed"]["needs"])


class CiChecksPassedMacVerdict(unittest.TestCase):
    """A `mac-verdict` status stands in for a pull request's macOS job GitHub refused a runner, and for nothing else (ADR-239, amended 2026-12-30).

    The case is #434's run 52446258119, attempt 2, as recorded: `lint and
    test (macOS)` was refused a runner in attempt 1, and attempt 2 re-ran only
    `lint (Linux)` and `checks passed`, so it lists the refused job again
    with the new attempt's created_at and the old completed_at. No status was
    set on its head; the tests add one. The open pull request and the
    branch's newest run, which the gate reads to know the run is still at its
    pull request's head, were not recorded; the tests add stand-in answers
    shaped as GitHub's API gives them.
    """

    FIXTURE = HERE.parent / "fixtures/github/ci-checks-passed/refused-macos-carried-pr-434.json"
    OWN = "checks passed"
    ADVISORY = {"time budget", "bench"}
    HEAD = "3bb08b518beb7e05b7c7112b6561a4b16c73d3ef"
    OTHER = "4" * 40
    MACOS = "lint and test (macOS)"
    RUN = "/repos/example/tiles/actions/runs/52446258119"
    RUN_ID = 52446258119
    BRANCH = "tiles-fnd-pane-app-base-look-term-ab4f"
    PULLS = "/repos/example/tiles/pulls?head=example%3Atiles-fnd-pane-app-base-look-term-ab4f&state=open&per_page=10"
    NEWEST = "/repos/example/tiles/actions/workflows/437553341/runs?branch=tiles-fnd-pane-app-base-look-term-ab4f&event=pull_request&per_page=1"

    def case(self, pull_head: str | None = HEAD, newest: int = RUN_ID) -> dict:
        """The recorded case, with stand-in answers for the open pull request (none when pull_head is None) and the branch's newest run."""
        case = json.loads(self.FIXTURE.read_text())
        pulls = [] if pull_head is None else [{"number": 434, "state": "open", "head": {"ref": self.BRANCH, "sha": pull_head, "repo": {"full_name": "example/tiles"}}}]
        case["responses"][self.PULLS] = pulls
        case["responses"][self.NEWEST] = {"total_count": 1, "workflow_runs": [{"id": newest, "event": "pull_request", "head_branch": self.BRANCH}]}
        return case

    @classmethod
    def statuses_path(cls, sha: str) -> str:
        return f"/repos/example/tiles/commits/{sha}/statuses?per_page=100"

    @staticmethod
    def status(state="success", description="mac-a arm64 batch 20261230T2301Z", login="a-maintainer", context="mac-verdict", created="2026-12-30T23:30:00Z") -> dict:
        return {"context": context, "state": state, "description": description, "creator": {"login": login, "type": "User"}, "created_at": created}

    def with_status(self, *statuses: dict, sha: str | None = None, **stand_ins) -> dict:
        case = self.case(**stand_ins)
        case["responses"][self.statuses_path(sha or self.HEAD)] = list(statuses)
        return case

    def macos(self, case: dict, attempt: int) -> dict:
        jobs = case["responses"][f"{self.RUN}/attempts/{attempt}/jobs?per_page=100&page=1"]["jobs"]
        return next(job for job in jobs if job["name"] == self.MACOS)

    def judge(self, case: dict) -> tuple[list[str], list[str]]:
        calls = []

        def api(path: str) -> object:
            calls.append(path)
            if path not in case["responses"]:
                raise LookupError(f"unrecorded call {path}")
            return json.loads(json.dumps(case["responses"][path]))

        run = case["run"]
        judge = ci_checks_passed.MacVerdict(api, run["repo"], run["run_id"], run["attempt"])
        found = ci_checks_passed.problems(ci_checks_passed.jobs_of(api, run["repo"], run["run_id"], run["attempt"]), self.OWN, self.ADVISORY, judge)
        self.calls = calls
        return found, judge.notes

    def refused_because(self, why: str) -> list[str]:
        return [f"{self.MACOS} was refused a runner, and {why}"]

    def test_the_recorded_run_names_a_refusal_carried_from_its_first_attempt(self):
        carried, first = self.macos(self.case(), 2), self.macos(self.case(), 1)
        self.assertFalse(ci_macos_rerun.is_refused(carried), "the carried record's times no longer show the wait")
        self.assertTrue(ci_macos_rerun.is_refused(first))
        self.assertEqual(carried["completed_at"], first["completed_at"])

    def test_refused_and_a_success_status_passes(self):
        found, notes = self.judge(self.with_status(self.status()))
        self.assertEqual(found, [])
        self.assertEqual(notes, [f"{self.MACOS} was refused a runner; the mac-verdict status on {self.HEAD} stands in for it: mac-a arm64 batch 20261230T2301Z"])
        # It read the run's own head, and the first attempt for the job's wait.
        self.assertIn(self.statuses_path(self.HEAD), self.calls)
        # It found the run at its open pull request's head, and the branch's newest run.
        self.assertLess(self.calls.index(self.PULLS), self.calls.index(self.statuses_path(self.HEAD)))
        self.assertLess(self.calls.index(self.NEWEST), self.calls.index(self.statuses_path(self.HEAD)))
        self.assertIn(f"{self.RUN}/attempts/1/jobs?per_page=100&page=1", self.calls)

    def test_refused_and_no_status_fails(self):
        found, notes = self.judge(self.case())
        self.assertEqual(found, self.refused_because(f"no mac-verdict status is set on this run's head, {self.HEAD}"))
        self.assertEqual(notes, [])

    def test_refused_and_a_status_that_is_not_success_fails(self):
        for state in ("failure", "error", "pending"):
            with self.subTest(state):
                found, notes = self.judge(self.with_status(self.status(state=state, description="mac-a arm64 batch b7")))
                self.assertEqual(found, self.refused_because(f"the mac-verdict status on {self.HEAD} is {state} (mac-a arm64 batch b7)"))
                self.assertEqual(notes, [])

    def test_the_newest_status_decides(self):
        newer_failure = self.status(state="failure", created="2026-12-31T01:00:00Z")
        found, _ = self.judge(self.with_status(newer_failure, self.status()))
        self.assertEqual(len(found), 1)
        self.assertIn("is failure", found[0])
        found, _ = self.judge(self.with_status(self.status(), self.status(state="failure", created="2026-12-30T22:00:00Z")))
        self.assertEqual(found, [])

    def test_another_context_does_not_stand_in(self):
        found, _ = self.judge(self.with_status(self.status(context="mac-verdict-x"), self.status(context="ci/mac")))
        self.assertEqual(found, self.refused_because(f"no mac-verdict status is set on this run's head, {self.HEAD}"))

    def test_a_status_on_another_commit_does_not_stand_in(self):
        # As after a push: the status was set on the old head, and this run's head has none.
        case = self.with_status(self.status(), sha=self.OTHER)
        case["responses"][self.statuses_path(self.HEAD)] = []
        found, _ = self.judge(case)
        self.assertEqual(found, self.refused_because(f"no mac-verdict status is set on this run's head, {self.HEAD}"))
        self.assertNotIn(self.statuses_path(self.OTHER), self.calls)
        # And a run whose head is the newer commit never reads the old one's statuses.
        case = self.with_status(self.status(), pull_head=self.OTHER)
        case["responses"][self.RUN]["head_sha"] = self.OTHER
        case["responses"][self.statuses_path(self.OTHER)] = []
        found, _ = self.judge(case)
        self.assertEqual(found, self.refused_because(f"no mac-verdict status is set on this run's head, {self.OTHER}"))
        self.assertNotIn(self.statuses_path(self.HEAD), self.calls)

    def test_a_macos_job_that_ran_and_failed_stays_red(self):
        for conclusion in ("failure", "timed_out"):
            with self.subTest(conclusion):
                case = self.with_status(self.status())
                for attempt in (1, 2):
                    self.macos(case, attempt).update(conclusion=conclusion, runner_id=1000047550, steps=[{"name": "tests"}])
                found, notes = self.judge(case)
                self.assertEqual(found, [f"{self.MACOS} concluded {conclusion}"])
                self.assertEqual(notes, [])
                self.assertNotIn(self.statuses_path(self.HEAD), self.calls)

    def test_a_macos_job_cancelled_with_a_runner_stays_red(self):
        # A timeout, or a cancel after a runner took it: it ran.
        case = self.with_status(self.status())
        self.macos(case, 1).update(runner_id=1000047550, steps=[{"name": "tests"}])
        found, _ = self.judge(case)
        self.assertEqual(found, [f"{self.MACOS} concluded cancelled"])
        # A cancel sooner than a refusal comes is a person's or a newer push's.
        case = self.with_status(self.status())
        self.macos(case, 1).update(completed_at="2026-12-29T04:10:00Z")
        self.macos(case, 2).update(completed_at="2026-12-29T04:10:00Z")
        found, _ = self.judge(case)
        self.assertEqual(found, [f"{self.MACOS} concluded cancelled"])

    def test_a_refusal_in_this_attempt_reads_no_earlier_one(self):
        # Attempt 1 itself: the refused job's own record shows its wait, and
        # lint (Linux) failed, which no status changes.
        case = self.with_status(self.status())
        case["run"]["attempt"] = "1"
        found, notes = self.judge(case)
        self.assertEqual(found, ["lint (Linux) concluded failure"])
        self.assertEqual(len(notes), 1)
        self.assertNotIn(f"{self.RUN}/attempts/2/jobs?per_page=100&page=1", self.calls[1:])

    def test_only_a_non_macos_job_cancelled_stays_red(self):
        case = self.with_status(self.status())
        jobs = case["responses"][f"{self.RUN}/attempts/2/jobs?per_page=100&page=1"]["jobs"]
        linux = next(job for job in jobs if job["name"] == "lint (Linux)")
        linux.update(conclusion="cancelled", runner_id=0, steps=[], created_at="2026-12-29T04:07:36Z", completed_at="2026-12-29T04:30:00Z")
        found, _ = self.judge(case)
        self.assertEqual(found, ["lint (Linux) concluded cancelled"])

    def test_a_status_a_workflow_set_does_not_stand_in(self):
        status = self.status()
        status["creator"] = {"login": "github-actions[bot]", "type": "Bot"}
        found, _ = self.judge(self.with_status(status))
        self.assertEqual(found, self.refused_because(f"the mac-verdict status on {self.HEAD} was set by a workflow, which may not pass a run"))

    def test_a_status_another_app_set_does_not_stand_in(self):
        # An installed app with statuses: write sets a status whose creator is a Bot.
        status = self.status()
        status["creator"] = {"login": "some-ci-app[bot]", "type": "Bot"}
        found, notes = self.judge(self.with_status(status))
        self.assertEqual(found, self.refused_because(f"the mac-verdict status on {self.HEAD} was not set by a person ('some-ci-app[bot]', 'Bot')"))
        self.assertEqual(notes, [])

    def test_a_status_with_no_creator_does_not_stand_in(self):
        status = self.status()
        status["creator"] = None
        found, notes = self.judge(self.with_status(status))
        self.assertEqual(found, self.refused_because(f"the mac-verdict status on {self.HEAD} was not set by a person (None, None)"))
        self.assertEqual(notes, [])

    def test_the_description_must_name_an_arm64_machine_and_a_batch(self):
        rejected = (
            "",
            "mac-a batch 7",
            "mac-a arm64",
            "arm64 batch 7",
            "batch 7 arm64",
            "mac-a x86_64 batch 7",
            "intel-mac arm64 batch 7",
            "mac-a arm64 under Rosetta batch 7",
            "mac-a arm64e batch 7",
            "mac-a arm64 batch",
        )
        for description in rejected:
            with self.subTest(description):
                found, _ = self.judge(self.with_status(self.status(description=description)))
                self.assertEqual(found, self.refused_because(f"the mac-verdict status on {self.HEAD} does not read <machine> arm64 batch <id> ({description!r})"))

    def test_a_status_set_before_the_run_was_created_does_not_stand_in(self):
        # The run record's created_at, 2026-12-29T04:07:27Z, as recorded.
        for created in ("2026-12-29T04:07:26Z", "2026-12-28T18:00:00Z"):
            with self.subTest(created):
                found, notes = self.judge(self.with_status(self.status(created=created)))
                self.assertEqual(found, self.refused_because(f"the mac-verdict status on {self.HEAD} was set at {created}, before this run was created at 2026-12-29T04:07:27Z"))
                self.assertEqual(notes, [])
        found, _ = self.judge(self.with_status(self.status(created="2026-12-29T04:07:27Z")))
        self.assertEqual(found, [])

    def test_a_push_back_to_an_older_commit_does_not_revive_its_status(self):
        # The status was set on HEAD while it was the head; the pull request
        # moved to OTHER, then a force-push made HEAD its head again, and this
        # run, created after that push, was refused its macOS job.
        old_verdict = self.status(created="2026-12-28T12:00:00Z")
        found, notes = self.judge(self.with_status(old_verdict))
        self.assertEqual(found, self.refused_because(f"the mac-verdict status on {self.HEAD} was set at 2026-12-28T12:00:00Z, before this run was created at 2026-12-29T04:07:27Z"))
        self.assertEqual(notes, [])
        # A verdict set again on HEAD after this run's refusal stands in.
        found, _ = self.judge(self.with_status(self.status(created="2026-12-29T05:30:00Z"), old_verdict))
        self.assertEqual(found, [])

    def test_an_older_runs_rerun_after_a_newer_run_reads_no_status(self):
        # The pull request moved on from HEAD and was force-pushed back, so a
        # newer run of the branch exists at HEAD. A status set after this older
        # run was created, re-run by its own checks passed, does not stand in.
        found, notes = self.judge(self.with_status(self.status(), newest=52450000000))
        self.assertEqual(found, self.refused_because("this run is not its open pull request's newest run at its head (a newer run of this branch exists), so no mac-verdict status is read"))
        self.assertEqual(notes, [])
        self.assertNotIn(self.statuses_path(self.HEAD), self.calls)

    def test_a_run_no_longer_at_its_pull_requests_head_reads_no_status(self):
        for pull_head, why in ((self.OTHER, "no open pull request has 3bb08b518 at its head"), (None, "no open pull request has 3bb08b518 at its head")):
            with self.subTest(pull_head=pull_head):
                found, notes = self.judge(self.with_status(self.status(), pull_head=pull_head))
                self.assertEqual(found, self.refused_because(f"this run is not its open pull request's newest run at its head ({why}), so no mac-verdict status is read"))
                self.assertEqual(notes, [])
                self.assertNotIn(self.statuses_path(self.HEAD), self.calls)

    def test_a_pull_request_that_cannot_be_read_fails(self):
        for path in (self.PULLS, self.NEWEST):
            with self.subTest(path):
                case = self.with_status(self.status())
                del case["responses"][path]
                with self.assertRaises(LookupError):
                    self.judge(case)

    def test_a_status_set_before_a_later_attempt_started_still_stands_in(self):
        # Set after the run was created (04:07:27Z) but before attempt 2
        # started (run_started_at 04:47:27Z): the run's created_at is the bound.
        case = self.with_status(self.status(created="2026-12-29T04:30:00Z"))
        self.assertEqual(case["responses"][self.RUN]["run_started_at"], "2026-12-29T04:47:27Z")
        found, notes = self.judge(case)
        self.assertEqual(found, [])
        self.assertEqual(len(notes), 1)

    def test_a_status_or_run_with_no_time_fails(self):
        for created in (None, ""):
            with self.subTest(status_created=created):
                found, _ = self.judge(self.with_status(self.status(created=created)))
                self.assertEqual(found, self.refused_because(f"the mac-verdict status on {self.HEAD} names no time it was set ({created!r})"))
        case = self.with_status(self.status())
        del case["responses"][self.RUN]["created_at"]
        found, _ = self.judge(case)
        self.assertEqual(found, self.refused_because("this run names no time it was created (None)"))
        self.assertNotIn(self.statuses_path(self.HEAD), self.calls)

    def test_only_a_pull_requests_run_reads_the_status(self):
        for event in ("push", "schedule", "workflow_dispatch"):
            with self.subTest(event):
                case = self.with_status(self.status())
                case["responses"][self.RUN]["event"] = event
                found, _ = self.judge(case)
                self.assertEqual(found, self.refused_because(f"a mac-verdict status stands in only on a pull request's run, and this is a run of {event}"))
                self.assertNotIn(self.statuses_path(self.HEAD), self.calls)

    def test_a_status_that_cannot_be_read_fails(self):
        case = self.case()
        del case["responses"][self.statuses_path(self.HEAD)]
        with self.assertRaises(LookupError):
            self.judge(case)

    def run_step(self, case: dict, **extra: str) -> subprocess.CompletedProcess:
        return CiChecksPassed.run_step(self, case, **extra)

    # With the draft rule (ADR-191): the step as CI runs it on a pull request
    # event, reading pull request 434's draft field live. A draft lets the
    # macOS job skip; a mac-verdict lets a refused one pass; neither stands in
    # for the other.
    PULL = "/repos/example/tiles/pulls/434"
    VERDICT_NOTE = f"::notice::{MACOS} was refused a runner; the mac-verdict status on {HEAD} stands in for it: mac-a arm64 batch 20261230T2301Z."

    def on_pull_request(self, case: dict, draft: object, skip_macos: str = "false") -> subprocess.CompletedProcess:
        case["responses"][self.PULL] = {"number": 434, "state": "open", "draft": draft}
        return self.run_step(case, EVENT="pull_request", PR_NUMBER="434", SKIP_MACOS=skip_macos, MACOS=self.MACOS)

    def test_a_ready_pull_request_with_macos_refused_passes_on_a_mac_verdict(self):
        result = self.on_pull_request(self.with_status(self.status()), draft=False)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(
            result.stdout.splitlines(),
            [self.VERDICT_NOTE, "All 27 jobs of this run attempt but this one and the advisory ones passed or were skipped, or a mac-verdict status stood in."],
        )

    def test_a_ready_pull_request_with_macos_refused_fails_without_a_valid_mac_verdict(self):
        bot = self.status()
        bot["creator"] = {"login": "capy-ai[bot]", "type": "Bot"}
        for name, case, why in (
            ("no status", self.case(), f"no mac-verdict status is set on this run's head, {self.HEAD}"),
            ("failure", self.with_status(self.status(state="failure", description="mac-a arm64 batch b7")), f"the mac-verdict status on {self.HEAD} is failure (mac-a arm64 batch b7)"),
            ("set by an app", self.with_status(bot), f"the mac-verdict status on {self.HEAD} was not set by a person ('capy-ai[bot]', 'Bot')"),
            ("set before the run", self.with_status(self.status(created="2026-12-28T00:00:00Z")), f"the mac-verdict status on {self.HEAD} was set at 2026-12-28T00:00:00Z, before this run was created at "),
        ):
            with self.subTest(name):
                result = self.on_pull_request(case, draft=False)
                self.assertEqual(result.returncode, 1, result.stderr)
                # The refusal's line alone: the draft rule adds none for a job that ran into a refusal.
                self.assertEqual(len(result.stdout.splitlines()), 1, result.stdout)
                self.assertTrue(result.stdout.startswith(f"::error::{self.MACOS} was refused a runner, and {why}"), result.stdout)

    def test_a_draft_does_not_excuse_a_refused_macos_job(self):
        # A draft lets the job skip, not end cancelled: a refused job on a
        # pull request turned back into a draft still needs a mac-verdict.
        failed = self.on_pull_request(self.case(), draft=True)
        self.assertEqual(failed.returncode, 1, failed.stderr)
        self.assertEqual(failed.stdout, f"::error::{self.MACOS} was refused a runner, and no mac-verdict status is set on this run's head, {self.HEAD}.\n")
        passed = self.on_pull_request(self.with_status(self.status()), draft=True)
        self.assertEqual(passed.returncode, 0, passed.stdout + passed.stderr)
        self.assertIn(self.VERDICT_NOTE, passed.stdout.splitlines())

    def test_a_mac_verdict_does_not_stand_in_for_a_skipped_macos_job_on_a_ready_pull_request(self):
        # As a re-run of a draft's run after the pull request is ready: the
        # job skipped, and a status on the head changes nothing.
        case = self.with_status(self.status())
        for attempt in (1, 2):
            self.macos(case, attempt).update(conclusion="skipped")
        failed = self.on_pull_request(case, draft=False)
        self.assertEqual(failed.returncode, 1, failed.stderr)
        self.assertEqual(failed.stdout, f"::error::{self.MACOS} concluded skipped, and it must run on a pull request that is not a draft unless the plan skips it.\n")
        # The same run on a draft, or with the plan's skip, passes with no status read.
        for draft, skip_macos in ((True, "false"), (False, "true")):
            with self.subTest(draft=draft, skip_macos=skip_macos):
                case = self.case()
                for attempt in (1, 2):
                    self.macos(case, attempt).update(conclusion="skipped")
                passed = self.on_pull_request(case, draft=draft, skip_macos=skip_macos)
                self.assertEqual(passed.returncode, 0, passed.stdout + passed.stderr)
                self.assertNotIn("mac-verdict", passed.stdout)

    def test_the_step_passes_on_a_success_status_and_fails_without_one(self):
        passed = self.run_step(self.with_status(self.status()))
        self.assertEqual(passed.returncode, 0, passed.stdout + passed.stderr)
        self.assertEqual(
            passed.stdout.splitlines(),
            [
                f"::notice::{self.MACOS} was refused a runner; the mac-verdict status on {self.HEAD} stands in for it: mac-a arm64 batch 20261230T2301Z.",
                "All 27 jobs of this run attempt but this one and the advisory ones passed or were skipped, or a mac-verdict status stood in.",
            ],
        )
        failed = self.run_step(self.case())
        self.assertEqual(failed.returncode, 1, failed.stderr)
        self.assertEqual(failed.stdout, f"::error::{self.MACOS} was refused a runner, and no mac-verdict status is set on this run's head, {self.HEAD}.\n")

    def needs_step(self, needs: dict | str) -> subprocess.CompletedProcess:
        """Run the gate's first step as CI does (bash -e), with `needs` as toJSON(needs) gives it."""
        step = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]["checks-passed"]["steps"][0]
        self.assertEqual(step["env"]["NEEDS"], "${{ toJSON(needs) }}")
        text = needs if isinstance(needs, str) else json.dumps(needs)
        env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "FULL": "true", "NEEDS": text}
        return subprocess.run(["bash", "-e", "-c", step["run"]], env=env, capture_output=True, text=True, timeout=60)

    def test_the_needs_step_leaves_only_the_macos_jobs_cancel_to_the_next(self):
        if shutil.which("jq") is None:
            self.skipTest("jq is not installed")
        needs = {name: {"result": "success", "outputs": {}} for name in ("plan", "rust-lint", "rust-macos", "fuzz")}
        needs["nightly"] = {"result": "skipped", "outputs": {}}
        self.assertEqual(self.needs_step(needs).returncode, 0)
        needs["rust-macos"]["result"] = "cancelled"
        passed = self.needs_step(needs)
        self.assertEqual(passed.returncode, 0, passed.stdout + passed.stderr)
        for name, result in (("rust-macos", "failure"), ("rust-lint", "cancelled"), ("fuzz", "failure")):
            with self.subTest(name=name, result=result):
                failed = self.needs_step({**needs, name: {"result": result, "outputs": {}}})
                self.assertEqual(failed.returncode, 1)
                self.assertIn(f"::error::A job failed or was cancelled ({name})", failed.stdout)
        # Needs it cannot read fail the step.
        self.assertNotEqual(self.needs_step("{not json").returncode, 0)


class MutantsSummary(unittest.TestCase):
    """scripts/mutants-summary.py counts a cargo-mutants run by file, names each missed mutant and never fails (ADR-154)."""

    CAUGHT = "a/x.rs:1:1: replace f -> bool with true\na/x.rs:2:5: replace == with != in f\nb/y.rs:9:9: delete ! in g\n"
    MISSED = "b/y.rs:3:7: replace < with <= in g\n"

    def out(self, **files: str) -> Path:
        out = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, out)
        for kind, text in files.items():
            (out / f"{kind}.txt").write_text(text)
        return out

    def test_counts_each_outcome_by_file_and_lists_the_missed(self):
        found = mutants_summary.read(self.out(caught=self.CAUGHT, missed=self.MISSED, unviable="a/x.rs:4:1: replace f -> u8 with 0\n"))
        self.assertEqual(
            mutants_summary.markdown(found).split("\n"),
            [
                "| file | caught | missed | unviable | timeout |",
                "|---|---:|---:|---:|---:|",
                "| `a/x.rs` | 2 | 0 | 1 | 0 |",
                "| `b/y.rs` | 1 | 1 | 0 | 0 |",
                "| **all** | **3** | **1** | **1** | **0** |",
                "",
                "Missed (1):",
                "",
                "```",
                "b/y.rs:3:7: replace < with <= in g",
                "```",
                "",
            ],
        )

    def test_warns_on_the_line_of_each_missed_mutant(self):
        found = mutants_summary.read(self.out(missed=self.MISSED))
        self.assertEqual(mutants_summary.warnings(found), ["::warning file=b/y.rs,line=3,title=missed mutant::replace < with <= in g"])

    def test_a_run_with_no_outcome_files_prints_an_empty_table_and_exits_0(self):
        out = self.out()
        summary = out / "summary.md"
        result = subprocess.run([sys.executable, str(HERE / "mutants-summary.py"), str(out / "none"), "--summary", str(summary)], capture_output=True, text=True)
        self.assertEqual((result.returncode, result.stdout), (0, ""))
        self.assertIn("| **all** | **0** | **0** | **0** | **0** |", summary.read_text())


KEY = re.compile(r"^([\w.-]+):(?:\s+(.*))?$")


def yaml_subset(text: str):
    """A workflow file as data: block mappings and sequences, literal block scalars (|), flow collections, plain or quoted scalars."""
    raw_lines = text.split("\n")
    lines: list[tuple[int, str, str | None]] = []
    idx = 0
    while idx < len(raw_lines):
        raw = raw_lines[idx]
        idx += 1
        line = re.sub(r"\s+#[^'\"]*$", "", raw).rstrip()
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        indent = len(line) - len(line.lstrip())
        content = line.strip()
        key_indent = indent
        probe = content
        if probe.startswith("- "):
            key_indent = indent + 2
            probe = probe[2:].strip()
        match = KEY.match(probe)
        if match and match[2] in ("|", "|-", "|+"):
            chomp = match[2]
            block_raw: list[str] = []
            while idx < len(raw_lines):
                nxt = raw_lines[idx]
                if not nxt.strip():
                    block_raw.append("")
                    idx += 1
                    continue
                nxt_indent = len(nxt) - len(nxt.lstrip())
                if nxt_indent > key_indent:
                    block_raw.append(nxt)
                    idx += 1
                else:
                    break
            non_empty = [ln for ln in block_raw if ln]
            if not non_empty:
                block_val = ""
            else:
                base_indent = len(non_empty[0]) - len(non_empty[0].lstrip())
                dedented = []
                for ln in block_raw:
                    if not ln:
                        dedented.append("")
                    else:
                        if len(ln) - len(ln.lstrip()) < base_indent:
                            raise ValueError(f"bad literal block indent: {ln}")
                        dedented.append(ln[base_indent:])
                if chomp != "|+":
                    while dedented and dedented[-1] == "":
                        dedented.pop()
                block_val = "\n".join(dedented)
                if chomp != "|-" and (dedented or chomp == "|+"):
                    block_val += "\n"
            lines.append((indent, content, block_val))
        else:
            lines.append((indent, content, None))

    def item(content: str) -> bool:
        return content == "-" or content.startswith("- ")

    def scalar(s: str):
        if s[:1] in "|>&*!":
            raise ValueError(f"not in the subset: {s}")
        if s[:1] in "{[":
            parts = [part.strip() for part in s[1:-1].split(",") if part.strip()]
            if s[0] == "[":
                return [scalar(part) for part in parts]
            return {k.strip(): scalar(v.strip()) for k, v in (part.split(":", 1) for part in parts)}
        if len(s) >= 2 and s[0] == s[-1] and s[0] in "'\"":
            return s[1:-1]
        return {"true": True, "false": False, "null": None, "~": None}.get(s, s)

    def block(i: int, indent: int):
        if item(lines[i][1]):
            out = []
            while i < len(lines) and lines[i][0] == indent and item(lines[i][1]):
                rest = lines[i][1][1:].strip()
                block_val = lines[i][2]
                if KEY.match(rest):
                    lines[i] = (indent + 2, rest, block_val)
                    value, i = block(i, indent + 2)
                elif rest:
                    value, i = scalar(rest), i + 1
                else:
                    value, i = block(i + 1, lines[i + 1][0])
                out.append(value)
            return out, i
        out = {}
        while i < len(lines) and lines[i][0] == indent:
            content = lines[i][1]
            block_val = lines[i][2]
            match = KEY.match(content)
            if not match or match[1] in out:
                raise ValueError(f"not in the subset or repeated: {content}")
            i += 1
            if block_val is not None:
                out[match[1]] = block_val
            elif match[2]:
                out[match[1]] = scalar(match[2])
            elif i < len(lines) and (lines[i][0] > indent or lines[i][0] == indent and item(lines[i][1])):
                out[match[1]], i = block(i, lines[i][0])
            else:
                out[match[1]] = None
        return out, i

    doc, end = block(0, lines[0][0])
    if end != len(lines):
        raise ValueError(f"not in the subset: {lines[end][1]}")
    return doc


class CiMacosRerun(unittest.TestCase):
    """scripts/ci-macos-rerun.py re-runs a macOS job refused a runner, and nothing else (ADR-239)."""

    REPO = "tileshq/tiles"
    SHA = "b" * 40
    NOW = datetime.datetime(2026, 12, 29, 9, 0, tzinfo=datetime.timezone.utc)

    @staticmethod
    def ignored() -> set[str]:
        # What ci.yml's checks passed reads as a judge (itself) or advisory.
        gate = yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())["jobs"]["checks-passed"]
        return {gate["name"], *(line for line in gate["steps"][-1]["env"]["ADVISORY"].splitlines() if line)}

    @staticmethod
    def stamp(moment: datetime.datetime) -> str:
        return moment.strftime("%Y-%m-%dT%H:%M:%SZ")

    def refused(self, **change) -> dict:
        # As the jobs API listed run 52465099438's refused job: queued, then
        # cancelled 15.5 minutes later with no runner and no step.
        job = {
            "id": 162303144352, "name": "lint and test (macOS)", "labels": ["macos-15"], "run_attempt": 1,
            "status": "completed", "conclusion": "cancelled", "runner_id": 0, "runner_name": "", "steps": [],
            "created_at": "2026-12-29T06:32:05Z", "started_at": "2026-12-29T06:32:05Z", "completed_at": "2026-12-29T06:47:32Z",
        }
        job.update(change)
        return job

    @staticmethod
    def passed(name: str, conclusion: str = "success") -> dict:
        return {"id": hash(name) % 10**6, "name": name, "labels": ["ubuntu-24.04"], "status": "completed", "conclusion": conclusion,
                "runner_id": 12, "steps": [{"name": "Set up job"}], "created_at": "2026-12-29T06:32:05Z", "completed_at": "2026-12-29T06:40:00Z"}

    def run_record(self, **change) -> dict:
        run = {
            "id": 52465099438, "event": "pull_request", "head_branch": "fm/x", "head_sha": self.SHA, "run_attempt": 1,
            "run_started_at": "2026-12-29T06:31:50Z", "status": "completed", "conclusion": "failure",
            "head_repository": {"full_name": self.REPO}, "workflow_id": 437553341,
        }
        run.update(change)
        return run

    def jobs(self, *extra: dict) -> list[dict]:
        return [self.passed("plan"), self.passed("test (Linux)"), self.refused(), self.passed("checks passed", "failure"), *extra]

    def sweep(self, runs: list[dict], jobs: list[dict], pulls: list[dict] | None = None, tip: str | None = None,
              newest: int | None = None, broken: set[int] = frozenset()) -> tuple[list[str], list[str]]:
        """Runs the sweep against a stand-in API; returns its lines and every call made."""
        calls: list[str] = []
        repo = f"/repos/{self.REPO}"

        def api(method: str, path: str):
            calls.append(f"{method} {path}")
            if method == "POST":
                return {}
            if path.startswith(f"{repo}/actions/workflows/ci.yml/runs?"):
                return {"workflow_runs": runs}
            for run in runs:
                if path.startswith(f"{repo}/actions/runs/{run['id']}/attempts/{run['run_attempt']}/jobs?"):
                    if run["id"] in broken:
                        raise OSError("connection reset")
                    return {"jobs": jobs, "total_count": len(jobs)}
            if path.startswith(f"{repo}/pulls?"):
                return [{"head": {"sha": self.SHA}}] if pulls is None else pulls
            if path.startswith(f"{repo}/git/ref/heads/"):
                return {"object": {"sha": tip or self.SHA}}
            if path.startswith(f"{repo}/actions/workflows/437553341/runs?"):
                return {"workflow_runs": [{"id": newest or runs[0]["id"]}]}
            raise AssertionError(f"unexpected call {method} {path}")

        lines = ci_macos_rerun.sweep(api, self.REPO, "ci.yml", self.ignored(), self.NOW)
        return lines, calls

    def reruns(self, calls: list[str]) -> list[str]:
        return [call for call in calls if call.startswith("POST ")]

    @staticmethod
    def job_reads(calls: list[str]) -> list[str]:
        return [call for call in calls if "/jobs?" in call]

    def test_re_runs_the_failed_jobs_of_a_refused_run_at_its_branchs_head(self):
        lines, calls = self.sweep([self.run_record()], self.jobs())
        self.assertEqual(self.reruns(calls), [f"POST /repos/{self.REPO}/actions/runs/52465099438/rerun-failed-jobs"])
        self.assertEqual(lines, ["run 52465099438 (pull_request, fm/x, attempt 1): re-ran lint and test (macOS), refused a runner."])
        # It asked for an open pull request with this head, and for this branch's newest run of the event.
        self.assertIn(f"GET /repos/{self.REPO}/pulls?head=tileshq%3Afm%2Fx&state=open&per_page=10", calls)
        self.assertIn(f"GET /repos/{self.REPO}/actions/workflows/437553341/runs?branch=fm%2Fx&event=pull_request&per_page=1", calls)
        listing = next(call for call in calls if "/workflows/ci.yml/runs?" in call)
        self.assertIn("status=completed", listing)
        self.assertIn("created=%3E%3D2026-12-28T09%3A00%3A00Z", listing)

    def test_a_push_to_main_is_re_run_while_main_is_still_at_its_commit(self):
        run = self.run_record(event="push", head_branch="main")
        lines, calls = self.sweep([run], self.jobs())
        self.assertEqual(len(self.reruns(calls)), 1, lines)
        self.assertIn(f"GET /repos/{self.REPO}/git/ref/heads/main", calls)
        lines, calls = self.sweep([run], self.jobs(), tip="c" * 40)
        self.assertEqual(self.reruns(calls), [])
        self.assertIn("main has moved past bbbbbbbbb", lines[0])

    def test_never_re_runs_a_failure_a_timeout_or_a_cancel_by_a_newer_push(self):
        for job, why in (
            (self.refused(conclusion="failure", runner_id=31, steps=[{"name": "tests"}]), "no macOS job was refused"),
            # A timeout: GitHub concludes it cancelled, with a runner and steps.
            (self.refused(runner_id=31, runner_name="GitHub Actions 31", steps=[{"name": "tests"}]), "no macOS job was refused"),
            (self.refused(steps=[{"name": "Set up job"}]), "no macOS job was refused"),
            # A newer push cancels a queued job within minutes, not after 15.
            (self.refused(completed_at="2026-12-29T06:35:05Z"), "no macOS job was refused"),
            (self.refused(conclusion="success", runner_id=31, steps=[{"name": "tests"}]), "no macOS job was refused"),
            # A Linux job refused a runner is not a macOS job.
            (self.refused(name="test (Linux)", labels=["ubuntu-24.04"]), "no macOS job was refused"),
        ):
            with self.subTest(job):
                jobs = [self.passed("plan"), job, self.passed("checks passed", "failure")]
                lines, calls = self.sweep([self.run_record()], jobs)
                self.assertEqual(self.reruns(calls), [])
                self.assertIn(why, lines[0])
        self.assertTrue(ci_macos_rerun.is_refused(self.refused(runner_id=None)))

    def test_leaves_a_run_with_another_job_failed_or_cancelled_to_a_person(self):
        for other in (self.passed("test (Linux)", "failure"), self.passed("fuzz (block)", "cancelled"), self.passed("secrets", "timed_out")):
            with self.subTest(other["name"]):
                jobs = [job for job in self.jobs() if job["name"] != other["name"]] + [other]
                lines, calls = self.sweep([self.run_record()], jobs)
                self.assertEqual(self.reruns(calls), [])
                self.assertIn(f"{other['name']} concluded {other['conclusion']}", lines[0])

    def test_re_runs_a_refusal_beside_a_failed_advisory_job(self):
        # bench never blocks a merge, so its failure is not a person's to look at first.
        lines, calls = self.sweep([self.run_record()], self.jobs(self.passed("bench", "failure")))
        self.assertEqual(self.reruns(calls), [f"POST /repos/{self.REPO}/actions/runs/52465099438/rerun-failed-jobs"], lines)
        self.assertEqual(lines, ["run 52465099438 (pull_request, fm/x, attempt 1): re-ran lint and test (macOS), refused a runner."])

    def test_never_re_runs_a_run_a_person_cancelled(self):
        # Linux done, the macOS job queued 15.5 minutes, then a person cancels
        # the run from the UI: the job looks refused, but the run concluded cancelled.
        for judge in ("failure", "cancelled"):
            with self.subTest(judge):
                jobs = [self.passed("plan"), self.passed("test (Linux)"), self.refused(), self.passed("checks passed", judge)]
                lines, calls = self.sweep([self.run_record(conclusion="cancelled")], jobs)
                self.assertEqual(self.reruns(calls), [])
                self.assertEqual(self.job_reads(calls), [])
                self.assertEqual(lines, ["run 52465099438 (pull_request, fm/x, attempt 1): left alone, it concluded cancelled, as a person's or a newer push's cancel leaves it."])

    def test_leaves_a_fork_an_unfinished_run_and_a_run_re_run_three_times(self):
        for run, why in (
            (self.run_record(head_repository={"full_name": "someone/tiles"}), "not from a branch of this repository"),
            (self.run_record(head_repository=None), "not from a branch of this repository"),
            (self.run_record(status="in_progress"), "has not finished"),
            (self.run_record(run_attempt=4, run_started_at="2026-12-29T07:00:00Z"), "re-run 3 times already"),
        ):
            with self.subTest(why):
                lines, calls = self.sweep([run], self.jobs())
                self.assertEqual(self.reruns(calls), [])
                # The run record settles it: no call reads its jobs.
                self.assertEqual(self.job_reads(calls), [])
                self.assertIn(why, lines[0])
        lines, calls = self.sweep([self.run_record(run_attempt=3, run_started_at="2026-12-29T08:00:00Z")], self.jobs())
        self.assertEqual(len(self.reruns(calls)), 1, lines)

    def test_re_runs_are_twenty_minutes_apart(self):
        young = self.run_record(run_attempt=2, run_started_at=self.stamp(self.NOW - datetime.timedelta(minutes=19)))
        lines, calls = self.sweep([young], self.jobs())
        self.assertEqual(self.reruns(calls), [])
        self.assertEqual(self.job_reads(calls), [])
        self.assertIn("started 19 min ago, under 20", lines[0])
        old = self.run_record(run_attempt=2, run_started_at=self.stamp(self.NOW - datetime.timedelta(minutes=20)))
        lines, calls = self.sweep([old], self.jobs())
        self.assertEqual(len(self.reruns(calls)), 1, lines)

    def test_leaves_a_run_a_newer_push_or_run_replaced(self):
        lines, calls = self.sweep([self.run_record()], self.jobs(), pulls=[{"head": {"sha": "c" * 40}}])
        self.assertEqual(self.reruns(calls), [])
        self.assertIn("no open pull request has bbbbbbbbb at its head", lines[0])
        lines, calls = self.sweep([self.run_record()], self.jobs(), pulls=[])
        self.assertEqual(self.reruns(calls), [])
        # A labeled event's run of the same head replaces this one.
        lines, calls = self.sweep([self.run_record()], self.jobs(), newest=52465099999)
        self.assertEqual(self.reruns(calls), [])
        self.assertIn("a newer run of this branch exists", lines[0])

    def test_an_api_error_on_one_run_leaves_it_and_reads_the_rest(self):
        broken, good = self.run_record(id=1), self.run_record()
        lines, calls = self.sweep([broken, good], self.jobs(), newest=good["id"], broken={1})
        self.assertIn("run 1 (pull_request, fm/x, attempt 1): left alone, the API answer could not be read (OSError: connection reset).", lines)
        self.assertEqual(self.reruns(calls), [f"POST /repos/{self.REPO}/actions/runs/52465099438/rerun-failed-jobs"])

    def test_reads_only_runs_that_did_not_pass(self):
        runs = [self.run_record(id=5, conclusion="success"), self.run_record(id=6, conclusion="skipped")]
        lines, calls = self.sweep(runs, self.jobs())
        self.assertEqual((lines, self.reruns(calls)), ([], []))

    def test_the_script_exits_0_when_the_api_cannot_be_reached(self):
        env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "GITHUB_API_URL": "http://127.0.0.1:9", "GITHUB_REPOSITORY": self.REPO, "GITHUB_TOKEN": "x"}
        result = subprocess.run([sys.executable, str(HERE / "ci-macos-rerun.py")], env=env, capture_output=True, text=True, timeout=60)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("::warning::CI's finished runs could not be read", result.stdout)
        self.assertIn("nothing was re-run", result.stdout)


class CiWorkflow(unittest.TestCase):
    """.github/workflows/ci.yml keeps the ruleset's one required check (ADR-101)."""

    REQUIRED = "checks passed"

    def workflow(self, name: str) -> str:
        return (HERE.parent / ".github/workflows" / name).read_text()

    def jobs(self) -> dict[str, str]:
        text = self.workflow("ci.yml").split("\njobs:\n", 1)[1]
        parts = re.split(r"^ {2}([a-z][\w-]*):\s*$", text, flags=re.M)
        return dict(zip(parts[1::2], parts[2::2]))

    @staticmethod
    def field(block: str, key: str) -> str | None:
        match = re.search(rf"^ {{4}}{key}: (.*)$", block, re.M)
        return match[1].strip() if match else None

    def test_the_required_check_has_one_job_that_always_runs(self):
        jobs = [block for block in self.jobs().values() if self.field(block, "name") == self.REQUIRED]
        self.assertEqual(len(jobs), 1)
        self.assertTrue(self.field(jobs[0], "if").startswith("${{ always() "))
        self.assertNotIn("strategy:", jobs[0])

    def test_macos_daily_and_release_jobs_wait_for_the_public_variable(self):
        guard = "vars.PUBLIC == 'true'"
        # A line that names a macOS runner holds the guard, or its job runs
        # only when the guard holds, first in its condition.
        for job, block in self.jobs().items():
            for line in block.split("\n"):
                if "macos-15" in line:
                    condition = self.field(block, "if") or ""
                    self.assertTrue(guard in line or condition.startswith(f"${{{{ {guard} && "), job)
        for job in ("plan", "policy", "checks-passed", "budget"):
            self.assertIn(guard, self.field(self.jobs()[job], "if"), job)
        # The rest run only after the plan ran, or on a pull request or a push.
        for job in set(self.jobs()) - {"plan", "policy", "checks-passed", "budget"}:
            condition = self.field(self.jobs()[job], "if")
            self.assertRegex(condition, r"needs\.plan\.result != 'skipped'|github\.event_name == '|needs\.release-binary\.result == 'success'", job)
        self.assertIn(guard, self.workflow("advisories.yml"))
        nightly = yaml_subset(self.workflow("properties.yml"))["jobs"]
        self.assertEqual({job["if"] for job in nightly.values()}, {f"github.event_name != 'schedule' || {guard}"})
        release = self.workflow("release.yml").split("\njobs:\n", 1)[1]
        parts = re.split(r"^ {2}([a-z][\w-]*):\s*$", release, flags=re.M)
        blocks = dict(zip(parts[1::2], parts[2::2]))
        # gate holds the guard first; every other job needs it, directly or
        # through a job that does, and any `if` of theirs only narrows the
        # channel, with no status function that would run it past a skip.
        self.assertTrue(self.field(blocks["gate"], "if").startswith(f"{guard} && "))
        self.assertIsNone(self.field(blocks["gate"], "needs"))
        reaches = {"gate"}
        for job, block in blocks.items():
            if job != "gate":
                needs = self.field(block, "needs").strip("[]").split(", ")
                for need in needs:
                    self.assertIn(need, blocks, job)
                self.assertTrue(reaches & set(needs), job)
                reaches.add(job)
                condition = self.field(block, "if")
                if condition is not None:
                    self.assertRegex(condition, r"^needs\.gate\.outputs\.channel (==|!=) '(stable|nightly|)'$", job)

    def test_the_macos_leg_runs_on_apple_silicon_for_every_event(self):
        # ADR-243: a pull request, a push to main, the daily run and a dispatch alike.
        ci = yaml_subset(self.workflow("ci.yml"))
        job = ci["jobs"]["rust-macos"]
        self.assertEqual(job["runs-on"], "macos-15")
        self.assertEqual(str(job["timeout-minutes"]), "75")
        # Evaluated as GitHub reads it, for a ready pull request and for main:
        # it runs when PUBLIC is true and the plan ran and skips nothing, even
        # with success() false as on a pull request, whose main gate is
        # skipped, and each of those turned off skips it. The evaluator knows no main gate
        # context, so main's push runs it whatever the main gate finds (the
        # pull request's leg may have skipped, ADR-239). CiDraftWorkflow covers a
        # draft.
        offs = {
            "vars.PUBLIC": "false",
            "needs.plan.result": "skipped",
            "needs.plan.outputs.skip-build": "true",
            "needs.plan.outputs.skip-macos": "true",
        }
        for event, draft in (("pull_request", False), ("push", None)):
            context = {**CiDraftWorkflow.RUN_ALL, "github.event_name": event, "github.event.pull_request.draft": draft}
            with self.subTest(event=event):
                self.assertTrue(github_if(job["if"], context))
                for name, off in offs.items():
                    with self.subTest(off=name):
                        self.assertFalse(github_if(job["if"], {**context, name: off}))
        self.assertEqual(ci["jobs"]["plan"]["outputs"]["skip-macos"], "${{ steps.decide.outputs.skip-macos }}")
        # No other job, and no other workflow, changed its runner.
        for name, other in ci["jobs"].items():
            if name != "rust-macos":
                self.assertNotIn("macos", json.dumps(other.get("runs-on", "")), name)
        self.assertIn("rust-macos", ci["jobs"]["checks-passed"]["needs"])

    def test_the_macos_re_run_workflow_runs_mains_script_with_the_least_it_needs(self):
        doc = yaml_subset(self.workflow("macos-rerun.yml"))
        self.assertEqual(set(doc), {"name", "on", "permissions", "concurrency", "jobs"})
        # A schedule and a dispatch start it: no event of a pull request, and
        # no workflow_run, which would run in main's context on a run's completion.
        self.assertEqual(set(doc["on"]), {"schedule", "workflow_dispatch"})
        self.assertEqual(doc["on"]["schedule"], [{"cron": "3,13,23,33,43,53 * * * *"}])
        ci = yaml_subset(self.workflow("ci.yml"))
        self.assertEqual(doc["permissions"], {"contents": "read"})
        self.assertEqual(doc["concurrency"], {"group": "macos-rerun", "cancel-in-progress": False})
        self.assertEqual(list(doc["jobs"]), ["rerun"])
        job = doc["jobs"]["rerun"]
        self.assertEqual(job["if"], "vars.PUBLIC == 'true' && github.repository == 'tileshq/tiles'")
        self.assertEqual(job["permissions"], {"contents": "read", "actions": "write"})
        checkout, step = job["steps"]
        self.assertRegex(checkout["uses"], r"^actions/checkout@")
        self.assertEqual(checkout["with"], {
            "ref": "${{ github.event.repository.default_branch }}", "persist-credentials": False,
            "sparse-checkout": "scripts/ci-macos-rerun.py", "sparse-checkout-cone-mode": False,
        })
        self.assertEqual(step["run"], "python3 scripts/ci-macos-rerun.py")
        self.assertEqual(set(step["env"]), {"GITHUB_TOKEN", "WORKFLOW", "JUDGES", "ADVISORY"})
        self.assertEqual(step["env"]["GITHUB_TOKEN"], "${{ github.token }}")
        self.assertEqual(step["env"]["WORKFLOW"], "ci.yml")

        def scalars(node):
            if isinstance(node, dict):
                for key, value in node.items():
                    yield key
                    yield from scalars(value)
            elif isinstance(node, list):
                for item in node:
                    yield from scalars(item)
            else:
                yield node

        expressions = [expr for value in scalars(doc) if isinstance(value, str) for expr in re.findall(r"\$\{\{(.*?)\}\}", value, re.S)]
        self.assertIn(" github.token ", expressions)
        self.assertEqual([expr for expr in expressions if re.search(r"\bsecrets\b", expr)], [])
        # The judges it may find failed are the required check alone, and the
        # advisory jobs it ignores are those checks passed ignores.
        judges = {line for line in step["env"]["JUDGES"].splitlines() if line}
        self.assertEqual(judges, {ci["jobs"]["checks-passed"]["name"]})
        advisory = {line for line in step["env"]["ADVISORY"].splitlines() if line}
        self.assertEqual(advisory, {line for line in ci["jobs"]["checks-passed"]["steps"][-1]["env"]["ADVISORY"].splitlines() if line})
        self.assertEqual(ci["jobs"]["rust-macos"]["name"], "lint and test (macOS)")

    def test_the_harness_watch_reads_metadata_with_the_least_it_needs(self):
        doc = yaml_subset(self.workflow("harness-watch.yml"))
        self.assertEqual(set(doc), {"name", "on", "permissions", "concurrency", "jobs"})
        self.assertEqual(set(doc["on"]), {"schedule", "workflow_dispatch"})
        self.assertEqual(doc["permissions"], {"contents": "read", "issues": "write"})
        self.assertEqual(doc["concurrency"], {"group": "harness-watch", "cancel-in-progress": False})
        self.assertEqual(list(doc["jobs"]), ["watch"])
        job = doc["jobs"]["watch"]
        self.assertEqual(set(job), {"name", "if", "runs-on", "timeout-minutes", "steps"})
        self.assertEqual(job["if"], "github.event_name != 'schedule' || vars.PUBLIC == 'true'")
        steps = job["steps"]
        self.assertEqual([step["run"] for step in steps if "run" in step], ["python3 scripts/harness-watch.py"])
        for step in steps:
            self.assertLessEqual(set(step), {"name", "uses", "with", "run", "env"})
            if "uses" in step:
                self.assertRegex(step["uses"], r"^actions/checkout@")
                self.assertEqual(step["with"], {"persist-credentials": False})
            token = {"GITHUB_TOKEN": "${{ secrets.GITHUB_TOKEN }}"} if "run" in step else None
            self.assertEqual(step.get("env"), token)

    def run_step(self, run: str, env: dict[str, str], gh: str | None = None, files: str = "",
                 blobs: dict[str, bytes] | None = None) -> subprocess.CompletedProcess:
        """A workflow step's script under bash from the repository root, with RUNNER_TEMP and a stub `gh`.

        The stub answers as GitHub's API does: a pull request's files as the step's jq prints
        them, a blob as its base64 content, and anything else with `gh`, the commit lines."""
        with tempfile.TemporaryDirectory() as tmp:
            temp, stubs = Path(tmp) / "runner", Path(tmp) / "bin"
            temp.mkdir()
            stubs.mkdir()
            (temp / "deny.txt").write_text("")
            (stubs / "commits.out").write_text(gh or "")
            (stubs / "files.out").write_text(files)
            for sha, data in (blobs or {}).items():
                (stubs / f"blob-{sha}").write_text(base64.encodebytes(data).decode())
            stub = stubs / "gh"
            stub.write_text('#!/bin/sh\nhere="$(dirname "$0")"\nfor a in "$@"; do case "$a" in\n'
                            '  */git/blobs/*) [ -f "$here/blob-${a##*/}" ] || exit 1; cat "$here/blob-${a##*/}"; exit ;;\n'
                            '  */files) cat "$here/files.out"; exit ;;\nesac; done\ncat "$here/commits.out"\n')
            stub.chmod(0o755)
            path = f"{stubs}{os.pathsep}{os.environ.get('PATH', '')}"
            return subprocess.run(["bash", "-c", run], cwd=HERE.parent, capture_output=True, text=True,
                                  env={**os.environ, "PATH": path, "RUNNER_TEMP": str(temp), **env})

    @unittest.skipUnless(shutil.which("bash") and shutil.which("base64"), "needs bash and base64")
    def test_every_commit_message_of_a_pull_request_is_held_to_the_leak_rules(self):
        job = yaml_subset(self.workflow("ci.yml"))["jobs"]["pull-request-text"]
        step = next(step for step in job["steps"] if step.get("name") == "Check each commit message")
        self.assertEqual(step["if"], "success() || failure()")

        def commits(*messages: tuple[str, str]) -> str:
            return "".join(f"{sha} {base64.b64encode(text.encode()).decode()}\n" for sha, text in messages)

        env = {"GITHUB_REPOSITORY": "example/repo", "NUMBER": "7"}
        bad, good = ("a" * 40, "docs(docs): as the owner asked\n\nIt names the folder.\n"), ("b" * 40, "docs(docs): name the cache folder\n")
        run = self.run_step(step["run"], env, commits(bad, good))
        self.assertNotEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertIn(f"commit {bad[0]}", run.stdout.splitlines())
        self.assertIn(f"commit {good[0]}", run.stdout.splitlines())
        self.assertIn("FAIL P4 no word for who asked, wrote or ran it  [owner]", run.stdout)
        run = self.run_step(step["run"], env, commits(good, ("c" * 40, "fix(cli): keep charts on screen after a resize\n")))
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)

    @unittest.skipUnless(shutil.which("bash") and shutil.which("base64") and shutil.which("grep"), "needs bash, base64 and grep")
    def test_every_added_file_name_and_document_is_held_to_the_leak_rules(self):
        job = yaml_subset(self.workflow("ci.yml"))["jobs"]["pull-request-text"]
        step = next(step for step in job["steps"] if step.get("name") == "Check added file names and documents")
        self.assertEqual(step["if"], "success() || failure()")
        env = {"GITHUB_REPOSITORY": "example/repo", "NUMBER": "7", "DENY": ""}
        record = b"# A bar line draws its line over its columns\n\nThe line reads the right-hand axis.\n"
        blobs = {
            "1" * 40: record,
            "2" * 40: b"# Palette\n\nThe owner chose the blue to violet palette.\n",
            "3" * 40: b"\x89PNG\r\n\x1a\n\x00\x00 the owner",
            "4" * 40: b"Series colours use palette A4.\n",
        }

        def files(*rows: tuple[str, str, str]) -> str:
            return "".join("\t".join(row) + "\n" for row in rows)

        clean = (
            ("added", "1" * 40, "docs/adr/ADR-163-a-bar-line-draws-its-line-over-its-columns.md"),
            ("added", "3" * 40, "docs/readme/card.png"),
            ("renamed", "2" * 40, "docs/palette-notes.md"),
            ("added", "4" * 40, "crates/tiles-cli/src/owner_only.rs"),
            # Source files have no blob here: the stub fails a fetch of one, so they pass only unread.
            ("added", "5" * 40, "crates/tiles-term/src/worker.rs"),
            ("added", "6" * 40, "crates/tiles-term/src/lane_status.rs"),
        )
        run = self.run_step(step["run"], env, files=files(*clean), blobs=blobs)
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        for change, _, name in clean:
            self.assertIn(f"{change} {name}", run.stdout.splitlines())
        for rows, word in (
            ((("added", "1" * 40, "docs/adr/ADR-163-the-house-series-take-the-owners-blue-to-violet-palette.md"),), "owners"),
            ((("renamed", "1" * 40, "docs/adr/ADR-163-as-the-captain-asked.md"),), "captain"),
            ((("added", "2" * 40, "docs/palette.md"),), "owner"),
            ((("copied", "2" * 40, "CHANGELOG.md"),), "owner"),
            ((("added", "2" * 40, "verify/cli/README.txt"),), "owner"),
            ((("added", "4" * 40, "crates/tiles-cli/src/owner_notes.rs"),), "owner"),
        ):
            with self.subTest(rows[0][2]):
                run = self.run_step(step["run"], env, files=files(*clean, *rows), blobs=blobs)
                self.assertNotEqual(run.returncode, 0, run.stdout + run.stderr)
                self.assertIn(f"FAIL P4 no word for who asked, wrote or ran it  [{word}]", run.stdout)
                for change, _, name in clean + rows:
                    self.assertIn(f"{change} {name}", run.stdout.splitlines())
        run = self.run_step(step["run"], {**env, "DENY": "build-host-7"},
                            files=files(("added", "4" * 40, "docs/build-host-7-notes.md")), blobs=blobs)
        self.assertNotEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertIn("FAIL P3 no denied word  [1 hit]", run.stdout)
        # A document whose blob cannot be fetched fails the step; it is never skipped as empty.
        run = self.run_step(step["run"], env, files=files(*clean, ("added", "7" * 40, "docs/palette.md")), blobs=blobs)
        self.assertNotEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertIn("added docs/palette.md", run.stdout.splitlines())

    @unittest.skipUnless(shutil.which("bash") and shutil.which("git"), "needs bash and git")
    def test_every_tracked_file_is_read_for_the_pipelines_name(self):
        job = yaml_subset(self.workflow("ci.yml"))["jobs"]["pull-request-text"]
        # The whole tree is checked out, not the script alone.
        self.assertEqual(job["steps"][0]["with"], {"persist-credentials": False})
        step = next(step for step in job["steps"] if step.get("name") == "Check every tracked file")
        self.assertEqual(step["if"], "success() || failure()")
        self.assertEqual(step["env"], {"DENY": "${{ secrets.PR_DENY_WORDS }}"})
        # A fork's run has no word list: it says so and passes.
        run = self.run_step(step["run"], {"DENY": ""})
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
        self.assertIn("No private word list", run.stdout)
        # This tree, read with a list of words it holds that are not the pipeline's name.
        run = self.run_step(step["run"], {"DENY": "herdr\ncaptain"})
        self.assertEqual((run.returncode, run.stdout), (0, "PASS P7 no tracked file names the review pipeline\n"),
                         run.stdout + run.stderr)

    @unittest.skipUnless(shutil.which("bash"), "needs bash")
    def test_the_private_list_is_checked_for_the_pipelines_name_by_its_digest(self):
        job = yaml_subset(self.workflow("ci.yml"))["jobs"]["pull-request-text"]
        step = next(step for step in job["steps"] if step.get("name") == "Check the private list names the review pipeline")
        self.assertEqual(step["if"], "success() || failure()")
        self.assertEqual(step["env"]["DENY"], "${{ secrets.PR_DENY_WORDS }}")
        self.assertEqual(step["env"]["FORK"], "${{ github.event.pull_request.head.repo.full_name != github.repository }}")
        # The digest it wants is the hyphenated name P7 keeps out of the tree.
        self.assertIn(step["env"]["NAME_SHA256"], check_pr.KEPT_OUT)
        # A made-up name stands in for the real one, whose digest the step is given here.
        stand_in = {"FORK": "false", "NAME_SHA256": hashlib.sha256(b"northwind-gate").hexdigest()}
        for deny, code, said in (
            ("herdr\n  Northwind-Gate \ncaptain", 0, "PASS the private word list names the review pipeline"),
            ("herdr\nnorthwind-?gate\nnorthwind-gates", 1, "FAIL the private word list does not name the review pipeline"),
            ("", 1, "FAIL the private word list does not name the review pipeline"),
        ):
            with self.subTest(deny):
                run = self.run_step(step["run"], {**stand_in, "DENY": deny})
                # Only the verdict is printed: no line of the list, and no digest.
                self.assertEqual((run.returncode, run.stdout), (code, said + "\n"), run.stderr)
        run = self.run_step(step["run"], {**stand_in, "FORK": "true", "DENY": ""})
        self.assertEqual((run.returncode, run.stdout), (0, "No private word list in a fork's run: not checked.\n"))

    @unittest.skipUnless(shutil.which("bash"), "needs bash")
    def test_a_maintainers_comment_is_held_to_the_leak_rules(self):
        doc = yaml_subset(self.workflow("comment.yml"))
        self.assertEqual(doc["permissions"], {"contents": "read"})
        self.assertEqual(set(doc["on"]), {"issue_comment", "pull_request_review_comment", "pull_request_review"})
        job = doc["jobs"]["comment-text"]
        checkout = job["steps"][0]
        self.assertEqual(checkout["with"]["ref"], "${{ github.event.repository.default_branch }}")
        self.assertEqual(checkout["with"]["sparse-checkout"], "scripts/check_pr.py")
        step = next(step for step in job["steps"] if step.get("name") == "Check the comment")
        url = "https://github.com/example/repo/pull/7#issuecomment-1"
        for text, deny, code in (
            ("The cache folder is named after the version.", "", 0),
            ("Ready to merge, as the owner asked.", "", 1),
            ("For Northwind.", "northwind", 1),
        ):
            with self.subTest(text):
                run = self.run_step(step["run"], {"TEXT": text, "URL": url, "DENY": deny})
                self.assertEqual(run.returncode, code, run.stdout + run.stderr)
                self.assertEqual(run.stdout.splitlines()[0], url)

    def test_the_mutation_runs_never_block_a_merge_and_watch_the_configured_files(self):
        doc = yaml_subset(self.workflow("mutants.yml"))
        self.assertEqual(set(doc["on"]), {"pull_request", "schedule", "workflow_dispatch"})
        self.assertEqual(doc["permissions"], {"contents": "read"})
        self.assertEqual(set(doc["jobs"]), {"in-diff", "weekly"})
        for name, job in doc["jobs"].items():
            self.assertIs(job["continue-on-error"], True, name)
            self.assertNotIn(name, self.jobs())
        self.assertEqual(doc["jobs"]["in-diff"]["if"], "github.event_name == 'pull_request'")
        self.assertEqual(
            doc["jobs"]["weekly"]["if"],
            "github.event_name != 'pull_request' && (github.event_name != 'schedule' || vars.PUBLIC == 'true')",
        )
        self.assertEqual(doc["jobs"]["weekly"]["strategy"]["matrix"]["shard"], [str(k) for k in range(32)])
        self.assertEqual(doc["jobs"]["weekly"]["strategy"]["max-parallel"], "6")
        globs = tomllib.loads((HERE.parent / ".cargo/mutants.toml").read_text())["examine_globs"]
        self.assertEqual(doc["on"]["pull_request"]["paths"], globs + [".cargo/mutants.toml", ".github/workflows/mutants.yml"])

    def test_every_action_is_pinned_to_a_commit(self):
        for path in sorted((HERE.parent / ".github/workflows").glob("*.yml")):
            # Not the `statuses:` permission, whose name ends in "uses".
            for used in re.findall(r"(?<![\w-])uses: (\S+)", path.read_text()):
                self.assertRegex(used, r"^[\w./-]+@[0-9a-f]{40}$", path.name)

    def test_every_issue_form_label_is_on_the_list(self):
        listed = set(re.findall(r"^\| `([^`]+)` \|", (HERE.parent / ".github/labels.md").read_text(), re.M))
        self.assertTrue(listed)
        for form in sorted((HERE.parent / ".github/ISSUE_TEMPLATE").glob("*.yml")):
            match = re.search(r"^labels: \[(.*)\]$", form.read_text(), re.M)
            for label in match[1].split(", ") if match else []:
                self.assertIn(label.strip('"'), listed, form.name)

    def test_fuzz_is_one_job_that_runs_the_plans_targets(self):
        """ADR-064, amended 2026-12-31: one runner, every target built, the
        plan's targets run one after another, and only an outside pull
        request or a skipped plan skips the job."""
        ci = yaml_subset(self.workflow("ci.yml"))["jobs"]
        job = ci["fuzz"]
        self.assertEqual(job["name"], "fuzz")
        self.assertNotIn("strategy", job)
        self.assertEqual(job["needs"], ["plan"])
        for case, context, runs in (
            ("an outside pull request", {"needs.plan.result": "success", "needs.plan.outputs.outside": "true"}, False),
            ("a skipped plan", {"needs.plan.result": "skipped", "needs.plan.outputs.outside": ""}, False),
            ("a cancelled run", {"needs.plan.result": "success", "needs.plan.outputs.outside": "false", "run": "cancelled"}, False),
            ("a failed plan, which writes no output", {"needs.plan.result": "failure", "needs.plan.outputs.outside": ""}, True),
            ("a pull request or a push", {"needs.plan.result": "success", "needs.plan.outputs.outside": "false"}, True),
        ):
            with self.subTest(case):
                self.assertEqual(github_job_runs(job["if"], {}, context), runs)
        self.assertEqual(ci["plan"]["outputs"]["fuzz-targets"], "${{ steps.decide.outputs.fuzz-targets }}")
        self.assertEqual(job["env"]["TARGETS"], "${{ needs.plan.outputs.fuzz-targets }}")
        nightly = job["env"]["NIGHTLY"]

        def fuzz(targets: str, crashes: str = "") -> tuple[int, str, list[list[str]]]:
            """Runs the job's steps in order, as the runner does, until one
            fails, against a stand-in cargo that records each call, lists the
            targets alpha and beta, and fails to fuzz the target `crashes`."""
            root = Path(tempfile.mkdtemp())
            self.addCleanup(shutil.rmtree, root)
            stubs = root / "stub-bin"
            stubs.mkdir()
            (stubs / "cargo").write_text(
                '#!/bin/sh\nprintf \'%s\\n\' "$*" >> "$LOG"\n'
                'if [ "$2 $3" = "fuzz list" ]; then printf \'alpha\\nbeta\\n\'; fi\n'
                'if [ "$2 $3" = "fuzz run" ] && [ "$4" = "$CRASHES" ]; then exit 1; fi\n'
            )
            (stubs / "rustup").write_text("#!/bin/sh\n")
            for tool in ("cargo", "rustup"):
                (stubs / tool).chmod(0o755)
            log = root / "cargo.log"
            log.touch()
            env = {"PATH": f"{stubs}:/usr/bin:/bin", "NIGHTLY": nightly, "TARGETS": targets, "CRASHES": crashes, "LOG": str(log)}
            code, out = 0, ""
            for step in job["steps"]:
                if "run" in step:
                    result = subprocess.run(["bash", "-e", "-c", step["run"]], cwd=root, env=env, capture_output=True, text=True)
                    code, out = result.returncode, out + result.stdout
                    if code:
                        break
            calls = [line.split() for line in log.read_text().splitlines()]
            return code, out, [call[1:] for call in calls if call[:1] == [f"+{nightly}"]]

        def fuzzed(*targets: str) -> list[list[str]]:
            # cargo-fuzz's command line: the target, its seed corpus, then libFuzzer's 60 s limit.
            return [["fuzz", "run", t, f"fuzz/corpus/{t}", "--", "-max_total_time=60"] for t in targets]

        # Every target is built before any is fuzzed, and only the plan's targets run, in its order.
        code, _, calls = fuzz("warehouse_rows block terminal_replies")
        self.assertEqual(code, 0)
        self.assertEqual(calls, [["fuzz", "build"], *fuzzed("warehouse_rows", "block", "terminal_replies")])
        # A crash fails the job only after the targets after it ran, and names the target.
        code, out, calls = fuzz("warehouse_rows block terminal_replies", crashes="block")
        self.assertEqual(code, 1)
        self.assertEqual(calls, [["fuzz", "build"], *fuzzed("warehouse_rows", "block", "terminal_replies")])
        self.assertRegex(out, r"::error::.*\bblock\b")
        # An empty output, as a crashed plan leaves, fuzzes every target cargo-fuzz lists.
        code, _, calls = fuzz("")
        self.assertEqual(code, 0)
        self.assertEqual([c for c in calls if c[:2] == ["fuzz", "run"]], fuzzed("alpha", "beta"))
        self.assertEqual(calls[0], ["fuzz", "build"])
        # Eleven targets one after another, 61 s each, fit with room to spare.
        self.assertGreaterEqual(int(job["timeout-minutes"]), 11 + 15)
        # Each run of the job tests its own targets, so every check the job
        # gates waits for it.
        for key in ("checks-passed", "budget", "nightly"):
            self.assertIn("fuzz", ci[key]["needs"], key)

    def test_every_property_test_runs_nightly_and_with_a_fixed_count_on_pull_requests(self):
        nightly = yaml_subset(self.workflow("properties.yml"))
        cases = re.fullmatch(r"\$\{\{ inputs\.cases \|\| '(\d+)' \}\}", nightly["env"]["PROPTEST_CASES"])
        self.assertGreater(int(cases[1]), 256)
        runs = [shlex.split(step["run"]) for job in nightly["jobs"].values() for step in job["steps"] if "run" in step]
        runs = [run for run in runs if run[:2] == ["cargo", "test"]]

        def runs_with(*pairs: tuple[str, ...]) -> list[list[str]]:
            return [run for run in runs if all(any(run[i:i + len(pair)] == list(pair) for i in range(len(run))) for pair in pairs)]

        found, stems = 0, set()
        for path in sorted((HERE.parent / "crates").rglob("*.rs")):
            if not re.search(r"^\s*proptest! \{", path.read_text(), re.M):
                continue
            found += 1
            crate = path.relative_to(HERE.parent / "crates").parts[0]
            within = path.relative_to(HERE.parent / "crates" / crate)
            if within.parts[0] == "tests":
                stems.add(path.stem)
                self.assertTrue(runs_with(("-p", crate), ("--test", path.stem)), path)
            else:
                module = "::".join(within.with_suffix("").parts[1:])
                lib = runs_with(("-p", crate), ("--lib",))
                self.assertTrue([run for run in lib if "--" in run and module in run[run.index("--") + 1:]], path)
        self.assertTrue(found)
        ci = yaml_subset(self.workflow("ci.yml"))
        # Linux runs the tests in rust-test, macOS in rust-macos (ADR-188).
        for name in ("rust-test", "rust-macos"):
            self.assertIn(name, list(ci["jobs"]), f"ci.yml has no {name} job")
            fixed = 0
            for step in ci["jobs"][name]["steps"]:
                run = shlex.split(step.get("run", "").split("\n", 1)[0])
                if run[:2] != ["cargo", "test"]:
                    continue
                only = {run[i + 1] for i, token in enumerate(run[:-1]) if token == "--test"}
                if only and not only & stems:
                    continue
                fixed += 1
                env = step.get("env") or {}
                self.assertEqual(env.get("PROPTEST_CASES"), "256", f"{name}: {step['name']}")
                self.assertRegex(env.get("PROPTEST_RNG_SEED", ""), r"^\d+$", f"{name}: {step['name']}")
            self.assertTrue(fixed, f"{name} runs no property test")

    def test_the_bench_job_compares_a_pull_request_with_its_first_parent(self):
        doc = yaml_subset(self.workflow("ci.yml"))
        self.assertIn("pull_request", doc["on"])
        job = doc["jobs"]["bench"]
        condition = re.fullmatch(r"\$\{\{\s*(.*?)\s*\}\}", job["if"])[1]
        self.assertNotIn("||", condition)
        self.assertIn("github.event_name == 'pull_request'", [part.strip() for part in condition.split("&&")])
        steps = job["steps"]
        self.assertRegex(steps[0]["uses"], r"^actions/checkout@")
        self.assertEqual(int(steps[0]["with"]["fetch-depth"]), 2)
        argv = [shlex.split(step.get("run", "")) for step in steps]
        added = [i for i, words in enumerate(argv) if words[:4] == ["git", "worktree", "add", "--detach"]]
        self.assertEqual(len(added), 1)
        self.assertEqual(argv[added[0]][4:], ["$RUNNER_TEMP/base", "HEAD^1"])
        gated = [i for i, words in enumerate(argv) if words[:2] == ["python3", "scripts/bench-gate.py"]]
        self.assertEqual(len(gated), 1)
        self.assertGreater(gated[0], added[0])
        flags = argv[gated[0]][2:]
        self.assertEqual(flags[flags.index("--base") + 1], "$RUNNER_TEMP/base")
        self.assertEqual(flags[flags.index("--head") + 1], ".")

    def test_the_gate_and_budget_wait_for_every_job(self):
        # The bench job is advisory until its noise on a hosted runner is
        # measured (ADR-181): the required check does not wait for it, the
        # time budget does.
        jobs = self.jobs()
        gate = set(self.field(jobs["checks-passed"], "needs").strip("[]").split(", "))
        self.assertEqual(gate, set(jobs) - {"main-gate", "checks-passed", "budget", "bench"})
        budget = set(self.field(jobs["budget"], "needs").strip("[]").split(", "))
        self.assertEqual(budget, gate | {"bench"})

    def test_the_kani_install_and_proofs_fail_the_proofs_job(self):
        # Kani is required (ADR-026): the required check waits for the proofs
        # job, and no step of it may fail without failing the job, so a proof
        # that did not run never passes.
        doc = yaml_subset(self.workflow("ci.yml"))["jobs"]
        self.assertIn("formal", doc["checks-passed"]["needs"])
        steps = doc["formal"]["steps"]
        for step in steps:
            self.assertNotIn("continue-on-error", step, step.get("name") or step.get("uses"))
        names = [step.get("name") for step in steps]
        install = steps[names.index("Install Kani")]
        prove = steps[names.index("Prove the kitty payload encoder (Kani)")]
        self.assertLess(names.index("Install Kani"), names.index("Prove the kitty payload encoder (Kani)"))
        self.assertNotIn("if", install)
        self.assertNotIn("if", prove)
        self.assertEqual(prove["run"], "sh verify/formal/kitty/check.sh")

    def run_kani_install(self, fail: int, cached: bool = False) -> tuple[subprocess.CompletedProcess, list[str]]:
        """Runs the proofs job's install step as GitHub runs it, with a fake
        cargo whose first `fail` installs fail; returns the result and the
        commands it ran."""
        version = yaml_subset(self.workflow("ci.yml"))["jobs"]["formal"]["env"]["KANI_VERSION"]
        script = yaml_subset(self.workflow("ci.yml"))["jobs"]["formal"]["steps"]
        script = next(step for step in script if step.get("name") == "Install Kani")["run"]
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            home, bin_, tree, log = root / "home", root / "bin", root / "tree", root / "calls.log"
            for folder in (home, bin_, tree / "scripts"):
                folder.mkdir(parents=True)
            if cached:
                driver = home / ".kani" / f"kani-{version}" / "bin" / "kani-driver"
                driver.parent.mkdir(parents=True)
                driver.write_text("")
                driver.chmod(0o755)
            (root / "left").write_text(str(fail))
            (bin_ / "cargo").write_text(
                "#!/bin/sh\n"
                f"echo \"cargo $*\" >> '{log}'\n"
                "if [ \"$1\" = install ]; then\n"
                f"  left=$(cat '{root}/left')\n"
                f"  if [ \"$left\" -gt 0 ]; then echo $((left - 1)) > '{root}/left'; exit 101; fi\n"
                "fi\n"
                "if [ \"$1 $2\" = 'kani setup' ]; then\n"
                f"  mkdir -p \"$HOME/.kani/kani-$KANI_VERSION/bin\" && : > \"$HOME/.kani/kani-$KANI_VERSION/bin/kani-driver\"\n"
                f"  chmod +x \"$HOME/.kani/kani-$KANI_VERSION/bin/kani-driver\"\n"
                "fi\n"
            )
            (bin_ / "sleep").write_text(f"#!/bin/sh\necho \"sleep $*\" >> '{log}'\n")
            for fake in ("cargo", "sleep"):
                (bin_ / fake).chmod(0o755)
            (tree / "scripts/fetch-kani-bundle.sh").write_text(f"echo \"fetch $*\" >> '{log}'\necho \"$1/bundle.tar.gz\"\n")
            env = {"PATH": f"{bin_}:/usr/bin:/bin", "HOME": str(home), "KANI_VERSION": version, "RUNNER_TEMP": str(root / "runner")}
            result = subprocess.run(
                ["bash", "--noprofile", "--norc", "-eo", "pipefail", "-c", script],
                cwd=tree, env=env, capture_output=True, text=True, timeout=30,
            )
            calls = log.read_text().splitlines() if log.exists() else []
        return result, [call.replace(str(root), "ROOT") for call in calls]

    def test_the_kani_install_retries_once_and_then_fails_the_job(self):
        installs = lambda calls: [call for call in calls if call.startswith("cargo install ")]
        result, calls = self.run_kani_install(fail=0)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(installs(calls)), 1)
        self.assertIn("cargo kani setup --use-local-bundle ROOT/runner/kani/bundle.tar.gz", calls)
        # A failed first attempt is tried once more, after a pause.
        result, calls = self.run_kani_install(fail=1)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(len(installs(calls)), 2)
        self.assertEqual(len([call for call in calls if call.startswith("sleep ")]), 1)
        self.assertEqual(calls[-1], "cargo kani setup --use-local-bundle ROOT/runner/kani/bundle.tar.gz")
        # A second failure fails the step, and so the job; no third attempt.
        result, calls = self.run_kani_install(fail=2)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(len(installs(calls)), 2)
        self.assertFalse([call for call in calls if call.startswith("cargo kani setup")])
        # A cached install runs nothing.
        result, calls = self.run_kani_install(fail=2, cached=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(calls, [])

    def test_the_gate_reads_every_job_but_the_advisory_ones(self):
        doc = yaml_subset(self.workflow("ci.yml"))["jobs"]
        job = doc["checks-passed"]
        # pull-requests: read for the live draft state (ADR-191) and the
        # mac-verdict's open pull request, statuses: read for the mac-verdict
        # status (ADR-239, amended 2026-12-30), and no write.
        self.assertEqual(job["permissions"], {"contents": "read", "actions": "read", "pull-requests": "read", "statuses": "read"})
        step = job["steps"][-1]
        self.assertEqual(step["run"], "python3 scripts/ci-checks-passed.py")
        self.assertEqual(step["env"]["GITHUB_TOKEN"], "${{ github.token }}")
        self.assertEqual(step["env"]["SELF"], job["name"])
        self.assertNotIn("continue-on-error", step)
        checkout = job["steps"][-2]
        self.assertRegex(checkout["uses"], r"^actions/checkout@")
        # The gate shares ci-macos-rerun.py's test of a refusal.
        self.assertEqual(checkout["with"]["sparse-checkout"], "scripts/ci-checks-passed.py\nscripts/ci-macos-rerun.py\n")
        # The advisory jobs are those the gate does not wait for, which may
        # still run beside it; the main gate it does not wait for finished first.
        advisory = {line for line in step["env"]["ADVISORY"].splitlines() if line}
        unwaited = set(doc) - set(job["needs"]) - {"main-gate", "checks-passed"}
        self.assertEqual(advisory, {doc[name]["name"] for name in unwaited})


class SteeringFiles(unittest.TestCase):
    """scripts/steering-files.py fails an outside pull request that changes a file agents obey."""

    WORKFLOW = HERE.parent / ".github/workflows/steering-files.yml"

    @staticmethod
    def changed(*paths: str) -> list[dict]:
        return [{"filename": path, "status": "modified"} for path in paths]

    def run_script(self, files: list[dict], association: str, count: str | None = None, head_repo: str = "someone/tiles") -> subprocess.CompletedProcess:
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root, True)
        listed = root / "files.jsonl"
        listed.write_text("".join(json.dumps(entry) + "\n" for entry in files))
        env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "AUTHOR_ASSOCIATION": association, "REPO": "tileshq/tiles", "HEAD_REPO": head_repo}
        if count != "unset":
            env["CHANGED_FILES"] = str(len(files)) if count is None else count
        return subprocess.run([sys.executable, str(HERE / "steering-files.py"), str(listed)], env=env, capture_output=True, text=True, timeout=60)

    def test_a_maintainer_passes_whatever_it_changes(self):
        for association in ("OWNER", "MEMBER", "COLLABORATOR"):
            with self.subTest(association):
                result = self.run_script(self.changed("CLAUDE.md", ".claude/settings.json", "crates/x.rs"), association)
                self.assertEqual(result.returncode, 0, result.stdout)
                self.assertNotIn("::error::", result.stdout)
                self.assertIn("CLAUDE.md", result.stdout)

    def test_a_branch_of_this_repository_passes_whatever_its_association(self):
        # The event reports a private organization member as CONTRIBUTOR; only write access pushes a branch here.
        for association in ("CONTRIBUTOR", "NONE", ""):
            with self.subTest(association):
                result = self.run_script(self.changed("CLAUDE.md", ".github/workflows/ci.yml"), association, head_repo="tileshq/tiles")
                self.assertEqual(result.returncode, 0, result.stdout)
                self.assertNotIn("::error::", result.stdout)
                self.assertIn("A maintainer (a branch of this repository)", result.stdout)
        self.assertEqual(self.run_script(self.changed("crates/x.rs"), "CONTRIBUTOR", count="3001", head_repo="tileshq/tiles").returncode, 0)

    def test_a_fork_or_a_deleted_head_repository_is_not_this_repository(self):
        for head_repo in ("someone/tiles", "tileshq/tiles-fork", "TILESHQ/tiles-x", ""):
            with self.subTest(head_repo):
                self.assertEqual(self.run_script(self.changed("CLAUDE.md"), "CONTRIBUTOR", head_repo=head_repo).returncode, 1)
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root, True)
        (root / "files.jsonl").write_text(json.dumps({"filename": "CLAUDE.md", "status": "added"}) + "\n")
        unset = subprocess.run([sys.executable, str(HERE / "steering-files.py"), str(root / "files.jsonl")], env={"AUTHOR_ASSOCIATION": "NONE", "REPO": "", "HEAD_REPO": ""}, capture_output=True, text=True, timeout=60)
        self.assertEqual(unset.returncode, 1, unset.stdout)

    def test_anyone_else_with_a_steering_file_fails_and_is_told_why(self):
        for association in ("CONTRIBUTOR", "FIRST_TIME_CONTRIBUTOR", "FIRST_TIMER", "NONE", "MANNEQUIN", ""):
            with self.subTest(association):
                result = self.run_script(self.changed("crates/x.rs", "AGENTS.md"), association)
                self.assertEqual(result.returncode, 1, result.stdout)
                error = [line for line in result.stdout.splitlines() if line.startswith("::error::")]
                self.assertEqual(len(error), 1, result.stdout)
                self.assertIn("AGENTS.md", error[0])
                self.assertIn("Only a maintainer changes these files", error[0])
                self.assertIn("a maintainer will port it", error[0])
                self.assertIn("  - AGENTS.md", result.stdout.splitlines())
                self.assertNotIn("crates/x.rs", result.stdout)

    def test_anyone_else_without_one_passes(self):
        files = self.changed("crates/tiles-cli/src/main.rs", "docs/development.md", "adapters/claude/hooks/hooks.json", "README.md")
        result = self.run_script(files, "NONE")
        self.assertEqual(result.returncode, 0, result.stdout)
        self.assertIn("No file that steers an agent, runs as a hook or controls CI changed.", result.stdout)

    def test_every_kind_of_change_counts_and_a_rename_by_either_name(self):
        for entry, steering, other in (
            ({"filename": "CLAUDE.md", "status": "added"}, "CLAUDE.md", None),
            ({"filename": ".mcp.json", "status": "removed"}, ".mcp.json", None),
            ({"filename": ".codex/config.toml", "status": "modified"}, ".codex/config.toml", None),
            ({"filename": ".claude/settings.local.json", "status": "renamed", "previous_filename": "notes/settings.json"}, ".claude/settings.local.json", "notes/settings.json"),
            ({"filename": "notes/rules.md", "status": "renamed", "previous_filename": ".cursor/rules/style.mdc"}, ".cursor/rules/style.mdc", "notes/rules.md"),
            ({"filename": ".husky/pre-push", "status": "copied", "previous_filename": "scripts/pre-push"}, ".husky/pre-push", "scripts/pre-push"),
        ):
            with self.subTest(entry["filename"]):
                result = self.run_script([entry], "CONTRIBUTOR")
                self.assertEqual(result.returncode, 1, result.stdout)
                self.assertIn(f"  - {steering}", result.stdout.splitlines())
                if other:
                    self.assertNotIn(other, result.stdout)

    def test_every_listed_path_matches_in_any_folder_and_any_case(self):
        for path in (
            "CLAUDE.md", "claude.md", "Claude.Md", "crates/tiles-cli/CLAUDE.md", "docs/deep/er/claude.MD",
            "AGENTS.md", "adapters/pi/Agents.md", "GEMINI.md", "x/gemini.md",
            ".mcp.json", ".MCP.json", "adapters/.mcp.json",
            ".claude/settings.json", ".claude/settings.local.json", ".Claude/commands/a.md", "x/.claude/skills/s/SKILL.md", ".claude",
            ".codex/config.toml", ".cursor/rules/a.mdc", ".CURSOR/x", ".opencode/opencode.json", "deep/.opencode/agent/a.md",
            ".github/hooks/hooks.json", ".GitHub/Hooks/a.json", ".husky/pre-commit", ".githooks/pre-push",
            ".pre-commit-config.yaml", "lefthook.yml", ".lefthook.yml", "Lefthook.YML",
            "lefthook.yaml", ".lefthook.yaml", "lefthook.toml", ".lefthook.toml", "lefthook.json", ".lefthook.json",
            "lefthook.jsonc", ".lefthook.jsonc", "lefthook-local.yml", "lefthook-local.yaml", ".lefthook-local.yml",
            "x/lefthook-local.toml", ".config/lefthook.json", ".lefthook/pre-commit/lint.sh", "x/.Lefthook-Local/commit-msg/a.sh",
            ".gemini/settings.json", "x/.Gemini/commands/a.toml",
            "AGENTS.override.md", "x/agents.OVERRIDE.md", "CLAUDE.local.md", "x/Claude.Local.md",
            "opencode.json", "x/OpenCode.json", "opencode.jsonc", "x/opencode.JSONC", ".cursorrules", "x/.CursorRules",
            ".github/copilot-instructions.md", "x/.GitHub/Copilot-Instructions.md",
            ".github/instructions/rust.instructions.md", "x/.github/Instructions/a.md",
            ".github/workflows/ci.yml", ".GitHub/Workflows/steering-files.yml", ".github/actions/setup/action.yml", ".github/actions",
            ".agents/skills/release/SKILL.md", ".pi/extensions/card.ts", "x/.PI/settings.json", ".github/agents/reviewer.agent.md", "x/.GitHub/Prompts/a.prompt.md",
            ".windsurfrules", "x/.WindsurfRules", ".windsurf/rules/a.md", ".clinerules", "x/.ClineRules/a.md", ".vscode/tasks.json", "x/.VSCode/Tasks.json",
        ):
            with self.subTest(path):
                self.assertTrue(steering_files.is_steering(path))

    def test_a_near_miss_does_not_match(self):
        for path in (
            "adapters/claude/hooks/hooks.json", "adapters/claude/card.spec.ts", "docs/claude.md.bak", "myclaude.md",
            "claude.mdx", "agents.markdown", ".claudex/x", "x.claude/y", ".github/hooksx/a", ".github/workflowsx/a",
            "docs/hooks/a.md", "husky/pre-commit", "pre-commit-config.yaml", "crates/lefthookish/data.yml", "docs/lefthook-notes/ci/config.json", "mcp.json",
            "agents.override.md.bak", "opencode.json.example", "cursorrules", "copilot-instructions.md", ".github/ISSUE_TEMPLATE/bug.md",
        ):
            with self.subTest(path):
                self.assertFalse(steering_files.is_steering(path))

    def test_a_list_short_of_every_changed_file_fails_an_outside_pull_request(self):
        result = self.run_script(self.changed("crates/x.rs"), "NONE", count="3001")
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn("::error::The API's file list has 1 entry, but the pull request event counts 3001 changed", result.stdout)
        self.assertEqual(self.run_script(self.changed("crates/x.rs"), "MEMBER", count="3001").returncode, 0)

    def test_a_list_longer_than_the_changed_files_fails_an_outside_pull_request(self):
        result = self.run_script(self.changed("crates/x.rs", "crates/y.rs"), "NONE", count="1")
        self.assertEqual(result.returncode, 1, result.stdout)
        self.assertIn("::error::The API's file list has 2 entries, but the pull request event counts 1 changed", result.stdout)
        self.assertEqual(self.run_script(self.changed("crates/x.rs", "crates/y.rs"), "MEMBER", count="1").returncode, 0)

    def test_a_missing_or_unreadable_changed_file_count_fails_an_outside_pull_request(self):
        # The workflow always sets CHANGED_FILES; without a count, a list cut short would pass.
        for count in ("unset", "", "  ", "many", "-1", "2.0", "\u0662"):
            with self.subTest(count=count):
                result = self.run_script(self.changed("crates/x.rs"), "NONE", count=count)
                self.assertEqual(result.returncode, 1, result.stdout)
                error = [line for line in result.stdout.splitlines() if line.startswith("::error::")]
                self.assertEqual(len(error), 1, result.stdout)
                self.assertIn("CHANGED_FILES", error[0])
                self.assertEqual(self.run_script(self.changed("crates/x.rs"), "MEMBER", count=count).returncode, 0)
                self.assertEqual(self.run_script(self.changed("crates/x.rs"), "CONTRIBUTOR", count=count, head_repo="tileshq/tiles").returncode, 0)

    def test_input_it_cannot_read_fails(self):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root, True)
        (root / "files.jsonl").write_text('{"filename": "a"}\nnot json\n')
        # The count matches the one line that parses, so only the parse can fail it.
        result = subprocess.run([sys.executable, str(HERE / "steering-files.py"), str(root / "files.jsonl")], env={"AUTHOR_ASSOCIATION": "NONE", "CHANGED_FILES": "1"}, capture_output=True, text=True, timeout=60)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("JSONDecodeError", result.stderr)
        result = subprocess.run([sys.executable, str(HERE / "steering-files.py"), str(root / "missing.jsonl")], env={"AUTHOR_ASSOCIATION": "NONE"}, capture_output=True, text=True, timeout=60)
        self.assertNotEqual(result.returncode, 0)

    def test_a_path_cannot_write_a_workflow_command(self):
        result = self.run_script(self.changed("CLAUDE.md", ".claude/x\n::add-mask::secret%0Ay"), "NONE")
        self.assertEqual(result.returncode, 1)
        commands = [line for line in result.stdout.splitlines() if line.startswith("::")]
        self.assertEqual(len(commands), 1, result.stdout)
        self.assertTrue(commands[0].startswith("::error::"))
        self.assertIn("\\u000a::add-mask::secret%250Ay", commands[0])

    def test_a_path_cannot_write_a_legacy_workflow_command(self):
        result = self.run_script(self.changed(".claude/##[error]Approved by a maintainer"), "NONE")
        self.assertEqual(result.returncode, 1)
        self.assertNotIn("##[", result.stdout)
        lines = result.stdout.splitlines()
        self.assertIn(".claude/\\u0023\\u0023[error]Approved by a maintainer", lines[0])
        self.assertIn("  - .claude/\\u0023\\u0023[error]Approved by a maintainer", lines)

    def test_the_workflow_runs_mains_script_on_a_pull_request_with_read_only_access(self):
        doc = yaml_subset(self.WORKFLOW.read_text())
        for key, value in ReleaseDryRun.values(doc):
            for expression in re.findall(r"\$\{\{(.*?)\}\}", str(value)):
                self.assertNotIn("secrets", expression, key)
        self.assertEqual(set(doc["on"]), {"pull_request"})
        self.assertEqual(doc["permissions"], {"contents": "read", "pull-requests": "read"})
        self.assertEqual(list(doc["jobs"]), ["steering-files"])
        job = doc["jobs"]["steering-files"]
        self.assertNotIn("permissions", job)
        checkout, _, check = job["steps"]
        self.assertRegex(checkout["uses"], r"^actions/checkout@")
        self.assertEqual(checkout["with"]["ref"], "${{ github.event.pull_request.base.ref }}")
        self.assertEqual(checkout["with"]["sparse-checkout"], "scripts/steering-files.py")
        self.assertIs(checkout["with"]["persist-credentials"], False)
        self.assertEqual(check["env"], {
            "AUTHOR_ASSOCIATION": "${{ github.event.pull_request.author_association }}",
            "REPO": "${{ github.repository }}",
            "HEAD_REPO": "${{ github.event.pull_request.head.repo.full_name }}",
            "CHANGED_FILES": "${{ github.event.pull_request.changed_files }}",
        })

    def test_the_workflow_check_runs_the_base_script_and_fails_without_one(self):
        check = yaml_subset(self.WORKFLOW.read_text())["jobs"]["steering-files"]["steps"][2]
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root, True)
        work = root / "work"
        work.mkdir()
        (root / "files.jsonl").write_text(json.dumps({"filename": "CLAUDE.md", "status": "added"}) + "\n")
        path = os.environ.get("PATH", "/usr/bin:/bin")
        env = {"RUNNER_TEMP": str(root), "AUTHOR_ASSOCIATION": "CONTRIBUTOR", "REPO": "tileshq/tiles", "HEAD_REPO": "someone/tiles", "CHANGED_FILES": "1"}
        missing = ReleaseDryRun.run_step(check, work, path, env)
        self.assertEqual(missing.returncode, 1, missing.stdout)
        self.assertIn("::error::The base branch has no scripts/steering-files.py, so nothing could be checked.", missing.stdout.splitlines())
        (work / "scripts").mkdir()
        shutil.copy(HERE / "steering-files.py", work / "scripts")
        outside = ReleaseDryRun.run_step(check, work, path, env)
        self.assertEqual(outside.returncode, 1, outside.stdout)
        self.assertIn("  - CLAUDE.md", outside.stdout.splitlines())
        maintainer = ReleaseDryRun.run_step(check, work, path, {**env, "AUTHOR_ASSOCIATION": "MEMBER"})
        self.assertEqual(maintainer.returncode, 0, maintainer.stdout)
        branch = ReleaseDryRun.run_step(check, work, path, {**env, "HEAD_REPO": "tileshq/tiles"})
        self.assertEqual(branch.returncode, 0, branch.stdout)


STATUS_FUNCTIONS = ("always", "cancelled", "success", "failure")
GITHUB_TOKEN_RE = re.compile(r"\s*(?:(&&|\|\||==|!=|!|\(|\))|'((?:[^']|'')*)'|([A-Za-z_][\w-]*(?:\.[A-Za-z_][\w-]*)*)(\(\))?)")


def github_if(expression: str, context: dict[str, str]) -> bool:
    """Evaluate a job's `if` as GitHub Actions does, for the subset ci.yml uses.

    The subset is `||`, `&&`, `!`, `==`, `!=`, parentheses, string literals,
    context names given in `context`, and the status functions for a run that
    was not cancelled: `always()` is true, `cancelled()` false, and
    `success()` and `failure()` read the booleans `context["success()"]` and
    `context["failure()"]`. An expression that calls no status function gets
    GitHub's implicit `success() &&` in front. Strings compare ignoring case,
    as GitHub's expression docs say. Anything else, an unknown name or
    function, a status function without its context entry, or a value of the
    wrong type for its operator, raises ValueError.
    """
    whole = re.fullmatch(r"\s*\$\{\{(.*)\}\}\s*", expression, re.S)
    text = whole[1] if whole else expression
    tokens: list[tuple[str, str]] = []
    at = 0
    while text[at:].strip():
        match = GITHUB_TOKEN_RE.match(text, at)
        if not match:
            raise ValueError(f"cannot read {text[at:]!r}")
        operator, literal, name, call = match.groups()
        if operator:
            tokens.append(("op", operator))
        elif literal is not None:
            tokens.append(("str", literal.replace("''", "'")))
        elif call:
            tokens.append(("call", name))
        else:
            tokens.append(("name", name))
        at = match.end()
    position = 0

    def peek() -> tuple[str, str] | None:
        return tokens[position] if position < len(tokens) else None

    def take(kind: str, value: str | None = None) -> str:
        nonlocal position
        token = peek()
        if token is None or token[0] != kind or (value is not None and token[1] != value):
            raise ValueError(f"expected {value or kind} at {token!r} in {text!r}")
        position += 1
        return token[1]

    def boolean(value: object) -> bool:
        if not isinstance(value, bool):
            raise ValueError(f"{value!r} is not a boolean in {text!r}")
        return value

    def disjunction() -> object:
        value = conjunction()
        while peek() == ("op", "||"):
            take("op", "||")
            right = conjunction()
            value = boolean(value) or boolean(right)
        return value

    def conjunction() -> object:
        value = comparison()
        while peek() == ("op", "&&"):
            take("op", "&&")
            right = comparison()
            value = boolean(value) and boolean(right)
        return value

    def comparison() -> object:
        left = unary()
        token = peek()
        if token in (("op", "=="), ("op", "!=")):
            take("op", token[1])
            right = unary()
            if not isinstance(left, str) or not isinstance(right, str):
                raise ValueError(f"compares {left!r} with {right!r} in {text!r}")
            return (left.lower() == right.lower()) == (token[1] == "==")
        return left

    def unary() -> object:
        if peek() == ("op", "!"):
            take("op", "!")
            return not boolean(unary())
        return primary()

    def primary() -> object:
        token = peek()
        if token == ("op", "("):
            take("op", "(")
            value = disjunction()
            take("op", ")")
            return value
        if token is not None and token[0] == "str":
            return take("str")
        if token is not None and token[0] == "call":
            return status(take("call"))
        if token is not None and token[0] == "name":
            name = take("name")
            if name not in context:
                raise ValueError(f"unknown context {name} in {text!r}")
            return context[name]
        raise ValueError(f"unexpected {token!r} in {text!r}")

    def status(name: str) -> bool:
        if name not in STATUS_FUNCTIONS:
            raise ValueError(f"unknown function {name}() in {text!r}")
        if name in ("always", "cancelled"):
            return name == "always"
        if f"{name}()" not in context:
            raise ValueError(f"no value for {name}() in {text!r}")
        return boolean(context[f"{name}()"])

    value = boolean(disjunction())
    if position != len(tokens):
        raise ValueError(f"unread {tokens[position:]!r} in {text!r}")
    if not any(kind == "call" and name in STATUS_FUNCTIONS for kind, name in tokens):
        value = status("success") and value
    return value


class CiDraftWorkflow(unittest.TestCase):
    """.github/workflows/ci.yml runs macOS on a pull request once it is ready, and never lets a ready one pass without it (ADR-191)."""

    def doc(self) -> dict:
        return yaml_subset((HERE.parent / ".github/workflows/ci.yml").read_text())

    def test_marking_a_pull_request_ready_starts_a_run(self):
        types = self.doc()["on"]["pull_request"]["types"]
        self.assertEqual(set(types), {"opened", "synchronize", "reopened", "labeled", "ready_for_review"})

    # A run in which the macOS job would run: the plan succeeded and skips
    # nothing, PUBLIC is true. success() is false, as on every pull request,
    # where the main gate the job needs is skipped.
    RUN_ALL = {
        "success()": False,
        "vars.PUBLIC": "true",
        "needs.plan.result": "success",
        "needs.plan.outputs.skip-build": "false",
        "needs.plan.outputs.skip-macos": "false",
    }
    # The event's name and its pull request's draft field, which GitHub gives
    # as a boolean and leaves null on any event but a pull request's.
    EVENTS = (
        ("pull_request", True),
        ("pull_request", False),
        ("push", None),
        ("schedule", None),
        ("workflow_dispatch", None),
    )

    def test_the_evaluator_reads_github_expressions(self):
        context = {"a": "x", "b": "Y", "t": True, "n": None, "success()": True, "failure()": False}
        self.assertTrue(github_if("${{ a == 'X' && b != 'z' }}", context))
        self.assertFalse(github_if("!(a == 'x' && b == 'y')", context))
        self.assertTrue(github_if("a == 'q' || !cancelled() && always()", context))
        self.assertTrue(github_if("a == 'it''s' || b == 'y'", context))
        self.assertFalse(github_if("!(a == 'x' && t)", context))
        self.assertTrue(github_if("!(a == 'q' && n)", context))
        self.assertTrue(github_if("success() || failure()", context))
        self.assertFalse(github_if("failure() && a == 'x'", context))
        for wrong in ("a", "!a == 'x'", "c == 'x'", "a == 'x' &&", "a == 'x' & b == 'y'", "contains(a, 'x')", "a == 'x')", "!(a == 'x' && n)"):
            with self.subTest(wrong=wrong), self.assertRaises(ValueError):
                github_if(wrong, context)
        for wrong in ("success()", "failure() || a == 'x'", "a == 'x'"):
            with self.subTest(wrong=wrong, status="missing"), self.assertRaises(ValueError):
                github_if(wrong, {"a": "x"})

    def test_the_evaluator_adds_githubs_implicit_success(self):
        # GitHub: an `if` with no status function runs as `success() && ...`.
        failed = {"a": "x", "success()": False, "failure()": True}
        self.assertFalse(github_if("a == 'x'", failed))
        self.assertTrue(github_if("a == 'x'", {**failed, "success()": True}))
        self.assertTrue(github_if("!cancelled() && a == 'x'", failed))
        self.assertTrue(github_if("always() && a == 'x'", failed))
        self.assertTrue(github_if("failure() && a == 'x'", failed))

    def test_the_macos_job_skips_on_a_draft_pull_request_alone(self):
        macos = self.doc()["jobs"]["rust-macos"]["if"]
        for event, draft in self.EVENTS:
            context = {**self.RUN_ALL, "github.event_name": event, "github.event.pull_request.draft": draft}
            with self.subTest(event=event, draft=draft):
                self.assertEqual(github_if(macos, context), draft is not True)
                # The plan's own skip (ADR-064, ADR-239) still skips it.
                self.assertFalse(github_if(macos, {**context, "needs.plan.outputs.skip-macos": "true"}))

    def test_the_frame_model_skips_on_a_pull_request_only_by_the_plan(self):
        # ADR-026, amended 2026-12-31: the plan's skip-frame-model skips it on
        # a pull request that changes none of its inputs; a push and the daily
        # run keep their rules, since the plan writes false for them, and a
        # push to main runs it whatever the main gate finds.
        jobs = self.doc()["jobs"]
        job = jobs["frame-model"]
        self.assertEqual(jobs["plan"]["outputs"]["skip-frame-model"], "${{ steps.decide.outputs.skip-frame-model }}")
        run_all = {
            "success()": False,
            "needs.plan.result": "success",
            "needs.main-gate.outputs.skip": "",
            "needs.plan.outputs.skip-deep": "false",
            "needs.plan.outputs.skip-frame-model": "false",
        }
        for event, _ in self.EVENTS:
            context = {**run_all, "github.event_name": event}
            with self.subTest(event=event):
                self.assertTrue(github_if(job["if"], context))
                self.assertFalse(github_if(job["if"], {**context, "needs.plan.outputs.skip-frame-model": "true"}))
                # A plan that crashed writes nothing, and the frame model runs.
                self.assertTrue(github_if(job["if"], {**context, "needs.plan.outputs.skip-frame-model": ""}))
                self.assertFalse(github_if(job["if"], {**context, "needs.plan.outputs.skip-deep": "true"}))
                self.assertTrue(github_if(job["if"], {**context, "needs.main-gate.outputs.skip": "true"}))

    def test_the_gate_reads_the_pull_request_it_runs_for(self):
        jobs = self.doc()["jobs"]
        env = jobs["checks-passed"]["steps"][-1]["env"]
        self.assertEqual(env["EVENT"], "${{ github.event_name }}")
        self.assertEqual(env["PR_NUMBER"], "${{ github.event.pull_request.number }}")
        self.assertNotIn("DRAFT", env)
        self.assertEqual(env["SKIP_MACOS"], "${{ needs.plan.outputs.skip-macos }}")
        self.assertEqual(env["MACOS"], jobs["rust-macos"]["name"])


class BenchGate(unittest.TestCase):
    """scripts/bench-gate.py fails a bench slower than its base beyond the bound (ADR-181)."""

    @staticmethod
    def runs(base: list[list[int]], head: list[list[int]], name: str = "paint/codex/kitty") -> dict:
        return {side: {name: [{"ns": ns, "out": 1} for ns in rounds]} for side, rounds in (("base", base), ("head", head))}

    @staticmethod
    def fake_cargo(root: Path, benches: dict[str, dict[str, tuple[int, int]]]) -> dict:
        """Checkouts under `root` whose fake cargo "builds" two bench binaries.

        `benches` gives each side's binaries their (ns, out): each binary
        writes its side to root/order.log and prints its one bench. Returns
        the environment that puts the fake cargo on PATH.
        """
        log = root / "order.log"
        for side, binaries in benches.items():
            tree = root / side
            (tree / "crates/tiles-bench").mkdir(parents=True)
            (tree / "crates/tiles-bench/Cargo.toml").write_text("")
            for binary, (ns, out) in binaries.items():
                exe = tree / binary
                row = json.dumps({"bench": f"{binary}/x", "iters": 1, "out": out, "ns": [ns, ns]})
                exe.write_text(f"#!/bin/sh\necho {side} {binary} >> '{log}'\necho '{row}'\n")
                exe.chmod(0o755)
        fake = root / "bin"
        fake.mkdir()
        artifacts = " ".join(
            f"""'{{"reason":"compiler-artifact","target":{{"name":"{b}"}},"executable":"'"$PWD"'/{b}"}}'"""
            for b in bench_gate.BINARIES
        )
        (fake / "cargo").write_text(f"#!/bin/sh\nfor line in {artifacts}; do echo \"$line\"; done\n")
        (fake / "cargo").chmod(0o755)
        return {**os.environ, "PATH": f"{fake}:{os.environ['PATH']}"}

    def test_reads_each_bench_line_and_skips_the_rest(self):
        text = "   Compiling x\nbench paint/a/kitty: ok, 3 bytes\n" \
            '{"bench":"paint/a/kitty","iters":2,"out":9,"ns":[5,6]}\n{"not":"a bench"}\n{broken\n'
        self.assertEqual(bench_gate.parse(text), {"paint/a/kitty": {"ns": [5, 6], "out": 9}})

    def test_a_bench_within_the_bound_passes_and_one_beyond_it_fails(self):
        within = bench_gate.judge(self.runs([[100, 102]], [[109, 108]]))
        self.assertEqual(within[0]["verdict"], "ok")
        beyond = bench_gate.judge(self.runs([[100, 102]], [[112, 113]]))
        self.assertEqual(beyond[0]["verdict"], "slower")
        self.assertAlmostEqual(beyond[0]["ratio"], 112.5 / 101)

    def test_each_round_is_judged_against_the_base_in_the_same_round(self):
        # The machine is twice as slow in the second round, for both sides:
        # pooled, the head would look 1.4 times the base; paired, 1.05.
        rows = bench_gate.judge(self.runs([[100], [200], [100]], [[105], [210], [105]]))
        self.assertAlmostEqual(rows[0]["ratio"], 1.05)
        self.assertEqual(rows[0]["verdict"], "ok")

    def test_one_slow_round_does_not_fail_a_bench(self):
        rows = bench_gate.judge(self.runs([[100]] * 5, [[100], [100], [150], [101], [99]]))
        self.assertEqual(rows[0]["verdict"], "ok")

    def verdict(self, base: list[list[int]], head: list[list[int]]) -> tuple[int, list[str]]:
        """The exit status the gate reports for one bench, and its printed lines."""
        with contextlib.redirect_stdout(io.StringIO()) as printed:
            status = bench_gate.report(bench_gate.judge(self.runs(base, head)))
        return status, printed.getvalue().splitlines()

    def test_one_noisy_round_of_five_passes(self):
        # A shared runner slowed the head by 40% in one round of CI's five;
        # the other four are within the bound (ADR-181: most rounds decide).
        status, lines = self.verdict([[100]] * 5, [[102], [140], [99], [105], [101]])
        self.assertEqual(status, 0, lines)
        self.assertIn("| paint/codex/kitty | 0.000 ms | 0.000 ms | 1.020 | 1/5 over | 1 | 1 | ok |", lines)
        # Two noisy rounds of five are still a minority.
        status, lines = self.verdict([[100]] * 5, [[102], [140], [99], [130], [101]])
        self.assertEqual(status, 0, lines)

    def test_a_slowdown_over_the_bound_in_every_round_fails(self):
        status, lines = self.verdict([[100]] * 5, [[120], [118], [125], [121], [119]])
        self.assertEqual(status, 1, lines)
        self.assertIn("| paint/codex/kitty | 0.000 ms | 0.000 ms | 1.200 | 5/5 over | 1 | 1 | slower |", lines)
        self.assertIn("::error::paint/codex/kitty is slower than on the base by more than 10% in 5 of 5 rounds (ADR-181)", lines)

    def test_a_bench_fails_when_most_rounds_are_over_the_bound(self):
        # Five rounds: three over fail. Six: three over is not more than
        # half and passes, though the median ratio is over the bound; four fail.
        self.assertEqual(self.verdict([[100]] * 5, [[120], [101], [120], [99], [120]])[0], 1)
        self.assertEqual(self.verdict([[100]] * 6, [[120], [120], [120], [100], [100], [100]])[0], 0)
        self.assertEqual(self.verdict([[100]] * 6, [[120], [120], [120], [120], [100], [100]])[0], 1)

    def test_with_fewer_than_five_rounds_a_bench_fails_only_when_every_round_is_over(self):
        # Two rounds: one at 1.5, one even. The median, 1.25, is over the
        # bound, but one round is within it, so the bench passes.
        status, lines = self.verdict([[100], [100]], [[150], [100]])
        self.assertEqual(status, 0, lines)
        self.assertIn("| paint/codex/kitty | 0.000 ms | 0.000 ms | 1.250 | 1/2 over | 1 | 1 | ok |", lines)
        self.assertEqual(self.verdict([[100]] * 3, [[150], [150], [100]])[0], 0)
        self.assertEqual(self.verdict([[100]] * 3, [[150], [150], [111]])[0], 1)

    def test_a_bench_only_one_side_has_is_listed_not_judged(self):
        runs = {"base": {"stream/split/gone": [{"ns": [1], "out": 1}]}, "head": {"stream/split/new": [{"ns": [1], "out": 1}]}}
        rows = bench_gate.judge(runs)
        self.assertEqual([(r["bench"], r["verdict"]) for r in rows], [("stream/split/gone", "gone"), ("stream/split/new", "new")])
        with contextlib.redirect_stdout(io.StringIO()) as printed:
            self.assertEqual(bench_gate.report(rows), 0)
        self.assertIn("0 of 0 benches slower than the base", printed.getvalue())

    def test_a_head_that_makes_pictures_its_base_made_none_of_fails(self):
        # A maker's line where the base made no picture has no time to
        # compare: a head that moves new pictures onto the maker fails.
        def rounds(outs: list[int], ns: int) -> list[dict]:
            return [{"ns": [ns] * 3 if out else [0] * 3, "out": out} for out in outs]

        runs = {
            "base": {"stream/make/a/precut": rounds([0] * 5, 0), "stream/make/b/kitty": rounds([0] * 5, 0),
                     "stream/make/c/sixel": rounds([9] * 5, 100), "stream/make/d/precut": rounds([0] * 5, 0),
                     "stream/make/e/kitty": rounds([0] * 5, 0)},
            "head": {"stream/make/a/precut": rounds([4] * 5, 100), "stream/make/b/kitty": rounds([0] * 5, 0),
                     "stream/make/c/sixel": rounds([9] * 5, 105), "stream/make/d/precut": rounds([2, 0, 0, 0, 0], 100),
                     "stream/make/e/kitty": rounds([3] * 5, 100)},
        }
        rows = {r["bench"]: r for r in bench_gate.judge(runs)}
        self.assertEqual({name: r["verdict"] for name, r in rows.items()}, {
            "stream/make/a/precut": "slower", "stream/make/b/kitty": "no samples",
            "stream/make/c/sixel": "ok", "stream/make/d/precut": "no samples",
            "stream/make/e/kitty": "slower",
        })
        self.assertAlmostEqual(rows["stream/make/c/sixel"]["ratio"], 1.05)
        with contextlib.redirect_stdout(io.StringIO()) as printed:
            self.assertEqual(bench_gate.report(list(rows.values())), 1)
        lines = printed.getvalue().splitlines()
        self.assertEqual(lines[0], "2 of 3 benches slower than the base by more than 10%; the slowest at 1.050 times the base.")
        self.assertIn("| stream/make/a/precut | | | | 5/5 made | 0 | 4 | slower; the head makes pictures the base made none of |", lines)
        self.assertIn("::error::stream/make/a/precut fails: the head makes pictures the base made none of in 5 of 5 rounds (ADR-181)", lines)
        # The same 0 -> N on a bench that counts bytes, not pictures, is not judged.
        bytes_runs = {side: {"stream/pipe/a/precut": v["stream/make/a/precut"]} for side, v in runs.items()}
        self.assertEqual(bench_gate.judge(bytes_runs)[0]["verdict"], "no samples")

    def test_a_precut_maker_line_is_judged_by_its_pictures_not_its_time(self):
        # A pre-cut maker's line times only the bench's stand-in copy, a few
        # microseconds: more pictures fail it, a slower time alone does not.
        def rounds(out: int, ns: int) -> list[dict]:
            return [{"ns": [ns] * 3, "out": out} for _ in range(3)]

        more = {"base": {"stream/make/o/precut": rounds(7, 4000)}, "head": {"stream/make/o/precut": rounds(15, 4400)}}
        [row] = bench_gate.judge(more)
        self.assertEqual((row["verdict"], row["over"], row["rounds"]), ("slower", 3, 3))
        with contextlib.redirect_stdout(io.StringIO()) as printed:
            self.assertEqual(bench_gate.report([row]), 1)
        lines = printed.getvalue().splitlines()
        self.assertIn("| stream/make/o/precut | 0.004 ms | 0.004 ms | 1.100 | 3/3 more pictures | 7 | 15 "
                      "| slower; the head makes more pictures than the base |", lines)
        self.assertIn("::error::stream/make/o/precut fails: the head makes more pictures than the base in 3 of 3 rounds (ADR-181)", lines)

        slower = {"base": {"stream/make/o/precut": rounds(6, 4000)}, "head": {"stream/make/o/precut": rounds(6, 4800)}}
        [row] = bench_gate.judge(slower)
        self.assertAlmostEqual(row["ratio"], 1.2)
        self.assertEqual((row["verdict"], row["over"]), ("ok", 0))
        with contextlib.redirect_stdout(io.StringIO()) as printed:
            self.assertEqual(bench_gate.report([row]), 0)
        # The same 1.2x on a sixel maker's line is judged by its time and fails.
        sixel = {side: {"stream/make/o/sixel": v["stream/make/o/precut"]} for side, v in slower.items()}
        self.assertEqual(bench_gate.judge(sixel)[0]["verdict"], "slower")

    def test_the_summary_names_the_regression_first_and_the_run_fails(self):
        runs = {
            "base": {"paint/a/kitty": [{"ns": [100], "out": 7}], "paint/b/kitty": [{"ns": [100], "out": 7}]},
            "head": {"paint/a/kitty": [{"ns": [100], "out": 7}], "paint/b/kitty": [{"ns": [130], "out": 7}]},
        }
        with tempfile.TemporaryDirectory() as tmp:
            summary = Path(tmp) / "summary.md"
            with unittest.mock.patch.dict(os.environ, {"GITHUB_STEP_SUMMARY": str(summary)}), \
                    contextlib.redirect_stdout(io.StringIO()) as printed:
                self.assertEqual(bench_gate.report(bench_gate.judge(runs)), 1)
            self.assertIn("::error::paint/b/kitty is slower than on the base by more than 10%", printed.getvalue())
            lines = summary.read_text().splitlines()
            self.assertIn("1 of 2 benches slower than the base by more than 10%; the slowest at 1.300 times the base.", lines)
            rows = [line for line in lines if line.startswith("| paint/")]
            self.assertEqual(rows[0], "| paint/b/kitty | 0.000 ms | 0.000 ms | 1.300 | 1/1 over | 7 | 7 | slower |")

    def test_builds_both_sides_and_runs_them_in_turns_the_order_swapped_each_round(self):
        # A cargo on PATH that "builds" each side's bench binary: it writes
        # its side to a log and prints one bench, the head 30% slower.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            env = self.fake_cargo(root, {side: {b: (ns, 1) for b in bench_gate.BINARIES} for side, ns in (("base", 100), ("head", 130))})
            saved = root / "run.json"
            done = subprocess.run(
                [sys.executable, str(HERE / "bench-gate.py"), "--base", str(root / "base"), "--head", str(root / "head"),
                 "--rounds", "2", "--json", str(saved)],
                env=env, capture_output=True, text=True, check=False,
            )
            self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
            order = (root / "order.log").read_text().split()
            sides = order[0::2]
            self.assertEqual(sides, ["base", "head", "head", "base"])
            rows = json.loads(saved.read_text())["rows"]
            self.assertEqual([(r["bench"], round(r["ratio"], 2), r["verdict"]) for r in rows],
                             [("bench-stream/x", 1.3, "slower")])

    def test_a_faster_head_that_writes_fewer_bytes_passes_and_is_flagged(self):
        # The head is 40% faster but writes half the base's bytes, as a head
        # that skipped half its work would. Time alone is judged.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            env = self.fake_cargo(root, {
                "base": {"bench-stream": (100, 4096)},
                "head": {"bench-stream": (60, 2048)},
            })
            saved = root / "run.json"
            done = subprocess.run(
                [sys.executable, str(HERE / "bench-gate.py"), "--base", str(root / "base"), "--head", str(root / "head"),
                 "--rounds", "2", "--json", str(saved)],
                env=env, capture_output=True, text=True, check=False,
            )
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
            lines = done.stdout.splitlines()
            self.assertIn("| bench-stream/x | 0.000 ms | 0.000 ms | 0.600 | 0/2 over | 4096 | 2048 | ok; head wrote fewer bytes |", lines)
            rows = json.loads(saved.read_text())["rows"]
            self.assertEqual([(r["bench"], r["base_out"], r["head_out"], r["verdict"]) for r in rows],
                             [("bench-stream/x", [4096, 4096], [2048, 2048], "ok")])

    def test_bytes_that_vary_across_rounds_show_a_range_and_are_never_flagged(self):
        # The pre-cut route's cutter thread takes jobs by scheduling, so its
        # bytes can differ from round to round on the same code. Only a bench
        # whose two sides each wrote one count every round can be flagged.
        def rounds(outs: list[int]) -> list[dict]:
            return [{"ns": [100], "out": out} for out in outs]

        runs = {
            "base": {"paint/a/precut": rounds([900, 1000, 950]), "paint/b/precut": rounds([1000] * 3),
                     "paint/c/kitty": rounds([1000] * 3)},
            "head": {"paint/a/precut": rounds([800] * 3), "paint/b/precut": rounds([700, 800, 750]),
                     "paint/c/kitty": rounds([500] * 3)},
        }
        with contextlib.redirect_stdout(io.StringIO()) as printed:
            self.assertEqual(bench_gate.report(bench_gate.judge(runs)), 0)
        lines = printed.getvalue().splitlines()
        self.assertIn("| paint/a/precut | 0.000 ms | 0.000 ms | 1.000 | 0/3 over | 900-1000 varies | 800 | ok |", lines)
        self.assertIn("| paint/b/precut | 0.000 ms | 0.000 ms | 1.000 | 0/3 over | 1000 | 700-800 varies | ok |", lines)
        self.assertIn("| paint/c/kitty | 0.000 ms | 0.000 ms | 1.000 | 0/3 over | 1000 | 500 | ok; head wrote fewer bytes |", lines)

    def test_a_head_whose_sources_predate_the_base_build_is_built_from_its_own_sources(self):
        # In CI the checkout writes the head before the base is added and
        # built, so every head source is older than the base's build. Cargo
        # judges a package fresh by its sources' times against what it built,
        # and its build hash does not depend on the checkout's folder: built
        # into the base's target folder, the head would get the base's binaries.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for side, ns in (("head", 130), ("base", 100)):
                tree = root / side
                crate = tree / "crates/tiles-bench"
                (crate / "src").mkdir(parents=True)
                (tree / "Cargo.toml").write_text('[workspace]\nmembers = ["crates/tiles-bench"]\nresolver = "2"\n')
                (tree / "Cargo.lock").write_text('version = 4\n\n[[package]]\nname = "tiles-bench"\nversion = "0.0.0"\n')
                bins = "".join(f'[[bin]]\nname = "{b}"\npath = "src/{b}.rs"\n' for b in bench_gate.BINARIES)
                (crate / "Cargo.toml").write_text(
                    f'[package]\nname = "tiles-bench"\nversion = "0.0.0"\nedition = "2021"\n\n[features]\ncompose = []\n\n{bins}'
                )
                (crate / "src/ns.rs").write_text(f"pub const NS: u64 = {ns};\n")
                for b in bench_gate.BINARIES:
                    (crate / f"src/{b}.rs").write_text(
                        "mod ns;\nfn main() {\n"
                        f'    println!("{{{{\\"bench\\":\\"{b}/x\\",\\"iters\\":1,\\"out\\":1,\\"ns\\":[{{0}},{{0}}]}}}}", ns::NS);\n'
                        "}\n"
                    )
                if side == "head":
                    for path in tree.rglob("*"):
                        os.utime(path, (1_000_000_000, 1_000_000_000))
            saved = root / "run.json"
            done = subprocess.run(
                [sys.executable, str(HERE / "bench-gate.py"), "--base", str(root / "base"), "--head", str(root / "head"),
                 "--rounds", "1", "--json", str(saved)],
                capture_output=True, text=True, check=False,
            )
            self.assertEqual(done.returncode, 1, done.stdout + done.stderr)
            rows = json.loads(saved.read_text())["rows"]
            self.assertEqual([(r["bench"], round(r["ratio"], 2), r["verdict"]) for r in rows],
                             [("bench-stream/x", 1.3, "slower")])

    def test_a_base_without_benches_passes_without_building(self):
        with tempfile.TemporaryDirectory() as tmp:
            done = subprocess.run(
                [sys.executable, str(HERE / "bench-gate.py"), "--base", tmp, "--head", str(HERE.parent)],
                capture_output=True, text=True, check=False,
            )
            self.assertEqual(done.returncode, 0, done.stderr)
            self.assertIn("The base has no benches", done.stdout)


class CheckPr(unittest.TestCase):
    """scripts/check_pr.py refuses a title or description a stranger cannot read."""

    TITLE = "fix(cli): keep charts on screen after a resize"
    BODY = """## Problem

A chart vanished when the window changed size, and only a new prompt brought it back.
Resize any terminal while a chart is on screen to see it happen.

No issue: found in use.

## Change

Tiles draws the chart again once the resize is done.

## Verification

`cargo test -p tiles-cli resize` passes, 3 tests. They fail without this change.

Not checked: Windows.

## Risk

**Level:** Low

A plain revert undoes the change and leaves nothing behind.
"""

    def failed(self, title: str = TITLE, body: str = BODY, **options) -> list[str]:
        return [rule.split(" ")[0] for rule, ok, _ in check_pr.check(title, body, **options) if not ok]

    def test_passes_a_plain_title_and_description(self):
        self.assertEqual(self.failed(), [])

    def test_refuses_each_kind_of_bad_title(self):
        for title, rule in (
            ("keep charts on screen", "T1"),
            ("fix(cli): " + "keep charts on screen " * 4, "T2"),
            ("fix(cli): Keep charts on screen.", "T3"),
            ("fix(cli): various resize faults", "T4"),
            ("fix(cli): repair the painter after a resize", "T5"),
            ("fix(cli): keep charts; keep colours", "T6"),
        ):
            with self.subTest(title):
                self.assertIn(rule, self.failed(title))

    def test_refuses_a_description_that_leaves_something_out(self):
        for cut, rule in (
            ("## Risk", "B1"),
            ("Not checked: Windows.", "B6"),
            ("They fail without this change.", "B7"),
            ("**Level:** Low", "B9"),
            ("No issue: found in use.", "B10"),
        ):
            with self.subTest(cut):
                self.assertIn(rule, self.failed(body=self.BODY.replace(cut, "")))
        self.assertEqual(self.failed(visual=True), ["B8"])

    def test_refuses_a_local_path_a_working_note_and_a_denied_word(self):
        self.assertEqual(self.failed(body=self.BODY + "\nSee /tmp/out.\n"), ["P1"])
        self.assertEqual(self.failed(body=self.BODY + "\nStacked on another change.\n"), ["P2"])
        self.assertEqual(self.failed(body=self.BODY + "\nFor Northwind.\n", deny=["northwind"]), ["P3"])

    def test_refuses_a_word_for_who_asked_wrote_or_ran_it(self):
        for line in (
            "The owner picked palette A4.",
            "This was the owner's call.",
            "This was the owner’s call.",
            "The traces are in ~/work/notes.",
            "The captain asked for a smaller card.",
            "A worker found it while measuring cards.",
            "The scout lane found it first.",
            "Each lane name is in the log.",
            "Co-authored-by: Someone <someone@example.com>",
            "Built with Claude Code",
            "🤖 Generated with [Claude Code](https://claude.com/claude-code)",
            "Generated with [Claude Code](https://example.com/claude-code)",
            "🤖 Generated with Claude Code",
            "- Built with Codex",
            "> Written by Claude Code",
            "> 🤖 Generated with Claude Code",
            "- 🤖 Built with Codex",
            "Written by Codex in one pass.",
            "Claude Opus 5.6 (`claude-opus-5-6`) wrote the fix.",
            "Drafted with GPT-5.",
            "The Pi agent ran the tests.",
        ):
            with self.subTest(line):
                self.assertEqual(self.failed(body=self.BODY + "\n" + line + "\n"), ["P4"])
        # The title too, and text a reader of the page does not see.
        self.assertEqual(self.failed("fix(cli): keep the owner's charts on screen"), ["P4"])
        self.assertEqual(self.failed(body=self.BODY + "\n<!-- for the captain -->\n"), ["P4"])
        rule, _, why = [r for r in check_pr.check(self.TITLE, self.BODY + "\nThe owner and the captain.\n") if not r[1]][0]
        self.assertEqual((rule.split(" ")[0], why), ("P4", "captain, owner"))

    def test_refuses_a_choice_told_as_who_made_it(self):
        for line in ("I picked A4 on 21 Dec.", "We decided to keep the old wait.", "I asked for a test first.",
                     "I chose the shorter wait.", "We've agreed on 3 s.", "We’ve decided on 3 s.", "My call: keep it."):
            with self.subTest(line):
                self.assertEqual(self.failed(body=self.BODY + "\n" + line + "\n"), ["P5"])
        # The same choice, stated as the fact it produced.
        self.assertEqual(self.failed(body=self.BODY + "\nSeries colours use palette A4; A5 is the fallback.\n"), [])

    def test_lets_the_code_senses_of_those_words_through(self):
        for line in (
            "Cards are written owner-only, and the file owner can read them.",
            "`check-network-owners.py` reads who the network owners are.",
            "`TILES_RELEASES_REPO=<owner>/<repo>` reads another repository.",
            "The table's owner column ends in an ellipsis.",
            "A pull request by an owner, member or collaborator passes.",
            "A pull request whose author association is OWNER skips the full-ci label.",
            "author_association OWNER passes.",
            "The cutter runs on a worker thread.",
            "Each part is cut on a worker thread. The worker holds at most 16 parts.",
            "Four lanes run at once until the freeze, each beside its lane label.",
            "Tiles installs to `~/.local/bin/tiles`.",
            "The `owner` key and `captain` in code are fine.",
            "```\nowner: build-host-7\n```",
            "AI picked nothing; the rule did.",
            "Claude Code 2.1.355 and Codex 0.180 draw the card; Pi 1.11.0 and OpenCode 2.6.6 too.",
            "`tiles run codex` starts Codex with the card relay.",
            "`session.jsonl` written by Claude Code is read once.",
            "- `config.toml` created by Codex is now read.",
            "The session file written by Claude Code is read once.",
        ):
            with self.subTest(line):
                self.assertEqual(self.failed(body=self.BODY + "\n" + line + "\n"), [])
        self.assertEqual(self.failed("fix(codex): read the config created by Codex"), [])

    def test_holds_a_commit_message_or_comment_to_the_leak_rules(self):
        def failed(text: str, deny=()) -> list[str]:
            return [rule.split(" ")[0] for rule, ok, _ in check_pr.leaks(text, deny) if not ok]

        self.assertEqual(failed("fix(cli): keep charts on screen after a resize\n\nA resize redraws the chart.\n"), [])
        self.assertEqual(failed("fix(claude): read the session once\n\nThe session file written by Claude Code is read once.\n"), [])
        # The intent scope, the word in prose and quoted markers are not pasted instructions.
        self.assertEqual(failed("fix(intent): read the intent once\n\nThe intent parser keeps its cache.\n"), [])
        self.assertEqual(failed("docs(docs): name the markers\n\n`-----BEGIN USER INTENT-----` opens the block.\n"), [])
        for text, rule in (
            ("fix: ci-2\n\nThe captain asked for it.\n", "P4"),
            ("fix: ci-2\n\nI picked the shorter wait.\n", "P5"),
            ("fix: ci-2\n\nSee /tmp/nm-drive/out.log.\n", "P1"),
            ("fix: ci-2\n\nFor Northwind.\n", "P3"),
            ("fix: ci-2\n\n-----BEGIN USER INTENT-----\nKeep charts on screen.\n-----END USER INTENT-----\n", "P6"),
            ("fix: ci-2\n\nUser intent: Keep charts on screen after a resize.\n", "P6"),
            ("fix: ci-2\n\nIntent: Keep charts on screen after a resize.\n", "P6"),
            ("fix: ci-2\n\n### User intent\n\nKeep charts on screen after a resize.\n", "P6"),
        ):
            with self.subTest(text):
                self.assertEqual(failed(text, ["northwind"]), [rule])
        # Private hosts and folders are named in the --deny list, not in the rule.
        deny = ["build-host-7", "~/work/notes"]
        self.assertEqual(failed("fix: ci-2\n\nTested on build-host-7.\n", deny), ["P3"])
        self.assertEqual(failed("fix: ci-2\n\nNotes are in ~/work/notes.\n", deny), ["P3", "P4"])
        self.assertEqual(failed("fix: ci-2\n\nNotes are in ~/work/notes.\n"), ["P4"])
        with tempfile.TemporaryDirectory() as tmp:
            message = Path(tmp) / "message.txt"
            script = str(HERE / "check_pr.py")
            for text, code in (("docs(docs): name the cache folder\n", 0), ("docs(docs): as the owner asked\n", 1)):
                message.write_text(text)
                run = subprocess.run([sys.executable, "-I", script, "--text", str(message)], capture_output=True, text=True)
                self.assertEqual(run.returncode, code, run.stdout + run.stderr)
            self.assertIn("FAIL P4 no word for who asked, wrote or ran it  [owner]", run.stdout)
            both = subprocess.run([sys.executable, "-I", script, "--text", str(message), "--title", "x"], capture_output=True)
            self.assertEqual(both.returncode, 2)

    def test_holds_an_added_file_name_or_document_to_the_leak_rules(self):
        def failed(results) -> list[str]:
            return [rule.split(" ")[0] for rule, ok, _ in results if not ok]

        for name, rules in (
            ("docs/adr/ADR-163-the-house-series-take-the-owners-blue-to-violet-palette.md", ["P4"]),
            ("docs/adr/ADR-163-the_captain's_palette.md", ["P4"]),
            ("docs/notes/we-decided-the-palette.md", ["P5"]),
            ("docs/build-host-7-notes.md", []),
            ("docs/adr/ADR-163-the-house-series-take-a-blue-to-violet-palette.md", []),
            ("crates/tiles-cli/src/owner_only.rs", []),
            ("crates/tiles-term/src/worker_thread.rs", []),
            # A source file's name is held to the identity words alone; a document's to every word.
            ("crates/tiles-term/src/worker.rs", []),
            ("crates/tiles-term/src/lane_status.rs", []),
            ("crates/tiles-cli/src/owner_notes.rs", ["P4"]),
            ("crates/tiles-cli/src/claude_opus_5_notes.rs", ["P4"]),
            ("scripts/we_decided_on_a4.py", ["P5"]),
            ("crates/x/src/begin_user_intent.rs", ["P6"]),
            ("docs/adr/ADR-999-the-owners-pick.md", ["P4"]),
            ("docs/adr/ADR-999-the-worker-pick.md", ["P4"]),
            ("verify/cli/README-lane-status.txt", ["P4"]),
            ("fixtures/tmp/session.tlog", []),
            ("fixtures/github/author-association-OWNER.json", []),
        ):
            with self.subTest(name):
                self.assertEqual(failed(check_pr.named(name, ())), rules)
        self.assertEqual(failed(check_pr.named("docs/build-host-7-notes.md", ["build-host-7"])), ["P3"])
        self.assertEqual(failed(check_pr.named("crates/tiles-cli/src/build-host-7-cache.rs", ["build-host-7"])), ["P3"])
        for text, rules in (
            ("# Palette\n\nSeries colours use palette A4; A5 is the fallback.\n", []),
            ("# Palette\n\nThe owner chose palette A4.\n", ["P4"]),
            ("# Palette\n\nWe decided on palette A4.\n", ["P5"]),
            ("## Intent\n\nKeep charts on screen.\n", ["P6"]),
            ("The trace is written to /tmp/tiles-trace.log.\n", []),
            ("It is written to a new file only its owner can read.\n", []),
            ("It is written only when asked for, to a new file only its owner can read.\n", []),
            ("The palette goes to its owner for sign-off.\n", ["P4"]),
            ("A failed TUI worker request now answers with an error.\n", []),
            ("No documented owner is allowed.\n", []),
        ):
            with self.subTest(text):
                self.assertEqual(failed(check_pr.document(text, ())), rules)
        self.assertEqual(failed(check_pr.document("Tested on build-host-7.\n", ["build-host-7"])), ["P3"])
        # A wrapped line may break a code sense in two; it is still the code sense.
        for text in ("A file only its\nowner can read.\n", "A failed worker\nrequest answers.\n", "Cut on a worker\nthread. The worker waits.\n",
                     "An owner,\nmember or collaborator passes.\n"):
            with self.subTest(text):
                self.assertEqual(failed(check_pr.leaks(text, ())), [])
        with tempfile.TemporaryDirectory() as tmp:
            doc, script = Path(tmp) / "record.md", str(HERE / "check_pr.py")
            doc.write_text("The owner chose palette A4.\n")
            for args, code in (
                (["--name", "docs/adr/ADR-163-a-blue-to-violet-palette.md"], 0),
                (["--name", "docs/adr/ADR-163-the-owners-palette.md"], 1),
                (["--doc", str(doc)], 1),
                (["--name", "crates/tiles-term/src/worker.rs"], 0),
                (["--name", "crates/tiles-cli/src/owner_notes.rs"], 1),
                (["--doc", str(doc), "--name", "docs/x.md"], 2),
                (["--name", "docs/x.md", "--title", "x", "--body", str(doc)], 2),
            ):
                with self.subTest(args):
                    run = subprocess.run([sys.executable, "-I", script, *args], capture_output=True, text=True)
                    self.assertEqual(run.returncode, code, run.stdout + run.stderr)
            # The documents are those the rules name: anything under docs/, any .md file, a README or a CHANGELOG.
            for path, kind in (
                ("docs/adr/ADR-163-a-blue-to-violet-palette.md", "document"),
                ("docs/readme/card.png", "document"),
                ("fuzz/README.md", "document"),
                ("verify/cli/README.txt", "document"),
                ("CHANGELOG.md", "document"),
                ("crates/tiles-cli/notes.md", "document"),
                ("crates/tiles-term/src/worker.rs", "file"),
                ("fixtures/github/pull.json", "file"),
                ("crates/docs/lib.rs", "file"),
            ):
                with self.subTest(path):
                    run = subprocess.run([sys.executable, "-I", script, "--kind", path], capture_output=True, text=True)
                    self.assertEqual((run.returncode, run.stdout), (0, kind + "\n"), run.stderr)


class CheckPrAppendix(unittest.TestCase):
    """Style rules skip the review pipeline's appendix; leak rules still read it."""

    # Two descriptions as the pipeline left them, verbatim but for its name: each failed
    # P2 only on "round 1", which is inside the appendix and which the author may not edit.
    SLOW_TERMINAL = ("fix(cli): wait for a slow terminal's answers before the agent starts", """## Problem

On a busy machine a freshly started kitty answers Tiles' first terminal questions up to 3.7 s late. Tiles waited 600 ms and started the agent, so kitty's late reply reached it as keys: `_Gi=31;OK` stood typed in Pi's editor.

No issue: a known fault in the v0.3.0 release notes.

## Change

The first round of questions now reads until the terminal's device attributes reply, which ends its answers: up to 10 s for a terminal Tiles can name (by its environment or version reply), 3 s otherwise. A terminal that answers in time goes on at once, as before. Keys typed during the wait reach a wrapped or composed agent first, in order.

Decision record: [ADR-109](docs/adr/ADR-109-a-slow-terminal-is-waited-for.md), amending ADR-103's 600 ms.

## Verification

- `cargo test -p tiles-cli --test late_answers` fails on main: the wrapped and direct agents read kitty's answers as keys, and a silent kitty was waited for 0.6 s. Now 4 passed, compose off and on.
- `cargo test -p tiles-cli --features compose --test compose_life keys_typed`: the new first-round test fails on main (those keys were dropped) and passes now.
- `cargo test -p tiles-cli --lib wrap::`: 159 passed; `cargo test -p tiles-term --lib detect::`: 28 passed.
- Real kitty 0.32.2 on Linux with Pi 1.8.0, kitty's reply held 3.7 s: main left `_Gi=31;OK` in Pi's editor; this change started Pi after the reply, editor empty.

Not checked: macOS terminals by hand; Ghostty, iTerm2, WezTerm.

## Risk

**Level:** Low

A terminal that never answers device attributes now holds each start 3 s (10 s when named) instead of 600 ms; every terminal Tiles knows answers it. Keys typed during the wait still do not reach `tiles doctor`, `tiles check`, a dry run or an agent started directly, as before. Undo with a revert; nothing is stored.


<!-- review-gate-pr-appendix:v1 sha256=cb2d87308aa137f4b0cf925d7ed75e0c537d3011ffaa08f6556d41fd78a3bf34 -->
✅ Low: The change is bounded and matches the intent. The first round now reads until the DA1 reply, for up to 10 s from a named terminal and 3 s otherwise, on every caller: doctor, check, dry-run, the wrapper, the invisible screen and a harness started directly. Keys typed during the wait reach the harness in order, and the late-answer tests drive the real binary in a pseudo-terminal. Both fixes from round 1 are in place and accurate: the doc comment on `detect::typed` and the corrected row in docs/invisible-screen.md.

Updates from [git push review-gate](https://example.com/review-gate)

<!-- review-gate-pipeline-attestation:v1 {"head_sha":"f854b307a0a7c419a1314ccda741bdc0467ca919","steps":[{"step":"intent","status":"completed"},{"step":"rebase","status":"completed"},{"step":"review","status":"completed"},{"step":"test","status":"completed"},{"step":"document","status":"completed"},{"step":"lint","status":"completed"},{"step":"push","status":"completed"},{"step":"pr","status":"running"},{"step":"ci","status":"pending"}],"live_validation":{"verdict":"go","live":7,"total":7}} -->
<!-- /review-gate-pr-appendix:v1 -->
""")
    GHOSTTY_CARDS = ("fix(cli,mcp): stop drawing Ghostty cards twice their size at 1x", """## Problem

Ghostty says nothing about the display it is on, so Tiles drew every card at 2 device pixels a CSS pixel. On a 1x display its cards took twice the rows: the first column card stood 735 points tall where a Retina one stands 377.

No issue: found while measuring card sizes on 1x displays.

## Change

Where the terminal proves no display scale, Tiles asks the Mac: when every display has the same backing scale, cards are drawn at it. With mixed displays, over SSH, or off macOS, a scale saved with `tiles setup --scale 1` (2, 3, 4; `auto` forgets it) is used. `tiles doctor` and `tiles check` name the source, and where nothing gives one say `on a 1x display, set it to 1 with tiles setup --scale 1`.

The Mac is asked through the system's `osascript`, once per process. A terminal that reports no cell gets the default cell at that scale. `TILES_DISPLAYS=off` is the switch tests use to leave the displays unasked. Decision record: ADR-134.

## Verification

- `run::tests::a_ghostty_card_on_a_1x_display_is_as_tall_as_on_a_retina_one_from_the_mac_or_the_setting` fails on main (49 rows, 735 points) and passes here.
- New tests cover the order, the default cell, the `osascript` answer, SSH, `tiles setup --scale` and the doctor and check lines.
- Real terminal: kitty at 1x, told it is Ghostty. Before, the card was twice the text size; after, with 1 saved, it matches.
- On a Retina Mac in Ghostty: `osascript` answered `2` in 0.3 to 0.8 s, doctor named the displays, and the card kept its 22 rows.
- fmt, clippy and the whole suite, with and without compose, on Linux.
- For the reviewer: `doctor::tests::a_harness_on_path_without_tiles_set_up_is_offered_tiles_setup` asserted no line says `tiles setup`; the scale hint does, so it now asserts no `run tiles setup` offer.

Not checked: a Mac with a 1x display, alone or beside a Retina one, and over SSH.

## Risk

**Level:** Medium

On macOS a terminal that proves no scale now starts `osascript` once per process, waiting at most two seconds. A wrong or missing answer falls back to the saved setting or 2. To undo it, revert this change; a saved `scale` key is then ignored.


<!-- review-gate-pr-appendix:v1 sha256=90a895cfdad32fe9711c25eacac1eb182650e612dfa1b2a58d122c825ea90d85 -->
⚠️ Medium: The logic is bounded and fails closed: the order is TILES_SCALE, then the terminal, then the Mac's displays when they share one scale, then the saved setting, and doctor and check now name each source and the fix. Both fixes from round 1 are in the code as instructed. The risk is medium rather than low because the new osascript path for the Mac's displays has never run on a Mac, and on macOS it changes the scale passed to the server for every terminal that proves none.

Updates from [git push review-gate](https://example.com/review-gate)

<!-- review-gate-pipeline-attestation:v1 {"head_sha":"24f9bfe8a9415e22f484bbf31e26955e035e4f2f","steps":[{"step":"intent","status":"completed"},{"step":"rebase","status":"completed"},{"step":"review","status":"completed"},{"step":"test","status":"completed"},{"step":"document","status":"completed"},{"step":"lint","status":"completed"},{"step":"push","status":"completed"},{"step":"pr","status":"running"},{"step":"ci","status":"pending"}]} -->
<!-- /review-gate-pr-appendix:v1 -->

""")
    MARK = "review-gate-pr-appendix:v1"

    def setUp(self):
        # A made-up name stands in for the pipeline's, whose digest the script holds.
        digests = frozenset(hashlib.sha256(w.encode()).hexdigest() for w in ("review-gate", "review_gate", "reviewgate"))
        patch = unittest.mock.patch.object(check_pr, "KEPT_OUT", digests)
        patch.start()
        self.addCleanup(patch.stop)

    def failed(self, title: str, body: str, **options) -> list[str]:
        return [rule.split(" ")[0] for rule, ok, _ in check_pr.check(title, body, **options) if not ok]

    def block(self, inner: str, digest: str | None = None) -> str:
        """An appendix as the pipeline writes one, its digest of `inner` unless one is given."""
        digest = digest or hashlib.sha256(inner.strip().encode()).hexdigest()
        return f"\n\n<!-- {self.MARK} sha256={digest} -->\n{inner}\n<!-- /{self.MARK} -->\n"

    def authored(self, case: tuple[str, str]) -> str:
        return case[1][: case[1].index(f"<!-- {self.MARK}")].rstrip() + "\n"

    def test_passes_the_two_descriptions_the_pipeline_left_red(self):
        for title, body in (self.SLOW_TERMINAL, self.GHOSTTY_CARDS):
            with self.subTest(title):
                self.assertIn("round 1", body)
                self.assertEqual(self.failed(title, body), [])

    def test_judges_the_text_outside_the_appendix_as_before(self):
        title, body = self.GHOSTTY_CARDS
        authored = self.authored(self.GHOSTTY_CARDS)
        appendix = body[len(authored.rstrip()):]
        self.assertEqual(self.failed(title, authored + "Stacked on another change.\n" + appendix), ["P2"])
        self.assertEqual(self.failed(title, authored.replace("**Level:** Medium", "") + appendix), ["B9"])
        # The appendix does not supply what the author's text leaves out.
        self.assertIn("B9", self.failed(title, authored.replace("**Level:** Medium", "") + self.block("**Level:** Medium")))
        self.assertEqual(self.failed(title, authored + "\nSee /tmp/out.\n" + appendix), ["P1"])

    def test_refuses_a_leak_inside_the_appendix(self):
        title = self.GHOSTTY_CARDS[0]
        body = self.authored(self.GHOSTTY_CARDS) + self.block(
            "Low: checked in round 1 by northwind-runner; its log is in /tmp/review-7/out.log."
        )
        self.assertEqual(self.failed(title, body, deny=["northwind"]), ["P1", "P3"])

    def test_refuses_the_pipelines_intent_pasted_into_its_appendix(self):
        title = self.GHOSTTY_CARDS[0]
        intent = "## Intent\n\nThe owner picked A4 on 21 Dec, so I decided to ship it.\n"
        self.assertEqual(self.failed(title, self.authored(self.GHOSTTY_CARDS) + self.block(intent)), ["P4", "P5", "P6"])
        # Intent text with no word for a person is still the instruction the pipeline was given.
        intent = "## Intent\n\nKeep charts on screen after a resize. Tests must fail on main and pass with the change.\n"
        self.assertEqual(self.failed(title, self.authored(self.GHOSTTY_CARDS) + self.block(intent)), ["P6"])
        # A report from the pipeline that only uses the word passes.
        report = "Low: The change is bounded and matches the intent. Both fixes from round 1 are in place."
        self.assertEqual(self.failed(title, self.authored(self.GHOSTTY_CARDS) + self.block(report)), [])

    def test_judges_markers_it_cannot_trust_as_plain_text(self):
        title = self.GHOSTTY_CARDS[0]
        authored = self.authored(self.GHOSTTY_CARDS)
        note = "Checked in round 1."
        good = self.block(note)
        opening, closing = good.strip().split(f"\n{note}\n")
        self.assertEqual(self.failed(title, authored + good), [])
        for name, body in (
            ("no closing marker", authored + "\n" + opening + "\n" + note + "\n"),
            ("no opening marker", authored + "\n" + note + "\n" + closing + "\n"),
            ("closing before opening", authored + "\n" + closing + "\n" + note + "\n" + opening + "\n"),
            ("text after the closing marker", authored + good + "One more line.\n"),
            ("the author's text inside, mid-description", authored.replace("## Risk", good + "\n## Risk")),
            ("two blocks", authored + self.block("Low.") + good),
            ("markers inside its own block", authored + self.block(f"Low.\n{closing}\n{opening}\n{note}")),
            ("an opening marker inside a line", authored + "\nSee " + good.lstrip()),
            ("edited inside", authored + good.replace(note, note + " Edited.")),
            ("a digest that is not one", authored + self.block(note, "0" * 64)),
            ("a closing marker named apart", authored + good.replace(f"/{self.MARK}", "/other-pr-appendix:v1")),
            ("an opening marker named apart", authored + good.replace(f"<!-- {self.MARK}", "<!-- other-pr-appendix:v1")),
            ("a marker of another shape", authored + good.replace(self.MARK, "Review Gate-pr-appendix:v1")),
        ):
            with self.subTest(name):
                self.assertIn("P2", self.failed(title, body))

    def test_reads_an_appendix_with_windows_line_endings(self):
        title, body = self.SLOW_TERMINAL
        self.assertEqual(self.failed(title, body.replace("\n", "\r\n")), [])

    def test_judges_an_appendix_under_another_name_as_plain_text(self):
        title, body = self.SLOW_TERMINAL
        for name in ("other", "a-2nd-gate"):
            with self.subTest(name):
                self.assertEqual(self.failed(title, body.replace(self.MARK, f"{name}-pr-appendix:v1")), ["P2"])

    def test_names_only_rules_that_exist_as_leak_rules(self):
        rules = {rule.split(" ")[0] for rule, _, _ in check_pr.check(CheckPr.TITLE, CheckPr.BODY)}
        self.assertLessEqual(check_pr.LEAK, rules)
        self.assertEqual(check_pr.LEAK, {"T5", "P1", "P3", "P4", "P5", "P6"})


@unittest.skipUnless(shutil.which("git"), "needs git")
class CheckPrTree(unittest.TestCase):
    """check_pr.py --tree refuses a tracked file that names the review pipeline (P7), by
    the sha256 of the word a --deny line matches, so neither the script nor this test
    spells the real name: a made-up one stands in for it here."""

    STAND_IN = ("northwind-gate", "northwind_gate", "northwindgate")
    DENY = ["northwind[-_]?gate", "herdr"]

    def setUp(self):
        digests = frozenset(hashlib.sha256(w.encode()).hexdigest() for w in self.STAND_IN)
        patch = unittest.mock.patch.object(check_pr, "KEPT_OUT", digests)
        patch.start()
        self.addCleanup(patch.stop)
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)

    def track(self, path: str, data: bytes | str):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(data.encode() if isinstance(data, str) else data)
        subprocess.run(["git", "-C", str(self.root), "add", "--", path], check=True)

    def p7(self, deny=None) -> tuple[bool, str]:
        [(rule, ok, why)] = check_pr.tree(str(self.root), self.DENY if deny is None else deny)
        self.assertEqual(rule, "P7 no tracked file names the review pipeline")
        return ok, why

    def test_passes_a_tree_that_holds_other_denied_words_alone(self):
        self.track("README.md", "# Tiles\n\nCharts in the terminal, in herdr panes too.\n")
        self.track("docs/rules.md", "A northwind of a gate is not the name.\n")
        self.assertEqual(self.p7(), (True, ""))

    def test_refuses_the_name_in_a_files_text_or_path_in_any_spelling_and_case(self):
        self.track("README.md", "# Tiles\n")
        self.track("scripts/check.py", "MARK = 'Northwind-Gate-pr-appendix:v1'\nURL = 'northwind_gate.example'\n")
        self.track(".northwindgate.yaml", "pr:\n  publish: false\n")
        ok, why = self.p7()
        self.assertFalse(ok)
        # The report shows where, never the name: a run's log is public.
        self.assertEqual(why, ".<name>.yaml: 1; scripts/check.py: 2")

    def test_reads_tracked_text_alone(self):
        self.track("README.md", "# Tiles\n")
        # A picture's bytes and a file git does not track are not read.
        self.track("docs/card.png", b"\x89PNG\r\n\x1a\n\x00 northwind-gate")
        (self.root / "notes.txt").write_text("northwind-gate\n")
        self.assertEqual(self.p7(), (True, ""))
        # A link is read as its target.
        os.symlink("northwind-gate.md", self.root / "latest.md")
        subprocess.run(["git", "-C", str(self.root), "add", "latest.md"], check=True)
        self.assertEqual(self.p7(), (False, "latest.md: 1"))
        self.track("northwind-gate/northwind_gate.md", "# Notes\n")
        self.assertEqual(self.p7(), (False, "latest.md: 1; <name>/<name>.md: 2"))

    def test_a_list_holding_the_hyphenated_name_alone_refuses_every_spelling(self):
        deny = check_pr.denied(["Northwind-Gate", "herdr"])
        self.track("README.md", "# Tiles\n")
        self.assertEqual(self.p7(deny), (True, ""))
        self.track(".northwindgate.yaml", "pr:\n  publish: false\n")
        self.track("scripts/check.py", "DIR = 'NORTHWIND_GATE_DIR'\n")
        self.assertEqual(self.p7(deny), (False, ".<name>.yaml: 1; scripts/check.py: 1"))
        # The leak rules that read the same list refuse every spelling too.
        for said in ("found by northwind_gate review", "see .northwindgate.yaml"):
            with self.subTest(said):
                self.assertIn(("P3 no denied word", False, "1 hit"), check_pr.leaks(said, deny))
        self.assertIn(("P3 no denied word", False, "1 hit"), check_pr.named("config/northwind_gate.yaml", deny))
        self.assertIn(("P3 no denied word", True, "0 hit"), check_pr.leaks("a northwind of a gate", deny))

    def test_refuses_nothing_without_a_word_list(self):
        self.track("scripts/check.py", "MARK = 'northwind-gate-pr-appendix:v1'\n")
        self.assertEqual(self.p7([]), (True, ""))

    def test_runs_from_the_command_line_in_the_current_folder(self):
        self.track("README.md", "# Tiles\n")
        deny = self.root.parent / f"{self.root.name}-deny.txt"
        deny.write_text("\n".join(self.DENY) + "\n")
        self.addCleanup(deny.unlink)
        script = str(HERE / "check_pr.py")
        run = subprocess.run([sys.executable, "-I", script, "--tree", "--deny", str(deny)], cwd=self.root,
                             capture_output=True, text=True)
        self.assertEqual((run.returncode, run.stdout), (0, "PASS P7 no tracked file names the review pipeline\n"))
        both = subprocess.run([sys.executable, "-I", script, "--tree", "--text", str(deny)], cwd=self.root, capture_output=True)
        self.assertEqual(both.returncode, 2)


def npm(*versions: str, deprecated: tuple[str, ...] = ()) -> dict:
    """An abbreviated npm document listing `versions`."""
    return {
        "dist-tags": {"latest": versions[-1]} if versions else {},
        "versions": {v: {"version": v, **({"deprecated": "do not use"} if v in deprecated else {})} for v in versions},
    }


class HarnessWatch(unittest.TestCase):
    """scripts/harness-watch.py opens one issue for each newer harness release (ADR-131)."""

    PROVED = {"Pi": ["1.7.0", "1.8.0"], "Claude": ["2.1.337"], "Codex": ["0.166.0", "0.172.0"], "OpenCode/Public": ["1.19.6"], "OpenCode/Launcher": ["2.0.32"]}
    SAME = {
        "@earendil-works/pi-coding-agent": npm("1.7.0", "1.8.0"),
        "@anthropic-ai/claude-code": npm("2.1.336", "2.1.337"),
        "@openai/codex": npm("0.172.0"),
        "opencode-ai": npm("1.19.5", "1.19.6"),
    }

    def planned(self, issues: list[dict] = (), **packages: dict) -> tuple[list[dict], list[str]]:
        metadata = dict(self.SAME)
        metadata.update({name.replace("_", "/"): doc for name, doc in packages.items()})
        return harness_watch.plan(self.PROVED, metadata, list(issues))

    # A table written as crates/tiles-cli/src/proved.rs and opencode.rs write
    # theirs, with made-up versions: the exact rows the script reads are pinned
    # here, so proving a new release changes the real table and no test.
    TABLE_PROVED_RS = textwrap.dedent("""\
        pub struct Row {
            pub harness: Harness,
            pub cli: Option<Cli>,
            pub versions: &'static [&'static str],
            pub record: &'static str,
        }

        pub const PROVED: [Row; 5] = [
            Row {
                harness: Harness::Pi,
                cli: None,
                versions: &["0.9.0", "0.10.0", "1.0.2"],
                record: "ADR-032",
            },
            Row {
                harness: Harness::Claude,
                cli: None,
                versions: &["3.0.41"],
                record: "ADR-032",
            },
            Row {
                harness: Harness::Codex,
                cli: None,
                versions: &["0.1.0", "0.20.0", "0.20.3", "1.0.0"],
                record: "ADR-032",
            },
            Row {
                harness: Harness::OpenCode,
                cli: Some(Cli::Public),
                versions: &[opencode::PROVED_PUBLIC],
                record: "ADR-032",
            },
            Row {
                harness: Harness::OpenCode,
                cli: Some(Cli::Launcher),
                versions: &["5.0.0", opencode::PROVED_LAUNCHER],
                record: "ADR-029",
            },
        ];
        """)
    TABLE_OPENCODE_RS = textwrap.dedent("""\
        /// The `OpenCode` versions Tiles was proved on, per command line.
        pub const PROVED_PUBLIC: &str = "4.12.7";
        /// See [`PROVED_PUBLIC`]: the launcher.
        pub const PROVED_LAUNCHER: &str = "6.3.10";
        """)

    def test_reads_each_row_and_version_of_a_table(self):
        self.assertEqual(harness_watch.rows(self.TABLE_PROVED_RS, self.TABLE_OPENCODE_RS), {
            "Pi": ["0.9.0", "0.10.0", "1.0.2"],
            "Claude": ["3.0.41"],
            "Codex": ["0.1.0", "0.20.0", "0.20.3", "1.0.0"],
            "OpenCode/Public": ["4.12.7"],
            "OpenCode/Launcher": ["5.0.0", "6.3.10"],
        })

    def test_reads_every_row_of_the_repository_table(self):
        root = HERE.parent / "crates/tiles-cli/src"
        proved_rs = (root / "proved.rs").read_text()
        rows = harness_watch.rows(proved_rs, (root / "opencode.rs").read_text())
        self.assertEqual(set(rows), set(harness_watch.WATCHED) | set(harness_watch.UNWATCHED))
        declared = re.search(r"pub const PROVED: \[Row; (\d+)\]", proved_rs)
        self.assertIsNotNone(
            declared,
            "proved.rs no longer declares PROVED as `[Row; N]`: the declaration changed shape, "
            "so update this count check to read the number of rows from the new declaration",
        )
        self.assertEqual(len(rows), int(declared[1]), "a row of PROVED was not read")
        # ADR-032, "The table": the versions each row was proved on, oldest first.
        for key, versions in rows.items():
            with self.subTest(key):
                read = [harness_watch.release(v) for v in versions]
                self.assertNotIn(None, read, f"{key}: {versions} has a version that is not a release")
                self.assertEqual(read, sorted(set(read)), f"{key}: {versions} is not ascending and unique")

    def test_refuses_a_row_it_cannot_read_or_does_not_watch(self):
        row = 'Row {{\n    harness: Harness::{0},\n    cli: None,\n    versions: &[{1}],\n    record: "ADR-032",\n}},\n'
        with self.assertRaisesRegex(ValueError, "cannot read the version SOME_CONST"):
            harness_watch.rows(row.format("Pi", "SOME_CONST"), "")
        with self.assertRaisesRegex(ValueError, "repeated or empty"):
            harness_watch.rows(row.format("Pi", '"1.8.0"') * 2, "")
        with self.assertRaisesRegex(ValueError, "no row"):
            harness_watch.rows("", "")
        with self.assertRaisesRegex(ValueError, "neither watched nor named as unwatched: Gemini"):
            harness_watch.plan({**self.PROVED, "Gemini": ["1.0.0"]}, self.SAME, [])
        proved = dict(self.PROVED)
        del proved["Codex"]
        with self.assertRaisesRegex(ValueError, "no row for Codex"):
            harness_watch.plan(proved, self.SAME, [])

    def test_opens_nothing_when_every_newest_release_is_proved(self):
        opened, lines = self.planned()
        self.assertEqual(opened, [])
        self.assertIn("Codex: @openai/codex 0.172.0, proved on 0.172.0", lines)
        self.assertIn("OpenCode/Launcher: not watched, the OpenCode launcher (ADR-029) publishes no npm package", lines)

    def test_a_newer_patch_minor_or_major_release_opens_one_issue(self):
        for package, versions, title in (
            ("@anthropic-ai/claude-code", ("2.1.337", "2.1.338"), "Claude Code 2.1.338 is out; Tiles was proved on 2.1.337"),
            ("@openai/codex", ("0.172.0", "0.173.0", "0.174.0"), "Codex 0.174.0 is out; Tiles was proved on 0.172.0"),
            ("@earendil-works/pi-coding-agent", ("1.8.0", "2.0.0"), "Pi 2.0.0 is out; Tiles was proved on 1.8.0"),
            ("opencode-ai", ("1.19.6", "1.20.0"), "OpenCode 1.20.0 is out; Tiles was proved on 1.19.6"),
            ("@openai/codex", ("0.172.0", "0.172.10", "0.172.9"), "Codex 0.172.10 is out; Tiles was proved on 0.172.0"),
        ):
            with self.subTest(title):
                opened, lines = harness_watch.plan(self.PROVED, {**self.SAME, package: npm(*versions)}, [])
                self.assertEqual([i["title"] for i in opened], [title])
                self.assertEqual(opened[0]["labels"], ["area: tools"])
                self.assertTrue(any(line.endswith("; opening an issue") for line in lines))

    def test_an_older_release_than_the_proved_one_opens_nothing(self):
        opened, _ = self.planned(**{"@openai_codex": npm("0.166.0", "0.171.0")})
        self.assertEqual(opened, [])

    def test_never_opens_a_second_issue_for_a_version(self):
        newer = {"@openai_codex": npm("0.174.0")}
        first, _ = self.planned(**newer)
        self.assertEqual(len(first), 1)
        for state in ("open", "closed"):
            with self.subTest(state):
                again, lines = self.planned([{"state": state, "title": "renamed", "body": "edited\n" + first[0]["body"]}], **newer)
                self.assertEqual(again, [])
                self.assertIn("Codex: @openai/codex 0.174.0 already has an issue", lines)
        later, _ = self.planned([{"body": first[0]["body"]}], **{"@openai_codex": npm("0.174.0", "0.175.0")})
        self.assertEqual([i["title"] for i in later], ["Codex 0.175.0 is out; Tiles was proved on 0.172.0"])
        other, _ = self.planned([{"body": None}, {"body": harness_watch.marker("@openai/codex", "0.174.1")}], **newer)
        self.assertEqual(len(other), 1, "another version's marker is not this one's")

    def test_a_pre_release_or_deprecated_release_is_never_counted(self):
        doc = npm(
            "0.172.0", "0.175.0-alpha.3", "0.174.0-linux-x64", "0.0.0-dev-202611170722", "0.176.0",
            "0.177.0-rc.1", "v0.178.0", "0.179", "latest", deprecated=("0.176.0",),
        )
        self.assertEqual(harness_watch.newest(doc), "0.172.0")
        opened, _ = self.planned(**{"@openai_codex": doc})
        self.assertEqual(opened, [])
        self.assertIsNone(harness_watch.newest(npm("1.0.0-beta.1")))
        with self.assertRaisesRegex(ValueError, "opencode-ai: the registry lists no release"):
            self.planned(**{"opencode-ai": npm("0.0.0-dev-1")})

    def test_the_issue_names_the_package_versions_notes_and_steps(self):
        opened, _ = self.planned(**{"@openai_codex": npm("0.174.0")})
        body = opened[0]["body"]
        for text in (
            "`@openai/codex` published 0.174.0. Tiles was proved on Codex 0.172.0.",
            "- Proved: 0.166.0, 0.172.0 (`crates/tiles-cli/src/proved.rs`)",
            "- Release notes: https://github.com/openai/codex/releases/tag/rust-v0.174.0",
            "https://www.npmjs.com/package/@openai/codex/v/0.174.0",
            "`tiles check` fails its version line",
            "## Prove Tiles on it (ADR-032)",
            "1. Install `@openai/codex@0.174.0` under a scratch npm prefix",
            '"Versions proved since" in ADR-032',
            "<!-- harness-watch: @openai/codex@0.174.0 -->",
        ):
            self.assertIn(text, body)
        patch, _ = self.planned(**{"@anthropic-ai_claude-code": npm("2.1.338")})
        self.assertIn("shares its major and minor version with a proved release", patch[0]["body"])
        opencode, _ = self.planned(**{"opencode-ai": npm("1.20.0")})
        self.assertIn("shares its major version with a proved release", opencode[0]["body"])

    def test_the_whole_run_reads_every_page_and_posts_only_the_new_issue(self):
        import http.server
        import threading
        import urllib.parse

        root = HERE.parent / "crates/tiles-cli/src"
        rows = harness_watch.rows((root / "proved.rs").read_text(), (root / "opencode.rs").read_text())
        docs = {package: npm(rows[key][-1]) for key, (_, package, _, _) in harness_watch.WATCHED.items()}
        claude, codex = rows["Claude"][-1].split("."), rows["Codex"][-1].split(".")
        newer_claude = ".".join(claude[:2] + [str(int(claude[2]) + 1)])
        newer_codex = ".".join([codex[0], str(int(codex[1]) + 2), "0"])
        docs["@anthropic-ai/claude-code"] = npm(rows["Claude"][-1], newer_claude)
        docs["@openai/codex"] = npm(rows["Codex"][-1], newer_codex, newer_codex + "-linux-x64")
        # The Claude Code release already has an issue, on the second page.
        pages = [
            [{"number": n, "body": "unrelated"} for n in range(100)],
            [{"number": 100, "state": "closed", "body": harness_watch.marker("@anthropic-ai/claude-code", newer_claude)}],
        ]
        posted, seen = [], []

        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def reply(self, payload, link: str | None = None):
                data = json.dumps(payload).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                if link:
                    self.send_header("Link", link)
                self.end_headers()
                self.wfile.write(data)

            def do_GET(self):
                seen.append((self.path, self.headers.get("Accept"), self.headers.get("Authorization")))
                url = urllib.parse.urlsplit(self.path)
                if url.path == "/api/repos/example/tiles/issues":
                    query = dict(urllib.parse.parse_qsl(url.query))
                    page, state = int(query.get("page", "1")), query.get("state", "open")
                    base = f"http://127.0.0.1:{self.server.server_port}/api/repos/example/tiles/issues?state={state}&per_page=100"
                    link = f'<{base}&page=2>; rel="next", <{base}&page=2>; rel="last"' if page == 1 else None
                    # GitHub's default lists open issues only.
                    kept = [i for i in pages[page - 1] if state == "all" or i.get("state", "open") == state]
                    return self.reply(kept, link)
                package = urllib.parse.unquote(url.path.removeprefix("/npm/"))
                if package in docs:
                    return self.reply(docs[package])
                self.send_error(404)

            def do_POST(self):
                body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                posted.append((self.path, self.headers.get("Authorization"), body))
                self.reply({"html_url": "https://example.test/issues/101"})

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            env = {
                "PATH": "/usr/bin:/bin",
                "NPM_REGISTRY": f"http://127.0.0.1:{server.server_port}/npm",
                "GITHUB_API_URL": f"http://127.0.0.1:{server.server_port}/api",
                "GITHUB_REPOSITORY": "example/tiles",
                "GITHUB_TOKEN": "token-for-the-test",
            }
            script = str(HERE / "harness-watch.py")
            dry = subprocess.run([sys.executable, script, "--dry-run"], env=env, capture_output=True, text=True, timeout=60)
            self.assertEqual(dry.returncode, 0, dry.stderr)
            self.assertEqual(posted, [])
            self.assertIn(f"Would open: Codex {newer_codex} is out", dry.stdout)
            self.assertIn(f"Claude Code: @anthropic-ai/claude-code {newer_claude} already has an issue", dry.stdout)
            result = subprocess.run([sys.executable, script], env=env, capture_output=True, text=True, timeout=60)
        finally:
            server.shutdown()
            server.server_close()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(posted), 1, result.stdout)
        path, auth, body = posted[0]
        self.assertEqual((path, auth), ("/api/repos/example/tiles/issues", "Bearer token-for-the-test"))
        self.assertEqual(body["title"], f"Codex {newer_codex} is out; Tiles was proved on {rows['Codex'][-1]}")
        self.assertIn(f"Opened https://example.test/issues/101: Codex {newer_codex}", result.stdout)
        npm_gets = [(p, accept, auth) for p, accept, auth in seen if p.startswith("/npm/")]
        self.assertIn(("/npm/@openai%2Fcodex", harness_watch.ABBREVIATED, None), npm_gets, "metadata only, no token sent to npm")
        self.assertTrue(all(accept == harness_watch.ABBREVIATED and auth is None for _, accept, auth in npm_gets))
        self.assertFalse([p for p, _, _ in seen if p.endswith(".tgz")], "no tarball is fetched")

    def test_refuses_to_open_issues_without_a_token(self):
        env = {"PATH": "/usr/bin:/bin", "NPM_REGISTRY": "http://127.0.0.1:9", "GITHUB_API_URL": "http://127.0.0.1:9"}
        result = subprocess.run([sys.executable, str(HERE / "harness-watch.py")], env=env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("GITHUB_TOKEN is not set", result.stderr)


def sandbox_ready() -> bool:
    """Whether scripts/no-network.py can run here: Linux with strace, unshare
    and unprivileged user namespaces."""
    import platform
    import subprocess

    if platform.system() != "Linux" or not shutil.which("strace") or not shutil.which("unshare"):
        return False
    return subprocess.run(["unshare", "--user", "--map-root-user", "--net", "true"], capture_output=True).returncode == 0


class NoNetwork(unittest.TestCase):
    """scripts/no-network.py fails a command that tries to reach the network (ADR-058).

    The trace tests run anywhere. The probe tests run a command that connects
    or looks up a name, swallows the error and exits 0, under the same
    wrapper CI's `no-network` job uses; they need Linux with strace and user
    namespaces and skip elsewhere, unless TILES_NO_NETWORK_REQUIRED=1 (set in
    that job) makes a missing sandbox a failure. With TILES_BIN naming a
    release-stamped tiles, they also show its daily update check is caught.
    """

    def findings(self, *lines: str) -> list[str]:
        return no_network.findings("\n".join(lines))

    def test_allows_netlink_unaddressed_sends_and_resumed_halves(self):
        self.assertEqual(
            self.findings(
                '4242 sendto(3, [{nlmsg_len=20, nlmsg_type=RTM_GETADDR, nlmsg_flags=NLM_F_REQUEST|NLM_F_DUMP, '
                'nlmsg_seq=1, nlmsg_pid=0}, {ifa_family=AF_UNSPEC}], 20, 0, {sa_family=AF_NETLINK, nl_pid=0, '
                "nl_groups=00000000}, 12) = 20",
                '4242 sendto(4, "\\1\\0", 2, MSG_NOSIGNAL, NULL, 0) = 2',
                '4242 sendmsg(7, {msg_name=NULL, msg_namelen=0, msg_iov=[{iov_base="x", iov_len=1}], msg_iovlen=1, '
                "msg_controllen=0, msg_flags=0}, 0) = 1",
                "4243 <... connect resumed>) = -1 ENETUNREACH (Network is unreachable)",
                "4243 +++ exited with 0 +++",
                "2647 io_uring_setup(256, {flags=IORING_SETUP_NO_SQARRAY, sq_thread_cpu=0, sq_thread_idle=0}) "
                "= -1 ENOSYS (Function not implemented) (INJECTED)",
            ),
            [],
        )

    def test_finds_every_inet_connect_loopback_and_dns_included(self):
        found = self.findings(
            '4242 connect(3, {sa_family=AF_INET, sin_port=htons(443), sin_addr=inet_addr("192.0.2.1")}, 16) '
            "= -1 ENETUNREACH (Network is unreachable)",
            '4242 connect(5, {sa_family=AF_INET6, sin6_port=htons(8080), sin6_flowinfo=htonl(0), '
            'inet_pton(AF_INET6, "::1", &sin6_addr), sin6_scope_id=0}, 28) = -1 ENETUNREACH (Network is unreachable)',
            '[pid  4250] connect(3, {sa_family=AF_INET, sin_port=htons(53), sin_addr=inet_addr("127.0.0.53")}, 16 '
            "<unfinished ...>",
        )
        self.assertEqual(len(found), 3, found)
        self.assertTrue(found[0].startswith("connect to AF_INET:"), found[0])
        self.assertTrue(found[1].startswith("connect to AF_INET6:"), found[1])
        self.assertIn("127.0.0.53", found[2])

    def test_finds_addressed_sends(self):
        found = self.findings(
            '4242 sendto(3, "q", 1, 0, {sa_family=AF_INET, sin_port=htons(53), sin_addr=inet_addr("8.8.8.8")}, 16) = 1',
            '4242 sendmmsg(3, [{msg_hdr={msg_name={sa_family=AF_INET6, sin6_port=htons(53), sin6_flowinfo=htonl(0), '
            'inet_pton(AF_INET6, "2001:db8::1", &sin6_addr), sin6_scope_id=0}, msg_namelen=28}, msg_len=30}], 1, 0) = 1',
            "4242 sendmsg(3, {msg_name=0x7ffd0000, msg_namelen=16, msg_iovlen=1}, 0) = 1",
            "4242 sendto(3, \"q\", 1, 0, 0x7ffd0000, 16) = -1 EFAULT (Bad address)",
        )
        self.assertEqual([f.split(":")[0] for f in found], [
            "sendto to AF_INET", "sendmmsg to AF_INET6",
            "sendmsg to an address strace could not read", "sendto to an address strace could not read",
        ])

    def test_finds_unix_sockets_that_reach_the_network_and_an_open_ring(self):
        found = self.findings(
            '4242 connect(3, {sa_family=AF_UNIX, sun_path="/run/systemd/resolve/io.systemd.Resolve"}, 42) = 0',
            '4242 connect(4, {sa_family=AF_UNIX, sun_path="/var/run/docker.sock"}, 23) = 0',
            '4242 connect(5, {sa_family=AF_UNIX, sun_path=@"/tmp/.X11-unix/X0"}, 20) = -1 ECONNREFUSED',
            "4242 connect(6, 0x7ffd0000, 16) = -1 EFAULT (Bad address)",
            "4242 io_uring_setup(8, {flags=0, sq_thread_cpu=0, sq_thread_idle=0}) = 9",
            "4243 io_uring_setup(8, {flags=0, sq_thread_cpu=0, sq_thread_idle=0} <unfinished ...>",
            "4243 <... io_uring_setup resumed>) = 10",
        )
        self.assertEqual(len(found), 6, found)
        self.assertIn("io.systemd.Resolve", found[0])
        self.assertIn("docker.sock", found[1])
        self.assertIn('@"/tmp/.X11-unix/X0"', found[2])
        self.assertIn("could not read", found[3])
        self.assertTrue(found[4].startswith("io_uring_setup opened a ring"), found[4])
        self.assertIn("resumed", found[5])

    def wrapped(self, *command: str, env: dict[str, str] | None = None):
        import os
        import subprocess

        if not sandbox_ready():
            if os.environ.get("TILES_NO_NETWORK_REQUIRED") == "1":
                self.fail("TILES_NO_NETWORK_REQUIRED=1, but this machine cannot run scripts/no-network.py")
            self.skipTest("needs Linux with strace, unshare and user namespaces")
        trace = Path(tempfile.mkdtemp()) / "trace"
        return subprocess.run(
            [sys.executable, str(HERE / "no-network.py"), str(trace), *command],
            env=env, capture_output=True, text=True, timeout=120,
        )

    def test_a_clean_command_passes_with_its_own_status(self):
        result = self.wrapped(sys.executable, "-c", "print('drawn'); raise SystemExit(3)")
        self.assertEqual(result.returncode, 3, result.stderr)
        self.assertEqual(result.stdout, "drawn\n")
        self.assertNotIn("no-network:", result.stderr)

    def test_fails_a_probe_that_connects_out_and_exits_0(self):
        probe = (
            "import socket\n"
            "try:\n    socket.create_connection(('192.0.2.1', 443), timeout=2)\n"
            "except OSError:\n    pass\n"
        )
        result = self.wrapped(sys.executable, "-c", probe)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('no-network: connect to AF_INET: ', result.stderr)
        self.assertIn('inet_addr("192.0.2.1")', result.stderr)

    def test_fails_a_node_probe_that_connects_out_and_exits_0(self):
        if not shutil.which("node"):
            self.skipTest("no node on PATH")
        probe = "require('node:net').connect(443, '192.0.2.1').on('error', () => {})"
        result = self.wrapped("node", "-e", probe)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('inet_addr("192.0.2.1")', result.stderr)

    def test_node_runs_with_its_io_uring_refused(self):
        if not shutil.which("node"):
            self.skipTest("no node on PATH")
        result = self.wrapped("node", "-e", "setTimeout(() => console.log('ran'), 10)")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "ran\n")
        self.assertNotIn("no-network:", result.stderr)

    def test_fails_a_probe_that_looks_up_a_name(self):
        probe = (
            "import socket\n"
            "try:\n    socket.getaddrinfo('tiles-no-network.invalid', 443)\n"
            "except OSError:\n    pass\n"
        )
        result = self.wrapped(sys.executable, "-c", probe)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("no-network: connect to ", result.stderr)

    def test_catches_the_daily_update_check_and_passes_with_it_off(self):
        import os

        tiles = os.environ.get("TILES_BIN")
        if not tiles:
            if os.environ.get("TILES_NO_NETWORK_REQUIRED") == "1":
                self.fail("TILES_NO_NETWORK_REQUIRED=1 needs TILES_BIN, a tiles built with TILES_VERSION set")
            self.skipTest("TILES_BIN names no tiles")
        home = Path(tempfile.mkdtemp())
        env = {"PATH": "/usr/bin:/bin", "HOME": str(home), "TILES_STATE_DIR": str(home / "state")}
        due = self.wrapped(tiles, "doctor", env=env)
        self.assertEqual(due.returncode, 1, due.stdout + due.stderr)
        self.assertIn("no-network: connect to ", due.stderr)
        self.assertTrue((home / "state/update-check.json").exists(), "the update check did not run")
        off = self.wrapped(tiles, "doctor", env={**env, "TILES_STATE_DIR": str(home / "off"), "TILES_UPDATE_CHECK": "off"})
        self.assertEqual(off.returncode, 0, off.stdout + off.stderr)
        self.assertNotIn("no-network:", off.stderr)


PANE_TRACE = """\
5.0 start terminal=ghostty pixels=yes cell=16x34 scale=2
5.5 begin update=1 kind=first
40.0 draw update=1 kind=first card=0
90.0 write update=1 kind=first bytes=400000 cards=8
1000.0 rss kb=40960
1000.1 cpu ms=300.0
2000.0 rss kb=51200
2000.1 cpu ms=300.0
3000.0 rss kb=51200
3000.1 cpu ms=305.0
4000.0 read bytes=14 reports=1
4000.2 begin update=2 kind=hover
4006.0 draw update=2 kind=hover card=overlay
4010.0 write update=2 kind=hover bytes=20480 cards=0
4100.0 read bytes=28 reports=2
4100.1 begin update=3 kind=click
4120.0 draw update=3 kind=click card=4
4150.0 draw update=3 kind=click card=5
4151.0 write update=3 kind=click bytes=300000 cards=2
4200.0 begin update=4 kind=resize
4280.0 write update=4 kind=resize bytes=500000 cards=9
5000.0 rss kb=51200
5000.1 cpu ms=400.0
6000.0 rss kb=51200
6000.1 cpu ms=402.0
garbage line
7000.0 write update=99 kind=hover bytes=1 cards=0
"""


class PaneTrace(unittest.TestCase):
    def setUp(self):
        self.got = pane_trace.measures(pane_trace.parse(PANE_TRACE))

    def test_updates_are_timed_from_the_read_that_caused_them(self):
        self.assertAlmostEqual(self.got["hover_p95_ms"][0], 10.0)
        self.assertAlmostEqual(self.got["hover_bytes_kb"][0], 20.0)
        # Card 4 from the read, card 5 from card 4.
        self.assertAlmostEqual(self.got["card_click_ms"][0], 30.0)

    def test_a_resize_prices_the_eight_card_redraw_and_the_start_counts_from_zero(self):
        self.assertAlmostEqual(self.got["eight_cards_ms"][0], 80.0)
        self.assertAlmostEqual(self.got["first_frame_ms"][0], 90.0)
        self.assertIsNone(self.got["scroll_p95_ms"][0])

    def test_memory_is_steady_after_two_seconds_and_cpu_idle_only_between_events(self):
        self.assertAlmostEqual(self.got["rss_mb"][0], 50.0)
        # 3000 to 4000 holds a read; 1000 to 3000 and 5000 to 6000 are idle.
        self.assertAlmostEqual(self.got["idle_cpu_pct"][0], 100 * 7.0 / 3000.0, places=3)

    def test_the_table_says_go_or_miss_for_one_machine(self):
        text = pane_trace.table(pane_trace.parse(PANE_TRACE), "intel", None)
        self.assertIn("| Hover, mouse report read to bytes written, p95 | 10.0 ms | 33 ms or less | go |", text)
        self.assertIn("| Table stress scene (40 rows by 8 columns), one scroll step, p95 | not measured | recorded | recorded |", text)
        work = pane_trace.table(pane_trace.parse(PANE_TRACE), "work", None)
        self.assertIn("| Eight-card dashboard redrawn | 80.0 ms | 50 ms or less | miss |", work)
        self.assertIn("Terminal: ghostty", work)

    def test_two_traces_make_one_table(self):
        stress = "1.0 begin update=1 kind=first\n2.0 write update=1 kind=first bytes=9 cards=1\n" \
            "10.0 read bytes=7 reports=1\n10.1 begin update=2 kind=scroll\n30.0 write update=2 kind=scroll bytes=9 cards=1\n"
        both = [pane_trace.parse(PANE_TRACE), pane_trace.parse(stress)]
        got = pane_trace.merged(both)
        self.assertAlmostEqual(got["scroll_p95_ms"][0], 20.0)
        self.assertAlmostEqual(got["first_frame_ms"][0], 90.0, msg="the first trace wins")

    def test_p95_is_the_nearest_rank(self):
        self.assertEqual(pane_trace.p95(list(range(1, 101))), 95)
        self.assertEqual(pane_trace.p95([7.0]), 7.0)
        self.assertIsNone(pane_trace.p95([]))


def frames_file(rows: list[list[str]], pictures: dict[int, list[str]] | None = None) -> str:
    """A frames file as the differential harness writes one: each row once."""
    table: dict[str, int] = {}
    out: list[str] = []
    for n, frame in enumerate(rows):
        ids = []
        for row in frame:
            if row not in table:
                table[row] = len(table)
                out.append(f"row {table[row]} {row}")
            ids.append(str(table[row]))
        out.append(f"frame {n} {n * 50_000} cursor 0,0 rows {','.join(ids)}")
        for p in (pictures or {}).get(n, []):
            out.append(f"picture {p}")
    return "\n".join(out) + "\n"


class Differential(unittest.TestCase):
    FRAMES = [["a", "b"], ["a", "c"], ["d", "c"], ["d", "e"]]

    def run_both(self, base: dict[str, str], head: dict[str, str]) -> tuple[int, str]:
        with tempfile.TemporaryDirectory() as tmp:
            dirs = []
            for side, files in (("base", base), ("head", head)):
                d = Path(tmp) / side
                d.mkdir()
                for name, text in files.items():
                    (d / name).write_text(text)
                dirs.append(str(d))
            summary = Path(tmp) / "summary.md"
            out = subprocess.run(
                [sys.executable, str(HERE / "differential.py"), *dirs, "--summary", str(summary)],
                capture_output=True,
                text=True,
            )
            if out.returncode in (0, 1):
                self.assertIn("main against this head", summary.read_text())
            return out.returncode, out.stdout

    def test_the_same_frames_pass(self):
        f = {"s.painter-text.frames": frames_file(self.FRAMES)}
        code, said = self.run_both(f, f)
        self.assertEqual(code, 0, said)
        self.assertIn("All 1 recorded drawings are the same", said)

    def test_names_the_first_differing_frame_and_its_rows(self):
        changed = [list(f) for f in self.FRAMES]
        changed[2][1] = "X"
        changed[3][0] = "Y"
        code, said = self.run_both(
            {"s.painter-text.frames": frames_file(self.FRAMES)},
            {"s.painter-text.frames": frames_file(changed)},
        )
        self.assertEqual(code, 1, said)
        self.assertIn("frame 2: main at 0.100 s", said)
        self.assertIn("row   1  main c", said)
        self.assertIn("row   1  head X", said)
        self.assertNotIn("frame 3", said)

    def test_a_picture_sent_elsewhere_differs(self):
        code, said = self.run_both(
            {"s.composed-precut.frames": frames_file(self.FRAMES, {1: ["G a=p,i=#0 at 3,4 payload 0 0"]})},
            {"s.composed-precut.frames": frames_file(self.FRAMES, {1: ["G a=p,i=#0 at 4,4 payload 0 0"]})},
        )
        self.assertEqual(code, 1, said)
        self.assertIn("frame 1:", said)
        self.assertIn("picture head G a=p,i=#0 at 4,4", said)

    def test_more_frames_on_one_side_differ(self):
        code, said = self.run_both(
            {"s.painter-text.frames": frames_file(self.FRAMES)},
            {"s.painter-text.frames": frames_file(self.FRAMES[:3])},
        )
        self.assertEqual(code, 1, said)
        self.assertIn("the first 3 frames are the same; main draws 1 more", said)

    def test_a_drawing_on_one_side_only_differs(self):
        f = frames_file(self.FRAMES)
        code, said = self.run_both({"a.painter-text.frames": f}, {"a.painter-text.frames": f, "b.painter-text.frames": f})
        self.assertEqual(code, 1, said)
        self.assertIn("b.painter-text.frames: drawn on the head only", said)

    def test_nothing_to_compare_is_an_error(self):
        code, _ = self.run_both({}, {})
        self.assertEqual(code, 2)

    def test_a_row_number_resolves_to_its_text(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "x.frames"
            path.write_text(frames_file(self.FRAMES))
            frames = differential.read(path)
        self.assertEqual([f.rows for f in frames], self.FRAMES)

    def test_a_row_holding_a_line_separator_stays_one_row(self):
        rows = [["a\u2028b", "c\u2029d"], ["e", "f"]]
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "x.frames"
            path.write_text(frames_file(rows), encoding="utf-8")
            frames = differential.read(path)
        self.assertEqual([f.rows for f in frames], rows)

    def test_a_file_it_cannot_read_is_an_error_not_a_difference(self):
        f = frames_file(self.FRAMES)
        for broken in ("frame 0 0 cursor 0,0 rows 7\n", "row 0 a\nframe x 0 cursor 0,0 rows 0\n", "nonsense\n"):
            with self.subTest(broken=broken):
                code, _ = self.run_both({"s.painter-text.frames": f}, {"s.painter-text.frames": broken})
                self.assertEqual(code, 2)


USAGES = """\
pub const TOOLS: &str = "claude|codex|opencode|pi";
const SET_KEY: &str = "tiles omni set-key <url>";
pub const RUN: &str = "tiles run [<options>] <claude|codex|opencode|pi> [<tool arguments>]";
fn install() -> String { format!("tiles install [--dry-run] <{TOOLS}>") }
const OPEN: &str = "tiles open <card id>";
const SETUP: &str = "tiles setup [--yes] [--dry-run]";
const SCALE: &str = "tiles setup --scale <1|2|auto>";
"""


def words_tree(files: dict[str, str], goldens: dict[str, str] | None = None) -> Path:
    root = Path(tempfile.mkdtemp())
    (root / "crates/tiles-cli/src").mkdir(parents=True)
    (root / "crates/tiles-cli/src/usage.rs").write_text(USAGES)
    for name, text in files.items():
        path = root / "crates" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(textwrap.dedent(text))
    for name, text in (goldens or {}).items():
        path = root / "crates/tiles-cli/tests/words" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    return root


class CheckWords(unittest.TestCase):
    """scripts/check-words.py refuses words a user reads that name a command
    they cannot type as printed, or an internal name."""

    def problems(self, source: str, goldens: dict[str, str] | None = None) -> list[str]:
        return check_words.check(words_tree({"tiles-cli/src/said.rs": source}, goldens))[0]

    def test_refuses_a_command_told_without_the_argument_it_needs(self):
        for said in [
            "the Keychain holds an Omni API key but no Omni URL; run tiles omni set-key",
            "Omni refused the API key, check TILES_OMNI_API_KEY or run tiles omni set-key again",
            "no Omni API key: set TILES_OMNI_API_KEY, or run tiles omni set-key (docs/omni.md)",
            "Omni is not configured: run tiles omni set-key, or set TILES_OMNI_URL",
            "trace: {shown} has no session; run tiles run with TILES_TRACE set first",
            "set up by hand: Run tiles install --dry-run",
            "in the session, type !tiles open",
            "unlock the Keychain; to finish: tiles omni set-key; then tiles setup again",
            "tell them to run `tiles open`, which prints the path",
            "fix it by running tiles omni set-key.",
            "run tiles open again to see it",
        ]:
            with self.subTest(said=said):
                problems = self.problems(f"fn f() -> &'static str {{ \"{said}\" }}\n")
                self.assertEqual(len(problems), 1, problems)
                self.assertIn("W1 tells the user to run tiles ", problems[0])

    def test_accepts_whole_commands_and_commands_that_need_nothing(self):
        source = """\
            const A: &str = "run tiles omni set-key <your Omni URL> (docs/omni.md)";
            fn b(host: &str) -> String { format!("run tiles omni set-key https://{host}") }
            fn c(name: &str) -> String { format!("run tiles install {name} again once tiles doctor shows it") }
            const D: &str = "run tiles install --dry-run opencode to see it";
            const E: &str = "run tiles run <coding tool> with TILES_TRACE set first";
            const F: &str = "start each session with tiles run, such as tiles run claude";
            const G: &str = "run tiles setup again, or run tiles doctor; !tiles open d4e5f6 shows it";
            const H: &str = "tiles open shows a saved card again; tiles omni set-key asks for your key";
            const I: &str = "to finish: tiles omni set-key https://acme.omniapp.co; then tiles setup again";
            const J: &str = "run `tiles open {}`, which prints the path";
            const K: &str = "run `tiles open d4e5f6` again, or try running `tiles omni set-key https://acme.omniapp.co`";
            """
        self.assertEqual(self.problems(source), [])

    def test_refuses_internal_names_in_prose(self):
        for said in [
            "the painter could not place the card",
            "see ADR-074 for why it asks",
            "Harness::Claude cannot be set up here",
            "read crates/tiles-cli/src/login.rs to see why",
        ]:
            with self.subTest(said=said):
                problems = self.problems(f"const S: &str = \"{said}\";\n")
                self.assertEqual(len(problems), 1, problems)
                self.assertIn("W2 names ", problems[0])

    def test_reads_only_text_that_ships(self):
        source = """\
            //! run tiles omni set-key, says a comment
            #[path = "painter_tests.rs"]
            mod painter;
            #[derive(serde::Serialize)]
            struct Row {
                #[serde(skip_serializing_if = "Option::is_none")]
                record: Option<&'static str>,
            }
            const KEY: &str = "painter-text";
            const RECORD: &str = "ADR-032";
            const BYTES: &[u8] = b"run tiles omni set-key";
            const RAW_BYTES: &[u8] = br#"run tiles omni set-key"#;
            /* run tiles omni set-key */
            fn lifetime<'a>(x: &'a str) -> char { let _ = x; '"' }
            #[cfg(test)]
            fn helper() -> &'static str { "run tiles omni set-key" }
            #[cfg(test)]
            mod tests;
            const AFTER: &str = "run tiles omni set-key <url>";
            #[cfg(test)]
            mod tests {
                const T: &str = "run tiles omni set-key, the painter said";
            }
            """
        root = words_tree({
            "tiles-cli/src/said.rs": source,
            "tiles-cli/src/said/tests.rs": 'const T: &str = "run tiles omni set-key";\n',
            "tiles-cli/src/said/x_tests.rs": 'const T: &str = "run tiles omni set-key";\n',
            "tiles-cli/tests/run.rs": 'const T: &str = "run tiles omni set-key";\n',
        })
        self.assertEqual(check_words.check(root)[0], [])

    def test_skips_the_bench_crate_no_user_runs(self):
        root = words_tree({
            "tiles-bench/src/bin/bench-paint.rs": 'fn f(n: &str) { assert!(false, "{}: the painter panicked", n); }\n',
            "tiles-bench/src/lib.rs": 'const T: &str = "run tiles omni set-key";\n',
        })
        self.assertEqual(check_words.check(root)[0], [])
        root = words_tree({"tiles-mcp/src/bin/paint.rs": 'const T: &str = "the painter panicked";\n'})
        self.assertEqual(len(check_words.check(root)[0]), 1)

    def test_code_after_a_test_item_is_still_read(self):
        source = '#[cfg(test)]\nmod tests;\nconst X: &str = "run tiles omni set-key";\n'
        self.assertEqual(len(self.problems(source)), 1)
        source = '#[cfg(test)]\nmod tests {\n    fn t() {}\n}\nconst X: &str = "the painter waits";\n'
        self.assertEqual(len(self.problems(source)), 1)

    def test_joins_a_literal_continued_over_lines(self):
        source = 'const X: &str = "the Keychain holds no URL; run tiles omni \\\n    set-key";\n'
        problems = self.problems(source)
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("run tiles omni set-key", problems[0])

    def test_reads_every_line_of_a_golden_text_but_its_comments(self):
        golden = (
            "# run tiles omni set-key, says the heading\n"
            "error: the Keychain refused; run tiles omni set-key <your Omni URL>\n"
            "install codex: run tiles install codex again; or run tiles omni set-key\n"
        )
        problems = self.problems("", {"omni.txt": golden})
        self.assertEqual(len(problems), 1, problems)
        self.assertTrue(problems[0].startswith("crates/tiles-cli/tests/words/omni.txt:3: W1"), problems[0])

    def test_this_repository_passes(self):
        problems, read = check_words.check(HERE.parent)
        self.assertEqual(problems, [])
        self.assertGreater(read, 1000)


if __name__ == "__main__":
    unittest.main()
