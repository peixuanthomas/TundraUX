#!/usr/bin/env bash
set -eu

cd "$HOME"
export XDG_SESSION_TYPE=wayland LIBSEAT_BACKEND=logind
export WLR_RENDERER=pixman XCURSOR_THEME=DMZ-White
if [[ ${1:-} == --greeter ]]; then
  exec /usr/bin/systemd-cat -t tundraux-session /usr/bin/cage -d -- \
    /usr/local/bin/tundraux-session /usr/local/libexec/tundraux-greeter
fi

xdg-user-dirs-update
# Ubuntu 24.04's Cage aborts when a client applies an output configuration.
exec /usr/bin/systemd-cat -t tundraux-session /usr/bin/sway -c /etc/tundraux/sway.conf
