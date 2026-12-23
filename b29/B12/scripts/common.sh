#!/bin/bash
# GROK-B29 shared harness. G is the VM user's real home.
# ps is only ever: ps -axo pid,ppid,tty,comm
set -u
G=/Users/lume
M=$G/m
LIB=$G/b29/lib
WINS=$LIB/wins
OCR=$LIB/ocr
PXDIFF=$LIB/pxdiff
WBOUNDS=$LIB/wbounds
DLG=$LIB/dlg
BLANKTOP=$LIB/blanktop
PIDS_FILE=$G/b29/logs/started-pids.txt
mkdir -p "$G/b29/logs" "$G/b29/stills" "$G/b29/out" "$G/b29/home"
touch "$PIDS_FILE"

ps_now() {
  ps -axo pid,ppid,tty,comm
}

note_pid() {
  local p=$1
  [ -n "$p" ] || return 0
  echo "$p" >> "$PIDS_FILE"
}

stop_pid() {
  local p=$1 i
  [ -n "$p" ] || return 0
  if kill -0 "$p" 2>/dev/null; then
    kill "$p" 2>/dev/null || true
    for i in 1 2 3 4 5 6 7 8; do
      kill -0 "$p" 2>/dev/null || break
      sleep 0.25
    done
    if kill -0 "$p" 2>/dev/null; then
      kill -9 "$p" 2>/dev/null || true
    fi
    echo "stopped pid $p"
  else
    echo "pid $p already gone"
  fi
}

still() {
  local dest=$1
  mkdir -p "$(dirname "$dest")"
  screencapture -x "$dest"
  echo "still $dest"
}

# lib ty: keystroke then Return
ty() {
  osascript -e "tell application \"System Events\" to keystroke \"$1\"" -e 'tell application "System Events" to key code 36'
  echo "typed exit $?"
}

ty_char() {
  osascript -e "tell application \"System Events\" to keystroke \"$1\""
}

# Single keys through System Events key codes, as b28.
# Down 125, Up 126, Page Down 121, Page Up 116, Home 115, End 119
key() {
  osascript -e "tell application \"System Events\" to key code $1"
}

click_xy() {
  "$M" m "$1" "$2"
  sleep 0.05
  "$M" c "$1" "$2"
  echo "click $1 $2"
}

click_xy_gap() {
  "$LIB/clickgap" "$1" "$2"
  echo "clickgap $1 $2"
}

move_xy() {
  "$M" m "$1" "$2"
}

front_app() {
  local name=$1
  osascript -e "tell application \"System Events\" to set frontmost of process \"$name\" to true" >/dev/null 2>&1 || true
}

hide_device_hub() {
  osascript -e 'tell application "System Events" to set visible of process "Device Hub" to false' >/dev/null 2>&1 || true
}

ghostty_size() {
  osascript <<'EOF'
tell application "System Events"
  tell process "Ghostty"
    set frontmost to true
    set sz to size of window 1
    return (item 1 of sz as text) & "x" & (item 2 of sz as text)
  end tell
end tell
EOF
}

iterm_size() {
  osascript <<'EOF'
tell application "System Events"
  tell process "iTerm2"
    set frontmost to true
    set sz to size of window 1
    return (item 1 of sz as text) & "x" & (item 2 of sz as text)
  end tell
end tell
EOF
}

set_front_window_size() {
  local proc=$1 w=$2 h=$3
  osascript - "$proc" "$w" "$h" <<'EOF'
on run argv
  set proc to item 1 of argv
  set w to (item 2 of argv) as integer
  set h to (item 3 of argv) as integer
  tell application "System Events"
    tell process proc
      set frontmost to true
      set size of window 1 to {w, h}
      set sz2 to size of window 1
      return (item 1 of sz2 as text) & "x" & (item 2 of sz2 as text) & " asked=" & (w as text) & "x" & (h as text)
    end tell
  end tell
end run
EOF
}

