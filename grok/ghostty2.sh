#!/bin/bash
JOB=ghostty2; for i in $(seq 60); do L=$(git ls-remote origin 'refs/heads/*grok-mac-lib*' | head -1 | cut -f2); [ -n "$L" ] && break; sleep 30; done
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
# PR 36 Ghostty scale, 62 pending wrap, 127 split below, 156 CSV rows, 122 shadow edge (+ main)
system_profiler SPDisplaysDataType | grep -iE "resolution|retina|scale"
co pr36 93400eeffae5ef1b9c9112ea048d8439419b5b2d
win ghostty 36-doctor "$G/tiles-pr36 doctor | tee $O/36-doctor.txt; sleep 30"; st 36-doctor; quit Ghostty
oc ghostty 36-oc pr36 "$P1"; quit Ghostty
co pr62 57074464ae19f68e4aa5d88b1208a4a0b0e45aa1
oc ghostty 62-oc pr62 "$P1"; for i in 1 2 3; do ty "Now chart W1 to W8 as columns and explain in 20 lines"; sleep 80; st 62-oc-$i; done; quit Ghostty
co pr127 adb9f6ce679079d169506f08929ff9f744c1a421; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
for b in pr127 main; do oc ghostty 127-$b $b "$P1"
osascript -e 'tell application "System Events" to keystroke "d" using {command down, shift down}'
for i in $(seq 10); do sleep 0.2; st 127-$b-split-$i; done; sleep 3; st 127-$b-settled; quit Ghostty; done
co pr156 1cf90fd4d7b49e5c11c7170cfa5c8c1d49d4fd7b
printf 'week,signups\nW1,120\nW2,180\nW3,150\nW4,240\nW5,310\n' >$G/ws/signups.csv
oc ghostty 156-oc pr156 "Chart the rows of the file $G/ws/signups.csv as a column chart, reading the file through the chart tool"; quit Ghostty
co pr122 0fb21915c8200f76bb737a1567b1777892b2d45f
for b in pr122 main; do oc ghostty 122-$b $b "$P1"; quit Ghostty; oc terminal 122-term-$b $b "$P1"; st 122-term-$b-window; quit Terminal; done
echo "ALL DONE"
# END-OF-SCRIPT
