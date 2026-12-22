#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L122e; export LIB_SHA=905852b482480312b86013a4ee0e4104c1c62fdb; git fetch -q origin $LIB_SHA && git show $LIB_SHA:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB at pinned commit $LIB_SHA"; exit 3; }; [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = 7c7ff1144024bbf0d68da01fda5b7335175ca4845421e9bbb696184e2ded56e8 ] || { echo "VOID: lib.sh at pinned commit $LIB_SHA has the wrong sha256"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Ghostty ghostty
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
printf 'import CoreGraphics;import AppKit\nlet f=NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { if (w["kCGWindowOwnerPID"] as? Int32)==f && (w["kCGWindowLayer"] as? Int)==0, let b=w["kCGWindowBounds"] as? [String:Double] { print(Int(b["X"]!),Int(b["Y"]!),Int(b["Width"]!),Int(b["Height"]!)); break } }\n' >$G/wb.swift; swiftc -O -o $G/wb $G/wb.swift; echo "window bounds helper exit $?"
# PR 122 0fb21915 vs main 70f9047d in Ghostty: the card PNG Tiles saved (true alpha, device px); alpha of the bottom-right corner, last 16 columns x last 16 rows, on both builds
for sp in $(pgrep -x Safari 2>/dev/null); do echo "Safari pid $sp open: closing it by its pid"; kill $sp; sleep 3; kill -0 $sp 2>/dev/null && kill -9 $sp; done; pgrep -x Safari >/dev/null && { echo "VOID: Safari still running"; exit 5; }; echo "no Safari process"
co pr122 0fb21915c8200f76bb737a1567b1777892b2d45f; co main 70f9047d4a6e617784fdf951c15cb05f274cb62f; echo "RESULTS built pr122 0fb21915 main 70f9047d"
printf 'import AppKit\nlet a=CommandLine.arguments\nguard let i=NSImage(contentsOfFile:a[1]),let c=i.cgImage(forProposedRect:nil,context:nil,hints:nil) else {print("no image");exit(1)}\nlet r=NSBitmapImageRep(cgImage:c);print("size \\(c.width)x\\(c.height)")\nfor y in (c.height-16)..<c.height { var s="y \\(y):"; for x in (c.width-16)..<c.width { s+=" \\(Int((r.colorAt(x:x,y:y)?.alphaComponent ?? -1)*255))" }; print(s) }\n' > $G/alpha.swift; swiftc -O -o $G/alpha $G/alpha.swift; echo "alpha helper exit $?"
CD="$HOME/Library/Caches/tiles/cards"
for b in pr122 main; do T=L122e-$b; touch $G/mark-$b; oc ghostty $T $b "$PS" || { quit Ghostty; continue; }; cardwait $T 300 || { quit Ghostty; continue; }; sleep 3; st $T-card
  f=$(find "$CD" -type f -name '*.png' -newer $G/mark-$b 2>/dev/null | head -1); echo "$T cached card: ${f:-none}"; ls -la "$CD" | tail -4; [ -n "$f" ] && { cp "$f" $O/$T-cardfile.png; $G/alpha $O/$T-cardfile.png; }
  quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
