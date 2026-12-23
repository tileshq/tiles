#!/bin/bash
# GROK-B27 shared harness. G is the VM user's real home.
set -u
G=/Users/lume
M=$G/m
WINS=$G/b27/lib/wins
OCR=$G/b27/lib/ocr
PIDS_FILE=$G/b27/logs/started-pids.txt
mkdir -p "$G/b27/logs" "$G/b27/stills" "$G/b27/out"
touch "$PIDS_FILE"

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

# type a single character with no Return (raw stand-in keys)
ty_char() {
  osascript -e "tell application \"System Events\" to keystroke \"$1\""
}

click_xy() {
  local x=$1 y=$2
  "$M" c "$x" "$y"
  echo "click $x $y"
}

move_xy() {
  "$M" m "$1" "$2"
}

# Key chords through System Events key codes, as b26 did.
key_cmd_d() {
  osascript -e 'tell application "System Events" to keystroke "d" using command down'
}
key_shift_cmd_return() {
  osascript -e 'tell application "System Events" to key code 36 using {shift down, command down}'
}
key_cmd_ctrl_right() {
  osascript -e 'tell application "System Events" to key code 124 using {command down, control down}'
}
key_cmd_ctrl_left() {
  osascript -e 'tell application "System Events" to key code 123 using {command down, control down}'
}
key_return() {
  osascript -e 'tell application "System Events" to key code 36'
}

front_ghostty() {
  osascript -e 'tell application "System Events" to set frontmost of process "Ghostty" to true' >/dev/null 2>&1 || true
}
front_iterm() {
  osascript -e 'tell application "System Events" to set frontmost of process "iTerm2" to true' >/dev/null 2>&1 || \
  osascript -e 'tell application "System Events" to set frontmost of process "iTerm" to true' >/dev/null 2>&1 || true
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

resize_ghostty_rows() {
  local rows=$1
  local cell_h=${CELL_H:-17}
  # Window height includes the title bar. Start 32 rows was 580 px at 8x17,
  # so chrome = 580 - 32*17 = 36. Keep that chrome so a grow actually grows.
  local chrome=${GHOSTTY_CHROME:-36}
  local h=$((rows * cell_h + chrome))
  osascript - "$h" <<'EOF'
on run argv
  set h to (item 1 of argv) as integer
  tell application "System Events"
    tell process "Ghostty"
      set frontmost to true
      set sz to size of window 1
      set size of window 1 to {item 1 of sz, h}
      set sz2 to size of window 1
      return (item 1 of sz2 as text) & "x" & (item 2 of sz2 as text) & " asked_h=" & (h as text)
    end tell
  end tell
end run
EOF
}

prompts_now() {
  echo "prompts_now at $(date -u +%H:%M:%SZ)"
  echo "frontmost: $(osascript -e 'tell application "System Events" to get name of first process whose frontmost is true' 2>/dev/null || true)"
  echo "windows:"
  "$WINS" 2>/dev/null || true
}

# Return 0 if a blocking dialog/password/gatekeeper-like window is listed.
# Prints matching lines. Notification banners are not dialogs.
dialog_lines() {
  "$WINS" 2>/dev/null | awk -F'\t' '
    {
      owner=$2; layer=$3; title=$6;
      lowner=tolower(owner); ltitle=tolower(title);
      if (owner=="UserNotificationCenter" || owner=="SecurityAgent" || owner=="CoreServicesUIAgent" || owner=="tccd" || owner=="universalAccessAuthWarn") {
        print; next
      }
      if (ltitle ~ /would like to access/ || ltitle ~ /keychain/ || ltitle ~ /password/ || ltitle ~ /not open/ || ltitle ~ /downloaded from the internet/ || ltitle ~ /wants to control/ || ltitle ~ /automation/) {
        print; next
      }
    }
  '
}

open_ghostty() {
  local script=$1 cols=$2 rows=$3
  local before after pid
  before=$(pgrep -f "/Applications/Ghostty.app/Contents/MacOS/ghostty" | tr "\n" " ")
  env -u TMUX -u TMUX_PANE -u STY -u HERDR_ENV -u WARP_IS_LOCAL \
    open -na /Applications/Ghostty.app --args --config-default-files=false --window-save-state=never --window-width="$cols" --window-height="$rows" -e "$script"
  pid=""
  for i in $(seq 50); do
    after=$(pgrep -f "/Applications/Ghostty.app/Contents/MacOS/ghostty" | tr "\n" " ")
    for p in $after; do
      case " $before " in
        *" $p "*) ;;
        *) pid=$p; break ;;
      esac
    done
    [ -n "$pid" ] && break
    sleep 0.15
  done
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

log_ps_tiles() {
  ps -axo pid,ppid,tty,command | awk 'BEGIN{IGNORECASE=1} /tiles|codex|s3.py|s4.sh|Ghostty|iTerm/ && !/awk/ {print}'
}