resize_ghostty_rows() {
  local rows=$1
  local cell_h=${CELL_H:-17}
  local chrome=${GHOSTTY_CHROME:-36}
  local h=$((rows * cell_h + chrome))
  local cur
  cur=$(ghostty_size)
  local w=${cur%x*}
  echo "resize ask rows=$rows height=$h keep_width=$w chrome=$chrome cell_h=$cell_h"
  set_front_window_size Ghostty "$w" "$h"
}

# pinned lib.sh has no prompts_now; lib dlg plus a full window list
prompts_now() {
  echo "prompts_now at $(date -u +%H:%M:%SZ)"
  echo "note: pinned lib.sh has no prompts_now; ran lib dlg plus a full window list"
  echo "lib dlg:"
  "$DLG" 2>/dev/null || true
  echo "frontmost: $(osascript -e 'tell application "System Events" to get name of first process whose frontmost is true' 2>/dev/null || true)"
  echo "windows:"
  "$WINS" 2>/dev/null || true
}

dialog_lines() {
  "$WINS" 2>/dev/null | awk -F'\t' '
    {
      owner=$2; layer=$3; title=$6;
      ltitle=tolower(title);
      if (owner=="UserNotificationCenter" || owner=="SecurityAgent" || owner=="CoreServicesUIAgent" || owner=="tccd" || owner=="universalAccessAuthWarn") {
        print; next
      }
      if (ltitle ~ /would like to access/ || ltitle ~ /keychain/ || ltitle ~ /password/ || ltitle ~ /not open/ || ltitle ~ /downloaded from the internet/ || ltitle ~ /wants to control/ || ltitle ~ /automation/) {
        print; next
      }
    }
  '
}

# Find a new pid whose comm is the app binary, using only allowed ps.
pids_for_comm() {
  local needle=$1
  ps_now | awk -v n="$needle" 'NR>1 && index($4, n) {print $1}'
}

open_ghostty() {
  local script=$1 cols=$2 rows=$3
  local before after pid i p
  before=$(pids_for_comm "/Applications/Ghostty.app/Contents/MacOS/ghostty" | tr "\n" " ")
  echo "ps before Ghostty open:"
  ps_now | awk 'NR==1 || /Ghostty.app\/Contents\/MacOS\/ghostty/'
  env -u TMUX -u TMUX_PANE -u STY -u HERDR_ENV -u WARP_IS_LOCAL \
    open -na /Applications/Ghostty.app --args --config-default-files=false --window-save-state=never --window-width="$cols" --window-height="$rows" -e "$script"
  pid=""
  for i in $(seq 80); do
    after=$(pids_for_comm "/Applications/Ghostty.app/Contents/MacOS/ghostty" | tr "\n" " ")
    for p in $after; do
      case " $before " in
        *" $p "*) ;;
        *) pid=$p; break ;;
      esac
    done
    [ -n "$pid" ] && break
    sleep 0.15
  done
  echo "ps after Ghostty open:"
  ps_now | awk 'NR==1 || /Ghostty.app\/Contents\/MacOS\/ghostty/'
  echo "$pid"
}

wait_file() {
  local f=$1 n=${2:-80} i
  for i in $(seq "$n"); do
    [ -f "$f" ] && return 0
    sleep 0.1
  done
  return 1
}

wait_trace_start() {
  local f=$1 n=${2:-80} i
  for i in $(seq "$n"); do
    if [ -f "$f" ] && grep -q ' start ' "$f"; then
      return 0
    fi
    sleep 0.1
  done
  return 1
}

trace_scroll_count() {
  local f=$1
  if [ -f "$f" ]; then
    grep -c 'kind=scroll' "$f" || true
  else
    echo 0
  fi
}

px_changed() {
  "$PXDIFF" "$1" "$2" "${@:3}"
}

window_rect() {
  "$WBOUNDS" "$1"
}

ocr_still() {
  "$OCR" "$1"
}
