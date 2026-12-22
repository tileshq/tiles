#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
true
JOB=v130; export LIB_SHA=be11f98f3d929777ebe8e29abcfdbd1e419ac08f; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit be11f98f3d929777ebe8e29abcfdbd1e419ac08f" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 130 vs main in Warp: card on screen at card time, then wheel stills over it (unique per-row prefix T)
co pr130 34d9b8ae09917c3e33dfabf15c17719a3d020f16; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
for b in pr130 main; do T=v130-$b; oc Warp $T $b "$PS" || continue; for k in 20000 250000; do for i in $(seq 6); do $G/m w 640 300 3 -1 $k; st $T-$k-up-$i; $G/m w 640 300 3 1 $k; st $T-$k-dn-$i; done; done; quit Warp; done
echo "ALL DONE"
# END-OF-SCRIPT
