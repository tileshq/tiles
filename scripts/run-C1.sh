#!/bin/bash
set -u
JOB=C1
. /Users/lume/b21/harness/common.sh
CELL=8x17
START=$(python3 -c 'import time; print(time.time())')
RES=$B21/out/C1-results-work.txt
: > "$RES"
log() { echo "$*" | tee -a "$RES"; }
INTENT=/Users/lume/agent/repos/tiles/crates/tiles-engine/tests/intents/line.json
# ensure intent exists even if checkout moved
[ -f "$INTENT" ] || INTENT=/Users/lume/b21/src/line.json

log "C1 start $(date)"
log "plain build"
log "PR 127 0d954440 vs main 9b08a38f"
log "Grok weekly %: N/A"

run_side() {
  local b=$1 T=$2
  log "=== C1 side $b ==="
  fresh_home
  prep_ws C1 "$b" "$H/s2" "$INTENT" 60 "$T" | tee -a "$RES"
  local W=$B21/ws/C1-$b
  cat > "$B21/C1-$b.sh" <<EOF
#!/bin/bash
for v in \$(env | awk -F= '/^(HERDR|WARP)_/ {print \$1}'); do unset "\$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=\$G/b21/ws/C1-$b
export HOME=\$G/b21/home PATH=\$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=\$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=\$G/b21/out/C1-$b-trace.txt
mkdir -p \$W && cd \$W
exec $T run codex
EOF
  chmod +x "$B21/C1-$b.sh"
  rm -f "$B21/out/C1-$b-trace.txt"
  ghostty_open "$B21/C1-$b.sh" 100 40 || { log "VOID C1-$b: Ghostty"; still "C1-$b-void"; stop_started; return 1; }
  local i
  for i in $(seq 60); do
    if [ -f "$B21/out/C1-$b-trace.txt" ] && grep -Eq 'whole:|drawn in its block|shown settled|tiles session' "$B21/out/C1-$b-trace.txt"; then
      echo "card in trace after $i"
      break
    fi
    sleep 0.3
  done
  # S2 types the block at 0.12 s per row
  sleep 7
  still "C1-$b-card"
  activate_app Ghostty
  sleep 0.2
  local wins_before wins_after
  wins_before=$("$H/ui" windows | grep -c $'Ghostty\t' || true)
  # mark split time in a sidecar
  python3 -c 'import time; print(time.time())' > "$B21/out/C1-$b-split-t0.txt"
  cmd_shift_d
  local n
  for n in $(seq -w 1 15); do
    still "C1-$b-split-$n"
    sleep 0.2
  done
  wins_after=$("$H/ui" windows | grep Ghostty || true)
  log "Ghostty windows after split $b:"
  echo "$wins_after" | tee -a "$RES"
  still "C1-$b-after-split"
  # end S2
  activate_app Ghostty
  tyn q
  key 36
  sleep 1
  if [ -f "$B21/out/C1-$b-trace.txt" ]; then
    log "trace $b from start:"
    cat "$B21/out/C1-$b-trace.txt" | tee -a "$RES"
  else
    log "NO TRACE $b"
  fi
  stop_started
  sleep 1
}

# keep a copy of line.json
mkdir -p /Users/lume/b21/src
cp /Users/lume/agent/repos/tiles/crates/tiles-engine/tests/intents/line.json /Users/lume/b21/src/line.json 2>/dev/null || true

run_side main /Users/lume/b21/bin/tiles-9b08a38f
run_side pr /Users/lume/b21/bin/tiles-0d954440

END=$(python3 -c 'import time; print(time.time())')
python3 -c "print('C1 wall_s', round($END-$START,1))" | tee -a "$RES"
log "C1 done"
