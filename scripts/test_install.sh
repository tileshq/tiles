#!/bin/sh
# Tests scripts/install.sh offline: a good archive installs, a tampered one
# is refused, SHA256SUMS counts only with the release key's signature
# (ADR-056), a browser download's quarantine flag is removed, a binary that
# prints no version is never reported installed, it runs tiles setup --auto,
# which asks nothing, with nothing to read, in a terminal or not, piped or
# not (ADR-185), leaves the shell lines out after tiles shell off until
# tiles shell on (ADR-192), and without an archive it downloads with curl
# from the releases of the repository it names. Run: sh
# scripts/test_install.sh
# (CI job `rust`).
set -eu
# An exported CDPATH makes `cd` to a relative folder print its path, which
# would end up in `here` below.
unset CDPATH
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  *) echo "skip: install.sh targets macOS only"; exit 0 ;;
esac
# The tests sign with a throwaway key, so they run a copy of install.sh that
# pins its public half in place of the release key's.
pinned="$(sed -n "s/^signing_key='\(.*\)'\$/\1/p" "$here/install.sh")"
printf '%s\n' "$pinned" > "$work/pinned.pub"
fp="$(ssh-keygen -l -f "$work/pinned.pub")" || { echo "FAIL: install.sh pins no key ssh-keygen reads"; exit 1; }
case "$fp" in
  "256 SHA256:YFAW2h5ejCHXIXfesiMBPviN1ZSHN7OplGiuVal3W3M tiles-release (ED25519)") ;;
  *) echo "FAIL: install.sh pins $fp, not the ed25519 release key of ADR-124"; exit 1 ;;
esac
ssh-keygen -q -t ed25519 -N '' -C tiles-release -f "$work/key" < /dev/null
ssh-keygen -q -t ed25519 -N '' -C other -f "$work/other" < /dev/null
ssh-keygen -q -t ed25519 -N '' -C tiles-nightly -f "$work/nightly" < /dev/null
installer="$work/install.sh"
grep -q "^nightly_signing_key='.*'\$" "$here/install.sh" || { echo "FAIL: install.sh has no nightly_signing_key line"; exit 1; }
sed -e "s|^signing_key=.*|signing_key='$(cat "$work/key.pub")'|" -e "s|^nightly_signing_key=.*|nightly_signing_key='$(cat "$work/nightly.pub")'|" "$here/install.sh" > "$installer"
! cmp -s "$here/install.sh" "$installer" || { echo "FAIL: the test key was not put in the copy"; exit 1; }
sign() { # <SHA256SUMS> [key] [namespace]: writes <SHA256SUMS>.sig
  rm -f "$1.sig"
  ssh-keygen -q -Y sign -f "${2:-$work/key}" -n "${3:-tiles-release}" "$1" < /dev/null
}
name="tiles-v5.0.0-$target"
mkdir "$work/$name"
# It logs its calls in tiles.calls beside it, whatever name it runs under,
# and, for setup, a terminal or a line on its input, which it reads as a
# question would. Its setup has --auto unless a file old is beside it.
cat > "$work/$name/tiles" <<'TILES'
#!/bin/sh
calls="${0%/*}/tiles.calls"
echo "$*" >> "$calls"
if [ "$1" = setup ]; then
  if [ -t 0 ]; then echo "setup read a terminal" >> "$calls"
  elif read -r line; then echo "setup read: $line" >> "$calls"; fi
  if [ "$2" = --help ]; then
    if [ -e "${0%/*}/old" ]; then echo "usage: tiles setup [--yes]"; else echo "usage: tiles setup --auto"; fi
    exit 0
  fi
  [ "$2" != --auto ] || echo "Set up Tiles for Claude Code."
  exit 0
fi
echo "tiles 5.0.0"
TILES
chmod +x "$work/$name/tiles"
tar -czf "$work/$name.tar.gz" -C "$work" "$name"
( cd "$work" && shasum -a 256 "$name.tar.gz" > SHA256SUMS )
sign "$work/SHA256SUMS"
TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/bin" sh "$installer" > "$work/out.txt"
grep -q "(installed $work/bin/tiles, tiles 5.0.0" "$work/out.txt" || { cat "$work/out.txt"; echo "FAIL: good archive not installed"; exit 1; }
# One line per step: piped, no mark and no line from shasum; in a terminal
# a green check, and with NO_COLOR the piped words again (ADR-060).
for row in "Signature  (matches the release key)" "Checksum   (matches SHA256SUMS)"; do
  grep -qF "  $row" "$work/out.txt" || { cat "$work/out.txt"; echo "FAIL: no step line: $row"; exit 1; }
done
! grep -q ": OK\$" "$work/out.txt" || { cat "$work/out.txt"; echo "FAIL: shasum's line in the step list"; exit 1; }
! grep -q "$(printf '\033')" "$work/out.txt" || { echo "FAIL: escape sequence in piped output"; exit 1; }
# With the folder off PATH, for zsh, bash and fish the step says the
# tiles setup below adds it, with no line to paste.
mkdir -p "$work/rc"
for sh in /bin/zsh /bin/bash /opt/homebrew/bin/fish; do
  SHELL="$sh" HOME="$work/rc" TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/binh" sh "$installer" > "$work/outh.txt"
  grep -qF "  PATH       ($work/binh is not on PATH yet; tiles setup below adds it)" "$work/outh.txt" || { cat "$work/outh.txt"; echo "FAIL: no PATH line for $sh"; exit 1; }
  ! grep -q "for example:" "$work/outh.txt" || { cat "$work/outh.txt"; echo "FAIL: a PATH line to paste for $sh"; exit 1; }
done
# A shell Tiles does not know gets no file name it might not read.
SHELL=/bin/tcsh HOME="$work/rc" TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/binh" sh "$installer" > "$work/outh.txt"
grep -qF "  PATH       (add $work/binh to PATH in your shell's startup file)" "$work/outh.txt" || { cat "$work/outh.txt"; echo "FAIL: PATH hint for tcsh"; exit 1; }
PATH="$work/binh:$PATH" SHELL=/bin/zsh TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/binh" sh "$installer" > "$work/outh.txt"
! grep -q "^  PATH " "$work/outh.txt" || { cat "$work/outh.txt"; echo "FAIL: PATH hint with the folder on PATH"; exit 1; }
# In a terminal or not, piped from curl or not, it runs tiles setup --auto,
# which asks nothing, with nothing on its input, never the terminal or the
# piped script, and never the setup that asks (ADR-185). script gives it a
# pseudo-terminal; the caller's NO_COLOR is dropped there, so the check mark
# is asked for on any machine.
auto() { # <bin dir> <output>: setup --auto ran once and read nothing
  [ "$(grep -c '^setup --auto$' "$1/tiles.calls")" = 1 ] || { cat "$1/tiles.calls" "$2"; echo "FAIL: tiles setup --auto not run once ($1)"; exit 1; }
  ! grep -q '^setup$\|^setup --yes$\|^setup read' "$1/tiles.calls" || { cat "$1/tiles.calls"; echo "FAIL: a setup that asks, or setup read its input ($1)"; exit 1; }
  grep -q '^Set up Tiles for Claude Code\.' "$2" || { cat "$2"; echo "FAIL: setup's line not shown ($1)"; exit 1; }
  ! grep -q "Next: run tiles setup\|y/N" "$2" || { cat "$2"; echo "FAIL: a question or a setup left to run ($1)"; exit 1; }
}
auto "$work/bin" "$work/out.txt"
TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/bint" env -u NO_COLOR script -q "$work/tty.txt" sh "$installer" < /dev/null > /dev/null
auto "$work/bint" "$work/tty.txt"
grep -qF "$(printf '\342\234\223\033[0m') Signature" "$work/tty.txt" || { cat "$work/tty.txt"; echo "FAIL: no check mark in a terminal"; exit 1; }
NO_COLOR=1 SHELL=/bin/zsh TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/binc" script -q "$work/nocolor.txt" sh "$installer" < /dev/null > /dev/null
grep -q "^  Signature " "$work/nocolor.txt" || { cat "$work/nocolor.txt"; echo "FAIL: NO_COLOR did not take the marks away"; exit 1; }
! grep -q "$(printf '\033')" "$work/nocolor.txt" || { cat "$work/nocolor.txt"; echo "FAIL: escape sequence in a terminal with NO_COLOR"; exit 1; }
! grep -qF "$(printf '\342\234\223')" "$work/nocolor.txt" || { cat "$work/nocolor.txt"; echo "FAIL: check mark in a terminal with NO_COLOR"; exit 1; }
# With tiles setup about to wire the shell, the folder off PATH gets one
# quiet line that leaves the change to setup, and no line to paste.
grep -qF "  PATH       ($work/binc is not on PATH yet; tiles setup below adds it)" "$work/nocolor.txt" || { cat "$work/nocolor.txt"; echo "FAIL: no quiet PATH line before setup"; exit 1; }
! grep -q "for example:" "$work/nocolor.txt" || { cat "$work/nocolor.txt"; echo "FAIL: a PATH line to paste before setup"; exit 1; }
# tiles setup wires only zsh, bash and fish, so for another shell it adds
# nothing to PATH, and the step says what to do by hand.
NO_COLOR=1 SHELL=/bin/tcsh TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/bins" script -q "$work/tcsh.txt" sh "$installer" < /dev/null > /dev/null
auto "$work/bins" "$work/tcsh.txt"
! grep -q "below adds it" "$work/tcsh.txt" || { cat "$work/tcsh.txt"; echo "FAIL: promised a PATH change setup does not make under tcsh"; exit 1; }
grep -qF "  PATH       (add $work/bins to PATH in your shell's startup file)" "$work/tcsh.txt" || { cat "$work/tcsh.txt"; echo "FAIL: no PATH step under tcsh"; exit 1; }
# Piped into sh in a terminal, as curl ... | sh runs it: its stdin is the
# pipe, and setup reads neither it nor the terminal.
SHELL=/bin/zsh TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/binp" script -q "$work/pipe.txt" sh -c 'cat "$1" | sh' _ "$installer" < /dev/null > /dev/null
auto "$work/binp" "$work/pipe.txt"
grep -qF "$work/binp is not on PATH yet; tiles setup below adds it)" "$work/pipe.txt" || { cat "$work/pipe.txt"; echo "FAIL: no quiet PATH line before setup piped"; exit 1; }
# Piped with no terminal at all, and with its input closed.
cat "$installer" | TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/binn" sh > "$work/outn.txt"
auto "$work/binn" "$work/outn.txt"
TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/binx" sh "$installer" <&- > "$work/outx.txt"
auto "$work/binx" "$work/outx.txt"
# A tiles from before setup --auto, as an older tag installs, gets setup
# --yes, which asks nothing either.
mkdir -p "$work/bino"
: > "$work/bino/old"
TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/bino" sh "$installer" > "$work/outo.txt" < /dev/null
grep -q '^setup --yes$' "$work/bino/tiles.calls" && ! grep -q '^setup --auto$\|^setup$\|^setup read' "$work/bino/tiles.calls" || { cat "$work/bino/tiles.calls"; echo "FAIL: a tiles without --auto was not set up with --yes"; exit 1; }
# A browser download carries com.apple.quarantine; the installed binary must
# not, and the download itself is left as it is.
mkdir "$work/dl"
cp "$work/$name.tar.gz" "$work/dl/$name.tar.gz"
xattr -w com.apple.quarantine "0081;00000000;Chrome;" "$work/dl/$name.tar.gz"
TILES_ARCHIVE="$work/dl/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/binq" sh "$installer" > "$work/outq.txt"
grep -q "(installed $work/binq/tiles, tiles 5.0.0" "$work/outq.txt" || { cat "$work/outq.txt"; echo "FAIL: quarantined archive not installed"; exit 1; }
! xattr -p com.apple.quarantine "$work/binq/tiles" >/dev/null 2>&1 || { echo "FAIL: installed binary still quarantined"; exit 1; }
xattr -p com.apple.quarantine "$work/dl/$name.tar.gz" >/dev/null || { echo "FAIL: the download itself was changed"; exit 1; }

