#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L168d; git fetch -q origin scratch/grok-mac-lib && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; export LIB_SHA=$(git rev-parse FETCH_HEAD); [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = 57ea8da706d015b70bd025c0970119514fb4ceb231882f6a5590e4bb1f53b24c ] || { echo "VOID: lib at $LIB_SHA is not lib14"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Ghostty ghostty
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
# PR 168 at exactly 6c587d24 in Ghostty: find a point where the hover readout is placed, hold the cursor still 3 s, take the still while held (ring + readout text must show)
co pr168 6c587d244d33fad5968f2de33c03aa590cd64650; echo "RESULTS built $(git rev-parse HEAD)"; T=L168d
printf 'import CoreGraphics;import AppKit\nlet f=NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { if (w["kCGWindowOwnerPID"] as? Int32)==f && (w["kCGWindowLayer"] as? Int)==0, let b=w["kCGWindowBounds"] as? [String:Double] { print(Int(b["X"]!),Int(b["Y"]!),Int(b["Width"]!),Int(b["Height"]!)); break } }\n' >$G/wb.swift; swiftc -O -o $G/wb $G/wb.swift; echo "window bounds helper exit $?"
oc ghostty $T pr168 "Chart signups by channel W1 to W8 as a multi-line chart, then stop. Paid 180 220 270 330 400 482 530 566. Organic 410 430 445 450 462 470 476 488. Referral 150 160 140 170 180 120 150 160." || exit 1; cardwait $T 300 || exit 1; sleep 20
X=0 Y=25 W=800 H=632; read X Y W H < <($G/wb) || true; echo "window $X $Y $W $H"; k=0
for y in $(seq $((Y+50)) 12 $((Y+H-120))); do for x in $(seq $((X+40)) 16 $((X+W-40))); do n0=$(grep -c "hover readout placed" $O/$T-trace.txt); $G/m m $x $y; sleep 0.12
  if [ $(grep -c "hover readout placed" $O/$T-trace.txt) -gt $n0 ]; then k=$((k+1)); sleep 3; tail -1 $O/$T-trace.txt | grep -q "taken away" && echo "hold $k at $x $y: readout taken away while held" || echo "hold $k at $x $y: readout still placed after 3 s"; st $T-hold-$k; [ $k -ge 3 ] && break 2; $G/m m $((X+W-20)) $((Y+H-40)); sleep 1; fi; done; done
grep -E "hover readout" $O/$T-trace.txt | tail -8; quit Ghostty
echo "ALL DONE"
# END-OF-SCRIPT
