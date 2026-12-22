set -u; R=$PWD; O=$R/grok-out/$JOB; G=/tmp/gk; mkdir -p $O $G/ws; exec > >(tee -a $O/log.txt) 2>&1
sw_vers; uname -m; date -u; M=opencode/deepseek-v4.1-flash-free; export TILES_UPDATE_CHECK=off
P1="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then write 30 short lines about it."
printf 'import CoreGraphics;import Foundation\nlet a=CommandLine.arguments;let s=CGEventSource(stateID:.hidSystemState);let p=CGPoint(x:Double(a[2])!,y:Double(a[3])!)\nCGEvent(mouseEventSource:s,mouseType:.mouseMoved,mouseCursorPosition:p,mouseButton:.left)?.post(tap:.cghidEventTap)\nif a[1]=="w"{for _ in 0..<Int(a[4])!{CGEvent(scrollWheelEvent2Source:s,units:.line,wheelCount:1,wheel1:Int32(a[5])!,wheel2:0,wheel3:0)?.post(tap:.cghidEventTap);usleep(UInt32(a[6])!)}}\nif a[1]=="c"{for t in [CGEventType.leftMouseDown,CGEventType.leftMouseUp]{CGEvent(mouseEventSource:s,mouseType:t,mouseCursorPosition:p,mouseButton:.left)?.post(tap:.cghidEventTap)}}\n' >$G/m.swift; swiftc -O -o $G/m $G/m.swift; echo "mouse helper exit $?"
co(){ git fetch -q origin $2 && git checkout -q --detach $2 && echo "== $1 at $(git rev-parse HEAD)" && cargo build --release -p tiles-cli --locked >$O/build-$1.txt 2>&1; echo "$1 build exit $?"; cp target/release/tiles $G/tiles-$1; }
st(){ screencapture -x $O/$1.png; echo "still $1"; }
ty(){ osascript -e "tell application \"System Events\" to keystroke \"$1\"" -e 'tell application "System Events" to key code 36'; echo "typed exit $?"; }
fit(){ osascript -e 'tell application "System Events" to tell (first process whose frontmost is true) to set {position, size} of front window to {{0, 30}, {1280, 800}}'; }
win(){ printf '#!/bin/zsh\ncd %s\nexport TILES_UPDATE_CHECK=off TILES_TRACE=%s/%s-trace.txt\n%s\n' $G/ws $O $2 "$3" >$G/$2.sh; chmod +x $G/$2.sh
case $1 in ghostty) open -na Ghostty --args -e $G/$2.sh;; iterm) osascript -e "tell application \"iTerm\" to create window with default profile command \"$G/$2.sh\"";; terminal) osascript -e "tell application \"Terminal\" to do script \"$G/$2.sh\"";; *) open -a $1; sleep 8; ty "$G/$2.sh";; esac; sleep 6; fit; echo "window $1 $2"; }
oc(){ win $1 $2 "$G/tiles-$3 run opencode --model $M --auto"; sleep 25; ty "$4"; sleep 100; st $2-card; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 3; }
