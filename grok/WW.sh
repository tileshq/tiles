#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=WW; export LIB_SHA=be11f98f3d929777ebe8e29abcfdbd1e419ac08f; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit be11f98f3d929777ebe8e29abcfdbd1e419ac08f" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
true
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# Which synthetic scroll does Warp accept? No OpenCode. Fill Warp with 400 numbered lines, then try each route; a route works if the still after it differs from the still before it.
cat > $G/w2.swift <<'SW'
import CoreGraphics;import Foundation
let a=CommandLine.arguments;let s=CGEventSource(stateID:.hidSystemState);let p=CGPoint(x:Double(a[1])!,y:Double(a[2])!)
CGEvent(mouseEventSource:s,mouseType:.mouseMoved,mouseCursorPosition:p,mouseButton:.left)?.post(tap:.cghidEventTap);usleep(200000)
let u:CGScrollEventUnit = a[3]=="px" ? .pixel : .line;let tap:CGEventTapLocation = a[4]=="session" ? .cgSessionEventTap : .cghidEventTap
let n=Int(a[5])!;let d=Int32(a[6])!;let ph=a[7]=="phase"
for i in 0..<n { let e=CGEvent(scrollWheelEvent2Source:s,units:u,wheelCount:1,wheel1:d,wheel2:0,wheel3:0)!; e.location=p
 if ph { e.setIntegerValueField(.scrollWheelEventScrollPhase,value: i==0 ? 1 : (i==n-1 ? 4 : 2)); e.setIntegerValueField(.scrollWheelEventIsContinuous,value:1) }
 e.post(tap:tap);usleep(16000) }
SW
swiftc -O -o $G/w2 $G/w2.swift; echo "w2 helper exit $?"
win Warp WW-fill "seq -f 'line %03g of the Warp wheel probe' 1 400; sleep 600" || exit 1; sleep 6; st WW-0
h(){ shasum -a 256 $O/$1.png | cut -c1-12; }; last=WW-0; k=0
try(){ k=$((k+1)); local t=WW-$k-$1; shift; "$@"; sleep 1.5; st $t; [ "$(h $t)" != "$(h $last)" ] && echo "ROUTE WORKS $t" || echo "route no change $t"; last=$t; }
try oldline $G/m w 640 300 5 3 20000
for u in line px; do for tp in hid session; do for ph in none phase; do try $u-$tp-$ph $G/w2 640 300 $u $tp 6 $([ $u = px ] && echo 120 || echo 5) $ph; done; done; done
osascript -e 'tell application "Warp" to activate'
try key-pageup osascript -e 'tell application "System Events" to key code 116'
try key-shift-pageup osascript -e 'tell application "System Events" to key code 116 using {shift down}'
try key-cmd-up osascript -e 'tell application "System Events" to key code 126 using {command down}'
try key-shift-cmd-up osascript -e 'tell application "System Events" to key code 126 using {command down, shift down}'
try key-home osascript -e 'tell application "System Events" to key code 115'
grep -E "ROUTE|route no" $O/log.txt | sort | uniq -c | head -30; quit Warp
echo "ALL DONE"
# END-OF-SCRIPT
