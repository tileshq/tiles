# b51.sh: GROK-B51's own helpers (29 Dec 2026). Source it right after rc1.sh, in the same driver shell:
#   G=<real home>; B=b51; JOB=<job>; . $G/b51/rig/rc1.sh; . $G/b51/rig/b51.sh
# It uses rc1.sh's G, B, O, H, log, ty, chord, frontpid, still and get_geom. bash 3.2 safe.
# Nothing here runs ps with arguments shown, pgrep, lsof, killall or pkill. Its only osascript talks to "System Events"
# (keys, and reading an app's menu bar: names and key equivalents, never a click). Nothing here talks to iTerm2's Python API.

# pad <cols> <rows> <cell w> <cell h> <screen w> <screen h>: Ghostty's paddings (points; pixels at 1x) for exactly
# <cols> x <rows> cells in a window of the whole screen (non-native fullscreen). B50R's pad.sh, unchanged in what it prints.
pad(){ [ $# -eq 6 ] || { echo "usage: pad <cols> <rows> <cell w> <cell h> <screen w> <screen h>"; return 2; }
  local px py; px=$(( ($5 - $1 * $3) / 2 )); py=$(( ($6 - $2 * $4) / 2 ))
  if [ "$px" -lt 0 ] || [ "$py" -lt 0 ]; then echo "too big: $1x$2 cells of $3x$4 need more than $5x$6"; return 1; fi
  echo "--window-padding-x=$px --window-padding-y=$py"; }

# repad <padding x> <padding y> <settled cols> <settled rows> <cols asked> <rows asked> <cell w> <cell h>:
# the second try's paddings: each padding moves by half a cell per cell of difference (rounded away from zero), and is
# never below 0 (B50R's retry computed -85 from a size read before the fullscreen window had settled).
repad(){ [ $# -eq 8 ] || { echo "usage: repad <px> <py> <got cols> <got rows> <cols> <rows> <cell w> <cell h>"; return 2; }
  local dx dy nx ny
  dx=$(( ($3 - $5) * $7 )); dy=$(( ($4 - $6) * $8 ))
  dx=$(( dx >= 0 ? (dx + 1) / 2 : -((1 - dx) / 2) )); dy=$(( dy >= 0 ? (dy + 1) / 2 : -((1 - dy) / 2) ))
  nx=$(( $1 + dx )); ny=$(( $2 + dy ))
  [ "$nx" -lt 0 ] && { log "repad: x padding $nx clamped to 0"; nx=0; }
  [ "$ny" -lt 0 ] && { log "repad: y padding $ny clamped to 0"; ny=0; }
  echo "--window-padding-x=$nx --window-padding-y=$ny"; }

# settled <pane trace>: the pane's settled grid, "<rows> <cols>": waits until the trace has had no new `size` or `winch`
# line for 3 s (15 s at most), then prints the last one. A fullscreen window passes through other sizes on its way.
settled(){ local i n last=x quiet=0 l
  for i in $(seq 15); do
    n=$(grep -cE '^[0-9.]+ (size|winch) ' "$1" 2>/dev/null); [ "$n" = "$last" ] && quiet=$((quiet + 1)) || quiet=0; last=$n
    [ "$quiet" -ge 3 ] && break; sleep 1; done
  l=$(grep -E '^[0-9.]+ (size|winch) ' "$1" 2>/dev/null | tail -1)
  case "$l" in
    *' winch '*) echo "$l" | sed -E 's/.*size=([0-9]+)x([0-9]+).*/\1 \2/';;
    *' size '*) echo "$l" | sed -E 's/.*rows=([0-9]+) cols=([0-9]+).*/\1 \2/';;
    *) echo "none";;
  esac; }

