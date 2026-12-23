#!/bin/bash
set -u
. /Users/lume/b21/harness/common.sh
fresh_home
W=$B21/ws/E2-launch
rm -rf "$W"
mkdir -p "$W/bin" "$W/cache/cards"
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
EOS
chmod +x "$B21/E2-launch.sh"
rm -f "$B21/out/E2-launch.txt" "$B21/out/E2-launch-ready.txt"
ghostty_open "$B21/E2-launch.sh" 100 40 || { echo VOID open; stop_started; exit 1; }
n=0
while [ $n -lt 20 ]; do
  wait_file "$B21/out/E2-launch-ready.txt" 60 || { echo "VOID launch $n"; still E2-launch-void; break; }
  if [ $n -eq 0 ]; then sleep 0.3; still E2-launch-first; fi
  osascript -e 'tell application "System Events" to set frontmost of process "Ghostty" to true' >/dev/null
  osascript -e 'tell application "System Events" to key code 36'
  want=$((n+1))
  k=0
  while [ $k -lt 50 ]; do
    got=$(grep -c '^[a-z]' "$B21/out/E2-launch.txt" 2>/dev/null || echo 0)
    [ "$got" -ge "$want" ] && break
    sleep 0.12
    k=$((k+1))
  done
  n=$((n+1))
done
wait_grep "$B21/out/E2-launch.txt" "^DONE" 40 || echo "WARN not done"
still E2-launch-end
stop_started
echo '--- times ---'
cat "$B21/out/E2-launch.txt"
python3 - <<'PY'
import statistics
main=[]; v=[]
for ln in open("/Users/lume/b21/out/E2-launch.txt"):
    p=ln.split()
    if len(p)==3 and p[0] in ("main","v032"):
        (main if p[0]=="main" else v).append(float(p[2]))
def show(name, xs):
    xs=sorted(xs)
    print(name, "n", len(xs), "min", round(xs[0],3), "median", round(statistics.median(xs),3), "max", round(xs[-1],3))
show("main", main); show("v032", v)
print("median delta main-v032", round(statistics.median(main)-statistics.median(v),3))
PY
