#!/bin/bash
JOB=warp2; for i in $(seq 60); do L=$(git ls-remote origin 'refs/heads/*grok-mac-lib*' | head -1 | cut -f2); [ -n "$L" ] && break; sleep 30; done
git fetch -q origin "$L" && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; shasum -a 256 /tmp/gk-lib.sh; . /tmp/gk-lib.sh
# fix 1: this OpenCode refuses --model/--auto; set the free model in its config instead. fix 2: confirm quit dialogs.
opencode --version; opencode --help 2>&1 | head -30 >$O/opencode-help.txt
M=$(opencode models 2>/dev/null | grep -m1 -E 'deepseek.*free'); [ -z "$M" ] && M=$(opencode models 2>/dev/null | grep -m1 free); echo "free model: $M"
python3 -c 'import json,os,sys;p=os.path.expanduser("~/.config/opencode/opencode.json");os.makedirs(os.path.dirname(p),exist_ok=True)
try: c=json.load(open(p))
except Exception: c={}
c["model"]=sys.argv[1];json.dump(c,open(p,"w"),indent=1)' "$M"; cat ~/.config/opencode/opencode.json
oc(){ win $1 $2 "$G/tiles-$3 run opencode"; sleep 25; ty "$4"; sleep 100; st $2-card; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 130 replaced pre-cut picture (+ main), PR 174 row seams (+ main) in Warp and Rex, PR 62 in Warp. Warp signed out (Skip).
co pr130 34d9b8ae09917c3e33dfabf15c17719a3d020f16; co pr174 887dcc6567c68fe8fecab8a59ef6cd572756653c; co pr62 57074464ae19f68e4aa5d88b1208a4a0b0e45aa1; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
sc(){ for k in fast slow; do d=20000; [ $k = slow ] && d=250000; for i in $(seq 10); do $G/m w 500 300 3 -1 $d; st $1-$k-up-$i; $G/m w 500 300 3 1 $d; st $1-$k-dn-$i; done; done; }
for b in pr130 main; do oc Warp 130-$b $b "$P1"; sc 130-$b; quit Warp; done
for b in pr174 main; do for t in dark light; do $G/tiles-$b theme $t; echo "theme $t exit $?"
win Warp 174-$b-$t "$G/tiles-$b run opencode "; sleep 25; ty "Show monthly revenue for the last 12 months as a line chart"
for i in $(seq 40); do sleep 0.5; st 174-$b-$t-in-$i; done; sleep 30; st 174-$b-$t-crisp; sc 174-$b-$t; quit Warp; done; done
$G/tiles-main theme dark; 
for b in pr174 main; do oc Rex 174-rex-$b $b "$P1"; sc 174-rex-$b; quit Rex; done
oc Warp 62-warp pr62 "$P1"; for i in 1 2; do ty "Now chart W1 to W8 as columns and explain in 20 lines"; sleep 80; st 62-warp-$i; done; quit Warp
echo "ALL DONE"
# END-OF-SCRIPT