# A binary that prints no version, exits on a signal, is deleted as it is
# written (Gatekeeper, endpoint security) or prints another release's version
# is a failure, never "installed ()", and the working tiles it was to replace
# is left byte for byte as it was, with no temporary file beside it.
refused() { # <label> <tiles script body> <expected message>
  bad="$work/bad-$1"
  mkdir -p "$bad/$name" "$bad/bin"
  printf '#!/bin/sh\necho "tiles 0.3.1 (intent schema 1)"\n' > "$bad/bin/tiles"
  chmod +x "$bad/bin/tiles"
  cp -p "$bad/bin/tiles" "$bad/working"
  printf '#!/bin/sh\n%s\n' "$2" > "$bad/$name/tiles"
  chmod +x "$bad/$name/tiles"
  tar -czf "$bad/$name.tar.gz" -C "$bad" "$name"
  ( cd "$bad" && shasum -a 256 "$name.tar.gz" > SHA256SUMS )
  sign "$bad/SHA256SUMS"
  if TILES_ARCHIVE="$bad/$name.tar.gz" TILES_SUMS="$bad/SHA256SUMS" TILES_BIN_DIR="$bad/bin" sh "$installer" > "$bad/out.txt" 2>&1; then
    cat "$bad/out.txt"; echo "FAIL: $1 binary reported success"; exit 1
  fi
  ! grep -q "^installed" "$bad/out.txt" || { cat "$bad/out.txt"; echo "FAIL: $1 binary reported installed"; exit 1; }
  grep -q "$3" "$bad/out.txt" || { cat "$bad/out.txt"; echo "FAIL: $1 binary: no \"$3\""; exit 1; }
  cmp -s "$bad/working" "$bad/bin/tiles" || { cat "$bad/out.txt"; echo "FAIL: $1 binary: the working tiles was replaced"; exit 1; }
  [ "$(ls -A "$bad/bin")" = tiles ] || { ls -la "$bad/bin"; echo "FAIL: $1 binary: a file was left beside the working tiles"; exit 1; }
  grep -qF "tiles: $bad/bin/tiles is kept as it was" "$bad/out.txt" || { cat "$bad/out.txt"; echo "FAIL: $1 binary: not said that the old tiles was kept"; exit 1; }
}
stopped() { # <label> <tiles script body> <expected message>
  refused "$@"
  grep -q "Gatekeeper or the laptop's endpoint security" "$bad/out.txt" || { cat "$bad/out.txt"; echo "FAIL: $1 binary: Gatekeeper not named"; exit 1; }
  grep -q "Privacy & Security" "$bad/out.txt" || { cat "$bad/out.txt"; echo "FAIL: $1 binary: no next step"; exit 1; }
}
stopped silent 'exit 0' "did not run and printed no version"
stopped killed 'kill -9 $$' "did not run and printed no version"
stopped removed 'rm -f "$0"; kill -9 $$' "was removed as soon as it was written"
refused other-version 'echo "tiles 6.6.6 (intent schema 1)"' "printed version 6.6.6, not the release's 5.0.0"
# A quarantine flag that stays on the new tiles, as when xattr -d fails on
# it, installs nothing: the working tiles is left byte for byte, nothing is
# left beside it, and the line every other failure prints says it was kept.
real_xattr="$(command -v xattr)"
qx="$work/qx"
mkdir -p "$qx/fake" "$qx/bin"
cat > "$qx/fake/xattr" <<XATTR
#!/bin/sh
for f; do :; done
case "\$f" in
  */.tiles.new.*) case " \$* " in *" -d "*) echo "xattr: [Errno 1] Operation not permitted: '\$f'" >&2; exit 1 ;; *) exit 0 ;; esac ;;
esac
exec "$real_xattr" "\$@"
XATTR
chmod +x "$qx/fake/xattr"
printf '#!/bin/sh\necho "tiles 0.3.1 (intent schema 1)"\n' > "$qx/bin/tiles"
chmod +x "$qx/bin/tiles"
cp -p "$qx/bin/tiles" "$qx/working"
if PATH="$qx/fake:$PATH" TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$qx/bin" sh "$installer" > "$qx/out.txt" 2>&1; then
  cat "$qx/out.txt"; echo "FAIL: a new tiles that kept its quarantine flag was installed"; exit 1
fi
grep -q "^tiles: cannot remove the com.apple.quarantine flag from $qx/bin/\.tiles\.new\.[0-9]*; not installed\$" "$qx/out.txt" || { cat "$qx/out.txt"; echo "FAIL: a quarantine flag that stays is not named"; exit 1; }
grep -qxF "tiles: $qx/bin/tiles is kept as it was" "$qx/out.txt" || { cat "$qx/out.txt"; echo "FAIL: a quarantine flag that stays: not said that the old tiles was kept"; exit 1; }
cmp -s "$qx/working" "$qx/bin/tiles" && [ "$(ls -A "$qx/bin")" = tiles ] || { ls -la "$qx/bin"; echo "FAIL: a quarantine flag that stays: the working tiles was changed or a file was left"; exit 1; }

# Stopped by INT, HUP or TERM while the new tiles is written beside the old
# one, it cleans up as a failed install does: no temporary file beside the
# working tiles, which is left byte for byte, nothing left in the folder
# mktemp made, and a line that the old one was kept. dash, unlike bash,
# runs no EXIT trap when a signal kills it, so each shell here is tried. A
# signal this shell was started ignoring cannot be trapped, so it is skipped.
interrupted() { # <shell> <signal> <exit status>
  int="$work/int-${1##*/}-$2"
  mkdir -p "$int/$name" "$int/bin" "$int/tmp"
  printf '#!/bin/sh\necho "tiles 0.3.1 (intent schema 1)"\n' > "$int/bin/tiles"
  chmod +x "$int/bin/tiles"
  cp -p "$int/bin/tiles" "$int/working"
  # The new tiles, asked its version, sends the signal to the install.
  printf '#!/bin/sh\nkill -s %s "$(cat "%s/pid")"\n' "$2" "$int" > "$int/$name/tiles"
  chmod +x "$int/$name/tiles"
  tar -czf "$int/$name.tar.gz" -C "$int" "$name"
  ( cd "$int" && shasum -a 256 "$name.tar.gz" > SHA256SUMS )
  sign "$int/SHA256SUMS"
  status=0
  TMPDIR="$int/tmp" TILES_ARCHIVE="$int/$name.tar.gz" TILES_SUMS="$int/SHA256SUMS" TILES_BIN_DIR="$int/bin" \
    sh -c 'echo $$ > "$1/pid"; exec "$2" "$3"' _ "$int" "$1" "$installer" > "$int/out.txt" 2>&1 || status=$?
  [ "$status" = "$3" ] || { cat "$int/out.txt"; echo "FAIL: $2 under $1: exit $status, not $3"; exit 1; }
  cmp -s "$int/working" "$int/bin/tiles" || { echo "FAIL: $2 under $1: the working tiles was replaced"; exit 1; }
  [ "$(ls -A "$int/bin")" = tiles ] || { ls -la "$int/bin"; echo "FAIL: $2 under $1: a file was left beside the working tiles"; exit 1; }
  [ -z "$(ls -A "$int/tmp")" ] || { ls -la "$int/tmp"; echo "FAIL: $2 under $1: install.sh's working folder was left"; exit 1; }
  grep -qF "tiles: $int/bin/tiles is kept as it was" "$int/out.txt" || { cat "$int/out.txt"; echo "FAIL: $2 under $1: not said that the old tiles was kept"; exit 1; }
}
interrupt_shells=
for s in /bin/sh /bin/dash /bin/bash; do
  [ ! -x "$s" ] || interrupt_shells="$interrupt_shells $s"
done
for s in $interrupt_shells; do
  for sig in HUP:129 INT:130 TERM:143; do
    if [ "$("$s" -c 'trap "echo trapped" '"${sig%:*}"'; kill -s '"${sig%:*}"' $$' 2>/dev/null)" = trapped ]; then
      interrupted "$s" "${sig%:*}" "${sig#*:}"
    else
      echo "skip: $s was started ignoring ${sig%:*}, so install.sh cannot trap it here"
    fi
  done
done

# SHA256SUMS counts only with the release key's signature over it: one
# rewritten for another archive under the old signature, one signed by another
# key or for another namespace, and one with no signature at all install
# nothing.
s="$work/sig"
mkdir -p "$s/$name"
printf '#!/bin/sh\necho "tiles 6.6.6 (intent schema 1)"\n' > "$s/$name/tiles"
chmod +x "$s/$name/tiles"
tar -czf "$s/$name.tar.gz" -C "$s" "$name"
cp "$work/SHA256SUMS.sig" "$s/SHA256SUMS.sig"
( cd "$s" && shasum -a 256 "$name.tar.gz" > SHA256SUMS )
unsigned() { # <label> <expected message>
  if TILES_ARCHIVE="$s/$name.tar.gz" TILES_SUMS="$s/SHA256SUMS" TILES_BIN_DIR="$s/bin-$1" sh "$installer" > "$s/out-$1.txt" 2>&1; then
    cat "$s/out-$1.txt"; echo "FAIL: $1: installed"; exit 1
  fi
  [ ! -e "$s/bin-$1/tiles" ] || { echo "FAIL: $1: a binary was written"; exit 1; }
  [ "$(wc -l < "$s/out-$1.txt")" -eq 1 ] || { cat "$s/out-$1.txt"; echo "FAIL: $1: not one line"; exit 1; }
  grep -q "$2" "$s/out-$1.txt" || { cat "$s/out-$1.txt"; echo "FAIL: $1: no \"$2\""; exit 1; }
}
unsigned tampered "^tiles: SHA256SUMS is not signed by the Tiles release key; not installed\$"
sign "$s/SHA256SUMS" "$work/other"
unsigned other-key "^tiles: SHA256SUMS is not signed by the Tiles release key; not installed\$"
sign "$s/SHA256SUMS" "$work/key" file
unsigned namespace "^tiles: SHA256SUMS is not signed by the Tiles release key; not installed\$"
printf 'not a signature\n' > "$s/SHA256SUMS.sig"
unsigned garbage "^tiles: SHA256SUMS is not signed by the Tiles release key; not installed\$"
rm "$s/SHA256SUMS.sig"
unsigned missing "^tiles: no signature $s/SHA256SUMS.sig for $s/SHA256SUMS; download SHA256SUMS.sig from the same release beside it; not installed\$"

# docs/install.md prints the pinned key and this install.sh's SHA-256, so a
# person can check the script before running it.
grep -qF "$pinned" "$here/../docs/install.md" || { echo "FAIL: docs/install.md does not print install.sh's release key"; exit 1; }
sum="$(shasum -a 256 "$here/install.sh" | cut -d' ' -f1)"
grep -qF "$sum" "$here/../docs/install.md" || { echo "FAIL: docs/install.md does not pin install.sh's SHA-256, $sum"; exit 1; }

printf 'tampered' >> "$work/$name.tar.gz"
if TILES_ARCHIVE="$work/$name.tar.gz" TILES_SUMS="$work/SHA256SUMS" TILES_BIN_DIR="$work/bin2" sh "$installer" > "$work/out2.txt" 2>&1; then
  echo "FAIL: tampered archive installed"; exit 1
fi
[ ! -e "$work/bin2/tiles" ] || { echo "FAIL: tampered binary written"; exit 1; }
grep -q "does not match SHA256SUMS" "$work/out2.txt" || { cat "$work/out2.txt"; echo "FAIL: no mismatch message"; exit 1; }

# Without TILES_ARCHIVE it downloads with curl over HTTPS from the releases
# of the repository it names (ADR-022): the latest release's tag from the redirect of <releases>/latest, then the
# archive and SHA256SUMS from <releases>/download/<tag>/.
mkdir "$work/release" "$work/fakebin"
tar -czf "$work/release/$name.tar.gz" -C "$work" "$name"
( cd "$work/release" && shasum -a 256 "$name.tar.gz" > SHA256SUMS )
sign "$work/release/SHA256SUMS"
cat > "$work/fakebin/curl" <<EOF
#!/bin/sh
echo "\$*" >> "$work/curl.log"
out= url= effective=
while [ \$# -gt 0 ]; do
  case "\$1" in
    -o) out="\$2"; shift ;;
    -w) effective=1; shift ;;
    --proto|--proto-redir) shift ;;
    -*) ;;
    *) url="\$1" ;;
  esac
  shift
