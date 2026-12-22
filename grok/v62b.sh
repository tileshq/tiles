#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Ghostty.app ] || brew install --cask ghostty
JOB=v62b; export LIB_SHA=be11f98f3d929777ebe8e29abcfdbd1e419ac08f; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit be11f98f3d929777ebe8e29abcfdbd1e419ac08f" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
prep_oc || exit 5
# PR 62 head vs main in Ghostty: narrow window so card covers right edge while reply's long lines reach last column; stills at card time
co pr62 57074464ae19f68e4aa5d88b1208a4a0b0e45aa1; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
Q="Chart W1 120, W2 180, W3 150, W4 240 as columns, then print 12 lines, each the digits 1234567890 repeated to fill a full line with no spaces, then stop."
for b in pr62 main; do T=v62b-$b; win ghostty $T "$G/tiles-$b run opencode"; sleep 12; osascript -e 'tell application "System Events" to tell process "Ghostty" to set size of front window to {560, 700}'; sleep 10
put ghostty $T "$Q" || continue; for i in $(seq 90); do sleep 1; cardseen $T && break; done; for i in 1 2 3 4 5 6; do sleep 2; st $T-at-$i; done; sleep 20; nb2; st $T-end; cardok $T; echo "row $T model $M standalone $(grep -c . <(ps -axww -o command= | grep '[o]pencode --standalone'))"; inlinechk $T; grep -m3 -E "tiles session|drawn|whole" $O/$T-trace.txt; quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
