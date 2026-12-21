#!/bin/zsh
mkdir -p /tmp/tiles-final-rex/scratch
SCRATCH=$(mktemp -d /tmp/tiles-final-rex/scratch/b-hy4-XXXXXX)
export HOME="$SCRATCH"
export PATH="/Users/lume/agent/repos/tiles/target/release:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export TILES_UPDATE_CHECK=off
export TILES_TRACE="/tmp/tiles-final-rex/logs/b-hy4-trace.txt"
export TILES_CACHE_DIR="/tmp/tiles-final-rex/logs/b-hy4-cache"
mkdir -p "$HOME/.config/opencode" "$TILES_CACHE_DIR"
cat > "$HOME/.config/opencode/opencode.json" << 'EOF'
{
  "$schema": "https://opencode.ai/config.json",
  "model": "opencode/hy4-flash-free"
}
EOF
cd /tmp
echo "scratch HOME=$HOME" | tee /tmp/tiles-final-rex/logs/b-hy4-home.txt
echo "model=opencode/hy4-flash-free" | tee /tmp/tiles-final-rex/logs/b-hy4-model.txt
echo "tiles=$(tiles --version)"
echo "sha=$(git -C /Users/lume/agent/repos/tiles rev-parse HEAD)"
stty size | tee /tmp/tiles-final-rex/logs/b-hy4-stty.txt
exec tiles run opencode --auto
