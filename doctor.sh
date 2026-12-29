#!/bin/bash
# doctor.sh <run>: row header for an RC doctor run. JOB comes from the run name's job via $2 or the run.
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
RUN=$1
JOB=${2:-$1}
G=/Users/lume; W=$G/b51/ws/$RUN; R=$G/b51/rig; O=$G/b51/out/$JOB
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b51/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b51/bin/rc/tiles S=$G/b51/rel W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/$RUN-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt; cp env.txt $O/$RUN-env.txt
if [ "$RUN" = "I0" ]; then
  echo "LANG=$LANG LC_ALL=$LC_ALL ITERM_PROFILE=$ITERM_PROFILE TERM_PROGRAM=$TERM_PROGRAM" | tee $O/I0-locale.txt
  stty size | tee $O/I0-stty.txt
fi
if [ "$RUN" = "RD" ]; then
  stty size | tee $O/RD-stty.txt
fi
$T doctor | tee $O/doctor.txt
$T check
echo "check exit $?"
exec /bin/bash --noprofile --norc -i
