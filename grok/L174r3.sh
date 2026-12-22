#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L174r3; export LIB_SHA=2024e4c98f666bec6e2a7869cb01cb1ccee32b8c; git fetch -q origin $LIB_SHA && git show $LIB_SHA:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB at pinned commit $LIB_SHA"; exit 3; }; [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = bfdbb5580a91cef7da65ac033c86c9db33bfe0740807642471a7e4f149886b91 ] || { echo "VOID: lib.sh at pinned commit $LIB_SHA has the wrong sha256"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Rex rex-app
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
printf 'import CoreGraphics;import AppKit\nlet f=NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { if (w["kCGWindowOwnerPID"] as? Int32)==f && (w["kCGWindowLayer"] as? Int)==0, let b=w["kCGWindowBounds"] as? [String:Double] { print(Int(b["X"]!),Int(b["Y"]!),Int(b["Width"]!),Int(b["Height"]!)); break } }\n' >$G/wb.swift; swiftc -O -o $G/wb $G/wb.swift; echo "window bounds helper exit $?"
# PR 174 at 8e3841d2 vs main a7f6e645 in Rex: card-time still, then scroll (wheel or PageUp keys, wheelchk) with stills
co pr174 8e3841d28d6d6b5ee29269efb35fcb74e4c110e4; co main a7f6e645a85533edbcc3667b9c3490e1033e03dc; echo "RESULTS built pr174 8e3841d2"
for b in pr174 main; do T=L174r3-$b; oc Rex $T $b "$PS" || { quit Rex; continue; }; cardwait $T 300 || { quit Rex; continue; }; sleep 1; st $T-card
  X=0 Y=25 W=1280 H=775; read X Y W H < <($G/wb) || true; cx=$((X+W/2)); cy=$((Y+H/3)); $G/m m $cx $cy
  $G/m w $cx $cy 3 -1 20000; sleep 1; st $T-probe; M=wheel; wheelchk $T-card $T-probe || { M=keys; osascript -e 'tell application "System Events" to key code 116'; sleep 1; st $T-probe2; wheelchk $T-card $T-probe2 || { echo "VOID row $T: neither wheel nor PageUp scrolled"; quit Rex; continue; }; }
  echo "scroll method $M"; for k in 20000 250000; do for i in 1 2 3 4 5 6; do
    if [ $M = wheel ]; then $G/m w $cx $cy 3 -1 $k; else osascript -e 'tell application "System Events" to key code 116'; fi; st $T-$k-up-$i
    if [ $M = wheel ]; then $G/m w $cx $cy 3 1 $k; else osascript -e 'tell application "System Events" to key code 121'; fi; st $T-$k-dn-$i; done; done
  grep -E "tiles session|entrance|whole:|forget|stale|replaced" $O/$T-trace.txt | head -8; quit Rex; done
echo "ALL DONE"
# END-OF-SCRIPT
