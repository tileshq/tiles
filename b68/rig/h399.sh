#!/bin/bash
# h399.sh <label> <G>: tiles doctor's terminal lines from the shell this is typed in,
# for the #399 head build and the main build. HERDR_* stay set on purpose: the row is
# about a terminal started from a herdr pane. Writes $G/b68/out/H399/<label>-*.txt.
L=$1; G=$2; O=$G/b68/out/H399
[ -n "$L" ] && [ -d "$G/b68/bin" ] || { echo "usage: h399.sh <label> <real home>"; exit 2; }
mkdir -p "$O" "$G/b68/ws"
{ echo "label $L"; date -u +%Y-%m-%dT%H:%M:%SZ; echo "tty $(tty)"
  echo "env names (values not logged):"
  env | awk -F= '/^(HERDR|WARP|TMUX|STY|KITTY|ITERM|GHOSTTY|LC_TERMINAL|TERMINFO)/ {print "  " $1}'
  env | grep -E '^(TERM|TERM_PROGRAM|TERM_PROGRAM_VERSION|COLORTERM)=' | sed 's/^/  /'
} > "$O/$L-env.txt"
cat "$O/$L-env.txt"
for b in 399 main; do
  T=$G/b68/bin/$b/tiles
  [ "$(basename "$T")" = tiles ] && [ -x "$T" ] || { echo "== $L $b: no binary at $T"; continue; }
  env -u TMUX -u TMUX_PANE -u STY TILES_UPDATE_CHECK=off TILES_CACHE_DIR="$G/b68/ws/H399-$L-$b" \
    "$T" doctor > "$O/$L-$b-doctor.txt" 2>&1
  echo "doctor rc $?" >> "$O/$L-$b-doctor.txt"
  echo "== $L $b ($("$T" --version 2>&1 | head -1))"
  grep -A1 '^terminal:' "$O/$L-$b-doctor.txt"
done | tee "$O/$L-terminal.txt"
