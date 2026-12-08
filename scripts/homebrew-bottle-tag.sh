#!/bin/sh
# Prints the macOS codename the release's Homebrew bottles are tagged with
# (ADR-136), for the release workflow's secret-free `bottle-tag` job: the
# oldest entry in the runner's Homebrew MacOSVersion::SYMBOLS that is macOS 11
# (Big Sur, the first release with an arm64 bottle tag) or newer and, when the
# runner's Homebrew defines HOMEBREW_MACOS_OLDEST_ALLOWED, no older than that.
# Homebrew missing from PATH, a failing `brew ruby`, output it cannot read or
# no supported entry fail loudly, so a release never ships a retired tag.
#
#   sh scripts/homebrew-bottle-tag.sh
set -eu
brew_bin="$(command -v brew 2>/dev/null || true)"
[ -n "$brew_bin" ] || { echo "homebrew-bottle-tag: Homebrew (brew) is not on PATH; cannot read MacOSVersion::SYMBOLS" >&2; exit 1; }

if ! symbols="$(HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ENV_HINTS=1 "$brew_bin" ruby -e 'require "macos_version"; oldest = defined?(HOMEBREW_MACOS_OLDEST_ALLOWED) ? HOMEBREW_MACOS_OLDEST_ALLOWED : ENV["HOMEBREW_MACOS_OLDEST_ALLOWED"]; floor = MacOSVersion.new(oldest.to_s) if oldest; MacOSVersion::SYMBOLS.each { |k, v| puts "#{k} #{v}" unless floor && MacOSVersion.new(v) < floor }')"; then
  echo "homebrew-bottle-tag: brew ruby failed; cannot read MacOSVersion::SYMBOLS" >&2
  exit 1
fi

if ! codename="$(printf '%s\n' "$symbols" | awk '
  NF != 2 || $1 !~ /^[a-z][a-z0-9_]*$/ || $2 !~ /^[0-9]+(\.[0-9]+)*$/ { bad = 1; exit }
  $1 ~ /^arm64_/ { next }
  {
    n = split($2, part, ".")
    major = part[1] + 0
    minor = n > 1 ? part[2] + 0 : 0
    if (major < 11) next
    if (best == "" || major < best_major || (major == best_major && minor < best_minor)) {
      best = $1; best_major = major; best_minor = minor
    }
  }
  END { if (bad) exit 1; print best }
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
