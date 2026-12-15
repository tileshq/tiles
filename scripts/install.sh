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
# prints one line per step, as tiles setup does (ADR-060).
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
trap 'rm -rf "$work"' EXIT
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
    curl --proto '=https' --tlsv1.2 -fsSL -o "$2" "$1" || {
      echo "tiles: cannot download $1; if the releases repository is private, download the archive, SHA256SUMS and SHA256SUMS.sig from the release page in a signed-in browser and set TILES_ARCHIVE and TILES_SUMS" >&2
      exit 1
    }
  }
  if [ -z "$tag" ]; then
    # The latest release's page redirects to .../tag/<tag>.
    tag="$(curl --proto '=https' --tlsv1.2 -fsSL -o /dev/null -w '%{url_effective}' "$releases/latest")" || {
      echo "tiles: cannot read the latest release at $releases/latest; if the releases repository is private, download the archive, SHA256SUMS and SHA256SUMS.sig from the release page in a signed-in browser and set TILES_ARCHIVE and TILES_SUMS" >&2
      exit 1
    }
    tag="${tag##*/}"
  fi
  # A tag is v, a digit, then letters, digits, dots and dashes only, so it
  # names no other path.
  case "$tag" in
    v[0-9]*) case "$tag" in *[!A-Za-z0-9.-]*) tag= ;; esac ;;
    *) tag= ;;
  esac
  [ -n "$tag" ] || { echo "tiles: no release tag to install; name one such as v0.1.0" >&2; exit 1; }
  fetch "$releases/download/$tag/tiles-$tag-$target.tar.gz" "$work/tiles-$tag-$target.tar.gz"
  fetch "$releases/download/$tag/SHA256SUMS" "$work/SHA256SUMS"
  curl --proto '=https' --tlsv1.2 -fsSL -o "$work/SHA256SUMS.sig" "$releases/download/$tag/SHA256SUMS.sig" || {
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
install -m 0755 "$work/${archive%.tar.gz}/tiles" "$dest/tiles"
unquarantine "$dest/tiles"
# A binary macOS stops prints nothing: Gatekeeper kills an unsigned one, and
# endpoint security software on a managed laptop may delete it.
if ! version="$("$dest/tiles" --version 2>/dev/null)" || [ -z "$version" ]; then
  if [ -e "$dest/tiles" ]; then
    echo "tiles: $dest/tiles did not run and printed no version, so Tiles is not installed" >&2
  else
    echo "tiles: $dest/tiles was removed as soon as it was written, so Tiles is not installed" >&2
  fi
  echo "tiles: macOS Gatekeeper or the laptop's endpoint security software most likely stopped it. Open System Settings > Privacy & Security; if it names tiles, choose Open Anyway and run this script again. On a managed laptop, ask IT to allow tiles. Then check with: $dest/tiles --version" >&2
  exit 1
fi
step "$done_mark" Tiles "installed $dest/tiles, $version"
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