done
# A renamed repository's releases/latest redirects to the new one's.
case "\$url" in */acme/renamed/releases/latest) printf '%s' https://github.com/acme/new/releases/latest; exit 0 ;; esac
case "\$url" in */latest) [ -n "\$effective" ] && printf '%s' "\${url%/latest}/tag/v5.0.0"; exit 0 ;; esac
# A file under a folder named for its tag is that release's; else the one
# release's. With no -o, as for the release list, it prints the file.
tag="\${url%/*}"
tag="\${tag##*/}"
file="$work/release/\$tag/\${url##*/}"
[ -f "\$file" ] || file="$work/release/\${url##*/}"
[ -f "\$file" ] || exit 22
if [ -n "\$out" ]; then cp "\$file" "\$out"; else cat "\$file"; fi
EOF
chmod +x "$work/fakebin/curl"
printf '#!/bin/sh\necho "$*" >> "%s/gh.log"\nexit 1\n' "$work" > "$work/fakebin/gh"
chmod +x "$work/fakebin/gh"
PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/bin3" env -u TILES_RELEASES_REPO -u TILES_REPO sh "$installer" > "$work/out3.txt"
grep -q "(installed $work/bin3/tiles, tiles 5.0.0" "$work/out3.txt" || { cat "$work/out3.txt"; echo "FAIL: curl install"; exit 1; }
grep -q -- "--proto =https --proto-redir =https .* https://github.com/tileshq/tiles/releases/download/v5.0.0/$name.tar.gz\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: not downloaded over HTTPS, redirects included, from the releases repository"; exit 1; }
grep -q "https://github.com/tileshq/tiles/releases/download/v5.0.0/SHA256SUMS\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: SHA256SUMS not downloaded"; exit 1; }
! grep -q "api.github.com" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: the stable install read the release list"; exit 1; }
grep -q -- "--proto =https --proto-redir =https .* https://github.com/tileshq/tiles/releases/download/v5.0.0/SHA256SUMS.sig\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: SHA256SUMS.sig not downloaded over HTTPS"; exit 1; }
# The latest release's tag comes from the redirect alone: one request that
# follows nothing, even with a ~/.curlrc that says to (--no-location), so
# the release's page is never downloaded. Every read
# gives up connecting after 10 s, as tiles update's does, and stops slower
# than 1024 bytes a second for 30 s, as tiles update's does. Every read but
# the archive's also stops past 120 s in all; the archive has no total
# limit, so a slow but steady link finishes it.
[ "$(grep -c "/releases/latest\$" "$work/curl.log")" = 1 ] && grep -q -- "^--proto =https --proto-redir =https --tlsv1.2 --no-insecure --no-include --connect-timeout 10 --max-time 120 --speed-limit 1024 --speed-time 30 -fsS --no-location -o /dev/null -w %{redirect_url} https://github.com/tileshq/tiles/releases/latest\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: the latest release was not read from its redirect in one request"; exit 1; }
! grep -v -- "--connect-timeout 10 .*--speed-limit 1024 --speed-time 30 " "$work/curl.log" || { echo "FAIL: a read with no connect timeout or no stall limit"; exit 1; }
grep -q -- "--connect-timeout 10 --speed-limit 1024 --speed-time 30 -fsSL -o [^ ]* https://github.com/tileshq/tiles/releases/download/v5.0.0/$name.tar.gz\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: the archive was not downloaded with only the connect and stall limits"; exit 1; }
! grep -- "--max-time .*/$name.tar.gz\$" "$work/curl.log" || { echo "FAIL: the archive's download has a total time limit"; exit 1; }
for f in SHA256SUMS SHA256SUMS.sig; do
  grep -q -- "--max-time 120 --speed-limit 1024 --speed-time 30 -fsSL -o [^ ]* https://github.com/tileshq/tiles/releases/download/v5.0.0/$f\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: $f was not downloaded within 120 s"; exit 1; }
done
! grep -v -- "/$name.tar.gz\$" "$work/curl.log" | grep -v -- "--max-time 120 " || { echo "FAIL: a read but the archive's with no time limit"; exit 1; }
# A renamed repository's redirect to its new releases/latest is followed,
# once.
: > "$work/curl.log"
PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/binren" TILES_RELEASES_REPO=acme/renamed sh "$installer" > "$work/outren.txt"
grep -q "(installed $work/binren/tiles, tiles 5.0.0" "$work/outren.txt" || { cat "$work/outren.txt"; echo "FAIL: a renamed repository's latest release not installed"; exit 1; }
[ "$(grep -c "/releases/latest\$" "$work/curl.log")" = 2 ] && grep -q " https://github.com/acme/new/releases/latest\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: a renamed repository's redirect not followed once"; exit 1; }

# The time limits hold with the real curl over TLS, against a local server
# that github.com is pointed at by a curlrc, as a user's ~/.curlrc could:
# a latest release read whose response stalls after the TLS handshake ends
# at its limit, while an archive that arrives slowly but steadily for
# longer than that limit still installs, and one that stops arriving ends
# at the stall limit. The copies here have limits of a few seconds.
command -v python3 > /dev/null && command -v openssl > /dev/null || { echo "FAIL: python3 and openssl are needed to serve TLS locally"; exit 1; }
tls="$work/tls"
mkdir -p "$tls"
printf '[req]\ndistinguished_name = dn\nx509_extensions = ext\nprompt = no\n[dn]\nCN = github.com\n[ext]\nsubjectAltName = DNS:github.com\nbasicConstraints = critical,CA:TRUE\n' > "$tls/cert.cnf"
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -config "$tls/cert.cnf" -keyout "$tls/key.pem" -out "$tls/cert.pem" > /dev/null 2>&1 || { echo "FAIL: openssl made no test certificate"; exit 1; }
# Serves <releases>/latest and the release's files from $work/release, for
# the repository acme/stall, whose latest redirect sends one of its ten
# body bytes and then nothing, acme/slow, whose archive arrives in six
# parts a second apart, and acme/dead, whose archive stops after its first
# part. It logs each path it is asked for, and stops by itself after 120 s.
cat > "$tls/serve.py" <<'SERVE'
import http.server, os, socketserver, ssl, sys, threading, time
tls, files = sys.argv[1], sys.argv[2]
class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *args):
        pass
    def do_GET(self):
        with open(os.path.join(tls, "requests.log"), "a") as log:
            log.write(self.path + "\n")
        parts = self.path.split("/")
        repo, rest = "/".join(parts[1:3]), parts[3:]
        if rest == ["releases", "latest"]:
            self.send_response(302)
            self.send_header("Location", "https://github.com/%s/releases/tag/v5.0.0" % repo)
            if repo == "acme/stall":
                self.send_header("Content-Length", "10")
                self.end_headers()
                self.wfile.write(b"x")
                self.wfile.flush()
                time.sleep(60)
                return
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        path = ""
        if rest[:3] == ["releases", "download", "v5.0.0"] and len(rest) == 4:
            path = os.path.join(files, rest[3])
        if not os.path.isfile(path):
            self.send_error(404)
            return
        with open(path, "rb") as f:
            body = f.read()
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if not path.endswith(".tar.gz") or repo not in ("acme/slow", "acme/dead"):
            self.wfile.write(body)
            return
        step = len(body) // 6 + 1
        for i in range(0, len(body), step):
            self.wfile.write(body[i:i + step])
            self.wfile.flush()
            time.sleep(60 if repo == "acme/dead" else 1)
# HTTPServer's own bind looks up the host's name, which can take many
# seconds on a Mac with no name for 127.0.0.1; nothing here needs it.
class Server(http.server.ThreadingHTTPServer):
    def server_bind(self):
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = "localhost", self.server_address[1]
server = Server(("127.0.0.1", 0), Handler)
server.daemon_threads = True
context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
context.load_cert_chain(os.path.join(tls, "cert.pem"), os.path.join(tls, "key.pem"))
server.socket = context.wrap_socket(server.socket, server_side=True)
with open(os.path.join(tls, "port.tmp"), "w") as port:
    port.write(str(server.server_address[1]))
os.rename(os.path.join(tls, "port.tmp"), os.path.join(tls, "port"))
threading.Thread(target=server.serve_forever, daemon=True).start()
time.sleep(120)
SERVE
python3 -I "$tls/serve.py" "$tls" "$work/release" < /dev/null > "$tls/serve.txt" 2>&1 &
tls_server=$!
waited=0
while [ ! -s "$tls/port" ] && kill -0 "$tls_server" 2>/dev/null && [ "$waited" -lt 300 ]; do sleep 0.1; waited=$((waited + 1)); done
[ -s "$tls/port" ] || { kill "$tls_server" 2>/dev/null || true; cat "$tls/serve.txt"; echo "FAIL: the local TLS server did not start in 30 s ($(command -v python3), $(python3 -I -c 'import ssl, sys; print(sys.version.split()[0], ssl.OPENSSL_VERSION)' 2>&1))"; exit 1; }
printf 'cacert = "%s"\nconnect-to = "github.com:443:127.0.0.1:%s"\n' "$tls/cert.pem" "$(cat "$tls/port")" > "$tls/.curlrc"
sed -e 's/^meta_secs=.*/meta_secs=3/' "$installer" > "$tls/install-meta3.sh"
sed -e 's/^slow_secs=.*/slow_secs=2/' "$installer" > "$tls/install-slow2.sh"
! cmp -s "$installer" "$tls/install-meta3.sh" && ! cmp -s "$installer" "$tls/install-slow2.sh" || { kill "$tls_server" 2>/dev/null; echo "FAIL: install.sh names no meta_secs or slow_secs"; exit 1; }
tls_install() { # <label> <installer> <repository> [<curl home>]: runs it with the real curl against the local server; sets tls_said and took
  start="$(date +%s)"
  if CURL_HOME="${4:-$tls}" HOME="${4:-$tls}" TILES_BIN_DIR="$tls/bin-$1" TILES_RELEASES_REPO="$3" env -u TILES_REPO -u TILES_ARCHIVE -u TILES_SUMS sh "$2" > "$tls/out-$1.txt" 2>&1 < /dev/null; then tls_said=0; else tls_said=$?; fi
  took=$(($(date +%s) - start))
}
tls_fail() { # <message>
  kill "$tls_server" 2>/dev/null || true
  echo "FAIL: $1"
  exit 1
}
tls_install slow "$tls/install-meta3.sh" acme/slow
[ "$tls_said" = 0 ] && grep -q "(installed $tls/bin-slow/tiles, tiles 5.0.0" "$tls/out-slow.txt" || { cat "$tls/out-slow.txt"; tls_fail "an archive that arrives slowly but steadily was not installed"; }
[ "$took" -gt 3 ] || tls_fail "the slow archive took $took s, no longer than the other reads' 3 s limit"
grep -q "^/acme/slow/releases/download/v5.0.0/SHA256SUMS.sig\$" "$tls/requests.log" || { cat "$tls/requests.log"; tls_fail "the slow install did not go through the local server"; }
tls_install stall "$tls/install-meta3.sh" acme/stall
[ "$tls_said" != 0 ] && grep -q "^tiles: cannot read the latest release at https://github.com/acme/stall/releases/latest; " "$tls/out-stall.txt" || { cat "$tls/out-stall.txt"; tls_fail "a latest release read that stalls after TLS did not fail"; }
[ "$took" -lt 10 ] || tls_fail "a latest release read that stalls held install.sh $took s, past its 3 s limit"
[ "$(grep -c "^/acme/stall/" "$tls/requests.log")" = 1 ] || { cat "$tls/requests.log"; tls_fail "more than the stalled read was asked for"; }
tls_install dead "$tls/install-slow2.sh" acme/dead
[ "$tls_said" != 0 ] && grep -q "^tiles: cannot download https://github.com/acme/dead/releases/download/v5.0.0/$name.tar.gz; " "$tls/out-dead.txt" || { cat "$tls/out-dead.txt"; tls_fail "an archive that stops arriving did not fail"; }
[ "$took" -lt 15 ] && [ ! -e "$tls/bin-dead/tiles" ] || tls_fail "an archive that stops arriving held install.sh $took s, past its 2 s stall limit, or installed"
# A curlrc is still read, so its cacert and connect-to above are used, as
# a network's proxy or certificate must be; its include and insecure are
# not. include would write the headers into SHA256SUMS and the archive;
# insecure, with no cacert, would take the check of github.com's
# certificate off, so the install would go on past a server no authority
# vouches for.
mkdir -p "$tls/rc-include" "$tls/rc-insecure"
{ cat "$tls/.curlrc"; echo include; } > "$tls/rc-include/.curlrc"
printf 'connect-to = "github.com:443:127.0.0.1:%s"\ninsecure\n' "$(cat "$tls/port")" > "$tls/rc-insecure/.curlrc"
tls_install include "$installer" acme/include "$tls/rc-include"
[ "$tls_said" = 0 ] && grep -q "(installed $tls/bin-include/tiles, tiles 5.0.0" "$tls/out-include.txt" || { cat "$tls/out-include.txt"; tls_fail "a curlrc's include wrote headers into the downloads"; }
grep -q "^/acme/include/releases/download/v5.0.0/SHA256SUMS.sig\$" "$tls/requests.log" || { cat "$tls/requests.log"; tls_fail "the include install did not go through the local server"; }
tls_install insecure "$installer" acme/insecure "$tls/rc-insecure"
[ "$tls_said" != 0 ] && [ ! -e "$tls/bin-insecure/tiles" ] && grep -q "^tiles: cannot read the latest release at https://github.com/acme/insecure/releases/latest; " "$tls/out-insecure.txt" || { cat "$tls/out-insecure.txt"; tls_fail "a curlrc's insecure took the certificate check off"; }
! grep -q "^/acme/insecure/" "$tls/requests.log" || { cat "$tls/requests.log"; tls_fail "a request was sent past an untrusted certificate"; }
kill "$tls_server" 2>/dev/null || true
wait "$tls_server" 2>/dev/null || true

