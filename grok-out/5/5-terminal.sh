#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
export HOME="/Users/lume/b17/home" PATH="/Users/lume/b17/home/.local/bin:/Users/lume/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin" TILES_TRACE="/Users/lume/b17/out/5-terminal-trace.txt"
mkdir -p "$HOME/ws/5" && cd "$HOME/ws/5"
{
  echo "published v0.3.3 binary"
  tiles --version
  tiles check
  echo "exit $?"
  tiles doctor
} 2>&1 | tee "/Users/lume/b17/out/5-terminal.txt"
echo
echo "(waiting)"
read -r _
