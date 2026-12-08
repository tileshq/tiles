#!/bin/sh
# Builds the two macOS Homebrew bottles a release ships (ADR-136), for the
# release workflow's `sign` job, after scripts/sign-macos.sh. Each release
# tarball is first checked against its hash, then repacked into Homebrew's
# keg layout (`tiles/<version>/bin/tiles`, `LICENSE`, `LICENSE-design`) with
# COPYFILE_DISABLE=1 so macOS writes no AppleDouble entries. The macOS bottle
# codename is read from Homebrew's MacOSVersion::SYMBOLS (oldest supported
# version) so releases never silently emit a retired tag; missing or
# unparseable symbols fail the build. Writes
# tiles-<version>.arm64_<codename>.bottle.tar.gz,
# tiles-<version>.<codename>.bottle.tar.gz and their .sha256 beside the
# tarballs.
#
#   sh scripts/bottle-macos.sh <dir holding the two tiles-<tag>-*.tar.gz> <tag>
set -eu
dir="${1:?usage: bottle-macos.sh <dir> <tag>}"
tag="${2:?usage: bottle-macos.sh <dir> <tag>}"
case "$tag" in
  v*) version="${tag#v}" ;;
  *) version= ;;
esac
case "$version" in
  *[!0-9.]* | .* | *. | *..* | *.*.*.* | "") version= ;;
  *.*.*) ;;
  *) version= ;;
esac
[ -n "$version" ] || { echo "bottle-macos: $tag is not a vX.Y.Z tag" >&2; exit 1; }

if [ -n "${TILES_HOMEBREW_MACOS_VERSION_RB:-}" ]; then
  macos_version_rb="$TILES_HOMEBREW_MACOS_VERSION_RB"
else
  brew_bin="$(command -v brew 2>/dev/null || true)"
  if [ -z "$brew_bin" ]; then
    for candidate in /opt/homebrew/bin/brew /usr/local/bin/brew; do
      if [ -x "$candidate" ]; then
        brew_bin="$candidate"
        break
      fi
    done
  fi
  [ -n "$brew_bin" ] || { echo "bottle-macos: Homebrew (brew) is not on PATH; cannot read MacOSVersion::SYMBOLS" >&2; exit 1; }
  brew_repo="$(HOMEBREW_NO_AUTO_UPDATE=1 "$brew_bin" --repository 2>/dev/null || true)"
  [ -n "$brew_repo" ] || { echo "bottle-macos: brew --repository failed; cannot locate Homebrew macos_version.rb" >&2; exit 1; }
  macos_version_rb="$brew_repo/Library/Homebrew/macos_version.rb"
fi
[ -f "$macos_version_rb" ] || { echo "bottle-macos: missing Homebrew macos_version.rb at $macos_version_rb" >&2; exit 1; }

