#!/bin/sh
# Prints the macOS codename the release's Homebrew bottles are tagged with
# (ADR-136), for the release workflow's secret-free `bottle-tag` job: the
# oldest entry in the runner's Homebrew MacOSVersion::SYMBOLS that is macOS 11
# (Big Sur, the first release with an arm64 bottle tag) or newer and, when the
# runner's Homebrew defines HOMEBREW_MACOS_OLDEST_ALLOWED, no older than that.
# `brew ruby` only prints that floor (`oldest-allowed <version>`, or
# `no-oldest-allowed` when unset) and the `<codename> <version>` pairs; the
# choice is made here. Homebrew missing from PATH, a failing `brew ruby`, output
# it cannot read or no supported entry fail loudly, so a release never ships a
# retired tag.
#
#   sh scripts/homebrew-bottle-tag.sh
set -eu
brew_bin="$(command -v brew 2>/dev/null || true)"
[ -n "$brew_bin" ] || { echo "homebrew-bottle-tag: Homebrew (brew) is not on PATH; cannot read MacOSVersion::SYMBOLS" >&2; exit 1; }

if ! symbols="$(HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ENV_HINTS=1 "$brew_bin" ruby -e 'require "macos_version"; oldest = defined?(HOMEBREW_MACOS_OLDEST_ALLOWED) ? HOMEBREW_MACOS_OLDEST_ALLOWED : ENV["HOMEBREW_MACOS_OLDEST_ALLOWED"]; puts(oldest.nil? ? "no-oldest-allowed" : "oldest-allowed #{oldest}"); MacOSVersion::SYMBOLS.each { |k, v| puts "#{k} #{v}" }')"; then
  echo "homebrew-bottle-tag: brew ruby failed; cannot read MacOSVersion::SYMBOLS" >&2
  exit 1
fi

# The floor is macOS 11 or Homebrew's oldest allowed macOS, whichever is newer.
# Versions compare as Homebrew's Version#compare_version does: major, then
# minor, then patch, a missing part counting as 0. The floor must be a version
# MacOSVersion accepts (two or more digits, at most three parts) when defined;
# anything else stops the release, as MacOSVersion.new itself would.
status=0
codename="$(printf '%s\n' "$symbols" | awk '
  function before(a1, a2, a3, b1, b2, b3) {
    if (a1 != b1) return a1 < b1
    if (a2 != b2) return a2 < b2
    return a3 < b3
  }
  $0 == "no-oldest-allowed" {
    if (floors++) { bad = 1; exit }
    next
  }
  $1 == "oldest-allowed" {
    if (floors++) { bad = 1; exit }
    if ($0 !~ /^oldest-allowed [0-9][0-9]+(\.[0-9]+)?(\.[0-9]+)?$/) { bad_floor = $0; exit }
    has_oldest = 1
    n = split($2, part, ".")
    oldest_major = part[1] + 0; oldest_minor = n > 1 ? part[2] + 0 : 0; oldest_patch = n > 2 ? part[3] + 0 : 0
    next
  }
  NF != 2 || $1 !~ /^[a-z][a-z0-9_]*$/ || $2 !~ /^[0-9]+(\.[0-9]+)*$/ { bad = 1; exit }
  $1 ~ /^arm64_/ { next }
  {
    count++; name[count] = $1; n = split($2, part, ".")
    major[count] = part[1] + 0; minor[count] = n > 1 ? part[2] + 0 : 0; patch[count] = n > 2 ? part[3] + 0 : 0
  }
  END {
    if (bad_floor != "") { print bad_floor; exit 3 }
    if (bad || floors != 1) exit 1
    floor_major = 11; floor_minor = 0; floor_patch = 0
    if (has_oldest && before(floor_major, floor_minor, floor_patch, oldest_major, oldest_minor, oldest_patch)) {
      floor_major = oldest_major; floor_minor = oldest_minor; floor_patch = oldest_patch
    }
    for (i = 1; i <= count; i++) {
      if (before(major[i], minor[i], patch[i], floor_major, floor_minor, floor_patch)) continue
      if (best == "" || before(major[i], minor[i], patch[i], best_major, best_minor, best_patch)) {
        best = name[i]; best_major = major[i]; best_minor = minor[i]; best_patch = patch[i]
      }
    }
    print best
  }
')" || status=$?
case "$status" in
  0) ;;
  3)
    echo "homebrew-bottle-tag: Homebrew's oldest allowed macOS (HOMEBREW_MACOS_OLDEST_ALLOWED) is not a macOS version Homebrew accepts (two or more digits, at most three parts): '$codename'" >&2
    exit 1
    ;;
  *)
    echo "homebrew-bottle-tag: could not read Homebrew MacOSVersion::SYMBOLS output: $symbols" >&2
    exit 1
    ;;
esac
case "$codename" in
  "" | arm64_* | [!a-z]* | *[!a-z0-9_]*)
    echo "homebrew-bottle-tag: Homebrew MacOSVersion::SYMBOLS lists no supported macOS 11 or newer codename" >&2
    exit 1
    ;;
esac
printf '%s\n' "$codename"
