#!/bin/sh
# Fails unless a release `tiles` binary is built for the one architecture its
# target names (ADR-183): `lipo -info` must call it a thin binary of that
# architecture and `file` a 64-bit Mach-O executable of it. The release
# cross-builds aarch64-apple-darwin on an Intel runner, where a build that
# quietly took the runner's own target would otherwise ship an x86_64 binary
# as the Apple Silicon one.
#
#   sh scripts/check-binary-arch.sh <binary> <target>
set -eu
usage="usage: check-binary-arch.sh <binary> <target>"
binary="${1:?$usage}"
target="${2:?$usage}"
case "$target" in
  aarch64-apple-darwin) want=arm64 ;;
  x86_64-apple-darwin) want=x86_64 ;;
  *) echo "check-binary-arch: $target is not a macOS release target" >&2; exit 1 ;;
esac
[ -f "$binary" ] || { echo "check-binary-arch: no file $binary" >&2; exit 1; }

info="$(lipo -info "$binary")"
echo "lipo -info: $info"
case "$info" in
  "Non-fat file: $binary is architecture: $want") ;;
  *) echo "check-binary-arch: lipo -info does not call $binary a thin $want binary, which $target needs" >&2; exit 1 ;;
esac

kind="$(file -b "$binary")"
echo "file: $kind"
case "$kind" in
  "Mach-O 64-bit executable $want" | "Mach-O 64-bit executable $want "*) ;;
  *) echo "check-binary-arch: file does not call $binary a 64-bit Mach-O $want executable, which $target needs" >&2; exit 1 ;;
esac
echo "$binary is a $want binary, as $target needs."
