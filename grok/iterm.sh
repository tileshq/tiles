#!/bin/bash
JOB=iterm; for i in $(seq 60); do L=$(git ls-remote origin 'refs/heads/*grok-mac-lib*' | head -1 | cut -f2); [ -n "$L" ] && break; sleep 30; done
git fetch -q origin "$L" && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; shasum -a 256 /tmp/gk-lib.sh; . /tmp/gk-lib.sh
# PR 106 iTerm2 OK reply (+ main), PR 168 hover/legend in Ghostty and iTerm2, PR 72 compose default per terminal
defaults read /Applications/iTerm.app/Contents/Info CFBundleShortVersionString
co pr106 9c5d20e2f10cca34d549549efa83e609a3f26b7e; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
for b in pr106 main; do oc iterm 106-$b $b "$P1"; ty "and once more as columns"; sleep 90; st 106-$b-input; quit iTerm; done
co pr168 a22c43adf510fcddd7a824119a29eca7b8d82a6a
H="Chart weekly signups by channel for W1 to W8 as a multi-line chart. Paid: 180, 220, 270, 330, 400, 482, 530, 566. Organic: 410, 430, 445, 450, 462, 470, 476, 488. Referral: 150, 160, 140, 170, 180, 120, 150, 160."
for a in ghostty iterm; do oc $a 168-$a pr168 "$H"
for y in $(seq 120 30 480); do for x in $(seq 60 40 900); do $G/m m $x $y; sleep 0.05; done; done; st 168-$a-hover
for y in 130 160 190 220; do for x in $(seq 100 80 900); do $G/m c $x $y; sleep 1; done; done; st 168-$a-clicks
grep -E "answers the pointer|hover|legend" $O/168-$a-trace.txt | head -40; [ $a = ghostty ] && quit Ghostty || quit iTerm; done
co pr72 ecab4c9388a7e6c3ad2368ad8687aeb8962c3fde
for a in terminal ghostty iterm Warp; do for c in 0 1; do win $a 72-$a-$c "export TILES_COMPOSE=$c; [ $c = 0 ] && unset TILES_COMPOSE; { $G/tiles-pr72 check; $G/tiles-pr72 run --dry-run opencode; } >$O/72-$a-$c.txt 2>&1; sleep 20"; sleep 25; st 72-$a-$c; done
case $a in terminal) quit Terminal;; ghostty) quit Ghostty;; iterm) quit iTerm;; *) quit Warp;; esac; done
echo "ALL DONE"
# END-OF-SCRIPT
