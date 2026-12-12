#!/usr/bin/env bash
set -eu

# TundraUX needs 108 columns. DejaVu Sans Mono uses about 3/5 em per cell.
width=$(wlr-randr | awk -Fx '/current/ { print $1; exit }')
cell_width=$(( ${width:-800} / 108 ))
size=$(( cell_width * 5 / 3 ))
if (( size > 16 )); then
  size=16
fi

exec /usr/bin/foot --fullscreen --config=/etc/tundraux-foot.ini \
  --font="DejaVu Sans Mono:pixelsize=$size,WenQuanYi Micro Hei Mono:pixelsize=$size" \
  /opt/tundraux/tundra-shell
