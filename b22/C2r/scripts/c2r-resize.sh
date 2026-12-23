#!/bin/bash
# Set front Ghostty window height to rows*17 px, keeping current width.
set -u
ROWS=$1
H=$((ROWS * 17))
osascript - "$H" <<'EOF'
on run argv
  set h to (item 1 of argv) as integer
  tell application "System Events"
    tell process "Ghostty"
      set frontmost to true
      set sz to size of window 1
      set size of window 1 to {item 1 of sz, h}
      set sz2 to size of window 1
      return (item 1 of sz2 as text) & "x" & (item 2 of sz2 as text)
    end tell
  end tell
end run
EOF
