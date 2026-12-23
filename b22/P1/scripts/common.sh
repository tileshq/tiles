#!/bin/bash
# B22 harness helpers. Source from job runners.
# Never kill by pattern. Stop only PIDs this job started.
set -u
G=/Users/lume
B22=$G/b22
H=$B22/helpers
JOB=${JOB:-unknown}
OUT=$B22/jobs/$JOB
mkdir -p "$OUT/logs" "$OUT/stills" "$OUT/scripts" "$OUT/traces" "$OUT/typed" "$OUT/standins" "$B22/out"
STARTED_PIDS=""
JOB_T0=$(python3 -c 'import time; print(time.time())')

log() { echo "$*" | tee -a "$OUT/logs/run.log"; }

note_pid() {
  local p=$1
  [ -n "$p" ] || return 0
  STARTED_PIDS="$STARTED_PIDS $p"
  echo "$p" >> "$OUT/logs/started-pids.txt"
  log "started pid $p"
}

stop_pid() {
  local p=$1 i
  [ -n "$p" ] || return 0
  if kill -0 "$p" 2>/dev/null; then
    log "stopping pid $p"
    kill "$p" 2>/dev/null || true
    for i in 1 2 3 4 5 6 7 8; do
      kill -0 "$p" 2>/dev/null || break
      sleep 0.4
    done
    if kill -0 "$p" 2>/dev/null; then
      kill -9 "$p" 2>/dev/null || true
      sleep 0.3
    fi
  fi
}

stop_started() {
  local p
  for p in $STARTED_PIDS; do
    stop_pid "$p"
  done
  STARTED_PIDS=""
}

grok_pct() {
  echo "N/A"
}

prompts_now() {
  log "prompts_now at $(date -u +%H:%M:%SZ)"
  if [ -x "$H/dlg" ]; then
    "$H/dlg" 2>/dev/null | tee -a "$OUT/logs/prompts_now.txt" || true
  fi
  if [ -x "$H/wins" ]; then
    "$H/wins" 2>/dev/null | tee -a "$OUT/logs/windows-now.txt" >/dev/null || true
    "$H/wins" 2>/dev/null | grep -Ei 'SecurityAgent|password|tccd|CoreServicesUIAgent|UserNotificationCenter|would like|Gatekeeper|Local Network|Automation' | tee -a "$OUT/logs/prompts_now.txt" || true
  fi
  # password prompt check
  if [ -x "$H/wins" ] && "$H/wins" 2>/dev/null | grep -qi 'SecurityAgent'; then
    still "${JOB}-password-prompt"
    log "PASSWORD PROMPT seen; VOID"
    echo VOID > "$OUT/VOID"
    return 2
  fi
  return 0
}

still() {
  local name=$1
  local dest=$OUT/stills/${name}.png
  screencapture -x "$dest"
  log "still $name -> $dest"
  echo "$name.png" >> "$OUT/logs/stills-list.txt"
}

still_front() {
  local name=$1
  local dest=$OUT/stills/${name}.png
  local id=""
  if [ -x "$H/wid" ]; then
    id=$("$H/wid" 2>/dev/null || true)
  fi
  if [ -n "$id" ] && [ "$id" != 0 ]; then
    screencapture -x -o -l "$id" "$dest"
    log "still_front $name window $id"
  else
    screencapture -x "$dest"
    log "still_front $name (whole screen; no window id)"
  fi
  echo "$name.png" >> "$OUT/logs/stills-list.txt"
}

ty() {
  # lib.sh ty: System Events keystroke then Return
  osascript -e "tell application \"System Events\" to keystroke \"$1\"" -e 'tell application "System Events" to key code 36'
  log "ty exit $? text=$1"
}

tyn() {
  osascript -e "tell application \"System Events\" to keystroke \"$1\""
  log "tyn exit $? text=$1"
}

key() {
  osascript -e "tell application \"System Events\" to key code $1"
  log "key $1 exit $?"
}

click_xy() {
  local x=$1 y=$2
  "$H/m" c "$x" "$y"
  log "click $x $y"
}

move_xy() {
  local x=$1 y=$2
  "$H/m" m "$x" "$y"
}

pixcmp() {
  python3 "$B22/harness/pixcmp.py" "$@"
}

copy_lib() {
  cp "$B22/src/lib/grok/lib.sh" "$OUT/logs/lib.sh"
}

