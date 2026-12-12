#!/usr/bin/env bash
set -euo pipefail
umask 077

if (( $# != 1 )); then
  echo "Usage: $0 path/to/ubuntu-system-x86_64.tar.gz" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
archive=$(realpath -e -- "$1")
if ! tar -xOzf "$archive" --wildcards '*/tundra-installation.json' | grep -Fx '{"format":1,"kind":"ubuntu-system"}' >/dev/null; then
  echo "Build the Ubuntu system archive with scripts/package-linux.sh --ubuntu-system." >&2
  exit 1
fi
dest=${TUNDRA_VM_DIR:-$HOME/.local/share/tundraux-qemu}
mkdir -p "$dest"
cd "$dest"
if [[ -e ubuntu.qcow2 ]]; then
  echo "Keeping existing disk $PWD/ubuntu.qcow2. Set TUNDRA_VM_DIR to build elsewhere." >&2
  exit 1
fi
work=$(mktemp -d "$PWD/.build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
cd "$work"

url=https://cloud-images.ubuntu.com/minimal/releases/noble/release
image=ubuntu-24.04-minimal-cloudimg-amd64.img
for file in SHA256SUMS SHA256SUMS.gpg "$image"; do
  curl -fSL --retry 3 -O "$url/$file"
done
gpgv --keyring /usr/share/keyrings/ubuntu-cloudimage-keyring.gpg SHA256SUMS.gpg SHA256SUMS
grep -F "*$image" SHA256SUMS | sha256sum -c -
mv "$image" ubuntu.qcow2
qemu-img resize -f qcow2 ubuntu.qcow2 8G

mkdir seed
cp "$archive" seed/tundraux.tar.gz
cp "$here"/{install.sh,tundraux.service,greetd.toml,desktop.sh,greeter.sh,session.sh,foot.ini,account.py} seed/
printf 'instance-id: tundraux\nlocal-hostname: tundraux\n' >seed/meta-data
# The target VM may have a different network adapter and MAC address.
cat >seed/network-config <<'EOF'
version: 2
ethernets:
  ethernet:
    match:
      name: "e*"
    dhcp4: true
    dhcp6: true
    optional: true
EOF
cat >seed/user-data <<'EOF'
#cloud-config
ssh_keys: {}
users: []
runcmd:
  - mount -o ro /dev/disk/by-label/cidata /mnt
  - bash /mnt/install.sh
power_state:
  mode: poweroff
  delay: now
EOF
if [[ -s /etc/timezone ]]; then
  printf 'timezone: %s\n' "$(< /etc/timezone)" >>seed/user-data
fi
genisoimage -quiet -V cidata -r -J -o seed.iso seed

TUNDRA_VM_DIR=$work TUNDRA_VM_BUILDER=1 timeout 30m bash "$here/run.sh" \
  -display none -serial stdio -no-reboot \
  -smbios type=1,product=TundraUX-Builder,serial=ds=nocloud \
  -drive file=seed.iso,format=raw,if=virtio,readonly=on | tee build.log
grep -q TUNDRAUX_VM_READY build.log
qemu-img check -f qcow2 ubuntu.qcow2
ln ubuntu.qcow2 ../ubuntu.qcow2
echo "Created $(dirname "$work")/ubuntu.qcow2"