# menus <pid> <file>: every menu item of that app's menu bar (one submenu level) with its key equivalent, read through
# System Events, written to <file> and logged: "<menu> > <item> | key <char> | mods <n>". It clicks nothing.
# mods: 0 = Command, +1 Shift, +2 Option, +4 Control, 8 = no Command.
menus(){ cat > "$G/$B/menus.applescript" <<'EOF'
on run argv
	set p to (item 1 of argv) as integer
	set out to ""
	tell application "System Events"
		tell (first process whose unix id is p)
			repeat with mbi in menu bar items of menu bar 1
				set mn to name of mbi
				try
					repeat with mi in menu items of menu 1 of mbi
						set out to out & my lineFor(mn, mi)
						try
							set sn to name of mi
							repeat with si in menu items of menu 1 of mi
								set out to out & my lineFor(mn & " > " & sn, si)
							end repeat
						end try
					end repeat
				end try
			end repeat
		end tell
	end tell
	return out
end run

on lineFor(pfx, mi)
	tell application "System Events"
		set n to name of mi
		if n is missing value then return ""
		set c to ""
		set m to ""
		try
			set c to value of attribute "AXMenuItemCmdChar" of mi
		end try
		try
			set m to value of attribute "AXMenuItemCmdModifiers" of mi
		end try
		if c is missing value then set c to ""
		if m is missing value then set m to ""
		return pfx & " > " & n & " | key " & c & " | mods " & (m as text) & linefeed
	end tell
end lineFor
EOF
  osascript "$G/$B/menus.applescript" "$1" > "$2" 2>&1
  log "menus of pid $1: exit $?, $(grep -c ' | key ' "$2") items in $2"; }

# menukey <file> <extended regex>: the first menu line whose item matches (case ignored), e.g. menukey $O/rex-menus.txt 'sidebar'.
menukey(){ grep -i -E "$2" "$1" | grep -v -E '\| key  \|' | head -1; }