codename="$(awk '
  function ver_lt(a, b,    na, nb, va, vb, n, i, xa, xb) {
    na = split(a, va, ".")
    nb = split(b, vb, ".")
    n = (na > nb ? na : nb)
    for (i = 1; i <= n; i++) {
      xa = (i <= na ? va[i] + 0 : 0)
      xb = (i <= nb ? vb[i] + 0 : 0)
      if (xa < xb) return 1
      if (xa > xb) return 0
    }
    return 0
  }
  /^[[:space:]]*SYMBOLS[[:space:]]*=[[:space:]]*\{/ { in_sym = 1; next }
  in_sym && /^[[:space:]]*\}/ { in_sym = 0; next }
  in_sym {
    line = $0
    sub(/#.*/, "", line)
    if (match(line, /^[[:space:]]*:?[a-z][a-z0-9_]*[[:space:]]*(=>|:)[[:space:]]*"[0-9]+(\.[0-9]+)*"/)) {
      tok = substr(line, RSTART, RLENGTH)
      gsub(/^[[:space:]]*:?/, "", tok)
      sym = tok
      sub(/[[:space:]]*(=>|:).*/, "", sym)
      ver = tok
      sub(/^[^"]*"/, "", ver)
      sub(/".*/, "", ver)
      if (sym !~ /^arm64_/ && (best == "" || ver_lt(ver, best_ver))) {
        best = sym
        best_ver = ver
      }
    }
  }
  END { if (best != "") print best }
' "$macos_version_rb")"
case "$codename" in
  "" | arm64_* | *[!a-z0-9_]*)
    echo "bottle-macos: could not read oldest supported macOS tag from MacOSVersion::SYMBOLS in $macos_version_rb" >&2
    exit 1
    ;;
esac

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

for pair in "aarch64-apple-darwin:arm64_$codename" "x86_64-apple-darwin:$codename"; do
  target="${pair%%:*}"
  bottle_tag="${pair##*:}"
  archive="tiles-$tag-$target.tar.gz"
  escaped="$(printf '%s' "$archive" | sed 's/\./\\./g')"
  [ -f "$dir/$archive" ] || { echo "bottle-macos: missing $archive" >&2; exit 1; }
  [ -f "$dir/$archive.sha256" ] || { echo "bottle-macos: missing $archive.sha256" >&2; exit 1; }
  if [ "$(wc -l < "$dir/$archive.sha256")" -ne 1 ] || ! grep -Eq "^[0-9a-f]{64} [ *]$escaped\$" "$dir/$archive.sha256"; then
    echo "bottle-macos: $archive.sha256 does not pin $archive" >&2
    exit 1
  fi
  ( cd "$dir" && shasum -a 256 -c "$archive.sha256" ) || { echo "bottle-macos: $archive does not match its hash" >&2; exit 1; }

  in_dir="$work/in-$target"
  mkdir -p "$in_dir"
  tar -xzf "$dir/$archive" -C "$in_dir" \
    "tiles-$tag-$target/tiles" \
    "tiles-$tag-$target/LICENSE" \
    "tiles-$tag-$target/LICENSE-design"

  src="$in_dir/tiles-$tag-$target"
  for name in tiles LICENSE LICENSE-design; do
    [ -f "$src/$name" ] && [ ! -L "$src/$name" ] || {
      echo "bottle-macos: $archive does not contain regular file tiles-$tag-$target/$name" >&2
      exit 1
    }
  done

  stage="$work/stage-$bottle_tag"
  keg="$stage/tiles/$version"
  mkdir -p "$keg/bin"
  chmod 0755 "$stage/tiles" "$keg" "$keg/bin"
  cp "$src/tiles" "$keg/bin/tiles"
  chmod 0755 "$keg/bin/tiles"
  cp "$src/LICENSE" "$keg/LICENSE"
  cp "$src/LICENSE-design" "$keg/LICENSE-design"
  chmod 0644 "$keg/LICENSE" "$keg/LICENSE-design"

  out="tiles-$version.$bottle_tag.bottle.tar.gz"
  COPYFILE_DISABLE=1 tar -czf "$work/$out" -C "$stage" tiles

  list="$work/list-$bottle_tag.txt"
  tar -tzf "$work/$out" > "$list"
  while IFS= read -r entry; do
    case "$entry" in
      tiles | tiles/ | "tiles/$version" | "tiles/$version/" | \
      "tiles/$version/bin" | "tiles/$version/bin/" | \
      "tiles/$version/bin/tiles" | \
      "tiles/$version/LICENSE" | \
      "tiles/$version/LICENSE-design") ;;
      *)
        echo "bottle-macos: unexpected entry \"$entry\" in $out" >&2
        exit 1
        ;;
    esac
  done < "$list"
  for required in "tiles/$version/bin/tiles" "tiles/$version/LICENSE" "tiles/$version/LICENSE-design"; do
    grep -qxF "$required" "$list" || {
      echo "bottle-macos: $out is missing $required" >&2
      exit 1
    }
  done
done

for bottle_tag in "arm64_$codename" "$codename"; do
  out="tiles-$version.$bottle_tag.bottle.tar.gz"
  mv "$work/$out" "$dir/$out"
  ( cd "$dir" && shasum -a 256 "$out" > "$out.sha256" && cat "$out.sha256" )
done
