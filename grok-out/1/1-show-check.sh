#!/bin/bash
export GROKHOME="/Users/lume"
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
export HOME="$GROKHOME/b17/home" PATH="$GROKHOME/b17/home/.local/bin:$GROKHOME/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin" TILES_TRACE="$GROKHOME/b17/out/1-trace.txt"
mkdir -p "$HOME/ws/1" && cd "$HOME/ws/1"
clear
echo "published v0.3.3 binary — job 1 still 1-check"
echo
echo "=== tiles --version ==="
tiles --version
echo
echo "=== tiles check ==="
tiles check
echo "exit $?"
echo
echo "=== tiles doctor ==="
tiles doctor
echo
echo "(waiting for still)"
read -r _