# TILES_RELEASES_REPO names another releases repository, as it does for
# tiles update (ADR-032); TILES_REPO still works when it is unset.
: > "$work/curl.log"
PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/bin4" TILES_RELEASES_REPO=acme/new TILES_REPO=acme/old sh "$installer" > /dev/null
grep -q "https://github.com/acme/new/releases/download/v5.0.0/$name.tar.gz\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: TILES_RELEASES_REPO not read"; exit 1; }
: > "$work/curl.log"
PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/bin5" TILES_REPO=acme/old env -u TILES_RELEASES_REPO sh "$installer" > /dev/null
grep -q "https://github.com/acme/old/releases/download/v5.0.0/$name.tar.gz\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: TILES_REPO fallback not read"; exit 1; }
: > "$work/curl.log"
PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/bin6" env -u TILES_RELEASES_REPO -u TILES_REPO sh "$installer" v5.0.0 > /dev/null
grep -q "https://github.com/tileshq/tiles/releases/download/v5.0.0/$name.tar.gz\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: named tag not downloaded"; exit 1; }
! grep -q "/latest\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: asked for the latest release with a tag given"; exit 1; }

# A tag that could name another path, or a failed download, installs nothing.
if PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/bin7" sh "$installer" 'v0/../../x' > "$work/out7.txt" 2>&1; then
  echo "FAIL: a tag with a slash was used"; exit 1
fi
grep -q "no release tag to install" "$work/out7.txt" || { cat "$work/out7.txt"; echo "FAIL: bad tag not named"; exit 1; }
# Only the tags tiles update takes: vX.Y.Z and a nightly's; a prerelease or
# a short tag downloads nothing.
for t in v5.0.0-rc.1 v5.0 v5.0.0.1 v5.0.0-nightly.2026010.1; do
  : > "$work/curl.log"
  if PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/bin7" sh "$installer" "$t" > "$work/out7.txt" 2>&1; then
    echo "FAIL: tag $t was used"; exit 1
  fi
  grep -q "no release tag to install" "$work/out7.txt" && [ ! -s "$work/curl.log" ] || { cat "$work/out7.txt" "$work/curl.log"; echo "FAIL: tag $t not refused before any download"; exit 1; }
done
if PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/bin8" sh "$installer" v9.9.9 > "$work/out8.txt" 2>&1; then
  echo "FAIL: a missing release installed"; exit 1
fi
[ ! -e "$work/bin8/tiles" ] || { echo "FAIL: a binary was written for a missing release"; exit 1; }
grep -q "cannot download .*v9.9.9.*TILES_ARCHIVE" "$work/out8.txt" || { cat "$work/out8.txt"; echo "FAIL: failed download not explained"; exit 1; }
# A release without SHA256SUMS.sig installs nothing.
mv "$work/release/SHA256SUMS.sig" "$work/release-SHA256SUMS.sig"
if PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/bin9" env -u TILES_RELEASES_REPO -u TILES_REPO sh "$installer" > "$work/out9.txt" 2>&1; then
  echo "FAIL: a release without a signature installed"; exit 1
fi
mv "$work/release-SHA256SUMS.sig" "$work/release/SHA256SUMS.sig"
[ ! -e "$work/bin9/tiles" ] || { echo "FAIL: a binary was written for an unsigned release"; exit 1; }
[ "$(wc -l < "$work/out9.txt")" -eq 1 ] || { cat "$work/out9.txt"; echo "FAIL: an unsigned release: not one line"; exit 1; }
grep -q "^tiles: cannot download https://github.com/tileshq/tiles/releases/download/v5.0.0/SHA256SUMS.sig, the signature of SHA256SUMS" "$work/out9.txt" || { cat "$work/out9.txt"; echo "FAIL: missing signature not named"; exit 1; }
[ ! -e "$work/gh.log" ] || { cat "$work/gh.log"; echo "FAIL: install.sh called gh"; exit 1; }
# Run again, it updates the tiles in place and says from which version, and
# every run ends with the one command for next time. The archive above was
# tampered with, so these runs read the signed release's.
TILES_ARCHIVE="$work/release/$name.tar.gz" TILES_SUMS="$work/release/SHA256SUMS" TILES_BIN_DIR="$work/bin3" sh "$installer" > "$work/again.txt"
grep -qF "  Tiles      (updated $work/bin3/tiles from 5.0.0, tiles 5.0.0" "$work/again.txt" || { cat "$work/again.txt"; echo "FAIL: an update in place does not say from which version"; exit 1; }
for f in out.txt again.txt outn.txt; do
  [ "$(tail -n 1 "$work/$f")" = "Next time: tiles update" ] || { cat "$work/$f"; echo "FAIL: $f does not end with the command for next time"; exit 1; }
done

# Run over a tiles newer than the latest release, it keeps that one byte for
# byte and says so, never "updated"; with that older release's tag named, it
# installs it and says it went back.
mkdir -p "$work/binnew"
printf '#!/bin/sh\necho "tiles 10.0.0 (intent schema 1)"\n' > "$work/binnew/tiles"
chmod +x "$work/binnew/tiles"
cp -p "$work/binnew/tiles" "$work/newer"
PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/binnew" env -u TILES_RELEASES_REPO -u TILES_REPO -u TILES_ARCHIVE sh "$installer" > "$work/keep.txt"
grep -qF "  Tiles      (kept $work/binnew/tiles, tiles 10.0.0, newer than the latest release 5.0.0; nothing was replaced)" "$work/keep.txt" || { cat "$work/keep.txt"; echo "FAIL: a newer tiles is not said to be kept"; exit 1; }
cmp -s "$work/newer" "$work/binnew/tiles" || { echo "FAIL: a tiles newer than the latest release was replaced"; exit 1; }
[ "$(ls -A "$work/binnew")" = tiles ] || { ls -la "$work/binnew"; echo "FAIL: a file was left beside the newer tiles"; exit 1; }
! grep -q "(updated " "$work/keep.txt" || { cat "$work/keep.txt"; echo "FAIL: keeping a newer tiles said updated"; exit 1; }
[ "$(tail -n 1 "$work/keep.txt")" = "Next time: tiles update" ] || { cat "$work/keep.txt"; echo "FAIL: keeping a newer tiles does not end with the command for next time"; exit 1; }
PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/binnew" env -u TILES_RELEASES_REPO -u TILES_REPO -u TILES_ARCHIVE sh "$installer" v5.0.0 > "$work/down.txt"
grep -qF "  Tiles      (downgraded $work/binnew/tiles from 10.0.0 to 5.0.0, the older release you named)" "$work/down.txt" || { cat "$work/down.txt"; echo "FAIL: an older release named is not said to be a downgrade"; exit 1; }
"$work/binnew/tiles" --version | grep -qx "tiles 5.0.0" || { echo "FAIL: the older release named was not installed"; exit 1; }
! grep -q "(updated " "$work/down.txt" || { cat "$work/down.txt"; echo "FAIL: a downgrade said updated"; exit 1; }
# The same older release named by TILES_ARCHIVE is installed over the newer
# tiles too, and its line says it went back; with an archive named, the
# latest release is never read.
cp -p "$work/newer" "$work/binnew/tiles"
: > "$work/curl.log"
PATH="$work/fakebin:$PATH" TILES_BIN_DIR="$work/binnew" TILES_ARCHIVE="$work/release/$name.tar.gz" TILES_SUMS="$work/release/SHA256SUMS" env -u TILES_RELEASES_REPO -u TILES_REPO sh "$installer" > "$work/downa.txt"
grep -qF "  Tiles      (downgraded $work/binnew/tiles from 10.0.0 to 5.0.0, the older release you named)" "$work/downa.txt" || { cat "$work/downa.txt"; echo "FAIL: an older release TILES_ARCHIVE names is not installed over a newer tiles as a downgrade"; exit 1; }
"$work/binnew/tiles" --version | grep -qx "tiles 5.0.0" || { echo "FAIL: the older release TILES_ARCHIVE names was not installed"; exit 1; }
[ ! -s "$work/curl.log" ] || { cat "$work/curl.log"; echo "FAIL: read the latest release with TILES_ARCHIVE set"; exit 1; }

# Homebrew has Tiles (ADR-178): install.sh runs brew upgrade tileshq/tap/tiles
# with its input away from the piped script, installs nothing beside it,
# moves Tiles' own older copy in ~/.local/bin aside, names the tiles a
# terminal runs, and reads only the latest release's tag: it never
# downloads or calls gh. Then Homebrew's tiles runs setup --auto, which asks
# nothing and reads nothing (ADR-185). A fake brew answers --cellar,
# --prefix and --repository for a prefix in $work/hb, which has no tap, and
# logs the rest; Homebrew's tiles logs its calls as the release's does.
hb="$work/hb"
mkdir -p "$hb/Cellar/tiles/9.9.9/bin" "$hb/bin" "$work/hbhome/.local/bin"
sed 's/^echo "tiles 5.0.0"$/echo "tiles 9.9.9 (intent schema 1)"/' "$work/$name/tiles" > "$hb/Cellar/tiles/9.9.9/bin/tiles"
chmod +x "$hb/Cellar/tiles/9.9.9/bin/tiles"
ln -s ../Cellar/tiles/9.9.9/bin/tiles "$hb/bin/tiles"
cat > "$hb/bin/brew" <<BREW
#!/bin/sh
case "\$1" in
  --cellar) echo "$hb/Cellar" ;;
  --prefix|--repository) echo "$hb" ;;
  *) echo "\$*" >> "$work/brew.log"
     if read -r line; then echo "brew read the script: \$line" >> "$work/brew.log"; fi
     exit \${BREW_EXIT:-0} ;;
esac
BREW
chmod +x "$hb/bin/brew"
old_copy() {
  printf '#!/bin/sh\necho "tiles 0.3.1 (intent schema 1)"\n' > "$work/hbhome/.local/bin/tiles"
  chmod +x "$work/hbhome/.local/bin/tiles"
}
old_copy
: > "$work/curl.log"
cat "$installer" | PATH="$work/fakebin:$work/hbhome/.local/bin:$hb/bin:$PATH" HOME="$work/hbhome" SHELL=/bin/zsh env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS sh > "$work/hb.txt" 2>&1 || { cat "$work/hb.txt"; echo "FAIL: install.sh with Homebrew's tiles failed"; exit 1; }
[ "$(cat "$work/brew.log")" = "upgrade tileshq/tap/tiles" ] || { cat "$work/brew.log"; echo "FAIL: brew was not run once, apart from the piped script"; exit 1; }
[ ! -e "$work/hbhome/.local/bin/tiles" ] && [ -x "$work/hbhome/.local/bin/tiles-0.3.1-old" ] || { ls -la "$work/hbhome/.local/bin"; echo "FAIL: the old copy was not moved aside"; exit 1; }
for row in \
  "  Homebrew   (has Tiles; running brew upgrade tileshq/tap/tiles)" \
  "  Tiles      (Homebrew's $hb/bin/tiles, tiles 9.9.9)" \
  "  Old copy   (moved $work/hbhome/.local/bin/tiles, tiles 0.3.1, aside to $work/hbhome/.local/bin/tiles-0.3.1-old)" \
  "  PATH       (a terminal runs $hb/bin/tiles; open a new tab, or run hash -r, so a shell forgets the old one)"; do
  grep -qF "$row" "$work/hb.txt" || { cat "$work/hb.txt"; echo "FAIL: no step line: $row"; exit 1; }
done
[ "$(tail -n 1 "$work/hb.txt")" = "Next time: tiles update" ] || { cat "$work/hb.txt"; echo "FAIL: the Homebrew run does not end with the command for next time"; exit 1; }
[ "$(cat "$work/curl.log" | wc -l)" -eq 1 ] && grep -q "https://github.com/tileshq/tiles/releases/latest\$" "$work/curl.log" && [ ! -e "$work/gh.log" ] || { cat "$work/curl.log"; echo "FAIL: read more than the latest release's tag, or called gh, beside Homebrew"; exit 1; }
auto "$hb/bin" "$work/hb.txt"
# The same in a terminal, as ADR-185's laptop ran it: no question, and
# setup reads neither the terminal nor the piped script.
rm -f "$hb/bin/tiles.calls" "$work/hbhome/.local/bin/tiles-0.3.1-old"
: > "$work/brew.log"
old_copy
PATH="$work/fakebin:$work/hbhome/.local/bin:$hb/bin:$PATH" HOME="$work/hbhome" SHELL=/bin/zsh script -q "$work/hbtty.txt" env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS sh -c 'cat "$1" | sh' _ "$installer" < /dev/null > /dev/null
auto "$hb/bin" "$work/hbtty.txt"
# A failed brew upgrade stops there, the old copy kept.
: > "$work/brew.log"
old_copy
if PATH="$work/fakebin:$work/hbhome/.local/bin:$hb/bin:$PATH" HOME="$work/hbhome" BREW_EXIT=1 env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS sh "$installer" > "$work/hbfail.txt" 2>&1; then
  cat "$work/hbfail.txt"; echo "FAIL: a failed brew upgrade reported success"; exit 1
