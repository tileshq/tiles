#!/bin/sh
# Installs the tiles binary from the GitHub releases of the repository named
# below (ADR-022, ADR-038). Downloads the tarball for this Mac, the release's SHA256SUMS and its
# signature SHA256SUMS.sig with curl over HTTPS, checks the signature against
# the release key pinned below with macOS's own ssh-keygen (ADR-056), checks
# the tarball against SHA256SUMS, and puts `tiles` in ~/.local/bin. It removes the quarantine flag a browser download carries from
# its own copy of the archive, the unpacked binary and the installed one, as
# tiles update does (ADR-032), and calls the install done only when the
# installed `tiles --version` prints a version. Then it runs `tiles setup
# --auto`, which sets Tiles up for every coding tool and shell it finds,
# asks nothing, reads nothing and prints one line of what it set up
# (ADR-185). It prints one line per step, as tiles setup does (ADR-060), and
# ends with the one command that updates Tiles next time, tiles update.
#
# Run again, it reads the latest release's tag first, and when the tiles
# a terminal runs already is that release, no older copy waits in
# ~/.local/bin and Homebrew's tiles on PATH, if any, is that release too,
# with no copy of Tiles' own beside it, it says so in one line and stops:
# no brew, no download, no setup.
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
# The nightly track: `sh -s nightly` reads the release list once from
# api.github.com and installs the newest published build, a nightly or a
# newer release, in place; a nightly's tag, vX.Y.Z-nightly.<date>.<run>,
# does the same for that build. A nightly's SHA256SUMS is signed with the
# nightly key pinned below, under its own namespace, so the release key
# never accepts one and the nightly key never a release. Either way it
# writes `nightly` to update-track in Tiles' state folder, so that tiles
# update stays on the nightly track.
#
#   curl -fsSL https://github.com/tileshq/tiles/releases/latest/download/install.sh | sh
#   sh install.sh            # latest release
#   sh install.sh v0.1.0     # one tag
#   sh install.sh nightly    # the newest build, on the nightly track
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
# The public half of the nightly key, which signs only nightly builds, under
# the namespace tiles-nightly. Its private half is a secret only the
# nightly release job reads. Empty, no nightly checks out.
nightly_signing_key='ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK3n2V446qtJx+cYp2l9dWJwbU/20OiYdtt0GCR7LoIK tiles-nightly'
repo="${TILES_RELEASES_REPO:-${TILES_REPO:-tileshq/tiles}}"
# The longest curl may take to connect, in seconds, as tiles update's
# CONNECT_SECS: offline, a read fails then rather than at curl's own limit.
connect_secs=10
# The longest a small read may take in all, in seconds: the latest
# release's redirect, SHA256SUMS and its signature. Each is a few KB, so one
# that takes longer is a server trickling it, not a slow link. The release
# list and the archive have no such limit.
meta_secs=120
# A transfer slower than slow_bytes a second for slow_secs seconds stops,
# as tiles update's SLOW_BYTES and SLOW_SECS: one that has stalled fails
# then. The release list and the archive rely on this alone, so a slow but
# steady link finishes them.
slow_bytes=1024
slow_secs=30
# Every curl here reads the user's ~/.curlrc, so a proxy or a certificate a
# network needs is used, but says --no-insecure and --no-include, as tiles
# update's does: a curlrc cannot take the certificate check off, or write
# the headers into a downloaded file.
# Most requests the read of the latest release makes: one, and one more for
# each renamed repository's redirect to its new releases/latest.
max_hops=5
# The longest git pull in Tiles' tap may take, in seconds, as tiles
# update's TAP_PULL: past it the pull is stopped and brew upgrades as it
# always does.
tap_secs=60
# The longest the tap pull, sent TERM at that limit or on an interruption,
# has to end with what it started, in seconds, as tiles update's TAP_PULL_GRACE:
# past it what is left of them is sent KILL.
tap_grace=2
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
# Stopped by INT, HUP or TERM, it exits as a failed install does, through
# the EXIT trap above, which dash runs on no signal of its own; a new tiles
# still beside the old one means the old one was kept.
stopped() { # <exit status>
  if [ -n "$new" ] && [ -e "$new" ] && [ -e "$dest/tiles" ]; then echo "tiles: $dest/tiles is kept as it was" >&2; fi
  exit "$1"
}
trap 'stopped 129' HUP
trap 'stopped 130' INT
trap 'stopped 143' TERM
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
# (xattr -s); a file without one is left as it is. Fails, saying so, when
# the flag stays.
unquarantine() {
  if xattr -s -p "$quarantine" "$1" >/dev/null 2>&1; then
    xattr -s -d "$quarantine" "$1" || { echo "tiles: cannot remove the $quarantine flag from $1; not installed" >&2; return 1; }
  fi
}
tag="${1:-}"
# The version a tiles prints, from `tiles 0.4.0`, or from an earlier release
# `tiles 0.3.3 (chart schema 1)` or `tiles 0.3.1 (intent schema 1)`; empty
# for a file that is not a tiles.
# Its input is /dev/null, never the pipe this script may be read from.
version_of() { # <tiles>
  "$1" --version 2>/dev/null < /dev/null | sed -n '1s/^tiles \([A-Za-z0-9.+_-]*\).*/\1/p'
}
# Whether version $1 is newer than version $2, each X.Y.Z or a nightly's
# X.Y.Z-nightly.<date>.<run>, which is older than X.Y.Z and newer than
# every earlier nightly of it.
newer() { # <a> <b>
  awk -v a="$1" -v b="$2" 'function parts(v, p,   n) { n = index(v, "-nightly."); if (n) { split(substr(v, n + 9), q, "."); v = substr(v, 1, n - 1); p[4] = 0; p[5] = q[1]; p[6] = q[2] } else { p[4] = 1; p[5] = 0; p[6] = 0 } split(v, q, "."); p[1] = q[1]; p[2] = q[2]; p[3] = q[3] }
    BEGIN { parts(a, x); parts(b, y); for (i = 1; i <= 6; i++) { if (x[i] + 0 > y[i] + 0) exit 0; if (x[i] + 0 < y[i] + 0) exit 1 } exit 1 }'
}
# Next time, one command updates Tiles, however it was installed.
next_time() {
  echo "Next time: tiles update"
}
# Sets Tiles up with <tiles> for every coding tool and shell on this Mac,
# asking nothing (ADR-185). Its input is /dev/null, never the pipe this
# script may be read from, so nothing reads the keyboard. A tiles from
# before setup --auto, which an older tag or Homebrew's tap behind the
# release installs, runs setup --yes, which asks nothing either. A failed
# step's line says what to run, and the script goes on.
set_up() { # <tiles>
  if "$1" setup --help 2>/dev/null < /dev/null | grep -q -- --auto; then
    "$1" setup --auto < /dev/null || true
  else
    "$1" setup --yes < /dev/null || true
  fi
}
# $1 when it is a tag tiles update takes too: a release's vX.Y.Z or a
# nightly's vX.Y.Z-nightly.<8 digits>.<run>, each number of one to nine
# digits, so it names no other path; else nothing.
checked_tag() { # <tag>
  case "$1" in
    *[!A-Za-z0-9.-]*) ;;
    *) if printf '%s\n' "$1" | grep -Eqx 'v[0-9]{1,9}\.[0-9]{1,9}\.[0-9]{1,9}(-nightly\.[0-9]{8}\.[0-9]{1,9})?'; then printf '%s' "$1"; fi ;;
  esac
}
# The newest tag among a release list's, a release's vX.Y.Z or a nightly's
# vX.Y.Z-nightly.<8 digits>.<run>; any other tag is left out.
newest_tag() { # < list
  newest_tag_best=
  for t in $(tr ',{}' '\n\n\n' | sed -n 's/^ *"tag_name": *"\([^"]*\)" *$/\1/p'); do
    case "$t" in
      v[0-9]*.[0-9]*.[0-9]*-nightly.[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9].[0-9]*) ;;
      v[0-9]*.[0-9]*.[0-9]*) case "$t" in *-*) continue ;; esac ;;
      *) continue ;;
    esac
    [ "$(checked_tag "$t")" = "$t" ] || continue
    if [ -z "$newest_tag_best" ] || newer "${t#v}" "${newest_tag_best#v}"; then newest_tag_best="$t"; fi
  done
  printf '%s' "$newest_tag_best"
}
# `sh -s nightly`: the newest published build, by one read of the release
# list, newest first; GitHub lists no draft to a reader with no account.
track=
if [ "$tag" = nightly ]; then
  track=nightly
  command -v curl >/dev/null || { echo "tiles: curl is not installed, so the release list cannot be read" >&2; exit 1; }
  list="$(curl --proto '=https' --proto-redir '=https' --tlsv1.2 --no-insecure --no-include --connect-timeout "$connect_secs" --speed-limit "$slow_bytes" --speed-time "$slow_secs" -fsSL "https://api.github.com/repos/$repo/releases?per_page=30" < /dev/null)" || {
    echo "tiles: cannot read the release list of $repo; check the network and run this script again, or name a tag" >&2
    exit 1
  }
  tag="$(printf '%s\n' "$list" | newest_tag)"
  [ -n "$tag" ] || { echo "tiles: the release list of $repo names no release or nightly build" >&2; exit 1; }
