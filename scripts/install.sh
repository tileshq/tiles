#!/bin/sh
# Installs the tiles binary from the GitHub releases of the repository named
# below (ADR-022, ADR-038). Downloads the tarball for this Mac, the release's SHA256SUMS and its
# signature SHA256SUMS.sig with curl over HTTPS, checks the signature against
# the release key pinned below with macOS's own ssh-keygen (ADR-056), checks
# the tarball against SHA256SUMS, and puts `tiles` in ~/.local/bin. It removes the quarantine flag a browser download carries from
# its own copy of the archive, the unpacked binary and the installed one, as
# tiles update does (ADR-032), and calls the install done only when the
# installed `tiles --version` prints a version. Run in a terminal, piped from
# curl included, it then runs `tiles setup`, which asks once before it
# changes anything (ADR-035); with no terminal it prints that next step. It
# prints one line per step, as tiles setup does (ADR-060), and ends with the
# one command that updates Tiles next time, tiles update.
#
# Run again, it reads the latest release's tag first, and when the tiles
# a terminal runs already is that release, no older copy waits in
# ~/.local/bin and Homebrew's tiles on PATH, if any, is that release too,
# with no copy of Tiles' own beside it, it says so in one line and stops:
# no brew, no download.
# Otherwise it updates the tiles in ~/.local/bin in place, and says from
# which version. When Homebrew has Tiles (brew install tileshq/tap/tiles),
# it installs nothing beside it: unless Homebrew's tiles already is the
# latest release, it brings Tiles' tap alone up to date and runs brew
# upgrade tileshq/tap/tiles with Homebrew's own auto-update off, then
# moves the older copy in ~/.local/bin aside, renamed tiles-<version>-old,
# so one tiles is left on PATH (ADR-178); a newer copy there, while
# Homebrew's tap is behind the release, stays. With TILES_BIN_DIR,
# TILES_ARCHIVE or a tag it installs that tiles in place, as before. It
# never needs gh.
#
#   curl -fsSL https://github.com/tileshq/tiles/releases/latest/download/install.sh | sh
#   sh install.sh            # latest release
#   sh install.sh v0.1.0     # one tag
#   TILES_ARCHIVE=~/Downloads/tiles-v0.1.0-aarch64-apple-darwin.tar.gz \
#   TILES_SUMS=~/Downloads/SHA256SUMS sh install.sh
#                            # an archive downloaded another way, with
#                            # SHA256SUMS.sig beside SHA256SUMS; without the
#                            # signature nothing installs
#   TILES_RELEASES_REPO=<owner>/<repo> sh install.sh
#                            # releases from another GitHub repository
set -eu
# The public half of the release key. The release job signs SHA256SUMS with
# its private half, a secret only the release workflow reads, so a party who
# can upload release files cannot replace a tarball and SHA256SUMS together
# (ADR-056). Releases from v0.3.0 sign with this key (ADR-124);
# docs/install.md prints the same key.
signing_key='ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICTAXI/S0IzAEta5wxbzyV/4h7hXUcz5Db8gD5OnKp5I tiles-release'
repo="${TILES_RELEASES_REPO:-${TILES_REPO:-tileshq/tiles}}"
releases="https://github.com/$repo/releases"
dest="${TILES_BIN_DIR:-$HOME/.local/bin}"
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  *) echo "tiles: no release build for $(uname -s) $(uname -m); Tiles ships for macOS on Apple Silicon and Intel" >&2; exit 1 ;;
esac
work="$(mktemp -d)"
new=
trap 'rm -rf "$work"; if [ -n "$new" ]; then rm -f "$new"; fi' EXIT
# A green check, yellow ! or dim dot in a terminal with NO_COLOR unset;
# otherwise the same words with no mark.
if [ -t 1 ] && [ -z "${NO_COLOR+set}" ]; then
  done_mark="$(printf '\033[32m\342\234\223\033[0m ')"
  note_mark="$(printf '\033[33m!\033[0m ')"
  pending_mark="$(printf '\033[2m\302\267\033[0m ')"
