#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
if env | grep -E '^(HERDR_|WARP_|TMUX|TMUX_PANE|STY)'; then
  echo "VOID row"
  exit 3
fi
G=/Users/lume
W=$G/b26/ws/G6a
T=$G/b26/bin/tiles-c3342e05-pane
export HOME=$G/b26/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b26/out/G6a-trace.txt
export TILES_SCALE=1
mkdir -p $W/bin $W/cache && cd $W
echo "cols=$(tput cols) rows=$(tput lines)" > "$W/size-before.txt"
# leave a shell so the agent can split and start pane by hand
echo "G6a shell ready cols=$(tput cols) rows=$(tput lines)"
echo "G6A_READY" > $W/ready
exec bash --noprofile --norc
