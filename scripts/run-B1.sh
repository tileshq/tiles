#!/bin/bash
set -u
JOB=B1
. /Users/lume/b21/harness/common.sh
CELL=8x17
START=$(python3 -c 'import time; print(time.time())')
RES=$B21/out/B1-results-work.txt
: > "$RES"
log() { echo "$*" | tee -a "$RES"; }

log "B1 start $(date)"
log "plain build"
log "iTerm2 $(defaults read /Applications/iTerm.app/Contents/Info CFBundleShortVersionString)"
log "lib sha256 $(shasum -a 256 $B21/lib/lib.sh | awk '{print $1}')"
log "heads: main listed 9b08a38f (live main moved to b4afd01e); PR 106 bdc624d5"
log "Grok weekly %: N/A"

run_side() {
  local b=$1 T=$2
  log "=== B1 side $b binary $T ==="
  fresh_home
  prep_ws B1 "$b" "$H/s1" /Users/lume/agent/repos/tiles/crates/tiles-engine/tests/intents/line.json 60 "$T" | tee -a "$RES"
  local W=$B21/ws/B1-$b
  cat > "$B21/B1-$b.sh" <<EOF
#!/bin/bash
for v in \$(env | awk -F= '/^(HERDR|WARP)_/ {print \$1}'); do unset "\$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=\$G/b21/ws/B1-$b
export HOME=\$G/b21/home PATH=\$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=\$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=\$G/b21/out/B1-$b-trace.txt
mkdir -p \$W && cd \$W
exec $T run codex
EOF
  chmod +x "$B21/B1-$b.sh"
  rm -f "$W/cache/typed.txt" "$B21/out/B1-$b-trace.txt"

  iterm_open || { log "VOID B1-$b: iTerm did not start or unexpected prompt"; still "B1-$b-void"; stop_started; return 1; }
  sleep 2
  handle_prompts B1 || { log "VOID B1-$b: unexpected prompt"; still "B1-$b-prompt"; stop_started; return 1; }
  activate_app iTerm
  sleep 0.5
  still "B1-$b-iterm-open"
  # type the row script; lib ty presses Return
  ty "bash $B21/B1-$b.sh"
  # wait until S1 is waiting: typed.txt may not exist yet; look for stand-in via trace or cache
  local i
  for i in $(seq 50); do
    if [ -f "$B21/out/B1-$b-trace.txt" ] && grep -Eq 'whole:|drawn in its block|shown settled|entrance starts|sent settled|tiles session' "$B21/out/B1-$b-trace.txt"; then
      echo "card in trace after $i"
      break
    fi
    sleep 0.4
  done
  sleep 2
  handle_prompts B1 || { log "VOID B1-$b: prompt after launch"; still "B1-$b-prompt2"; stop_started; return 1; }
  still "B1-$b-card"
  activate_app iTerm
  tyn "hello there"
  sleep 0.3
  key 123  # Left
  key 124  # Right
  key 126  # Up
  key 125  # Down
  sleep 0.3
  key 36   # Return 1
  sleep 0.3
  key 36   # Return 2
  sleep 0.4
  still "B1-$b-typed"
  key 36   # Return 3
  sleep 1.5
  still "B1-$b-after"
  if [ -f "$W/cache/typed.txt" ]; then
    cp "$W/cache/typed.txt" "$B21/out/B1-$b-typed.txt"
    log "typed.txt $b:"
    cat "$W/cache/typed.txt" | tee -a "$RES"
    log "typed od -c $b:"
    # reconstruct bytes from od -c lines is already od -c
  else
    log "NO typed.txt for $b"
  fi
  if [ -f "$B21/out/B1-$b-trace.txt" ]; then
    log "trace head $b:"
    head -20 "$B21/out/B1-$b-trace.txt" | tee -a "$RES"
  fi
  # stop iTerm pid we started
  stop_started
  sleep 1
}

run_side main /Users/lume/b21/bin/tiles-9b08a38f
run_side pr /Users/lume/b21/bin/tiles-bdc624d5

END=$(python3 -c 'import time; print(time.time())')
python3 -c "print('B1 wall_s', round($END-$START,1))" | tee -a "$RES"
log "B1 done"
