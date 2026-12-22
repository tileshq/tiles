#!/bin/bash
JOB=pilive; for i in $(seq 60); do L=$(git ls-remote origin 'refs/heads/*grok-mac-lib*' | head -1 | cut -f2); [ -n "$L" ] && break; sleep 30; done
git fetch -q origin "$L" && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; shasum -a 256 /tmp/gk-lib.sh; . /tmp/gk-lib.sh
# PR 154: can Pi 1.11.0 run a model with no account? If yes, live Pi card in Ghostty + height-only resize.
command -v pi || npm install -g @earendil-works/pi-coding-agent@1.11.0; pi --version
unset OPENCODE_API_KEY OPENAI_API_KEY ANTHROPIC_API_KEY OPENROUTER_API_KEY GROQ_API_KEY
pi --help >$O/pi-help.txt 2>&1; pi --list-models >$O/pi-models.txt 2>&1; echo "list-models exit $?"
grep -icE "free" $O/pi-models.txt; grep -iE "free|^opencode" $O/pi-models.txt | head -20
PM=""; for m in opencode/deepseek-v4.1-flash-free opencode/hy4-flash-free $(grep -ioE "[a-z0-9-]+/[a-z0-9.:-]*free[a-z0-9.:-]*" $O/pi-models.txt | head -5); do
 perl -e "alarm 120; exec @ARGV" pi -p "say hi" --model $m --no-session </dev/null >$O/try-$(echo $m|tr / _).txt 2>&1; e=$?; echo "try $m exit $e: $(head -c 200 $O/try-$(echo $m|tr / _).txt|tr '\n' ' ')"
 [ $e = 0 ] && grep -qi hi $O/try-$(echo $m|tr / _).txt && { PM=$m; break; }; done
[ -z "$PM" ] && { echo "NO KEYLESS PI MODEL"; echo "ALL DONE"; exit 0; }; echo "KEYLESS PI MODEL $PM"
co pr154 2a8dcd4b31134b151ee0cc09051dd87b789a6446
win ghostty pilive "$G/tiles-pr154 run pi --model $PM"; sleep 20; ty "$P1"; sleep 120; st pilive-card
osascript -e 'tell application "System Events" to tell (first process whose frontmost is true) to set size of front window to {1280, 450}'; for i in 1 2 3 4 5; do sleep 0.4; st pilive-short-$i; done; sleep 5; st pilive-short-settled
osascript -e 'tell application "System Events" to tell (first process whose frontmost is true) to set size of front window to {1280, 800}'; for i in 1 2 3 4 5; do sleep 0.4; st pilive-tall-$i; done; sleep 5; st pilive-tall-settled
grep -E "card|resize|height|draw" $O/pilive-trace.txt | head -30; quit Ghostty
echo "ALL DONE"
# END-OF-SCRIPT
