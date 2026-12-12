#!/usr/bin/env bash
set -euo pipefail

if [[ $EUID != 0 || $# != 2 ]]; then
  echo "Usage: sudo bash $0 trusted/tundra-shell dist/tundraux-VERSION-ubuntu-system-x86_64.tar.gz" >&2
  exit 2
fi

# Never write to the host's /opt. The active binary is the local trusted build.
exec unshare --mount --propagation private bash -s -- "$1" "$2" <<'TEST'
set -euo pipefail
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
install -Dm755 "$1" "$work/opt/tundraux/tundra-shell"
cp -- "$2" "$work/system.tar.gz"
mount --bind "$work/opt" /opt
trap 'umount /opt; rm -rf -- "$work"' EXIT
current=/opt/tundraux
next=/opt/.tundraux-next
previous=/opt/.tundraux-previous
printf '%s\n' '{"format":1,"kind":"ubuntu-system"}' >"$current/tundra-installation.json"
echo original >"$current/original"
probe=(/usr/bin/setpriv --reuid=nobody --regid=nogroup --clear-groups --no-new-privs)
sha=$("${probe[@]}" "$current/tundra-shell" __update-probe | sed -n 's/^commit=//p')
[[ $sha =~ ^[0-9a-f]{40}$ ]]

prepare() {
  install -d -m 755 "$next"
  cp "$current/tundra-installation.json" "$next/"
  printf '%s' "$sha" >"$next/.ubuntu-update"
}

prepare
cp "$current/tundra-shell" "$next/tundra-shell"
echo wrong >"$next/.ubuntu-update"
"$current/tundra-shell" __ubuntu-activate
test -f "$current/original"
test ! -e "$next"

prepare
touch /opt/probes
chmod 622 /opt/probes
cat >"$next/tundra-shell" <<'PROBE'
#!/bin/sh
printf '%s %s\n' "$0" "$(id -u)" >>/opt/probes
[ "$0" = /opt/.tundraux-next/tundra-shell ] || exit 1
echo ubuntu-system=1
echo protocol=4
printf 'commit=%s\n' "$(cat /opt/.tundraux-next/.ubuntu-update)"
PROBE
chmod 755 "$next/tundra-shell"
"$current/tundra-shell" __ubuntu-activate
grep -Fx "$next/tundra-shell $(id -u nobody)" /opt/probes
grep -Fx "$current/tundra-shell $(id -u nobody)" /opt/probes
test -f "$current/original"
test ! -e "$next"

prepare
for name in tundra-shell tundra-installation.json; do
  tar -xzOf "$work/system.tar.gz" --wildcards --no-wildcards-match-slash "*/$name" >"$next/$name"
done
chmod 755 "$next/tundra-shell"
"$current/tundra-shell" __ubuntu-activate
test -f "$previous/original"
test ! -e "$current/original"
test ! -e "$next"
test ! -e "$current/.ubuntu-update"
"${probe[@]}" "$current/tundra-shell" __update-probe | grep -Fx "commit=$sha"
echo "Ubuntu system update, failed probe, rollback and unprivileged execution passed."
TEST
