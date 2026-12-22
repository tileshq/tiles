#!/bin/bash
# PR 36 Ghostty rerun. Sources grok/lib.sh from b7d81712 so Ghostty launches
# without TMUX/TMUX_PANE/STY, and oc() logs seconds from prompt to first card.
# The still is taken as soon as the card is in the trace: the prompt then writes
# 30 lines, which scrolls the inline card off screen during lib.sh's 3s wait.
export HOME=/Users/lume
export PATH="$HOME/.opencode/bin:$PATH"
JOB=g36rerun
LIB_SHA=b7d81712f4c5e99c1a64ed9edc8f465178f6ab1a
LIB_SUM=7f6159c5ad25758f1a968525aba8434b4c6fd20d2a79b54a8cd1467208bed729

# Keep lib and this script off the work tree: co() detaches onto the PR commit.
mkdir -p /tmp/gk grok-out/$JOB
cp grok/lib.sh /tmp/gk-lib.sh
cp grok/g36rerun.sh grok-out/$JOB/g36rerun.sh
got=$(shasum -a 256 /tmp/gk-lib.sh | cut -d' ' -f1)
[ "$got" = "$LIB_SUM" ] || { echo "lib sha256 mismatch: $got"; exit 3; }
echo "using lib $LIB_SHA sha256 $got"

. /tmp/gk-lib.sh
unset TMUX TMUX_PANE STY
need opencode osascript screencapture git cargo
[ -d /Applications/Ghostty.app ] || { echo "need: no Ghostty.app"; exit 127; }

# Mouse drag helper used to swipe notification banners off screen.
if [ ! -x /tmp/gk/drag ]; then
  cat >/tmp/gk/drag.swift <<'SWIFT'
import CoreGraphics
import Foundation
let a = CommandLine.arguments
let s = CGEventSource(stateID: .hidSystemState)
let x1 = Double(a[1])!, y1 = Double(a[2])!, x2 = Double(a[3])!, y2 = Double(a[4])!
let start = CGPoint(x: x1, y: y1)
CGEvent(mouseEventSource: s, mouseType: .mouseMoved, mouseCursorPosition: start, mouseButton: .left)?.post(tap: .cghidEventTap)
usleep(80000)
CGEvent(mouseEventSource: s, mouseType: .leftMouseDown, mouseCursorPosition: start, mouseButton: .left)?.post(tap: .cghidEventTap)
let steps = 12
for i in 1...steps {
  let t = Double(i) / Double(steps)
  let p = CGPoint(x: x1 + (x2-x1)*t, y: y1 + (y2-y1)*t)
  CGEvent(mouseEventSource: s, mouseType: .leftMouseDragged, mouseCursorPosition: p, mouseButton: .left)?.post(tap: .cghidEventTap)
  usleep(20000)
}
let end = CGPoint(x: x2, y: y2)
CGEvent(mouseEventSource: s, mouseType: .leftMouseUp, mouseCursorPosition: end, mouseButton: .left)?.post(tap: .cghidEventTap)
SWIFT
  swiftc -O -o /tmp/gk/drag /tmp/gk/drag.swift
fi

nb() {
  # Gatekeeper "downloaded from the Internet" dialog, if it is still up.
  osascript -e 'tell application "System Events" to tell process "CoreServicesUIAgent" to click button "Open" of window 1' >/dev/null 2>&1 || true

  # Ghostty automatic-update sheet, if it is up.
  osascript >/dev/null 2>&1 <<'EOF' || true
tell application "System Events"
  if exists process "ghostty" then
    tell process "ghostty"
      repeat with w in windows
        try
          repeat with s in sheets of w
            repeat with b in buttons of s
              set n to name of b as text
              if n is "Don't Check" or n is "Don't Enable" or n is "Not Now" or n is "Later" then click b
            end repeat
          end repeat
        end try
      end repeat
    end tell
  end if
end tell
EOF

  # Swipe any Notification Center banners off to the right. Do not click the
  # menu bar: that opens Notification Center.
  local i info x y
  for i in 1 2 3 4 5 6 7 8; do
    info=$(osascript 2>/dev/null <<'EOF'
tell application "System Events"
  tell process "NotificationCenter"
    try
      set w to first window whose name is "Notification Center"
    on error
      return "none"
    end try
    try
      set banner to group 1 of scroll area 1 of group 1 of group 1 of w
    on error
      return "panel"
    end try
    if (count of UI elements of banner) is 0 then return "none"
    set g to UI element 1 of banner
    set p to position of g
    set s to size of g
    set cx to (item 1 of p) + ((item 1 of s) / 2)
    set cy to (item 2 of p) + ((item 2 of s) / 2)
    return (cx as integer as text) & " " & (cy as integer as text)
  end tell
end tell
EOF
)
    case "$info" in
      none|"") break ;;
      panel)
        osascript -e 'tell application "System Events" to key code 53' >/dev/null 2>&1 || true
        sleep 0.3
        ;;
      *)
        x=${info%% *}
        y=${info##* }
        [ "$y" -ge 44 ] || y=60
        /tmp/gk/drag "$x" "$y" 1275 "$y" >/dev/null 2>&1 || true
        sleep 0.35
        ;;
    esac
  done

  osascript -e 'tell application "System Events" to tell process "NotificationCenter" to get name of first window whose name is "Notification Center"' >/dev/null 2>&1 && {
    osascript -e 'tell application "System Events" to key code 53' >/dev/null 2>&1 || true
    sleep 0.3
  }
  echo "cleared notification banners"
}

# Every still is taken only after banners are dismissed.
st() { nb; screencapture -x $O/$1.png; echo "still $1"; }

# lib.sh quit waits on a Ghostty AppleEvent that blocks on the terminate sheet.
quit() {
  osascript -e "tell application \"$1\" to quit" >/dev/null 2>&1 &
  local i
  for i in 1 2 3 4 5 6 7 8 9 10; do
    osascript -e 'tell application "System Events" to tell process "ghostty" to click button "Terminate" of sheet 1 of window 1' >/dev/null 2>&1 && break
    sleep 0.4
  done
  sleep 2
}

# Same launch, prompt, and prompt-to-card timing as lib.sh oc(), but the still
# is taken as soon as the card is in the trace so the inline chart is visible.
oc() {
  need opencode
  win $1 $2 "$G/tiles-$3 run opencode"
  sleep 25
  ty "$4"
  t0=$(date +%s)
  local i
  for i in $(seq 360); do
    sleep 0.5
    if cardseen $2; then
      echo "card first in the trace $(( $(date +%s)-t0 )) s after the prompt ($(date -u +%H:%M:%SZ))"
      st $2-card
      break
    fi
  done
  cardok $2
  [ "$1" = terminal ] || inlinechk $2
}

# PR 36 card height in Ghostty at the VM's 1x display.
co pr36 93400eeffae5ef1b9c9112ea048d8439419b5b2d
win ghostty 36-doctor "$G/tiles-pr36 doctor >$O/36-doctor.txt 2>&1; sleep 20"
sleep 8
st 36-doctor
quit Ghostty
grep -E "^terminal|scale|cell" $O/36-doctor.txt
oc ghostty 36-oc pr36 "$P1"
quit Ghostty
echo "ALL DONE"
# END-OF-SCRIPT
