#!/usr/bin/env bash
set -euo pipefail

# This runs as root inside the one-time builder VM only.
[[ $(cat /sys/class/dmi/id/product_name) == TundraUX-Builder ]]
mountpoint -q /mnt

export DEBIAN_FRONTEND=noninteractive
apt-get -o Acquire::Languages=none -o APT::Update::Error-Mode=any update
apt-get -y --no-install-recommends install \
  cage foot polkitd dmz-cursor-theme fonts-dejavu-core fonts-wqy-microhei \
  xdg-utils libglib2.0-bin libtinfo6
apt-get clean

install -d /opt/tundraux
tar -xzf /mnt/tundraux.tar.gz -C /opt/tundraux --strip-components=1 --no-same-owner
ln -s /opt/tundraux/tundra-shell /usr/local/bin/tundra-shell
runuser -u tundra -- /opt/tundraux/tundra-shell --version
install -m 644 /mnt/foot.ini /etc/tundraux-foot.ini
install -m 644 /mnt/tundraux.service /etc/systemd/system/
systemctl mask getty@tty1.service serial-getty@ttyS0.service ssh.socket ssh.service
# This image uses no snaps. A pending store lookup can delay guest poweroff.
systemctl mask snapd.service snapd.socket snapd.seeded.service
systemctl set-default multi-user.target
systemctl enable tundraux.service
touch /etc/cloud/cloud-init.disabled
cat >/etc/default/grub.d/99-tundraux.cfg <<'EOF'
GRUB_TIMEOUT=0
GRUB_RECORDFAIL_TIMEOUT=0
GRUB_CMDLINE_LINUX_DEFAULT="quiet console=ttyS0,115200"
EOF
update-grub
echo TUNDRAUX_VM_READY