fi
# A nightly with no nightly key pinned is refused in one line before any of
# its files is downloaded: its signature could not be checked. The
# install.sh on the nightly's own release page pins one.
no_nightly_key() { # <tag or archive> <tag>
  echo "tiles: $1 is a nightly build, and this install.sh pins no nightly key to check its signature with; not installed; the install.sh on its own release page pins one, so run curl -fsSL https://github.com/$repo/releases/download/$2/install.sh | sh -s $2, or run this install.sh with no tag for the latest release" >&2
  exit 1
}
case "$tag" in *-nightly.*) track=nightly; [ -n "$nightly_signing_key" ] || no_nightly_key "$tag" "$tag" ;; esac
# Whether a tag or an archive names the release, which may be older.
named="$tag${TILES_ARCHIVE:-}"
# The tag <releases>/latest redirects to (.../tag/<tag>), read from the
# redirect itself: one request that follows no redirect, even with a
# ~/.curlrc that says to (location), so the release's page, a whole HTML
# page, is never downloaded. A renamed repository's releases/latest redirects to
# its new one first, which is asked in turn, max_hops requests at most.
latest_tag() {
  latest_url="$releases/latest"
  latest_hops=0
  while [ "$latest_hops" -lt "$max_hops" ]; do
    latest_to="$(curl --proto '=https' --proto-redir '=https' --tlsv1.2 --no-insecure --no-include --connect-timeout "$connect_secs" --max-time "$meta_secs" --speed-limit "$slow_bytes" --speed-time "$slow_secs" -fsS --no-location -o /dev/null -w '%{redirect_url}' "$latest_url" < /dev/null)" || return 1
    case "$latest_to" in
      */releases/latest) latest_url="$latest_to"; latest_hops=$((latest_hops + 1)) ;;
      *) checked_tag "${latest_to##*/}"; return 0 ;;
    esac
  done
  return 1
}
# With no tag and no archive named, the latest release's tag is read first,
# once, before brew or a download runs. unread says the read failed.
latest=
unread=
if [ -z "$named" ]; then
  if command -v curl >/dev/null && latest="$(latest_tag)"; then
    :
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
# commit of the user's own, no network, no git), or whose pull takes longer
# than tap_secs, is left as it was, and brew upgrades as it always does,
# auto-update included. The pull's ssh, unless GIT_SSH_COMMAND, the tap's
# core.sshCommand or GIT_SSH names the user's own, is one that fails at
# once rather than ask for a passphrase or a host key, as tiles update's is.
brew_upgrade() {
  tap="$("$brew" --repository 2>/dev/null < /dev/null)/Library/Taps/tileshq/homebrew-tap"
  tap_ssh=
  if [ -z "${GIT_SSH_COMMAND+set}" ] && [ -z "${GIT_SSH+set}" ] && command -v git >/dev/null && ! git -C "$tap" config --get core.sshCommand < /dev/null > /dev/null 2>&1; then
    tap_ssh="GIT_SSH_COMMAND=ssh -o BatchMode=yes"
  fi
  if [ -d "$tap/.git" ] && command -v git >/dev/null && within_tap_secs env GIT_TERMINAL_PROMPT=0 ${tap_ssh:+"$tap_ssh"} git -C "$tap" pull --quiet --ff-only --no-rebase < /dev/null > /dev/null 2>&1; then
    HOMEBREW_NO_AUTO_UPDATE=1 "$brew" upgrade tileshq/tap/tiles < /dev/null
  else
    "$brew" upgrade tileshq/tap/tiles < /dev/null
  fi
}
# Runs a command in a process group of its own and waits tap_secs seconds
# at most for it: past that the whole group, git and the git fetch and ssh
# it started, is ended as tap_end says, and this fails, even when the
# command then exits 0, or has exited while a process it started runs on.
# A shell with no job control here runs it in its own group, and only the
# command is sent the signals. An INT, TERM or HUP while it runs, which a
# terminal sends to this script alone, ends the group the same way, and the
# script exits as the signal would: 130, 143 or 129.
within_tap_secs() { # <command...>
  tap_job= tap_dog= tap_group=
  rm -f "$work/tap-late" "$work/tap-reaped"
  trap 'tap_stopped 2' INT
  trap 'tap_stopped 15' TERM
  trap 'tap_stopped 1' HUP
  case "$-" in *m*) tap_m= ;; *) tap_m=yes; set -m 2>/dev/null || true ;; esac
  "$@" &
  tap_job=$!
  [ -z "$tap_m" ] || set +m
  # Not reaped yet, the command still leads a group of its own, if it got
  # one, which outlives it while a process it started runs.
  ! kill -0 -- -"$tap_job" 2>/dev/null || tap_group=yes
  tap_watch "$tap_secs"
  tap_dog=$!
  if wait "$tap_job"; then tap_done=0; else tap_done=1; fi
  : > "$work/tap-reaped"
  kill "$tap_dog" 2>/dev/null || true
  wait "$tap_dog" 2>/dev/null || true
  trap - INT TERM HUP
  [ ! -e "$work/tap-late" ] || tap_done=1
  return "$tap_done"
}
# Starts the tap pull's watchdog in the background: after <seconds>, unless
# sent TERM first, it notes the time-out and ends the pull as tap_end says,
# so the wait for the pull always ends.
tap_watch() { # <seconds>
  (
    tap_sleep=
    trap 'kill $tap_sleep 2>/dev/null; exit 0' TERM
    sleep "$1" &
    tap_sleep=$!
    wait "$tap_sleep"
    trap '' TERM
    : > "$work/tap-late"
    tap_end
  ) < /dev/null > /dev/null 2>&1 &
}
# Sends the tap pull <signal>: its process group, or the pull alone when it
# has no group of its own and is not reaped yet. Fails when nothing is left
# to send it to.
tap_signal() { # <signal>
  if [ -n "$tap_group" ]; then
    kill -"$1" -- -"$tap_job" 2>/dev/null
  else
    [ ! -e "$work/tap-reaped" ] && kill -"$1" "$tap_job" 2>/dev/null
  fi
}
# Ends the tap pull: TERM, so git removes its lock files, and CONT, so a
# stopped process gets it; then, once nothing is left of it or at most
# tap_grace seconds later, KILL to whatever is left, the pull's own
# processes included when the pull itself has exited.
tap_end() {
  tap_signal TERM || true
  tap_signal CONT || true
  tap_left="$tap_grace"
  while [ "$tap_left" -gt 0 ] && tap_signal 0; do
    sleep 1
    tap_left=$((tap_left - 1))
  done
  tap_signal KILL || true
}
# The script stopped by signal <number> while the tap pull runs: a
# watchdog with no time left ends the pull as at its time limit, the pull
# and both watchdogs are reaped, and the script exits. Another signal
# meanwhile does not cut that short.
tap_stopped() { # <number>
  trap '' INT TERM HUP
  if [ -n "$tap_job" ]; then
    tap_first="$tap_dog"
    [ -z "$tap_first" ] || kill "$tap_first" 2>/dev/null || true
    tap_watch 0
    tap_dog=$!
    wait "$tap_job" 2>/dev/null || true
    : > "$work/tap-reaped"
    [ -z "$tap_first" ] || wait "$tap_first" 2>/dev/null || true
    wait "$tap_dog" 2>/dev/null || true
  fi
  exit $((128 + $1))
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
  set_up "$setup_with"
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
  # HTTPS only, failing on an HTTP error rather than saving its page, or
  # past [seconds] in all when they are given.
  fetch() { # <url> <file> [seconds]
    curl --proto '=https' --proto-redir '=https' --tlsv1.2 --no-insecure --no-include --connect-timeout "$connect_secs" ${3:+--max-time "$3"} --speed-limit "$slow_bytes" --speed-time "$slow_secs" -fsSL -o "$2" "$1" || {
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
  fetch "$releases/download/$tag/SHA256SUMS" "$work/SHA256SUMS" "$meta_secs"
  curl --proto '=https' --proto-redir '=https' --tlsv1.2 --no-insecure --no-include --connect-timeout "$connect_secs" --max-time "$meta_secs" --speed-limit "$slow_bytes" --speed-time "$slow_secs" -fsSL -o "$work/SHA256SUMS.sig" "$releases/download/$tag/SHA256SUMS.sig" || {
    echo "tiles: cannot download $releases/download/$tag/SHA256SUMS.sig, the signature of SHA256SUMS, so its checksums cannot be trusted; not installed" >&2
    exit 1
  }
  from_label=Download
  from_state="$tag"
fi
# SHA256SUMS counts only once the signature over it checks out: the release
# key's for a release, the nightly key's under its own namespace for a
# nightly, by the archive's name.
command -v ssh-keygen >/dev/null || { echo "tiles: ssh-keygen is not on PATH, so the signature of SHA256SUMS cannot be checked; not installed" >&2; exit 1; }
case "$(cd "$work" && ls tiles-*-"$target".tar.gz)" in
  tiles-v*-nightly.*) [ -n "$nightly_signing_key" ] || { archive="$(cd "$work" && ls tiles-*-"$target".tar.gz)"; no_nightly_key "$archive" "$(basename "${archive#tiles-}" "-$target.tar.gz")"; }
    key="$nightly_signing_key" signer=tiles-nightly which=nightly track=nightly ;;
  *) key="$signing_key" signer=tiles-release which=release ;;
esac
printf '%s namespaces="%s" %s\n' "$signer" "$signer" "$key" > "$work/allowed_signers"
ssh-keygen -Y verify -f "$work/allowed_signers" -I "$signer" -n "$signer" -s "$work/SHA256SUMS.sig" < "$work/SHA256SUMS" > /dev/null 2>&1 || {
  echo "tiles: SHA256SUMS is not signed by the Tiles $which key; not installed" >&2
  exit 1
}
# The list starts here, so a refusal above stays one line (ADR-056).
echo "Tiles install"
step "$done_mark" "$from_label" "$from_state"
step "$done_mark" Signature "matches the $which key"
archive="$(cd "$work" && ls tiles-*-"$target".tar.gz)"
unquarantine "$work/$archive" || exit 1
( cd "$work" && grep " $archive\$" SHA256SUMS | shasum -a 256 -c - ) >/dev/null 2>&1 || { echo "tiles: $archive does not match SHA256SUMS; not installed" >&2; exit 1; }
step "$done_mark" Checksum "matches SHA256SUMS"
tar -xzf "$work/$archive" -C "$work"
unquarantine "$work/${archive%.tar.gz}/tiles" || exit 1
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
  # The flag left on the new tiles: the old one is kept, as on any failure.
  unquarantine "$new" || { kept; exit 1; }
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
# On the nightly track, tiles update stays on it: update-track in Tiles'
# state folder, as tiles update --channel nightly writes it.
if [ -n "$track" ]; then
  state="${TILES_STATE_DIR:-${XDG_STATE_HOME:+$XDG_STATE_HOME/tiles}}"
  state="${state:-$HOME/.local/state/tiles}"
  if (umask 077 && mkdir -p "$state" && printf 'nightly\n' > "$state/update-track.$$" && mv -f "$state/update-track.$$" "$state/update-track"); then
    step "$done_mark" Track "nightly: tiles update installs the newest build; tiles update --channel stable goes back"
  else
    rm -f "$state/update-track.$$"
    step "$note_mark" Track "not kept in $state; run tiles update --channel nightly"
  fi
fi
# With the folder off PATH, the tiles setup run next adds it for the
# shells it wires, zsh, bash and fish, so the step only says so. A shell
# Tiles does not know gets no file name it might not read.
case ":$PATH:" in
  *":$dest:"*) ;;
  *)
    case "${SHELL:-}" in
      */zsh|*/bash|*/fish) step "$pending_mark" PATH "$dest is not on PATH yet; tiles setup below adds it" ;;
      *) step "$note_mark" PATH "add $dest to PATH in your shell's startup file" ;;
    esac ;;
esac
set_up "$dest/tiles"
next_time
