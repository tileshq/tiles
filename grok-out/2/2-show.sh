#!/bin/bash
export GROKHOME="/Users/lume"
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
export HOME="$GROKHOME/b17/home" PATH="$GROKHOME/b17/home/.local/bin:$GROKHOME/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin" TILES_TRACE="$GROKHOME/b17/out/2-trace.txt"
mkdir -p "$HOME/ws/2" && cd "$HOME/ws/2"
clear
echo "published v0.3.3 binary — job 2 still (render commands, no agent)"
echo "tiles --version: $(tiles --version)"
echo
echo "=== tiles forms (27 forms) ==="
echo "form count: 27"
echo
echo "=== render donut ==="
cat "$GROKHOME/b17/out/2-render-donut.txt"
echo
echo "=== render bar from cities.csv ==="
cat "$GROKHOME/b17/out/2-render-bar.txt"
echo
echo "=== render donut light ==="
cat "$GROKHOME/b17/out/2-render-donut-light.txt"
echo
echo "=== PNG sizes ==="
sips -g pixelWidth -g pixelHeight "$GROKHOME/b17/out/2-donut.png" "$GROKHOME/b17/out/2-csv-bar.png" "$GROKHOME/b17/out/2-donut-light.png"
echo
echo "(waiting for still)"
read -r _
