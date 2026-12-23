#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
export TILES_UPDATE_CHECK=off TILES_TRACE=$HOME/b16/out/G3-main-trace.txt
export PATH="$HOME/.opencode/bin:$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin:$PATH"

mkdir -p $HOME/b16/ws/G3-main && cd $HOME/b16/ws/G3-main
exec $HOME/b16/bin/tiles-2cbfbd1c run opencode
