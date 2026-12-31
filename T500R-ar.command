#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b66r/ws/T500R-ar; R=$G/b66r/rig; O=$G/b66r/out/T500
mkdir -p $W/bin $W/cache $O && cd $W
export PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b66r/bin/500/tiles W R O
export OPENCODE_DISABLE_MODELS_FETCH=1 OPENCODE_DISABLE_AUTOUPDATE=1 OPENCODE_DISABLE_LSP_DOWNLOAD=1 OPENCODE_DISABLE_SHARE=1
export HOME=$G/b66r/home-s XDG_CONFIG_HOME=$G/b66r/home-s/.config
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
printf '\033[8;40;140t'; sleep 1
$T doctor > $O/T500R-ar-doctor.txt 2>&1; grep -E '^ *terminal:' $O/T500R-ar-doctor.txt
tput cols > $W/size.txt; tput lines >> $W/size.txt; cp $W/size.txt $O/T500R-ar-size.txt
env | grep -E '^(TILES_[A-Z_]*|T|W|O|TERM|TERM_PROGRAM|HOME|LANG)=' > $O/T500R-ar-env.txt
export TILES_TRACE=$O/T500R-ar-trace.txt
$T run opencode
echo "tiles run exit $?" | tee $W/status.txt
exec /bin/bash --noprofile --norc -i