else
  done_mark=
  note_mark=
  pending_mark=
fi
step() { # <mark> <label> <state>
  printf '  %s%-9s  (%s)\n' "$1" "$2" "$3"
}
quarantine=com.apple.quarantine
# Removes the quarantine flag from the file itself, never through a symlink
# (xattr -s); a file without one is left as it is.
unquarantine() {
  if xattr -s -p "$quarantine" "$1" >/dev/null 2>&1; then
    xattr -s -d "$quarantine" "$1" || { echo "tiles: cannot remove the $quarantine flag from $1; not installed" >&2; exit 1; }
  fi
}
tag="${1:-}"
# Whether a tag or an archive names the release, which may be older.
named="$tag${TILES_ARCHIVE:-}"
# The version a tiles prints, from `tiles 0.3.0`, or `tiles 0.1.2 (intent
# schema 1)` from an earlier release; empty for a file that is not a tiles.
# Its input is /dev/null, never the pipe this script may be read from.
version_of() { # <tiles>
  "$1" --version 2>/dev/null < /dev/null | sed -n '1s/^tiles \([A-Za-z0-9.+_-]*\).*/\1/p'
}
# Whether version $1 is newer than version $2, each X.Y.Z.
newer() { # <a> <b>
  awk -v a="$1" -v b="$2" 'BEGIN { split(a, x, "."); split(b, y, "."); for (i = 1; i <= 3; i++) { if (x[i] + 0 > y[i] + 0) exit 0; if (x[i] + 0 < y[i] + 0) exit 1 } exit 1 }'
}
# Next time, one command updates Tiles, however it was installed.
next_time() {
  echo "Next time: tiles update"
}
# $1 when it is a tag: v, a digit, then letters, digits, dots and dashes
# only, so it names no other path; else nothing.
checked_tag() { # <tag>
  case "$1" in
    v[0-9]*) case "$1" in *[!A-Za-z0-9.-]*) ;; *) printf '%s' "$1" ;; esac ;;
  esac
}
# With no tag and no archive named, the latest release's tag is read first,
# once, from where <releases>/latest redirects (.../tag/<tag>), before brew
# or a download runs. unread says the read failed.
latest=
unread=
if [ -z "$named" ]; then
  if command -v curl >/dev/null && latest="$(curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL -o /dev/null -w '%{url_effective}' "$releases/latest" < /dev/null)"; then
    latest="$(checked_tag "${latest##*/}")"
  else
    latest=
    unread=yes
  fi
fi
want="${latest#v}"
# Already that release, nothing changes: the tiles a terminal runs (with
# TILES_BIN_DIR, the one there) prints its version, and the copy in $dest,
# if there is one, prints it too, so there is no older copy to move aside
# or update. Without TILES_BIN_DIR, Homebrew's tiles, when its bin is on
# PATH, must print it too and the copy in $dest must be absent or be
# Homebrew's own, or Homebrew is upgraded or kept below and is the one
# tiles left (ADR-178). It is found without running brew: <prefix>/bin/tiles
# linked into <prefix>/Cellar/tiles, for the prefix of the brew on PATH,
# /opt/homebrew and /usr/local. One line, then stop: no brew and no
# download.
if [ -n "$want" ]; then
  if [ -n "${TILES_BIN_DIR:-}" ]; then
    at="$dest/tiles"
  else
    at="$(command -v tiles 2>/dev/null || true)"
  fi
  brewed_at=
  if [ -z "${TILES_BIN_DIR:-}" ]; then
    for b in "$(command -v brew 2>/dev/null || true)" /opt/homebrew/bin/brew /usr/local/bin/brew; do
      p="${b%/bin/brew}"
      [ -n "$b" ] && [ "$p" != "$b" ] || continue
      case ":$PATH:" in *":$p/bin:"*) ;; *) continue ;; esac
      case "$(readlink "$p/bin/tiles" 2>/dev/null || true)" in
        ../Cellar/tiles/*|"$p"/Cellar/tiles/*) ;;
        *) continue ;;
      esac
      brewed_at="$p/bin/tiles"
      break
    done
  fi
  current=
  if [ -n "$at" ] && [ "$(version_of "$at")" = "$want" ]; then
    if [ -n "$brewed_at" ]; then
      [ "$(version_of "$brewed_at")" = "$want" ] && { [ ! -e "$dest/tiles" ] || [ "$dest/tiles" -ef "$brewed_at" ]; } && current=yes
    else
      { [ ! -e "$dest/tiles" ] || [ "$(version_of "$dest/tiles")" = "$want" ]; } && current=yes
    fi
  fi
  if [ -n "$current" ]; then
    echo "tiles at $at is already $want, the latest release; nothing to do"
    exit 0
  fi
fi
# Homebrew keeps the tiles it installed (ADR-178). When it has Tiles, its
# bin is on PATH, and no folder, archive or tag says to install one of
# Tiles' own, it is upgraded with brew, and Tiles' own copy in $dest, which
# would shadow it or sit beside it, is moved aside: renamed, never deleted,
# only a file of the user's that prints a tiles version no newer than
# Homebrew's. A newer one stays: Homebrew's tap is behind the release, and
# setup runs with the tiles a terminal runs. With Homebrew's bin off PATH a
# terminal does not run Homebrew's tiles, so the tiles in $dest is updated
# in place, as tiles update does.
# brew upgrade tileshq/tap/tiles with Homebrew's own auto-update off, once
# Tiles' tap alone is up to date: git fast-forwards that one clone to its
# remote, and nothing else, so no other tap, no Homebrew file and no
# formula list is fetched or changed. A tap that cannot fast-forward (a
# commit of the user's own, no network, no git) is left as it was, and brew
# upgrades as it always does, auto-update included.
brew_upgrade() {
  tap="$("$brew" --repository 2>/dev/null < /dev/null)/Library/Taps/tileshq/homebrew-tap"
  if [ -d "$tap/.git" ] && command -v git >/dev/null && GIT_TERMINAL_PROMPT=0 git -C "$tap" pull --quiet --ff-only --no-rebase < /dev/null > /dev/null 2>&1; then
    HOMEBREW_NO_AUTO_UPDATE=1 "$brew" upgrade tileshq/tap/tiles < /dev/null
  else
    "$brew" upgrade tileshq/tap/tiles < /dev/null
  fi
}
brew=
if [ -z "${TILES_ARCHIVE:-}" ] && [ -z "${TILES_BIN_DIR:-}" ] && [ -z "$tag" ]; then
  for b in "$(command -v brew 2>/dev/null || true)" /opt/homebrew/bin/brew /usr/local/bin/brew; do
    [ -n "$b" ] && [ -x "$b" ] || continue
    cellar="$("$b" --cellar 2>/dev/null < /dev/null)" || cellar=
    [ -n "$cellar" ] && [ -d "$cellar/tiles" ] || continue
    prefix="$("$b" --prefix 2>/dev/null < /dev/null)" || prefix=
    case ":$PATH:" in
      *":$prefix/bin:"*) brew="$b"; break ;;
    esac
  done
fi
if [ -n "$brew" ]; then
  brewed="$("$brew" --prefix 2>/dev/null < /dev/null)/bin/tiles"
  echo "Tiles install"
  if [ -n "$want" ] && [ "$(version_of "$brewed")" = "$want" ]; then
    step "$done_mark" Homebrew "has Tiles $want, the latest release; no brew upgrade needed"
  else
    step "$done_mark" Homebrew "has Tiles; running brew upgrade tileshq/tap/tiles"
    brew_upgrade || {
      echo "tiles: brew upgrade tileshq/tap/tiles failed; nothing else was changed. Fix what brew printed above and run this script again, or set TILES_BIN_DIR to install a copy of your own" >&2
      exit 1
    }
  fi
  version="$(version_of "$brewed")"
  [ -n "$version" ] || { echo "tiles: $brewed printed no version after brew upgrade tileshq/tap/tiles" >&2; exit 1; }
  step "$done_mark" Tiles "Homebrew's $brewed, tiles $version"
  setup_with="$brewed"
  lag=
  if [ -f "$dest/tiles" ] && [ ! -L "$dest/tiles" ] && [ -O "$dest/tiles" ]; then
    old="$(version_of "$dest/tiles")"
    if [ -n "$old" ] && newer "$old" "$version"; then
      lag=yes
      setup_with="$dest/tiles"
      step "$note_mark" "Your copy" "$dest/tiles, tiles $old, is left: Homebrew's tiles, $version, is behind it; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has $old"
    elif [ -n "$old" ]; then
      to="$dest/tiles-$old-old"
      n=2
      while [ -e "$to" ] || [ -L "$to" ]; do
        if [ "$n" -gt 9 ]; then to=; break; fi
        to="$dest/tiles-$old-old-$n"
        n=$((n + 1))
      done
      if [ -n "$to" ] && mv -n "$dest/tiles" "$to" && [ ! -e "$dest/tiles" ]; then
        step "$done_mark" "Old copy" "moved $dest/tiles, tiles $old, aside to $to"
      else
        step "$note_mark" "Old copy" "$dest/tiles, tiles $old, is still there; move it aside: mv -n $dest/tiles $dest/tiles-$old-old"
      fi
    fi
  fi
  runs="$(command -v tiles 2>/dev/null || true)"
  if [ -n "$lag" ] && [ "$runs" = "$dest/tiles" ]; then
    step "$done_mark" PATH "a terminal runs $dest/tiles, tiles $old"
  elif [ -n "$lag" ]; then
    [ -z "$runs" ] || setup_with="$runs"
    step "$note_mark" PATH "a terminal runs ${runs:-no tiles}, not $dest/tiles, tiles $old; Homebrew's tiles, $version, is behind it; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has $old"
  elif [ "$runs" = "$brewed" ]; then
    step "$done_mark" PATH "a terminal runs $brewed; open a new tab, or run hash -r, so a shell forgets the old one"
  elif [ -n "$runs" ]; then
    step "$note_mark" PATH "a terminal runs $runs, not $brewed; tiles doctor says what to move"
  fi
  if [ -t 0 ] && [ -t 1 ]; then
    echo
    "$setup_with" setup
  elif [ -t 1 ] && (: < /dev/tty) 2>/dev/null; then
    echo
    "$setup_with" setup < /dev/tty
  else
    echo "Next: run tiles setup, which sets Tiles up for every harness it finds after one question."
  fi
  next_time
  exit 0
fi
if [ -n "${TILES_ARCHIVE:-}" ]; then
  [ -n "${TILES_SUMS:-}" ] || { echo "tiles: set TILES_SUMS to the release's SHA256SUMS file" >&2; exit 1; }
  sig="$TILES_SUMS.sig"
  [ -f "$sig" ] || { echo "tiles: no signature $sig for $TILES_SUMS; download SHA256SUMS.sig from the same release beside it; not installed" >&2; exit 1; }
  cp "$TILES_ARCHIVE" "$work/"
  cp "$TILES_SUMS" "$work/SHA256SUMS"
  cp "$sig" "$work/SHA256SUMS.sig"
  from_label=Archive
  from_state="from TILES_ARCHIVE"
else
  command -v curl >/dev/null || { echo "tiles: curl is not installed; download the archive, SHA256SUMS and SHA256SUMS.sig from the release page and set TILES_ARCHIVE and TILES_SUMS" >&2; exit 1; }
  # HTTPS only, failing on an HTTP error rather than saving its page.
  fetch() { # <url> <file>
    curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL -o "$2" "$1" || {
      echo "tiles: cannot download $1; check the network and run this script again, or download the archive, SHA256SUMS and SHA256SUMS.sig from the release page and set TILES_ARCHIVE and TILES_SUMS" >&2
      exit 1
    }
  }
  if [ -z "$tag" ]; then
    # The latest release's tag, read above.
    [ -z "$unread" ] || {
      echo "tiles: cannot read the latest release at $releases/latest; check the network and run this script again, or download the archive, SHA256SUMS and SHA256SUMS.sig from the release page and set TILES_ARCHIVE and TILES_SUMS" >&2
      exit 1
    }
    tag="$latest"
  fi
  tag="$(checked_tag "$tag")"
  [ -n "$tag" ] || { echo "tiles: no release tag to install; name one such as v0.1.0" >&2; exit 1; }
  fetch "$releases/download/$tag/tiles-$tag-$target.tar.gz" "$work/tiles-$tag-$target.tar.gz"
  fetch "$releases/download/$tag/SHA256SUMS" "$work/SHA256SUMS"
  curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL -o "$work/SHA256SUMS.sig" "$releases/download/$tag/SHA256SUMS.sig" || {
    echo "tiles: cannot download $releases/download/$tag/SHA256SUMS.sig, the signature of SHA256SUMS, so its checksums cannot be trusted; not installed" >&2
    exit 1
  }
  from_label=Download
  from_state="$tag"
fi
# SHA256SUMS counts only once the release key's signature over it checks out.
command -v ssh-keygen >/dev/null || { echo "tiles: ssh-keygen is not on PATH, so the signature of SHA256SUMS cannot be checked; not installed" >&2; exit 1; }
printf 'tiles-release namespaces="tiles-release" %s\n' "$signing_key" > "$work/allowed_signers"
ssh-keygen -Y verify -f "$work/allowed_signers" -I tiles-release -n tiles-release -s "$work/SHA256SUMS.sig" < "$work/SHA256SUMS" > /dev/null 2>&1 || {
  echo "tiles: SHA256SUMS is not signed by the Tiles release key; not installed" >&2
  exit 1
}
# The list starts here, so a refusal above stays one line (ADR-056).
echo "Tiles install"
step "$done_mark" "$from_label" "$from_state"
step "$done_mark" Signature "matches the release key"
archive="$(cd "$work" && ls tiles-*-"$target".tar.gz)"
unquarantine "$work/$archive"
( cd "$work" && grep " $archive\$" SHA256SUMS | shasum -a 256 -c - ) >/dev/null 2>&1 || { echo "tiles: $archive does not match SHA256SUMS; not installed" >&2; exit 1; }
step "$done_mark" Checksum "matches SHA256SUMS"
tar -xzf "$work/$archive" -C "$work"
unquarantine "$work/${archive%.tar.gz}/tiles"
mkdir -p "$dest"
# A tiles already here is updated in place; the step says from which version.
# The new one is written beside it under a temporary name and must run and
# print the release's version before one rename puts it over the old one, so
# a binary that does not run, a full disk or an interrupted copy leaves the
# old tiles as it was (ADR-178). A tiles newer than the latest release is
# kept as it is; an older release a tag or an archive names is installed,
# and the step says it went back.
before=
if [ -f "$dest/tiles" ]; then before="$(version_of "$dest/tiles")"; fi
want="${archive#tiles-v}"
want="${want%-"$target".tar.gz}"
if [ -n "$before" ] && [ -z "$named" ] && newer "$before" "$want"; then
  step "$done_mark" Tiles "kept $dest/tiles, tiles $before, newer than the latest release $want; nothing was replaced"
else
  new="$dest/.tiles.new.$$"
  kept() {
    rm -f "$new"
    if [ -e "$dest/tiles" ]; then echo "tiles: $dest/tiles is kept as it was" >&2; fi
  }
  install -m 0755 "$work/${archive%.tar.gz}/tiles" "$new" || { kept; echo "tiles: cannot write $new; free some space, or set TILES_BIN_DIR to a folder you can write, and run this script again" >&2; exit 1; }
  unquarantine "$new"
  # A binary macOS stops prints nothing: Gatekeeper kills an unsigned one, and
  # endpoint security software on a managed laptop may delete it.
  if ! version="$("$new" --version 2>/dev/null < /dev/null)" || [ -z "$version" ]; then
    if [ -e "$new" ]; then
      echo "tiles: the new tiles did not run and printed no version, so Tiles is not installed" >&2
    else
      echo "tiles: the new tiles was removed as soon as it was written, so Tiles is not installed" >&2
    fi
    kept
    echo "tiles: macOS Gatekeeper or the laptop's endpoint security software most likely stopped it. Open System Settings > Privacy & Security; if it names tiles, choose Open Anyway and run this script again. On a managed laptop, ask IT to allow tiles." >&2
    exit 1
  fi
  got="$(printf '%s\n' "$version" | sed -n '1s/^tiles \([A-Za-z0-9.+_-]*\).*/\1/p')"
  if [ "$got" != "$want" ]; then
    kept
    echo "tiles: the new tiles printed version ${got:-none}, not the release's $want, so Tiles is not installed" >&2
    exit 1
  fi
  mv -f "$new" "$dest/tiles" || { kept; echo "tiles: cannot put the new tiles in $dest; set TILES_BIN_DIR to a folder you can write, and run this script again" >&2; exit 1; }
  if [ -n "$before" ] && newer "$before" "$got"; then
    step "$done_mark" Tiles "downgraded $dest/tiles from $before to $got, the older release you named"
  elif [ -n "$before" ]; then
    step "$done_mark" Tiles "updated $dest/tiles from $before, $version"
  else
    step "$done_mark" Tiles "installed $dest/tiles, $version"
  fi
