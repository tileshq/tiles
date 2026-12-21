#!/bin/zsh
SCRATCH=$(mktemp -d /tmp/tiles-vm3c/scratch/pre-hy4-XXXXXX)
export HOME="$SCRATCH"
export PATH="/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export TILES_UPDATE_CHECK=off
export TILES_TRACE="/tmp/tiles-vm3c/logs/pre-hy4-trace.txt"
export TILES_CACHE_DIR="/tmp/tiles-vm3c/logs/pre-hy4-cache"
mkdir -p "$HOME" "$TILES_CACHE_DIR"
cd /tmp
echo "scratch HOME=$HOME" | tee /tmp/tiles-vm3c/logs/pre-hy4-home.txt
echo "tiles=$("/tmp/tiles-vm3b/src-90196558/target/release/tiles" --version)"
echo "sha=$(git -C /tmp/tiles-vm3b/src-90196558 rev-parse HEAD)"
stty size | tee /tmp/tiles-vm3c/logs/pre-hy4-stty.txt
exec /tmp/tiles-vm3b/src-90196558/target/release/tiles run opencode --model opencode/hy4-flash-free --auto
