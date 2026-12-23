#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
export TILES_UPDATE_CHECK=off TILES_TRACE=/Users/lume/agent/repos/tiles/grok-out/C/pr130-trace.txt
export PATH="$HOME/.opencode/bin:/opt/homebrew/bin:$PATH"
cd /Users/lume/agent/repos/tiles
exec $HOME/b15/bin/tiles-34d9b8ae run opencode
