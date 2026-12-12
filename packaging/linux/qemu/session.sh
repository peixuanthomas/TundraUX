#!/usr/bin/env bash
set -eu

# Restore only the signed-in user's mode before sizing foot. A missing mode
# or a different monitor leaves the compositor's startup mode in place.
mode_file=${XDG_CONFIG_HOME:-$HOME/.config}/TundraUX/display-mode
if [[ $1 == /opt/tundraux/tundra-shell && -n ${SWAYSOCK:-} && -f $mode_file ]] &&
   read -r output mode <"$mode_file" &&
   [[ $mode =~ ^[0-9]+x[0-9]+(@[0-9]+(\.[0-9]+)?Hz)?$ ]]; then
  timeout 3 wlr-randr --output "$output" --mode "$mode" || true
fi

# TundraUX needs 108 columns. DejaVu Sans Mono uses about 3/5 em per cell.
width=$(timeout 3 wlr-randr | awk -Fx '/^[[:space:]]+[0-9]+x[0-9]+ px.*current/ { print $1; exit }')
cell_width=$(( ${width:-800} / 108 ))
size=$(( cell_width * 5 / 3 ))
if (( size > 16 )); then
  size=16
fi

exec /usr/bin/foot --fullscreen --config=/etc/tundraux-foot.ini \
  --font="DejaVu Sans Mono:pixelsize=$size,WenQuanYi Micro Hei Mono:pixelsize=$size" \
  "$1"