job_start() {
  copy_lib
  : > "$OUT/logs/run.log"
  : > "$OUT/logs/stills-list.txt"
  log "JOB $JOB start $(date)"
  log "plain build"
  log "TILES_DESIGN_PACK=${TILES_DESIGN_PACK-UNSET}"
  log "Grok weekly %: $(grok_pct)"
  log "lib sha256 $(shasum -a 256 "$B22/src/lib/grok/lib.sh" | awk '{print $1}')"
  prompts_now || return $?
  still "${JOB}-start"
}

ghostty_open() {
  local script=$1 cols=$2 rows=$3
  local before after p
  before=$(pgrep -f '/Applications/Ghostty.app/Contents/MacOS/ghostty' || true)
  env -u TMUX -u TMUX_PANE -u STY -u TILES_DESIGN_PACK \
    open -na /Applications/Ghostty.app --args --config-default-files=false \
    --window-width="$cols" --window-height="$rows" -e "$script"
  local i
  for i in $(seq 40); do
    after=$(pgrep -f '/Applications/Ghostty.app/Contents/MacOS/ghostty' || true)
    for p in $after; do
      echo "$before" | grep -qx "$p" && continue
      note_pid "$p"
      echo "$p" > "$OUT/logs/ghostty.pid"
      sleep 1.2
      return 0
    done
    sleep 0.25
  done
  log "HARNESS FAIL Ghostty did not start"
  return 1
}

iterm_open() {
  local before after p
  before=$(pgrep -f '/Applications/iTerm.app/Contents/MacOS/iTerm2' || true)
  env -u TMUX -u TMUX_PANE -u STY -u TILES_DESIGN_PACK \
    open -na /Applications/iTerm.app
  local i
  for i in $(seq 50); do
    after=$(pgrep -f '/Applications/iTerm.app/Contents/MacOS/iTerm2' || true)
    for p in $after; do
      echo "$before" | grep -qx "$p" && continue
      note_pid "$p"
      echo "$p" > "$OUT/logs/iterm.pid"
      sleep 1.5
      return 0
    done
    sleep 0.25
  done
  log "HARNESS FAIL iTerm did not start"
  return 1
}

warp_open() {
  local before after p
  before=$(pgrep -f '/Applications/Warp.app/Contents/MacOS/' || true)
  env -u TMUX -u TMUX_PANE -u STY -u TILES_DESIGN_PACK \
    open -na /Applications/Warp.app
  local i
  for i in $(seq 50); do
    after=$(pgrep -x stable || pgrep -f '/Applications/Warp.app/Contents/MacOS/' || true)
    for p in $after; do
      echo "$before" | grep -qx "$p" && continue
      note_pid "$p"
      echo "$p" > "$OUT/logs/warp.pid"
      sleep 2
      return 0
    done
    sleep 0.25
  done
  log "HARNESS FAIL Warp did not start"
  return 1
}

activate_app() {
  local name=$1
  osascript -e "tell application \"$name\" to activate" >/dev/null 2>&1 || true
}

set_win_size() {
  local proc=$1 w=$2 h=$3
  osascript <<OSA
tell application "System Events"
  tell process "$proc"
    set size of window 1 to {$w, $h}
  end tell
end tell
OSA
}

set_win_pos() {
  local proc=$1 x=$2 y=$3
  osascript <<OSA
tell application "System Events"
  tell process "$proc"
    set position of window 1 to {$x, $y}
  end tell
end tell
OSA
}

win_geom() {
  local proc=$1
  osascript <<OSA
tell application "System Events"
  tell process "$proc"
    set p to position of window 1
    set s to size of window 1
    return (item 1 of p as text) & " " & (item 2 of p as text) & " " & (item 1 of s as text) & " " & (item 2 of s as text)
  end tell
end tell
OSA
}

push_job() {
  local job=$1
  local branch=scratch/grok-b22-$job
  local repo=$B22/jobs/$job
  log "pushing $branch"
  (
    cd "$repo"
    if [ ! -d .git ]; then
      git init -q
      git checkout -q -b "$branch"
    fi
    git add -A
    git -c user.name='Cursor Agent' -c user.email='cursoragent@cursor.com' commit -q -m "GROK-B22 $job results (plain build)" || true
    git remote remove origin 2>/dev/null || true
    git remote add origin "$(git -C /Users/lume/agent/repos/tiles remote get-url origin)"
    git push -u origin "$branch"
  )
  git -C /Users/lume/agent/repos/tiles ls-remote origin "refs/heads/$branch" | tee -a "$OUT/logs/push.txt"
}

job_wall() {
  python3 -c "import time; print(round(time.time()-$JOB_T0,1))"
}

hide_devicehub() {
  osascript -e 'tell application "System Events" to set visible of process "Device Hub" to false' >/dev/null 2>&1 || true
}
