#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
export HOME="/Users/lume/b17/home" PATH="/Users/lume/b17/home/.local/bin:/Users/lume/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin" TILES_TRACE="/Users/lume/b17/out/2-trace.txt"
mkdir -p "$HOME/ws/2" && cd "$HOME/ws/2"
echo "job 2 row script: renders ran in a plain scratch shell"
tiles --version
