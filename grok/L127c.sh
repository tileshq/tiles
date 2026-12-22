#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L127c; git fetch -q origin scratch/grok-mac-lib && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; export LIB_SHA=$(git rev-parse FETCH_HEAD); [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = 57ea8da706d015b70bd025c0970119514fb4ceb231882f6a5590e4bb1f53b24c ] || { echo "VOID: lib at $LIB_SHA is not lib14"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Ghostty ghostty
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
# PR 127 at 5b70a49b vs main a7f6e645 in Ghostty: one card on screen, Cmd+Shift+D splits below; stills from 0.2 s
co pr127 5b70a49b86bbcb31c0fa6174af225d448d704e17; co main a7f6e645a85533edbcc3667b9c3490e1033e03dc
for b in pr127 main; do T=L127c-$b; oc ghostty $T $b "$PS" || { quit Ghostty; continue; }; cardwait $T 300 || { quit Ghostty; continue; }
  osascript -e 'with timeout of 10 seconds' -e 'tell application "Ghostty" to activate' -e 'end timeout'; osascript -e 'tell application "System Events" to keystroke "d" using {command down, shift down}'
  for i in $(seq 10); do sleep 0.2; st $T-split-$i; done; sleep 3; st $T-settled; grep -E "resized|rows by|drawn|whole" $O/$T-trace.txt | head -8; quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
