#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L174w6; export LIB_SHA=37903213b2b6da238d856d1fd7c63e2ef1d92ec0; git fetch -q origin $LIB_SHA && git show $LIB_SHA:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB at pinned commit $LIB_SHA"; exit 3; }; [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = 366f1160bfc4712f9d34302a8c4a2df089328a674aad672cc696291f8fc38e24 ] || { echo "VOID: lib.sh at pinned commit $LIB_SHA has the wrong sha256"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Warp warp
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
printf 'import CoreGraphics;import AppKit\nlet f=NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { if (w["kCGWindowOwnerPID"] as? Int32)==f && (w["kCGWindowLayer"] as? Int)==0, let b=w["kCGWindowBounds"] as? [String:Double] { print(Int(b["X"]!),Int(b["Y"]!),Int(b["Width"]!),Int(b["Height"]!)); break } }\n' >$G/wb.swift; swiftc -O -o $G/wb $G/wb.swift; echo "window bounds helper exit $?"
# PR 174 at 8e3841d2 vs main a7f6e645 in Warp: card-time still, then scroll (wheel or PageUp keys, wheelchk) with stills
for sp in $(pgrep -x Safari 2>/dev/null); do echo "Safari pid $sp open: closing it by its pid"; kill $sp; sleep 3; kill -0 $sp 2>/dev/null && kill -9 $sp; done; pgrep -x Safari >/dev/null && { echo "VOID: Safari still running"; exit 5; }; echo "no Safari process"
co pr174 8e3841d28d6d6b5ee29269efb35fcb74e4c110e4; co main a7f6e645a85533edbcc3667b9c3490e1033e03dc; echo "RESULTS built pr174 8e3841d2"
for b in pr174 main; do T=L174w6-$b; oc Warp $T $b "$PS" || { quit Warp; continue; }; cardwait $T 300 || { quit Warp; continue; }; sleep 1; st $T-card
  X=0 Y=25 W=1280 H=775; read X Y W H < <($G/wb) || true; cx=$((X+W/2)); cy=$((Y+H/3)); $G/m m $cx $cy
  $G/m w $cx $cy 3 -1 20000; sleep 1; st $T-probe; M=wheel; wheelchk $T-card $T-probe probe || { M=keys; osascript -e 'tell application "System Events" to key code 116'; sleep 1; st $T-probe2; wheelchk $T-card $T-probe2 || { echo "VOID row $T: neither wheel nor PageUp scrolled"; quit Warp; continue; }; }
  echo "scroll method $M"; for k in 20000 250000; do for i in 1 2 3 4 5 6; do
    if [ $M = wheel ]; then $G/m w $cx $cy 3 -1 $k; else osascript -e 'tell application "System Events" to key code 116'; fi; st $T-$k-up-$i
    if [ $M = wheel ]; then $G/m w $cx $cy 3 1 $k; else osascript -e 'tell application "System Events" to key code 121'; fi; st $T-$k-dn-$i; done; done
  grep -E "tiles session|entrance|whole:|forget|stale|replaced" $O/$T-trace.txt | head -8; quit Warp; done
echo "ALL DONE"
# END-OF-SCRIPT
