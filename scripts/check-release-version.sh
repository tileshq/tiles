#!/bin/sh
# Checks that a release `tiles` binary is the tagged release (ADR-025,
# ADR-183). A binary built for the runner's own target runs, and
# `tiles --version` must print `tiles <version>`. A binary cross-built for
# another architecture, aarch64-apple-darwin on an Intel runner, cannot run
# there, so it must carry the release marker the binary stamps from
# TILES_VERSION, the version `--version` prints (crates/tiles-cli/src/main.rs):
# `tiles-release-version=<version>;`, whole, and no other. The bare version
# would not do: dependency paths left in the binary hold versions such as
# glob 0.3.4. That is still weaker than running it; the other target's
# binary, built in the same run with the same command, runs.
#
#   sh scripts/check-release-version.sh <binary> <target> <tag>
set -eu
usage="usage: check-release-version.sh <binary> <target> <tag>"
binary="${1:?$usage}"
target="${2:?$usage}"
tag="${3:?$usage}"
version="${tag#v}"
[ "$version" != "$tag" ] && [ -n "$version" ] || { echo "check-release-version: $tag is not a v tag" >&2; exit 1; }
[ -f "$binary" ] || { echo "check-release-version: no file $binary" >&2; exit 1; }
host="$(rustc -vV | sed -n 's/^host: //p')"
[ -n "$host" ] || { echo "check-release-version: rustc -vV names no host target" >&2; exit 1; }

if [ "$target" = "$host" ]; then
  got="$("$binary" --version)"
  echo "$got"
  case "$got" in
    "tiles $version") ;;
    *) echo "::error::tiles --version prints \"$got\", not the tag $tag."; exit 1 ;;
  esac
else
  want="tiles-release-version=$version;"
  # Every marker in the binary, once each, on one line.
  found="$(LC_ALL=C grep -a -o -E 'tiles-release-version=[0-9A-Za-z.+-]{1,64};' "$binary" | LC_ALL=C sort -u | tr '\n' ' ' | sed 's/ $//')" || true
  if [ "$found" = "$want" ]; then
    echo "A $target binary cannot run on this $host runner; it is stamped $want, the version tiles --version prints."
  elif [ -z "$found" ]; then
    echo "::error::The $target binary holds no release marker, so it is not stamped $tag."
    exit 1
  else
    echo "::error::The $target binary is stamped $found, not $tag."
    exit 1
  fi
fi
