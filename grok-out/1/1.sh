#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
export HOME="$GROKHOME/b17/home" PATH="$GROKHOME/b17/home/.local/bin:$GROKHOME/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin" TILES_TRACE="$GROKHOME/b17/out/1-trace.txt"
mkdir -p "$HOME/ws/1" && cd "$HOME/ws/1"
echo "job 1 row script: install/update ran in a plain scratch shell; this script reprints the v0.3.3 identity"
tiles --version
command -v tiles
file "$(command -v tiles)"
