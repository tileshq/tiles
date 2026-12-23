#!/bin/bash
set -u
. /Users/lume/b21/harness/common.sh
START=$(python3 -c 'import time; print(time.time())')
RES=$B21/out/E2-results-work.txt
: > "$RES"
log() { echo "$*" | tee -a "$RES"; }

prep_card() {
  local b=$1 T=$2
  local W=$B21/ws/E2-$b
  rm -rf "$W"
  mkdir -p "$W/bin" "$W/cache/cards"
  cp "$H/s1" "$W/bin/codex"
  chmod 755 "$W/bin/codex"
  TILES_CACHE_DIR=$W/cache TILES_COLS=80 TILES_CELL_PX=8x17 TILES_DRAW=block "$T" card "$B21/src/e2/line.json" > "$W/card.json"
  python3 - "$W" <<'PY'
import json,sys,os
W=sys.argv[1]
card=json.load(open(os.path.join(W,"card.json")))
cid=card["card"]
open(os.path.join(W,"cache","ids"),"w").write(cid+"\n")
rows=[ln for ln in card["text"].splitlines() if "[tile:" in ln]
open(os.path.join(W,"cache","block.txt"),"w").write("\n".join(rows)+"\n")
print(cid, card["cols"], card["rows"])
PY
  cat > "$B21/E2-$b.sh" <<EOS
#!/bin/bash
for v in \$(env | awk -F= '/^(HERDR|WARP)_/ {print \$1}'); do unset "\$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=\$G/b21/ws/E2-$b
export HOME=\$G/b21/home PATH=\$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=\$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=\$G/b21/out/E2-$b-trace.txt
mkdir -p \$W && cd \$W
exec $T run codex
EOS
  chmod +x "$B21/E2-$b.sh"
}

fresh_home
rm -f "$B21/out/E2-doctor-done.txt" "$B21/out/E2-main-doctor.txt" "$B21/out/E2-main-check.txt" "$B21/out/E2-v032-doctor.txt" "$B21/out/E2-v032-check.txt"
log "E2 start $(date)"
log "plain build"
ghostty_open "$B21/E2-doctor.sh" 100 40 || { log "VOID doctor open"; stop_started; exit 1; }
wait_file "$B21/out/E2-doctor-done.txt" 80 || { log "VOID doctor"; still E2-void-doctor; stop_started; exit 1; }
still E2-doctor
log "main doctor:"
grep -E 'terminal:|cell size:|scale:' "$B21/out/E2-main-doctor.txt" | tee -a "$RES"
log "main check:"
grep -E 'scale:|pass|fail' "$B21/out/E2-main-check.txt" | tee -a "$RES"
log "v032 doctor:"
grep -E 'terminal:|cell size:|scale:' "$B21/out/E2-v032-doctor.txt" | tee -a "$RES"
log "v032 check:"
grep -E 'scale:|pass|fail' "$B21/out/E2-v032-check.txt" | tee -a "$RES"
stop_started
sleep 0.4

for b in main v032; do
  if [ "$b" = main ]; then T=$B21/bin/tiles-9b08a38f; else T=$B21/bin/tiles-v032; fi
  fresh_home
  prep_card "$b" "$T" | tee -a "$RES"
  rm -f "$B21/out/E2-$b-trace.txt" "$B21/ws/E2-$b/cache/typed.txt"
  ghostty_open "$B21/E2-$b.sh" 100 40 || { log "VOID card open $b"; stop_started; exit 1; }
  wait_grep "$B21/out/E2-$b-trace.txt" "drawn" 40 || log "WARN no drawn $b"
  sleep 0.8
  still "E2-$b-card"
  osascript -e 'tell application "System Events" to key code 36'; sleep 0.1
  osascript -e 'tell application "System Events" to key code 36'; sleep 0.1
  osascript -e 'tell application "System Events" to key code 36'; sleep 0.3
  stop_started
  sleep 0.3
done

# 10 interleaved launches in one Ghostty, timing run to stand-in reply
fresh_home
W=$B21/ws/E2-launch
rm -rf "$W"
mkdir -p "$W/bin" "$W/cache/cards"
cp "$H/s1" "$W/bin/codex"
chmod 755 "$W/bin/codex"
# card from main; both builds read the same cache
TILES_CACHE_DIR=$W/cache TILES_COLS=80 TILES_CELL_PX=8x17 TILES_DRAW=block "$B21/bin/tiles-9b08a38f" card "$B21/src/e2/line.json" > "$W/card.json"
python3 - "$W" <<'PY'
import json,sys,os
W=sys.argv[1]
card=json.load(open(os.path.join(W,"card.json")))
cid=card["card"]
open(os.path.join(W,"cache","ids"),"w").write(cid+"\n")
rows=[ln for ln in card["text"].splitlines() if "[tile:" in ln]
open(os.path.join(W,"cache","block.txt"),"w").write("\n".join(rows)+"\n")
print("launch card", cid, card["cols"], card["rows"])
PY
# S1 that records first line time and exits on one Return so the loop can continue
cat > "$W/bin/codex" <<'S1'
#!/bin/bash
[ "$1" = --version ] && { echo 'codex-cli 0.163.0'; exit 0; }
for id in $(cat "$TILES_CACHE_DIR/ids"); do f="$TILES_CACHE_DIR/cards/$id.json"
  sed "s/\"session\":null/\"session\":\"$TILES_SESSION\"/" "$f" > "$f.new" && mv "$f.new" "$f"; done
python3 -c 'import time; print(time.time())' > "$TILES_CACHE_DIR/first.txt"
printf 'stand-in reply\r\n'; cat "$TILES_CACHE_DIR/block.txt"; printf 'after the block\r\n'
stty -icanon -echo min 1
dd bs=1 count=1 2>/dev/null >/dev/null
S1
chmod 755 "$W/bin/codex"
cat > "$B21/E2-launch.sh" <<'EOS'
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
    # reset card session so each launch can draw
    python3 - <<'PY'
import json,glob
for f in glob.glob("/Users/lume/b21/ws/E2-launch/cache/cards/*.json"):
    if f.endswith(".call.json"): continue
    d=json.load(open(f)); d["session"]=None
    json.dump(d, open(f,"w"))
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
sleep 20
EOS
chmod +x "$B21/E2-launch.sh"
rm -f "$B21/out/E2-launch.txt"
ghostty_open "$B21/E2-launch.sh" 100 40 || { log "VOID launch open"; stop_started; exit 1; }
# each launch waits for one Return from S1
n=0
while [ $n -lt 20 ]; do
  wait_file "$B21/out/E2-launch-ready.txt" 60 || { log "VOID launch first $n"; break; }
  sleep 0.25
  osascript -e 'tell application "System Events" to set frontmost of process "Ghostty" to true' >/dev/null
  osascript -e 'tell application "System Events" to key code 36'
  # wait until the result line count grows
  want=$((n+1))
  k=0
  while [ $k -lt 40 ]; do
    got=$(grep -c '^[a-z]' "$B21/out/E2-launch.txt" 2>/dev/null || echo 0)
    [ "$got" -ge "$want" ] && break
    sleep 0.15
    k=$((k+1))
  done
  n=$((n+1))
done
wait_grep "$B21/out/E2-launch.txt" "^DONE" 40 || log "WARN launch not done"
still E2-launch-end
stop_started
log "launch times:"
cat "$B21/out/E2-launch.txt" | tee -a "$RES"
END=$(python3 -c 'import time; print(time.time())')
log "E2 wall_s $(python3 -c "print(round($END-$START,1))")"
log "E2 done"
