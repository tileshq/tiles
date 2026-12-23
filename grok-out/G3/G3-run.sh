#!/bin/bash
set -u
HOME=/Users/lume
source "$HOME/b16/helpers/gui.sh"
OUT=$HOME/b16/out/G3
mkdir -p "$OUT"
LOG=$OUT/log.txt
: > "$LOG"
date +%s > "$HOME/b16/log/G3-start.txt"
echo "G3 start $(date) $(date -u)" | tee -a "$LOG"

run_build() {
  local b=$1 sha8=$2
  local script=$HOME/b16/G3-${b}.sh
  local trace=$HOME/b16/out/G3-${b}-trace.txt
  rm -f "$trace"
  write_row_script "$script" G3 "$b" "$sha8"
  BEFORE=$(pgrep -x ghostty || true)
  open -na /Applications/Ghostty.app --args --config-default-files=false -e "$script"
  sleep 2
  NEW=$(new_pids ghostty "$BEFORE" | head -1)
  echo "$b pid $NEW" | tee -a "$LOG"
  echo "$NEW" > "$OUT/${b}.pid"
  p=$(prompts_now)
  echo "prompts: $p" | tee -a "$LOG"
  if echo "$p" | grep -qiE 'downloaded from the Internet|Are you sure you want to open'; then
    screencapture -x "$OUT/${b}-gatekeeper.png"
    kill_pids $NEW
    echo "VOID $b Gatekeeper" | tee -a "$LOG"
    return 2
  fi
  activate_pid $NEW
  if ! wait_trace_session "$trace" 60; then
    still_front "$OUT/${b}-nosession.png"
    kill_pids $NEW
    echo "VOID $b no session" | tee -a "$LOG"
    return 1
  fi
  sleep 6
  activate_pid $NEW
  type_text "$PROMPT"
  sleep 0.3
  t_return=$(python3 -c 'import time; print(time.time())')
  key_return
  if ! wait_card "$trace" 300; then
    still_front "$OUT/${b}-nocard.png"
    activate_pid $NEW; key_ctrl_c; sleep 0.4
    kill_pids $NEW
    echo "VOID $b no card" | tee -a "$LOG"
    return 1
  fi
  t_card=$(python3 -c 'import time; print(time.time())')
  sleep 3
  activate_pid $NEW
  still_front "$OUT/${b}-card.png"
  rtc=$(python3 -c "print(round($t_card-$t_return, 3))")
  echo "$b prompt-to-card $rtc" | tee -a "$LOG"
  echo "$b card $rtc" >> "$OUT/timings.txt"
  grep 'tiles session ' "$trace" | tee -a "$LOG"
  # mark trace length before split
  wc -l "$trace" | tee -a "$LOG"
  cp "$trace" "$OUT/${b}-trace-before-split.txt"
  activate_pid $NEW
  t_split=$(python3 -c 'import time; print(time.time())')
  echo "$b split key at $t_split" | tee -a "$LOG"
  key_cmd_shift_d
  python3 - "$b" "$t_split" <<'PY'
import sys, time, subprocess, os
b, t_split = sys.argv[1], float(sys.argv[2])
out=f'/Users/lume/b16/out/G3'
for i in range(1,16):
    target=t_split + 0.2*i
    now=time.time()
    if target>now:
        time.sleep(target-now)
    png=f'{out}/{b}-split-{i:02d}.png'
    subprocess.check_call(['screencapture','-x', png])
    print(f'still {b}-split-{i:02d} t={time.time()-t_split:.3f}')
PY
  sleep 0.5
  echo "=== trace from split onward $b ===" | tee -a "$LOG"
  cat "$trace" | tee -a "$LOG"
  cp "$trace" "$OUT/${b}-trace.txt"
  activate_pid $NEW
  key_ctrl_c
  sleep 0.5
  kill_pids $NEW
  sleep 1
}

: > "$OUT/timings.txt"
run_build main 2cbfbd1c
run_build pr 0d954440
echo "G3 done $(date)" | tee -a "$LOG"
pgrep -x ghostty && echo leftover ghostty || echo 'no leftover ghostty'
