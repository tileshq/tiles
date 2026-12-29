#!/bin/bash
# guard.sh <branch clone> <dropped-list>: unstage and delete every staged text file that holds a pattern.
# The six patterns are written in two pieces each, so this file never holds one itself.
cd "$1" || exit 1
P=('ey''J' 'auth''-token' 'Bea''rer' 's''k-' 'gh''p_' 'gh''o_')
i=0
for p in "${P[@]}"; do
  i=$((i+1))
  git grep --cached -I -l -F -e "$p" -- . | while IFS= read -r f; do
    git rm --cached -q -- "$f" && rm -f -- "$f"
    echo "dropped: $f (P$i)" >> "$2"
  done
done
git grep --cached -I -l -F -e "${P[0]}" -e "${P[1]}" -e "${P[2]}" -e "${P[3]}" -e "${P[4]}" -e "${P[5]}" -- . && exit 1
exit 0
