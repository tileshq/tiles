#!/bin/bash
# Why does tiles run opencode in Warp open the window? main, OpenCode 2.5.x vs 2.0.32 (tested). One card each.
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=warproute; git fetch -q origin 0912f0a84e6d1cfbc1dce3b25ebb6cd1a0a21ddb && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
need opencode osascript screencapture git cargo npm; defaults read /Applications/Warp.app/Contents/Info CFBundleShortVersionString
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat'; echo "banners exit $?"; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed; prep_oc
npm install --prefix $G/oc2032 opencode-ai@2.0.32 >$O/npm-2032.txt 2>&1; echo "opencode 2.0.32 install exit $?"; $G/oc2032/node_modules/.bin/opencode --version
for v in latest 2032; do P=""; [ $v = 2032 ] && P="export PATH=$G/oc2032/node_modules/.bin:\$PATH; "
win Warp wr-$v "${P}opencode --version; env | grep -E '^(TERM_PROGRAM|WARP_CLI)'; $G/tiles-main run --dry-run opencode 2>&1 | head -6; $G/tiles-main run opencode"
sleep 30; nb; st wr-$v-start; ty "$P1"; sleep 110; nb; st wr-$v-card
ps -axeww -o pid,command | grep -E 'opencode|tiles-main' | grep -v grep | cut -c1-2000 >$O/wr-$v-ps.txt
cardok wr-$v; quit Warp; done
echo "ALL DONE"
# END-OF-SCRIPT
