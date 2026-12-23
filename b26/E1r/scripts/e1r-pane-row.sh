#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
if env | grep -E '^(HERDR_|WARP_|TMUX|TMUX_PANE|STY)'; then
  echo "VOID row"
  exit 3
fi
G=/Users/lume
. $G/b26/harness/e1r-pane-env.sh
W=$ROW_W
T=$ROW_T
FIX=$ROW_FIXTURE
COLS=$ROW_COLS
export HOME=$G/b26/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b26/out/E1r-pane-trace.txt
export TILES_SCALE=1
export TILES_COLS=$COLS
mkdir -p $W/bin $W/cache && cd $W
echo "cols=$(tput cols) rows=$(tput lines)" > "$W/size.txt"
TILES_SCALE=1 exec $T pane "$FIX" --trace $G/b26/out/E1r-pane-trace.txt
