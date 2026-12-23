#!/usr/bin/env python3
"""Fail when the words a user reads name a command they cannot type as printed, or an internal name.

Reviews kept finding the same faults in what Tiles prints: a sentence that
tells the user to run a command without the argument the command needs
("run tiles omni set-key", which only prints usage), and internal names a
user has no use for. This lint reads every string literal of the shipped Rust
source (crates/*/src; comments, attributes, test modules, test items, test
files and the CI-only crates/tiles-bench left out) and every line of the golden texts under
crates/*/tests/words/, which hold whole sentences as Tiles composes them.

    W1  A command the text tells the user to run ("run tiles ...", "run `tiles
        ...`", "running tiles ...", "!tiles ...", "to finish: tiles ...") is
        whole: when every usage line of that command needs an argument, the
        text names one there, as a placeholder (<your Omni URL>, {host}), one
        of the usage's choices (claude|codex|...), an https:// URL where the
        usage asks for a URL, or a word where it asks for something else, but
        not a word such as "again" or "then" that goes on with the sentence
        and not the backtick that closes the command. The usage lines are
        the literals that are one, such as "tiles omni set-key <url>", with
        a `{CONST}` in them read from the source's &str constants.
    W2  Text that reads as prose (two words or more) names no internal word,
        record number or code symbol: the words check_pr.py refuses in a
        pull request title, a source path, or the review pipeline's name.

It is a lint over text, not a proof: a sentence built from pieces in several
literals is judged only where a golden text holds it whole.

    python3 scripts/check-words.py
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

import check_pr

ROOT = Path(__file__).resolve().parent.parent

# Where text tells the user to run a command.
TOLD = re.compile(r"(?:\b[Rr]un(?:ning)? `?|!|finish: )tiles ([a-z][\w-]*(?: [a-z][\w-]*)*)(?=(.*))", re.S)
# Two words or more: text a person reads, not a key, a name or a format.
PROSE = re.compile(r"[A-Za-z]{2,}[,:;]? [A-Za-z]{2,}")
INTERNAL = re.compile(
    check_pr.INTERNAL
    + r"|\bcrates/[\w/.-]*|\bsrc/[\w/]+\.rs\b|\bno-mistakes\b"
)
# Words that go on with the sentence after a command, not an argument to it.
FILLER = {"", "again", "first", "then", "once", "to", "with", "and", "or"}
CONST = re.compile(r'\bconst (\w+): &str = "([^"\\]*)";')
TOKEN = re.compile(r"\[[^\]]*\]|<[^>]*>|\S+")
RAW_OR_STRING = re.compile(r'(b|c)?(r(#*))?"')
CHAR = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)|[^\\'\n])'")


def _string(text: str, i: int) -> tuple[str | None, int]:
    """The literal starting at `i` (at its prefix or quote): its value, None
    for a byte or C string, and the index after it."""
    m = RAW_OR_STRING.match(text, i)
    kind, raw, hashes = m.group(1), m.group(2), m.group(3) or ""
    j = m.end()
    if raw:
        end = text.find('"' + hashes, j)
        end = len(text) if end < 0 else end
        return (None if kind else text[j:end]), end + 1 + len(hashes)
    buf = []
    while j < len(text) and text[j] != '"':
        if text[j] == "\\" and j + 1 < len(text):
            e = text[j + 1]
            j += 2
            if e == "\n":
                while j < len(text) and text[j] in " \t\r\n":
                    j += 1
            elif e == "u":
                j = text.find("}", j) + 1
                buf.append("?")
            elif e == "x":
                j += 2
                buf.append("?")
            else:
                buf.append({"n": "\n", "t": "\t", "r": "\r", "0": "\0"}.get(e, e))
            continue
        buf.append(text[j])
        j += 1
    return (None if kind else "".join(buf)), j + 1


def _starts_string(text: str, i: int) -> bool:
    return bool(RAW_OR_STRING.match(text, i)) and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_"))


def _skip_comment(text: str, i: int) -> int | None:
    """The index after a comment starting at `i`, or None for no comment."""
    if text.startswith("//", i):
        j = text.find("\n", i)
        return len(text) if j < 0 else j
    if text.startswith("/*", i):
        depth, i = 1, i + 2
        while i < len(text) and depth:
            if text.startswith("/*", i):
                depth, i = depth + 1, i + 2
            elif text.startswith("*/", i):
                depth, i = depth - 1, i + 2
            else:
                i += 1
        return i
    return None


def _attribute(text: str, i: int) -> tuple[str, int]:
    """The inside of the attribute whose `#` is at `i`, and the index after it."""
    start = text.index("[", i) + 1
    j, depth = start, 1
    while j < len(text) and depth:
        skipped = _skip_comment(text, j)
        if skipped is not None:
            j = skipped
        elif _starts_string(text, j):
            j = _string(text, j)[1]
        else:
            depth += {"[": 1, "]": -1}.get(text[j], 0)
            j += 1
    return text[start : j - 1], j


def literals(text: str) -> list[tuple[int, str]]:
    """Every string literal of Rust source `text` that ships, as (line, value)
    with escapes and line continuations resolved. Comments, byte and C
    strings and attributes are left out, and so is the item after a
    `#[cfg(test)]`: a test module or function to its closing brace, a
    `mod tests;` line to its semicolon."""
    out: list[tuple[int, str]] = []
    i, n, depth = 0, len(text), 0
    test_from: int | None = None  # brace depth a test item started at
    pending = False  # a #[cfg(test)] whose item has not opened yet
    while i < n:
        skipped = _skip_comment(text, i)
        if skipped is not None:
            i = skipped
            continue
        if text.startswith("#[", i) or text.startswith("#![", i):
            inside, i = _attribute(text, i)
            if re.fullmatch(r"\s*cfg\(\s*(all\(\s*)?test\b.*", inside, re.S):
                pending = test_from is None
            continue
        if _starts_string(text, i):
            line = text.count("\n", 0, i) + 1
            value, i = _string(text, i)
            if value is not None and test_from is None:
                out.append((line, value))
            continue
        c = text[i]
        if c == "'":
            m = CHAR.match(text, i)
            i = m.end() if m else i + 1
            continue
        if c == "{":
            if pending:
                test_from, pending = depth, False
            depth += 1
        elif c == "}":
            depth -= 1
            if test_from is not None and depth == test_from:
                test_from = None
        elif c == ";" and pending and depth >= 0:
            pending = False
        i += 1
    return out


# Crates no user runs: tiles-bench holds the benches CI compares between a
# pull request and its base, so its words are read only by developers.
NOT_SHIPPED = {"tiles-bench"}


def shipped_sources(root: Path) -> list[Path]:
    """The Rust files of every crate's src/ that ship: not a crate in
    NOT_SHIPPED, a tests.rs, a *_tests.rs or anything under a tests/ folder."""
    files = []
    for path in sorted((root / "crates").glob("*/src/**/*.rs")):
        rel = path.relative_to(root / "crates")
        if rel.parts[0] in NOT_SHIPPED:
            continue
        if "tests" in rel.parts[2:-1] or path.name == "tests.rs" or path.name.endswith("_tests.rs"):
            continue
        files.append(path)
    return files


def golden_texts(root: Path) -> list[Path]:
    return sorted((root / "crates").glob("*/tests/words/*.txt"))


def usages(values: list[str], consts: dict[str, str]) -> dict[tuple[str, ...], list[list[str]]]:
    """Each command's usage lines, as its words and the tokens after them,
    from the literals that are a usage line: "tiles", the command's words,
    then only options, [optional] parts and <arguments>."""
    out: dict[tuple[str, ...], list[list[str]]] = {}
    for value in values:
        value = re.sub(r"\{(\w+)\}", lambda m: consts.get(m.group(1), m.group(0)), value)
        if not value.startswith("tiles ") or "\n" in value:
            continue
        tokens = TOKEN.findall(value)[1:]
        words = []
        while tokens and re.fullmatch(r"[a-z][\w-]*", tokens[0]):
            words.append(tokens.pop(0))
        if not words or not tokens or not all(re.fullmatch(r"\[.*\]|<.*>|--?[\w-]+", t) for t in tokens):
            continue
        out.setdefault(tuple(words), []).append(tokens)
    return out


def needed(form: list[str]) -> str | None:
    """The first argument a usage line needs: an <argument> outside [ ] that
    is not an option's value; None if it needs none."""
    for k, token in enumerate(form):
        if token.startswith("<") and not (k and form[k - 1].startswith("-")):
            return token[1:-1]
    return None


