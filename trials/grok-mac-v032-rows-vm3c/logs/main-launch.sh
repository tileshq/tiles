#!/bin/zsh
SCRATCH=$(mktemp -d /tmp/tiles-vm3c/scratch/main-XXXXXX)
export HOME="$SCRATCH"
export PATH="/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export TILES_UPDATE_CHECK=off
export TILES_TRACE="/tmp/tiles-vm3c/logs/main-trace.txt"
export TILES_CACHE_DIR="/tmp/tiles-vm3c/logs/main-cache"
mkdir -p "$HOME" "$TILES_CACHE_DIR"
cd /tmp
echo "scratch HOME=$HOME" | tee /tmp/tiles-vm3c/logs/main-home.txt
echo "tiles=$("/tmp/tiles-vm3c/src-8362d419/target/release/tiles" --version)"
echo "sha=$(git -C /tmp/tiles-vm3c/src-8362d419 rev-parse HEAD)"
stty size | tee /tmp/tiles-vm3c/logs/main-stty.txt
exec /tmp/tiles-vm3c/src-8362d419/target/release/tiles run opencode --model opencode/hy4-flash-free --auto
