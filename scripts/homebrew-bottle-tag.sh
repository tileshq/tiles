#!/bin/sh
# Prints the macOS codename the release's Homebrew bottles are tagged with
# (ADR-136), for the release workflow's secret-free `bottle-tag` job: the
# oldest entry in the runner's Homebrew MacOSVersion::SYMBOLS that is macOS 11
# (Big Sur, the first release with an arm64 bottle tag) or newer and, when the
# runner's Homebrew defines HOMEBREW_MACOS_OLDEST_ALLOWED, no older than that.
# `brew ruby` only prints that floor (`oldest-allowed <version>`, or
# `oldest-allowed none`) and the `<codename> <version>` pairs; the choice is
# made here. Homebrew missing from PATH, a failing `brew ruby`, output it
# cannot read or no supported entry fail loudly, so a release never ships a
# retired tag.
#
#   sh scripts/homebrew-bottle-tag.sh
set -eu
brew_bin="$(command -v brew 2>/dev/null || true)"
[ -n "$brew_bin" ] || { echo "homebrew-bottle-tag: Homebrew (brew) is not on PATH; cannot read MacOSVersion::SYMBOLS" >&2; exit 1; }

if ! symbols="$(HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ENV_HINTS=1 "$brew_bin" ruby -e 'require "macos_version"; oldest = defined?(HOMEBREW_MACOS_OLDEST_ALLOWED) ? HOMEBREW_MACOS_OLDEST_ALLOWED : ENV["HOMEBREW_MACOS_OLDEST_ALLOWED"]; puts "oldest-allowed #{oldest.nil? ? "none" : oldest}"; MacOSVersion::SYMBOLS.each { |k, v| puts "#{k} #{v}" }')"; then
  echo "homebrew-bottle-tag: brew ruby failed; cannot read MacOSVersion::SYMBOLS" >&2
  exit 1
fi

# The floor is macOS 11 or Homebrew's oldest allowed macOS, whichever is newer.
# Versions compare by major, then minor.
if ! codename="$(printf '%s\n' "$symbols" | awk '
  $1 == "oldest-allowed" {
    if (NF != 2 || floors++ || ($2 != "none" && $2 !~ /^[0-9]+(\.[0-9]+)*$/)) { bad = 1; exit }
    if ($2 != "none") { n = split($2, part, "."); oldest_major = part[1] + 0; oldest_minor = n > 1 ? part[2] + 0 : 0 }
    next
  }
  NF != 2 || $1 !~ /^[a-z][a-z0-9_]*$/ || $2 !~ /^[0-9]+(\.[0-9]+)*$/ { bad = 1; exit }
  $1 ~ /^arm64_/ { next }
  { count++; name[count] = $1; n = split($2, part, "."); major[count] = part[1] + 0; minor[count] = n > 1 ? part[2] + 0 : 0 }
  END {
    if (bad || floors != 1) exit 1
    floor_major = 11; floor_minor = 0
    if (oldest_major > floor_major || (oldest_major == floor_major && oldest_minor > floor_minor)) {
      floor_major = oldest_major; floor_minor = oldest_minor
    }
    for (i = 1; i <= count; i++) {
      if (major[i] < floor_major || (major[i] == floor_major && minor[i] < floor_minor)) continue
      if (best == "" || major[i] < best_major || (major[i] == best_major && minor[i] < best_minor)) {
        best = name[i]; best_major = major[i]; best_minor = minor[i]
      }
    }
    print best
  }
')"; then
  echo "homebrew-bottle-tag: could not read Homebrew MacOSVersion::SYMBOLS output: $symbols" >&2
  exit 1
fi
case "$codename" in
  "" | arm64_* | [!a-z]* | *[!a-z0-9_]*)
    echo "homebrew-bottle-tag: Homebrew MacOSVersion::SYMBOLS lists no supported macOS 11 or newer codename" >&2
    exit 1
    ;;
esac
printf '%s\n' "$codename"
