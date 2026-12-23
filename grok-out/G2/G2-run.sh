#!/bin/bash
set -u
HOME=/Users/lume
source "$HOME/b16/helpers/gui.sh"
OUT=$HOME/b16/out/G2
mkdir -p "$OUT"
LOG=$OUT/log.txt
: > "$LOG"
date +%s > "$HOME/b16/log/G2-start.txt"
echo "G2 start $(date) $(date -u)" | tee -a "$LOG"
echo "iTerm2 $(defaults read /Applications/iTerm.app/Contents/Info.plist CFBundleShortVersionString)" | tee -a "$LOG"

iterm_pid() {
  pgrep -x iTerm2 || pgrep -x iTerm || true
}

open_iterm() {
  local script=$1
  osascript <<OSA
tell application "iTerm"
  activate
  create window with default profile command "$script"
end tell
OSA
}

handle_prompts() {
  local tag=$1
  sleep 2
  local p
  p=$(prompts_now)
  echo "prompts $tag: $p" | tee -a "$LOG"
  if echo "$p" | grep -qiE 'downloaded from the Internet|Are you sure you want to open'; then
    echo "VOID $tag Gatekeeper" | tee -a "$LOG"
    screencapture -x "$OUT/${tag}-gatekeeper.png"
    return 2
  fi
  if echo "$p" | grep -qi 'local network'; then
    echo "local-network prompt: Don't Allow" | tee -a "$LOG"
    "$HOME/b16/helpers/click-dont-allow.sh" | tee -a "$LOG"
    sleep 1
    p=$(prompts_now)
    echo "prompts after Don't Allow: $p" | tee -a "$LOG"
  fi
  if echo "$p" | grep -qiE 'sign in|log in|sign up|Continue with|create account|Keychain|would like to access'; then
    echo "VOID $tag other prompt" | tee -a "$LOG"
    screencapture -x "$OUT/${tag}-prompt.png"
    return 2
  fi
  return 0
}

run_build() {
  local b=$1 sha8=$2
  local script=$HOME/b16/G2-${b}.sh
  local trace=$HOME/b16/out/G2-${b}-trace.txt
  rm -f "$trace"
  write_row_script "$script" G2 "$b" "$sha8"
  local BEFORE AFTER NEW
  BEFORE=$(iterm_pid)
  open_iterm "$script"
  sleep 3
  handle_prompts "$b" || return 2
  AFTER=$(iterm_pid)
  NEW=""
  for p in $AFTER; do
    echo "$BEFORE" | grep -qx "$p" || NEW="$NEW $p"
  done
  NEW=$(echo $NEW | awk '{print $1}')
  if [ -z "$NEW" ]; then NEW=$(iterm_pid | head -1); fi
  echo "iTerm pid $NEW" | tee -a "$LOG"
  echo "$NEW" > "$OUT/${b}.pid"
  activate_pid $NEW
  if ! wait_trace_session "$trace" 60; then
    echo "VOID $b no session" | tee -a "$LOG"
    still_front "$OUT/${b}-nosession.png"
    return 1
  fi
  sleep 6
  activate_pid $NEW
  type_text "$PROMPT"
  sleep 0.3
  t_return=$(python3 -c 'import time; print(time.time())')
  key_return
  if ! wait_card "$trace" 300; then
    echo "VOID $b no card" | tee -a "$LOG"
    still_front "$OUT/${b}-nocard.png"
    return 1
  fi
  t_card=$(python3 -c 'import time; print(time.time())')
  sleep 3
  activate_pid $NEW
  still_front "$OUT/${b}-card.png"
  # type hello there, arrows
  KEYS_TS=$(python3 -c 'import time; print(time.time())')
  echo "$KEYS_TS" > "$OUT/${b}-keys-ts.txt"
  type_text "hello there"
  sleep 0.2
  key_left; sleep 0.1
  key_right; sleep 0.1
  key_up; sleep 0.1
  key_down; sleep 0.3
  still_front "$OUT/${b}-input.png"
  # stored messages
  python3 - "$b" "$KEYS_TS" <<'PY' | tee -a "$LOG"
import sqlite3, os, sys, json, time, pathlib
b, keys_ts = sys.argv[1], float(sys.argv[2])
# keys_ts is epoch seconds; db times are ms
cut=int(keys_ts*1000)-2000
con=sqlite3.connect(os.path.expanduser('~/.local/share/opencode/opencode.db'))
cur=con.cursor()
out=pathlib.Path(f'/Users/lume/b16/out/G2/{b}-messages')
out.mkdir(exist_ok=True)
rows=list(cur.execute('select id, session_id, type, time_created, data from session_message where time_created>=? order by time_created', (cut,)))
print(f'{b} messages after keys: {len(rows)}')
texts=[]
gi=False
for i,(id,sid,typ,tc,data) in enumerate(rows):
    p=out/f'{i:02d}-{typ}-{id}.json'
    p.write_text(data)
    if '_Gi=' in data or ';OK' in data:
        gi=True
        print(f'FOUND graphics answer in {p.name}')
    try:
        d=json.loads(data)
        t=d.get('text') or ''
        if typ=='user' and t:
            texts.append(t)
            print(f'user text: {t!r}')
    except Exception:
        pass
print(f'{b} grep _Gi= found={gi}')
print(f'{b} stored user texts={texts!r}')
# also search storage dir if present
stor=pathlib.Path.home()/'.local/share/opencode/storage'
print('storage dir exists', stor.exists())
PY
  # grep -rl over copied files
  echo "grep -rl _Gi= $OUT/${b}-messages:" | tee -a "$LOG"
  grep -rl '_Gi=' "$OUT/${b}-messages" 2>/dev/null | tee -a "$LOG" || echo none | tee -a "$LOG"
  rtc=$(python3 -c "print(round($t_card-$t_return, 3))")
  echo "$b prompt-to-card $rtc" | tee -a "$LOG"
  echo "$b $rtc" >> "$OUT/timings.txt"
  grep 'tiles session ' "$trace" | tee -a "$LOG"
  cp "$trace" "$OUT/${b}-trace.txt"
  activate_pid $NEW
  key_ctrl_c
  sleep 1
}

: > "$OUT/timings.txt"
run_build main 2cbfbd1c
rc1=$?
# close iTerm by pid
if [ -f "$OUT/main.pid" ]; then kill_pids $(cat "$OUT/main.pid"); fi
sleep 2
run_build pr bdc624d5
rc2=$?
if [ -f "$OUT/pr.pid" ]; then kill_pids $(cat "$OUT/pr.pid"); fi
echo "G2 done rc main=$rc1 pr=$rc2 $(date)" | tee -a "$LOG"
iterm_pid && echo leftover iterm || echo 'no leftover iterm'
