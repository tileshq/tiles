#!/bin/bash
set -u
. /Users/lume/b21/harness/common.sh
START=$(python3 -c 'import time; print(time.time())')
RES=$B21/out/D1-results-work.txt
: > "$RES"
log() { echo "$*" | tee -a "$RES"; }

OFFX=700; OFFY=400
W7X=350; W7Y=200
ORGX=355; ORGY=258
REFX=355; REFY=538
LEGREFX=448; LEGREFY=538
LEGPAIDX=440; LEGPAIDY=180
LEGORGX=450; LEGORGY=250

prep() {
  local tag=$1 T=$2 hoverline=$3
  fresh_home
  local W=$B21/ws/D1-$tag
  rm -rf "$W"; mkdir -p "$W/bin" "$W/cache/cards"
  cp "$H/s1-d1" "$W/bin/codex"; chmod 755 "$W/bin/codex"
  TILES_CACHE_DIR=$W/cache TILES_COLS=80 TILES_CELL_PX=8x17 TILES_DRAW=block \
    "$T" card /Users/lume/b21/src/mline.json > "$W/card.json"
  python3 - "$W" <<'PY'
import json,sys,os
W=sys.argv[1]
card=json.load(open(os.path.join(W,"card.json")))
cid=card["card"]
open(os.path.join(W,"cache","ids"),"w").write(cid+"\n")
rows=[ln for ln in card["text"].splitlines() if "[tile:" in ln]
open(os.path.join(W,"cache","block.txt"),"w").write("\n".join(rows)+"\n")
print("card", cid, card["cols"], "x", card["rows"], card.get("title"))
PY
  cat > "$B21/D1-$tag.sh" <<EOS
#!/bin/bash
for v in \$(env | awk -F= '/^(HERDR|WARP)_/ {print \$1}'); do unset "\$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=\$G/b21/ws/D1-$tag
export HOME=\$G/b21/home PATH=\$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=\$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=\$G/b21/out/D1-$tag-trace.txt
$hoverline
mkdir -p \$W && cd \$W
exec $T run codex
EOS
  chmod +x "$B21/D1-$tag.sh"
}

run_side() {
  local tag=$1 T=$2 hoverline=$3 waitpat=$4
  log "=== D1 $tag plain build ==="
  prep "$tag" "$T" "$hoverline"
  rm -f "$B21/out/D1-$tag-trace.txt" "$B21/ws/D1-$tag/cache/typed.txt"
  ghostty_open "$B21/D1-$tag.sh" 120 40 || { log "VOID open $tag"; stop_started; return 1; }
  if [ -n "$waitpat" ]; then
    wait_grep "$B21/out/D1-$tag-trace.txt" "$waitpat" 100 || log "WARN no $waitpat"
  else
    wait_grep "$B21/out/D1-$tag-trace.txt" "drawn in its block" 80 || log "WARN no draw"
    sleep 1
  fi
  log "trace head $tag:"
  head -3 "$B21/out/D1-$tag-trace.txt" | tee -a "$RES"
  activate_app Ghostty
  still "D1-$tag-card"
  /tmp/gk/m m $OFFX $OFFY; sleep 0.35; still "D1-$tag-off"
  /tmp/gk/m m $W7X $W7Y; sleep 0.5; still "D1-$tag-w7"
  /tmp/gk/m m $ORGX $ORGY; sleep 0.5; still "D1-$tag-org"
  /tmp/gk/m m $REFX $REFY; sleep 0.5; still "D1-$tag-ref"
  /tmp/gk/m m $OFFX $OFFY; sleep 0.4; still "D1-$tag-off2"
  /tmp/gk/m c $LEGREFX $LEGREFY; sleep 0.55; still "D1-$tag-leg1"
  /tmp/gk/m c $LEGREFX $LEGREFY; sleep 0.55; still "D1-$tag-leg2"
  /tmp/gk/m c $LEGPAIDX $LEGPAIDY; sleep 0.5; still "D1-$tag-leg3"
  /tmp/gk/m c $LEGORGX $LEGORGY; sleep 0.5; still "D1-$tag-leg4"
  /tmp/gk/m m $W7X $W7Y; sleep 0.25
  tyn ok; sleep 0.45; still "D1-$tag-typed"
  log "typed $tag:"
  cat "$B21/ws/D1-$tag/cache/typed.txt" 2>/dev/null | tee -a "$RES" || log "no typed"
  log "trace $tag:"
  cat "$B21/out/D1-$tag-trace.txt" | tee -a "$RES"
  key 36; key 36; key 36; sleep 0.5
  stop_started
  sleep 0.5
}

log "D1 start $(date)"
log "plain build; PR 168 2136bcfb vs main 9b08a38f"
log "live main moved to e518a8504c5e1bc9c4440e4876816825bc2fef30; built and tested 9b08a38f anyway"
log "Grok weekly %: N/A"
log "stand-in: S1 plus mouse-on 1003/1006; mouse reports recorded, not echoed"
log "coords paidW7=$W7X,$W7Y org=$ORGX,$ORGY ref=$REFX,$REFY legRef=$LEGREFX,$LEGREFY"
log "mline:"; cat /Users/lume/b21/src/mline.json

run_side main /Users/lume/b21/bin/tiles-9b08a38f "" ""
run_side pr /Users/lume/b21/bin/tiles-2136bcfb "" "answers the pointer"
run_side pr-hoveroff /Users/lume/b21/bin/tiles-2136bcfb "export TILES_HOVER=off" "drawn in its block"

END=$(python3 -c 'import time; print(time.time())')
python3 -c "print('D1 wall_s', round($END-$START,1))" | tee -a "$RES"
log "D1 done"