fi
grep -q "^tiles: brew upgrade tileshq/tap/tiles failed; nothing else was changed. Fix what brew printed above and run this script again, or set TILES_BIN_DIR to install a copy of your own\$" "$work/hbfail.txt" || { cat "$work/hbfail.txt"; echo "FAIL: a failed brew upgrade not named"; exit 1; }
[ -e "$work/hbhome/.local/bin/tiles" ] || { echo "FAIL: the old copy was moved after a failed brew upgrade"; exit 1; }
# With Homebrew's bin off PATH (its brew found another way), a terminal does
# not run Homebrew's tiles: like tiles update, install.sh updates the tiles
# in ~/.local/bin in place and runs no brew.
: > "$work/brew.log"
: > "$work/curl.log"
rm -f "$work/hbhome/.local/bin/tiles-0.3.1-old"
old_copy
mkdir -p "$work/brewonly"
ln -sf "$hb/bin/brew" "$work/brewonly/brew"
PATH="$work/fakebin:$work/hbhome/.local/bin:$work/brewonly:$PATH" HOME="$work/hbhome" env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO sh "$installer" > "$work/hboff.txt" 2>&1 < /dev/null || { cat "$work/hboff.txt"; echo "FAIL: install.sh with Homebrew's bin off PATH failed"; exit 1; }
[ ! -s "$work/brew.log" ] || { cat "$work/brew.log"; echo "FAIL: brew was run with its bin off PATH"; exit 1; }
grep -q "releases/download/v5.0.0/$name.tar.gz\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: the release was not downloaded with Homebrew's bin off PATH"; exit 1; }
grep -qF "  Tiles      (updated $work/hbhome/.local/bin/tiles from 0.3.1, tiles 5.0.0" "$work/hboff.txt" || { cat "$work/hboff.txt"; echo "FAIL: the tiles a terminal runs was not updated in place with Homebrew's bin off PATH"; exit 1; }
[ ! -e "$work/hbhome/.local/bin/tiles-0.3.1-old" ] || { ls -la "$work/hbhome/.local/bin"; echo "FAIL: a copy was moved aside with Homebrew's bin off PATH"; exit 1; }
[ "$(tail -n 1 "$work/hboff.txt")" = "Next time: tiles update" ] || { cat "$work/hboff.txt"; echo "FAIL: the run with Homebrew's bin off PATH does not end with the command for next time"; exit 1; }
# Homebrew's tap behind the release: a newer copy in ~/.local/bin stays,
# first on PATH, and the line says brew upgrade brings Homebrew's tiles
# level.
: > "$work/brew.log"
rm -f "$work/hbhome/.local/bin/tiles-0.3.1-old"
printf '#!/bin/sh\necho "tiles 15.0.0 (intent schema 1)"\n' > "$work/hbhome/.local/bin/tiles"
chmod +x "$work/hbhome/.local/bin/tiles"
PATH="$work/fakebin:$work/hbhome/.local/bin:$hb/bin:$PATH" HOME="$work/hbhome" env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS sh "$installer" > "$work/hblag.txt" 2>&1 < /dev/null || { cat "$work/hblag.txt"; echo "FAIL: install.sh with Homebrew's tap behind failed"; exit 1; }
[ "$(cat "$work/brew.log")" = "upgrade tileshq/tap/tiles" ] || { cat "$work/brew.log"; echo "FAIL: brew was not run with its tap behind"; exit 1; }
[ -x "$work/hbhome/.local/bin/tiles" ] && [ ! -e "$work/hbhome/.local/bin/tiles-15.0.0-old" ] || { ls -la "$work/hbhome/.local/bin"; echo "FAIL: the newer copy was moved aside"; exit 1; }
for row in \
  "  Your copy  ($work/hbhome/.local/bin/tiles, tiles 15.0.0, is left: Homebrew's tiles, 9.9.9, is behind it; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has 15.0.0)" \
  "  PATH       (a terminal runs $work/hbhome/.local/bin/tiles, tiles 15.0.0)"; do
  grep -qF "$row" "$work/hblag.txt" || { cat "$work/hblag.txt"; echo "FAIL: no step line: $row"; exit 1; }
done
[ "$(tail -n 1 "$work/hblag.txt")" = "Next time: tiles update" ] || { cat "$work/hblag.txt"; echo "FAIL: the run with Homebrew's tap behind does not end with the command for next time"; exit 1; }
# The same with Homebrew's bin first on PATH: nothing is moved, and the
# PATH line says Homebrew's tiles is behind, never that a shell forgets an
# old one.
: > "$work/brew.log"
PATH="$work/fakebin:$hb/bin:$work/hbhome/.local/bin:$PATH" HOME="$work/hbhome" env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS sh "$installer" > "$work/hblag2.txt" 2>&1 < /dev/null || { cat "$work/hblag2.txt"; echo "FAIL: install.sh with Homebrew's tap behind and its bin first failed"; exit 1; }
[ -x "$work/hbhome/.local/bin/tiles" ] && [ ! -e "$work/hbhome/.local/bin/tiles-15.0.0-old" ] || { ls -la "$work/hbhome/.local/bin"; echo "FAIL: the newer copy was moved aside with Homebrew's bin first"; exit 1; }
grep -qF "  PATH       (a terminal runs $hb/bin/tiles, not $work/hbhome/.local/bin/tiles, tiles 15.0.0; Homebrew's tiles, 9.9.9, is behind it; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has 15.0.0)" "$work/hblag2.txt" || { cat "$work/hblag2.txt"; echo "FAIL: no tap-lag PATH line with Homebrew's bin first"; exit 1; }
! grep -q "forgets the old one" "$work/hblag2.txt" || { cat "$work/hblag2.txt"; echo "FAIL: a shell is told to forget an old one though nothing moved"; exit 1; }
[ "$(tail -n 1 "$work/hblag2.txt")" = "Next time: tiles update" ] || { cat "$work/hblag2.txt"; echo "FAIL: the run with Homebrew's bin first does not end with the command for next time"; exit 1; }
# TILES_BIN_DIR names a folder of the user's own: brew is left alone.
: > "$work/brew.log"
old_copy
PATH="$hb/bin:$PATH" HOME="$work/hbhome" TILES_ARCHIVE="$work/release/$name.tar.gz" TILES_SUMS="$work/release/SHA256SUMS" TILES_BIN_DIR="$work/hbhome/.local/bin" sh "$installer" > "$work/hbdir.txt"
grep -qF "  Tiles      (updated $work/hbhome/.local/bin/tiles from 0.3.1, tiles 5.0.0" "$work/hbdir.txt" || { cat "$work/hbdir.txt"; echo "FAIL: TILES_BIN_DIR beside Homebrew did not update in place"; exit 1; }
[ ! -s "$work/brew.log" ] || { cat "$work/brew.log"; echo "FAIL: brew ran with TILES_BIN_DIR set"; exit 1; }

# Already the latest release (the fake curl's v5.0.0), it says so in one
# line and changes nothing: no brew, no download, well inside the time the
# fake brew below sleeps. Then an older Homebrew tiles is upgraded with
# Homebrew's own auto-update off, once only Tiles' tap has been brought up
# to date: another tap is left as it was, and a tap that cannot be fast-
# forwarded is left as it was and brew updates as it always does.
hb2="$work/hb2"
brewed2() { # <version>: Homebrew's tiles in $hb2 prints it
  rm -rf "$hb2/Cellar/tiles" "$hb2/bin/tiles"
  mkdir -p "$hb2/Cellar/tiles/$1/bin" "$hb2/bin"
  printf '#!/bin/sh\necho "tiles %s (chart schema 1)"\n' "$1" > "$hb2/Cellar/tiles/$1/bin/tiles"
  chmod +x "$hb2/Cellar/tiles/$1/bin/tiles"
  ln -s "../Cellar/tiles/$1/bin/tiles" "$hb2/bin/tiles"
}
brewed2 5.0.0
mkdir -p "$work/hb2home/.local/bin"
# Its upgrade sleeps 3 s, logs Homebrew's auto-update setting and installs
# 5.0.0.
cat > "$hb2/bin/brew" <<BREW
#!/bin/sh
case "\$1" in
  --cellar) echo "$hb2/Cellar" ;;
  --prefix|--repository) echo "$hb2" ;;
  *) echo "HOMEBREW_NO_AUTO_UPDATE=\${HOMEBREW_NO_AUTO_UPDATE:-} \$*" >> "$work/brew2.log"
     sleep 3
     rm -rf "$hb2/Cellar/tiles" "$hb2/bin/tiles"
     mkdir -p "$hb2/Cellar/tiles/5.0.0/bin"
     printf '#!/bin/sh\necho "tiles 5.0.0 (chart schema 1)"\n' > "$hb2/Cellar/tiles/5.0.0/bin/tiles"
     chmod +x "$hb2/Cellar/tiles/5.0.0/bin/tiles"
     ln -s ../Cellar/tiles/5.0.0/bin/tiles "$hb2/bin/tiles" ;;
esac
BREW
chmod +x "$hb2/bin/brew"
current() { # <label> <PATH> <HOME> <expected tiles>: one line, nothing run
  : > "$work/curl.log"
  rm -f "$work/brew2.log"
  start="$(date +%s)"
  cat "$installer" | PATH="$2" HOME="$3" SHELL=/bin/zsh env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO sh > "$work/now-$1.txt" 2>&1 || { cat "$work/now-$1.txt"; echo "FAIL: $1: install.sh with the latest release installed failed"; exit 1; }
  took=$(($(date +%s) - start))
  [ ! -e "$work/brew2.log" ] || { cat "$work/brew2.log"; echo "FAIL: $1: brew ran though the latest release is installed"; exit 1; }
  [ "$(cat "$work/now-$1.txt")" = "tiles at $4 is already 5.0.0, the latest release; nothing to do" ] || { cat "$work/now-$1.txt"; echo "FAIL: $1: not one line that says there is nothing to do"; exit 1; }
  [ "$(cat "$work/curl.log" | wc -l)" -eq 1 ] && grep -q "https://github.com/tileshq/tiles/releases/latest\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: $1: more than the latest release's tag was read"; exit 1; }
  [ "$took" -lt 3 ] || { echo "FAIL: $1: took $took s with the latest release installed"; exit 1; }
}
current homebrew "$work/fakebin:$hb2/bin:$PATH" "$work/hb2home" "$hb2/bin/tiles"
# The same with ~/.local/bin/tiles a link to Homebrew's: one tiles.
ln -s "$hb2/bin/tiles" "$work/hb2home/.local/bin/tiles"
current linked "$work/fakebin:$hb2/bin:$work/hb2home/.local/bin:$PATH" "$work/hb2home" "$hb2/bin/tiles"
rm "$work/hb2home/.local/bin/tiles"
# The same for install.sh's own copy, Homebrew's bin off PATH, and for both
# at the release, Homebrew's first.
printf '#!/bin/sh\necho "tiles 5.0.0 (chart schema 1)"\n' > "$work/hb2home/.local/bin/tiles"
chmod +x "$work/hb2home/.local/bin/tiles"
cp -p "$work/hb2home/.local/bin/tiles" "$work/own-current"
current own "$work/fakebin:$work/hb2home/.local/bin:$PATH" "$work/hb2home" "$work/hb2home/.local/bin/tiles"
# Both at the release, Homebrew's first: no brew runs, and install.sh's
# copy is moved aside, as tiles update does, so one tiles is left.
rm -f "$work/brew2.log"
cat "$installer" | PATH="$work/fakebin:$hb2/bin:$work/hb2home/.local/bin:$PATH" HOME="$work/hb2home" SHELL=/bin/zsh env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO sh > "$work/hbboth.txt" 2>&1 || { cat "$work/hbboth.txt"; echo "FAIL: install.sh with both copies at the latest release failed"; exit 1; }
[ ! -e "$work/brew2.log" ] || { cat "$work/brew2.log"; echo "FAIL: brew ran though Homebrew's tiles is the latest release"; exit 1; }
for row in \
  "  Homebrew   (has Tiles 5.0.0, the latest release; no brew upgrade needed)" \
  "  Old copy   (moved $work/hb2home/.local/bin/tiles, tiles 5.0.0, aside to $work/hb2home/.local/bin/tiles-5.0.0-old)"; do
  grep -qF "$row" "$work/hbboth.txt" || { cat "$work/hbboth.txt"; echo "FAIL: no step line: $row"; exit 1; }
