#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L127d; export LIB_SHA=2024e4c98f666bec6e2a7869cb01cb1ccee32b8c; git fetch -q origin $LIB_SHA && git show $LIB_SHA:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB at pinned commit $LIB_SHA"; exit 3; }; [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = bfdbb5580a91cef7da65ac033c86c9db33bfe0740807642471a7e4f149886b91 ] || { echo "VOID: lib.sh at pinned commit $LIB_SHA has the wrong sha256"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Ghostty ghostty
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
# PR 127 at a63f0533 vs main 70f9047d in Ghostty: (a) OpenCode TUI card, Cmd+Shift+D splits below; (b) main-screen case: 'opencode run' (no TUI) draws a card in the shell's main screen, then split below. Stills before the split and from 0.2 s after
for sp in $(pgrep -x Safari 2>/dev/null); do echo "Safari pid $sp open: closing it by its pid"; kill $sp; sleep 3; kill -0 $sp 2>/dev/null && kill -9 $sp; done; pgrep -x Safari >/dev/null && { echo "VOID: Safari still running"; exit 5; }; echo "no Safari process"
co pr127 a63f0533cb7892a6c2c10f2047d904858f3fdbd1; co main 70f9047d4a6e617784fdf951c15cb05f274cb62f; echo "RESULTS built pr127 a63f0533 main 70f9047d"
splitnow(){ st $1-before; osascript -e 'with timeout of 10 seconds' -e 'tell application "Ghostty" to activate' -e 'end timeout'; osascript -e 'tell application "System Events" to keystroke "d" using {command down, shift down}'
  for i in $(seq 10); do sleep 0.2; st $1-split-$i; done; sleep 3; st $1-settled; grep -E "resized|rows by|drawn|whole|forgot|placement" $O/$1-trace.txt | head -12; }
for b in pr127 main; do T=L127d-tui-$b; oc ghostty $T $b "$PS" || { quit Ghostty; continue; }; cardwait $T 300 || { quit Ghostty; continue; }; sleep 2; splitnow $T; quit Ghostty; done
for b in pr127 main; do T=L127d-main-$b; ocpick || continue
  win ghostty $T "$G/tiles-$b run opencode run 'Chart weekly signups W1 to W8 as a line chart with the Tiles chart tool, then stop. 120 180 210 260 240 300 340 390.'" || { quit Ghostty; continue; }
  cardwait $T 300 || { quit Ghostty; continue; }; sleep 5; splitnow $T; quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
