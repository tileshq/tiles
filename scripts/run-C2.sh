#!/bin/bash
set -u
JOB=C2
. /Users/lume/b21/harness/common.sh
CELL=8x17
CELLH=17
START=$(python3 -c 'import time; print(time.time())')
RES=$B21/out/C2-results-work.txt
: > "$RES"
log() { echo "$*" | tee -a "$RES"; }

make_card() {
  local W=$1 T=$2
  rm -rf "$W"
  mkdir -p "$W/bin" "$W/cache/cards"
  cp "$H/s2" "$W/bin/codex"
  chmod 755 "$W/bin/codex"
  TILES_CACHE_DIR=$W/cache TILES_COLS=80 TILES_ROWS=32 TILES_CELL_PX=$CELL TILES_DRAW=block \
    "$T" card /Users/lume/b21/src/multi-line.json > "$W/card.json"
  python3 - "$W" <<'PY'
import json,sys,os
W=sys.argv[1]
card=json.load(open(os.path.join(W,"card.json")))
cid=card["card"]
open(os.path.join(W,"cache","ids"),"w").write(cid+"\n")
saved=json.load(open(os.path.join(W,"cache","cards",cid+".json")))
text=card.get("text") or ""
rows=[ln for ln in text.splitlines() if "[tile:" in ln]
open(os.path.join(W,"cache","block.txt"),"w").write("\n".join(rows)+("\n" if rows else ""))
open(os.path.join(W,"card-size.txt"),"w").write("%s x %s\n"%(saved.get("cols"), saved.get("rows")))
print("saved", cid, "cols", saved.get("cols"), "rows", saved.get("rows"), "tile_rows", len(rows))
PY
}

win_size() {
  osascript <<'OSA'
tell application "System Events"
  tell process "Ghostty"
    set sz to size of window 1
    return (item 1 of sz as text) & " " & (item 2 of sz as text)
  end tell
end tell
OSA
}

resize_delta_rows() {
  local drows=$1
  local cur w h
  cur=$(win_size)
  w=$(echo "$cur" | awk '{print $1}')
  h=$(echo "$cur" | awk '{print $2}')
  local nh=$((h + drows * CELLH))
  local try
  for try in 1 2 3 4 5; do
    osascript <<OSA
tell application "System Events"
  tell process "Ghostty"
    set size of window 1 to {$w, $nh}
  end tell
end tell
OSA
    sleep 0.15
    now=$(win_size)
    echo "resize try $try delta_rows=$drows from ${w}x${h} to ${w}x${nh} now=$now"
    echo "$now" | grep -q " $nh$" && break
    # accept any height change
    echo "$now" | grep -vq " $h$" && break
  done
}

stills_4s() {
  local prefix=$1
  local n
  for n in $(seq -w 1 20); do
    still "${prefix}-$n"
    sleep 0.2
  done
}

wait_first_tile() {
  local trace=$1
  local i
  for i in $(seq 80); do
    if [ -f "$trace" ] && grep -Eq 'early: cut|drawn in its block|whole:|compose:' "$trace"; then
      echo "first tile/draw in trace after $i"
      return 0
    fi
    sleep 0.1
  done
  return 1
}

run_case() {
  local b=$1 T=$2 kind=$3
  local tag=${b}-${kind}
  log "=== C2 $tag ==="
  fresh_home
  local W=$B21/ws/C2-$tag
  make_card "$W" "$T" | tee -a "$RES"
  cat > "$B21/C2-$tag.sh" <<EOF
#!/bin/bash
for v in \$(env | awk -F= '/^(HERDR|WARP)_/ {print \$1}'); do unset "\$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK TILES_COMPOSE_EARLY
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=\$G/b21/ws/C2-$tag
export HOME=\$G/b21/home PATH=\$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=\$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=\$G/b21/out/C2-$tag-trace.txt
export TILES_COMPOSE=1
mkdir -p \$W && cd \$W
exec $T run codex
EOF
  chmod +x "$B21/C2-$tag.sh"
  rm -f "$B21/out/C2-$tag-trace.txt"
  # 48 rows at 8x17 cannot fit 1280x800; start at 40 so a +1 grow is possible
  ghostty_open "$B21/C2-$tag.sh" 100 40 || { log "VOID C2-$tag Ghostty"; stop_started; return 1; }
  sleep 0.6
  wait_first_tile "$B21/out/C2-$tag-trace.txt" || log "WARN no first tile yet $tag"
  # first [tile: row is early; do not wait for the entrance to finish
  sleep 0.25
  still "C2-$tag-before"
  log "window before $tag $(win_size)"
  if [ "$kind" = grow ]; then
    resize_delta_rows 1 | tee -a "$RES"
    stills_4s "C2-$b-grow"
  else
    resize_delta_rows 4 | tee -a "$RES"
    resize_delta_rows -4 | tee -a "$RES"
    stills_4s "C2-$b-ub"
  fi
  sleep 5
  still "C2-$tag-end"
  log "window end $tag $(win_size)"
  if [ -f "$B21/out/C2-$tag-trace.txt" ]; then
    log "trace counts $tag:"
    for pat in 'hold: resized, as typed' 'hold: resized' 'hold: 4 s' 'hold: stalled'; do
      c=$(grep -c "$pat" "$B21/out/C2-$tag-trace.txt" || true)
      log "  $pat = $c"
    done
    grep 'hold:' "$B21/out/C2-$tag-trace.txt" | tee -a "$RES" || true
    log "trace $tag:"
    cat "$B21/out/C2-$tag-trace.txt" | tee -a "$RES"
  else
    log "NO TRACE $tag"
  fi
  activate_app Ghostty
  tyn q
  key 36
  sleep 0.8
  stop_started
  sleep 0.6
}

log "C2 start $(date)"
log "plain build; compose feature enabled because release has no TILES_COMPOSE"
log "PR 119 7878277a vs main 9b08a38f"
log "Grok weekly %: N/A"
log "display 1280x800; --window-height=48 yields 43 rows max; C2 starts at 40 and grows by 1 / +4-4"
log "card multi-line TILES_COLS=80 TILES_ROWS=32 -> 34 x 22"

MAIN=/Users/lume/b21/bin/tiles-9b08a38f-compose
PR=/Users/lume/b21/bin/tiles-7878277a-compose

run_case main "$MAIN" grow
run_case main "$MAIN" ub
run_case pr "$PR" grow
run_case pr "$PR" ub

END=$(python3 -c 'import time; print(time.time())')
python3 -c "print('C2 wall_s', round($END-$START,1))" | tee -a "$RES"
log "C2 done"
