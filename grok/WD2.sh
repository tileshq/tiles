#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=WD2; export LIB_SHA=2024e4c98f666bec6e2a7869cb01cb1ccee32b8c; git fetch -q origin $LIB_SHA && git show $LIB_SHA:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB at pinned commit $LIB_SHA"; exit 3; }; [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = bfdbb5580a91cef7da65ac033c86c9db33bfe0740807642471a7e4f149886b91 ] || { echo "VOID: lib.sh at pinned commit $LIB_SHA has the wrong sha256"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Warp warp
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
printf 'import CoreGraphics;import AppKit\nlet f=NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { if (w["kCGWindowOwnerPID"] as? Int32)==f && (w["kCGWindowLayer"] as? Int)==0, let b=w["kCGWindowBounds"] as? [String:Double] { print(Int(b["X"]!),Int(b["Y"]!),Int(b["Width"]!),Int(b["Height"]!)); break } }\n' >$G/wb.swift; swiftc -O -o $G/wb $G/wb.swift; echo "window bounds helper exit $?"
# Warp dry run after the agent's one-time Skip-for-now setup: Safari quit first, one shell check, a main card row, any Safari = VOID
co main a7f6e645a85533edbcc3667b9c3490e1033e03dc; T=WD2-main
oc Warp $T main "$PS" || { quit Warp; exit 1; }; cardwait $T 300 && st $T-card; quit Warp
grep -E "tiles session|whole:|drawn in its block" $O/$T-trace.txt | head -4
echo "ALL DONE"
# END-OF-SCRIPT
