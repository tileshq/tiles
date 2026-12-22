set -u; R=$PWD; O=$R/grok-out/$JOB; G=/tmp/gk; mkdir -p $O $G/ws; exec > >(tee -a $O/log.txt) 2>&1
echo "lib commit ${LIB_SHA:-unknown} file sha256 $(shasum -a 256 "${BASH_SOURCE[0]}" | cut -d' ' -f1)"
sw_vers; uname -m; date -u; M=opencode/deepseek-v4.1-flash-free; export TILES_UPDATE_CHECK=off
P1="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then write 30 short lines about it."
printf 'import CoreGraphics;import Foundation\nlet a=CommandLine.arguments;let s=CGEventSource(stateID:.hidSystemState);let p=CGPoint(x:Double(a[2])!,y:Double(a[3])!)\nCGEvent(mouseEventSource:s,mouseType:.mouseMoved,mouseCursorPosition:p,mouseButton:.left)?.post(tap:.cghidEventTap)\nif a[1]=="w"{for _ in 0..<Int(a[4])!{CGEvent(scrollWheelEvent2Source:s,units:.line,wheelCount:1,wheel1:Int32(a[5])!,wheel2:0,wheel3:0)?.post(tap:.cghidEventTap);usleep(UInt32(a[6])!)}}\nif a[1]=="c"{for t in [CGEventType.leftMouseDown,CGEventType.leftMouseUp]{CGEvent(mouseEventSource:s,mouseType:t,mouseCursorPosition:p,mouseButton:.left)?.post(tap:.cghidEventTap)}}\n' >$G/m.swift; swiftc -O -o $G/m $G/m.swift; echo "mouse helper exit $?"
printf 'import CoreGraphics;import AppKit\nlet f=NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { if (w["kCGWindowOwnerPID"] as? Int32)==f && (w["kCGWindowLayer"] as? Int)==0 { print(w["kCGWindowNumber"] as? Int ?? 0); break } }\n' >$G/wid.swift; swiftc -O -o $G/wid $G/wid.swift; echo "window id helper exit $?"
printf 'import CoreGraphics\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nlet o=["UserNotificationCenter","CoreServicesUIAgent","tccd","SecurityAgent","universalAccessAuthWarn","System Settings"]\nfor w in l { let n=w["kCGWindowOwnerName"] as? String ?? ""; let t=w["kCGWindowName"] as? String ?? ""; if o.contains(n) || t.lowercased().contains("would like to access") { print("\\(n): \\(t)") } }\n' >$G/dlg.swift; swiftc -O -o $G/dlg $G/dlg.swift; echo "dialog helper exit $?"
printf 'import AppKit\nlet a=CommandLine.arguments\nguard let i=NSImage(contentsOfFile:a[1]),let c=i.cgImage(forProposedRect:nil,context:nil,hints:nil) else {print(-1);exit(0)}\nlet r=NSBitmapImageRep(cgImage:c);let w=Double(c.width),h=Double(c.height);var m=0\nfor y in Int(Double(a[3])!*h)..<Int(Double(a[5])!*h) { for x in Int(Double(a[2])!*w)..<Int(Double(a[4])!*w) { if let p=r.colorAt(x:x,y:y) { let v=Int((p.redComponent+p.greenComponent+p.blueComponent)/3*255); if v>m {m=v} } } }\nprint(m)\n' >$G/br.swift; swiftc -O -o $G/br $G/br.swift; echo "brightness helper exit $?"
FAIL=0; LIVE=0; OC_READY=0; date +%s >$O/.jobstart
for d in "$HOME/.opencode/bin" "$HOME/.local/bin" /opt/homebrew/bin /usr/local/bin; do [ -x "$d/opencode" ] && PATH="$d:$PATH"; done; export PATH
fail(){ echo "FAIL $*"; FAIL=1; }
need(){
  missing=
  for t in "$@"; do
    command -v "$t" >/dev/null 2>&1 || missing="$missing $t"
  done
  if [ -n "$missing" ]; then
    echo "need: missing on PATH:$missing"
    exit 127
  fi
}
prep_oc(){
  [ "$OC_READY" = 1 ] && return 0
  need opencode
  opencode models >$O/opencode-models.txt 2>$O/opencode-models.err; echo "opencode models exit $?"
  OCM=""; for f in flint deepseek mimo nemotron iceman subq muse; do OCM="$OCM $(awk '{print $1}' $O/opencode-models.txt | grep -i free | grep -i "$f")"; done
  [ -n "${OCM// /}" ] || { fail "no free OpenCode model in opencode models"; return 1; }
  ocpick || return 1; OC_READY=1
}
ocset(){ python3 -c 'import json,pathlib,sys;p=pathlib.Path.home()/".config/opencode/opencode.json";p.parent.mkdir(parents=True,exist_ok=True);d=json.loads(p.read_text()) if p.exists() and p.read_text().strip() else {};d["model"]=sys.argv[1];p.write_text(json.dumps(d,indent=2)+"\n")' "$1"; }
ocpick(){ local m r w try; for try in 1 2; do
    for m in $OCM; do r=$(perl -e 'alarm 90; exec @ARGV' opencode --standalone run -m "$m" "Reply with the word pong only" 2>&1 | tail -3)
      if printf %s "$r" | grep -qi pong; then M=$m; ocset "$M"; echo "OpenCode model $M answers pong, standalone (as tiles run opencode starts it)"; return 0; fi
      printf %s "$r" | grep -qi 'free usage limit' && echo "OpenCode model $m: 429 free usage limit" || echo "OpenCode model $m: no pong ($(printf %s "$r" | tail -1 | cut -c1-80))"; done
    [ $try = 2 ] && break; w=$(grep -ao 'retryAfterMs": *[0-9]*' $HOME/.local/share/opencode/opencode.db 2>/dev/null | tail -1 | grep -o '[0-9]*$'); w=$(( ${w:-600000} / 1000 + 30 )); [ $w -gt 4500 ] && w=4500
    echo "every free model refused: backing off $w s (logged retryAfter) at $(date -u +%H:%M:%SZ)"; sleep $w; done
  echo "HARNESS FAIL no free OpenCode model answers standalone after backing off (quota); VOID, not a card failure"; FAIL=1; return 1; }
