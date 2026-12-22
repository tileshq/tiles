#!/bin/bash
JOB=ocprobe; for i in $(seq 60); do L=$(git ls-remote origin 'refs/heads/*grok-mac-lib*' | head -1 | cut -f2); [ -n "$L" ] && break; sleep 30; done
git fetch -q origin "$L" && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; shasum -a 256 /tmp/gk-lib.sh; . /tmp/gk-lib.sh
# Does OpenCode itself answer with its free model and no key on this VM?
env | grep -ciE 'OPENCODE|API_KEY'; opencode --version; opencode models >$O/opencode-models.txt 2>&1; echo "models exit $?"; grep -iE free $O/opencode-models.txt
M=$(grep -m1 -E 'deepseek.*free' $O/opencode-models.txt); [ -z "$M" ] && M=$(grep -m1 free $O/opencode-models.txt); echo "free model: $M"
python3 -c 'import json,os,sys;p=os.path.expanduser("~/.config/opencode/opencode.json");os.makedirs(os.path.dirname(p),exist_ok=True)
try: c=json.load(open(p))
except Exception: c={}
c["model"]=sys.argv[1];json.dump(c,open(p,"w"),indent=1)' "$M"; cat ~/.config/opencode/opencode.json
ls ~/.local/share/opencode/auth.json 2>&1
cd $G/ws; perl -e 'alarm 180; exec @ARGV' opencode run "Reply with the word pong only" </dev/null >$O/run-config.txt 2>&1; echo "opencode run (model from config) exit $?"; cat $O/run-config.txt | head -20
perl -e 'alarm 180; exec @ARGV' opencode run -m "$M" "Reply with the word pong only" </dev/null >$O/run-m.txt 2>&1; echo "opencode run -m exit $?"; head -20 $O/run-m.txt; cd $R
echo "ALL DONE"
# END-OF-SCRIPT
