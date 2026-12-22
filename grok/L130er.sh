#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L130er; export LIB_SHA=905852b482480312b86013a4ee0e4104c1c62fdb; git fetch -q origin $LIB_SHA && git show $LIB_SHA:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB at pinned commit $LIB_SHA"; exit 3; }; [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = 7c7ff1144024bbf0d68da01fda5b7335175ca4845421e9bbb696184e2ded56e8 ] || { echo "VOID: lib.sh at pinned commit $LIB_SHA has the wrong sha256"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Warp warp
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
printf 'import CoreGraphics;import AppKit\nlet f=NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { if (w["kCGWindowOwnerPID"] as? Int32)==f && (w["kCGWindowLayer"] as? Int)==0, let b=w["kCGWindowBounds"] as? [String:Double] { print(Int(b["X"]!),Int(b["Y"]!),Int(b["Width"]!),Int(b["Height"]!)); break } }\n' >$G/wb.swift; swiftc -O -o $G/wb $G/wb.swift; echo "window bounds helper exit $?"
# PR 130 head 34d9b8ae vs main a7f6e645 in Warp: card on screen, then scroll; each scroll step must change the still (wheelchk) or the row is VOID; wheel first, PageUp/PageDown keys if the wheel does not land
for sp in $(pgrep -x Safari 2>/dev/null); do echo "Safari pid $sp open: closing it by its pid"; kill $sp; sleep 3; kill -0 $sp 2>/dev/null && kill -9 $sp; done; pgrep -x Safari >/dev/null && { echo "VOID: Safari still running"; exit 5; }; echo "no Safari process"
co pr130 34d9b8ae09917c3e33dfabf15c17719a3d020f16; co main a7f6e645a85533edbcc3667b9c3490e1033e03dc
for b in pr130 main; do T=L130er-$b; oc Warp $T $b "$PS" || { quit Warp; continue; }; cardwait $T 300 || { quit Warp; continue; }; sleep 1; st $T-card
  X=0 Y=25 W=1280 H=775; read X Y W H < <($G/wb) || true; cx=$((X+W/2)); cy=$((Y+H/3)); $G/m m $cx $cy
  $G/m w $cx $cy 3 -1 20000; sleep 1; st $T-probe; M=wheel; wheelchk $T-card $T-probe || { M=keys; osascript -e 'tell application "System Events" to key code 116'; sleep 1; st $T-probe2; wheelchk $T-card $T-probe2 || { echo "VOID row $T: neither wheel nor PageUp scrolled"; quit Warp; continue; }; }
  echo "scroll method $M"; for k in 20000 250000; do for i in 1 2 3 4 5 6; do
    if [ $M = wheel ]; then $G/m w $cx $cy 3 -1 $k; else osascript -e 'tell application "System Events" to key code 116'; fi; st $T-$k-up-$i
    if [ $M = wheel ]; then $G/m w $cx $cy 3 1 $k; else osascript -e 'tell application "System Events" to key code 121'; fi; st $T-$k-dn-$i; done; done
  grep -E "tiles session|whole:|replaced|cover" $O/$T-trace.txt | head -8; quit Warp; done
echo "ALL DONE"
# END-OF-SCRIPT