def fills(slot: str, token: str) -> bool:
    """Whether `token` stands where a usage asks for `slot`."""
    token = token.rstrip(".,;:)")
    if re.fullmatch(r"<[^>]+>|\{\w*(:[^}]*)?\}|`[^`]+`", token) or token.startswith(("<", "{")):
        return True
    token = token.rstrip("`")
    if token.lower() in FILLER:
        return False
    choices = slot.split("|")
    if len(choices) > 1:
        return token in choices or any("." in c and re.search(r"[./]", token) for c in choices)
    if slot.lower() in ("url",) or slot.lower().endswith(" url"):
        return token.startswith("https://")
    return bool(re.fullmatch(r"[\w.@/:~-]+", token))


def whole_commands(text: str, table: dict[tuple[str, ...], list[list[str]]]) -> list[str]:
    """W1: each command `text` tells the user to run that lacks the argument
    every usage line of it needs, as typed."""
    bad = []
    for m in TOLD.finditer(text):
        words = m.group(1).split(" ")
        for size in range(len(words), 0, -1):
            forms = table.get(tuple(words[:size]))
            if forms is not None:
                break
        else:
            continue
        slots = [needed(form) for form in forms]
        if any(slot is None for slot in slots):
            continue
        command = " ".join(words[:size])
        rest = (m.group(1) + m.group(2))[len(command) :].split()
        while rest and rest[0].startswith("-"):
            rest.pop(0)
        if not rest or not any(fills(slot, rest[0]) for slot in slots):
            bad.append(f"W1 tells the user to run tiles {command} without <{slots[0]}>")
    return bad


