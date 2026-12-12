#!/usr/bin/env bash
set -euo pipefail

# This runs as root inside the one-time builder VM only.
[[ $(cat /sys/class/dmi/id/product_name) == TundraUX-Builder ]]
mountpoint -q /mnt

export DEBIAN_FRONTEND=noninteractive
apt-get -o Acquire::Languages=none -o APT::Update::Error-Mode=any update
# AccountsService starts during package configuration and needs polkit ready.
apt-get -y --no-install-recommends install polkitd
apt-get -y --no-install-recommends install \
  greetd sudo accountsservice python3 tzdata ca-certificates util-linux coreutils xdg-user-dirs \
  cage sway foot wlr-randr dmz-cursor-theme fonts-dejavu-core fonts-wqy-microhei \
  xdg-utils libglib2.0-bin libtinfo6 initramfs-tools busybox-initramfs
apt-get clean
systemctl disable --now greetd.service

useradd --system --create-home --user-group --shell /bin/bash tundra
install -d /opt/tundraux /etc/tundraux /usr/local/libexec
tar -xzf /mnt/tundraux.tar.gz -C /opt/tundraux --strip-components=1 --no-same-owner
ln -s /opt/tundraux/tundra-shell /usr/local/bin/tundra-shell
runuser -u tundra -- /opt/tundraux/tundra-shell __update-probe | grep -Fx 'ubuntu-system=1'
install -m 755 /mnt/account.py /usr/local/libexec/tundraux-provision
ln -s tundraux-provision /usr/local/libexec/tundraux-aa
install -m 644 /mnt/greetd.toml /etc/tundraux/greetd.toml
install -m 755 /mnt/greeter.sh /usr/local/libexec/tundraux-greeter
install -m 755 /mnt/desktop.sh /usr/local/bin/tundraux-desktop
cat >/etc/tundraux/sway.conf <<'EOF'
xwayland disable
default_border none
exec "/usr/local/bin/tundraux-session /opt/tundraux/tundra-shell; /usr/bin/swaymsg exit"
EOF
echo '# manual' >/etc/tundraux/aa-policy
echo 'tundra ALL=(root) NOPASSWD: NOSETENV: /usr/local/libexec/tundraux-provision ""' >/etc/sudoers.d/91-tundraux-provision
chmod 440 /etc/sudoers.d/91-tundraux-provision
visudo -c
install -m 644 /mnt/foot.ini /etc/tundraux-foot.ini
install -m 755 /mnt/session.sh /usr/local/bin/tundraux-session
install -m 644 /mnt/tundraux.service /etc/systemd/system/
systemctl mask getty@tty1.service serial-getty@ttyS0.service ssh.socket ssh.service
# This image uses no snaps. A pending store lookup can delay guest poweroff.
systemctl mask snapd.service snapd.socket snapd.seeded.service
systemctl set-default multi-user.target
systemctl enable tundraux.service
touch /etc/cloud/cloud-init.disabled
# The cloud image skips the early drivers needed by SATA disks.
if [[ ! -s /boot/initrd.img-$(uname -r) ]]; then
  update-initramfs -c -k "$(uname -r)"
fi
cat >/etc/default/grub.d/99-tundraux.cfg <<'EOF'
GRUB_FORCE_PARTUUID=""
GRUB_TIMEOUT=0
GRUB_RECORDFAIL_TIMEOUT=0
GRUB_CMDLINE_LINUX_DEFAULT="quiet console=ttyS0,115200"
EOF
update-grub

# Give every copy its own machine ID and random seed on first boot.
systemctl stop systemd-random-seed.service
rm -f /var/lib/systemd/random-seed
truncate -s 0 /etc/machine-id
echo TUNDRAUX_VM_READY
