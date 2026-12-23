#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G="/Users/lume"
export HOME="$G/b18/home" PATH="$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin" TILES_UPDATE_CHECK=off TILES_TRACE="$G/b18/out/pr182-1-trace.txt"
mkdir -p "$HOME/ws/pr182" && cd "$HOME/ws/pr182"
exec "$G/b18/bin/tiles-28068c7f" run opencode
