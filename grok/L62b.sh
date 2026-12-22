#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L62b; export LIB_SHA=7344fb61bc27b5136d2f7191e019025d49b2aeec; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit 7344fb61bc27b5136d2f7191e019025d49b2aeec" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Ghostty ghostty
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
# PR 62 head vs main in Ghostty: the chart through the Tiles tool first, then 12 fixed full-width digit lines from a script in the workspace; stills only once the trace shows the card
mkdir -p $G/ws; printf 'for i in 1 2 3 4 5 6 7 8 9 10 11 12; do printf "%%s\\n" 123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890; done\n' > $G/ws/digits.sh; cat $G/ws/digits.sh
co pr62 57074464ae19f68e4aa5d88b1208a4a0b0e45aa1; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
Q="Do exactly two steps, nothing else, and touch no file. Step 1: call the Tiles chart tool for a column chart of W1 120, W2 180, W3 150, W4 240. Step 2: run the shell command sh ./digits.sh in the current folder once. Then stop."
for b in pr62 main; do T=L62b-$b; oc ghostty $T $b "$Q" || { quit Ghostty; continue; }
  cardwait $T 120 || { quit Ghostty; continue; }; for i in 1 2 3 4 5 6 7 8 9 10; do sleep 2; st $T-at-$i; done
  sleep 15; st $T-end; grep -E "tiles session|whole:|drawn" $O/$T-trace.txt | head -4; quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
