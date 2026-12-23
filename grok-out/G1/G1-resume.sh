#!/bin/bash
# Resume G1 from remaining launches. Skip n already recorded as a successful timing.
set -u
HOME=/Users/lume
source "$HOME/b16/helpers/gui.sh"
OUT=$HOME/b16/out/G1
LOG=$OUT/log.txt
echo "G1 resume $(date) $(date -u)" | tee -a "$LOG"

have_ok() {
  local b=$1 n=$2
  awk -v b="$b" -v n="$n" '$1==b && $2==n && $3!="VOID" {found=1} END{exit found?0:1}' "$OUT/launches.txt"
}

launch_one() {
  local b=$1 n=$2 sha8=$3
  if have_ok "$b" "$n"; then
    echo "skip $b $n already ok" | tee -a "$LOG"
    return 0
  fi
  local script=$HOME/b16/G1-${b}-${n}.sh
  local trace=$HOME/b16/out/G1-${b}-trace.txt
  local still=$OUT/${b}-${n}-card.png
  rm -f "$trace"
  write_row_script "$script" G1 "$b" "$sha8" "unset TILES_MOTION"
  local BEFORE NEW
  BEFORE=$(pgrep -x ghostty || true)
  local t_open t_session t_return t_card
  t_open=$(python3 -c 'import time; print(time.time())')
  open -na /Applications/Ghostty.app --args --config-default-files=false -e "$script"
  sleep 2
  NEW=$(new_pids ghostty "$BEFORE" | head -1)
  echo "launch $b $n pid $NEW sha $sha8" | tee -a "$LOG"
  if [ -z "$NEW" ]; then
    echo "$b $n VOID no-pid" | tee -a "$LOG" | tee -a "$OUT/launches.txt"
    return 1
  fi
  echo "$NEW" > "$OUT/${b}-${n}.pid"
  local p
  p=$(prompts_now)
  echo "prompts: $p" | tee -a "$LOG"
  if echo "$p" | grep -qiE 'downloaded from the Internet|Are you sure you want to open'; then
    screencapture -x "$OUT/${b}-${n}-gatekeeper.png"
    kill_pids $NEW
    echo "$b $n VOID gatekeeper" | tee -a "$LOG" | tee -a "$OUT/launches.txt"
    return 1
  fi
  activate_pid $NEW
  if ! wait_trace_session "$trace" 60; then
    still_front "$OUT/${b}-${n}-nosession.png"
    kill_pids $NEW
    echo "$b $n VOID no-session" | tee -a "$LOG" | tee -a "$OUT/launches.txt"
    return 1
  fi
  t_session=$(python3 -c 'import time; print(time.time())')
  sleep 6
  activate_pid $NEW
  type_text "$PROMPT"
  sleep 0.3
  t_return=$(python3 -c 'import time; print(time.time())')
  key_return
  local rc=0
  wait_card "$trace" 300 || rc=$?
  t_card=$(python3 -c 'import time; print(time.time())')
  # free limit check via still/db is done by caller if needed
  if [ $rc -ne 0 ]; then
    still_front "$OUT/${b}-${n}-nocard.png"
    activate_pid $NEW; key_ctrl_c; sleep 0.5
    kill_pids $NEW
    echo "$b $n VOID no-card" | tee -a "$LOG" | tee -a "$OUT/launches.txt"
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

for n in 1 2 3 4 5 6 7 8 9 10; do
  launch_one main $n 2cbfbd1c || true
  # if last still shows free limit, stop
  if ls "$OUT"/main-${n}-nocard.png >/dev/null 2>&1; then
    echo "possible free limit after main $n" | tee -a "$LOG"
  fi
  launch_one pr $n cd439383 || true
done

echo "G1 resume done $(date)" | tee -a "$LOG"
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
    print(f'{b} n={len(xs)} min={min(xs):.3f} median={statistics.median(xs):.3f} max={max(xs):.3f} over5={sum(1 for x in xs if x>5)} values={xs}')
PY
pgrep -x ghostty && echo 'LEFTOVER ghostty' || echo 'no leftover ghostty'
