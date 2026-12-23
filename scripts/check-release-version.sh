#!/bin/sh
# Checks that a release `tiles` binary is the tagged release (ADR-025,
# ADR-183). A binary built for the runner's own target runs, and
# `tiles --version` must print `tiles <version>`. A binary cross-built for
# another architecture, aarch64-apple-darwin on an Intel runner, cannot run
# there, so its bytes must hold the version instead: the build sets
# TILES_VERSION, which `--version` prints after `tiles `. That is the weaker
# check; the other target's binary, built in the same run with the same
# command, still runs.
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
elif LC_ALL=C grep -q -a -F -e "$version" "$binary"; then
  echo "A $target binary cannot run on this $host runner; it holds the version $version, which tiles --version prints."
else
  echo "::error::The $target binary does not hold the version $version, so tiles --version would not print the tag $tag."
  exit 1
fi
