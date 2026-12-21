#!/bin/zsh
mkdir -p /tmp/tiles-final-rex/scratch
SCRATCH=$(mktemp -d /tmp/tiles-final-rex/scratch/a-XXXXXX)
export HOME="$SCRATCH"
export PATH="/Users/lume/agent/repos/tiles/target/release:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
export TILES_UPDATE_CHECK=off
export TILES_TRACE="/tmp/tiles-final-rex/logs/a-trace.txt"
export TILES_CACHE_DIR="/tmp/tiles-final-rex/logs/a-cache"
mkdir -p "$HOME/.config/opencode" "$TILES_CACHE_DIR"
cat > "$HOME/.config/opencode/opencode.json" << 'EOF'
{
  "$schema": "https://opencode.ai/config.json",
  "model": "opencode/deepseek-v4.1-flash-free"
}
EOF
cd /tmp
echo "scratch HOME=$HOME" | tee /tmp/tiles-final-rex/logs/a-home.txt
echo "model=opencode/deepseek-v4.1-flash-free" | tee /tmp/tiles-final-rex/logs/a-model.txt
echo "tiles=$(tiles --version)"
echo "sha=$(git -C /Users/lume/agent/repos/tiles rev-parse HEAD)"
stty size | tee /tmp/tiles-final-rex/logs/a-stty.txt
exec tiles run opencode --auto
