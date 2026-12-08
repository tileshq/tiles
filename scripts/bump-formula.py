#!/usr/bin/env python3
"""Pin the Homebrew formula to a release, from that release's SHA256SUMS (ADR-061, ADR-136).

    bump-formula.py <tag> <SHA256SUMS> [--assets <file>]             check the tag, sums and assets only
    bump-formula.py <tag> <SHA256SUMS> <formula> [--assets <file>]   also rewrite the formula in place

The rewrite changes the version in both tarball urls, the bottle block's
root_url and the test block, both tarball sha256 values, and both macOS bottle
sha256 lines (arm64_<codename> and <codename>, read from SHA256SUMS). A formula
that already says all of that is left untouched and the script succeeds, so a
re-run of the release job changes nothing. Anything else exits 1 with nothing
written: a tag that is not vMAJOR.MINOR.PATCH, sums without exactly one good
line per tarball and one matching macOS bottle pair, a published release missing
any of those four assets (when --assets is given), a formula of another shape,
or a rewrite that would change a formula already at this version or a newer one.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

TARGETS = ("aarch64-apple-darwin", "x86_64-apple-darwin")
TAG = re.compile(r"v(\d+)\.(\d+)\.(\d+)")
SUM_LINE = re.compile(r"([0-9a-f]{64}) [ *](\S+)")
PIN = re.compile(
    r'(url "https://github\.com/tileshq/tiles/releases/download/)v(\d+\.\d+\.\d+)/tiles-v(\d+\.\d+\.\d+)-'
    r'([^"]+?)(\.tar\.gz"\n\s*sha256 ")([0-9a-f]{64})"'
)
BOTTLE_OPEN = re.compile(r"^[ \t]*bottle do\b", re.M)
BOTTLE_BLOCK = re.compile(
    r'^(?P<indent>[ ]*)bottle do\n'
    r'(?P=indent)  root_url "https://github\.com/tileshq/tiles/releases/download/v(?P<version>\d+\.\d+\.\d+)"\n'
    r'(?:'
    r'(?P=indent)  sha256 cellar: :any_skip_relocation, arm64_(?P<codename>[a-z][a-z0-9_]*):\s+"[0-9a-f]{64}"\n'
    r'(?P=indent)  sha256 cellar: :any_skip_relocation, (?P=codename):\s+"[0-9a-f]{64}"\n'
    r')?'
    r'(?P=indent)end$',
    re.M,
)
TEST_VERSION = re.compile(r'(assert_match ")[^"]*(", shell_output\("#\{bin\}/tiles --version"\))')


class Refused(Exception):
    pass


def parse_version(text: str) -> tuple[int, ...]:
    return tuple(int(part) for part in text.split("."))


def parse_tag(tag: str) -> str:
    if not TAG.fullmatch(tag):
        raise Refused(f"{tag} is a prerelease or not a vMAJOR.MINOR.PATCH tag; brew installs only final releases")
    return tag[1:]


def release_hashes(sums: str, tag: str) -> tuple[dict[str, str], str, dict[str, str]]:
    version = parse_tag(tag)
    found: dict[str, list[str]] = {}
    for number, line in enumerate(sums.splitlines(), 1):
        match = SUM_LINE.fullmatch(line)
        if not match:
            raise Refused(f"line {number} of SHA256SUMS is not a sha256 and a file name")
        found.setdefault(match[2], []).append(match[1])
    tarballs = {}
    for target in TARGETS:
        name = f"tiles-{tag}-{target}.tar.gz"
        if len(found.get(name, [])) != 1:
            raise Refused(f"SHA256SUMS has {len(found.get(name, []))} lines for {name}, not one")
        tarballs[target] = found[name][0]
    bottle_re = re.compile(rf"tiles-{re.escape(version)}\.([a-z][a-z0-9_]*)\.bottle\.tar\.gz")
    bottle_tags: dict[str, str] = {}
    for name, digests in found.items():
        if name.endswith(".bottle.tar.gz"):
            match = bottle_re.fullmatch(name)
            if not match:
                raise Refused(f"SHA256SUMS lists unexpected bottle {name} for {tag}")
            if len(digests) != 1:
                raise Refused(f"SHA256SUMS has {len(digests)} lines for bottle {name}, not one")
            bottle_tags[match[1]] = digests[0]
    arm_tags = [t for t in bottle_tags if t.startswith("arm64_")]
    intel_tags = [t for t in bottle_tags if not t.startswith("arm64_")]
    if len(arm_tags) != 1 or len(intel_tags) != 1:
        raise Refused(f"SHA256SUMS must list one arm64 and one Intel macOS bottle for {tag}")
    codename = intel_tags[0]
    if arm_tags[0] != f"arm64_{codename}":
        raise Refused(f"SHA256SUMS bottle tags {arm_tags[0]} and {codename} do not share one macOS codename")
    bottles = {f"arm64_{codename}": bottle_tags[f"arm64_{codename}"], codename: bottle_tags[codename]}
    return tarballs, codename, bottles


def check_published_assets(assets_text: str, tag: str, codename: str) -> None:
    version = parse_tag(tag)
    present = {line.strip() for line in assets_text.splitlines() if line.strip()}
    required = [
        *(f"tiles-{tag}-{target}.tar.gz" for target in TARGETS),
        f"tiles-{version}.arm64_{codename}.bottle.tar.gz",
        f"tiles-{version}.{codename}.bottle.tar.gz",
    ]
    for name in required:
        if name not in present:
            raise Refused(f"published release is missing asset {name}")


def rewrite(
    formula: str,
    version: str,
    tarballs: dict[str, str],
    codename: str,
    bottles: dict[str, str],
) -> tuple[str, str]:
    """Return the rewritten formula and the version the old one pins."""
    pins = list(PIN.finditer(formula))
    if sorted(pin[4] for pin in pins) != sorted(TARGETS) or any(pin[2] != pin[3] for pin in pins):
        raise Refused("the formula does not have one url and sha256 pair of one version per tarball")
    bottle_matches = list(BOTTLE_BLOCK.finditer(formula))
    if len(BOTTLE_OPEN.findall(formula)) != 1 or len(bottle_matches) != 1:
        raise Refused("the formula does not have one bottle block of the expected shape")
    if len(TEST_VERSION.findall(formula)) != 1:
        raise Refused("the formula's test block does not have one tiles --version assertion")
    versions = {*(pin[2] for pin in pins), bottle_matches[0]["version"]}
    if len(versions) != 1:
        raise Refused("the formula pins more than one version across its tarballs and bottle root_url")
    old = next(iter(versions))

    def pin_line(pin: re.Match[str]) -> str:
        return f'{pin[1]}v{version}/tiles-v{version}-{pin[4]}{pin[5]}{tarballs[pin[4]]}"'

    def bottle_block(match: re.Match[str]) -> str:
        indent = match["indent"]
        arm_tag = f"arm64_{codename}"
        lines = [
            f"{indent}bottle do",
            f'{indent}  root_url "https://github.com/tileshq/tiles/releases/download/v{version}"',
            f'{indent}  sha256 cellar: :any_skip_relocation, {arm_tag}: "{bottles[arm_tag]}"',
            f'{indent}  sha256 cellar: :any_skip_relocation, {codename}:       "{bottles[codename]}"',
            f"{indent}end",
        ]
        return "\n".join(lines)

    new = TEST_VERSION.sub(
        rf"\g<1>{version}\g<2>",
        BOTTLE_BLOCK.sub(bottle_block, PIN.sub(pin_line, formula)),
    )
    return new, old


def bump(tag: str, sums: str, formula_path: Path | None, assets_path: Path | None = None) -> str:
    version = parse_tag(tag)
    tarballs, codename, bottles = release_hashes(sums, tag)
    if assets_path is not None:
        check_published_assets(assets_path.read_text(), tag, codename)
    if formula_path is None:
        return f"{tag} and its SHA256SUMS can pin the formula"
    formula = formula_path.read_text()
    new, old = rewrite(formula, version, tarballs, codename, bottles)
    if new == formula:
        return f"the formula already pins {version}; nothing to do"
    if parse_version(old) >= parse_version(version):
        raise Refused(f"the formula pins {old}, and {tag} would change it to other values for {version}")
    if re.search(rf"(?<![\d.]){re.escape(old)}(?![\d.])", new):
        raise Refused(f"the formula names {old} somewhere this script does not rewrite")
    formula_path.write_text(new)
    return f"the formula moved from {old} to {version}"


def main(argv: list[str]) -> int:
    positional: list[str] = []
    assets_path: Path | None = None
    i = 0
    while i < len(argv):
        if argv[i] == "--assets":
            if i + 1 >= len(argv) or assets_path is not None:
                print(__doc__, file=sys.stderr)
                return 2
            assets_path = Path(argv[i + 1])
            i += 2
        elif argv[i].startswith("-"):
            print(__doc__, file=sys.stderr)
            return 2
        else:
            positional.append(argv[i])
            i += 1
    if len(positional) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    try:
        print(
            bump(
                positional[0],
                Path(positional[1]).read_text(),
                Path(positional[2]) if len(positional) == 3 else None,
                assets_path,
            )
        )
    except (Refused, OSError) as error:
        print(f"::error::bump-formula: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
