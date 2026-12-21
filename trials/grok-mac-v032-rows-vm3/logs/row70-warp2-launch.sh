#!/bin/zsh
export HOME="/tmp/tiles-vm3/scratch/row70-warp-zQ7IQW"
export PATH="/Users/lume/agent/repos/tiles/target/release:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export TILES_UPDATE_CHECK=off
export TILES_TRACE="/tmp/tiles-vm3/logs/row70-warp2-trace.txt"
export TILES_CACHE_DIR="/tmp/tiles-vm3/logs/row70-warp2-cache"
mkdir -p "$HOME" "$TILES_CACHE_DIR"
cd /tmp
echo "scratch HOME=$HOME"
stty size
exec /Users/lume/agent/repos/tiles/target/release/tiles run opencode --model opencode/deepseek-v4.1-flash-free --auto
