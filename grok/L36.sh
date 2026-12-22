#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L36; export LIB_SHA=7344fb61bc27b5136d2f7191e019025d49b2aeec; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit 7344fb61bc27b5136d2f7191e019025d49b2aeec" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Ghostty ghostty
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
# PR 36 rebased head vs main in Ghostty on the 1x display: doctor inside the Ghostty window, then one card each; still at card time, card rows from the trace
co pr36 88a12195bc277d3acc9fbbb47a14f823a55633e3; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
system_profiler SPDisplaysDataType | grep -E "Resolution|Retina|Scale" | head -4
for b in pr36 main; do T=L36-$b
  win ghostty $T-doctor "$G/tiles-$b doctor >$O/$T-doctor.txt 2>&1; sleep 3" || exit 1; sleep 10; grep -iE "terminal|scale|cell" $O/$T-doctor.txt; quit Ghostty
  oc ghostty $T $b "$PS" || { quit Ghostty; continue; }; cardwait $T 120 || { quit Ghostty; continue; }
  sleep 1; st $T-cardtime; sleep 20; st $T-end; grep -E "tiles session|whole:|drawn|px|cell" $O/$T-trace.txt | head -8; quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