done
mv "$work/hb2home/.local/bin/tiles-5.0.0-old" "$work/hb2home/.local/bin/tiles"
cmp -s "$work/own-current" "$work/hb2home/.local/bin/tiles" && [ "$(ls -A "$work/hb2home/.local/bin")" = tiles ] || { ls -la "$work/hb2home/.local/bin"; echo "FAIL: the copy at the latest release was changed"; exit 1; }
# Install.sh's own copy at the release first on PATH, Homebrew's older
# tiles later on it: that is not nothing to do. Homebrew is upgraded, as
# tiles update does, and the own copy is moved aside, so one tiles is left.
brewed2 4.0.0
rm -f "$work/brew2.log"
cat "$installer" | PATH="$work/fakebin:$work/hb2home/.local/bin:$hb2/bin:$PATH" HOME="$work/hb2home" SHELL=/bin/zsh env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO -u HOMEBREW_NO_AUTO_UPDATE sh > "$work/hbstale.txt" 2>&1 || { cat "$work/hbstale.txt"; echo "FAIL: install.sh with its own copy current and an older Homebrew tiles later on PATH failed"; exit 1; }
! grep -q "nothing to do" "$work/hbstale.txt" || { cat "$work/hbstale.txt"; echo "FAIL: nothing to do though Homebrew's tiles on PATH is older than the release"; exit 1; }
[ "$(cat "$work/brew2.log")" = "HOMEBREW_NO_AUTO_UPDATE= upgrade tileshq/tap/tiles" ] || { cat "$work/brew2.log"; echo "FAIL: brew upgrade did not run once for an older Homebrew tiles later on PATH"; exit 1; }
grep -qF "  Old copy   (moved $work/hb2home/.local/bin/tiles, tiles 5.0.0, aside to $work/hb2home/.local/bin/tiles-5.0.0-old)" "$work/hbstale.txt" || { cat "$work/hbstale.txt"; echo "FAIL: the own copy was not moved aside beside an upgraded Homebrew tiles"; exit 1; }
mv "$work/hb2home/.local/bin/tiles-5.0.0-old" "$work/hb2home/.local/bin/tiles"
# ADR-186's laptop: Homebrew's tiles is the latest release, an older
# copy of install.sh's first on PATH. No brew runs; the old copy is moved
# aside.
printf '#!/bin/sh\necho "tiles 0.3.1 (intent schema 1)"\n' > "$work/hb2home/.local/bin/tiles"
rm -f "$work/brew2.log"
cat "$installer" | PATH="$work/fakebin:$work/hb2home/.local/bin:$hb2/bin:$PATH" HOME="$work/hb2home" SHELL=/bin/zsh env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO sh > "$work/hbold.txt" 2>&1 || { cat "$work/hbold.txt"; echo "FAIL: install.sh with Homebrew's tiles current and an older copy first failed"; exit 1; }
[ ! -e "$work/brew2.log" ] || { cat "$work/brew2.log"; echo "FAIL: brew ran though Homebrew's tiles is the latest release"; exit 1; }
for row in \
  "  Homebrew   (has Tiles 5.0.0, the latest release; no brew upgrade needed)" \
  "  Old copy   (moved $work/hb2home/.local/bin/tiles, tiles 0.3.1, aside to $work/hb2home/.local/bin/tiles-0.3.1-old)"; do
  grep -qF "$row" "$work/hbold.txt" || { cat "$work/hbold.txt"; echo "FAIL: no step line: $row"; exit 1; }
done
rm "$work/hb2home/.local/bin/tiles-0.3.1-old"
# Homebrew's tiles older than the release: Tiles' tap, a clone of its
# origin, fast-forwards to the origin's new commit; another tap with a new
# commit upstream is not fetched; brew upgrades with its auto-update off.
command -v git >/dev/null || { echo "FAIL: git is not on PATH"; exit 1; }
g() { git -c user.name=Tiles -c user.email=tiles@example.invalid -c init.defaultBranch=main "$@"; }
tap_pair() { # <origin> <tap>: a clone at the origin's first commit, then a second commit upstream
  g init -q "$1"
  g -C "$1" commit -q --allow-empty -m first
  mkdir -p "$(dirname "$2")"
  g clone -q "$1" "$2"
  g -C "$1" commit -q --allow-empty -m second
}
tap_pair "$work/tap-origin" "$hb2/Library/Taps/tileshq/homebrew-tap"
tap_pair "$work/other-origin" "$hb2/Library/Taps/acme/homebrew-other"
other_was="$(git -C "$hb2/Library/Taps/acme/homebrew-other" rev-parse HEAD)"
brewed2 4.0.0
rm -f "$work/brew2.log"
: > "$work/curl.log"
cat "$installer" | PATH="$work/fakebin:$hb2/bin:$PATH" HOME="$work/hb2home" SHELL=/bin/zsh env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO -u HOMEBREW_NO_AUTO_UPDATE sh > "$work/hbup.txt" 2>&1 || { cat "$work/hbup.txt"; echo "FAIL: install.sh with an older Homebrew tiles failed"; exit 1; }
[ "$(cat "$work/brew2.log")" = "HOMEBREW_NO_AUTO_UPDATE=1 upgrade tileshq/tap/tiles" ] || { cat "$work/brew2.log"; echo "FAIL: brew upgrade did not run once with Homebrew's auto-update off"; exit 1; }
[ "$(git -C "$hb2/Library/Taps/tileshq/homebrew-tap" rev-parse HEAD)" = "$(git -C "$work/tap-origin" rev-parse HEAD)" ] || { echo "FAIL: Tiles' tap was not brought up to date before brew upgrade"; exit 1; }
[ "$(git -C "$hb2/Library/Taps/acme/homebrew-other" rev-parse HEAD)" = "$other_was" ] || { echo "FAIL: another tap was changed"; exit 1; }
[ -z "$(git -C "$hb2/Library/Taps/acme/homebrew-other" for-each-ref refs/remotes --contains "$(git -C "$work/other-origin" rev-parse HEAD)" 2>/dev/null)" ] || { echo "FAIL: another tap was fetched"; exit 1; }
grep -qF "  Tiles      (Homebrew's $hb2/bin/tiles, tiles 5.0.0)" "$work/hbup.txt" || { cat "$work/hbup.txt"; echo "FAIL: the upgraded Homebrew tiles is not named"; exit 1; }
! grep -q "/download/" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: downloaded beside Homebrew"; exit 1; }
# A tap with a commit of the user's own is never rewritten: it stays as it
# was and brew upgrades with its own auto-update, as before.
brewed2 4.0.0
rm -f "$work/brew2.log"
g -C "$hb2/Library/Taps/tileshq/homebrew-tap" commit -q --allow-empty -m mine
g -C "$work/tap-origin" commit -q --allow-empty -m third
mine="$(git -C "$hb2/Library/Taps/tileshq/homebrew-tap" rev-parse HEAD)"
PATH="$work/fakebin:$hb2/bin:$PATH" HOME="$work/hb2home" env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO -u HOMEBREW_NO_AUTO_UPDATE sh "$installer" > "$work/hbmine.txt" 2>&1 < /dev/null || { cat "$work/hbmine.txt"; echo "FAIL: install.sh with a tap of the user's own failed"; exit 1; }
[ "$(cat "$work/brew2.log")" = "HOMEBREW_NO_AUTO_UPDATE= upgrade tileshq/tap/tiles" ] || { cat "$work/brew2.log"; echo "FAIL: brew upgrade did not update as it always does when Tiles' tap cannot fast-forward"; exit 1; }
[ "$(git -C "$hb2/Library/Taps/tileshq/homebrew-tap" rev-parse HEAD)" = "$mine" ] || { echo "FAIL: a tap with the user's own commit was rewritten"; exit 1; }
# A tap pull that hangs, as an ssh asking for a passphrase does, is stopped
# once it has taken tap_secs (2 s in this copy), with what it started, and
# brew upgrades as it always does.
brewed2 4.0.0
rm -f "$work/brew2.log"
mkdir -p "$work/hanggit"
printf '#!/bin/sh\n[ "$3" = config ] && exit 1\nsleep 30 &\necho $! > "%s/gitchild.pid"\necho $$ > "%s/git.pid"\nwait\n' "$work" "$work" > "$work/hanggit/git"
chmod +x "$work/hanggit/git"
sed 's/^tap_secs=.*/tap_secs=2/' "$installer" > "$work/install-tap2.sh"
! cmp -s "$installer" "$work/install-tap2.sh" || { echo "FAIL: install.sh names no tap_secs"; exit 1; }
start="$(date +%s)"
PATH="$work/hanggit:$work/fakebin:$hb2/bin:$PATH" HOME="$work/hb2home" env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO -u HOMEBREW_NO_AUTO_UPDATE sh "$work/install-tap2.sh" > "$work/hbhang.txt" 2>&1 < /dev/null || { cat "$work/hbhang.txt"; echo "FAIL: install.sh with a tap pull that hangs failed"; exit 1; }
took=$(($(date +%s) - start))
[ "$(cat "$work/brew2.log")" = "HOMEBREW_NO_AUTO_UPDATE= upgrade tileshq/tap/tiles" ] || { cat "$work/brew2.log"; echo "FAIL: brew upgrade did not update as it always does after a tap pull that hangs"; exit 1; }
[ "$took" -lt 20 ] || { echo "FAIL: a tap pull that hangs held install.sh $took s"; exit 1; }
! kill -0 "$(cat "$work/git.pid")" 2>/dev/null || { echo "FAIL: the tap pull that hangs still runs"; exit 1; }
! kill -0 "$(cat "$work/gitchild.pid")" 2>/dev/null || { kill "$(cat "$work/gitchild.pid")"; echo "FAIL: a process the tap pull that hangs started still runs"; exit 1; }
# The tap pull's ssh fails at once rather than ask for a passphrase or a
# host key, unless the user names one of their own: GIT_SSH_COMMAND is
# passed on as it is, and with the tap's core.sshCommand or GIT_SSH set
# none is set, GIT_SSH left as it was. A git that records the
# GIT_SSH_COMMAND and GIT_SSH its pull sees runs the real git for the rest.
realgit="$(command -v git)"
mkdir -p "$work/sshgit"
cat > "$work/sshgit/git" <<EOF
#!/bin/sh
if [ "\$3" = pull ]; then printf '%s|%s\n' "\${GIT_SSH_COMMAND-unset}" "\${GIT_SSH-unset}" > "$work/gitssh.txt"; exit 1; fi
exec "$realgit" "\$@"
EOF
chmod +x "$work/sshgit/git"
tap_ssh() { # <label> <what the pull sees> <env arguments...>
  brewed2 4.0.0
  rm -f "$work/brew2.log" "$work/gitssh.txt"
  tap_label="$1" tap_seen="$2"
  shift 2
  PATH="$work/sshgit:$work/fakebin:$hb2/bin:$PATH" HOME="$work/hb2home" GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO -u HOMEBREW_NO_AUTO_UPDATE "$@" sh "$installer" > "$work/hbssh.txt" 2>&1 < /dev/null || { cat "$work/hbssh.txt"; echo "FAIL: $tap_label: install.sh failed"; exit 1; }
  [ "$(cat "$work/gitssh.txt")" = "$tap_seen" ] || { cat "$work/gitssh.txt"; echo "FAIL: $tap_label: the tap pull did not see GIT_SSH_COMMAND|GIT_SSH $tap_seen"; exit 1; }
}
tap_ssh "no ssh named" "ssh -o BatchMode=yes|unset" -u GIT_SSH_COMMAND -u GIT_SSH
tap_ssh "the user's GIT_SSH_COMMAND" "ssh -i /keys/mine|unset" -u GIT_SSH "GIT_SSH_COMMAND=ssh -i /keys/mine"
tap_ssh "the user's GIT_SSH" "unset|/keys/wrapper" -u GIT_SSH_COMMAND GIT_SSH=/keys/wrapper
git -C "$hb2/Library/Taps/tileshq/homebrew-tap" config core.sshCommand "ssh -i /keys/tap"
tap_ssh "the tap's core.sshCommand" "unset|unset" -u GIT_SSH_COMMAND -u GIT_SSH
git -C "$hb2/Library/Taps/tileshq/homebrew-tap" config --unset core.sshCommand
# Ctrl-C reaches install.sh alone, not the tap pull in its own process
# group: an INT while the pull runs stops the pull with what it started,
# and install.sh exits 130 with no brew run. It starts under job control,
# as from a terminal, so it does not ignore INT as a background job would.
brewed2 4.0.0
rm -f "$work/brew2.log" "$work/git.pid" "$work/gitchild.pid"
sed 's/^tap_secs=.*/tap_secs=30/' "$installer" > "$work/install-tap30.sh"
set -m
PATH="$work/hanggit:$work/fakebin:$hb2/bin:$PATH" HOME="$work/hb2home" env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO -u HOMEBREW_NO_AUTO_UPDATE sh "$work/install-tap30.sh" > "$work/hbint.txt" 2>&1 < /dev/null &
interrupted=$!
set +m
waited=0
while [ ! -s "$work/git.pid" ] && [ "$waited" -lt 100 ]; do sleep 0.1; waited=$((waited + 1)); done
[ -s "$work/git.pid" ] || { kill "$interrupted"; cat "$work/hbint.txt"; echo "FAIL: the tap pull did not start"; exit 1; }
kill -INT "$interrupted"
if wait "$interrupted"; then said=0; else said=$?; fi
[ "$said" = 130 ] || { cat "$work/hbint.txt"; echo "FAIL: install.sh interrupted during the tap pull exited $said, not 130"; exit 1; }
[ ! -e "$work/brew2.log" ] || { cat "$work/brew2.log"; echo "FAIL: brew ran after install.sh was interrupted"; exit 1; }
sleep 0.5
for f in git gitchild; do
  ! kill -0 "$(cat "$work/$f.pid")" 2>/dev/null || { kill "$(cat "$work/$f.pid")"; echo "FAIL: $f of the interrupted tap pull still runs"; exit 1; }
