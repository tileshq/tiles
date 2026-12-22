#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Ghostty.app ] || brew install --cask ghostty
JOB=g122; git fetch -q origin 0912f0a84e6d1cfbc1dce3b25ebb6cd1a0a21ddb && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
unset TMUX TMUX_PANE STY; need opencode osascript screencapture git cargo; [ -d /Applications/Ghostty.app ] || { echo "need: no Ghostty.app"; exit 127; }
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat' >/dev/null 2>&1; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
oc(){ need opencode; win $1 $2 "$G/tiles-$3 run opencode"; sleep 25; nb; ty "$4"; for i in $(seq 75); do sleep 2; grep -qE ' whole:| shown settled| sent settled| drawn in its block' $O/$2-trace.txt 2>/dev/null && break; done; sleep 3; nb; st $2-card; grep -E "tiles session|window: opened" $O/$2-trace.txt | head -2; cardok $2; }
# PR 122: card shadow edge in Ghostty, head vs main
co pr122 0fb21915c8200f76bb737a1567b1777892b2d45f; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
for b in pr122 main; do oc ghostty 122-$b $b "$P1"; quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
