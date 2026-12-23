#!/bin/bash
set -u
HOME=/Users/lume
source "$HOME/b16/helpers/gui.sh"
OUT=$HOME/b16/out/G1
mkdir -p "$OUT"
LOG=$OUT/log.txt
: > "$LOG"
: > "$OUT/launches.txt"
date +%s > "$HOME/b16/log/G1-start.txt"
echo "G1 start $(date) $(date -u)" | tee -a "$LOG"
echo "TILES_MOTION unset in row scripts" | tee -a "$LOG"

launch_one() {
  local b=$1 n=$2 sha8=$3
  local script=$HOME/b16/G1-${b}-${n}.sh
  local trace=$HOME/b16/out/G1-${b}-trace.txt
  local still=$OUT/${b}-${n}-card.png
  rm -f "$trace"
  write_row_script "$script" G1 "$b" "$sha8" "unset TILES_MOTION"
  # confirm TILES_MOTION unset in script
  grep -q 'unset TILES_MOTION' "$script"
  local BEFORE NEW
  BEFORE=$(pgrep -x ghostty || true)
  local t_open t_session t_return t_card
  t_open=$(python3 -c 'import time; print(time.time())')
  open -na /Applications/Ghostty.app --args --config-default-files=false -e "$script"
  sleep 2
  NEW=$(new_pids ghostty "$BEFORE" | head -1)
  echo "launch $b $n pid $NEW sha $sha8" | tee -a "$LOG"
  if [ -z "$NEW" ]; then
    echo "VOID $b $n no ghostty pid" | tee -a "$LOG"
    echo "$b $n VOID no-pid" >> "$OUT/launches.txt"
    return 1
  fi
  echo "$NEW" > "$OUT/${b}-${n}.pid"
  local p
  p=$(prompts_now)
  echo "prompts: $p" | tee -a "$LOG"
  if echo "$p" | grep -qiE 'downloaded from the Internet|Are you sure you want to open'; then
    echo "VOID $b $n Gatekeeper" | tee -a "$LOG"
    screencapture -x "$OUT/${b}-${n}-gatekeeper.png"
    kill_pids $NEW
    echo "$b $n VOID gatekeeper" >> "$OUT/launches.txt"
    return 1
  fi
  activate_pid $NEW
  if ! wait_trace_session "$trace" 60; then
    echo "VOID $b $n no tiles session" | tee -a "$LOG"
    still_front "$OUT/${b}-${n}-nosession.png"
    kill_pids $NEW
    echo "$b $n VOID no-session" >> "$OUT/launches.txt"
    return 1
  fi
  t_session=$(python3 -c 'import time; print(time.time())')
  # wait for OpenCode input box
  sleep 6
  activate_pid $NEW
  type_text "$PROMPT"
  sleep 0.3
  t_return=$(python3 -c 'import time; print(time.time())')
  key_return
  local rc=0
  wait_card "$trace" 300 || rc=$?
  t_card=$(python3 -c 'import time; print(time.time())')
  if [ $rc -ne 0 ]; then
    echo "VOID $b $n no card rc=$rc" | tee -a "$LOG"
    still_front "$OUT/${b}-${n}-nocard.png"
    activate_pid $NEW; key_ctrl_c; sleep 0.5
    kill_pids $NEW
    echo "$b $n VOID no-card" >> "$OUT/launches.txt"
    return 1
  fi
  sleep 1
  activate_pid $NEW
  still_front "$still"
  local open_to_session return_to_card
  open_to_session=$(python3 -c "print(round($t_session-$t_open, 3))")
  return_to_card=$(python3 -c "print(round($t_card-$t_return, 3))")
  local route cardline motionlines
  route=$(grep 'tiles session ' "$trace" | head -1)
  cardline=$(grep -E ' whole:| drawn in its block' "$trace" | head -1)
  motionlines=$(grep -iE 'motion|reduce' "$trace" | tr '\n' ';' || true)
  echo "$b $n return_to_card=$return_to_card open_to_session=$open_to_session route=[$route] card=[$cardline] motion=[$motionlines]" | tee -a "$LOG"
  echo "$b $n $return_to_card $open_to_session" >> "$OUT/launches.txt"
  cp "$trace" "$OUT/${b}-${n}-trace.txt"
  activate_pid $NEW
  key_ctrl_c
  sleep 0.8
  kill_pids $NEW
  sleep 1
}

# alternate main 1, PR 1, main 2, PR 2, ...
for n in 1 2 3 4 5 6 7 8 9 10; do
  launch_one main $n 2cbfbd1c || true
  launch_one pr $n cd439383 || true
done

echo "G1 launches done $(date)" | tee -a "$LOG"
python3 - <<'PY' | tee -a "$LOG"
import pathlib, statistics
rows=pathlib.Path('/Users/lume/b16/out/G1/launches.txt').read_text().splitlines()
by={'main':[], 'pr':[]}
voids=[]
for ln in rows:
    p=ln.split()
    if len(p)>=3 and p[2]=='VOID':
        voids.append(ln); continue
    if len(p)>=4:
        by[p[0]].append(float(p[2]))
print('voids', voids)
for b, xs in by.items():
    if not xs:
        print(b, 'no timings'); continue
    xs_s=sorted(xs)
    print(f'{b} n={len(xs)} min={min(xs):.3f} median={statistics.median(xs):.3f} max={max(xs):.3f} over5={sum(1 for x in xs if x>5)} values={xs}')
PY
pgrep -x ghostty && echo 'LEFTOVER ghostty' || echo 'no leftover ghostty'
echo "G1 driver end $(date)" | tee -a "$LOG"
