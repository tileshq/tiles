#!/bin/sh
# Replays every token in a list against the tear host binary given as the
# first argument (ADR-147): the list is the second argument, else the
# replays.txt beside this script. Each line is a test id and a tpbt1_ token, then
# what it guards; a line starting with # is a comment. A token is a failure
# tear found once, so each must now pass: tear exits 0 on a pass and 1 on a
# failure, and this script stops at the first that does not pass.
set -eu
host=$1
list=${2:-"$(dirname "$0")/replays.txt"}
grep -v '^[[:space:]]*\(#\|$\)' "$list" | while read -r test token _; do
    echo "replay $test $token"
    tear test --host "$host" --test "$test" --replay "$token"
done