fi
# Piped from curl, the script's stdin is the pipe, so tiles setup reads its
# one question from the terminal at /dev/tty when stdout is a terminal and
# /dev/tty opens (ADR-059).
if [ -t 0 ] && [ -t 1 ]; then
  setup=terminal
elif [ -t 1 ] && (: < /dev/tty) 2>/dev/null; then
  setup=tty
else
  setup=
fi
# With the folder off PATH, a tiles setup run next offers to add it for
# the shells it wires, zsh, bash and fish, so the step only says so.
# Otherwise the hint names the startup file of the user's shell: a login
# bash, as a Mac terminal starts it, reads the first of its three login
# files that exists. A shell Tiles does not know gets no file name.
case "${SHELL:-}" in
  */zsh|*/bash|*/fish) wired=yes ;;
  *) wired= ;;
esac
case ":$PATH:" in
  *":$dest:"*) ;;
  *)
    if [ -n "$setup" ] && [ -n "$wired" ]; then
      step "$pending_mark" PATH "$dest is not on PATH yet; tiles setup below offers to add it"
    else
      case "${SHELL:-}" in
        */zsh) how="echo 'export PATH=\"$dest:\$PATH\"' >> ~/.zshrc" ;;
        */bash)
          rc='~/.bash_profile'
          for f in .bash_profile .bash_login .profile; do
            if [ -e "$HOME/$f" ]; then rc="~/$f"; break; fi
          done
          how="echo 'export PATH=\"$dest:\$PATH\"' >> $rc" ;;
        */fish) how="fish_add_path '$dest'" ;;
        *) how= ;;
      esac
      if [ -n "$how" ]; then
        step "$note_mark" PATH "add $dest to PATH, for example: $how"
      else
        step "$note_mark" PATH "add $dest to PATH in your shell's startup file"
      fi
    fi ;;
esac
if [ "$setup" = terminal ]; then
  echo
  "$dest/tiles" setup
elif [ "$setup" = tty ]; then
  echo
  "$dest/tiles" setup < /dev/tty
else
  echo "Next: run tiles setup, which sets Tiles up for every harness it finds after one question."
fi
next_time
