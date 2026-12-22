#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L122c; git fetch -q origin scratch/grok-mac-lib && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; export LIB_SHA=$(git rev-parse FETCH_HEAD); [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = 57ea8da706d015b70bd025c0970119514fb4ceb231882f6a5590e4bb1f53b24c ] || { echo "VOID: lib at $LIB_SHA is not lib14"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Ghostty ghostty
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
# PR 122 head 0fb21915 vs main a7f6e645 in Ghostty: the card's shadow edge inside its tile, stills at card time and settled
co pr122 0fb21915c8200f76bb737a1567b1777892b2d45f; co main a7f6e645a85533edbcc3667b9c3490e1033e03dc
for b in pr122 main; do T=L122c-$b; oc ghostty $T $b "$PS" || { quit Ghostty; continue; }; cardwait $T 300 || { quit Ghostty; continue; }; sleep 1; st $T-cardtime; sleep 15; st $T-settled; grep -E "tiles session|whole:|drawn" $O/$T-trace.txt | head -4; quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
