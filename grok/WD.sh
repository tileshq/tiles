#!/bin/bash
# Warp dry probe: observe only. No key press, no click, no typing, no sign-in. Launch Warp, take stills, stop it by its own pid.
O=grok-out/WD; mkdir -p $O; echo "date $(date -u)"; sw_vers | tr '\n' ' '; echo; uname -m
findwarp(){ A=""; for a in /Applications/Warp.app "$HOME/Applications/Warp.app" $(mdfind "kMDItemCFBundleIdentifier == 'dev.warp.Warp-Stable'" 2>/dev/null); do [ -d "$a" ] && { A="$a"; break; }; done; }
findwarp; echo "Warp before this job: ${A:-none}"; [ -n "$A" ] && echo "  version $(defaults read "$A/Contents/Info" CFBundleShortVersionString 2>&1), installed $(stat -f %Sm "$A")"
echo "brew casks: $(brew list --cask 2>/dev/null | tr '\n' ' ')"
P0=$(defaults read dev.warp.Warp-Stable 2>/dev/null | wc -l); echo "Warp preferences lines before: $P0"
for d in "$HOME/Library/Application Support/dev.warp.Warp-Stable" "$HOME/.warp"; do echo "-- $d"; ls -la "$d" 2>&1 | head -20; done
[ -n "$A" ] || { brew install --cask warp >$O/brew.txt 2>&1; echo "brew install --cask warp exit $?"; findwarp; /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$A"; echo "Warp now: $A version $(defaults read "$A/Contents/Info" CFBundleShortVersionString 2>&1)"; }
S0=$(pgrep -x Safari | tr '\n' ' '); echo "Safari pids before: ${S0:-none}"
"$A/Contents/MacOS/stable" >/dev/null 2>&1 & P=$!; echo "Warp started, pid $P (this job's)"
for i in 1 2 3; do sleep 10; screencapture -x $O/wd-$i.png; echo "still wd-$i"; done
S1=$(pgrep -x Safari | tr '\n' ' '); echo "Safari pids after: ${S1:-none}"
echo "-- Warp preference keys after launch (names; values only for onboarding-like keys)"
defaults read dev.warp.Warp-Stable 2>/dev/null | grep -E '^ {4}' | sed -E 's/ = .*//' | head -80
defaults read dev.warp.Warp-Stable 2>/dev/null | grep -iE 'onboard|welcome|first|skip|theme|login|tutorial|intro' | cut -c1-120
for d in "$HOME/Library/Application Support/dev.warp.Warp-Stable" "$HOME/.warp"; do echo "-- $d after"; ls -la "$d" 2>&1 | head -30; done
kill $P 2>/dev/null; sleep 4; kill -0 $P 2>/dev/null && kill -9 $P; echo "Warp pid $P stopped"
echo "ALL DONE"