done

# The time-out stands whatever the pull does with TERM. One that ignores
# TERM, and one that exits 0 on it, a late success, while a process it
# started ignores TERM, are both ended with what they started, at most
# tap_grace seconds later, and brew upgrades as it always does; so is the
# second when install.sh is interrupted, which exits 130 with no brew run.
# Under bash --posix, as macOS's sh is.
mkdir -p "$work/stubgit"
stub_git() { # <body>: a git whose pull runs <body>, with the pid files of the hanging one
  printf '#!/bin/sh\n[ "$3" = config ] && exit 1\nwork="%s"\n%s\n' "$work" "$1" > "$work/stubgit/git"
  chmod +x "$work/stubgit/git"
}
# Runs install.sh, in the copy <installer>, for at most 25 s; sets stub_said,
# and took in whole seconds. <interrupt> sends it INT once the pull runs.
stub_install() { # <label> <installer> [interrupt]
  brewed2 4.0.0
  rm -f "$work/brew2.log" "$work/git.pid" "$work/gitchild.pid" "$work/git.term"
  start="$(date +%s)"
  set -m
  PATH="$work/stubgit:$work/fakebin:$hb2/bin:$PATH" HOME="$work/hb2home" env -u TILES_BIN_DIR -u TILES_ARCHIVE -u TILES_SUMS -u TILES_RELEASES_REPO -u TILES_REPO -u HOMEBREW_NO_AUTO_UPDATE /bin/bash --posix "$2" > "$work/hbstub.txt" 2>&1 < /dev/null &
  stub=$!
  set +m
  waited=0
  if [ -n "${3:-}" ]; then
    while { [ ! -s "$work/gitchild.pid" ] || [ ! -s "$work/git.pid" ]; } && [ "$waited" -lt 100 ]; do sleep 0.1; waited=$((waited + 1)); done
    kill -INT "$stub" 2>/dev/null || true
  fi
  waited=0
  while kill -0 "$stub" 2>/dev/null && [ "$waited" -lt 250 ]; do sleep 0.1; waited=$((waited + 1)); done
  if kill -0 "$stub" 2>/dev/null; then
    kill -KILL -- -"$stub" 2>/dev/null || true
    for f in git gitchild; do [ ! -s "$work/$f.pid" ] || kill -KILL "$(cat "$work/$f.pid")" 2>/dev/null || true; done
    cat "$work/hbstub.txt"; echo "FAIL: $1: install.sh still waited on the tap pull after 25 s"; exit 1
  fi
  if wait "$stub"; then stub_said=0; else stub_said=$?; fi
  took=$(($(date +%s) - start))
  # A process killed a moment ago may still be there to be reaped.
  waited=0
  for f in git gitchild; do
    [ -s "$work/$f.pid" ] || continue
    while kill -0 "$(cat "$work/$f.pid")" 2>/dev/null && [ "$waited" -lt 10 ]; do sleep 0.1; waited=$((waited + 1)); done
    ! kill -0 "$(cat "$work/$f.pid")" 2>/dev/null || { kill -KILL "$(cat "$work/$f.pid")"; cat "$work/hbstub.txt"; echo "FAIL: $1: $f of the tap pull still runs"; exit 1; }
  done
}
stub_git 'trap '"'"'echo TERM >> "$work/git.term"'"'"' TERM
echo $$ > "$work/git.pid"
while :; do sleep 1; done'
stub_install "a pull that ignores TERM" "$work/install-tap2.sh"
[ "$stub_said" = 0 ] || { cat "$work/hbstub.txt"; echo "FAIL: install.sh with a pull that ignores TERM failed"; exit 1; }
[ -s "$work/git.term" ] || { cat "$work/hbstub.txt"; echo "FAIL: the pull that ignores TERM was never sent TERM"; exit 1; }
[ "$(cat "$work/brew2.log")" = "HOMEBREW_NO_AUTO_UPDATE= upgrade tileshq/tap/tiles" ] || { cat "$work/brew2.log"; echo "FAIL: brew upgrade did not update as it always does after a pull that ignores TERM"; exit 1; }
[ "$took" -lt 20 ] || { echo "FAIL: a pull that ignores TERM held install.sh $took s"; exit 1; }
stub_git 'sh -c '"'"'trap "" TERM; echo $$ > "$1/gitchild.pid"; while :; do sleep 1; done'"'"' _ "$work" &
echo $$ > "$work/git.pid"
trap '"'"'exit 0'"'"' TERM
wait'
stub_install "a late success with a process that ignores TERM" "$work/install-tap2.sh"
[ "$stub_said" = 0 ] || { cat "$work/hbstub.txt"; echo "FAIL: install.sh with a late success failed"; exit 1; }
[ -s "$work/gitchild.pid" ] || { cat "$work/hbstub.txt"; echo "FAIL: the late success started nothing"; exit 1; }
[ "$(cat "$work/brew2.log")" = "HOMEBREW_NO_AUTO_UPDATE= upgrade tileshq/tap/tiles" ] || { cat "$work/brew2.log"; echo "FAIL: a pull that exited 0 only once its time was up counted as a refreshed tap"; exit 1; }
[ "$took" -lt 20 ] || { echo "FAIL: a late success held install.sh $took s"; exit 1; }
stub_install "an interrupted pull with a process that ignores TERM" "$work/install-tap30.sh" interrupt
[ "$stub_said" = 130 ] || { cat "$work/hbstub.txt"; echo "FAIL: install.sh interrupted during a pull with a process that ignores TERM exited $stub_said, not 130"; exit 1; }
[ ! -e "$work/brew2.log" ] || { cat "$work/brew2.log"; echo "FAIL: brew ran after install.sh was interrupted"; exit 1; }
[ "$took" -lt 20 ] || { echo "FAIL: an interrupted pull with a process that ignores TERM held install.sh $took s"; exit 1; }

# The nightly track: a nightly's archive installs only with the nightly
# key's signature under its namespace, tiles-nightly, and keeps the nightly
# track for tiles update; the release key never accepts a nightly, nor the
# nightly key a release. `sh -s nightly` reads the release list once and
# installs the newest build, a nightly or a newer release.
nv=5.0.1-nightly.20260102.7
nname="tiles-v$nv-$target"
mkdir "$work/$nname" "$work/release/v$nv"
sed "s/^echo \"tiles 5.0.0\"\$/echo \"tiles $nv\"/" "$work/$name/tiles" > "$work/$nname/tiles"
chmod +x "$work/$nname/tiles"
tar -czf "$work/release/v$nv/$nname.tar.gz" -C "$work" "$nname"
( cd "$work/release/v$nv" && shasum -a 256 "$nname.tar.gz" > SHA256SUMS )
nightly_install() { # <bin> <output> [tag]: install.sh with the nightly's archive, or the tag from curl
  if [ -n "${3:-}" ]; then
    PATH="$work/fakebin:$PATH" HOME="$work/nhome" TILES_STATE_DIR="$work/nstate" TILES_BIN_DIR="$1" env -u TILES_RELEASES_REPO -u TILES_REPO sh "$installer" "$3" > "$2" 2>&1
  else
    HOME="$work/nhome" TILES_STATE_DIR="$work/nstate" TILES_ARCHIVE="$work/release/v$nv/$nname.tar.gz" TILES_SUMS="$work/release/v$nv/SHA256SUMS" TILES_BIN_DIR="$1" sh "$installer" > "$2" 2>&1
  fi
}
for signed in "key tiles-nightly" "key tiles-release" "nightly tiles-release" "other tiles-nightly"; do
  sign "$work/release/v$nv/SHA256SUMS" "$work/${signed% *}" "${signed#* }"
  if nightly_install "$work/binnight" "$work/outnight.txt"; then cat "$work/outnight.txt"; echo "FAIL: a nightly signed by $signed installed"; exit 1; fi
  [ "$(cat "$work/outnight.txt")" = "tiles: SHA256SUMS is not signed by the Tiles nightly key; not installed" ] || { cat "$work/outnight.txt"; echo "FAIL: a nightly signed by $signed was not refused in one line"; exit 1; }
  [ ! -e "$work/binnight/tiles" ] && [ ! -e "$work/nstate/update-track" ] || { echo "FAIL: a refused nightly left a tiles or the track"; exit 1; }
done
sign "$work/release/v$nv/SHA256SUMS" "$work/nightly" tiles-nightly
nightly_install "$work/binnight" "$work/outnight.txt" || { cat "$work/outnight.txt"; echo "FAIL: a nightly signed by the nightly key was refused"; exit 1; }
grep -qF "(installed $work/binnight/tiles, tiles $nv" "$work/outnight.txt" || { cat "$work/outnight.txt"; echo "FAIL: the nightly was not installed"; exit 1; }
grep -qF "  Signature  (matches the nightly key)" "$work/outnight.txt" || { cat "$work/outnight.txt"; echo "FAIL: no nightly key step"; exit 1; }
grep -qF "  Track      (nightly: tiles update installs the newest build; tiles update --channel stable goes back)" "$work/outnight.txt" || { cat "$work/outnight.txt"; echo "FAIL: no track step"; exit 1; }
[ "$(cat "$work/nstate/update-track")" = nightly ] && [ -n "$(find "$work/nstate/update-track" -perm 600)" ] || { ls -l "$work/nstate"; echo "FAIL: the nightly track was not kept, owner-only"; exit 1; }
# A release signed with the nightly key, under either namespace, is refused.
cp -R "$work/release" "$work/relsig"
for ns in tiles-nightly tiles-release; do
  sign "$work/relsig/SHA256SUMS" "$work/nightly" "$ns"
  if TILES_ARCHIVE="$work/relsig/$name.tar.gz" TILES_SUMS="$work/relsig/SHA256SUMS" TILES_BIN_DIR="$work/binr" sh "$installer" > "$work/outr.txt" 2>&1; then cat "$work/outr.txt"; echo "FAIL: a release signed by the nightly key ($ns) installed"; exit 1; fi
  grep -qx "tiles: SHA256SUMS is not signed by the Tiles release key; not installed" "$work/outr.txt" || { cat "$work/outr.txt"; echo "FAIL: wrong refusal of a release signed by the nightly key"; exit 1; }
