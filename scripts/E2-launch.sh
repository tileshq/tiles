#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b21/ws/E2-launch
export HOME=$G/b21/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
mkdir -p $W && cd $W
OUT=$G/b21/out/E2-launch.txt
: > "$OUT"
i=0
while [ $i -lt 10 ]; do
  for b in main v032; do
    if [ "$b" = main ]; then T=$G/b21/bin/tiles-9b08a38f; else T=$G/b21/bin/tiles-v032; fi
    python3 - <<'PY'
import json,glob
for f in glob.glob("/Users/lume/b21/ws/E2-launch/cache/cards/*.json"):
    if f.endswith(".call.json"): continue
    d=json.load(open(f)); d["session"]=None
    json.dump(d, open(f,"w"), separators=(",", ":"))
PY
    rm -f "$W/cache/first.txt" "$G/b21/out/E2-launch-ready.txt"
    t0=$(python3 -c 'import time; print(time.time())')
    echo "WAIT $b $i $t0" >> "$OUT"
    ( while [ ! -s "$W/cache/first.txt" ]; do sleep 0.02; done; echo ready > "$G/b21/out/E2-launch-ready.txt" ) &
    RP=$!
    "$T" run codex
    wait $RP
    t1=$(cat "$W/cache/first.txt" 2>/dev/null || echo 0)
    python3 -c "print('$b', $i, float('$t1')-float('$t0'))" >> "$OUT"
  done
  i=$((i+1))
done
echo DONE >> "$OUT"
sleep 8