cardseen(){
  local tag tr
  tag=$1; tr=$O/$tag-trace.txt
  [ -f "$tr" ] && grep -Eq ' whole:| drawn in its block| shown settled| entrance starts| sent settled' "$tr"
}
cardok(){
  local tag shot
  tag=$1; shot=$O/$tag-card.png; [ -f "$shot" ] || shot=$O/$tag-crisp.png
  if [ -f $O/void-rows.txt ] && grep -q "^$tag" $O/void-rows.txt; then fail "row $tag VOID"; elif cardseen "$tag"; then echo "card ok $tag"; else fail "card missing $tag (trace $O/$tag-trace.txt, still $shot)"; fi
}
jobdone(){
  e=$?
  if [ -f $O/log.txt ] && grep -q 'Unrecognized flag: --model' $O/log.txt; then fail "OpenCode rejected --model"; fi
  if [ "$LIVE" = 1 ]; then
    found=0
    for tr in $O/*-trace.txt; do
      [ -f "$tr" ] || continue
      tag=$(basename "$tr" -trace.txt)
      grep -q 'tiles session ' "$tr" || continue
      found=1
      if [ -f $O/void-rows.txt ] && grep -q "^$tag" $O/void-rows.txt; then fail "row $tag VOID ($(grep "^$tag" $O/void-rows.txt | head -3 | tr "\n" " "))"; elif cardseen "$tag"; then echo "card ok $tag"; else fail "no rendered Tiles card for $tag"; fi
    done
    [ $found = 1 ] || fail "live card job wrote no tiles session trace"
    for shot in $O/*-card.png; do
      [ -f "$shot" ] || continue
      tag=$(basename "$shot" -card.png)
      [ -f $O/$tag-trace.txt ] || fail "card still $tag has no tiles trace"
    done
  fi
  if [ "$e" != 0 ]; then
    [ "$FAIL" != 0 ] && echo "job failed: no rendered card or OpenCode did not run"
    exit $e
  fi
  if [ "$FAIL" != 0 ]; then echo "job failed: no rendered card or OpenCode did not run"; exit 1; fi
  exit 0
}
trap jobdone EXIT
co(){ git fetch -q origin $2 && git checkout -q --detach $2 && echo "== $1 at $(git rev-parse HEAD)" && cargo build --release -p tiles-cli --locked >$O/build-$1.txt 2>&1; echo "$1 build exit $?"; cp target/release/tiles $G/tiles-$1; }
st(){ local id d; d=$($G/dlg 2>/dev/null | head -2 | tr "\n" " "); [ -n "$d" ] && { echo "VOID row: privacy dialog on screen at still $1 ($d)"; echo "$1" >> $O/void-rows.txt; DLGSEEN=1; }; id=$($G/wid 2>/dev/null); if [ -n "$id" ] && [ "$id" != 0 ]; then screencapture -x -o -l "$id" $O/$1.png; else screencapture -x $O/$1.png; fi; echo "still $1 (window ${id:-none})"; }
ty(){ osascript -e "tell application \"System Events\" to keystroke \"$1\"" -e 'tell application "System Events" to key code 36'; echo "typed exit $?"; }
fit(){ :; }  # no System Events window moves: no Accessibility grant on these VMs
appready(){ local a=$1 c=$2 p=/Applications/$1.app i
  [ "$a" = Ghostty ] && { defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false; defaults write com.mitchellh.ghostty SUAutomaticallyDownloadUpdates -bool false; defaults write com.mitchellh.ghostty SUHasLaunchedBefore -bool true; echo "Ghostty update checks off: SUEnableAutomaticChecks=$(defaults read com.mitchellh.ghostty SUEnableAutomaticChecks 2>&1) SUAutomaticallyDownloadUpdates=$(defaults read com.mitchellh.ghostty SUAutomaticallyDownloadUpdates 2>&1)"; }
  [ -d "$p" ] || { [ -n "$c" ] && brew install --cask "$c" >$O/cask-$c.txt 2>&1; echo "cask $c exit $?"; }
  [ -d "$p" ] || { echo "HARNESS FAIL app missing: $p"; exit 127; }
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$p"; for i in 1 2 3 4 5 6 7 8 9 10; do osascript -e "id of application \"$p\"" >/dev/null 2>&1 && { echo "app registered: $a ($(osascript -e "id of application \"$p\"" 2>/dev/null), $(defaults read "$p/Contents/Info" CFBundleShortVersionString 2>/dev/null))"; return 0; }; sleep 2; /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$p"; done
  echo "HARNESS FAIL app not registered with Launch Services: $p"; exit 127; }
apppids(){ pgrep -f "/Applications/$1.app/Contents/MacOS/" | tr '\n' ' '; }
appclear(){ local p i; for p in ${JOBPIDS:-}; do kill -0 $p 2>/dev/null || continue; echo "appclear $1: pid $p from an earlier row still runs; stopping it"; kill $p; for i in 1 2 3 4 5; do sleep 1; kill -0 $p 2>/dev/null || break; done; kill -0 $p 2>/dev/null && kill -9 $p; sleep 1; kill -0 $p 2>/dev/null && { echo "HARNESS FAIL pid $p will not stop"; FAIL=1; return 1; }; done; JOBPIDS=; echo "appclear $1: no window of an earlier row left"; }
appwait(){ local i p; APPPID=; for i in $(seq 30); do for p in $(apppids $1); do case " $APPPRE " in *" $p "*) ;; *) APPPID=$p;; esac; done
  [ -n "$APPPID" ] && { JOBPIDS="${JOBPIDS:-} $APPPID"; echo "app running: $1 pid $APPPID (started by this job)"; return 0; }
  [ $i -ge 10 ] && [ -n "$(apppids $1)" ] && { echo "app running: $1 (an instance already open; reused, no pid to stop)"; return 0; }; sleep 1; done
  echo "HARNESS FAIL $1 did not start"; FAIL=1; return 1; }
win(){ cmd=$3
case $cmd in *opencode*) prep_oc; cmd=$(printf '%s\n' "$cmd" | sed -E 's/ --model [^ ]+//g; s/ --auto//g'); LIVE=1;; *tiles-*) LIVE=1;; esac
printf '#!/bin/bash\nunset TMUX TMUX_PANE STY NO_COLOR\nmkdir -p %s/ws/%s && cd %s/ws/%s && for f in %s/ws/*.*; do [ -f "$f" ] && cp -n "$f" . 2>/dev/null; done\nexport PATH="%s:$PATH"\nexport TILES_UPDATE_CHECK=off TILES_TRACE=%s/%s-trace.txt\n%s\n' $G $2 $G $2 $G "$PATH" $O $2 "$cmd" >$G/$2.sh; chmod +x $G/$2.sh
case $1 in ghostty) appclear Ghostty || return 1; APPPRE=$(apppids Ghostty); env -u TMUX -u TMUX_PANE -u STY open -na /Applications/Ghostty.app --args -e $G/$2.sh; appwait Ghostty || return 1;; iterm) osascript -e "tell application \"iTerm\" to create window with default profile command \"$G/$2.sh\"";; terminal) osascript -e "tell application \"Terminal\" to do script \"$G/$2.sh\"";; *) appclear $1 || return 1; APPPRE=$(apppids $1); env -u TMUX -u TMUX_PANE -u STY open -a /Applications/$1.app; appwait $1 || return 1; sleep 8; [ "$1" = Rex ] && { rexready || return 1; }; [ "$1" = Warp ] && { warpready || return 1; }; ty "bash $G/$2.sh";; esac; sleep 6; fit; echo "window $1 $2"; }
warpbrowser(){ local p; for p in $(pgrep -x Safari 2>/dev/null); do case x in x) st warp-browser-$1; echo "VOID: a browser opened during Warp onboarding (Safari pid $p, still warp-browser-$1); closing that pid and stopping the job, no sign-up or login touched"; kill $p 2>/dev/null; sleep 2; kill -9 $p 2>/dev/null; [ -n "${APPPID:-}" ] && kill $APPPID 2>/dev/null; exit 5;; esac; done; }
WARP_SETUP_CLICKS="Get started, Next, Next, Skip (on Create an account), Skip for now; never Continue, Log in, Sign up, Create account or an email field; any browser = VOID"
warpready(){ local p v; echo "Warp setup clicks that pass (done by the agent before the job): $WARP_SETUP_CLICKS"; for p in $(pgrep -x Safari 2>/dev/null); do echo "Safari pid $p open before the Warp check: closing it by its pid"; kill $p; sleep 3; kill -0 $p 2>/dev/null && kill -9 $p; done; sleep 1
  pgrep -x Safari >/dev/null 2>&1 && { echo "VOID: a Safari process remains; no Warp step taken"; exit 5; }; WB0=""; rm -f $G/warpready
  osascript -e 'tell application "Warp" to activate' >/dev/null 2>&1; sleep 3; st warp-check-1; v=$($G/br $O/warp-check-1.png 0.27 0.88 0.32 0.93 2>/dev/null); v=${v:--1}
  [ "$v" -ge 150 ] && { echo "VOID: Warp shows its first-run account screen (Skip brightness $v): the one-time Skip-for-now setup was not done on this Mac; no key pressed"; quit Warp; exit 6; }
  echo "warp: no first-run account screen (brightness $v); one shell check"; ty "echo warpready-OK > $G/warpready"; sleep 3; warpbrowser check; st warp-check-2
  grep -q warpready-OK $G/warpready 2>/dev/null && { echo "warp ready: a shell answered, no browser"; return 0; }
  echo "VOID: Warp did not answer the one shell check (still warp-check-2); not a first-run setup this job may do"; quit Warp; exit 6; }
rexready(){ local n; for n in 1 2 3; do osascript -e 'tell application "Rex" to activate' >/dev/null 2>&1; osascript -e 'tell application "System Events" to key code 48' -e 'delay 0.3' -e 'tell application "System Events" to key code 49' >/dev/null 2>&1; sleep 1; $G/m c 640 595; sleep 1; osascript -e 'tell application "System Events" to key code 36' >/dev/null 2>&1; sleep 2; done; rm -f $G/rexready; ty "echo rexready-OK > $G/rexready"; for i in $(seq 10); do sleep 1; grep -q rexready-OK $G/rexready 2>/dev/null && break; done; st rex-ready-$RANDOM; if grep -q rexready-OK $G/rexready 2>/dev/null; then echo "rex onboarding passed: a shell in Rex ran the marker"; else echo "HARNESS FAIL rex onboarding: the marker never ran in a Rex shell (not a card failure)"; FAIL=1; return 1; fi; }
nb2(){ :; }  # banners cannot be clicked without an Accessibility grant
landed(){ find $HOME/.local/share/opencode -newer $G/mark -type f 2>/dev/null | xargs grep -lF "$1" 2>/dev/null | grep -q .; }
put(){ local a k n i; case $1 in ghostty) a=Ghostty;; iterm) a=iTerm;; terminal) a=Terminal;; *) a=$1;; esac; k=$(printf %s "$3" | cut -c1-25)
  for n in 1 2; do touch $G/mark; sleep 1; nb2; osascript -e "with timeout of 10 seconds" -e "tell application \"$a\" to activate" -e "end timeout" >/dev/null 2>&1 || { sleep 2; open -a "/Applications/$a.app"; }; sleep 1; ty "$3"; sleep 2; nb2
    for i in $(seq 15); do sleep 1; landed "$k" && { echo "prompt landed $2 try $n"; return 0; }; done; echo "prompt not seen $2 try $n"; st $2-noprompt-$n; done
  echo "HARNESS FAIL prompt never landed $2 (not a card failure)"; FAIL=1; return 1; }
oc(){ need opencode; [ "$OC_READY" = 1 ] && { ocpick || return 1; }; win $1 $2 "$G/tiles-$3 run opencode" || return 1; sleep 25; put "$1" $2 "$4" || return 1; t0=$(date +%s); for i in $(seq 150); do sleep 2; cardseen $2 && { echo "card first in the trace $(( $(date +%s)-t0 )) s after the prompt ($(date -u +%H:%M:%SZ))"; break; }; done; sleep 3; st $2-card; cardok $2; echo "row $2 model $M standalone $(grep -c . <(ps -axww -o command= | grep "[o]pencode --standalone"))"; [ "$1" = terminal ] || inlinechk $2; }
inlinechk(){ local w n; w=$(ps -axww -o command= | grep -c '[o]sascript -l JavaScript -e .* follow'); n=$(grep -c 'window: opened' $O/$1-trace.txt 2>/dev/null); echo "inline check $1: trace window lines ${n:-0}, window processes $w"; [ "${n:-0}" = 0 ] && [ "$w" = 0 ] || fail "card in the window, not inline: $1"; }
quit(){ local i; [ "$1" = Warp ] && warpbrowser end; osascript -e "with timeout of 8 seconds" -e "tell application \"$1\" to quit" -e "end timeout" >/dev/null 2>&1; sleep 2; [ "$1" = Warp ] || osascript -e 'tell application "System Events" to key code 36' >/dev/null 2>&1; sleep 2
  if [ -n "${APPPID:-}" ] && kill -0 $APPPID 2>/dev/null; then kill $APPPID; for i in 1 2 3 4 5; do sleep 1; kill -0 $APPPID 2>/dev/null || break; done; kill -0 $APPPID 2>/dev/null && kill -9 $APPPID; echo "quit $1: stopped pid $APPPID (the one this job started)"; else echo "quit $1: closed"; fi; APPPID=; }

cardwait(){ local i; for i in $(seq ${2:-300}); do grep -qE "whole:|drawn in its block" $O/$1-trace.txt 2>/dev/null && { echo "card in trace $1 after ${i}s"; return 0; }; sleep 1; done; echo "$1" >> $O/void-rows.txt; echo "VOID row $1: no card in the trace after ${2:-300} s"; st $1-nocard; return 1; }
wheelchk(){ if [ "$(shasum -a 256 < $O/$1.png)" = "$(shasum -a 256 < $O/$2.png)" ]; then if [ "${3:-}" = probe ]; then echo "probe: wheel did not move the screen ($1 identical to $2); trying keys"; else echo "VOID row: wheel did not land ($1 identical to $2)"; echo "$1" >> $O/void-rows.txt; fi; return 1; fi; echo "wheel landed: $2 differs from $1"; }