done
# sh -s nightly: the newest among the list's tags, read once over HTTPS.
rm -r "$work/binnight" "$work/nstate"
printf '[\n  {\n    "tag_name": "v5.0.0",\n    "draft": false\n  },\n  {\n    "tag_name": "v%s",\n    "draft": false\n  },\n  {\n    "tag_name": "v5.0.2-rc.1"\n  },\n  {\n    "tag_name": "v5.0.0-nightly.20260101.6"\n  }\n]\n' "$nv" > "$work/release/releases?per_page=30"
: > "$work/curl.log"
nightly_install "$work/binnight" "$work/outnight.txt" nightly || { cat "$work/outnight.txt"; echo "FAIL: sh -s nightly failed"; exit 1; }
grep -qF "(installed $work/binnight/tiles, tiles $nv" "$work/outnight.txt" || { cat "$work/outnight.txt"; echo "FAIL: sh -s nightly did not install the newest build"; exit 1; }
[ "$(cat "$work/nstate/update-track")" = nightly ] || { echo "FAIL: sh -s nightly kept no track"; exit 1; }
grep -q -- "--proto =https --proto-redir =https .* https://api.github.com/repos/tileshq/tiles/releases?per_page=30\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: the release list was not read over HTTPS"; exit 1; }
grep -q -- "--connect-timeout 10 --speed-limit 1024 --speed-time 30 -fsSL https://api.github.com/repos/tileshq/tiles/releases?per_page=30\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: the release list was not read with the connect and stall limits"; exit 1; }
! grep -- "--max-time .*/releases?per_page=30\$" "$work/curl.log" || { echo "FAIL: the release list's read has a total time limit"; exit 1; }
grep -q "https://github.com/tileshq/tiles/releases/download/v$nv/$nname.tar.gz\$" "$work/curl.log" && ! grep -q "/latest\$" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: sh -s nightly downloaded something else"; exit 1; }
# A release newer than every nightly is the newest build: the release key's.
printf '[{"tag_name":"v5.0.0","draft":false},{"tag_name":"v4.9.9-nightly.20260101.6","draft":false}]' > "$work/release/releases?per_page=30"
nightly_install "$work/binl" "$work/outl.txt" nightly || { cat "$work/outl.txt"; echo "FAIL: sh -s nightly with a newer release failed"; exit 1; }
grep -qF "(installed $work/binl/tiles, tiles 5.0.0" "$work/outl.txt" && grep -qF "  Signature  (matches the release key)" "$work/outl.txt" || { cat "$work/outl.txt"; echo "FAIL: sh -s nightly did not take the newer release"; exit 1; }
# With no nightly key pinned, a nightly is refused in one line before any
# of its files is downloaded: by tag, by sh -s nightly and by hand.
nokey="$work/install-nokey.sh"
printf '[{"tag_name":"v5.0.0","draft":false},{"tag_name":"v%s","draft":false}]' "$nv" > "$work/release/releases?per_page=30"
sed -e "s|^signing_key=.*|signing_key='$(cat "$work/key.pub")'|" -e "s|^nightly_signing_key=.*|nightly_signing_key=''|" "$here/install.sh" > "$nokey"
for how in "v$nv" nightly; do
  : > "$work/curl.log"
  if PATH="$work/fakebin:$PATH" HOME="$work/nhome" TILES_STATE_DIR="$work/nkstate" TILES_BIN_DIR="$work/binnk" env -u TILES_RELEASES_REPO -u TILES_REPO sh "$nokey" "$how" > "$work/outnk.txt" 2>&1; then cat "$work/outnk.txt"; echo "FAIL: a nightly installed with no nightly key pinned ($how)"; exit 1; fi
  [ "$(cat "$work/outnk.txt")" = "tiles: v$nv is a nightly build, and this install.sh pins no nightly key to check its signature with; not installed; the install.sh on its own release page pins one, so run curl -fsSL https://github.com/tileshq/tiles/releases/download/v$nv/install.sh | sh -s v$nv, or run this install.sh with no tag for the latest release" ] || { cat "$work/outnk.txt"; echo "FAIL: with no nightly key a nightly was not refused in one line ($how)"; exit 1; }
  ! grep -q "/releases/download/" "$work/curl.log" || { cat "$work/curl.log"; echo "FAIL: with no nightly key a nightly's files were downloaded ($how)"; exit 1; }
  [ ! -e "$work/binnk/tiles" ] && [ ! -e "$work/nkstate/update-track" ] || { echo "FAIL: a refused nightly left a tiles or the track ($how)"; exit 1; }
done
if HOME="$work/nhome" TILES_STATE_DIR="$work/nkstate" TILES_ARCHIVE="$work/release/v$nv/$nname.tar.gz" TILES_SUMS="$work/release/v$nv/SHA256SUMS" TILES_BIN_DIR="$work/binnk" sh "$nokey" > "$work/outnk.txt" 2>&1; then cat "$work/outnk.txt"; echo "FAIL: a nightly archive installed with no nightly key pinned"; exit 1; fi
[ "$(cat "$work/outnk.txt")" = "tiles: $nname.tar.gz is a nightly build, and this install.sh pins no nightly key to check its signature with; not installed; the install.sh on its own release page pins one, so run curl -fsSL https://github.com/tileshq/tiles/releases/download/v$nv/install.sh | sh -s v$nv, or run this install.sh with no tag for the latest release" ] || { cat "$work/outnk.txt"; echo "FAIL: with no nightly key a nightly archive was not refused in one line"; exit 1; }
printf '[]' > "$work/release/releases?per_page=30"
if nightly_install "$work/bine" "$work/oute.txt" nightly; then echo "FAIL: an empty list installed"; exit 1; fi
grep -qx "tiles: the release list of tileshq/tiles names no release or nightly build" "$work/oute.txt" || { cat "$work/oute.txt"; echo "FAIL: an empty list was not refused in one line"; exit 1; }
rm "$work/release/releases?per_page=30"

# tiles shell off sticks across install.sh (ADR-192), with the tiles built
# here in a signed archive of its own (TILES_BUILT, else target/debug/tiles,
# which cargo test builds): a first install wires zsh and bash, tiles shell
# off takes Tiles' lines out, and the next install, whose tiles setup --auto
# runs, leaves them out and says so; after tiles shell on, the next install
# keeps them. No coding tool is on its PATH, so setup starts none.
built="${TILES_BUILT:-$here/../target/debug/tiles}"
real_said=
if [ -x "$built" ]; then
  real_version="$("$built" --version < /dev/null | sed -n '1s/^tiles \([A-Za-z0-9.+_-]*\).*/\1/p')"
  real="tiles-v$real_version-$target"
  mkdir -p "$work/real/$real" "$work/realhome"
  cp "$built" "$work/real/$real/tiles"
  tar -czf "$work/real/$real.tar.gz" -C "$work/real" "$real"
  ( cd "$work/real" && shasum -a 256 "$real.tar.gz" > SHA256SUMS )
  sign "$work/real/SHA256SUMS"
  printf '# the user'"'"'s .zshrc\n' > "$work/realhome/.zshrc"
  printf '# the user'"'"'s .bashrc\n' > "$work/realhome/.bashrc"
  # PATH less every folder that holds a coding tool Tiles sets up.
  bare_path=
  old_ifs="$IFS"; IFS=:
  for d in $PATH; do
    case "$d" in "$work"/*) continue ;; esac
    tool=
    for h in claude codex opencode pi; do [ ! -x "$d/$h" ] || tool=yes; done
    [ -n "$tool" ] || bare_path="$bare_path${bare_path:+:}$d"
  done
  IFS="$old_ifs"
  real_tiles() { # <args...>: the installed tiles, as a terminal runs it
    PATH="$work/realbin:$bare_path" HOME="$work/realhome" SHELL=/bin/zsh env -u XDG_CONFIG_HOME -u TILES_CONFIG_DIR -u ZDOTDIR "$work/realbin/tiles" "$@" < /dev/null
  }
  real_install() { # <output>
    PATH="$work/realbin:$bare_path" HOME="$work/realhome" SHELL=/bin/zsh TILES_ARCHIVE="$work/real/$real.tar.gz" TILES_SUMS="$work/real/SHA256SUMS" TILES_BIN_DIR="$work/realbin" env -u XDG_CONFIG_HOME -u TILES_CONFIG_DIR -u ZDOTDIR sh "$installer" < /dev/null > "$1" 2>&1 || { cat "$1"; echo "FAIL: install.sh with the built tiles failed"; exit 1; }
  }
  # Each startup file in the home, and Tiles' shell script, as one text.
  real_shell() {
    for f in "$work/realhome"/.zshrc "$work/realhome"/.bash* "$work/realhome"/.profile "$work/realhome/.config/tiles/shell.sh"; do
      [ ! -e "$f" ] || { echo "== $f"; cat "$f"; }
    done
  }
  real_install "$work/real1.txt"
  grep -q "# Added by tiles setup:" "$work/realhome/.zshrc" && grep -q "# Added by tiles setup:" "$work/realhome/.bashrc" || { cat "$work/real1.txt"; real_shell; echo "FAIL: a first install did not wire zsh and bash"; exit 1; }
  wired="$(real_shell)"
  real_tiles shell off > "$work/realoff.txt" 2>&1 || { cat "$work/realoff.txt"; echo "FAIL: tiles shell off failed"; exit 1; }
  off="$(real_shell)"
  ! grep -q "# Added by tiles setup:" "$work/realhome/.zshrc" "$work/realhome/.bashrc" || { real_shell; echo "FAIL: tiles shell off left Tiles' lines"; exit 1; }
  real_install "$work/real2.txt"
  [ "$(real_shell)" = "$off" ] || { cat "$work/real2.txt"; real_shell; echo "FAIL: an install after tiles shell off put Tiles' shell lines back"; exit 1; }
  grep -q "The shell stays off, as tiles shell off left it; tiles shell on wires it\.$" "$work/real2.txt" || { cat "$work/real2.txt"; echo "FAIL: an install after tiles shell off did not say the shell stays off"; exit 1; }
  real_tiles shell on > "$work/realon.txt" 2>&1 || { cat "$work/realon.txt"; echo "FAIL: tiles shell on failed"; exit 1; }
  [ "$(real_shell)" = "$wired" ] || { cat "$work/realon.txt"; real_shell; echo "FAIL: tiles shell on did not wire the shell as setup did"; exit 1; }
  real_install "$work/real3.txt"
  [ "$(real_shell)" = "$wired" ] || { cat "$work/real3.txt"; real_shell; echo "FAIL: an install after tiles shell on changed the shell"; exit 1; }
  ! grep -q "stays off" "$work/real3.txt" || { cat "$work/real3.txt"; echo "FAIL: an install after tiles shell on says the shell stays off"; exit 1; }
  real_said=", and with the tiles built here an install after tiles shell off leaves the shell lines out until tiles shell on"
else
  echo "skip: no built tiles at $built, so the tiles shell off check did not run; cargo build -p tiles-cli first, or set TILES_BUILT"
fi

echo "install.sh: good archive installs, with the folder off PATH it says tiles setup adds it for zsh, bash and fish and names no file for another shell, tampered archive refused, SHA256SUMS rewritten under an old signature, signed by another key or namespace, or unsigned is refused in one line (locally and from a release), install.sh pins the release key, docs/install.md pins the key and the script's hash, quarantine removed, a binary that does not run, names another release or keeps its quarantine flag is refused and the working tiles it was to replace is kept byte for byte, which it says, as it is when INT, HUP or TERM stops the install, which leaves no temporary file or working folder, tiles setup --auto runs with nothing to read and asks nothing, in a terminal or not, piped into sh or not, and a tiles without --auto runs setup --yes, curl reads only the releases repository, TILES_RELEASES_REPO or TILES_REPO over HTTPS, redirects included, the latest release's tag from its redirect in one request that follows no other, a renamed one's followed, each read giving up connecting after 10 s and stopping once stalled for 30 s, each but the release list's and the archive's also past 120 s in all, those two having no total limit and relying on the stall guard, which holds with the real curl over TLS for a read that stalls and an archive that arrives slowly or stops arriving, a curlrc's cacert and connect-to used but never its include or insecure, and gh is never called, a bad tag, any tag tiles update does not take or a failed download installs nothing, run again it updates in place and says from which version, keeps a tiles newer than the latest release byte for byte and says an older release named by a tag or TILES_ARCHIVE is a downgrade, with Homebrew's tiles it runs brew upgrade and moves the old copy aside, or, with Homebrew's bin off PATH, updates the tiles a terminal runs in place, leaves a newer copy while Homebrew's tap is behind, with the latest release installed says so in one line and runs no brew, downloads nothing and sets nothing up, but upgrades an older Homebrew tiles later on PATH, upgrades an older Homebrew tiles with only Tiles' tap brought up to date and Homebrew's auto-update off, or as brew always does once a tap pull that hangs, ignores TERM, or exits 0 late while a process it started ignores TERM is stopped with what it started, the tap pull's ssh asking nothing unless GIT_SSH_COMMAND, core.sshCommand or GIT_SSH names the user's own, an interrupted install.sh stops the tap pull with what it started, one that ignores TERM included, and exits 130, every run ends with tiles update for next time, and a nightly installs only with the nightly key, is refused before any download while none is pinned, and keeps the nightly track, which sh -s nightly reads from the release list$real_said"
