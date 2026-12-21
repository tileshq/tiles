#!/bin/zsh
SCRATCH=$(mktemp -d /tmp/tiles-vm3b/scratch/v031-rex-XXXXXX)
export HOME="$SCRATCH"
export PATH="/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export TILES_UPDATE_CHECK=off
export TILES_TRACE="/tmp/tiles-vm3b/logs/v031-rex-trace.txt"
export TILES_CACHE_DIR="/tmp/tiles-vm3b/logs/v031-rex-cache"
mkdir -p "$HOME" "$TILES_CACHE_DIR"
cd /tmp
echo "scratch HOME=$HOME" | tee /tmp/tiles-vm3b/logs/v031-rex-home.txt
echo "tiles=$("/tmp/tiles-vm3b/bin/tiles-v0.3.1-aarch64-apple-darwin/tiles" --version)"
stty size | tee /tmp/tiles-vm3b/logs/v031-rex-stty.txt
exec /tmp/tiles-vm3b/bin/tiles-v0.3.1-aarch64-apple-darwin/tiles run opencode --model opencode/deepseek-v4.1-flash-free --auto
