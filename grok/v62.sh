#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
true
JOB=v62; export LIB_SHA=93014d485e4bb5c2aa23033bcb78a4dea0e93109; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit 93014d485e4bb5c2aa23033bcb78a4dea0e93109" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 62 inline in Warp, card still at card time
co pr62 57074464ae19f68e4aa5d88b1208a4a0b0e45aa1; oc Warp v62 pr62 "$PS"; quit Warp
echo "ALL DONE"
# END-OF-SCRIPT
