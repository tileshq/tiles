#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b39/ws/G7
export HOME=$G/b39/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b39/out/G7-trace.txt
export T=$G/b39/bin/head/tiles W TILES_SCALE=1
mkdir -p $W/bin $W/cache $G/b39/out && cd $W
export CARD_JSON=$G/b39/src/head/fixtures/pane/dashboard.json
cp $G/b39/s3.py $W/bin/codex && chmod 755 $W/bin/codex
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
sleep 1; echo "cols=$(tput cols) rows=$(tput lines)" > $W/size.txt
exec $T run codex