# press <char> <mods>: presses a key equivalent read by menus, through System Events (a letter goes lower case, as
# System Events types an upper-case letter with Shift).
press(){ local c m s=""; c=$(printf %s "$1" | tr 'A-Z' 'a-z'); m=${2:-0}
  [ $((m & 1)) -ne 0 ] && s="$s, shift down"; [ $((m & 2)) -ne 0 ] && s="$s, option down"
  [ $((m & 4)) -ne 0 ] && s="$s, control down"; [ $((m & 8)) -eq 0 ] && s="$s, command down"
  s=${s#, }; if [ -z "$s" ]; then typ "$c"; else chord "$c" "$s"; fi; log "pressed '$c' with {${s:-nothing}} (mods $m)"; }

# rexready <pid> <folder>: a Rex shell tab, by keyboard only. Rex comes to the front with `open -a` (no AppleScript to
# Rex), Cmd+T opens a tab, and a marker line is typed: it passes only when the marker file is written AND `stty size`
# wrote two numbers there (a shell on a tty; a line typed into an OpenCode pane, or run by a model's tool, has no tty).
# B49R's rexready walked Rex's onboarding with Tab, Space, a click and Return and typed into an OpenCode pane.
rexready(){ local p=$1 d=$2 t i
  mkdir -p "$d"
  for t in 1 2; do
    rm -f "$d/marker" "$d/stty.txt"
    open -a /Applications/Rex.app; sleep 2
    if [ "$(frontpid)" != "$p" ]; then log "rexready try $t: Rex ($p) is not in front (front $(frontpid))"; still rexready-$t-front; continue; fi
    chord t "command down"; sleep 3
    log "rexready try $t: after Cmd+T the window is '$($H/wl | awk -v p="$p" '$2 == "pid" && $3 == p && $5 == 0' | head -1 | cut -d: -f2-)'"
    if [ "$(frontpid)" != "$p" ]; then log "rexready try $t: Rex lost the front after Cmd+T"; still rexready-$t-lost; continue; fi
    ty "stty size > $d/stty.txt; echo rexready-OK > $d/marker"
    for i in $(seq 10); do sleep 1; grep -q rexready-OK "$d/marker" 2>/dev/null && break; done
    still rexready-$t "$p"
    if grep -q rexready-OK "$d/marker" 2>/dev/null && grep -qE '^[0-9]+ [0-9]+$' "$d/stty.txt" 2>/dev/null; then
      log "rexready: a Rex shell tab ran the marker on try $t; stty size $(cat "$d/stty.txt")"; return 0; fi
    log "rexready try $t: marker '$(cat "$d/marker" 2>/dev/null)', stty '$(cat "$d/stty.txt" 2>/dev/null)': not a Rex shell tab (read still rexready-$t)"
  done
  log "rexready: no Rex shell tab after 2 tries"; return 1; }

# itermprep: iTerm2's presets, written while no iTerm2 runs. It saves iTerm2's defaults first (itermback puts them
# back), adds the dynamic profile rig/iterm.json (Guid grok-b51) and makes it the default for new windows. The keys are
# iTerm2 3.7.10's own, read in its source: Tips (sources/TIps/iTermTipController.m), Sparkle's update sheet
# (SUEnableAutomaticChecks, sources/Settings/iTermPreferences.m), no window at start (OpenNoWindowsAtStartup), and the
# locale (the profile's "Set Local Environment Vars" 2 = custom with "Custom Locale" en_US.UTF-8: PTYSession.m then
# sets LANG and never asks). EnableAPIServer is read, never written.
itermprep(){ local D="$G/Library/Application Support/iTerm2/DynamicProfiles" k
  if defaults export com.googlecode.iterm2 "$G/$B/iterm-before.plist" 2>/dev/null; then log "iTerm2 defaults saved to $G/$B/iterm-before.plist"
  else rm -f "$G/$B/iterm-before.plist"; : > "$G/$B/iterm-before.none"; log "iTerm2 had no defaults before this batch"; fi
  mkdir -p "$D"; cp "$G/$B/rig/iterm.json" "$D/grok-$B.json"; log "dynamic profile $D/grok-$B.json sha256 $(shasum -a 256 "$D/grok-$B.json" | cut -c1-64)"
  defaults write com.googlecode.iterm2 "Default Bookmark Guid" -string grok-b51
  defaults write com.googlecode.iterm2 NoSyncTipsDisabled -bool true
  defaults write com.googlecode.iterm2 NoSyncPermissionToShowTip -bool false
  defaults write com.googlecode.iterm2 SUEnableAutomaticChecks -bool false
  defaults write com.googlecode.iterm2 SUAutomaticallyUpdate -bool false
  defaults write com.googlecode.iterm2 SUHasLaunchedBefore -bool true
  defaults write com.googlecode.iterm2 OpenNoWindowsAtStartup -bool true
  for k in "Default Bookmark Guid" NoSyncTipsDisabled NoSyncPermissionToShowTip SUEnableAutomaticChecks SUAutomaticallyUpdate SUHasLaunchedBefore OpenNoWindowsAtStartup EnableAPIServer; do
    log "iTerm2 $k = $(defaults read com.googlecode.iterm2 "$k" 2>&1 | head -1)"; done
  grep -o '"Guid": *"[^"]*"' "$D/grok-$B.json" | sed 's/^/  profile /' | while read -r l; do log "$l"; done; }

# itermback: after the last iTerm2 job, with no iTerm2 running: the dynamic profile goes and iTerm2's defaults are put
# back as they were before itermprep.
itermback(){ local D="$G/Library/Application Support/iTerm2/DynamicProfiles"
  rm -f "$D/grok-$B.json"; log "dynamic profile removed"
  if [ -f "$G/$B/iterm-before.plist" ]; then defaults import com.googlecode.iterm2 "$G/$B/iterm-before.plist"; log "iTerm2 defaults put back from iterm-before.plist (exit $?)"
  else defaults delete com.googlecode.iterm2 2>/dev/null; log "iTerm2 had no defaults before: its domain deleted (exit $?)"; fi
  log "iTerm2 Default Bookmark Guid now: $(defaults read com.googlecode.iterm2 'Default Bookmark Guid' 2>&1 | head -1)"; }
