#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume
# ROW_W, ROW_T, ROW_TRACE, ROW_FIXTURE exported by launcher via env file
. /Users/lume/b22/harness/p1-env.sh
W=$ROW_W
T=$ROW_T
export HOME=$G/b22/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$ROW_TRACE
export T W
mkdir -p $W/bin $W/cache && cd $W
sleep 1
echo "cols=$(tput cols) rows=$(tput lines)" > "$W/size.txt"
exec $T pane "$ROW_FIXTURE" --trace "$ROW_TRACE"
