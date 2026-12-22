#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L168c; git fetch -q origin scratch/grok-mac-lib && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; export LIB_SHA=$(git rev-parse FETCH_HEAD); [ "$(shasum -a 256 /tmp/gk-lib.sh | cut -d" " -f1)" = 57ea8da706d015b70bd025c0970119514fb4ceb231882f6a5590e4bb1f53b24c ] || { echo "VOID: lib at $LIB_SHA is not lib14"; exit 4; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Ghostty ghostty
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
# PR 168 at exactly 6c587d24 in Ghostty: doctor in the Ghostty window, hover readout, legend click with stills before and after
co pr168 6c587d244d33fad5968f2de33c03aa590cd64650; echo "RESULTS built $(git rev-parse HEAD)"; T=L168c
printf 'import CoreGraphics;import AppKit\nlet f=NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { if (w["kCGWindowOwnerPID"] as? Int32)==f && (w["kCGWindowLayer"] as? Int)==0, let b=w["kCGWindowBounds"] as? [String:Double] { print(Int(b["X"]!),Int(b["Y"]!),Int(b["Width"]!),Int(b["Height"]!)); break } }\n' >$G/wb.swift; swiftc -O -o $G/wb $G/wb.swift; echo "window bounds helper exit $?"
win ghostty $T-doctor "$G/tiles-pr168 doctor >$O/$T-doctor.txt 2>&1; sleep 5" || exit 1; for i in $(seq 60); do [ -s $O/$T-doctor.txt ] && break; sleep 1; done; echo "doctor file after ${i}s"; grep -iE "terminal|answers|scale|cell" $O/$T-doctor.txt || echo "HARNESS doctor wrote nothing"; quit Ghostty
oc ghostty $T pr168 "Chart signups by channel W1 to W8 as a multi-line chart, then stop. Paid 180 220 270 330 400 482 530 566. Organic 410 430 445 450 462 470 476 488. Referral 150 160 140 170 180 120 150 160." || exit 1; cardwait $T 300 || exit 1
X=0 Y=25 W=800 H=632; read X Y W H < <($G/wb) || echo "window bounds unknown, using defaults"; echo "window $X $Y $W $H"
for y in $(seq $((Y+60)) 20 $((Y+H-120))); do for x in $(seq $((X+40)) 50 $((X+W-40))); do $G/m m $x $y; sleep 0.06; grep -q "hover readout placed" $O/$T-trace.txt && { sleep 0.2; st $T-hover; echo "hover at $x $y"; break 2; }; done; done
st $T-legend-before; n0=$(grep -c legend $O/$T-trace.txt)
for y in $(seq $((Y+50)) 18 $((Y+H-120))); do for x in $(seq $((X+W*55/100)) 30 $((X+W-30))); do $G/m c $x $y; sleep 0.7; [ $(grep -c legend $O/$T-trace.txt) -gt $n0 ] && { echo "legend click at $x $y"; sleep 0.5; st $T-legend-after; break 2; }; done; done
grep -E "legend|hover readout" $O/$T-trace.txt | head -8; st $T-end; quit Ghostty
echo "ALL DONE"
# END-OF-SCRIPT