def internal_names(text: str) -> list[str]:
    """W2: internal words, record numbers or symbols in prose."""
    if not PROSE.search(text):
        return []
    return [f"W2 names {m.group(0)!r}, which a user has no use for" for m in INTERNAL.finditer(text)]


def check(root: Path) -> tuple[list[str], int]:
    """The problems in the tree at `root`, and how many texts were read."""
    sources = {path: literals(path.read_text()) for path in shipped_sources(root)}
    consts = {}
    for path in sources:
        consts.update(CONST.findall(path.read_text()))
    table = usages([value for found in sources.values() for _, value in found], consts)
    texts = [(path, line, value) for path, found in sources.items() for line, value in found]
    for path in golden_texts(root):
        for number, line in enumerate(path.read_text().split("\n"), 1):
            if line and not line.startswith("#"):
                texts.append((path, number, line))
    problems = []
    for path, line, value in texts:
        for problem in whole_commands(value, table) + internal_names(value):
            problems.append(f"{path.relative_to(root)}:{line}: {problem}: {value[:160]!r}")
    return problems, len(texts)


def main() -> int:
    problems, read = check(ROOT)
    for problem in problems:
        print(problem, file=sys.stderr)
    if problems:
        print(
            f"{len(problems)} of the words a user reads name a command they cannot type as printed "
            "or a name they have no use for; see scripts/check-words.py.",
            file=sys.stderr,
        )
        return 1
    print(f"Every command the words tell a user to run is whole, and they name nothing internal ({read} texts read).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
