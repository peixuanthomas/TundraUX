#!/usr/bin/env bash
set -eu

cd "$HOME"
export XDG_SESSION_TYPE=wayland LIBSEAT_BACKEND=logind
export WLR_RENDERER=pixman XCURSOR_THEME=DMZ-White
if [[ ${1:-} == --greeter ]]; then
  program=/usr/local/libexec/tundraux-greeter
else
  xdg-user-dirs-update
  program=/opt/tundraux/tundra-shell
fi
exec /usr/bin/systemd-cat -t tundraux-session /usr/bin/cage -d -- /usr/local/bin/tundraux-session "$program"
